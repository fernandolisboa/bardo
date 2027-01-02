//! Composed scenes (#472, #503, docs/spec/composed-scenes.md, ADR-0057):
//! the graphics a video's composed scenes are drawn in, which of them wait
//! for their clip (*To compose*), and making those clips: drawn on the
//! computer, free, with no key, budget or consent, in the scene images
//! job.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use bardo_domain::{
    AspectRatio, ChannelRepository, ComposedClip, Composition, ContentLanguage, Cue,
    DossierEntryId, EntryState, FrameShape, Graphics, JobFailure, JobFailureKind, JobId, Mark,
    Narration, ProjectFiles, RepositoryError, Scene, ScenePlan, ScenePlanId, SceneWords,
    ThemeRepository, ValueFlagged, VideoProject, VideoProjectId, check_values, entrances,
    holds_digit, poses_left_out,
};
use bardo_media::MediaEngine;
use bardo_media::composed::{
    ComposeError, ComposedScene, Layout, MAX_THREADS, RenderError, Renderer, Shaper, draw_clip,
};
use bardo_media::ffmpeg::Monitor;
use serde::{Deserialize, Serialize};

use crate::jobs::JobContext;
use crate::scenes::SceneHandler;
use crate::shown_pictures::{FoundTrack, TrackSource, missing};
use crate::world::WorldBook;
use crate::{Bardo, SceneError};

/// The words of `scene` in `narration`: what its cues point at.
pub(crate) fn scene_words(narration: Option<&Narration>, scene: &Scene) -> SceneWords {
    narration.map_or_else(SceneWords::default, |narration| {
        SceneWords::of(
            narration.text.as_str(),
            &narration.words,
            scene.start,
            scene.end,
        )
    })
}

/// The words of `scene` in `narration` as they are said: what a cue is
/// picked on. Word *k* here is word *k* of [`scene_words`].
pub(crate) fn said_words(narration: Option<&Narration>, scene: &Scene) -> Vec<String> {
    narration.map_or_else(Vec::new, |narration| {
        SceneWords::said(
            narration.text.as_str(),
            &narration.words,
            scene.start,
            scene.end,
        )
    })
}

/// The file a composed clip is written to.
fn clip_file() -> String {
    format!("composed-{}.mp4", uuid::Uuid::new_v4())
}

/// What a video's composed clips are drawn in: its graphics, its
/// language (how it writes numbers) and its frame's shape. A job keeps
/// the look it was started with; a clip made in an older one is stale by
/// its fingerprint and made again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ComposeLook {
    #[serde(with = "graphics_json")]
    pub graphics: Graphics,
    #[serde(with = "language_code")]
    pub language: ContentLanguage,
    #[serde(with = "aspect_code")]
    pub aspect: AspectRatio,
}

mod graphics_json {
    use bardo_domain::Graphics;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(graphics: &Graphics, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&graphics.to_json())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Graphics, D::Error> {
        let text = String::deserialize(from)?;
        Graphics::from_json(&text).ok_or_else(|| D::Error::custom("unknown graphics"))
    }
}

mod language_code {
    use bardo_domain::ContentLanguage;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(language: &ContentLanguage, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(language.code())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<ContentLanguage, D::Error> {
        let code = String::deserialize(from)?;
        ContentLanguage::ALL
            .into_iter()
            .find(|language| language.code() == code)
            .ok_or_else(|| D::Error::custom("unknown language"))
    }
}

mod aspect_code {
    use bardo_domain::AspectRatio;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(aspect: &AspectRatio, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(aspect.code())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<AspectRatio, D::Error> {
        let code = String::deserialize(from)?;
        code.parse()
            .map_err(|_| D::Error::custom("unknown frame shape"))
    }
}

/// The graphics `video` reads (see [`Bardo::video_graphics`]), for job
/// handlers that hold the stores themselves.
pub(crate) fn graphics_of(
    themes: &dyn ThemeRepository,
    channels: &dyn ChannelRepository,
    video: &VideoProject,
) -> Result<Graphics, RepositoryError> {
    if let Some(pinned) = themes.pinned_graphics(video.id)? {
        return Ok(pinned);
    }
    Ok(crate::loose::details_of(themes, channels, video)?
        .map(|details| details.graphics())
        .unwrap_or_default())
}

/// What a composed clip is made of.
pub(crate) struct ClipOrder {
    pub composition: Composition,
    pub look: ComposeLook,
    pub words: SceneWords,
    pub length: Duration,
    /// What the scene wants its clip made for.
    pub fingerprint: String,
    /// A posed character's pictures and voice (#825), or what is missing.
    pub track: Option<(TrackSource, FoundTrack)>,
}

impl ClipOrder {
    /// What `scene` is drawn from in `look`, if it is a composed scene
    /// this Bardo reads.
    pub(crate) fn of(
        scene: &Scene,
        narration: Option<&Narration>,
        look: &ComposeLook,
        (video, world): (VideoProjectId, &WorldBook),
    ) -> Result<Option<Self>, RepositoryError> {
        let Some(composition) = scene
            .composition()
            .and_then(|stored| stored.composition())
            .filter(|_| scene.is_composed_scene())
        else {
            return Ok(None);
        };
        let words = scene_words(narration, scene);
        let track = track_of(scene, composition, (narration, &words), (video, world))?;
        let found = track.as_ref().and_then(|(_, track)| track.as_ref().ok());
        let Some(fingerprint) =
            scene.wanted_fingerprint(&look.graphics, look.aspect, look.language, &words, found)
        else {
            return Ok(None);
        };
        Ok(Some(ClipOrder {
            composition: composition.clone(),
            look: look.clone(),
            words,
            length: scene.duration(),
            fingerprint,
            track,
        }))
    }
}

/// What a posed character's `composition` is drawn from in `scene` of
/// `video`; `None` for another design.
fn track_of(
    scene: &Scene,
    composition: &Composition,
    said: (Option<&Narration>, &SceneWords),
    (video, world): (VideoProjectId, &WorldBook),
) -> Result<Option<(TrackSource, FoundTrack)>, RepositoryError> {
    let Some(character) = composition.character() else {
        return Ok(None);
    };
    let track = world.track(video, character, said, (scene.start, scene.end))?;
    let source = TrackSource {
        book: world.clone(),
        video,
    };
    Ok(Some((source, track)))
}

/// Draws `order` in `shape` into the file at `destination` with `media`.
/// Only the frames' pixels reach the sidecar. Software H.264, so a clip is
/// the same on every machine. A posed character's mouth moves with the
/// narration in `files`.
pub(crate) fn draw_composed(
    media: &dyn MediaEngine,
    files: &dyn ProjectFiles,
    order: &ClipOrder,
    shape: FrameShape,
    destination: &Path,
    monitor: &dyn Monitor,
) -> Result<(), ComposeError> {
    let timing = entrances(&order.composition.elements(), &order.words, order.length);
    let mut shaper = Shaper::new(order.look.graphics.type_pair)
        .map_err(|error| ComposeError::Render(RenderError::Font(error)))?;
    let layout = Layout::new(
        &ComposedScene {
            composition: &order.composition,
            graphics: &order.look.graphics,
            language: order.look.language,
            shape,
            entrances: &timing,
        },
        &mut shaper,
    );
    if shaper.missing_glyph() {
        return Err(ComposeError::Render(RenderError::MissingGlyph));
    }
    let layout = match (&order.track, order.composition.character()) {
        (Some((source, track)), Some(character)) => {
            let track = track.as_ref().map_err(|gone| missing(*gone))?;
            let mouth = source.mouth(media, files, track, order.length)?;
            let texts = !layout.is_bare();
            layout.with_figure(source.figure(character, track, texts, shape, &mouth)?)
        }
        _ => layout,
    };
    let encoder = media.encoders()?.for_drawn_clips()?;
    let sink = media.composed_writer(destination, layout.size(), encoder)?;
    draw_clip(&layout, order.length, MAX_THREADS, sink, monitor)
}

/// How far a scene images job is: its steps done and in all, and what
/// failed so far.
pub(crate) struct ComposeRun<'a> {
    pub done: &'a mut usize,
    pub total: &'a mut usize,
    pub failed: &'a mut Vec<JobFailure>,
    /// The scenes tried, each for what it held: one that failed is not
    /// tried twice for the same clip.
    pub tried: &'a mut Vec<(usize, String)>,
}

impl SceneHandler {
    /// `look` with the graphics `video` reads now: its channel's may have
    /// changed since the job was started (#504).
    fn look_now(
        &self,
        video: VideoProjectId,
        look: &ComposeLook,
    ) -> Result<ComposeLook, RepositoryError> {
        let mut look = look.clone();
        if let Some(video) = self.themes.project(video)? {
            look.graphics = graphics_of(&*self.themes, &*self.channels, &video)?;
        }
        Ok(look)
    }

    /// Makes the clips that wait by the end of a scene images job that
    /// failed before its last pass (#504). The job keeps its own failure: a
    /// clip that fails here says so on its scene.
    pub(crate) fn compose_after(&self, payload: &str) {
        let composed = self.compose_look_of(payload).and_then(|order| {
            let Some((project, plan, look)) = order else {
                return Ok(Composed::Done);
            };
            let run = ComposeRun {
                done: &mut 0,
                total: &mut 0,
                failed: &mut Vec::new(),
                tried: &mut Vec::new(),
            };
            self.compose_waiting_clips(project, plan, &[], &look, &mut None, run)
        });
        if let Err(failure) = composed {
            tracing::warn!("could not compose the scenes left: {}", failure.detail);
        }
    }

    /// Makes every composed clip `plan_id` waits for, those of `first`
    /// before the others: a scene is tried once for what it holds, and one
    /// changed meanwhile is tried again.
    pub(crate) fn compose_waiting_clips(
        &self,
        project: VideoProjectId,
        plan_id: ScenePlanId,
        first: &[usize],
        look: &ComposeLook,
        cx: &mut Option<&mut JobContext>,
        run: ComposeRun<'_>,
    ) -> Result<Composed, JobFailure> {
        let unexpected = |error: RepositoryError| JobFailure::unexpected(error.to_string());
        // The clips still to make that `run.total` counts. All that wait are
        // counted at once, so that one made never reads as all of them.
        let mut counted = 0;
        loop {
            let Some(plan) = self.saved_plan(project, plan_id)? else {
                return Ok(Composed::Stopped);
            };
            let narration = self.narrations.narration(project).map_err(unexpected)?;
            let look = self.look_now(project, look).map_err(unexpected)?;
            let mut next = None;
            let mut waiting = HashSet::new();
            for index in first.iter().copied().chain(0..plan.scenes().len()) {
                let Some(scene) = plan.scenes().get(index) else {
                    continue;
                };
                let within = (project, &self.world);
                let Some(order) =
                    ClipOrder::of(scene, narration.as_ref(), &look, within).map_err(unexpected)?
                else {
                    continue;
                };
                let wanted = (index, order.fingerprint.clone());
                if scene.needs_composing(Some(&order.fingerprint)) && !run.tried.contains(&wanted) {
                    waiting.insert(index);
                    next.get_or_insert(wanted);
                }
            }
            let Some(next) = next else {
                return Ok(Composed::Done);
            };
            let index = next.0;
            run.tried.push(next);
            // Scenes may have changed meanwhile: more wait now, or fewer.
            *run.total = *run.total - counted + waiting.len();
            counted = waiting.len() - 1;
            if cx.as_ref().is_some_and(|cx| cx.should_stop()) {
                return Ok(Composed::Stopped);
            }
            let steps = (*run.done, *run.total);
            match self.compose_clip(project, plan_id, index, &look, cx.as_deref(), steps) {
                Ok(Composed::Done) => {}
                Ok(Composed::Stopped) => return Ok(Composed::Stopped),
                Err(failure)
                    if matches!(failure.kind, JobFailureKind::Files | JobFailureKind::Media) =>
                {
                    run.failed.push(failure)
                }
                Err(failure) => return Err(failure),
            }
            crate::scenes::image_step(cx, run.done, *run.total)?;
        }
    }

    /// Makes the clip composed scene `index` of `plan_id` waits for, in
    /// `look`. A clip that fails fails the scene with the reason and keeps
    /// the clip it had; one stopped leaves the scene *To compose*.
    pub(crate) fn compose_clip(
        &self,
        project: VideoProjectId,
        plan_id: ScenePlanId,
        index: usize,
        look: &ComposeLook,
        cx: Option<&JobContext>,
        (done, total): (usize, usize),
    ) -> Result<Composed, JobFailure> {
        let unexpected = |error: RepositoryError| JobFailure::unexpected(error.to_string());
        let Some(plan) = self.saved_plan(project, plan_id)? else {
            return Ok(Composed::Done);
        };
        let narration = self.narrations.narration(project).map_err(unexpected)?;
        let order = match plan.scenes().get(index) {
            Some(scene) => {
                let within = (project, &self.world);
                ClipOrder::of(scene, narration.as_ref(), look, within).map_err(unexpected)?
            }
            None => None,
        };
        let Some(order) =
            order.filter(|order| plan.scenes()[index].needs_composing(Some(&order.fingerprint)))
        else {
            return Ok(Composed::Done);
        };
        let file = clip_file();
        let path = self.files.path(project, &file);
        match draw_composed(
            self.media.as_ref(),
            self.files.as_ref(),
            &order,
            look.aspect.into(),
            &path,
            &JobMonitor { cx, done, total },
        ) {
            Ok(()) => {}
            Err(ComposeError::Cancelled) => return Ok(Composed::Stopped),
            Err(error) => {
                let kind = match error {
                    ComposeError::Media(_) => JobFailureKind::Media,
                    _ => JobFailureKind::Files,
                };
                let failure = JobFailure::new(
                    kind,
                    format!("scene {} could not be composed: {error}", index + 1),
                );
                if let Some(mut plan) = self.saved_plan(project, plan_id)? {
                    plan.scene_mut(index, bardo_domain::now())
                        .map_err(|error| JobFailure::unexpected(error.to_string()))?
                        .fail(failure.kind);
                    self.plans.save_scene(&plan, index).map_err(unexpected)?;
                }
                return Err(failure);
            }
        }
        // Read again: the user may have changed the scene meanwhile. The
        // clip is kept for what it was made of; a scene that wants
        // another reads *To compose* again.
        let Some(mut plan) = self.saved_plan(project, plan_id)? else {
            crate::proxies::remove_media(self.files.as_ref(), project, &file);
            return Ok(Composed::Done);
        };
        let clip = ComposedClip {
            file: file.clone(),
            fingerprint: order.fingerprint,
            aspect: look.aspect,
            length: order.length,
        };
        let unused = plan
            .add_composed_clip(index, clip, bardo_domain::now())
            .map_err(|error| JobFailure::unexpected(error.to_string()))?;
        if let Err(error) = self.plans.save_scene(&plan, index) {
            crate::proxies::remove_media(self.files.as_ref(), project, &file);
            return Err(unexpected(error));
        }
        if let Some(unused) = unused {
            crate::proxies::remove_media(self.files.as_ref(), project, &unused.file);
        }
        Ok(Composed::Done)
    }
}

/// Asks a running job whether to stop, and shows it the frames written
/// as a share of the step it is on (`done` of `total`).
pub(crate) struct JobMonitor<'a> {
    pub cx: Option<&'a JobContext>,
    pub done: usize,
    pub total: usize,
}

impl Monitor for JobMonitor<'_> {
    fn should_stop(&self) -> bool {
        self.cx.is_some_and(JobContext::should_stop)
    }

    fn progress(&self, fraction: f32) {
        if let Some(cx) = self.cx {
            let done = self.done as u64 * 1000 + (fraction.clamp(0.0, 1.0) * 1000.0) as u64;
            cx.report_progress(bardo_domain::Progress::of(done, self.total as u64 * 1000));
        }
    }
}

/// How a composed clip went.
pub(crate) enum Composed {
    /// Made, or nothing to make.
    Done,
    /// The job was told to stop: the scene still waits.
    Stopped,
}

/// A confirmed dossier entry a value of a composition may name (#473).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryChoice {
    pub id: DossierEntryId,
    pub mark: Mark,
    pub when: Option<String>,
    pub text: String,
    /// Whether its text or *when* holds a digit: offered first.
    pub holds_digit: bool,
}

/// What the Scenes stage knows of its composed scenes (#473): each
/// scene's words to pick cues on, the value check's flags, and the
/// dossier entries a value may name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposedScenesView {
    /// Each scene's words as said, in order (word *k* is a cue's `at`).
    pub words: Vec<Vec<String>>,
    /// Each scene's flagged values, by their place in
    /// [`Composition::values`]; empty with no value check.
    pub flags: Vec<Vec<ValueFlagged>>,
    /// The confirmed entries of the video's dossier, those holding a digit
    /// first; empty unless its dossier uses *Real facts*.
    pub entries: Vec<EntryChoice>,
    /// The decimal mark the video's language writes (`,` for Portuguese),
    /// as the form takes numbers typed; `.` otherwise.
    pub decimal_comma: bool,
}

impl ComposedScenesView {
    /// How many values the value check flags, in every scene.
    pub fn flagged(&self) -> usize {
        self.flags.iter().map(Vec::len).sum()
    }

    pub fn entry(&self, id: DossierEntryId) -> Option<&EntryChoice> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// A cue on word `at` of scene `scene`, as picked on the form.
    pub fn cue_on(&self, scene: usize, at: usize) -> Option<Cue> {
        let word = bardo_domain::fold_word(self.words.get(scene)?.get(at)?);
        // Punctuation alone is no word to enter on.
        (!word.is_empty()).then_some(Cue { at, word })
    }

    /// Whether `cue` still points at its word of scene `scene`: one that
    /// does not asks to be picked again.
    pub fn holds(&self, scene: usize, cue: &Cue) -> bool {
        self.words
            .get(scene)
            .and_then(|words| words.get(cue.at))
            .is_some_and(|word| bardo_domain::fold_word(word) == cue.word)
    }
}

/// One frame of a composed scene, drawn on the computer: what the form's
/// preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    /// Its pixels, RGBA, row by row.
    pub rgba: Vec<u8>,
}

/// What a composed scene's settled frame is drawn from: the form's
/// composition in the video's look, on the scene's words. Drawn off the
/// window's thread with [`ComposedPreview::draw`]; free, and nothing of it
/// leaves the computer.
#[derive(Debug, Clone)]
pub struct ComposedPreview {
    composition: Composition,
    look: ComposeLook,
    words: SceneWords,
    length: Duration,
    /// A form's sample: the title and the line under it, over the
    /// composition's bars.
    opening: Option<(&'static str, &'static str)>,
    /// A posed character's pictures, its mouth closed.
    track: Option<(TrackSource, FoundTrack)>,
}

impl ComposedPreview {
    /// A form's sample (#504), for no scene: `opening` over the bars of
    /// `composition`, in `graphics`.
    pub(crate) fn sample(
        opening: (&'static str, &'static str),
        composition: Composition,
        graphics: Graphics,
        language: ContentLanguage,
        aspect: AspectRatio,
    ) -> Self {
        Self {
            composition,
            look: ComposeLook {
                graphics,
                language,
                aspect,
            },
            words: SceneWords::default(),
            length: Duration::from_secs(6),
            opening: Some(opening),
            track: None,
        }
    }

    /// The character's poses, by their place in the composition, that the
    /// scene has no time to show (#826).
    pub fn poses_left_out(&self) -> Vec<usize> {
        self.composition
            .character()
            .map(|character| poses_left_out(character, &self.words, self.length))
            .unwrap_or_default()
    }

    /// Its frame once every element has settled, at most `side` pixels on
    /// its longest side.
    pub fn draw(&self, side: u32) -> Result<PreviewFrame, String> {
        let timing = entrances(&self.composition.elements(), &self.words, self.length);
        let mut shaper = Shaper::new(self.look.graphics.type_pair).map_err(|e| format!("{e:?}"))?;
        let scene = ComposedScene {
            composition: &self.composition,
            graphics: &self.look.graphics,
            language: self.look.language,
            shape: self.look.aspect.into(),
            entrances: &timing,
        };
        let layout = match self.opening {
            Some((title, subtitle)) => Layout::sample(&scene, title, subtitle, &mut shaper),
            None => Layout::new(&scene, &mut shaper),
        };
        let layout = match (&self.track, self.composition.character()) {
            (Some((source, track)), Some(character)) => {
                let track = track.as_ref().map_err(|missing| missing.to_string())?;
                let texts = !layout.is_bare();
                let figure = source
                    .figure(character, track, texts, scene.shape, &[])
                    .map_err(|error| error.to_string())?;
                layout.with_figure(figure)
            }
            _ => layout,
        };
        let (width, height) = layout.size();
        let mut renderer = Renderer::of(&layout).map_err(|e| format!("{e:?}"))?;
        let last_pose = (self.track.iter())
            .filter_map(|(_, track)| track.as_ref().ok()?.poses.last())
            .map(|pose| pose.at)
            .max()
            .unwrap_or_default();
        let rgba = renderer.draw(&layout.frame(layout.settled_at().max(last_pose)));
        Ok(shrunk(rgba, width, height, side))
    }
}

/// `rgba` (`width` × `height`) made at most `side` pixels on its longest
/// side, each pixel the mean of the square it stands for: whole steps
/// only, so the frame keeps its shape to a pixel.
fn shrunk(rgba: &[u8], width: u32, height: u32, side: u32) -> PreviewFrame {
    let step = width.max(height).div_ceil(side.max(1)).max(1);
    let (w, h) = (width / step, height / step);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for dy in 0..step {
                let row = ((y * step + dy) * width + x * step) as usize * 4;
                for pixel in rgba[row..row + step as usize * 4].as_chunks::<4>().0 {
                    for (total, value) in sum.iter_mut().zip(pixel) {
                        *total += u32::from(*value);
                    }
                }
            }
            let area = step * step;
            out.extend(sum.map(|total| (total / area) as u8));
        }
    }
    PreviewFrame {
        width: w,
        height: h,
        rgba: out,
    }
}

impl Bardo {
    /// What the Scenes stage knows of `plan`'s composed scenes (#473).
    pub(crate) fn composed_scenes_view(
        &self,
        video: &VideoProject,
        plan: Option<&ScenePlan>,
    ) -> Result<ComposedScenesView, RepositoryError> {
        let Some(plan) = plan else {
            return Ok(ComposedScenesView::default());
        };
        let narration = self.narrations.narration(video.id)?;
        let words = plan
            .scenes()
            .iter()
            .map(|scene| said_words(narration.as_ref(), scene))
            .collect();
        let dossier = match video.is_ad() {
            true => None,
            false => self.dossiers.dossier(video.id)?,
        };
        let language = self
            .video_details(video)?
            .map(|details| details.language())
            .unwrap_or_default();
        let flags = plan
            .scenes()
            .iter()
            .map(|scene| {
                let composition = scene
                    .composition()
                    .and_then(|stored| stored.composition())
                    .filter(|_| scene.is_composed_scene());
                match (composition, &dossier) {
                    (Some(composition), Some(dossier)) => {
                        check_values(composition, dossier, language)
                    }
                    _ => Vec::new(),
                }
            })
            .collect();
        let mut entries: Vec<EntryChoice> = dossier
            .as_ref()
            .filter(|dossier| dossier.marks().fact)
            .map(|dossier| {
                dossier
                    .entries()
                    .iter()
                    .filter(|entry| entry.state == EntryState::Confirmed)
                    .map(|entry| EntryChoice {
                        id: entry.id,
                        mark: entry.mark,
                        when: entry.when.clone(),
                        text: entry.text.clone(),
                        holds_digit: holds_digit(&entry.text)
                            || entry.when.as_deref().is_some_and(holds_digit),
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Those holding a digit first, each group in the dossier's order.
        entries.sort_by_key(|entry| !entry.holds_digit);
        Ok(ComposedScenesView {
            words,
            flags,
            entries,
            decimal_comma: bardo_domain::NumberMarks::of(language).decimal == ',',
        })
    }

    /// How many values of `project`'s composed and custom scenes the value
    /// check flags: a warning in the render review, never a lock.
    pub(crate) fn flagged_values(&self, project: VideoProjectId) -> Result<usize, RepositoryError> {
        let Some(video) = self.themes.project(project)? else {
            return Ok(0);
        };
        let plan = self.scene_plans.scene_plan(project)?;
        let custom = match &plan {
            Some(plan) => {
                let names = self.flagged_names(&video, plan)?;
                self.flagged_numbers(&video, plan)? + names.iter().map(Vec::len).sum::<usize>()
            }
            None => 0,
        };
        Ok(self.composed_scenes_view(&video, plan.as_ref())?.flagged() + custom)
    }

    /// Saves `composition` from scene `index`'s form (#473): the scene
    /// turns composed (or stays) and shows it, and its clip is made again,
    /// for free, if what it shows moved. A version's marks are cleared.
    /// What the form saves was read back by the domain, so a refused
    /// composition never reaches here.
    pub fn save_composition(
        &self,
        project: VideoProjectId,
        index: usize,
        composition: Composition,
    ) -> Result<ScenePlan, SceneError> {
        self.set_composed(project, index, Some(composition))
    }

    /// Turns scene `index` composed again (#473), showing the composition
    /// it kept while it was another kind: free, and its drawing, clips and
    /// found media stay for when it turns back.
    pub fn turn_composed(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneError> {
        self.set_composed(project, index, None)
    }

    fn set_composed(
        &self,
        project: VideoProjectId,
        index: usize,
        composition: Option<Composition>,
    ) -> Result<ScenePlan, SceneError> {
        // A job saving a scene meanwhile would be written over.
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy);
        }
        let mut plan = self.own_plan(project)?;
        let changed = plan
            .set_scene_composed(index, composition, bardo_domain::now())
            .map_err(|error| match error {
                bardo_domain::ComposeError::NoSuchScene(index) => {
                    SceneError::SceneNotFound(bardo_domain::NoSuchScene(index))
                }
                bardo_domain::ComposeError::NoComposition => SceneError::NoComposition,
            })?;
        if changed {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_scene(&plan, index)?;
            self.compose_waiting_quietly(project);
        }
        Ok(plan)
    }

    /// Where composed `scene`'s clip is kept, while it has one: what
    /// *Play* opens.
    pub fn composed_clip_path(
        &self,
        project: VideoProjectId,
        scene: &Scene,
    ) -> Option<std::path::PathBuf> {
        scene
            .composed_clip()
            .filter(|_| scene.is_composed_scene())
            .map(|clip| self.files.path(project, &clip.file))
    }

    /// What the form's preview of scene `index` draws `composition` from:
    /// the video's look and the scene's words and length.
    pub fn composed_preview(
        &self,
        project: VideoProjectId,
        index: usize,
        composition: Composition,
    ) -> Result<ComposedPreview, SceneError> {
        let video = self.scenes_project(project)?;
        let plan = self.own_plan(project)?;
        let scene = plan.scene(index)?;
        let narration = self.narrations.narration(project)?;
        let words = scene_words(narration.as_ref(), scene);
        let track = track_of(
            scene,
            &composition,
            (narration.as_ref(), &words),
            (project, &self.world_book),
        )?;
        Ok(ComposedPreview {
            composition,
            look: self.compose_look(&video)?,
            words,
            length: scene.duration(),
            opening: None,
            track,
        })
    }

    /// The graphics `video`'s composed scenes are drawn in: the copy it
    /// keeps once published or exported, else its own settings' (a loose
    /// video, or one that kept them) or its channel's.
    pub fn video_graphics(&self, video: &VideoProject) -> Result<Graphics, RepositoryError> {
        graphics_of(&*self.themes, &*self.channels, video)
    }

    /// The composed scenes of `plan` that wait for their clip (*To
    /// compose*): none yet, or one made for another composition, graphics,
    /// frame shape, language, cue times or length than the scene holds
    /// now. A composition this Bardo cannot read keeps the clip it has.
    pub(crate) fn scenes_to_compose(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<usize>, RepositoryError> {
        Ok(self
            .wanted_fingerprints(video, plan)?
            .into_iter()
            .zip(plan.scenes())
            .enumerate()
            .filter(|(_, (wanted, scene))| scene.needs_composing(wanted.as_deref()))
            .map(|(index, _)| index)
            .collect())
    }

    /// The fingerprint each scene of `plan` wants its composed clip made
    /// for, by what the video holds now: `None` for a scene that is not
    /// composed or whose composition this Bardo cannot read.
    pub(crate) fn wanted_fingerprints(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<Option<String>>, RepositoryError> {
        if !plan.scenes().iter().any(|scene| scene.is_composed_scene()) {
            return Ok(vec![None; plan.scenes().len()]);
        }
        let graphics = self.video_graphics(video)?;
        let aspect = self.video_format(video)?.aspect();
        let language = self
            .video_details(video)?
            .map(|details| details.language())
            .unwrap_or_default();
        let narration = self.narrations.narration(video.id)?;
        let look = ComposeLook {
            graphics,
            language,
            aspect,
        };
        plan.scenes()
            .iter()
            .map(|scene| {
                let within = (video.id, &self.world_book);
                Ok(ClipOrder::of(scene, narration.as_ref(), &look, within)?
                    .map(|order| order.fingerprint))
            })
            .collect()
    }

    /// Whether composed scenes of `project` wait for their clip: the
    /// render waits for them, as it does for an end card (ADR-0044 point
    /// 5).
    pub(crate) fn scenes_wait_to_compose(
        &self,
        project: VideoProjectId,
    ) -> Result<bool, RepositoryError> {
        let Some(video) = self.themes.project(project)? else {
            return Ok(false);
        };
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(false);
        };
        Ok(!self.scenes_to_compose(&video, &plan)?.is_empty())
    }

    /// What `video`'s composed clips are drawn in now.
    pub(crate) fn compose_look(
        &self,
        video: &VideoProject,
    ) -> Result<ComposeLook, RepositoryError> {
        Ok(ComposeLook {
            graphics: self.video_graphics(video)?,
            language: self
                .video_details(video)?
                .map(|details| details.language())
                .unwrap_or_default(),
            aspect: self.video_format(video)?.aspect(),
        })
    }

    /// Starts composing every composed scene of `project` that waits for
    /// its clip, unless one of its scene jobs runs (that job composes
    /// them). Free: no key, budget or consent. `None` when nothing waits
    /// or a job runs.
    pub fn compose_waiting(&self, project: VideoProjectId) -> Result<Option<JobId>, SceneError> {
        if self.scenes_busy(project) {
            return Ok(None);
        }
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(None);
        };
        let video = self.scenes_project(project)?;
        // A composition this Bardo cannot read waits for a newer one: no
        // job is started for it.
        let readable = |index: &usize| {
            plan.scenes()[*index]
                .composition()
                .and_then(|stored| stored.composition())
                .is_some()
        };
        if !self.scenes_to_compose(&video, &plan)?.iter().any(readable) {
            return Ok(None);
        }
        Ok(Some(self.compose_scenes(&plan, &video, Vec::new())?))
    }

    /// [`Bardo::compose_waiting`] where nothing waits for its answer: what
    /// went wrong is noted, and the user composes from the stage. What a
    /// custom scene waits to be filmed for starts with it (#741): the same
    /// changes leave both behind.
    pub(crate) fn compose_waiting_quietly(&self, project: VideoProjectId) {
        if let Err(error) = self.compose_waiting(project) {
            tracing::warn!("could not start composing scenes: {error}");
        }
        // A composing job that just started films what is left as it ends.
        self.film_waiting_quietly(project);
        // So do the names of 3D scenes (#735), which no Blender writes.
        self.name_waiting_quietly(project);
    }
}

#[cfg(test)]
pub(crate) mod tests;
