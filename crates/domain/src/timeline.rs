//! The editor's timeline (PRD stories 56, 57): one video track of pictures
//! back to back and the narration on its audio track. The rough cut is
//! built from the scene plan: each scene shows its clip, or its still image
//! when it has no clip, for as long as its stretch of narration lasts.
//!
//! Every cut sits on a frame boundary of [`FPS`], so clips placed back to
//! back never drift from the narration however many there are.
//!
//! The video track is magnetic: its clips always run back to back from the
//! start, so a cut never leaves a black gap, and removing or reordering a
//! clip moves the ones after it. Audio items sit where they are put, never
//! overlapping on their track, with silence between them. The user's cuts
//! (`crate::Edit`) change a timeline; a saved one ([`SavedTimeline`])
//! remembers them against the scene plan and narration they were made on.
//!
//! The timeline also carries its mix (`crate::Mix`): each audio lane's
//! level, mute and solo, the music's ducking under the narration, and each
//! audio item's fades; and its captions (`crate::Captions`), which show
//! wherever the cut plays the words they caption.
//!
//! And it carries its framing (`crate::Framing`): the shape of the frame
//! it is cut for, and how each clip fills it.
//!
//! Besides the scenes and the narration, the user places the project's
//! imported media (`crate::MediaAsset`, stories 40, 41) on it: audio on the
//! music and SFX tracks, footage on the video track between the scenes.
//!
//! A highlight's cut (#708) is made on its piece (`crate::HighlightPiece`)
//! and its words instead: stretches of the piece on the video track, and a
//! voice track that is never edited but read off them. Each stretch plays
//! its own sound, and the voice waits while anything else is shown. Such a
//! cut is **tied**: what is done to a stretch's voice is done to the
//! stretch, and everything on its video track lasts whole frames, so the
//! picture and the voice cannot part.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::commentary_cut::stretches_of;
use crate::part_cut::CutPart;
use crate::{
    AspectRatio, AudioLane, CaptionHighlight, CaptionStyle, Captions, CommentaryExcerptId,
    DepthFit, Dub, DuckEnvelope, Edge, ExcerptSound, Finish, Framing, HighlightPiece,
    HighlightPieceId, MediaAsset, MediaKind, Mix, Motion, MotionDefault, MotionKind, NarratedPart,
    Narration, NarrationId, PartPlace, PlayedTransition, ProfileId, ReadWord, RepositoryError,
    SavedCaptions, Scene, ScenePlan, ScenePlanId, ShotWindows, SourceRange, Touches, Transition,
    VideoProjectId,
};

/// The timeline's frame rate.
pub const FPS: u32 = 30;

const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// The start of frame `frame`. Rounded down to the nanosecond, so the frame
/// a time falls in is always the one it was made from.
pub fn frame_time(frame: u64) -> Duration {
    let nanos = u128::from(frame) * NANOS_PER_SECOND / u128::from(FPS);
    Duration::from_nanos(nanos as u64)
}

/// The frame shown at `time`.
pub fn frame_at(time: Duration) -> u64 {
    // A time made by `frame_time` lands a hair short of its frame's exact
    // start; the nanosecond of slack puts it back in that frame.
    ((time.as_nanos() + 1) * u128::from(FPS) / NANOS_PER_SECOND) as u64
}

/// The frame boundary nearest `time`.
pub fn nearest_frame(time: Duration) -> u64 {
    ((time.as_nanos() * u128::from(FPS) + NANOS_PER_SECOND / 2) / NANOS_PER_SECOND) as u64
}

/// `time` as an editor timecode, `HH:MM:SS:FF`.
pub fn timecode(time: Duration) -> String {
    let frame = frame_at(time);
    let fps = u64::from(FPS);
    let seconds = frame / fps;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        frame % fps
    )
}

/// What a stretch of the video track shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSource {
    /// A video clip in the project folder.
    Clip {
        file: String,
        /// How long it plays: as asked of the model that made it, or as
        /// probed for imported footage; longer for a clip played slowed.
        length: Duration,
        /// The file's own length, when the clip plays slowed to last
        /// `length` (a scene's stretched clip, #260). Every time on the
        /// timeline is in the time it plays; only what reads the file
        /// turns it into the file's.
        stretched_from: Option<Duration>,
        /// Where in the file the clip's own time starts, in the file's
        /// time: a found scene's in point (#444); zero for every other
        /// clip. `length` and `stretched_from` count from here.
        from: Duration,
    },
    /// A still image in the project folder, shown for the whole stretch.
    Still(String),
    /// Nothing to show yet: the scene has no image.
    Missing,
}

impl VideoSource {
    /// The last moment of a clip there is still a frame to read from, in
    /// its own time: a clip made at 24 frames a second has its last one
    /// 42 ms before its end. `None` for what has no end.
    pub fn last_frame(&self) -> Option<Duration> {
        const LAST: Duration = Duration::from_millis(45);
        match self {
            VideoSource::Clip {
                length,
                stretched_from,
                ..
            } => {
                // Slowed, its frames last longer.
                let slowed = stretched_from
                    .filter(|from| !from.is_zero() && from < length)
                    .map_or(1., |from| length.as_secs_f64() / from.as_secs_f64());
                Some(length.saturating_sub(LAST.mul_f64(slowed)))
            }
            VideoSource::Still(_) | VideoSource::Missing => None,
        }
    }

    /// What `scene` shows: its clip, or its still image when it has no clip
    /// or its clip animates an image the scene no longer shows. A scene
    /// Bardo composes from a product image (#278) shows that picture and
    /// nothing else, whatever drawn image or clip it still holds; a found
    /// scene (#444) its found picture, or its footage from the in point,
    /// slowed within its stretch limit when it is shorter than the scene.
    pub fn of(scene: &Scene) -> VideoSource {
        if let Some(found) = scene.found().filter(|_| scene.is_found()) {
            return match found.footage {
                None => VideoSource::Still(found.file.clone()),
                Some(_) => {
                    let left = found.left();
                    let length = found.played_over(scene.duration());
                    VideoSource::Clip {
                        file: found.file.clone(),
                        length,
                        stretched_from: (length > left).then_some(left),
                        from: found.in_point,
                    }
                }
            };
        }
        // A composed scene (#472) plays the clip Bardo made for it, from its
        // start; until there is one it shows nothing.
        if scene.is_composed_scene() {
            return match scene.composed_clip() {
                Some(clip) => VideoSource::Clip {
                    file: clip.file.clone(),
                    length: clip.length,
                    stretched_from: None,
                    from: Duration::ZERO,
                },
                None => VideoSource::Missing,
            };
        }
        // So does a 3D scene (#735) with the clip Blender drew.
        if scene.is_three_d_scene() {
            return match scene.three_d().and_then(crate::StoredThreeDScene::clip) {
                Some(clip) => VideoSource::Clip {
                    file: clip.file.clone(),
                    length: clip.length(),
                    stretched_from: None,
                    from: Duration::ZERO,
                },
                None => VideoSource::Missing,
            };
        }
        // So does a custom scene (#741) with the clip a browser filmed of
        // its page.
        if scene.is_custom_scene() {
            return match scene.custom().and_then(crate::StoredCustomScene::clip) {
                Some(clip) => VideoSource::Clip {
                    file: clip.file.clone(),
                    length: clip.length(),
                    stretched_from: None,
                    from: Duration::ZERO,
                },
                None => VideoSource::Missing,
            };
        }
        if scene.shows_composed_shot() {
            return match scene.picture() {
                Some(file) => VideoSource::Still(file.to_owned()),
                None => VideoSource::Missing,
            };
        }
        match (scene.clip(), scene.image()) {
            // A clip of the product in use plays once the user checked it
            // (#279); until then the checked still does.
            (Some(clip), _) if !scene.is_clip_stale() && scene.clip_checked() => {
                let length = clip.played_over(scene.duration());
                VideoSource::Clip {
                    file: clip.file.clone(),
                    length,
                    stretched_from: (length > clip.recorded()).then(|| clip.recorded()),
                    from: Duration::ZERO,
                }
            }
            (_, Some(image)) => VideoSource::Still(image.file.clone()),
            _ => VideoSource::Missing,
        }
    }

    /// Where in the file a clip's own time starts (#444); zero for
    /// anything else.
    pub fn from(&self) -> Duration {
        match self {
            VideoSource::Clip { from, .. } => *from,
            _ => Duration::ZERO,
        }
    }

    /// The file in the project folder, if there is one.
    pub fn file(&self) -> Option<&str> {
        match self {
            VideoSource::Clip { file, .. } | VideoSource::Still(file) => Some(file),
            VideoSource::Missing => None,
        }
    }
}

/// One stretch of the video track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoItem {
    /// The scene or footage it shows.
    pub picture: Picture,
    pub source: VideoSource,
    /// Where in the clip it starts. A still has no time of its own: its
    /// start only moves on a split, so the pieces of a still that gets
    /// animated later play on from each other.
    pub start: Duration,
    /// Where it starts on the timeline.
    pub at: Duration,
    pub duration: Duration,
    /// How its picture fills a frame of another shape.
    pub framing: Framing,
    /// How the picture goes into it from the item before, as the user set
    /// it; `None` for a cut. The first item has none to play.
    pub transition: Option<Transition>,
    /// How the view moves over its picture while it shows; played on
    /// stills only ([`VideoItem::played_motion`]).
    pub motion: Option<Motion>,
    /// Kept as it is (#445): conformed by the cut's finish, never graded.
    pub kept_as_is: bool,
    /// The commentary excerpt it plays (#479). A clip keeps it while its
    /// file is on another basis, where it says nothing.
    pub excerpt: Option<CommentaryExcerptId>,
    /// What that excerpt sounds like (#752); as every clip of it.
    pub sound: ExcerptSound,
}

impl VideoItem {
    pub fn end(&self) -> Duration {
        self.at + self.duration
    }

    /// The scene it shows, by index in the scene plan; `None` for footage.
    pub fn scene(&self) -> Option<usize> {
        match self.picture {
            Picture::Scene(scene) => Some(scene),
            Picture::Footage(_) | Picture::Piece | Picture::Narrated(_) => None,
        }
    }

    /// Whether it is a stretch of a highlight's piece.
    pub fn is_piece(&self) -> bool {
        self.picture == Picture::Piece
    }

    /// How its picture fills a frame of `aspect`: only 9:16 applies its
    /// framing. A 16:9 frame shows every picture whole: a wide one fills
    /// it, and a tall one (a Short's scene, or vertical footage) gets bars.
    pub fn framing_in(&self, aspect: AspectRatio) -> Framing {
        match aspect {
            AspectRatio::Landscape => Framing::Fit,
            AspectRatio::Vertical => self.framing,
        }
    }

    /// Its motion, when its picture is a still: a clip has its own motion,
    /// and black has none to show.
    pub fn played_motion(&self) -> Option<Motion> {
        self.motion
            .filter(|_| matches!(self.source, VideoSource::Still(_)))
    }

    /// Whether it shows a still picture.
    pub fn is_still(&self) -> bool {
        matches!(self.source, VideoSource::Still(_))
    }

    /// Whether its source plays through time (a clip), so cutting into it
    /// moves where in the source it starts.
    pub fn has_source_time(&self) -> bool {
        matches!(self.source, VideoSource::Clip { .. })
    }

    /// Where playing starts in the source: never past the clip's last
    /// frame, which a piece cut beyond the clip's end holds.
    pub fn source_start(&self) -> Duration {
        match &self.source {
            VideoSource::Clip { .. } => {
                self.start.min(self.source.last_frame().unwrap_or_default())
            }
            _ => self.start,
        }
    }

    /// Imported footage, whole (to its last full frame), filling a 9:16
    /// frame from the middle. `None` for an asset that is not video or is
    /// shorter than a frame.
    pub fn footage(asset: &MediaAsset) -> Option<VideoItem> {
        let duration = frame_time(frame_at(asset.duration));
        (asset.kind == MediaKind::Video && duration >= min_length()).then(|| VideoItem {
            picture: Picture::Footage(asset.file.clone()),
            source: VideoSource::Clip {
                file: asset.file.clone(),
                length: asset.duration,
                stretched_from: None,
                from: Duration::ZERO,
            },
            start: Duration::ZERO,
            at: Duration::ZERO,
            duration,
            framing: Framing::default(),
            transition: None,
            motion: None,
            kept_as_is: false,
            excerpt: None,
            sound: ExcerptSound::default(),
        })
    }
}

/// One stretch of an audio track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioItem {
    /// The audio file in the project folder.
    pub file: String,
    /// Where in the file it starts.
    pub start: Duration,
    /// Where it starts on the timeline.
    pub at: Duration,
    pub duration: Duration,
    /// How long the whole file is: no item plays past its end.
    pub length: Duration,
    /// How long it takes to come up from silence, and to go back down to
    /// it, as the user set them.
    pub fade_in: Duration,
    pub fade_out: Duration,
}

impl AudioItem {
    pub fn end(&self) -> Duration {
        self.at + self.duration
    }

    /// The fades it plays with: as set, cut short where the item is now
    /// shorter than they are (the fade-in first).
    pub fn fades(&self) -> (Duration, Duration) {
        let fade_in = self.fade_in.min(self.duration);
        (fade_in, self.fade_out.min(self.duration - fade_in))
    }
}

/// The shortest an item can be: one frame. A cut that would leave less is
/// not made.
pub fn min_length() -> Duration {
    frame_time(1)
}

/// Where a caption shows on the timeline: one stretch of it the cut plays.
/// A caption over a cut shows in two stretches; one cut away, in none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptionSpan {
    /// The caption, by index in `Captions::lines`.
    pub index: usize,
    pub at: Duration,
    pub duration: Duration,
    /// Where in the narration file the stretch starts.
    pub from: Duration,
}

impl CaptionSpan {
    pub fn end(&self) -> Duration {
        self.at + self.duration
    }
}

/// A video project's edit: the video track, the three audio tracks, the
/// mix, the captions and the frame's shape. Two timelines are equal when
/// their cuts are: where the performed clips belong is read with the cut,
/// not part of it.
#[derive(Debug, Clone)]
pub struct Timeline {
    pub(crate) video: Vec<VideoItem>,
    pub(crate) narration: Vec<AudioItem>,
    pub(crate) music: Vec<AudioItem>,
    pub(crate) sfx: Vec<AudioItem>,
    pub(crate) mix: Mix,
    pub(crate) captions: Captions,
    pub(crate) aspect: AspectRatio,
    /// How every picture of the cut is graded (#445).
    pub(crate) finish: Finish,
    /// What the user picked for shots of the piece, where a stretch of it
    /// follows who speaks (#710); every stretch that plays a shot takes its
    /// window from the same pick.
    pub(crate) windows: ShotWindows,
    /// A highlight's text and rhythm (#713).
    pub(crate) touches: Touches,
    /// Where the project's performed clips belong in the narration
    /// (`crate::PerformedPlace`): not saved with the cut, read with it.
    pub(crate) performed: Vec<crate::PerformedPlace>,
    /// The files on the basis of commentary or criticism (#479), whose
    /// clips play excerpts: read with the declarations, not saved.
    pub(crate) commentary: Vec<String>,
    /// Those of them that have a sound (#752): read with the files.
    pub(crate) sounding: Vec<String>,
    /// The plan's end card (#281), by scene index: no caption shows
    /// while it is on screen. Read with the plan, not saved.
    pub(crate) card: Option<usize>,
    /// The files of the highlight's piece this is a cut of, which its
    /// picture and voice are tied over; `None` for a cut of scenes. Read
    /// with the cut, not saved.
    pub(crate) piece: Option<CutPiece>,
    /// Which reading of each narrated part it took (#715), by file.
    pub(crate) taken: Vec<(PartPlace, String)>,
}

/// What a tied cut needs of its piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CutPiece {
    pub picture: String,
    pub voice: String,
    pub length: Duration,
    /// What the highlight is of it.
    pub stretch: SourceRange,
    /// Its strongest line.
    pub strongest: Option<SourceRange>,
    /// The other lines that carry it.
    pub strong: Arc<[SourceRange]>,
    pub words: Arc<[ReadWord]>,
    /// Where something other than speech is heard: laughter, say.
    pub sounds: Arc<[SourceRange]>,
    /// What a narrator says before it or after it (#715).
    pub parts: Vec<CutPart>,
    /// The dub its voice is, when it is one (#718).
    pub dub: Option<Arc<Dub>>,
}

impl CutPiece {
    fn of(piece: &HighlightPiece) -> CutPiece {
        CutPiece {
            picture: piece.picture.clone(),
            voice: piece.voice.clone(),
            length: piece.length,
            stretch: piece.stretch,
            strongest: piece.strongest,
            strong: piece.strong.as_slice().into(),
            words: piece.words.as_slice().into(),
            sounds: piece.sounds.as_slice().into(),
            parts: Vec::new(),
            dub: piece.dub.clone().map(Arc::new),
        }
    }

    pub(crate) fn source(&self) -> VideoSource {
        VideoSource::Clip {
            file: self.picture.clone(),
            length: self.length,
            stretched_from: None,
            from: Duration::ZERO,
        }
    }
}

/// How long the voice takes to cross from one stretch of a piece to the
/// next, half on each side of the cut: too short to hear, long enough that
/// a cut makes no click.
pub const VOICE_CROSSOVER: Duration = Duration::from_millis(10);

impl PartialEq for Timeline {
    fn eq(&self, other: &Self) -> bool {
        let Timeline {
            video,
            narration,
            music,
            sfx,
            mix,
            captions,
            aspect,
            finish,
            windows,
            touches,
            performed: _,
            commentary: _,
            sounding: _,
            card: _,
            piece: _,
            taken: _,
        } = self;
        *video == other.video
            && *narration == other.narration
            && *music == other.music
            && *sfx == other.sfx
            && *mix == other.mix
            && *captions == other.captions
            && *aspect == other.aspect
            && *finish == other.finish
            && *windows == other.windows
            && *touches == other.touches
    }
}

impl Eq for Timeline {}

impl Timeline {
    /// The first cut of a project: every scene of `plan` in order, each at
    /// its own times (moved to the nearest frame), showing its clip, or its
    /// still image when it has no clip or its clip animates an image the
    /// scene no longer shows. The video runs as long as the narration, or
    /// as the scenes when they run longer; the last scene fills to the
    /// end. Scenes too short to fill a frame are left out, and the scene
    /// before them runs on. The narration's words come captioned
    /// (`crate::caption_lines`), in the default style. The cut is in
    /// `aspect` (the project's format), each clip filling the other shape
    /// from the middle.
    ///
    /// An ad's end card (#281), its last scene, stays on until
    /// [`crate::END_CARD_TAIL`] after the narration's last word, and at
    /// least [`crate::END_CARD_MIN`] from its start: the cut ends there.
    pub fn rough_cut(plan: &ScenePlan, narration: &Narration, aspect: AspectRatio) -> Timeline {
        let card = plan.end_card();
        let end_frame = match card {
            Some(index) => {
                let last_word = narration
                    .words()
                    .map(|(_, timing)| timing.end)
                    .max()
                    .unwrap_or(narration.duration);
                let start = frame_time(nearest_frame(plan.scenes()[index].start));
                // Never before the narration's file ends: its silence
                // after the last word would play over black.
                nearest_frame(crate::end_card_end(start, last_word))
                    .max(nearest_frame(narration.duration))
            }
            None => plan
                .scenes()
                .iter()
                .map(|scene| nearest_frame(scene.end))
                .chain([nearest_frame(narration.duration)])
                .max()
                .unwrap_or(0),
        };
        let mut starts: Vec<(usize, u64)> = Vec::new();
        for (index, scene) in plan.scenes().iter().enumerate() {
            let start = if starts.is_empty() {
                0
            } else {
                nearest_frame(scene.start)
            };
            if start >= end_frame {
                break;
            }
            match starts.last_mut() {
                // Same frame as the scene before: it never shows.
                Some((last, last_start)) if *last_start == start => *last = index,
                _ => starts.push((index, start)),
            }
        }
        // A follow-on whose scene before changed shows its still (#446).
        let shown = plan.shown_sources();
        let video = starts
            .iter()
            .enumerate()
            .map(|(position, &(index, start))| {
                let end = starts
                    .get(position + 1)
                    .map_or(end_frame, |&(_, next)| next);
                let at = frame_time(start);
                VideoItem {
                    picture: Picture::Scene(index),
                    source: shown[index].clone(),
                    start: Duration::ZERO,
                    at,
                    duration: frame_time(end) - at,
                    framing: Framing::default(),
                    transition: None,
                    motion: None,
                    kept_as_is: false,
                    excerpt: None,
                    sound: ExcerptSound::default(),
                }
            })
            .collect();
        let captions = captions_of(narration);
        let narration = vec![AudioItem {
            file: narration.audio_file.clone(),
            start: Duration::ZERO,
            at: Duration::ZERO,
            duration: narration.duration,
            length: narration.duration,
            fade_in: Duration::ZERO,
            fade_out: Duration::ZERO,
        }];
        Timeline {
            video,
            narration,
            music: Vec::new(),
            sfx: Vec::new(),
            mix: Mix::default(),
            captions,
            aspect,
            finish: Finish::None,
            windows: ShotWindows::new(),
            touches: Touches::default(),
            performed: Vec::new(),
            commentary: Vec::new(),
            sounding: Vec::new(),
            card,
            piece: None,
            taken: Vec::new(),
        }
    }

    /// The first cut of a highlight (#708): its stretch of `piece`, picture
    /// and voice, in `aspect`. The words of the whole piece come captioned,
    /// those of the spare seconds apart from the highlight's own, so a
    /// caption never shows words the cut does not play and an end moved
    /// out into them finds its captions there. Its window follows who
    /// speaks (#710), and stays in the middle while nobody was looked for.
    pub fn highlight_cut(piece: &HighlightPiece, aspect: AspectRatio) -> Timeline {
        let start = piece
            .stretch
            .start
            .min(piece.length.saturating_sub(min_length()));
        let wanted = nearest_frame(piece.stretch.end.saturating_sub(start));
        let room = frame_at(piece.length - start);
        let cut_piece = CutPiece::of(piece);
        let video = vec![VideoItem {
            picture: Picture::Piece,
            source: cut_piece.source(),
            start,
            at: Duration::ZERO,
            duration: frame_time(wanted.min(room).max(1)),
            framing: Framing::Follow,
            transition: None,
            motion: None,
            kept_as_is: false,
            excerpt: None,
            sound: ExcerptSound::default(),
        }];
        let mut timeline = Timeline {
            video,
            narration: Vec::new(),
            music: Vec::new(),
            sfx: Vec::new(),
            mix: Mix::default(),
            captions: captions_of_piece(piece),
            aspect,
            finish: Finish::None,
            windows: ShotWindows::new(),
            touches: Touches::default(),
            performed: Vec::new(),
            commentary: Vec::new(),
            sounding: Vec::new(),
            card: None,
            piece: Some(cut_piece),
            taken: Vec::new(),
        };
        timeline.relayout();
        timeline
    }

    /// This timeline with its captions in `style` (a channel's default, for
    /// a new cut).
    pub fn with_caption_style(mut self, style: CaptionStyle) -> Timeline {
        self.captions.style = style;
        self
    }

    /// This timeline with its captions lighting the spoken word in
    /// `highlight` (a channel's default, for a new cut).
    pub fn with_caption_highlight(mut self, highlight: CaptionHighlight) -> Timeline {
        self.captions.highlight = highlight;
        self
    }

    /// This timeline with its captions shown or not (a highlight's options,
    /// for a new cut).
    pub fn with_captions_shown(mut self, shown: bool) -> Timeline {
        self.captions.shown = shown;
        self
    }

    /// This timeline with every stretch of its piece framed so (a
    /// highlight's options, for a new cut).
    pub fn with_piece_framing(mut self, framing: Framing) -> Timeline {
        for item in &mut self.video {
            if item.shows_piece() {
                item.framing = framing;
            }
        }
        self
    }

    /// This timeline with each scene's motion from `default` (a channel's,
    /// for a new cut): the scene at each place of the video track gets the
    /// pattern's motion for that place. Footage keeps none. Depth goes only
    /// where `plan`'s still holds it (#480).
    pub fn with_motion(mut self, default: MotionDefault, plan: &ScenePlan) -> Timeline {
        for (position, item) in self.video.iter_mut().enumerate() {
            if let Some(scene) = item.scene() {
                let holds = plan
                    .scenes()
                    .get(scene)
                    .is_some_and(|scene| scene.depth_fit() == DepthFit::Holds);
                item.motion = default
                    .at(position)
                    .map(|motion| motion.with_depth(motion.depth && holds));
            }
        }
        self
    }

    /// This timeline with every composed scene of `plan` (#278) shown
    /// whole and moving by a zoom only. A composed picture keeps the
    /// product inside what a zoom shows ([`crate::shot_room`]), but a pan
    /// would carry it out of the frame or under the captions, and a
    /// window of another shape would cut it: a pan becomes a zoom in of
    /// the same strength, and the picture is fitted to the frame, which
    /// a picture composed in the frame's own shape fills exactly. It never
    /// has depth (#480), which would bend the product.
    pub fn with_composed_whole(mut self, plan: &ScenePlan) -> Timeline {
        for item in &mut self.video {
            let composed = item
                .scene()
                .and_then(|scene| plan.scenes().get(scene))
                .is_some_and(Scene::shows_composed_shot);
            // A composed scene's clip is drawn in the plan's shape and
            // shown whole too (#472), and so is a custom scene's (#741)
            // and a 3D scene's (#735).
            let drawn_whole = item
                .scene()
                .and_then(|scene| plan.scenes().get(scene))
                .is_some_and(|scene| scene.is_only_a_clip());
            if composed || drawn_whole {
                item.framing = Framing::Fit;
            }
            // The end card holds still: its text is read, not toured; a
            // composed scene's clip moves by itself and takes no motion
            // on stills (#503).
            if drawn_whole || (item.scene().is_some() && item.scene() == self.card) {
                item.motion = None;
                continue;
            }
            let panned = item.motion.filter(|motion| {
                composed && !matches!(motion.kind, MotionKind::ZoomIn | MotionKind::ZoomOut)
            });
            if let Some(motion) = panned {
                item.motion = Some(motion.with_kind(MotionKind::ZoomIn));
            }
            if composed {
                item.motion = item.motion.map(|motion| motion.with_depth(false));
            }
        }
        self
    }

    /// This timeline in `finish` (a channel's default, or the finish a cut
    /// left behind had, for a new cut).
    pub fn with_finish(mut self, finish: Finish) -> Timeline {
        self.finish = finish;
        self
    }

    /// This timeline cut for `aspect` (the shape a cut left behind had, for
    /// the one replacing it).
    pub fn with_aspect(mut self, aspect: AspectRatio) -> Timeline {
        self.aspect = aspect;
        self
    }

    /// The timeline `saved` keeps, on the scenes of `plan` as they are now
    /// (a scene's new image shows where its old one did) and the project's
    /// imported `media`. `None` when it was cut on another scene plan or
    /// narration, plays media the project does not have, or does not hold
    /// together: the editor then starts over from the rough cut. A cut
    /// saved before captions existed gets them from the narration's words.
    pub fn restore(
        saved: &SavedTimeline,
        plan: &ScenePlan,
        narration: &Narration,
        media: &[MediaAsset],
    ) -> Option<Self> {
        let made_on = CutBasis::Plan {
            scene_plan: plan.id,
            narration: narration.id,
        };
        if saved.basis != made_on
            || saved
                .narration_items
                .iter()
                .any(|item| item.file != narration.audio_file)
        {
            return None;
        }
        let shown = plan.shown_sources();
        let mut timeline =
            Self::restored(
                saved,
                captions_of(narration),
                media,
                |picture| match picture {
                    Picture::Scene(scene) => {
                        Some(shown.get(*scene).cloned().unwrap_or(VideoSource::Missing))
                    }
                    Picture::Footage(_) | Picture::Piece | Picture::Narrated(_) => None,
                },
            )?;
        timeline.narration = saved
            .narration_items
            .iter()
            .map(|item| item.restored(narration.duration))
            .collect();
        timeline.card = plan.end_card();
        timeline.relayout();
        timeline.holds_together().then_some(timeline)
    }

    /// The highlight's cut `saved` keeps, on its `piece` and the project's
    /// imported `media`, playing the voice the piece has now and its
    /// narrated `parts` as they were last read. `None` when it was cut on
    /// another piece or on scenes, plays media the project does not have, or
    /// does not hold together.
    pub fn restore_highlight(
        saved: &SavedTimeline,
        piece: &HighlightPiece,
        parts: &[NarratedPart],
        media: &[MediaAsset],
    ) -> Option<Self> {
        if saved.basis != (CutBasis::Highlight { piece: piece.id }) {
            return None;
        }
        let cut_piece = CutPiece::of(piece);
        let mut timeline = Self::restored(saved, captions_of_piece(piece), media, |picture| {
            matches!(picture, Picture::Piece | Picture::Narrated(_)).then(|| cut_piece.source())
        })?;
        timeline.piece = Some(cut_piece);
        timeline.taken = saved.parts.clone();
        timeline.take_parts(parts);
        timeline.holds_together().then_some(timeline)
    }

    /// What `saved` keeps whatever it was made on, `source` telling what
    /// its pictures other than footage show; its narration and card are
    /// left to add. `made` are the captions the words make anew.
    fn restored(
        saved: &SavedTimeline,
        made: Captions,
        media: &[MediaAsset],
        source: impl Fn(&Picture) -> Option<VideoSource>,
    ) -> Option<Self> {
        let captions = match &saved.captions {
            Some(saved) => Captions {
                lines: saved.lines.clone(),
                shown: saved.shown,
                style: saved.style,
                highlight: saved.highlight,
                translation: saved.translation.clone(),
                ..made
            },
            None => made,
        };
        let asset = |file: &str, kind: MediaKind| {
            media
                .iter()
                .find(|asset| asset.file == file && asset.kind == kind)
        };
        let video = saved
            .video
            .iter()
            .map(|item| {
                let source = match &item.picture {
                    Picture::Footage(file) => {
                        let footage = asset(file, MediaKind::Video)?;
                        VideoSource::Clip {
                            file: footage.file.clone(),
                            length: footage.duration,
                            stretched_from: None,
                            from: Duration::ZERO,
                        }
                    }
                    other => source(other)?,
                };
                Some(VideoItem {
                    picture: item.picture.clone(),
                    source,
                    start: item.start,
                    at: Duration::ZERO,
                    duration: item.duration,
                    framing: item.framing,
                    transition: item.transition,
                    motion: item.motion,
                    kept_as_is: item.kept_as_is,
                    excerpt: item.excerpt,
                    sound: item.sound,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let placed = |items: &[SavedAudioItem]| {
            items
                .iter()
                .map(|item| Some(item.restored(asset(&item.file, MediaKind::Audio)?.duration)))
                .collect::<Option<Vec<_>>>()
        };
        Some(Timeline {
            video,
            narration: Vec::new(),
            music: placed(&saved.music_items)?,
            sfx: placed(&saved.sfx_items)?,
            mix: saved.mix,
            captions,
            aspect: saved.aspect,
            finish: saved.finish,
            windows: saved.windows.clone(),
            touches: saved.touches.clone(),
            performed: Vec::new(),
            commentary: Vec::new(),
            sounding: Vec::new(),
            card: None,
            piece: None,
            taken: Vec::new(),
        })
    }

    /// What saving this timeline keeps. A tied cut's voice is not kept: it
    /// is read off the picture again.
    pub fn to_saved(
        &self,
        project: VideoProjectId,
        owner: ProfileId,
        basis: CutBasis,
        now: SystemTime,
    ) -> SavedTimeline {
        let voice: &[AudioItem] = if self.is_tied() { &[] } else { &self.narration };
        SavedTimeline {
            project,
            owner,
            basis,
            video: self
                .video
                .iter()
                .map(|item| SavedVideoItem {
                    picture: item.picture.clone(),
                    start: item.start,
                    duration: item.duration,
                    framing: item.framing,
                    transition: item.transition,
                    motion: item.motion,
                    kept_as_is: item.kept_as_is,
                    excerpt: item.excerpt,
                    sound: item.sound,
                })
                .collect(),
            narration_items: voice.iter().map(SavedAudioItem::of).collect(),
            music_items: self.music.iter().map(SavedAudioItem::of).collect(),
            sfx_items: self.sfx.iter().map(SavedAudioItem::of).collect(),
            mix: self.mix,
            captions: Some(SavedCaptions {
                lines: self.captions.lines.clone(),
                shown: self.captions.shown,
                style: self.captions.style,
                highlight: self.captions.highlight,
                translation: self.captions.translation.clone(),
            }),
            aspect: self.aspect,
            finish: self.finish,
            windows: self.windows.clone(),
            touches: self.touches.clone(),
            parts: self.taken.clone(),
            updated_at: now,
        }
    }

    /// Whether the voice is read off the picture: a highlight's cut.
    pub fn is_tied(&self) -> bool {
        self.piece.is_some()
    }

    /// Lays the video track out back to back from the start, and a tied
    /// cut's voice under it.
    pub(crate) fn relayout(&mut self) {
        if self.is_tied() {
            // Whole frames, counted from the start: lengths that carry the
            // rounding of the edits that made them would add up.
            let mut frame = 0;
            for item in &mut self.video {
                item.at = frame_time(frame);
                frame += nearest_frame(item.duration).max(1);
                item.duration = frame_time(frame) - item.at;
            }
            self.place_parts();
            self.narration = self
                .video
                .iter()
                .filter_map(|item| self.voice_of(item))
                .collect();
            self.touches.strongest = self.opener() > 0;
            return;
        }
        let mut at = Duration::ZERO;
        for item in &mut self.video {
            item.at = at;
            at += item.duration;
        }
    }

    /// The voice under `item` of a tied cut: the same stretch of the voice
    /// file for a stretch of the piece, and nothing for the rest, which is
    /// silent. A narrated part has the narrator's.
    fn voice_of(&self, item: &VideoItem) -> Option<AudioItem> {
        let piece = self.piece.as_ref()?;
        match item.picture {
            Picture::Piece => Some(AudioItem {
                file: piece.voice.clone(),
                start: item.start,
                at: item.at,
                duration: item.duration.min(piece.length.saturating_sub(item.start)),
                length: piece.length,
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            }),
            Picture::Narrated(place) => Some(piece.part(place)?.voice(item)),
            Picture::Scene(_) | Picture::Footage(_) => None,
        }
    }

    /// The video item whose voice is item `index` of a tied cut's voice
    /// track.
    pub fn pictured_by(&self, index: usize) -> Option<usize> {
        self.video
            .iter()
            .enumerate()
            .filter(|(_, item)| self.voice_of(item).is_some())
            .nth(index)
            .map(|(at, _)| at)
    }

    /// The narration as it is heard. For a tied cut, stretches that go on
    /// from each other play as one, and where two others meet the voice
    /// crosses from one to the next over [`VOICE_CROSSOVER`]; an end that
    /// meets nothing fades over half of it. These may overlap. It is silent
    /// where a tone covers a word (#713, [`Timeline::covers`]). Every time in
    /// it is one of its file's.
    pub fn played_narration(&self) -> Vec<AudioItem> {
        if !self.is_tied() {
            return self.narration.clone();
        }
        /// Times that differ by less are the same.
        const SAME: Duration = Duration::from_micros(10);
        let mut heard: Vec<AudioItem> = Vec::new();
        for item in self.narration.iter().map(AudioItem::in_its_file) {
            match heard.last_mut() {
                Some(last)
                    if last.file == item.file
                        && last.end().abs_diff(item.at) < SAME
                        && (last.start + last.duration).abs_diff(item.start) < SAME =>
                {
                    last.duration = item.end() - last.at;
                }
                _ => heard.push(item),
            }
        }
        let half = VOICE_CROSSOVER / 2;
        for item in &mut heard {
            item.duration = item.duration.min(item.length.saturating_sub(item.start));
            (item.fade_in, item.fade_out) = (half, half);
        }
        for index in 1..heard.len() {
            let (before, after) = heard.split_at_mut(index);
            let (before, after) = (&mut before[index - 1], &mut after[0]);
            let left = before.length.saturating_sub(before.start + before.duration);
            // Both files must go on past the cut for the voices to cross.
            if before.end().abs_diff(after.at) < SAME && left >= half && after.start >= half {
                before.duration += half;
                before.fade_out = VOICE_CROSSOVER;
                after.start -= half;
                after.at -= half;
                after.duration += half;
                after.fade_in = VOICE_CROSSOVER;
            }
        }
        self.uncovered(heard)
    }

    /// Every item at least a frame long; audio items in order, apart, and
    /// within their file; every level of the mix in range; captions in
    /// order, apart and within the narration.
    fn holds_together(&self) -> bool {
        let video = self.video.iter().all(|item| {
            item.duration >= min_length() && (!item.is_piece() || self.in_the_piece(item))
        });
        let audio = AudioLane::ALL.into_iter().all(|lane| {
            let items = self.audio(lane);
            items.iter().all(|item| {
                item.duration >= min_length() && item.start + item.duration <= item.length
            }) && items.windows(2).all(|pair| pair[0].end() <= pair[1].at)
        });
        video && audio && self.mix.holds_together() && self.captions.holds_together(min_length())
    }

    /// Whether `item`, a stretch of a piece, is of this cut's and within
    /// it.
    pub(crate) fn in_the_piece(&self, item: &VideoItem) -> bool {
        // A frame count turned into time may fall a hair past the end.
        const HAIR: Duration = Duration::from_micros(1);
        self.piece.as_ref().is_some_and(|piece| {
            item.source == piece.source()
                && item.start + min_length() <= piece.length + HAIR
                && item.start + item.duration <= piece.length + HAIR
        })
    }

    pub fn video(&self) -> &[VideoItem] {
        &self.video
    }

    /// The narration track (A1).
    pub fn narration(&self) -> &[AudioItem] {
        &self.narration
    }

    /// The music track (A2).
    pub fn music(&self) -> &[AudioItem] {
        &self.music
    }

    /// Whether the narration plays with no music under it. A music track
    /// muted while it is empty says that none is wanted.
    pub fn lacks_music(&self) -> bool {
        !self.narration.is_empty()
            && self.music.is_empty()
            && !self.mix.lane(AudioLane::Music).muted
    }

    /// The SFX track (A3).
    pub fn sfx(&self) -> &[AudioItem] {
        &self.sfx
    }

    /// The items of an audio lane's track.
    pub fn audio(&self, lane: AudioLane) -> &[AudioItem] {
        match lane {
            AudioLane::Narration => &self.narration,
            AudioLane::Music => &self.music,
            AudioLane::Sfx => &self.sfx,
        }
    }

    pub fn mix(&self) -> &Mix {
        &self.mix
    }

    pub fn captions(&self) -> &Captions {
        &self.captions
    }

    /// How every picture of the cut is graded.
    pub fn finish(&self) -> Finish {
        self.finish
    }

    /// What the user picked for shots of the piece (#710).
    pub fn windows(&self) -> &ShotWindows {
        &self.windows
    }

    /// How the video item at `index` plays (#445): in the cut's finish,
    /// conformed only when kept as it is, and an ad's end card, a design
    /// of text, the same way.
    pub fn clip_finish(&self, index: usize) -> Finish {
        let Some(item) = self.video.get(index) else {
            return Finish::None;
        };
        let card = self.card.is_some() && item.scene() == self.card;
        self.finish.for_clip(item.kept_as_is || card)
    }

    /// The shape of the frame the cut is made for.
    pub fn aspect(&self) -> AspectRatio {
        self.aspect
    }

    /// Where the captions show: each stretch of a caption the cut plays, in
    /// timeline order. A caption over a cut shows in two stretches; one
    /// whose narration was cut away does not show.
    pub fn caption_spans(&self) -> Vec<CaptionSpan> {
        let mut spans: Vec<CaptionSpan> = self
            .narration
            .iter()
            .flat_map(|item| {
                let (from, to) = (item.start, item.start + item.duration);
                self.captions
                    .lines
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, caption)| {
                        let (start, end) = (caption.start.max(from), caption.end.min(to));
                        (start < end).then(|| CaptionSpan {
                            index,
                            at: item.at + (start - from),
                            duration: end - start,
                            from: start,
                        })
                    })
            })
            .collect();
        spans.sort_by_key(|span| (span.at, span.index));
        // No caption over the end card (#281): the card says it.
        let card: Vec<(Duration, Duration)> = self
            .video
            .iter()
            .filter(|item| item.scene().is_some() && item.scene() == self.card)
            .map(|item| (item.at, item.end()))
            .collect();
        if card.is_empty() {
            return spans;
        }
        spans
            .into_iter()
            .flat_map(|span| {
                let mut pieces = vec![span];
                for &(from, to) in &card {
                    pieces = pieces
                        .into_iter()
                        .flat_map(|piece| {
                            let before = (piece.at < from).then(|| CaptionSpan {
                                duration: piece.duration.min(from - piece.at),
                                ..piece
                            });
                            let after = (piece.end() > to).then(|| {
                                let skipped = to.saturating_sub(piece.at);
                                CaptionSpan {
                                    at: piece.at + skipped,
                                    duration: piece.duration - skipped,
                                    from: piece.from + skipped,
                                    ..piece
                                }
                            });
                            before.into_iter().chain(after)
                        })
                        .collect();
                }
                pieces
            })
            .filter(|span| !span.duration.is_zero())
            .collect()
    }

    /// When each word of `span`'s caption starts to light up on the
    /// timeline (`Captions::word_starts`), one per word. A word spoken
    /// before the stretch starts is at or before its start; one spoken
    /// after it, at or past its end: such a word does not light up there.
    pub fn caption_word_starts(&self, span: &CaptionSpan) -> Vec<Duration> {
        self.captions
            .word_starts(span.index)
            .into_iter()
            .map(|start| match start.checked_sub(span.from) {
                Some(after) => span.at + after,
                None => span.at.saturating_sub(span.from - start),
            })
            .collect()
    }

    /// Where on the timeline caption `index` shows, first to last stretch.
    pub fn caption_hull(&self, index: usize) -> Option<(Duration, Duration)> {
        let spans = self.caption_spans();
        let mut shown = spans.iter().filter(|span| span.index == index);
        let first = shown.next()?;
        let end = shown.map(CaptionSpan::end).fold(first.end(), Duration::max);
        Some((first.at, end - first.at))
    }

    /// Where caption `index`'s `edge` shows: on the timeline, and in the
    /// narration file at that point. A caption clipped by a cut shows its
    /// edge where the clip falls, not where the caption ends in the file.
    pub fn caption_edge(&self, index: usize, edge: Edge) -> Option<(Duration, Duration)> {
        let caption = self.captions.lines.get(index)?;
        let shown = self.narration.iter().filter_map(|item| {
            let (start, end) = (
                caption.start.max(item.start),
                caption.end.min(item.start + item.duration),
            );
            (start < end).then(|| match edge {
                Edge::Start => (item.at + (start - item.start), start),
                Edge::End => (item.at + (end - item.start), end),
            })
        });
        match edge {
            Edge::Start => shown.min_by_key(|(at, _)| *at),
            Edge::End => shown.max_by_key(|(at, _)| *at),
        }
    }

    /// The stretches of the piece the cut plays, in the piece's time.
    pub fn piece_played(&self) -> Vec<SourceRange> {
        self.video
            .iter()
            .filter(|item| item.is_piece())
            .map(|item| SourceRange {
                start: item.start,
                end: item.start + item.duration,
            })
            .collect()
    }

    /// The end of the video track.
    pub fn video_end(&self) -> Duration {
        self.video.last().map_or(Duration::ZERO, VideoItem::end)
    }

    /// Until the last item of any track ends, on the nearest frame (as the
    /// rough cut ends), or the end card does (#713); the video shows black
    /// after its own end.
    pub fn duration(&self) -> Duration {
        let audio = AudioLane::ALL
            .into_iter()
            .flat_map(|lane| self.audio(lane))
            .map(|item| frame_time(nearest_frame(item.end())))
            .max()
            .unwrap_or(Duration::ZERO);
        (self.video_end() + self.end_card_time()).max(audio)
    }

    /// Whether no track has anything left.
    pub fn is_empty(&self) -> bool {
        self.video.is_empty()
            && AudioLane::ALL
                .into_iter()
                .all(|lane| self.audio(lane).is_empty())
    }

    /// The video item shown at `time`, if the video runs that long.
    pub fn video_at(&self, time: Duration) -> Option<usize> {
        let index = self.video.partition_point(|item| item.end() <= time);
        (index < self.video.len()).then_some(index)
    }

    /// How the picture goes into video item `index` from the one before
    /// it, as it plays: the transition set on it, cut short to fit both
    /// items (no longer than either), centered on the cut. `None` for a
    /// cut, for the first item, and for a transition cut shorter than
    /// [`Transition::PLAYED_MIN_FRAMES`].
    pub fn transition_into(&self, index: usize) -> Option<PlayedTransition> {
        let before = self.video.get(index.checked_sub(1)?)?;
        let item = &self.video[index];
        let transition = item.transition?;
        let frames = u64::from(transition.frames())
            .min(frame_at(before.duration))
            .min(frame_at(item.duration));
        (frames >= u64::from(Transition::PLAYED_MIN_FRAMES))
            .then(|| PlayedTransition::around(transition.kind, item.at, frames))
    }

    /// Every transition as it plays, with the video item it leads into, in
    /// order.
    pub fn transitions(&self) -> Vec<(usize, PlayedTransition)> {
        (1..self.video.len())
            .filter_map(|index| Some((index, self.transition_into(index)?)))
            .collect()
    }

    /// The cut between two video items nearest `time`, by the index of the
    /// item after it.
    pub fn cut_near(&self, time: Duration) -> Option<usize> {
        (1..self.video.len()).min_by_key(|&index| self.video[index].at.abs_diff(time))
    }

    /// The narration item playing at `time`, if any.
    pub fn narration_at(&self, time: Duration) -> Option<usize> {
        self.narration
            .iter()
            .position(|item| item.at <= time && time < item.end())
    }

    /// Where on the timeline the moment `source` of the narration file
    /// plays, if the cut kept it (an item's end counts as kept).
    pub fn on_narration(&self, source: Duration) -> Option<Duration> {
        self.narration
            .iter()
            .find(|item| item.start <= source && source <= item.start + item.duration)
            .map(|item| item.at + (source - item.start))
    }

    /// Where the narration's words start and end on the timeline, in
    /// order: the points cuts snap to. `words` are times in the narration
    /// file; those the cut left out have no place.
    pub fn word_boundaries(
        &self,
        words: impl IntoIterator<Item = (Duration, Duration)>,
    ) -> Vec<Duration> {
        let mut boundaries: Vec<Duration> = words
            .into_iter()
            .flat_map(|(start, end)| [start, end])
            .filter_map(|time| self.on_narration(time))
            .collect();
        boundaries.sort();
        boundaries.dedup();
        boundaries
    }

    /// Where on the timeline the narration speaks: each of `words` (times
    /// in the narration file) where the cut plays it, as much of it as the
    /// cut keeps. A word cut in two plays in two stretches.
    pub fn speech(
        &self,
        words: impl IntoIterator<Item = (Duration, Duration)>,
    ) -> Vec<(Duration, Duration)> {
        let words: Vec<(Duration, Duration)> = words.into_iter().collect();
        let mut speech: Vec<(Duration, Duration)> = self
            .narration
            .iter()
            .flat_map(|item| {
                let (from, to) = (item.start, item.start + item.duration);
                words.iter().filter_map(move |&(start, end)| {
                    let (start, end) = (start.max(from), end.min(to));
                    (start < end).then(|| (item.at + (start - from), item.at + (end - from)))
                })
            })
            .collect();
        speech.sort();
        speech
    }

    /// How the music ducks under the narration's `words`, and under the
    /// excerpts that play their own sound (#752), when ducking is on. It
    /// follows the narration whether or not the narration lane is heard, so
    /// soloing the music plays it as the mix will; muted excerpts leave it
    /// as it is.
    pub fn ducking(
        &self,
        words: impl IntoIterator<Item = (Duration, Duration)>,
    ) -> Option<DuckEnvelope> {
        let ducking = self.mix.ducking;
        ducking.on.then(|| {
            let mut under = self.speech(words);
            if !self.mix.excerpts.muted {
                let excerpts = self.excerpt_sounds();
                under.extend(excerpts.iter().map(|heard| (heard.at, heard.end())));
            }
            DuckEnvelope::under(&under, ducking.depth)
        })
    }

    /// Every video and audio file the timeline plays, each once, in order.
    pub fn files(&self) -> Vec<&str> {
        let mut files: Vec<&str> = Vec::new();
        let all = self
            .video
            .iter()
            .filter_map(|item| item.source.file())
            .chain(
                AudioLane::ALL
                    .into_iter()
                    .flat_map(|lane| self.audio(lane))
                    .map(|item| item.file.as_str()),
            );
        for file in all {
            if !files.contains(&file) {
                files.push(file);
            }
        }
        files
    }
}

/// The captions a narration's words make.
fn captions_of(narration: &Narration) -> Captions {
    Captions::from_words(
        narration
            .words()
            .map(|(text, timing)| (text, timing.start, timing.end)),
        narration.duration,
    )
}

/// The captions a piece's words make: those before its highlight, those of
/// the highlight and those after it each in lines of their own.
fn captions_of_piece(piece: &HighlightPiece) -> Captions {
    let (from, to) = (piece.stretch.start, piece.stretch.end);
    let part = |word: &crate::ReadWord| {
        let middle = word.start + word.end.saturating_sub(word.start) / 2;
        usize::from(middle >= from) + usize::from(middle >= to)
    };
    Captions::from_parts(
        piece
            .words
            .chunk_by(|one, next| part(one) == part(next))
            .map(|words| {
                words
                    .iter()
                    .map(|word| (word.text.as_str(), word.start, word.end))
                    .collect()
            })
            .collect(),
        piece.length,
    )
}

/// The target nearest `time` within `within` of it, if any: where a cut
/// snaps.
pub fn snap(time: Duration, targets: &[Duration], within: Duration) -> Option<Duration> {
    let distance = |target: &Duration| target.abs_diff(time);
    targets
        .iter()
        .filter(|target| distance(target) <= within)
        .min_by_key(|target| distance(target))
        .copied()
}

/// What a video item shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// A scene of the plan, by index: not its file, so a scene's new image
    /// takes its place in the cut.
    Scene(usize),
    /// Imported footage, by its file in the project folder.
    Footage(String),
    /// A stretch of the highlight's piece (#708), which plays with its own
    /// sound. Not by its file: the cut is of one piece.
    Piece,
    /// The piece under a narrator's words, before the highlight or after it
    /// (#715).
    Narrated(PartPlace),
}

/// What a cut was made on. Another one in its place leaves the cut behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutBasis {
    /// A scene plan and the narration it is timed on.
    Plan {
        scene_plan: ScenePlanId,
        narration: NarrationId,
    },
    /// A highlight's piece, with its words (#708).
    Highlight { piece: HighlightPieceId },
}

impl CutBasis {
    pub fn scene_plan(self) -> Option<ScenePlanId> {
        match self {
            CutBasis::Plan { scene_plan, .. } => Some(scene_plan),
            CutBasis::Highlight { .. } => None,
        }
    }

    pub fn narration(self) -> Option<NarrationId> {
        match self {
            CutBasis::Plan { narration, .. } => Some(narration),
            CutBasis::Highlight { .. } => None,
        }
    }
}

/// A video item as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedVideoItem {
    pub picture: Picture,
    pub start: Duration,
    pub duration: Duration,
    pub framing: Framing,
    pub transition: Option<Transition>,
    pub motion: Option<Motion>,
    pub kept_as_is: bool,
    /// The commentary excerpt it plays (#479).
    pub excerpt: Option<CommentaryExcerptId>,
    /// What that excerpt sounds like (#752).
    pub sound: ExcerptSound,
}

/// An audio item as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedAudioItem {
    pub file: String,
    pub start: Duration,
    pub at: Duration,
    pub duration: Duration,
    pub fade_in: Duration,
    pub fade_out: Duration,
}

impl SavedAudioItem {
    fn of(item: &AudioItem) -> SavedAudioItem {
        SavedAudioItem {
            file: item.file.clone(),
            start: item.start,
            at: item.at,
            duration: item.duration,
            fade_in: item.fade_in,
            fade_out: item.fade_out,
        }
    }

    /// The item again, on a file `length` long.
    fn restored(&self, length: Duration) -> AudioItem {
        AudioItem {
            file: self.file.clone(),
            start: self.start,
            at: self.at,
            duration: self.duration,
            length,
            fade_in: self.fade_in,
            fade_out: self.fade_out,
        }
    }
}

/// A video project's cut as the user left it, on what it was made on: the
/// scene plan and the narration, or the highlight's piece. A new one of
/// those leaves it behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTimeline {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub basis: CutBasis,
    /// In order; positions follow from the lengths (the track is magnetic).
    pub video: Vec<SavedVideoItem>,
    /// The narration track (A1), in order; empty for a highlight, whose
    /// voice follows from the picture.
    pub narration_items: Vec<SavedAudioItem>,
    /// The music (A2) and SFX (A3) tracks, in order.
    pub music_items: Vec<SavedAudioItem>,
    pub sfx_items: Vec<SavedAudioItem>,
    pub mix: Mix,
    /// `None` for a cut saved before captions existed.
    pub captions: Option<SavedCaptions>,
    /// The shape of the frame the cut is made for.
    pub aspect: AspectRatio,
    /// How every picture of the cut is graded (#445).
    pub finish: Finish,
    /// The user's picks for shots of the piece (#710).
    pub windows: ShotWindows,
    /// A highlight's text and rhythm (#713).
    pub touches: Touches,
    /// Which reading of each narrated part it took (#715), by file.
    pub parts: Vec<(PartPlace, String)>,
    pub updated_at: SystemTime,
}

impl SavedTimeline {
    /// What each excerpt the clips name sounds like (#752).
    pub fn excerpt_sound(&self, id: CommentaryExcerptId) -> Option<ExcerptSound> {
        (self.video.iter())
            .find(|item| item.excerpt == Some(id))
            .map(|item| item.sound)
    }

    /// What the clips play of each excerpt they name (#479).
    pub fn excerpt_stretches(&self) -> Vec<(CommentaryExcerptId, Vec<SourceRange>)> {
        let mut excerpts: Vec<CommentaryExcerptId> = Vec::new();
        for id in self.video.iter().filter_map(|item| item.excerpt) {
            if !excerpts.contains(&id) {
                excerpts.push(id);
            }
        }
        excerpts
            .into_iter()
            .map(|id| {
                let clips = self.video.iter().filter(|item| item.excerpt == Some(id));
                let stretches = stretches_of(clips.map(|item| (item.start, item.duration)));
                (id, stretches)
            })
            .collect()
    }
}

/// Persistence port for edited timelines.
pub trait TimelineRepository: Send + Sync {
    /// The project's saved cut, if it was ever edited.
    fn saved_timeline(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<SavedTimeline>, RepositoryError>;

    /// Makes `timeline` the project's saved cut, replacing any other; all or
    /// none.
    fn save_timeline(&self, timeline: &SavedTimeline) -> Result<(), RepositoryError>;
}

impl<T: TimelineRepository + ?Sized> TimelineRepository for Arc<T> {
    fn saved_timeline(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<SavedTimeline>, RepositoryError> {
        (**self).saved_timeline(project)
    }

    fn save_timeline(&self, timeline: &SavedTimeline) -> Result<(), RepositoryError> {
        (**self).save_timeline(timeline)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        Generation, GenerationId, JobFailureKind, NarrationId, NarrationSource, ProfileId,
        Provider, SceneClip, SceneImage, ScenePlanId, ScenePlanRecord, ScenePrompt, SceneRecord,
        ScriptText, TemplateUsed, TemplateVersionId, TokenUsage, VideoProjectId, WordTimings,
    };

    pub(crate) fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    pub(crate) fn generation() -> Generation {
        Generation {
            id: GenerationId::new(),
            owner: ProfileId::new(),
            project: VideoProjectId::new(),
            provider: Provider::Gemini,
            model: "nano-banana".into(),
            template: TemplateUsed {
                id: TemplateVersionId::new(),
                number: 1,
            },
            instructions: String::new(),
            prompt: "a lighthouse".into(),
            output: String::new(),
            usage: TokenUsage::default(),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        }
    }

    pub(crate) fn image(file: &str) -> SceneImage {
        SceneImage {
            file: file.into(),
            generation: generation(),
        }
    }

    pub(crate) fn scene(start: u64, end: u64) -> SceneRecord {
        let prompt = ScenePrompt::new("a lighthouse at dusk").unwrap();
        SceneRecord {
            start: ms(start),
            end: ms(end),
            text: "Words.".into(),
            generated_prompt: prompt.clone(),
            prompt,
            image: None,
            pending: None,
            failure: None,
            motion_prompt: None,
            clip_model: None,
            clip: None,
            pending_clip: None,
            clip_failure: None,
        }
    }

    pub(crate) fn plan(scenes: Vec<SceneRecord>) -> ScenePlan {
        let generation = generation();
        ScenePlan::restore(ScenePlanRecord {
            id: ScenePlanId::new(),
            project: generation.project,
            owner: generation.owner,
            narration: NarrationId::new(),
            generation,
            scenes: scenes.into_iter().map(crate::Scene::restore).collect(),
            updated_at: SystemTime::UNIX_EPOCH,
        })
    }

    pub(crate) fn narration(duration: u64) -> Narration {
        Narration {
            id: NarrationId::new(),
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            text: ScriptText::new("Words.").unwrap(),
            source: NarrationSource::Imported {
                file_name: "take.wav".into(),
                aligner: Provider::ElevenLabs,
                model: "aligner".into(),
            },
            audio_file: "narration-1.mp3".into(),
            duration: ms(duration),
            words: WordTimings::default(),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        }
    }

    #[test]
    fn frames_round_trip_through_time() {
        for frame in [0, 1, 29, 30, 31, 1_799, 1_800, 108_000] {
            assert_eq!(frame_at(frame_time(frame)), frame, "{frame}");
            assert_eq!(nearest_frame(frame_time(frame)), frame, "{frame}");
        }
        assert_eq!(frame_at(ms(1_000)), 30);
        assert_eq!(frame_at(ms(1_049)), 31);
        assert_eq!(nearest_frame(ms(1_049)), 31);
        assert_eq!(nearest_frame(ms(1_051)), 32);
    }

    #[test]
    fn timecodes_count_hours_minutes_seconds_and_frames() {
        assert_eq!(timecode(Duration::ZERO), "00:00:00:00");
        assert_eq!(timecode(frame_time(29)), "00:00:00:29");
        assert_eq!(timecode(ms(64_500)), "00:01:04:15");
        assert_eq!(timecode(Duration::from_secs(3_725)), "01:02:05:00");
    }

    #[test]
    fn rough_cut_starts_in_the_shape_it_is_given() {
        for aspect in AspectRatio::ALL {
            let timeline =
                Timeline::rough_cut(&plan(vec![scene(0, 2_000)]), &narration(2_000), aspect);
            assert_eq!(timeline.aspect(), aspect);
        }
    }

    #[test]
    fn rough_cut_places_each_scene_at_its_times() {
        let mut first = scene(0, 2_000);
        first.image = Some(image("scene-a.png"));
        let mut second = scene(2_000, 5_500);
        second.image = Some(image("scene-b.png"));
        let timeline = Timeline::rough_cut(
            &plan(vec![first, second]),
            &narration(5_500),
            AspectRatio::Landscape,
        );

        let video = timeline.video();
        assert_eq!(video.len(), 2);
        assert_eq!(video[0].scene(), Some(0));
        assert_eq!(video[0].source, VideoSource::Still("scene-a.png".into()));
        assert_eq!((video[0].at, video[0].duration), (ms(0), ms(2_000)));
        assert_eq!(video[1].at, ms(2_000));
        assert_eq!(video[1].end(), ms(5_500));
        assert_eq!(timeline.duration(), ms(5_500));
        assert_eq!(
            timeline.narration(),
            &[AudioItem {
                file: "narration-1.mp3".into(),
                start: Duration::ZERO,
                at: Duration::ZERO,
                duration: ms(5_500),
                length: ms(5_500),
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            }]
        );
    }

    #[test]
    fn cuts_move_to_the_nearest_frame_and_leave_no_gaps() {
        let scenes = vec![scene(0, 1_010), scene(1_010, 2_049), scene(2_049, 3_333)];
        let timeline =
            Timeline::rough_cut(&plan(scenes), &narration(3_333), AspectRatio::Landscape);
        let video = timeline.video();
        assert_eq!(video[1].at, frame_time(30));
        assert_eq!(video[2].at, frame_time(61));
        assert_eq!(timeline.duration(), frame_time(100));
        for pair in video.windows(2) {
            assert_eq!(pair[0].end(), pair[1].at);
        }
        for item in video {
            assert_eq!(frame_time(frame_at(item.at)), item.at);
        }
    }

    #[test]
    fn a_clip_wins_over_the_still_unless_it_animates_another_image() {
        let mut animated = scene(0, 1_000);
        let drawn = image("scene-a.png");
        let mut clip = SceneClip {
            draft: None,
            follows: None,
            file: "clip-a.mp4".into(),
            seconds: 5,
            stretch: None,
            source_image: drawn.generation.id,
            generation: generation(),
        };
        animated.image = Some(drawn);
        animated.clip = Some(clip.clone());
        let mut redrawn = scene(1_000, 2_000);
        redrawn.image = Some(image("scene-b.png"));
        clip.file = "clip-b.mp4".into();
        redrawn.clip = Some(clip);
        let timeline = Timeline::rough_cut(
            &plan(vec![animated, redrawn]),
            &narration(2_000),
            AspectRatio::Landscape,
        );
        assert_eq!(
            timeline.video()[0].source,
            VideoSource::Clip {
                file: "clip-a.mp4".into(),
                length: Duration::from_secs(5),
                stretched_from: None,
                from: Duration::ZERO,
            }
        );
        assert_eq!(
            timeline.video()[1].source,
            VideoSource::Still("scene-b.png".into())
        );
    }

    /// A scene from `start` to `end` whose clip of `seconds` animates its
    /// image.
    fn animated(start: u64, end: u64, seconds: u32, stretched: bool) -> SceneRecord {
        let stretch = stretched.then(crate::StretchLimit::default);
        let mut scene = scene(start, end);
        let drawn = image("scene.png");
        scene.clip = Some(SceneClip {
            draft: None,
            follows: None,
            file: "clip.mp4".into(),
            seconds,
            stretch,
            source_image: drawn.generation.id,
            generation: generation(),
        });
        scene.image = Some(drawn);
        scene
    }

    fn source_of(scene: SceneRecord) -> VideoSource {
        VideoSource::of(&crate::Scene::restore(scene))
    }

    #[test]
    fn a_stretched_clip_plays_as_long_as_its_scene() {
        assert_eq!(
            source_of(animated(1_000, 7_500, 5, true)),
            VideoSource::Clip {
                file: "clip.mp4".into(),
                // The scene's 6.5 seconds and half a second after it, for
                // a transition out of it to show.
                length: ms(7_000),
                stretched_from: Some(ms(5_000)),
                from: Duration::ZERO,
            }
        );
        // The handle stays within the limit too.
        assert_eq!(
            source_of(animated(0, 6_800, 5, true)),
            VideoSource::Clip {
                file: "clip.mp4".into(),
                length: ms(7_000),
                stretched_from: Some(ms(5_000)),
                from: Duration::ZERO,
            }
        );
        assert_eq!(
            source_of(animated(0, 5_200, 5, true)),
            VideoSource::Clip {
                file: "clip.mp4".into(),
                length: ms(5_700),
                stretched_from: Some(ms(5_000)),
                from: Duration::ZERO,
            }
        );
    }

    #[test]
    fn the_last_frame_of_a_slowed_clip_is_as_far_from_its_end_as_it_lasts() {
        let clip = |stretched_from| VideoSource::Clip {
            file: "clip.mp4".into(),
            length: ms(7_500),
            stretched_from,
            from: Duration::ZERO,
        };
        assert_eq!(clip(None).last_frame(), Some(ms(7_455)));
        // Half again as slow: 45 ms of the film are 67.5 ms of the clip.
        let slowed = clip(Some(ms(5_000))).last_frame().unwrap();
        assert_eq!(slowed.as_micros(), 7_432_500);
        assert_eq!(VideoSource::Missing.last_frame(), None);
    }

    #[test]
    fn a_stretch_stops_at_the_limit_the_clip_was_made_under() {
        // The scene grew after its clip was made (a version in another
        // language, say): the clip plays as slow as a stretch goes and
        // holds its last frame for the rest.
        assert_eq!(
            source_of(animated(0, 9_000, 5, true)),
            VideoSource::Clip {
                file: "clip.mp4".into(),
                length: ms(7_000),
                stretched_from: Some(ms(5_000)),
                from: Duration::ZERO,
            }
        );
        let mut wider = animated(0, 9_000, 5, true);
        wider.clip.as_mut().unwrap().stretch = Some(crate::StretchLimit::new(100));
        assert_eq!(
            source_of(wider),
            VideoSource::Clip {
                file: "clip.mp4".into(),
                length: ms(9_500),
                stretched_from: Some(ms(5_000)),
                from: Duration::ZERO,
            }
        );
    }

    #[test]
    fn a_clip_plays_at_its_own_speed_unless_it_was_made_to_stretch() {
        let whole = VideoSource::Clip {
            file: "clip.mp4".into(),
            length: ms(5_000),
            stretched_from: None,
            from: Duration::ZERO,
        };
        // Made to cover its scene and shorter all the same: as before.
        assert_eq!(source_of(animated(0, 6_500, 5, false)), whole);
        // Made to stretch over a scene that is now no longer than it.
        assert_eq!(source_of(animated(0, 4_000, 5, true)), whole);
        assert_eq!(source_of(animated(0, 5_000, 5, true)), whole);
    }

    #[test]
    fn a_stretched_clip_is_cut_in_the_time_it_plays() {
        let timeline = Timeline::rough_cut(
            &plan(vec![animated(0, 6_500, 5, true), scene(6_500, 8_000)]),
            &narration(8_000),
            AspectRatio::Landscape,
        );
        let item = &timeline.video()[0];
        assert_eq!(item.duration, ms(6_500), "the scene's length");
        assert!(item.has_source_time());
        // A piece from its last second starts 5.5 seconds into what
        // plays, past the file's own end.
        let mut tail = item.clone();
        tail.start = ms(5_500);
        assert_eq!(tail.source_start(), ms(5_500));
        tail.start = ms(9_000);
        // 45 ms of the file, slowed from five seconds to seven.
        assert_eq!(tail.source_start(), ms(6_937));
    }

    #[test]
    fn a_scene_without_an_image_is_missing_media() {
        let mut failed = scene(0, 1_000);
        failed.failure = Some(JobFailureKind::Declined);
        let timeline = Timeline::rough_cut(
            &plan(vec![failed]),
            &narration(1_000),
            AspectRatio::Landscape,
        );
        assert_eq!(timeline.video()[0].source, VideoSource::Missing);
        assert_eq!(timeline.files(), vec!["narration-1.mp3"]);
    }

    #[test]
    fn the_last_scene_runs_to_the_end_of_the_narration() {
        let timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 1_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        assert_eq!(timeline.duration(), ms(4_000));
        let timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 6_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        assert_eq!(timeline.duration(), ms(6_000));
    }

    #[test]
    fn scenes_shorter_than_a_frame_are_left_out() {
        let scenes = vec![scene(0, 1_000), scene(1_000, 1_010), scene(1_010, 2_000)];
        let timeline =
            Timeline::rough_cut(&plan(scenes), &narration(2_000), AspectRatio::Landscape);
        let shown: Vec<usize> = timeline
            .video()
            .iter()
            .filter_map(VideoItem::scene)
            .collect();
        assert_eq!(shown, vec![0, 2]);
        assert_eq!(timeline.video()[1].at, ms(1_000));
    }

    #[test]
    fn video_at_finds_the_item_under_the_playhead() {
        let scenes = vec![scene(0, 1_000), scene(1_000, 2_000)];
        let timeline =
            Timeline::rough_cut(&plan(scenes), &narration(2_000), AspectRatio::Landscape);
        assert_eq!(timeline.video_at(ms(0)), Some(0));
        assert_eq!(timeline.video_at(ms(999)), Some(0));
        assert_eq!(timeline.video_at(ms(1_000)), Some(1));
        assert_eq!(timeline.video_at(ms(1_999)), Some(1));
        assert_eq!(timeline.video_at(ms(2_000)), None, "past the video's end");
    }

    #[test]
    fn files_lists_each_file_once() {
        let mut first = scene(0, 1_000);
        first.image = Some(image("scene-a.png"));
        let mut second = scene(1_000, 2_000);
        second.image = Some(image("scene-a.png"));
        let timeline = Timeline::rough_cut(
            &plan(vec![first, second]),
            &narration(2_000),
            AspectRatio::Landscape,
        );
        assert_eq!(timeline.files(), vec!["scene-a.png", "narration-1.mp3"]);
    }

    #[test]
    fn the_timeline_lasts_until_its_last_item_ends() {
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 1_000)]),
            &narration(1_000),
            AspectRatio::Landscape,
        );
        assert_eq!(timeline.duration(), ms(1_000));
        timeline.narration[0].at = ms(500);
        assert_eq!(timeline.video_end(), ms(1_000));
        assert_eq!(
            timeline.duration(),
            ms(1_500),
            "the narration runs past the video"
        );
        timeline.video.clear();
        assert!(!timeline.is_empty());
        timeline.narration.clear();
        assert!(timeline.is_empty());
    }

    #[test]
    fn narration_times_follow_the_cut() {
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 4_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        // Two pieces of the file: 0-1 s plays at 0, 2-4 s plays at 1 s.
        timeline.narration = vec![
            AudioItem {
                file: "narration-1.mp3".into(),
                start: ms(0),
                at: ms(0),
                duration: ms(1_000),
                length: ms(4_000),
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            },
            AudioItem {
                file: "narration-1.mp3".into(),
                start: ms(2_000),
                at: ms(1_000),
                duration: ms(2_000),
                length: ms(4_000),
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            },
        ];
        assert_eq!(timeline.on_narration(ms(500)), Some(ms(500)));
        assert_eq!(timeline.on_narration(ms(1_500)), None, "cut out");
        assert_eq!(timeline.on_narration(ms(2_500)), Some(ms(1_500)));
        assert_eq!(
            timeline.on_narration(ms(4_000)),
            Some(ms(3_000)),
            "an end counts"
        );
        assert_eq!(timeline.narration_at(ms(999)), Some(0));
        assert_eq!(timeline.narration_at(ms(1_000)), Some(1));
        assert_eq!(timeline.narration_at(ms(3_000)), None);

        let words = [
            (ms(100), ms(400)),
            (ms(1_200), ms(1_800)),
            (ms(2_100), ms(2_600)),
        ];
        assert_eq!(
            timeline.word_boundaries(words),
            vec![ms(100), ms(400), ms(1_100), ms(1_600)]
        );
    }

    #[test]
    fn snap_finds_the_nearest_target_within_reach() {
        let targets = [ms(1_000), ms(1_300), ms(2_000)];
        assert_eq!(snap(ms(1_100), &targets, ms(150)), Some(ms(1_000)));
        assert_eq!(snap(ms(1_200), &targets, ms(150)), Some(ms(1_300)));
        assert_eq!(snap(ms(1_600), &targets, ms(150)), None);
        assert_eq!(snap(ms(1_000), &targets, Duration::ZERO), Some(ms(1_000)));
        assert_eq!(snap(ms(1_001), &[], ms(150)), None);
    }

    fn drawn(scenes: &[(u64, u64, &str)]) -> ScenePlan {
        plan(
            scenes
                .iter()
                .map(|&(start, end, file)| {
                    let mut record = scene(start, end);
                    record.image = Some(image(file));
                    record
                })
                .collect(),
        )
    }

    fn saved(timeline: &Timeline, plan: &ScenePlan, narration: &Narration) -> SavedTimeline {
        timeline.to_saved(
            plan.project,
            plan.owner,
            CutBasis::Plan {
                scene_plan: plan.id,
                narration: narration.id,
            },
            SystemTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn a_saved_timeline_comes_back_as_it_was_cut() {
        let plan = drawn(&[(0, 2_000, "a.png"), (2_000, 4_000, "b.png")]);
        let narration = narration(4_000);
        let mut timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        timeline.video.swap(0, 1);
        timeline.video[0].duration = ms(1_500);
        timeline.relayout();
        timeline.narration[0].at = ms(100);
        timeline.narration[0].duration = ms(3_900);

        let saved = saved(&timeline, &plan, &narration);
        assert_eq!(saved.video[0].picture, Picture::Scene(1));
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            Some(timeline.clone())
        );
    }

    #[test]
    fn a_restored_timeline_shows_each_scene_as_it_is_now() {
        let plan = drawn(&[(0, 2_000, "a.png"), (2_000, 4_000, "b.png")]);
        let narration = narration(4_000);
        let timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        let saved = saved(&timeline, &plan, &narration);

        let mut redrawn = plan.clone();
        let scene = redrawn.scene_mut(1, SystemTime::UNIX_EPOCH).unwrap();
        scene.add_image(image("b2.png"));
        scene.accept_image().unwrap();
        let restored = Timeline::restore(&saved, &redrawn, &narration, &[]).unwrap();
        assert_eq!(
            restored.video()[1].source,
            VideoSource::Still("b2.png".into())
        );

        let mut short = saved.clone();
        short.video[1].picture = Picture::Scene(7);
        let restored = Timeline::restore(&short, &plan, &narration, &[]).unwrap();
        assert_eq!(restored.video()[1].source, VideoSource::Missing);
    }

    #[test]
    fn a_saved_timeline_on_another_plan_or_narration_is_left_behind() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let narration = narration(2_000);
        let saved = saved(
            &Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape),
            &plan,
            &narration,
        );
        let replanned = drawn(&[(0, 2_000, "a.png")]);
        assert_eq!(Timeline::restore(&saved, &replanned, &narration, &[]), None);
        let renarrated = self::narration(2_000);
        assert_eq!(Timeline::restore(&saved, &plan, &renarrated, &[]), None);
    }

    #[test]
    fn a_saved_timeline_that_does_not_hold_together_is_left_behind() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let narration = narration(2_000);
        let mut saved = saved(
            &Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape),
            &plan,
            &narration,
        );
        saved.narration_items[0].duration = ms(2_500);
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            None,
            "past the file"
        );
        let mut saved = saved.clone();
        saved.narration_items[0].duration = ms(1_000);
        let mut second = saved.narration_items[0].clone();
        second.at = ms(500);
        saved.narration_items.push(second);
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            None,
            "overlapping"
        );
        let mut saved = saved.clone();
        saved.narration_items.truncate(1);
        saved.narration_items[0].file = "../elsewhere.mp3".into();
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            None,
            "another file"
        );
    }

    #[test]
    fn fades_are_cut_short_on_an_item_shorter_than_them() {
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 4_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        let item = &mut timeline.narration[0];
        item.fade_in = ms(1_000);
        item.fade_out = ms(2_000);
        assert_eq!(item.fades(), (ms(1_000), ms(2_000)));
        item.duration = ms(2_500);
        assert_eq!(
            item.fades(),
            (ms(1_000), ms(1_500)),
            "the fade-out is cut short first"
        );
        item.duration = ms(600);
        assert_eq!(item.fades(), (ms(600), Duration::ZERO));
    }

    #[test]
    fn speech_is_where_the_cut_plays_each_word() {
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 4_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        // 0-1 s of the file at 0, 2-4 s of it at 1 s.
        timeline.narration = vec![
            AudioItem {
                file: "narration-1.mp3".into(),
                start: ms(0),
                at: ms(0),
                duration: ms(1_000),
                length: ms(4_000),
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            },
            AudioItem {
                file: "narration-1.mp3".into(),
                start: ms(2_000),
                at: ms(1_000),
                duration: ms(2_000),
                length: ms(4_000),
                fade_in: Duration::ZERO,
                fade_out: Duration::ZERO,
            },
        ];
        let words = [
            (ms(100), ms(400)),
            (ms(800), ms(2_300)),
            (ms(1_200), ms(1_800)),
            (ms(3_500), ms(4_000)),
        ];
        assert_eq!(
            timeline.speech(words),
            vec![
                (ms(100), ms(400)),
                (ms(800), ms(1_000)),
                (ms(1_000), ms(1_300)),
                (ms(2_500), ms(3_000)),
            ],
            "a word cut in two plays in two stretches; one cut away is gone"
        );
    }

    #[test]
    fn the_music_ducks_under_the_words_while_ducking_is_on() {
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 4_000)]),
            &narration(4_000),
            AspectRatio::Landscape,
        );
        let words = [(ms(1_000), ms(1_500)), (ms(1_600), ms(2_000))];
        let envelope = timeline.ducking(words).unwrap();
        assert_eq!(envelope.depth, crate::DEFAULT_DUCK);
        assert_eq!(envelope.dips.len(), 1);
        assert_eq!(
            (envelope.dips[0].full, envelope.dips[0].release),
            (ms(1_000), ms(2_000))
        );
        // Muting the narration does not change how the music ducks.
        timeline.mix.lane_mut(crate::AudioLane::Narration).muted = true;
        assert_eq!(timeline.ducking(words), Some(envelope));
        timeline.mix.ducking.on = false;
        assert_eq!(timeline.ducking(words), None);
    }

    /// A narration of `text` whose words are timed `words` (ms).
    pub(crate) fn narrated(text: &str, words: &[(u64, u64)], duration: u64) -> Narration {
        let mut narrated = narration(duration);
        narrated.text = ScriptText::new(text).unwrap();
        let timings = crate::spoken_words(text)
            .into_iter()
            .zip(words)
            .map(|(range, &(start, end))| crate::WordTiming {
                text: range,
                start: ms(start),
                end: ms(end),
            })
            .collect();
        narrated.words = WordTimings::restore(text, timings).unwrap();
        narrated
    }

    #[test]
    fn captions_from_odd_word_timings_still_hold_together() {
        let plan = plan(vec![scene(0, 2_000)]);
        for words in [
            // A word with no length.
            [(500, 500), (600, 900), (900, 1_200), (1_200, 1_500)],
            // A line shorter than a frame.
            [(500, 520), (600, 900), (900, 1_200), (1_200, 1_500)],
            // Lines that overlap.
            [(0, 1_000), (500, 900), (900, 1_200), (1_200, 1_500)],
            // The last word past the end of the file.
            [(0, 500), (600, 900), (900, 1_200), (1_200, 2_100)],
        ] {
            let narration = narrated("Oh. Then the rest.", &words, 2_000);
            let timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
            assert!(
                timeline.captions().holds_together(min_length()),
                "{words:?}"
            );
            let saved = saved(&timeline, &plan, &narration);
            assert_eq!(
                Timeline::restore(&saved, &plan, &narration, &[]),
                Some(timeline),
                "{words:?}"
            );
        }
    }

    #[test]
    fn the_rough_cut_captions_the_narrated_words() {
        let narration = narrated(
            "The keeper woke. He lit the lamp.",
            &[
                (0, 300),
                (300, 600),
                (600, 1_000),
                (1_200, 1_400),
                (1_400, 1_600),
                (1_600, 1_800),
                (1_800, 2_200),
            ],
            2_500,
        );
        let timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 2_500)]),
            &narration,
            AspectRatio::Landscape,
        );
        let captions = timeline.captions();
        assert!(captions.shown());
        assert_eq!(captions.style(), CaptionStyle::Clean);
        assert_eq!(
            captions.lines(),
            &[
                crate::Caption {
                    text: "The keeper woke.".into(),
                    translation: None,
                    start: ms(0),
                    end: ms(1_000),
                },
                crate::Caption {
                    text: "He lit the lamp.".into(),
                    translation: None,
                    start: ms(1_200),
                    end: ms(2_200),
                },
            ]
        );
        let styled = timeline.with_caption_style(CaptionStyle::Punch);
        assert_eq!(styled.captions().style(), CaptionStyle::Punch);
    }

    #[test]
    fn captions_show_where_the_cut_plays_their_words() {
        let narration = narrated(
            "One. Two. Three.",
            &[(0, 500), (1_000, 1_500), (2_000, 2_500)],
            3_000,
        );
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 3_000)]),
            &narration,
            AspectRatio::Landscape,
        );
        let spans = |timeline: &Timeline| -> Vec<(usize, Duration, Duration)> {
            timeline
                .caption_spans()
                .iter()
                .map(|span| (span.index, span.at, span.duration))
                .collect()
        };
        assert_eq!(
            spans(&timeline),
            vec![
                (0, ms(0), ms(500)),
                (1, ms(1_000), ms(500)),
                (2, ms(2_000), ms(500))
            ]
        );
        // 0-1.2 s of the file at 0, then 2.2-3 s of it at 2 s: "Two" is cut
        // short, "Three" partly cut away and later.
        let item = timeline.narration[0].clone();
        timeline.narration = vec![
            AudioItem {
                duration: ms(1_200),
                ..item.clone()
            },
            AudioItem {
                start: ms(2_200),
                at: ms(2_000),
                duration: ms(800),
                ..item
            },
        ];
        assert_eq!(
            spans(&timeline),
            vec![
                (0, ms(0), ms(500)),
                (1, ms(1_000), ms(200)),
                (2, ms(2_000), ms(300))
            ]
        );
        assert_eq!(timeline.caption_hull(1), Some((ms(1_000), ms(200))));
        // Cutting the last piece away takes "Three" with it.
        timeline.narration.truncate(1);
        assert_eq!(spans(&timeline).len(), 2);
        assert_eq!(timeline.caption_hull(2), None);
    }

    #[test]
    fn a_caption_over_a_cut_shows_on_both_sides_of_it() {
        let narration = narrated("Slowly spoken", &[(0, 1_000), (1_000, 2_000)], 2_000);
        let mut timeline = Timeline::rough_cut(
            &plan(vec![scene(0, 2_000)]),
            &narration,
            AspectRatio::Landscape,
        );
        let item = timeline.narration[0].clone();
        timeline.narration = vec![
            AudioItem {
                duration: ms(500),
                ..item.clone()
            },
            AudioItem {
                start: ms(1_500),
                at: ms(1_000),
                duration: ms(500),
                ..item
            },
        ];
        let spans = timeline.caption_spans();
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[1].at, spans[1].end()), (ms(1_000), ms(1_500)));
        assert_eq!((spans[0].from, spans[1].from), (ms(0), ms(1_500)));
        assert_eq!(timeline.caption_hull(0), Some((ms(0), ms(1_500))));
        // "Slowly" lights the first stretch ("spoken" starts past its
        // end); the second starts inside "spoken", which started half a
        // second before it, so "spoken" lights it all.
        assert_eq!(timeline.caption_word_starts(&spans[0]), [ms(0), ms(1_000)]);
        assert_eq!(timeline.caption_word_starts(&spans[1]), [ms(0), ms(500)]);
    }

    #[test]
    fn a_new_cut_lights_its_words_in_the_channel_s_highlight() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let narration = narrated("One. Two.", &[(0, 500), (1_000, 1_500)], 2_000);
        let timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        assert_eq!(timeline.captions().highlight(), CaptionHighlight::Yellow);
        let off = timeline.with_caption_highlight(CaptionHighlight::Off);
        assert_eq!(off.captions().highlight(), CaptionHighlight::Off);
    }

    #[test]
    fn a_saved_timeline_keeps_its_captions() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let narration = narrated("One. Two.", &[(0, 500), (1_000, 1_500)], 2_000);
        let mut timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape)
            .with_caption_style(CaptionStyle::Boxed)
            .with_caption_highlight(CaptionHighlight::Cyan);
        timeline.captions.lines[0].text = "Uno.".into();
        timeline.captions.shown = false;
        let saved = saved(&timeline, &plan, &narration);
        assert_eq!(
            saved
                .captions
                .as_ref()
                .map(|c| (c.shown, c.style, c.highlight, c.lines.len())),
            Some((false, CaptionStyle::Boxed, CaptionHighlight::Cyan, 2))
        );
        // The words' times come back from the narration.
        let restored = Timeline::restore(&saved, &plan, &narration, &[]);
        assert_eq!(restored, Some(timeline.clone()));
        assert_eq!(restored.unwrap().captions().word_starts(1), [ms(1_000)]);

        // A cut saved before captions gets them from the words.
        let mut older = saved.clone();
        older.captions = None;
        let restored = Timeline::restore(&older, &plan, &narration, &[]).unwrap();
        assert_eq!(texts(restored.captions()), ["One.", "Two."]);
        assert!(restored.captions().shown());

        let mut broken = saved.clone();
        broken.captions.as_mut().unwrap().lines[1].end = ms(2_500);
        assert_eq!(
            Timeline::restore(&broken, &plan, &narration, &[]),
            None,
            "a caption past the narration"
        );
    }

    fn texts(captions: &Captions) -> Vec<&str> {
        captions.lines().iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_saved_timeline_keeps_its_mix_and_fades() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let narration = narration(2_000);
        let mut timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        timeline.narration[0].fade_in = ms(300);
        timeline.narration[0].fade_out = ms(700);
        timeline.mix.lane_mut(crate::AudioLane::Music).gain = crate::Decibels::from_tenths(-60);
        timeline.mix.lane_mut(crate::AudioLane::Sfx).solo = true;
        timeline.mix.ducking.depth = crate::Decibels::from_tenths(180);

        let saved = saved(&timeline, &plan, &narration);
        assert_eq!(saved.narration_items[0].fade_out, ms(700));
        assert_eq!(saved.mix, timeline.mix);
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            Some(timeline)
        );

        let mut loud = saved.clone();
        loud.mix.lane_mut(crate::AudioLane::Music).gain = crate::Decibels::from_tenths(500);
        assert_eq!(
            Timeline::restore(&loud, &plan, &narration, &[]),
            None,
            "a level out of range"
        );
    }

    #[test]
    fn a_saved_timeline_keeps_its_frame_shape_and_crops() {
        let plan = drawn(&[(0, 2_000, "a.png"), (2_000, 4_000, "b.png")]);
        let narration = narration(4_000);
        let rough = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        assert_eq!(rough.aspect(), AspectRatio::Landscape);
        assert!(
            rough
                .video()
                .iter()
                .all(|item| item.framing == Framing::FILL)
        );

        let mut timeline = rough.with_aspect(AspectRatio::Vertical);
        let left = Framing::Crop(crate::CropPosition::new(0, 500));
        timeline.video[0].framing = left;
        timeline.video[1].framing = Framing::Fit;
        let saved = saved(&timeline, &plan, &narration);
        assert_eq!(saved.aspect, AspectRatio::Vertical);
        assert_eq!(saved.video[0].framing, left);
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            Some(timeline)
        );
    }

    #[test]
    fn a_new_cut_moves_its_scenes_as_the_channel_says_and_keeps_them() {
        let plan = drawn(&[
            (0, 1_000, "a.png"),
            (1_000, 2_000, "b.png"),
            (2_000, 3_000, "c.png"),
        ]);
        let narration = narration(3_000);
        let rough = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        assert!(rough.video().iter().all(|item| item.motion.is_none()));
        let varied = rough.with_motion(crate::MotionDefault::default(), &plan);
        let kinds: Vec<_> = varied
            .video()
            .iter()
            .map(|item| item.played_motion().map(|motion| motion.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                Some(crate::MotionKind::ZoomIn),
                Some(crate::MotionKind::PanRight),
                Some(crate::MotionKind::ZoomOut)
            ]
        );
        let saved = saved(&varied, &plan, &narration);
        assert_eq!(saved.video[1].motion, varied.video()[1].motion);
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[]),
            Some(varied.clone())
        );
        let none = varied.with_motion(
            crate::MotionDefault::new(crate::MotionPattern::None, crate::MotionStrength::Medium),
            &plan,
        );
        assert!(none.video().iter().all(|item| item.motion.is_none()));
    }

    #[test]
    fn a_16_9_frame_takes_every_picture_whole() {
        let plan = drawn(&[(0, 2_000, "a.png")]);
        let mut item =
            Timeline::rough_cut(&plan, &narration(2_000), AspectRatio::Landscape).video[0].clone();
        item.framing = Framing::Crop(crate::CropPosition::new(0, 0));
        assert_eq!(item.framing_in(AspectRatio::Landscape), Framing::Fit);
        assert_eq!(item.framing_in(AspectRatio::Vertical), item.framing);
    }

    pub(crate) fn asset(kind: crate::MediaKind, file: &str, length: u64) -> MediaAsset {
        MediaAsset {
            id: crate::MediaAssetId::new(),
            project: VideoProjectId::new(),
            owner: ProfileId::new(),
            kind,
            source: crate::AssetSource::Imported,
            file: file.into(),
            name: format!("my {file}"),
            duration: ms(length),
            picture: (kind == crate::MediaKind::Video).then(|| crate::PictureSize::new(1080, 1920)),
            imported_at: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn placed_media_is_saved_and_comes_back_with_its_assets() {
        let plan = drawn(&[(0, 2_000, "a.png"), (2_000, 4_000, "b.png")]);
        let narration = narration(4_000);
        let music = asset(MediaKind::Audio, "media-1.mp3", 30_000);
        let boom = asset(MediaKind::Audio, "media-2.wav", 800);
        let footage = asset(MediaKind::Video, "media-3.mov", 1_500);
        let mut timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape);
        for (asset, track, at) in [
            (&music, crate::Track::Music, 0),
            (&boom, crate::Track::Sfx, 1_000),
            (&footage, crate::Track::Video, 1_900),
        ] {
            let (edit, _) = timeline.place(asset, track, ms(at)).unwrap();
            timeline.apply(&edit).unwrap();
        }
        assert_eq!(timeline.music()[0].duration, ms(30_000));
        assert_eq!(timeline.video()[1].scene(), None);
        assert_eq!(
            timeline.files(),
            [
                "a.png",
                "media-3.mov",
                "b.png",
                "narration-1.mp3",
                "media-1.mp3",
                "media-2.wav"
            ]
        );
        assert_eq!(timeline.duration(), ms(30_000), "the music runs longest");

        let saved = saved(&timeline, &plan, &narration);
        assert_eq!(
            saved.video[1].picture,
            Picture::Footage("media-3.mov".into())
        );
        let media = [music.clone(), boom.clone(), footage.clone()];
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &media),
            Some(timeline.clone())
        );
        // Media the project no longer has leaves the cut behind.
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[music.clone(), boom]),
            None
        );
        assert_eq!(
            Timeline::restore(&saved, &plan, &narration, &[music, footage]),
            None
        );
    }

    /// An ad's cut over "One. Buy it." whose second sentence, the call
    /// to action, runs from 2 s to `call_end` and whose last scene, over
    /// it, is the end card when `card` says so.
    fn ad_cut(call_end: u64, card: bool) -> Timeline {
        let mid = 2_000 + (call_end - 2_000) / 2;
        let narration = narrated(
            "One. Buy it.",
            &[(0, 1_500), (2_000, mid), (mid, call_end)],
            call_end + 200,
        );
        let mut scenes = vec![scene(0, 2_000), scene(2_000, call_end + 200)];
        scenes[0].image = Some(image("scene-0.png"));
        scenes[1].image = Some(image("scene-1.png"));
        let mut plan = plan(scenes);
        if card {
            plan.set_scene_kind(
                1,
                crate::SceneKind::EndCard,
                None,
                &crate::ProductPictures::default(),
                SystemTime::UNIX_EPOCH,
            )
            .unwrap();
        }
        Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical)
    }

    #[test]
    fn an_end_card_stays_after_the_last_word_and_never_too_briefly() {
        // A call to action of 2 s: the cut ends 1.5 s after it.
        let cut = ad_cut(4_000, true);
        assert_eq!(cut.duration(), ms(5_500));
        assert_eq!(cut.video()[1].end(), ms(5_500));
        // Of 0.6 s: 1.9 s after, so the card had 2.5 s.
        let cut = ad_cut(2_600, true);
        assert_eq!(cut.duration(), ms(4_500));
        assert_eq!(cut.video()[1].duration, ms(2_500));
        // With no end card the cut ends with the narration.
        let cut = ad_cut(4_000, false);
        assert_eq!(cut.duration(), ms(4_200));
    }

    #[test]
    fn an_end_card_and_a_kept_clip_are_only_conformed() {
        let cut = ad_cut(4_000, true).with_finish(Finish::Aged);
        assert_eq!(cut.clip_finish(0), Finish::Aged);
        assert_eq!(cut.clip_finish(1), Finish::Neutral, "the end card");
        assert_eq!(cut.clip_finish(9), Finish::None);
        let mut kept = ad_cut(4_000, false).with_finish(Finish::Vivid);
        kept.video[0].kept_as_is = true;
        assert_eq!(kept.clip_finish(0), Finish::Neutral);
        assert_eq!(kept.clip_finish(1), Finish::Vivid);
        let plain = ad_cut(4_000, true);
        assert_eq!(plain.clip_finish(1), Finish::None);
    }

    #[test]
    fn no_caption_shows_while_the_end_card_is_on_screen() {
        let cut = ad_cut(4_000, true);
        let card = (cut.video()[1].at, cut.video()[1].end());
        let spans = cut.caption_spans();
        assert!(!spans.is_empty(), "the first sentence is captioned");
        for span in &spans {
            assert!(span.end() <= card.0 || span.at >= card.1, "{span:?}");
        }
        // Without the card, the call to action is captioned as usual.
        let plain = ad_cut(4_000, false);
        assert!(
            plain
                .caption_spans()
                .iter()
                .any(|span| span.end() > ms(2_000))
        );
    }

    /// A plan of three drawn scenes whose second is a product shot.
    fn plan_with_a_product_shot() -> ScenePlan {
        let mut scenes = vec![scene(0, 1_000), scene(1_000, 2_000), scene(2_000, 3_000)];
        for (index, scene) in scenes.iter_mut().enumerate() {
            scene.image = Some(image(&format!("scene-{index}.png")));
        }
        scenes[1].clip = Some(SceneClip {
            draft: None,
            follows: None,
            file: "scene-1.mp4".into(),
            seconds: 5,
            stretch: None,
            source_image: scenes[1].image.as_ref().unwrap().generation.id,
            generation: generation(),
        });
        let mut plan = plan(scenes);
        let product = crate::ProductImageId::new();
        let pictures =
            crate::ProductPictures::new(vec![(product, crate::ProductImageKind::Screen)]);
        plan.set_scene_kind(
            1,
            crate::SceneKind::ProductShot,
            None,
            &pictures,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        plan
    }

    #[test]
    fn a_composed_scene_shows_its_composed_picture_and_nothing_else() {
        let mut plan = plan_with_a_product_shot();
        let narration = narration(3_000);
        // Not composed yet: no picture, whatever drawing and clip it holds.
        let cut = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical);
        assert_eq!(cut.video()[1].source, VideoSource::Missing);
        assert_eq!(cut.video()[0].source.file(), Some("scene-0.png"));

        let product = plan.scenes()[1].product_image().unwrap();
        plan.scene_mut(1, SystemTime::UNIX_EPOCH)
            .unwrap()
            .add_shot(crate::ComposedShot {
                file: "shot-1.png".into(),
                image: Some(product),
                card: None,
                aspect: AspectRatio::Vertical,
                look: Some(crate::ShotLook::default()),
                layout: Some(crate::ProductLayout::Card),
                tones: Vec::new(),
            });
        let cut = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical);
        assert_eq!(
            cut.video()[1].source,
            VideoSource::Still("shot-1.png".into())
        );
        assert!(cut.files().contains(&"shot-1.png"));
        assert!(!cut.files().contains(&"scene-1.mp4"));
    }

    #[test]
    fn a_new_cut_has_depth_on_the_stills_that_hold_it() {
        use crate::{MotionDefault, StyleChoice, VisualStyle};
        let narration = narration(3_000);
        let depths = |plan: &ScenePlan, default: MotionDefault| -> Vec<_> {
            Timeline::rough_cut(plan, &narration, AspectRatio::Vertical)
                .with_motion(default, plan)
                .with_composed_whole(plan)
                .video()
                .iter()
                .map(|item| item.motion.map(|motion| motion.depth))
                .collect()
        };
        let styled = |styles: [Option<VisualStyle>; 3]| {
            let mut scenes = vec![scene(0, 1_000), scene(1_000, 2_000), scene(2_000, 3_000)];
            for (scene, style) in scenes.iter_mut().zip(styles) {
                let choice = style.map_or(StyleChoice::FromNotes, StyleChoice::Catalog);
                let mut drawn = image("a.png");
                drawn.generation.prompt = choice.applied("A ship.");
                scene.image = Some(drawn);
            }
            plan(scenes)
        };
        let deep = MotionDefault::default();
        // No style follows the channel; manga only when the user says so.
        let mixed = styled([
            Some(VisualStyle::Photorealistic),
            Some(VisualStyle::Manga),
            None,
        ]);
        assert_eq!(depths(&mixed, deep), [Some(true), Some(false), Some(true)]);
        assert_eq!(depths(&mixed, deep.with_depth(false)), [Some(false); 3]);
        // A product keeps its shape, whatever a cut says.
        let plan = plan_with_a_product_shot();
        assert_eq!(depths(&plan, deep)[1], Some(false));
        let bending = VisualStyle::ALL
            .into_iter()
            .filter(|style| style.bends_with_depth());
        assert_eq!(bending.count(), 8);
    }

    #[test]
    fn a_composed_scene_plays_its_clip_whole_and_takes_no_motion() {
        let mut plan = plan_with_a_product_shot();
        let narration = narration(3_000);
        let composition =
            crate::Composition::read(r#"{"format": 1, "design": "title", "title": "Voyager"}"#)
                .unwrap();
        assert!(
            plan.set_scene_composed(2, Some(composition), SystemTime::UNIX_EPOCH)
                .unwrap()
        );
        plan.add_composed_clip(
            2,
            crate::ComposedClip {
                file: "composed-2.mp4".into(),
                fingerprint: "made for".into(),
                aspect: AspectRatio::Vertical,
                length: Duration::from_secs(1),
            },
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let strong = crate::MotionStrength::Strong;
        let cut = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical)
            .with_motion(
                crate::MotionDefault::new(crate::MotionPattern::Same(MotionKind::ZoomIn), strong),
                &plan,
            )
            .with_composed_whole(&plan);
        let item = &cut.video()[2];
        assert_eq!(
            item.source,
            VideoSource::Clip {
                file: "composed-2.mp4".into(),
                length: Duration::from_secs(1),
                stretched_from: None,
                from: Duration::ZERO,
            }
        );
        assert_eq!(item.motion, None, "the clip moves by itself");
        assert_eq!(item.framing_in(AspectRatio::Vertical), Framing::Fit);
        assert!(
            cut.video()[0].motion.is_some(),
            "a drawn scene keeps its zoom"
        );
    }

    #[test]
    fn a_composed_scene_is_shown_whole_and_never_pans() {
        let plan = plan_with_a_product_shot();
        let narration = narration(3_000);
        let strong = crate::MotionStrength::Strong;
        let kinds = |timeline: &Timeline| -> Vec<_> {
            timeline
                .video()
                .iter()
                .map(|item| item.motion.map(|motion| (motion.kind, motion.strength)))
                .collect()
        };
        // The varied pattern pans the second scene.
        let varied = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical).with_motion(
            crate::MotionDefault::new(crate::MotionPattern::Varied, strong),
            &plan,
        );
        assert_eq!(
            varied.video()[1].motion.map(|m| m.kind),
            Some(MotionKind::PanRight)
        );
        assert_eq!(
            kinds(&varied.with_composed_whole(&plan)),
            [
                Some((MotionKind::ZoomIn, strong)),
                Some((MotionKind::ZoomIn, strong)),
                Some((MotionKind::ZoomOut, strong)),
            ],
            "the pan became a zoom of the same strength, the drawn scenes kept theirs"
        );
        // A zoom out stays, and so does a still scene.
        for pattern in [
            crate::MotionPattern::Same(MotionKind::ZoomOut),
            crate::MotionPattern::None,
        ] {
            let cut = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical)
                .with_motion(crate::MotionDefault::new(pattern, strong), &plan);
            assert_eq!(kinds(&cut.clone().with_composed_whole(&plan)), kinds(&cut));
        }
        // Framed whole in a frame of any shape; a drawn scene keeps its
        // window.
        let cut = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape)
            .with_composed_whole(&plan)
            .with_aspect(AspectRatio::Vertical);
        let framings: Vec<_> = cut
            .video()
            .iter()
            .map(|item| item.framing_in(AspectRatio::Vertical))
            .collect();
        assert_eq!(framings, [Framing::FILL, Framing::Fit, Framing::FILL]);
        // A drawn scene pans as it did.
        let panned = Timeline::rough_cut(&plan, &narration, AspectRatio::Vertical).with_motion(
            crate::MotionDefault::new(crate::MotionPattern::Same(MotionKind::PanUp), strong),
            &plan,
        );
        assert_eq!(
            kinds(&panned.with_composed_whole(&plan)),
            [
                Some((MotionKind::PanUp, strong)),
                Some((MotionKind::ZoomIn, strong)),
                Some((MotionKind::PanUp, strong)),
            ]
        );
    }
}
