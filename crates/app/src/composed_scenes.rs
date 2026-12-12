//! Composed scenes (#472, #503, docs/spec/composed-scenes.md, ADR-0057):
//! the graphics a video's composed scenes are drawn in, which of them wait
//! for their clip (*To compose*), and making those clips: drawn on the
//! computer, free, with no key, budget or consent, in the scene images
//! job.

use std::path::Path;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AspectRatio, ComposedClip, Composition, ContentLanguage, FrameShape, Graphics, JobFailure,
    JobFailureKind, JobId, Narration, RepositoryError, Scene, ScenePlan, ScenePlanId, SceneWords,
    VideoCodec, VideoProject, VideoProjectId, entrances,
};
use bardo_media::MediaEngine;
use bardo_media::composed::{
    ComposeError, ComposedScene, Layout, MAX_THREADS, RenderError, Shaper, draw_clip,
};
use bardo_media::ffmpeg::Monitor;
use serde::{Deserialize, Serialize};

use crate::jobs::JobContext;
use crate::scenes::SceneHandler;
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

/// What a composed clip is made of.
pub(crate) struct ClipOrder {
    pub composition: Composition,
    pub look: ComposeLook,
    pub words: SceneWords,
    pub length: Duration,
    /// What the scene wants its clip made for.
    pub fingerprint: String,
}

impl ClipOrder {
    /// What `scene` is drawn from in `look`, if it is a composed scene
    /// this Bardo reads.
    pub(crate) fn of(
        scene: &Scene,
        narration: Option<&Narration>,
        look: &ComposeLook,
    ) -> Option<Self> {
        let composition = scene
            .composition()
            .and_then(|stored| stored.composition())
            .filter(|_| scene.is_composed_scene())?;
        let words = scene_words(narration, scene);
        let fingerprint =
            scene.wanted_fingerprint(&look.graphics, look.aspect, look.language, &words)?;
        Some(ClipOrder {
            composition: composition.clone(),
            look: look.clone(),
            words,
            length: scene.duration(),
            fingerprint,
        })
    }
}

/// Draws `order` in `shape` into the file at `destination` with `media`.
/// Only the frames' pixels reach the sidecar. Software H.264, so a clip is
/// the same on every machine.
pub(crate) fn draw_composed(
    media: &dyn MediaEngine,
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
    let encoder = media.encoders()?.software(VideoCodec::H264)?;
    let sink = media.composed_writer(destination, layout.size(), encoder)?;
    draw_clip(&layout, order.length, MAX_THREADS, sink, monitor)
}

impl SceneHandler {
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
        let Some(order) = plan
            .scenes()
            .get(index)
            .and_then(|scene| ClipOrder::of(scene, narration.as_ref(), look))
            .filter(|order| plan.scenes()[index].needs_composing(Some(&order.fingerprint)))
        else {
            return Ok(Composed::Done);
        };
        let file = clip_file();
        let path = self.files.path(project, &file);
        match draw_composed(
            self.media.as_ref(),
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
                if let Some(mut plan) = self.saved_plan(project, plan_id)? {
                    plan.scene_mut(index, SystemTime::now())
                        .map_err(|error| JobFailure::unexpected(error.to_string()))?
                        .fail(kind);
                    self.plans.save_scene(&plan, index).map_err(unexpected)?;
                }
                return Err(JobFailure::new(
                    kind,
                    format!("scene {} could not be composed: {error}", index + 1),
                ));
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
            .add_composed_clip(index, clip, SystemTime::now())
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
struct JobMonitor<'a> {
    cx: Option<&'a JobContext>,
    done: usize,
    total: usize,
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

impl Bardo {
    /// The graphics `video`'s composed scenes are drawn in: the copy it
    /// keeps once published or exported, else its own settings' (a loose
    /// video, or one that kept them) or its channel's.
    pub fn video_graphics(&self, video: &VideoProject) -> Result<Graphics, RepositoryError> {
        if let Some(pinned) = self.themes.pinned_graphics(video.id)? {
            return Ok(pinned);
        }
        Ok(self
            .video_details(video)?
            .map(|details| details.graphics())
            .unwrap_or_default())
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
        Ok(plan
            .scenes()
            .iter()
            .map(|scene| {
                let words = scene_words(narration.as_ref(), scene);
                scene.wanted_fingerprint(&graphics, aspect, language, &words)
            })
            .collect())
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
    /// went wrong is noted, and the user composes from the stage.
    pub(crate) fn compose_waiting_quietly(&self, project: VideoProjectId) {
        if let Err(error) = self.compose_waiting(project) {
            tracing::warn!("could not start composing scenes: {error}");
        }
    }
}

#[cfg(test)]
mod tests;
