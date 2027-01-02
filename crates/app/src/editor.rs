//! The editor (PRD stories 56, 57, 68, 69): opening a video project shows
//! its rough cut, the timeline the scene plan and narration make
//! (`Timeline::rough_cut`), with a preview that plays it from proxies.
//!
//! Cut editing (stories 58, 59, 70): split, trim, move, reorder and delete
//! are domain edits (`bardo_domain::Edit`) the editor makes on its timeline
//! and saves at once, so the cut survives closing the project; undo and
//! redo walk the session's history. Cuts snap to the narration's words when
//! snapping is on. The saved cut belongs to the scene plan and narration it
//! was made on: a new plan or narration starts the editor over from the
//! rough cut, and says so. A scene's new image takes its place in the cut.
//!
//! The mix (stories 61-63) is part of the cut: each audio lane's level,
//! mute and solo, the music's ducking under the narration's words, and each
//! audio item's fades. Changing it is an edit like any other, saved and
//! undoable, and the preview plays it as the render will.
//!
//! Captions (stories 64-66) come with the cut: the narration's words
//! grouped into lines, in the channel's caption style. The user edits a
//! caption's text and its ends, deletes one, turns them off or picks
//! another style; each is an edit like any other. The preview burns them in
//! as the render will.
//!
//! Framing (story 67) is part of the cut too: the shape of the frame it is
//! made for, 16:9 or 9:16, and how each clip fills a 9:16 frame (a window
//! placed across the picture, or the whole picture with bars). Switching
//! the shape or moving a clip's window is an edit, saved and undoable, and
//! the preview plays it at the new shape.
//!
//! Performed clips (#193) belong to their take's stretch of the
//! narration: **Put on the cut** places one there, a scene picture can
//! cover part of it, and a piece moved off its narration says how far and
//! goes back in sync. A new rough cut puts each take's on, unless the
//! project turned that off.
//!
//! Opening or refreshing the editor queues a job for the proxies the
//! timeline lacks; editing never waits on it, clips without a proxy show
//! that they are building, and the preview waits until none is.
//!
//! The preview runs one ffmpeg child for pictures and one for sound, from
//! the playhead on; pausing or seeking stops them and seeking while playing
//! starts new ones (about a tenth of a second, ADR-0007). While it plays,
//! the sound sets the time: a picture is shown when the audio reaches it,
//! so the two never drift apart. Without a sound device the wall clock
//! does.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bardo_domain::{
    AspectRatio, AudioLane, CROP_STEPS, CaptionHighlight, CaptionLanguage, CaptionSources,
    CaptionSpan, CaptionStyle, CommentaryExcerptId, Composition, ContentLanguage, CropPosition,
    CutBasis, DepthFit, Design, DuckEnvelope, Ducking, Edge, Edit, EditError, ExcerptMix,
    ExcerptSound, FPS, Finish, FramedPicture, Framing, Generation, Graphics, HighlightPiece,
    HighlightVideo, History, ItemRef, Job, JobKind, JobState, LaneMix, MediaAsset, MediaAssetId,
    MediaKind, Motion, MotionDefault, MotionKind, MotionPattern, MotionStrength, MotionView,
    NarratedPart, Narration, NarrationRepository, Pane, PaneView, PartPlace, PerformedClip,
    PerformedPlace, PerformedSync, Picture, PictureSize, PieceFaces, PlayedTransition,
    ProjectFiles, Region, RepositoryError, SMALLEST_WINDOW, Scene, ScenePlanRepository, Shift,
    ShotWindow, SourceRange, StoredComposition, ThemeRepository, Timeline, TimelineRepository,
    Touches, Track, Transition, TranslationShown, TwoKind, TwoWindows, VideoFormat, VideoItem,
    VideoProject, VideoProjectId, VideoSource, WINDOW_STEPS, WindowPoint, WindowWay, frame_at,
    frame_time, min_length, nearest_frame, position_on, snap, source_on_end_card, window_centred,
    window_region, window_share,
};
use bardo_media::ffmpeg::{
    self, AudioClip, AudioTrack, CaptionLine, CaptionTrack, ClipSource, CreditPlace, CreditText,
    Dip, Duck, Extras, FramePoll, FrameSize, FrameStream, MediaError, RenderPlan, VideoClip,
    VideoFrame,
};
use bardo_media::{AudioOutput, MediaEngine, StreamPlayback};

use crate::attribution::{masked_source, names_source, source_over};
use crate::cut_suggestions::SuggestionsView;
use crate::proxies::{
    MediaTrouble, Peaks, ProxiesCheckpoint, ProxiesPayload, ProxyKind, ProxyOrder, proxy_name,
};
use crate::publications::whole_millis;
use crate::scenes::to_json;
use crate::still_depths::{DepthsPayload, depth_name};
use crate::{Bardo, Pictured, Text};

/// Preview pictures at the proxies' 540 lines.
pub const PREVIEW_LANDSCAPE: (u32, u32) = (960, 540);
/// A 9:16 window of the 16:9 picture, 540 lines high (even width).
pub const PREVIEW_PORTRAIT: (u32, u32) = (304, 540);

/// How long the preview waits for its sound before playing without it.
const AUDIO_PATIENCE: Duration = Duration::from_secs(1);
/// How far short of the end the sound may stop and still count as done.
const SOUND_END_SLACK: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum EditorError {
    #[error("video project not found")]
    ProjectNotFound,
    /// Proxies are still building, or the timeline is empty.
    #[error("the preview is not ready")]
    PreviewNotReady,
    /// Every proxy of the timeline is there or being built.
    #[error("no proxy to build")]
    NothingToRetry,
    #[error("the preview could not start: {0}")]
    Preview(#[from] MediaError),
    /// Nothing under the playhead to split, or nothing selected to delete.
    #[error("nothing to cut there")]
    NothingToCut,
    #[error("the edit could not be made: {0}")]
    Edit(#[from] EditError),
    /// The edit was made but could not be saved; the cut is as it was.
    #[error("the edit could not be saved: {0}")]
    NotSaved(RepositoryError),
    /// The edit would bring a file that waits outside the bin (a picture,
    /// until found scenes turn it into footage) or one removed from the
    /// video onto the cut.
    #[error("the edit would bring a file waiting outside the media bin onto the cut")]
    HeldBack,
    /// Footage on the basis of commentary goes on the cut in excerpts, picked
    /// on its map (#479).
    #[error("this footage goes on the cut in excerpts")]
    InExcerpts,
    /// The excerpt was removed: an undo cannot bring it back.
    #[error("the excerpt was removed")]
    ExcerptGone,
    /// An excerpt the cut plays is taken off it before it is removed.
    #[error("the cut plays the excerpt")]
    ExcerptOnCut,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl EditorError {
    /// What the editor says.
    pub fn message(&self) -> Text {
        match self {
            EditorError::ProjectNotFound => Text::ProjectNotFound,
            EditorError::PreviewNotReady => Text::EditorPreviewBuilding,
            EditorError::NothingToRetry => Text::EditorNothingToRetry,
            EditorError::Preview(MediaError::NotFound { .. }) => Text::EditorFfmpegMissing,
            EditorError::Preview(_) => Text::EditorPreviewFailed,
            EditorError::NothingToCut => Text::EditorNothingToCut,
            EditorError::Edit(EditError::InvalidText) => Text::EditorCaptionTextInvalid,
            EditorError::Edit(EditError::NotHeard) => Text::EditorPerformedNotHeard,
            EditorError::Edit(_) => Text::EditorCannotEdit,
            EditorError::NotSaved(_) => Text::EditorEditNotSaved,
            EditorError::HeldBack => Text::EditorHeldBack,
            EditorError::InExcerpts => Text::ExcerptsOnly,
            EditorError::ExcerptGone => Text::ExcerptGone,
            EditorError::ExcerptOnCut => Text::ExcerptOnCut,
            EditorError::Repository(_) => Text::EditorNotLoaded,
        }
    }
}

/// Where a clip's media stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipMedia {
    /// Its proxy is ready to preview.
    Ready,
    /// Its proxy is waiting or being built.
    Building,
    /// The scene has no image, or its file is gone from the project folder.
    Missing,
    /// Building its proxy failed; the job keeps ffmpeg's own words.
    ProxyFailed(MediaTrouble),
    /// Building its proxy was cancelled.
    ProxyCancelled,
}

impl ClipMedia {
    pub fn needs_attention(&self) -> bool {
        matches!(
            self,
            ClipMedia::Missing | ClipMedia::ProxyFailed(_) | ClipMedia::ProxyCancelled
        )
    }
}

/// What a clip of the video track shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipShows {
    /// A scene, from 0.
    Scene(usize),
    /// Imported footage, by its file name as the user had it.
    Footage(String),
    /// A stretch of the highlight's piece, with its own voice (#708).
    Piece,
    /// The highlight behind what a narrator says before it or after it
    /// (#715).
    Narrated(PartPlace),
}

impl ClipShows {
    /// The scene, if it shows one.
    pub fn scene(&self) -> Option<usize> {
        match self {
            ClipShows::Scene(scene) => Some(*scene),
            ClipShows::Footage(_) | ClipShows::Piece | ClipShows::Narrated(_) => None,
        }
    }
}

/// One clip of the video track as the editor shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipView {
    pub shows: ClipShows,
    /// The file it plays, if any.
    pub file: Option<String>,
    /// Whether it is a video clip (else a still image or nothing).
    pub is_clip: bool,
    pub at: Duration,
    pub duration: Duration,
    /// Where in the clip it starts (zero for a still).
    pub start: Duration,
    pub media: ClipMedia,
    /// What stands for the scene: its image, or the moment of its clip
    /// when it is only a clip.
    pub thumbnail: Option<Pictured>,
    /// Where the file is.
    pub path: Option<PathBuf>,
    /// The generation of the scene's image, and of its clip when it plays
    /// one: provider and model for the inspector.
    pub image: Option<Generation>,
    pub clip: Option<Generation>,
    /// Whether it shows a picture Bardo composed from a product image
    /// (#278): it only zooms, so a pan asked for plays as a zoom in.
    pub composed: bool,
    /// Whether it shows found media: no model made it (#444).
    pub found: bool,
    /// How a motion with depth sits on its still (#480).
    pub depth_fit: DepthFit,
    /// Where the still's depth stands, while its motion has depth.
    pub depth: Option<ClipDepth>,
    /// Set when it is a clip the cut plays slower than it was made, to
    /// last as long as its scene (#260).
    pub slowed: Option<SlowedClip>,
    /// The scene's narration.
    pub text: String,
    /// What it performs, when it is a performed clip of the narration.
    pub performance: Option<ClipPerformance>,
    /// Set when it plays a composed or a custom scene's clip (#473, #741):
    /// drawn by Bardo, never animated.
    pub composed_scene: Option<ComposedInCut>,
}

/// Where the depth of a still that moves with depth stands (#480). Until it
/// is ready the preview moves the still without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipDepth {
    Ready,
    /// Waiting for the depth job, or in it.
    Reading,
    /// It could not be read, with why.
    Failed(String),
    /// The job was cancelled before it got there.
    Cancelled,
}

impl ClipDepth {
    /// Whether it waits for the user to try again.
    pub fn needs_retry(&self) -> bool {
        matches!(self, ClipDepth::Failed(_) | ClipDepth::Cancelled)
    }
}

/// A composed or a custom scene's clip in the cut (#473).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComposedInCut {
    /// The scene it shows, from 0: *Open in Scenes* picks it there.
    pub scene: usize,
    /// It is a custom scene's: a page a model wrote, filmed (#741).
    pub custom: bool,
    /// It is a 3D scene's: drawn by the user's Blender (#735).
    pub three_d: bool,
    /// A trim or an outgoing transition ends it before every element has
    /// settled: *An element is still moving at the cut*.
    pub moving_at_cut: bool,
    /// It shows a character of the World (#826).
    pub character: bool,
    /// The clip or the narration was moved, so the character's mouth does
    /// not follow the voice here (#826).
    pub mouth_apart: bool,
}

/// Whether composed `scene` still has an element moving when its clip
/// stops showing at `shown` from its start (#473).
pub(crate) fn composed_moving_at(
    scene: &Scene,
    narration: Option<&Narration>,
    shown: Duration,
) -> bool {
    let Some(composition) = scene.composition().and_then(|stored| stored.composition()) else {
        return false;
    };
    let words = crate::composed_scenes::scene_words(narration, scene);
    let timing = bardo_domain::entrances(&composition.elements(), &words, scene.duration());
    shown < bardo_domain::settled_at(&timing)
}

/// A scene's clip played slower than it was made: `recorded` of clip
/// lasts `played`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlowedClip {
    pub recorded: Duration,
    pub played: Duration,
}

/// A performed piece of the video track (#193).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipPerformance {
    /// Its take, from 1.
    pub take: u32,
    /// Whether it plays with the narration it belongs to.
    pub sync: PerformedSync,
    /// Whether **Put back in sync** can move it there.
    pub can_sync: bool,
}

/// One imported file as the media bin lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct BinMedia {
    pub asset: MediaAsset,
    /// Where its proxy stands (waveform peaks for audio).
    pub media: ClipMedia,
    /// Peaks of an audio file's waveform, once built; `peaks_per_second`
    /// of them, over the file's own time.
    pub peaks: Option<(u32, Vec<f32>)>,
    /// The take it performs, from 1, when it is a performed clip of the
    /// narration: it can go on the cut at its take.
    pub take: Option<u32>,
}

/// The recording a video's narration was taken from, which the bin offers
/// to bring into the media (#477).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinRecording {
    /// The file's name as the user had it.
    pub name: String,
    /// Its copy in the project folder.
    pub path: PathBuf,
    pub duration: Duration,
}

/// One scene as the bin lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct BinScene {
    pub index: usize,
    /// Its stretch of the narration.
    pub start: Duration,
    pub end: Duration,
    pub duration: Duration,
    /// What it shows on the cut.
    pub source: VideoSource,
    /// The prompt of its picture, or what a custom scene must show.
    pub prompt: String,
    /// The design of a composed scene, said in place of the prompt it kept
    /// from before.
    pub design: Option<Design>,
    /// Whether it shows found media, said in place of the prompt too.
    pub found: bool,
    pub thumbnail: Option<Pictured>,
    /// What it still waits for, with nothing to show on the cut.
    pub waits: Option<SceneWaits>,
}

/// What a scene with nothing to show yet waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneWaits {
    /// Bardo composes its picture or its clip by itself.
    Composing,
    /// It has no picture and no clip.
    Clip,
}

impl SceneWaits {
    fn of(scene: &Scene, source: &VideoSource) -> Option<Self> {
        if *source != VideoSource::Missing {
            return None;
        }
        let composed = scene.shows_composed_shot()
            || scene.is_composed_scene()
            || scene.is_custom_scene()
            || scene.is_three_d_scene();
        Some(if composed {
            Self::Composing
        } else {
            Self::Clip
        })
    }
}

/// A narrated word on the narration track, where the cut plays it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordMark {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// The narration track (A1).
#[derive(Debug, Clone, PartialEq)]
pub struct NarrationTrack {
    pub file: String,
    /// How long the narration file is.
    pub duration: Duration,
    /// The words the cut keeps, at their timeline times.
    pub words: Vec<WordMark>,
    /// Peaks of its waveform, once built; `peaks_per_second` of them, over
    /// the file's own time.
    pub peaks: Option<(u32, Vec<f32>)>,
    /// The same of each other file it plays: what a narrator says around a
    /// highlight (#715).
    pub parts: Vec<(String, (u32, Vec<f32>))>,
}

/// A clip that needs the user: what the banner names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipProblem {
    pub shows: ClipShows,
    pub file: Option<String>,
    pub media: ClipMedia,
    /// Whether it is a custom scene: what it lacks is a clip, not an image.
    pub custom: bool,
}

/// What opening the editor shows, read again whenever jobs move.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorView {
    pub project: VideoProject,
    pub channel_name: String,
    /// The channel's default transition: what goes on a cut unless the
    /// user picks another.
    pub transition: Transition,
    /// The channel's motions for new cuts; its strength is what a motion
    /// picked for a still takes.
    pub motion: MotionDefault,
    /// `None` until the project has a narration and a scene plan, or a
    /// highlight's piece (#708).
    pub timeline: Option<Timeline>,
    /// What the timeline is cut on, when there is one.
    pub basis: Option<CutBasis>,
    /// Whether a saved cut was left behind because the scenes or narration
    /// changed since it was made.
    pub cut_outdated: bool,
    /// Where the narration's words start and end on the timeline: what
    /// cuts snap to.
    pub word_boundaries: Vec<Duration>,
    /// When the first scene that writes text of its own starts.
    pub first_text_at: Option<Duration>,
    /// How the music ducks under the narration, while ducking is on.
    pub ducking: Option<DuckEnvelope>,
    /// Where the captions show on the timeline, in order.
    pub captions: Vec<CaptionSpan>,
    /// Whether the project has a narration, or a highlight's voice (the
    /// empty state says what is missing).
    pub has_narration: bool,
    /// Whether the narration changed since the scenes were planned.
    pub stale: bool,
    /// One per video item of the timeline, in order.
    pub clips: Vec<ClipView>,
    pub scenes: Vec<BinScene>,
    /// The project's imported media, oldest first.
    pub media: Vec<BinMedia>,
    /// The user's own recording, while it is not in the media too.
    pub recording: Option<BinRecording>,
    pub narration: Option<NarrationTrack>,
    /// Proxies ready, of those the timeline plays.
    pub proxies_ready: usize,
    pub proxies_total: usize,
    /// The project's latest proxies job.
    pub job: Option<Job>,
    /// The project's latest job reading the depth of stills (#480).
    pub depth_job: Option<Job>,
    /// The AI cut suggestions on the cut, and asking for more.
    pub suggestions: SuggestionsView,
    /// Whether the project's media has performed clips of the narration.
    pub has_performed: bool,
    /// Whether a new rough cut puts each take's performed clip on.
    pub performed_in_rough_cut: bool,
    /// The AI bridges asked for over cuts (#363), oldest first.
    pub bridges: Vec<crate::bridges::BridgeView>,
    /// How much of the cut shows someone else's material (#444); `None`
    /// when nothing of it does.
    pub reuse: Option<crate::ReuseNotice>,
    /// The video's excerpts for commentary (#479); `None` while it has no
    /// footage on that basis.
    pub excerpts: Option<crate::EditorExcerpts>,
    /// Where the picture does not change for longer than the video's limit
    /// (#475); `None` when nowhere.
    pub pacing: Option<crate::PacingNotice>,
    /// The highlight the video is, whose source the preview credits over
    /// the picture as the render does (#709), and in which language.
    pub highlight: Option<(HighlightVideo, ContentLanguage)>,
    /// The language of the channel, or of a loose video's own settings.
    pub channel_language: ContentLanguage,
    /// What the captions of a highlight are filled from in the other
    /// language they have (#718).
    pub caption_sources: CaptionSources,
    /// The channel's colours, which a highlight's progress bar and end card
    /// take (#713).
    pub graphics: Graphics,
    /// A highlight's shots and the faces in them, which its vertical frame
    /// follows (#710). One shot of nobody while nobody looked.
    pub faces: Option<Arc<PieceFaces>>,
}

impl EditorView {
    /// Whether there is nothing to play: no timeline yet, or every item cut
    /// away.
    pub fn is_empty(&self) -> bool {
        self.timeline.as_ref().is_none_or(Timeline::is_empty)
    }

    /// Whether the cut narrates with no music under it and nobody chose so
    /// (#856). A highlight's form asks about its soundtrack.
    pub fn lacks_music(&self) -> bool {
        !self.project.is_highlight()
            && !self.voice_is_tied()
            && self.timeline.as_ref().is_some_and(Timeline::lacks_music)
    }

    /// Whether the cut takes an opening line on screen: a highlight's, with the
    /// rest of its text and rhythm, and a narrated video's (#863), but not an
    /// ad's, whose texts on screen are its own.
    pub fn takes_an_opening_line(&self) -> bool {
        self.timeline.is_some()
            && (self.voice_is_tied() || crate::touches::takes_an_opening(&self.project))
    }

    /// Whether the opening line shows over a scene with text of its own.
    pub fn opening_meets_text(&self) -> bool {
        let shown = (self.timeline.as_ref()).and_then(Timeline::opening_line_span);
        matches!((shown, self.first_text_at), (Some((_, until)), Some(at)) if at < until)
    }

    /// Whether the narration track is a highlight's own voice: it goes where
    /// its picture goes, and is neither moved alone nor faded (#708).
    pub fn voice_is_tied(&self) -> bool {
        self.timeline.as_ref().is_some_and(Timeline::is_tied)
    }

    /// Where `item` sits on the timeline and how long it is.
    pub fn span(&self, item: ItemRef) -> Option<(Duration, Duration)> {
        self.timeline.as_ref()?.span(item)
    }

    pub fn duration(&self) -> Duration {
        self.timeline
            .as_ref()
            .map_or(Duration::ZERO, Timeline::duration)
    }

    /// Whether proxies are still waiting or building.
    pub fn is_building(&self) -> bool {
        self.waits_for_proxies() || self.job.as_ref().is_some_and(|job| job.state().is_active())
    }

    /// Whether a clip on the cut waits for its proxy.
    pub fn waits_for_proxies(&self) -> bool {
        self.clips
            .iter()
            .any(|clip| clip.media == ClipMedia::Building)
    }

    /// Whether the depth of its stills is being read.
    pub fn is_reading_depth(&self) -> bool {
        self.depth_job
            .as_ref()
            .is_some_and(|job| job.state().is_active())
    }

    /// How many clips move with depth, and how many of them have it ready.
    pub fn depths(&self) -> (usize, usize) {
        let deep = self.clips.iter().filter_map(|clip| clip.depth.as_ref());
        deep.fold((0, 0), |(all, ready), depth| {
            (all + 1, ready + usize::from(*depth == ClipDepth::Ready))
        })
    }

    /// Whether a still that moves with depth waits after a read that failed.
    pub fn has_failed_depth(&self) -> bool {
        let failed = |clip: &ClipView| matches!(clip.depth, Some(ClipDepth::Failed(_)));
        self.clips.iter().any(failed)
    }

    /// Whether giving the motion with depth of video item `from` to every
    /// still leaves some without it, since it may bend them.
    pub fn leaves_depth_out(&self, from: usize) -> bool {
        let fits = |fit: DepthFit| {
            (self.clips.iter().enumerate())
                .any(|(index, clip)| index != from && clip.depth_fit == fit)
        };
        let holds = self.depth_fit(from) == DepthFit::Holds || fits(DepthFit::Holds);
        holds && fits(DepthFit::Bends)
    }

    /// How a motion with depth sits on video item `index`.
    fn depth_fit(&self, index: usize) -> DepthFit {
        self.clips
            .get(index)
            .map_or(DepthFit::Never, |clip| clip.depth_fit)
    }

    /// Clips the banner names.
    pub fn problems(&self) -> Vec<ClipProblem> {
        self.clips
            .iter()
            .filter(|clip| clip.media.needs_attention())
            .map(|clip| ClipProblem {
                shows: clip.shows.clone(),
                file: clip.file.clone(),
                media: clip.media.clone(),
                custom: (clip.composed_scene.as_ref())
                    .is_some_and(|scene| scene.custom || scene.three_d),
            })
            .collect()
    }

    /// The clip under `time`.
    pub fn clip_at(&self, time: Duration) -> Option<usize> {
        self.timeline.as_ref()?.video_at(time)
    }

    /// The narration item under `time`.
    pub fn narration_at(&self, time: Duration) -> Option<usize> {
        self.timeline.as_ref()?.narration_at(time)
    }

    /// The imported file named `file` in the project folder.
    pub fn media_file(&self, file: &str) -> Option<&BinMedia> {
        self.media.iter().find(|media| media.asset.file == file)
    }

    /// The scene a rough cut shows where the cut plays `time`: the one
    /// whose stretch of the narration holds the moment heard there.
    pub fn scene_under(&self, time: Duration) -> Option<usize> {
        let timeline = self.timeline.as_ref()?;
        let heard = timeline
            .narration_at(time)
            .map(|index| &timeline.narration()[index])
            .map_or(time, |item| item.start + (time - item.at));
        self.scenes
            .iter()
            .find(|scene| scene.start <= heard && heard < scene.end)
            .or_else(|| self.scenes.iter().rev().find(|scene| scene.start <= heard))
            .or_else(|| self.scenes.first())
            .map(|scene| scene.index)
    }
}

/// How long before a bridge its preview starts, to see the cut into it.
const BRIDGE_LEAD_IN: Duration = Duration::from_secs(1);

/// What the user asks of the timeline. `reach` is how far a cut may move to
/// land on a word (zero, or snapping off, keeps it where it is).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EditAction {
    /// Splits the selected item if the playhead is inside it, else the
    /// video clip under the playhead.
    SplitAtPlayhead {
        reach: Duration,
    },
    /// Moves an edge of `item` to `to`.
    Trim {
        item: ItemRef,
        edge: Edge,
        to: Duration,
        reach: Duration,
    },
    /// Brings back `by` of what `item` leaves out before its start: the
    /// way to lengthen the first clip, which has no time before it to
    /// move its edge to.
    Lengthen {
        item: ItemRef,
        by: Duration,
    },
    /// Moves an audio item to start at `to`.
    Move {
        item: ItemRef,
        to: Duration,
    },
    /// Takes video clip `from` to position `to`.
    Reorder {
        from: usize,
        to: usize,
    },
    /// Removes the selected item.
    DeleteSelection,
    /// Sets an audio lane's level, mute and solo.
    SetLane {
        lane: AudioLane,
        mix: LaneMix,
    },
    /// Turns the music's ducking on or off, or changes its depth.
    SetDucking(Ducking),
    /// Sets whether an excerpt plays its own sound (#752), and how loud.
    SetExcerptSound {
        excerpt: CommentaryExcerptId,
        sound: ExcerptSound,
    },
    /// Sets the level of every excerpt's sound, and mutes them.
    SetExcerptMix(ExcerptMix),
    /// Sets an audio item's fades, cut short to fit in it.
    SetFades {
        item: ItemRef,
        fade_in: Duration,
        fade_out: Duration,
    },
    /// Burns the captions in, or not.
    ShowCaptions(bool),
    SetCaptionStyle(CaptionStyle),
    /// Lights the spoken word in a colour, or not.
    SetCaptionHighlight(CaptionHighlight),
    /// Cuts for a frame of another shape.
    SetAspect(AspectRatio),
    /// Grades every picture of the cut in another finish (#445).
    SetFinish(Finish),
    /// Keeps video clip `index` as it is under the cut's finish
    /// (conformed only), or lets the finish grade it again.
    SetKeptAsIs {
        index: usize,
        kept: bool,
    },
    /// Sets how video clip `index` fills a 9:16 frame.
    SetFraming {
        index: usize,
        framing: Framing,
    },
    /// What the window of a highlight's shot holds, by when the shot starts
    /// in the piece; `None` goes back to following who speaks (#710).
    SetShotWindow {
        shot: Duration,
        window: Option<ShotWindow>,
    },
    /// Comes closer while `line` of a highlight's piece is said, or no
    /// longer (#717).
    SetCloser {
        line: SourceRange,
        closer: bool,
    },
    /// Places an imported file on `track` at the playhead: footage on the
    /// video track at the nearest cut, audio on the music or SFX track.
    Place {
        asset: MediaAssetId,
        track: Track,
    },
    /// Places the stretch of an imported file picked on its footage map, at
    /// the cut nearest to the playhead (#477).
    PlaceStretch {
        asset: MediaAssetId,
        stretch: SourceRange,
    },
    /// Splits the video clip under `at`, exactly there (a frame the caller
    /// picked, as an accepted cut suggestion's).
    CutPicture {
        at: Duration,
    },
    /// Sets the transition into video clip `index` (`None` for a cut).
    SetTransition {
        index: usize,
        transition: Option<Transition>,
    },
    /// Puts the channel's default transition on the cut nearest the
    /// playhead, and selects the clip it leads into. A cut that has a
    /// transition keeps it: the clip is only selected.
    TransitionAtPlayhead,
    /// Puts `transition` on every cut between clips (`None` makes them
    /// all cuts).
    TransitionEverywhere(Option<Transition>),
    /// Sets how the view moves over video clip `index`'s still (`None`:
    /// it stays still).
    SetMotion {
        index: usize,
        motion: Option<Motion>,
    },
    /// Puts `motion` on every still (`None`: they all stay still).
    MotionEverywhere(Option<Motion>),
    /// Gives the stills a varied pattern of motions at `strength`, with
    /// depth or without, so no still moves the way the one before it did.
    VaryMotion {
        strength: MotionStrength,
        depth: bool,
    },
    /// Puts a performed clip on the cut where the cut plays its take.
    PutOnCut {
        asset: MediaAssetId,
    },
    /// Covers video item `index` with scene `scene`'s picture, from the
    /// playhead for `length`, cut short where the item ends. The playhead
    /// snaps within the item only; outside it, the cover is refused.
    Cover {
        index: usize,
        scene: usize,
        length: Duration,
        reach: Duration,
    },
    /// Moves performed piece `index` back to the narration it belongs to.
    PutBackInSync {
        index: usize,
    },
    Undo,
    Redo,
}

/// The size the preview draws a frame of `aspect` at.
pub fn preview_size(aspect: AspectRatio) -> FrameSize {
    let (width, height) = match aspect {
        AspectRatio::Landscape => PREVIEW_LANDSCAPE,
        AspectRatio::Vertical => PREVIEW_PORTRAIT,
    };
    FrameSize::new(width, height)
}

/// A clip's framing as the media engine crops or fits it: the same window
/// `bardo_domain::crop_window` gives.
pub fn media_framing(framing: Framing) -> ffmpeg::Framing {
    match framing {
        Framing::Crop(position) => {
            let (x, y) = position.fractions();
            ffmpeg::Framing::Crop { x, y }
        }
        Framing::Fit => ffmpeg::Framing::Fit,
        Framing::Blur => ffmpeg::Framing::Blur,
        // Only a highlight's piece has someone to follow
        // (`followed_framing`).
        Framing::Follow => ffmpeg::Framing::Crop { x: 0.5, y: 0.5 },
    }
}

/// The way of a window as the media engine moves it.
fn media_way(path: &[WindowPoint]) -> Vec<ffmpeg::PathPoint> {
    path.iter()
        .map(|point| {
            let (x, y) = point.position.fractions();
            ffmpeg::PathPoint { at: point.at, x, y }
        })
        .collect()
}

/// A stretch of a highlight's piece as the media engine frames it (#710,
/// #717).
fn framed_piece(picture: &FramedPicture, source: PictureSize) -> ffmpeg::Framing {
    let window = |way: &WindowWay, shape: (u32, u32)| {
        let (across, down) = window_share(source, shape, way.size);
        ffmpeg::Window {
            across,
            down,
            way: media_way(&way.path),
        }
    };
    match picture {
        FramedPicture::Set(framing) => media_framing(*framing),
        FramedPicture::Follow(path) => match path[..] {
            [] => media_framing(Framing::Follow),
            [only] => media_framing(Framing::Crop(only.position)),
            _ => ffmpeg::Framing::Path(media_way(path)),
        },
        FramedPicture::Close(way) => ffmpeg::Framing::Close(window(way, (9, 16))),
        FramedPicture::Near {
            size,
            position,
            framing,
        } => {
            let (x, y) = position.fractions();
            ffmpeg::Framing::Near {
                share: f32::from(*size) / f32::from(WINDOW_STEPS),
                x,
                y,
                blur: *framing == Framing::Blur,
            }
        }
        FramedPicture::Two {
            split,
            top,
            bottom,
            text_above,
        } => {
            let [upper, lower] = split.shapes();
            let pane = |view: &PaneView, shape| match view {
                PaneView::Whole => ffmpeg::Pane::Whole,
                PaneView::Window(way) => ffmpeg::Pane::Window(window(way, shape)),
            };
            ffmpeg::Framing::Stacked {
                top_share: f32::from(split.percent()) / 100.0,
                top: pane(top, upper),
                bottom: pane(bottom, lower),
                text_above: *text_above,
            }
        }
    }
}

/// The shot of a highlight under the playhead, in a selected clip whose
/// window follows who speaks: what the inspector and the preview let the
/// user change (#710).
#[derive(Debug, Clone, PartialEq)]
pub struct ShotInHand {
    /// The selected clip.
    pub clip: usize,
    /// Its place among the shots the clip shows, from 0, and how many there
    /// are.
    pub place: usize,
    pub shots: usize,
    /// When it starts in the piece, or where its pick is: what
    /// [`EditAction::SetShotWindow`]
    /// takes.
    pub starts: Duration,
    /// Where each face of the shot is at the playhead, from left to right.
    pub faces: Vec<Region>,
    /// Which of them speaks, where that is known.
    pub speaking: Option<usize>,
    /// The face the window holds, if it holds one.
    pub held: Option<usize>,
    /// What the user picked; `None` follows who speaks.
    pub pick: Option<ShotWindow>,
    /// Where the window is at the playhead.
    pub position: CropPosition,
    /// The size of the picture the window is over.
    pub picture: PictureSize,
    /// The two windows it is shown in, if not one (#717).
    pub two: Option<TwoInHand>,
    /// The two windows Bardo would show it in, if it would.
    pub proposal: Option<TwoWindows>,
    /// What it starts from in two windows: two people, a camera and its
    /// screen.
    pub asked: [TwoWindows; 2],
    /// Whether a camera was found over the picture.
    pub camera: bool,
}

/// How much one step of a window's size is, in [`WINDOW_STEPS`].
const WINDOW_STEP: u16 = 50;

/// Two windows of a shot in hand (#717).
#[derive(Debug, Clone, PartialEq)]
pub struct TwoInHand {
    pub windows: TwoWindows,
    /// Where the upper and the lower one are at the playhead; `None` shows
    /// all of the picture.
    pub seen: [Option<WindowInHand>; 2],
}

/// One of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowInHand {
    /// Of the largest of its shape, in [`WINDOW_STEPS`].
    pub size: u16,
    /// The share of the picture it takes, across and down.
    pub share: (f32, f32),
    pub position: CropPosition,
}

impl WindowInHand {
    /// Where it is, in shares of the picture.
    pub fn region(&self) -> Region {
        window_region(self.share, self.position)
    }

    /// Its position moved by these shares of the picture.
    pub fn dragged(&self, dx: f32, dy: f32) -> CropPosition {
        let axis = |step: u16, share: f32, by: f32| {
            let room = 1.0 - share;
            if room <= f32::EPSILON {
                return step;
            }
            let steps = f32::from(CROP_STEPS);
            (f32::from(step) + by / room * steps)
                .round()
                .clamp(0.0, steps) as u16
        };
        CropPosition::new(
            axis(self.position.x(), self.share.0, dx),
            axis(self.position.y(), self.share.1, dy),
        )
    }

    /// The same one placed by hand at `position`.
    pub fn at(&self, position: CropPosition) -> Pane {
        Pane::At {
            position,
            size: self.size,
        }
    }

    /// The same one these steps further across and down; `None` where it is
    /// at the edge already.
    pub fn nudged(&self, across: i32, down: i32) -> Option<Pane> {
        let axis = |step: u16, share: f32, by: i32| match 1.0 - share > f32::EPSILON {
            true => (i32::from(step) + by).clamp(0, i32::from(CROP_STEPS)) as u16,
            false => step,
        };
        let position = CropPosition::new(
            axis(self.position.x(), self.share.0, across),
            axis(self.position.y(), self.share.1, down),
        );
        (position != self.position).then(|| self.at(position))
    }

    /// How much closer it is than the largest of its shape, in percent.
    pub fn zoom(&self) -> u32 {
        (u32::from(WINDOW_STEPS) * 100).div_ceil(u32::from(self.size.max(1)))
    }

    /// A step larger or smaller around the same middle; `None` at the end.
    pub fn sized(&self, larger: bool) -> Option<Pane> {
        let size = match larger {
            true => (self.size + WINDOW_STEP).min(WINDOW_STEPS),
            false => self.size.saturating_sub(WINDOW_STEP).max(SMALLEST_WINDOW),
        };
        let by = f32::from(size) / f32::from(self.size.max(1));
        let middle = self.region();
        (size != self.size).then(|| Pane::At {
            position: window_centred((self.share.0 * by, self.share.1 * by), middle.x, middle.y),
            size,
        })
    }
}

/// A preview playing (or about to: waiting for its first picture and
/// sound).
struct Playing {
    frames: FrameStream,
    /// A decoded picture not yet due.
    pending: Option<VideoFrame>,
    audio: Option<Box<dyn StreamPlayback>>,
    from: Duration,
    asked_at: Instant,
    started_at: Option<Instant>,
}

impl Playing {
    /// Its sound was playing, and something else took its place.
    fn is_silenced(&self) -> bool {
        self.started_at.is_some() && self.audio.as_ref().is_some_and(|audio| audio.is_paused())
    }
}

/// The editor of one project: its view, the playhead, the selection and
/// the preview. Lives with the screen; `Bardo::refresh_editor` brings it up
/// to date when jobs move.
pub struct Editor {
    view: EditorView,
    media: Arc<dyn MediaEngine>,
    audio: Arc<dyn AudioOutput>,
    files: Arc<dyn ProjectFiles>,
    playhead: Duration,
    selection: Option<ItemRef>,
    /// An audio lane picked by its header, whose mix the inspector shows;
    /// never with an item selected.
    lane: Option<AudioLane>,
    playing: Option<Playing>,
    /// The one picture asked for while paused.
    still: Option<FrameStream>,
    /// The whole picture under the playhead, on its way, while the window
    /// of a highlight's shot is in hand ([`Editor::shot_in_hand`]).
    whole: Option<FrameStream>,
    /// The last preview problem, until the next play or seek.
    error: Option<Text>,
    /// The edits of this session, to undo and redo.
    history: History,
    /// Whether cuts snap to the narration's words.
    snapping: bool,
    /// Whether opening found the saved cut left behind, until the next
    /// edit.
    cut_reset: bool,
    /// The made bridge the preview plays on its cut, without placing it
    /// (#363).
    trial: Option<bardo_domain::BridgeId>,
}

impl Editor {
    pub fn view(&self) -> &EditorView {
        &self.view
    }

    pub fn project(&self) -> VideoProjectId {
        self.view.project.id
    }

    pub fn playhead(&self) -> Duration {
        self.playhead
    }

    pub fn selection(&self) -> Option<ItemRef> {
        self.selection
    }

    /// Whether clips play after the selected one, over tracks that do not
    /// move with them: footage just put there made them play later than
    /// the narration and the music they were cut to (#877).
    pub fn selected_clip_pushes(&self) -> bool {
        let Some(timeline) = &self.view.timeline else {
            return false;
        };
        let sounds = AudioLane::ALL
            .iter()
            .any(|lane| !timeline.audio(*lane).is_empty());
        sounds && (self.selected_clip()).is_some_and(|index| index + 1 < self.view.clips.len())
    }

    /// The audio lane picked by its header.
    pub fn selected_lane(&self) -> Option<AudioLane> {
        self.lane
    }

    /// The selected video clip, if a clip is selected.
    pub fn selected_clip(&self) -> Option<usize> {
        self.selection
            .filter(|item| item.track == Track::Video)
            .map(|item| item.index)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn snapping(&self) -> bool {
        self.snapping
    }

    pub fn set_snapping(&mut self, on: bool) {
        self.snapping = on;
    }

    /// Whether the saved cut was left behind on opening because the scenes
    /// or narration changed; until the next edit.
    pub fn cut_reset(&self) -> bool {
        self.cut_reset
    }

    /// Where a cut aimed at `time` lands: on the nearest word boundary
    /// within `reach` when snapping is on, else on the nearest frame. The
    /// flag says it found a word.
    pub fn snapped(&self, time: Duration, reach: Duration) -> (Duration, bool) {
        let word = self
            .snapping
            .then(|| snap(time, &self.view.word_boundaries, reach))
            .flatten();
        (
            frame_time(nearest_frame(word.unwrap_or(time))),
            word.is_some(),
        )
    }

    /// How far a trim of `item`'s `edge` toward `to` moves it, within what
    /// the item allows.
    fn trim_shift(
        &self,
        item: ItemRef,
        edge: Edge,
        to: Duration,
        reach: Duration,
    ) -> Option<Shift> {
        let timeline = self.view.timeline.as_ref()?;
        let (at, duration) = timeline.span(item)?;
        let from = match edge {
            Edge::Start => at,
            Edge::End => at + duration,
        };
        let (earliest, latest) = timeline.trim_limits(item, edge).ok()?;
        let (to, _) = self.snapped(to, reach);
        if item.track == Track::Captions {
            // A caption's ends live in the narration file: move the end
            // from where it shows, which a cut may have clipped.
            let caption = timeline.captions().lines().get(item.index)?;
            let (shown_at, shown) = timeline.caption_edge(item.index, edge)?;
            let end = match edge {
                Edge::Start => caption.start,
                Edge::End => caption.end,
            };
            let target = Shift::between(shown_at, to)
                .move_time(shown)
                .unwrap_or(Duration::ZERO);
            return Some(Shift::between(end, target).clamp(earliest, latest));
        }
        Some(Shift::between(from, to).clamp(earliest, latest))
    }

    /// Where `item` would sit while its `edge` is dragged to `to`: its new
    /// start and length, before the clips after it follow.
    pub fn trim_preview(
        &self,
        item: ItemRef,
        edge: Edge,
        to: Duration,
        reach: Duration,
    ) -> Option<(Duration, Duration)> {
        let (at, duration) = self.view.span(item)?;
        let mut shift = self.trim_shift(item, edge, to, reach)?;
        if item.track == Track::Captions {
            // The shift moves the end in the file; on screen it moves from
            // where the end shows.
            let timeline = self.view.timeline.as_ref()?;
            let caption = timeline.captions().lines().get(item.index)?;
            let (_, shown) = timeline.caption_edge(item.index, edge)?;
            let end = match edge {
                Edge::Start => caption.start,
                Edge::End => caption.end,
            };
            shift = Shift::between(shown, shift.move_time(end)?);
        }
        let end = at + duration;
        Some(match edge {
            Edge::Start => {
                let start = shift.move_time(at).unwrap_or(Duration::ZERO);
                (start, end.saturating_sub(start))
            }
            Edge::End => (at, shift.move_time(end).unwrap_or(end).saturating_sub(at)),
        })
    }

    /// How much of `by` there is to bring back before `item`'s start, in
    /// whole frames.
    fn room_before(&self, item: ItemRef, by: Duration) -> Option<Duration> {
        let timeline = self.view.timeline.as_ref()?;
        let (earliest, _) = timeline.trim_limits(item, Edge::Start).ok()?;
        let by = Shift::earlier(frame_time(nearest_frame(by)));
        (-by.clamp(earliest, Shift::ZERO)).move_time(Duration::ZERO)
    }

    /// Where `item` would sit once `by` is brought back before its start.
    pub fn lengthen_preview(&self, item: ItemRef, by: Duration) -> Option<(Duration, Duration)> {
        let (at, duration) = self.view.span(item)?;
        let by = self.room_before(item, by)?;
        Some((at.saturating_sub(by), duration + by))
    }

    /// Where an audio item dragged to start at `to` would go: on a
    /// frame, short of the items beside it.
    pub fn move_preview(&self, item: ItemRef, to: Duration) -> Option<Duration> {
        let (earliest, latest) = self.view.timeline.as_ref()?.move_limits(item).ok()?;
        let to = frame_time(nearest_frame(to));
        Some(latest.map_or(to, |latest| to.min(latest)).max(earliest))
    }

    /// The position video clip `from` takes when dropped at `time`: before
    /// the clip whose middle is past `time`.
    pub fn reorder_target(&self, from: usize, time: Duration) -> Option<usize> {
        let clips = &self.view.clips;
        if from >= clips.len() {
            return None;
        }
        let slot = clips
            .iter()
            .position(|clip| time < clip.at + clip.duration / 2)
            .unwrap_or(clips.len());
        Some(if slot > from { slot - 1 } else { slot })
    }

    fn bin_asset(&self, asset: MediaAssetId) -> Result<&MediaAsset, EditError> {
        self.view
            .media
            .iter()
            .map(|media| &media.asset)
            .find(|held| held.id == asset)
            .ok_or(EditError::NoSuchItem)
    }

    /// A file that goes on the cut whole, or by any stretch of it: footage on
    /// the basis of commentary goes in excerpts (#479).
    fn placed_whole(&self, asset: MediaAssetId) -> Result<&MediaAsset, EditorError> {
        let asset = self.bin_asset(asset)?;
        let in_excerpts = (self.view.timeline.as_ref())
            .is_some_and(|timeline| timeline.commentary().contains(&asset.file));
        match in_excerpts {
            true => Err(EditorError::InExcerpts),
            false => Ok(asset),
        }
    }

    /// The edit an action makes, and what is selected after it (`None`
    /// keeps the selection as it is).
    fn edit_for(&self, action: EditAction) -> Result<(Edit, Option<Option<ItemRef>>), EditorError> {
        let timeline = self
            .view
            .timeline
            .as_ref()
            .ok_or(EditorError::NothingToCut)?;
        Ok(match action {
            EditAction::SplitAtPlayhead { reach } => {
                let (at, _) = self.snapped(self.playhead, reach);
                let inside = |item: &ItemRef| {
                    timeline
                        .span(*item)
                        .is_some_and(|(start, length)| start < at && at < start + length)
                };
                // Captions are not cut: their narration is.
                let item = self
                    .selection
                    .filter(|item| item.track != Track::Captions)
                    .filter(inside)
                    .or_else(|| timeline.video_at(at).map(ItemRef::video))
                    .filter(inside)
                    .ok_or(EditorError::NothingToCut)?;
                let edit = Edit::Split {
                    track: item.track,
                    index: item.index,
                    at,
                };
                // The part after the cut, where the playhead goes on.
                (
                    edit,
                    Some(Some(ItemRef {
                        index: item.index + 1,
                        ..item
                    })),
                )
            }
            EditAction::Trim {
                item,
                edge,
                to,
                reach,
            } => {
                let by = self
                    .trim_shift(item, edge, to, reach)
                    .ok_or(EditError::NoSuchItem)?;
                (
                    Edit::Trim {
                        track: item.track,
                        index: item.index,
                        edge,
                        by,
                    },
                    Some(Some(item)),
                )
            }
            EditAction::Lengthen { item, by } => {
                let by = self.room_before(item, by).ok_or(EditError::NoSuchItem)?;
                (
                    Edit::Trim {
                        track: item.track,
                        index: item.index,
                        edge: Edge::Start,
                        by: Shift::earlier(by),
                    },
                    Some(Some(item)),
                )
            }
            EditAction::Move { item, to } => {
                let to = self.move_preview(item, to).ok_or(EditError::WrongTrack)?;
                (
                    Edit::Move {
                        track: item.track,
                        index: item.index,
                        to,
                    },
                    Some(Some(item)),
                )
            }
            EditAction::Reorder { from, to } => {
                (Edit::Reorder { from, to }, Some(Some(ItemRef::video(to))))
            }
            EditAction::DeleteSelection => {
                let item = self.selection.ok_or(EditorError::NothingToCut)?;
                (
                    Edit::Delete {
                        track: item.track,
                        index: item.index,
                    },
                    Some(None),
                )
            }
            EditAction::SetLane { lane, mix } => (Edit::SetLane { lane, mix }, None),
            EditAction::SetDucking(ducking) => (Edit::SetDucking(ducking), None),
            EditAction::SetExcerptSound { excerpt, sound } => {
                (Edit::SetExcerptSound { excerpt, sound }, None)
            }
            EditAction::SetExcerptMix(mix) => (Edit::SetExcerptMix(mix), None),
            EditAction::SetFades {
                item,
                fade_in,
                fade_out,
            } => {
                let (_, duration) = timeline.span(item).ok_or(EditError::NoSuchItem)?;
                let fade_in = fade_in.min(duration);
                (
                    Edit::SetFades {
                        track: item.track,
                        index: item.index,
                        fade_in,
                        fade_out: fade_out.min(duration - fade_in),
                    },
                    None,
                )
            }
            EditAction::ShowCaptions(shown) => (Edit::ShowCaptions(shown), None),
            EditAction::SetCaptionStyle(style) => (Edit::SetCaptionStyle(style), None),
            EditAction::SetCaptionHighlight(highlight) => {
                (Edit::SetCaptionHighlight(highlight), None)
            }
            EditAction::SetAspect(aspect) => (Edit::SetAspect(aspect), None),
            EditAction::SetFinish(finish) => (Edit::SetFinish(finish), None),
            EditAction::SetKeptAsIs { index, kept } => (Edit::SetKeptAsIs { index, kept }, None),
            EditAction::SetFraming { index, framing } => {
                // A composed picture is always shown whole (#278).
                let composed = self.view.clips.get(index).is_some_and(|clip| clip.composed);
                let framing = if composed { Framing::Fit } else { framing };
                (Edit::SetFraming { index, framing }, None)
            }
            EditAction::SetShotWindow { shot, window } => (self.shot_edit(shot, window), None),
            EditAction::SetCloser { line, closer } => {
                let touches = Box::new(timeline.touches_with_line(line, closer));
                (
                    Edit::Retouch {
                        touches,
                        tracks: None,
                    },
                    None,
                )
            }
            EditAction::Place { asset, track } => {
                let asset = self.placed_whole(asset)?;
                let (at, _) = self.snapped(self.playhead, Duration::ZERO);
                let (edit, placed) = timeline.place(asset, track, at)?;
                (edit, Some(Some(placed)))
            }
            EditAction::PlaceStretch { asset, stretch } => {
                let asset = self.placed_whole(asset)?;
                let (at, _) = self.snapped(self.playhead, Duration::ZERO);
                let (edit, placed) = timeline.place_stretch(asset, stretch, at)?;
                (edit, Some(Some(placed)))
            }
            EditAction::CutPicture { at } => {
                let index = timeline.video_at(at).ok_or(EditorError::NothingToCut)?;
                (
                    Edit::Split {
                        track: Track::Video,
                        index,
                        at,
                    },
                    None,
                )
            }
            EditAction::SetTransition { index, transition } => {
                (Edit::SetTransition { index, transition }, None)
            }
            EditAction::TransitionAtPlayhead => {
                let index = timeline
                    .cut_near(self.playhead)
                    .ok_or(EditorError::NothingToCut)?;
                (
                    Edit::SetTransition {
                        index,
                        transition: Some(self.view.transition),
                    },
                    Some(Some(ItemRef::video(index))),
                )
            }
            EditAction::TransitionEverywhere(transition) => {
                if timeline.video().len() < 2 {
                    return Err(EditorError::NothingToCut);
                }
                (timeline.transition_everywhere(transition), None)
            }
            EditAction::SetMotion { index, motion } => {
                // A composed picture only zooms (#278): a pan asked for
                // it is the zoom in it would play as. Nor does it take
                // depth, which would bend the product (#480).
                let composed = self.view.clips.get(index).is_some_and(|clip| clip.composed);
                let takes_depth = self.view.depth_fit(index) != DepthFit::Never;
                let motion = motion.map(|motion| {
                    let motion = motion.with_depth(motion.depth && takes_depth);
                    let pans = !matches!(motion.kind, MotionKind::ZoomIn | MotionKind::ZoomOut);
                    if composed && pans {
                        motion.with_kind(MotionKind::ZoomIn)
                    } else {
                        motion
                    }
                });
                (Edit::SetMotion { index, motion }, None)
            }
            EditAction::MotionEverywhere(motion) => (
                timeline.motion_everywhere(motion, self.selected_clip(), |index| {
                    self.view.depth_fit(index)
                }),
                None,
            ),
            EditAction::VaryMotion { strength, depth } => (
                timeline.motion_pattern(
                    MotionDefault::new(MotionPattern::Varied, strength).with_depth(depth),
                    self.selected_clip(),
                    |index| self.view.depth_fit(index),
                ),
                None,
            ),
            EditAction::PutOnCut { asset } => {
                let file = &self
                    .view
                    .media
                    .iter()
                    .find(|media| media.asset.id == asset)
                    .ok_or(EditError::NoSuchItem)?
                    .asset
                    .file;
                let place = timeline
                    .performed()
                    .iter()
                    .find(|place| place.file == *file)
                    .ok_or(EditError::NotHeard)?;
                let (edit, placed) = timeline.put_performed(place)?;
                (edit, Some(Some(placed)))
            }
            EditAction::Cover {
                index,
                scene,
                length,
                reach,
            } => {
                let item = timeline.video().get(index).ok_or(EditError::NoSuchItem)?;
                let within = |time: Duration| item.at <= time && time + min_length() <= item.end();
                let (snapped, _) = self.snapped(self.playhead, reach);
                let from = [snapped, self.playhead]
                    .into_iter()
                    .find(|&time| within(time))
                    .ok_or(EditError::OutsideItem)?;
                let source = self
                    .view
                    .scenes
                    .iter()
                    .find(|bin| bin.index == scene)
                    .ok_or(EditError::NoSuchItem)?
                    .source
                    .clone();
                let picture = VideoItem {
                    picture: Picture::Scene(scene),
                    source,
                    start: Duration::ZERO,
                    at: Duration::ZERO,
                    duration: length,
                    framing: Framing::default(),
                    transition: None,
                    motion: None,
                    kept_as_is: false,
                    excerpt: None,
                    sound: ExcerptSound::default(),
                };
                let (edit, covered) = timeline.cover(from, length, picture)?;
                (edit, Some(Some(covered)))
            }
            EditAction::PutBackInSync { index } => (
                timeline.back_in_sync(index)?,
                Some(Some(ItemRef::video(index))),
            ),
            EditAction::Undo | EditAction::Redo => return Err(EditorError::NothingToCut),
        })
    }

    /// The shape of the frame the cut is made for (16:9 until there is
    /// one).
    pub fn aspect(&self) -> AspectRatio {
        self.view
            .timeline
            .as_ref()
            .map_or(AspectRatio::Landscape, Timeline::aspect)
    }

    /// The clip whose window the preview shows over its whole picture: the
    /// selected clip, while the playhead is on it, in a 9:16 cut that crops
    /// it, when it has a picture to show around the window: a clip Bardo
    /// made has only the frame that stands for it.
    pub fn framed_clip(&self) -> Option<usize> {
        let index = self.selected_clip()?;
        let timeline = self.view.timeline.as_ref()?;
        let item = timeline.video().get(index)?;
        let clip = self.view.clips.get(index)?;
        let on_it = item.at <= self.playhead && self.playhead < item.end();
        (on_it
            && matches!(item.framing_in(self.aspect()), Framing::Crop(_))
            && matches!(clip.thumbnail, Some((_, None)))
            && clip.media == ClipMedia::Ready)
            .then_some(index)
    }

    /// The shot under the playhead, while a clip of a highlight's piece is
    /// selected there and its 9:16 window follows who speaks (#710).
    pub fn shot_in_hand(&self) -> Option<ShotInHand> {
        let clip = self.selected_clip()?;
        let timeline = self.view.timeline.as_ref()?;
        let item = timeline.video().get(clip)?;
        let on_it = item.at <= self.playhead && self.playhead < item.end();
        if !on_it || !item.is_piece() || item.framing_in(self.aspect()) != Framing::Follow {
            return None;
        }
        let faces = self.view.faces.as_ref()?;
        let start = item.source_start();
        let shots = faces.shots_in(start, start + item.duration);
        let at = start + (self.playhead - item.at);
        let number = faces.shot_at(at);
        let shot = faces.shots.get(number)?;
        let (picked, pick) = faces.pick(number, timeline.windows()).unzip();
        // Where nobody looked, a pick belongs to the first shot the clip
        // turns out to show, not to one before the clip.
        let starts = match picked {
            Some(picked) if faces.looked || picked >= start => picked,
            _ if faces.looked => shot.range.start,
            _ => shot.range.start.max(start),
        };
        let path = faces.window_in(number, pick, AspectRatio::Vertical);
        Some(ShotInHand {
            clip,
            place: number.saturating_sub(shots.start),
            shots: shots.len(),
            starts,
            faces: shot
                .faces
                .iter()
                .filter_map(|face| face.region_at(at))
                .collect(),
            speaking: shot.speaking,
            held: match pick {
                Some(ShotWindow::At(_)) => None,
                Some(ShotWindow::Face(face)) if face < shot.faces.len() => Some(face),
                Some(ShotWindow::Face(_) | ShotWindow::Speaker | ShotWindow::Two(_)) | None => {
                    shot.led_by()
                }
            },
            pick,
            position: position_on(&path, at).unwrap_or(CropPosition::CENTER),
            two: timeline.two_in(faces, number).map(|two| {
                let shapes = two.split.shapes();
                let seen = |upper: bool| {
                    let shape = shapes[usize::from(!upper)];
                    match faces.pane_view(number, two.pane(upper), shape) {
                        PaneView::Whole => None,
                        PaneView::Window(way) => Some(WindowInHand {
                            size: way.size,
                            share: window_share(faces.picture, shape, way.size),
                            position: position_on(&way.path, at).unwrap_or(CropPosition::CENTER),
                        }),
                    }
                };
                TwoInHand {
                    windows: two,
                    seen: [seen(true), seen(false)],
                }
            }),
            proposal: faces.proposal(number),
            asked: [TwoKind::People, TwoKind::Camera].map(|kind| match faces.proposal(number) {
                Some(two) if two.kind == kind => two,
                _ => faces.two_of(number, kind),
            }),
            camera: shot.camera.is_some(),
            picture: faces.picture,
        })
    }

    /// What picks `window` for the shot that starts at `shot` of the piece.
    /// One window is each turn's own, but two show the whole of a shot of
    /// the picture, so going to them, or from them, is for all its turns
    /// (#717).
    fn shot_edit(&self, shot: Duration, window: Option<ShotWindow>) -> Edit {
        let one = Edit::SetShotWindow { shot, window };
        let (Some(timeline), Some(faces)) = (&self.view.timeline, &self.view.faces) else {
            return one;
        };
        let turns = faces.picture_shot(faces.shot_at(shot));
        let two = |window: Option<ShotWindow>| matches!(window, Some(ShotWindow::Two(_)));
        let was_two = turns
            .clone()
            .any(|turn| timeline.two_in(faces, turn).is_some());
        // With nothing picked, Bardo's proposal comes back, for each of them.
        let back = window.is_none()
            && timeline.touches().two_windows
            && turns.clone().any(|turn| faces.proposal(turn).is_some());
        let layout = two(window) || was_two || back;
        if turns.len() < 2 || !layout {
            // A pick kept elsewhere in the shot makes way for the new one.
            return match faces.pick(faces.shot_at(shot), timeline.windows()) {
                Some((picked, _)) if picked != shot => {
                    let mut windows = timeline.windows().clone();
                    windows.remove(&picked);
                    windows.extend(window.map(|window| (shot, window)));
                    Edit::SetShotWindows(windows)
                }
                _ => one,
            };
        }
        let mut windows = timeline.windows().clone();
        for turn in turns {
            if let Some((picked, _)) = faces.pick(turn, &windows) {
                windows.remove(&picked);
            }
            if let Some(window) = window {
                windows.insert(faces.shots[turn].range.start, window);
            }
        }
        Edit::SetShotWindows(windows)
    }

    /// Moves the playhead to where the shot before (or after) the one in
    /// hand starts in the selected clip.
    pub fn step_shot(&mut self, forward: bool) {
        let Some(shot) = self.shot_in_hand() else {
            return;
        };
        let place = match forward {
            true => shot.place + 1,
            false => match shot.place.checked_sub(1) {
                Some(place) => place,
                None => return,
            },
        };
        let to = (|| {
            let item = self.view.timeline.as_ref()?.video().get(shot.clip)?;
            let start = item.source_start();
            let faces = self.view.faces.as_ref()?;
            let number = faces.shots_in(start, start + item.duration).nth(place)?;
            let starts = faces.shots[number].range.start.max(start);
            // The first frame that shows it.
            let to = item.at + (starts - start);
            let frame = frame_at(to);
            Some(match frame_time(frame) + Duration::from_nanos(1) < to {
                true => frame_time(frame + 1),
                false => frame_time(frame),
            })
        })();
        if let Some(to) = to {
            self.seek(to);
        }
    }

    pub fn error(&self) -> Option<Text> {
        self.error
    }

    /// Whether the preview is playing or starting to.
    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Whether the preview can play: something to play, no proxy building.
    pub fn can_play(&self) -> bool {
        // Long footage waiting in the media holds back only what plays it.
        let waits = match self.trial {
            Some(_) => self.view.is_building(),
            None => self.view.waits_for_proxies(),
        };
        !self.view.is_empty() && !waits
    }

    /// Whether `tick` has work: a preview playing or a picture coming.
    pub fn needs_ticks(&self) -> bool {
        self.playing.is_some() || self.still.is_some() || self.whole.is_some()
    }

    /// Selects an item of the timeline, or nothing.
    pub fn select(&mut self, item: Option<ItemRef>) {
        let had = self.selection;
        self.selection = item.filter(|&item| self.view.span(item).is_some());
        self.lane = None;
        if self.selection != had {
            self.show_whole();
        }
    }

    /// Picks an audio lane to show its mix in the inspector, or none.
    pub fn select_lane(&mut self, lane: Option<AudioLane>) {
        self.selection = None;
        self.lane = lane.filter(|_| self.view.timeline.is_some());
    }

    /// Selects what comes after what is selected on its track, or before it,
    /// with the playhead at its start. With nothing selected it starts from
    /// the clip under the playhead. Says where the playhead went; `None` past
    /// the last and the first.
    pub fn select_beside(&mut self, forward: bool) -> Option<Duration> {
        let track = self.track_in_hand();
        let to = match self.selection {
            Some(item) if forward => ItemRef {
                index: item.index + 1,
                ..item
            },
            Some(item) => ItemRef {
                index: item.index.checked_sub(1)?,
                ..item
            },
            None => self.nearest_on(track)?,
        };
        let (at, _) = self.view.span(to)?;
        self.select(Some(to));
        self.seek(at);
        Some(at)
    }

    /// Selects what the track under the one in hand has at the playhead, or
    /// nearest to it; the one over it unless `down`. Tracks with nothing are
    /// passed over, and the playhead stays. `false` past the last track.
    pub fn select_across(&mut self, down: bool) -> bool {
        // From the top, as they are drawn.
        const TRACKS: [Track; 5] = [
            Track::Captions,
            Track::Video,
            Track::Narration,
            Track::Music,
            Track::Sfx,
        ];
        let none = self.selection.is_none() && self.lane.is_none();
        let hand = self.track_in_hand();
        let at = TRACKS.iter().position(|track| *track == hand);
        let at = at.unwrap_or_default();
        let next = match (none, down) {
            (true, _) => self.nearest_on(hand),
            (_, true) => (TRACKS[at + 1..].iter()).find_map(|track| self.nearest_on(*track)),
            (_, false) => (TRACKS[..at].iter().rev()).find_map(|track| self.nearest_on(*track)),
        };
        let found = next.is_some();
        if found {
            self.select(next);
        }
        found
    }

    /// The track of what is selected, or of the lane picked; the video's
    /// with neither.
    fn track_in_hand(&self) -> Track {
        (self.selection.map(|item| item.track))
            .or(self.lane.map(Track::of_lane))
            .unwrap_or(Track::Video)
    }

    /// What `track` has at the playhead, else what is nearest to it.
    fn nearest_on(&self, track: Track) -> Option<ItemRef> {
        let playhead = self.playhead;
        (0..)
            .map(|index| ItemRef { track, index })
            .map_while(|item| Some((item, self.view.span(item)?)))
            .min_by_key(|(_, (at, length))| {
                let end = *at + *length;
                match playhead < *at {
                    true => *at - playhead,
                    // It ends where the next one starts.
                    false if playhead < end => Duration::ZERO,
                    false => playhead - end + Duration::from_nanos(1),
                }
            })
            .map(|(item, _)| item)
    }

    /// The timeline as the preview plays it: proxies for pictures, black
    /// where there is no proxy, the narration as recorded.
    pub fn preview_plan(&self) -> Option<RenderPlan> {
        let aspect = self.view.timeline.as_ref()?.aspect();
        let mut plan = match self.trial_timeline() {
            Some(timeline) => {
                let view = EditorView {
                    timeline: Some(timeline),
                    ..self.view.clone()
                };
                timeline_plan(&view, &*self.files, aspect, PlanMedia::Proxies)
            }
            None => timeline_plan(&self.view, &*self.files, aspect, PlanMedia::Proxies),
        }?;
        if let Some((video, language)) = &self.view.highlight {
            let touches = self.view.timeline.as_ref().map(Timeline::touches);
            let video = match touches {
                Some(touches) => &masked_source(video.clone(), touches),
                None => video,
            };
            plan.credits.extend(source_over(video, *language, &plan));
        }
        Some(plan)
    }

    /// The made bridge the preview plays on its cut, if any.
    pub fn previewed_bridge(&self) -> Option<bardo_domain::BridgeId> {
        self.trial
    }

    /// Plays made bridge `bridge` on its cut in the preview, from a little
    /// before it, without placing it; `None` plays the cut as it is.
    pub fn preview_bridge(&mut self, bridge: Option<bardo_domain::BridgeId>) {
        let start = bridge.and_then(|id| {
            let view = self
                .view
                .bridges
                .iter()
                .find(|view| view.id == id && view.is_ready())?;
            view.span()?;
            Some(view.from)
        });
        let trial = start.and(bridge);
        if trial == self.trial {
            return;
        }
        self.trial = trial;
        if let Some(start) = start {
            self.playhead = start.saturating_sub(BRIDGE_LEAD_IN);
        }
        self.restart();
    }

    /// The timeline with the previewed bridge on its cut.
    fn trial_timeline(&self) -> Option<Timeline> {
        let id = self.trial?;
        let bridge = self.view.bridges.iter().find(|view| view.id == id)?;
        let file = bridge.file.as_deref()?;
        let mut timeline = self.view.timeline.clone()?;
        let (edit, _) = timeline
            .put_bridge(
                &bridge.span()?,
                crate::bridges::bridge_item(file, bridge.seconds),
            )
            .ok()?;
        timeline.apply(&edit).ok()?;
        Some(timeline)
    }

    /// Plays from the playhead (from the start when it is at the end).
    pub fn play(&mut self) -> Result<(), EditorError> {
        if !self.can_play() {
            return Err(EditorError::PreviewNotReady);
        }
        if self.playing.is_some() {
            return Ok(());
        }
        if frame_at(self.playhead) + 1 >= frame_at(self.view.duration()) {
            self.playhead = Duration::ZERO;
        }
        self.start_playing().inspect_err(|error| {
            self.error = Some(error.message());
        })
    }

    fn start_playing(&mut self) -> Result<(), EditorError> {
        self.error = None;
        self.still = None;
        self.whole = None;
        let plan = self.preview_plan().ok_or(EditorError::PreviewNotReady)?;
        let frames =
            self.media
                .preview(&plan, self.playhead, preview_size(self.aspect()), (FPS, 1))?;
        // Without sound the preview still plays, on the wall clock.
        let audio = match self.media.preview_audio(&plan, self.playhead) {
            Ok(stream) => match self.audio.stream(stream) {
                Ok(playback) => Some(playback),
                Err(_) => {
                    self.error = Some(Text::EditorNoSound);
                    None
                }
            },
            Err(_) => {
                self.error = Some(Text::EditorNoSound);
                None
            }
        };
        self.playing = Some(Playing {
            frames,
            pending: None,
            audio,
            from: self.playhead,
            asked_at: Instant::now(),
            started_at: None,
        });
        Ok(())
    }

    pub fn pause(&mut self) {
        // Dropping the streams stops ffmpeg and the sound.
        if self.playing.take().is_some() {
            // On a frame, so playing again starts on a whole one.
            self.playhead = frame_time(frame_at(self.playhead));
            self.show_whole();
        }
    }

    /// A tour step shows over the editor: playback pauses, so the preview
    /// holds still under the card. Nothing else changes; the cut, the
    /// selection and the undo history stay as they are.
    pub fn hold_for_tour(&mut self) {
        self.pause();
    }

    /// The last frame's time: where playing to the end leaves the playhead.
    fn last_frame(&self) -> Duration {
        frame_time(frame_at(self.view.duration()).saturating_sub(1))
    }

    pub fn toggle_play(&mut self) -> Result<(), EditorError> {
        if self.is_playing() {
            self.pause();
            Ok(())
        } else {
            self.play()
        }
    }

    /// Moves the playhead to the frame at `time` (within the timeline) and
    /// shows it; playing goes on from there.
    pub fn seek(&mut self, time: Duration) {
        let last = frame_at(self.view.duration()).saturating_sub(1);
        self.playhead = frame_time(frame_at(time).min(last));
        self.restart();
    }

    /// Steps `frames` frames back (negative) or forward, pausing first.
    pub fn step(&mut self, frames: i64) {
        self.pause();
        let frame = frame_at(self.playhead) as i64 + frames;
        self.seek(frame_time(frame.max(0) as u64));
    }

    /// Plays again from the playhead if playing, else shows its picture.
    fn restart(&mut self) {
        if self.playing.take().is_some() {
            if let Err(error) = self.start_playing() {
                self.error = Some(error.message());
            }
        } else {
            self.show_still();
        }
    }

    /// Asks for the whole picture under the playhead, if a shot of it is in
    /// hand: what its window is over. Nothing goes on without it.
    fn show_whole(&mut self) {
        self.whole = None;
        if self.playing.is_some() || !self.can_play() {
            return;
        }
        let Some((plan, at, size)) = self.whole_plan() else {
            return;
        };
        match self.media.preview(&plan, at, size, (FPS, 1)) {
            Ok(stream) => self.whole = Some(stream),
            Err(error) => tracing::warn!(%error, "the whole picture of a shot was not read"),
        }
    }

    /// The clip in hand alone and whole, in its own shape; where the
    /// playhead is in it; and the size to show it in.
    fn whole_plan(&self) -> Option<(RenderPlan, Duration, FrameSize)> {
        let shot = self.shot_in_hand()?;
        let item = self.view.timeline.as_ref()?.video().get(shot.clip)?;
        // Whole all along, each clip one of the plan.
        let view = EditorView {
            timeline: self.view.timeline.as_ref().map(Timeline::without_closer),
            ..self.view.clone()
        };
        let mut plan = timeline_plan(
            &view,
            &*self.files,
            AspectRatio::Landscape,
            PlanMedia::Proxies,
        )?;
        let mut clip = plan.video.swap_remove(shot.clip);
        clip.transition = None;
        plan.video = vec![clip];
        plan.audio = Vec::new();
        // What is written over the cut would read as part of its source.
        plan.captions = None;
        plan.credits = Vec::new();
        plan.extras = Extras::default();
        let lines = PREVIEW_LANDSCAPE.1;
        let across = f64::from(lines) * f64::from(shot.picture.width)
            / f64::from(shot.picture.height.max(1));
        let across = (across / 2.0).round().clamp(1.0, f64::from(lines) * 2.0) as u32 * 2;
        Some((plan, self.playhead - item.at, FrameSize::new(across, lines)))
    }

    /// The whole picture under the playhead, once it is read: call it every
    /// frame while `needs_ticks`.
    pub fn tick_whole(&mut self) -> Option<VideoFrame> {
        match self.whole.as_ref()?.poll_frame() {
            FramePoll::Ready(frame) => {
                self.whole = None;
                Some(frame)
            }
            FramePoll::Waiting => None,
            FramePoll::Ended => {
                self.whole = None;
                None
            }
        }
    }

    /// Asks for the picture under the playhead.
    fn show_still(&mut self) {
        self.show_whole();
        self.still = None;
        if !self.can_play() {
            return;
        }
        let Some(plan) = self.preview_plan() else {
            return;
        };
        match self
            .media
            .preview(&plan, self.playhead, preview_size(self.aspect()), (FPS, 1))
        {
            Ok(stream) => {
                self.error = None;
                self.still = Some(stream);
            }
            Err(error) => self.error = Some(EditorError::from(error).message()),
        }
    }

    /// Moves the preview on: call it every frame while `needs_ticks`.
    /// Returns a new picture to show, if there is one.
    pub fn tick(&mut self, now: Instant) -> Option<VideoFrame> {
        if let Some(still) = &self.still {
            return match still.poll_frame() {
                FramePoll::Ready(frame) => {
                    self.still = None;
                    Some(frame)
                }
                FramePoll::Waiting => None,
                FramePoll::Ended => {
                    // ffmpeg stopped without a picture: a broken proxy.
                    let failure = self.still.take().map(FrameStream::finish);
                    self.error = Some(preview_failure(failure));
                    None
                }
            };
        }
        let duration = self.view.duration();
        let last_frame = self.last_frame();
        // Something else started to play since: this one stops there.
        if self.playing.as_ref().is_some_and(Playing::is_silenced) {
            self.pause();
            return None;
        }
        let playing = self.playing.as_mut()?;
        if playing.pending.is_none() {
            match playing.frames.poll_frame() {
                FramePoll::Ready(frame) => playing.pending = Some(frame),
                FramePoll::Waiting => {}
                FramePoll::Ended if playing.started_at.is_none() => {
                    // Not one picture: ffmpeg failed before playing began.
                    let failure = self.playing.take().map(|playing| playing.frames.finish());
                    self.error = Some(preview_failure(failure));
                    return None;
                }
                FramePoll::Ended => {}
            }
        }
        let started_at = match playing.started_at {
            Some(at) => at,
            None => {
                let audio_ready = playing.audio.as_ref().is_none_or(|a| a.is_buffered())
                    || now.duration_since(playing.asked_at) > AUDIO_PATIENCE;
                if playing.pending.is_none() || !audio_ready {
                    return None;
                }
                if let Some(audio) = playing.audio.as_mut() {
                    audio.play();
                }
                playing.started_at = Some(now);
                now
            }
        };
        let elapsed = match &playing.audio {
            Some(audio) => audio.position(),
            None => now.duration_since(started_at),
        };
        // The sound runs as long as the timeline, so its end is the end
        // (rounding can leave it a hair short). Ending well before means
        // it failed: play on without it, on the wall clock.
        if playing.audio.as_ref().is_some_and(|a| a.has_ended())
            && playing.from + elapsed + SOUND_END_SLACK < duration
        {
            playing.audio = None;
            if let Some(at) = now.checked_sub(elapsed) {
                playing.started_at = Some(at);
            }
            self.error = Some(Text::EditorNoSound);
        }
        let time = (playing.from + elapsed).min(duration);
        self.playhead = time;
        let mut newest = None;
        while let Some(frame) =
            playing
                .pending
                .take()
                .or_else(|| match playing.frames.poll_frame() {
                    FramePoll::Ready(frame) => Some(frame),
                    FramePoll::Waiting | FramePoll::Ended => None,
                })
        {
            if frame.at <= time {
                newest = Some(frame);
            } else {
                playing.pending = Some(frame);
                break;
            }
        }
        let sound_over = playing.audio.as_ref().is_some_and(|a| a.has_ended());
        if time >= duration || sound_over {
            self.playing = None;
            self.playhead = last_frame;
        }
        newest
    }

    /// Takes a fresh view, keeping the playhead and selection where they
    /// still fit, and shows the picture again if the timeline changed.
    fn update(&mut self, view: EditorView) {
        let mut changed = view.timeline != self.view.timeline
            || view.proxies_ready != self.view.proxies_ready
            || view.depths() != self.view.depths()
            || view.faces != self.view.faces
            || view.timeline.as_ref().map(Timeline::sounding)
                != self.view.timeline.as_ref().map(Timeline::sounding);
        let was_unready = !self.can_play();
        self.view = view;
        // A previewed bridge used, discarded or off its cut since.
        if self.trial.is_some() && self.trial_timeline().is_none() {
            self.trial = None;
            changed = true;
        }
        if self
            .selection
            .is_some_and(|item| self.view.span(item).is_none())
        {
            self.selection = None;
        }
        let last = self.last_frame();
        if self.playhead > last {
            self.playhead = last;
        }
        if !self.can_play() {
            self.playing = None;
            self.still = None;
            self.whole = None;
        } else if changed || was_unready {
            self.restart();
        }
    }
}

/// Where a plan's pictures come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlanMedia {
    /// The 540-line proxies, black where one is missing: the preview.
    Proxies,
    /// The files themselves, black where one is missing: the render.
    Originals,
}

/// The cut of `view` as the media engine plays it, framed for `aspect`:
/// every lane at its mix, the music ducked under the narration, captions
/// burned in when shown. `None` when there is nothing to play.
pub(crate) fn timeline_plan(
    view: &EditorView,
    files: &dyn ProjectFiles,
    aspect: AspectRatio,
    media: PlanMedia,
) -> Option<RenderPlan> {
    let timeline = view.timeline.as_ref().filter(|t| !t.is_empty())?;
    let project = view.project.id;
    // A tied cut's voice as it is heard: crossing where stretches meet. The
    // narration of any other plays as it is laid out.
    let voice = timeline.played_narration();
    let mut video: Vec<VideoClip> = timeline
        .video()
        .iter()
        .enumerate()
        .flat_map(|(index, item)| {
            let shown = ProxyKind::of(&item.source).and_then(|kind| {
                let file = item.source.file()?;
                let name = match media {
                    PlanMedia::Proxies => proxy_name(file, kind),
                    PlanMedia::Originals => file.to_owned(),
                };
                files
                    .exists(project, &name)
                    .then(|| (kind, files.path(project, &name)))
            });
            let source = match shown {
                // Its picture and its voice are one clock.
                Some((ProxyKind::Clip, path)) if timeline.holds_still(index) => ClipSource::Held {
                    path,
                    blurred: timeline.is_blurred(index),
                },
                // So are those of an excerpt that is heard.
                Some((ProxyKind::Clip, path)) if item.shows_piece() || timeline.is_heard(index) => {
                    ClipSource::Piece(path)
                }
                Some((ProxyKind::Clip, path)) => ClipSource::Video(path),
                Some((_, path)) => ClipSource::Still(path),
                None => ClipSource::Black,
            };
            let into = timeline.transition_into(index);
            // A clip plays on for the transition on each side of it.
            let before = into.map_or(Duration::ZERO, |t| t.cut - t.start);
            let after = (index + 1 < timeline.video().len())
                .then(|| timeline.transition_into(index + 1))
                .flatten()
                .map_or(Duration::ZERO, |t| t.end - t.cut);
            // A still moves for its whole time on screen: from the start
            // of the transition into it to the end of the one out of it.
            let shown_for = before + item.duration + after;
            let motion = item
                .played_motion()
                .filter(|_| matches!(source, ClipSource::Still(_)))
                .map(|motion| media_motion(motion, shown_for));
            // The render names every depth it draws with, made or not: its
            // job makes what is missing. The preview goes without it.
            let depth = item
                .played_motion()
                .filter(|played| played.depth && motion.is_some())
                .and_then(|_| item.source.file())
                .map(depth_name)
                .filter(|name| media == PlanMedia::Originals || files.exists(project, name))
                .map(|name| files.path(project, &name));
            // A stretched clip is cut in the time it plays; what plays
            // it turns that into its file's.
            let slowed = match &item.source {
                VideoSource::Clip {
                    length,
                    stretched_from: Some(recorded),
                    ..
                } => Some(ffmpeg::Slowed {
                    recorded: *recorded,
                    played: *length,
                }),
                _ => None,
            };
            let clip = VideoClip {
                source,
                start: item.source_start(),
                duration: item.duration,
                framing: media_framing(item.framing_in(aspect)),
                transition: into.map(media_transition),
                motion,
                depth,
                slowed,
                offset: item.source.from(),
                last_frame: item.source.last_frame(),
                finish: timeline.clip_finish(index),
            };
            let faces = view.faces.as_ref().filter(|_| item.shows_piece());
            let Some(faces) = faces else {
                return vec![clip];
            };
            // One picture after the other: each a clip of its own, that
            // starts where the one before it ends.
            timeline
                .framed(index, aspect, faces)
                .into_iter()
                .enumerate()
                .map(|(part, stretch)| VideoClip {
                    start: stretch.start,
                    duration: stretch.duration,
                    framing: framed_piece(&stretch.picture, faces.picture),
                    transition: clip.transition.filter(|_| part == 0),
                    ..clip.clone()
                })
                .collect()
        })
        .collect();
    // Black after the last clip while the narration runs on.
    let end = timeline.duration();
    if end > timeline.video_end() {
        video.push(VideoClip {
            source: ClipSource::Black,
            start: Duration::ZERO,
            duration: end - timeline.video_end(),
            framing: ffmpeg::Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        });
    }
    let mix = timeline.mix();
    let mut audio = AudioLane::ALL
        .map(|lane| {
            let items = match lane {
                AudioLane::Narration => &voice[..],
                _ => timeline.audio(lane),
            };
            let clips = items
                .iter()
                .filter(|_| mix.is_audible(lane))
                .filter(|item| files.exists(project, &item.file))
                .map(|item| {
                    let (fade_in, fade_out) = item.fades();
                    AudioClip {
                        source: files.path(project, &item.file),
                        start: item.start,
                        duration: item.duration,
                        at: item.at,
                        gain_db: 0.0,
                        fade_in,
                        fade_out,
                        skipped: Duration::ZERO,
                        clocked: false,
                    }
                })
                .collect();
            AudioTrack {
                clips,
                gain_db: mix.lane(lane).gain.db(),
                duck: view
                    .ducking
                    .as_ref()
                    .filter(|_| lane == AudioLane::Music)
                    .map(duck),
            }
        })
        .to_vec();
    // The excerpts' own sound, on a track of its own only where one is heard:
    // the plan of any other cut is written down as before.
    let heard: Vec<AudioClip> = (timeline.excerpt_sounds().into_iter())
        .filter(|_| mix.hears_excerpts())
        .filter(|heard| files.exists(project, &heard.file))
        .map(|heard| AudioClip {
            source: files.path(project, &heard.file),
            start: heard.start,
            duration: heard.duration,
            at: heard.at,
            gain_db: heard.gain.db(),
            fade_in: heard.fade,
            fade_out: heard.fade,
            skipped: Duration::ZERO,
            clocked: true,
        })
        .collect();
    if !heard.is_empty() {
        audio.push(AudioTrack {
            clips: heard,
            gain_db: mix.excerpts.gain.db(),
            duck: None,
        });
    }
    let captions = timeline.captions();
    let captions = captions.shown().then(|| CaptionTrack {
        style: captions.style(),
        highlight: captions.highlight(),
        lines: view
            .captions
            .iter()
            .filter_map(|span| {
                let shown = timeline.shown_caption(span)?;
                Some(CaptionLine {
                    under: shown.under,
                    text: shown.text,
                    at: span.at,
                    duration: span.duration,
                    // Times only for a highlight, so a plan without one is
                    // written down as before.
                    words: if captions.highlight().is_on() {
                        shown.starts
                    } else {
                        Vec::new()
                    },
                    middle: between_windows(&video, span.at + span.duration / 2),
                })
            })
            .collect(),
    });
    Some(RenderPlan {
        video,
        audio,
        captions,
        skipped: Duration::ZERO,
        credits: opening_line(view, timeline).into_iter().collect(),
        extras: extras(view, timeline, files),
    })
}

/// How far down the frame two windows meet in what `video` shows at `at`,
/// where it shows two.
fn between_windows(video: &[VideoClip], at: Duration) -> Option<f32> {
    let mut ends = Duration::ZERO;
    let clip = video.iter().find(|clip| {
        ends += clip.duration;
        at < ends
    })?;
    match clip.framing {
        ffmpeg::Framing::Stacked { top_share, .. } => Some(top_share),
        _ => None,
    }
}

/// The opening line over a highlight's cut or a narrated video's, while it
/// shows.
fn opening_line(view: &EditorView, timeline: &Timeline) -> Option<CreditText> {
    let (at, duration) = timeline.opening_line_span()?;
    // It keeps clear of a source shown at any time, and does not move when
    // the source goes.
    let source =
        (view.highlight.as_ref()).is_some_and(|(video, language)| names_source(video, *language));
    Some(CreditText {
        lines: vec![timeline.shown_opening_line()],
        at,
        duration,
        place: if source {
            CreditPlace::Opening
        } else {
            CreditPlace::OpeningAlone
        },
    })
}

/// What else a highlight's cut draws and plays (#713): the channel's mark
/// and the progress bar until the last clip ends, the end card after it, and
/// a tone where a word is covered, as loud as the voice is.
fn extras(view: &EditorView, timeline: &Timeline, files: &dyn ProjectFiles) -> Extras {
    let Some((video, language)) = &view.highlight else {
        return Extras::default();
    };
    let project = view.project.id;
    let touches = timeline.touches();
    let until = timeline.video_end();
    let colours = &view.graphics.colours;
    let mix = timeline.mix();
    let voice = AudioLane::Narration;
    Extras {
        mark: touches
            .mark
            .as_ref()
            .filter(|mark| files.exists(project, mark))
            .map(|mark| ffmpeg::Mark {
                source: files.path(project, mark),
                until,
            }),
        bar: touches.progress_bar.then(|| ffmpeg::ProgressBar {
            colour: colours.accent.packed(),
            until,
            elapsed: Duration::ZERO,
        }),
        end_card: timeline
            .end_card_span()
            .map(|(at, duration)| ffmpeg::EndCard {
                at,
                duration,
                name: touches.masked_text(&view.channel_name),
                lines: source_on_end_card(&masked_source(video.clone(), touches).credit, *language),
                ground: colours.ground.packed(),
                ink: colours.ink.packed(),
            }),
        tones: timeline
            .covers()
            .into_iter()
            .filter(|_| mix.is_audible(voice))
            .map(|(at, duration)| ffmpeg::Tone {
                at,
                duration,
                gain_db: mix.lane(voice).gain.db(),
            })
            .collect(),
    }
}

/// A transition as the media engine plays it.
fn media_transition(played: PlayedTransition) -> ffmpeg::Transition {
    ffmpeg::Transition {
        kind: played.kind,
        before: played.cut - played.start,
        after: played.end - played.cut,
    }
}

/// A still's motion as the media engine plays it, over `length` of the
/// clip's time on screen.
fn media_motion(motion: Motion, length: Duration) -> ffmpeg::Motion {
    let view = |view: MotionView| ffmpeg::View {
        zoom: view.zoom,
        x: view.x,
        y: view.y,
    };
    let (from, to) = motion.views();
    ffmpeg::Motion {
        from: view(from),
        to: view(to),
        length,
        elapsed: Duration::ZERO,
    }
}

/// The music's ducking as the media engine plays it.
fn duck(envelope: &DuckEnvelope) -> Duck {
    let seconds = |time: Duration| time.as_secs_f64();
    Duck {
        depth_db: envelope.depth.db(),
        dips: envelope
            .dips
            .iter()
            .map(|dip| Dip {
                start: seconds(dip.start),
                full: seconds(dip.full),
                release: seconds(dip.release),
                end: seconds(dip.end),
            })
            .collect(),
    }
}

/// What the preview says when ffmpeg stopped before giving a picture.
fn preview_failure(finished: Option<Result<(), MediaError>>) -> Text {
    match finished {
        Some(Err(error)) => EditorError::from(error).message(),
        _ => Text::EditorPreviewFailed,
    }
}

/// The cut `project` plays now, and whether it is the one the user saved:
/// the saved cut while it still fits the plan, narration and media, else
/// the rough cut as the channel starts one (its captions, motion and frame
/// shape, the shape the left-behind cut had, the track in use, and
/// `opening` as [`Bardo::starting_opening`] says it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn project_cut(
    project: &VideoProject,
    channel: Option<&bardo_domain::ChannelDetails>,
    plan: &bardo_domain::ScenePlan,
    narration: &bardo_domain::Narration,
    saved: Option<&bardo_domain::SavedTimeline>,
    assets: &[MediaAsset],
    music: Option<&MediaAsset>,
    performed: &PerformedCut,
    opening: Touches,
) -> (Timeline, bool) {
    let new = NewCut::of(project, channel, saved);
    let restored = saved.and_then(|saved| {
        let timeline = Timeline::restore(saved, plan, narration, assets)?;
        // A cut saved before captions existed gets them now.
        Some(if saved.captions.is_none() {
            timeline
                .with_caption_style(new.caption_style)
                .with_caption_highlight(new.caption_highlight)
        } else {
            timeline
        })
    });
    let found = restored.is_some();
    // A cut that starts over keeps the frame shape it had, and puts each
    // take's performed clip on unless the project said not to.
    let timeline = match restored {
        Some(timeline) => timeline.with_performed(performed.places.clone()),
        None => {
            let cut = new.start(
                Timeline::rough_cut(plan, narration, new.aspect).with_motion(new.motion, plan),
                music,
            );
            let cut = cut
                .with_performed(performed.places.clone())
                .with_touches(opening);
            if performed.in_rough_cut {
                cut.with_performed_takes(&performed.rough)
            } else {
                cut
            }
        }
    };
    // A scene Bardo composed from a product image is shown whole and only
    // zooms (#278), whatever the channel's pattern or a saved cut says: a
    // pan would carry the product out of the frame or under the captions,
    // and a window of another shape would cut it.
    (timeline.with_composed_whole(plan), found)
}

/// The motions of a video whose channel cannot be told: as they were before
/// depth, so its cut stays as it was.
const NO_CHANNEL_MOTION: MotionDefault = MotionDefault {
    pattern: MotionPattern::Varied,
    strength: MotionStrength::Medium,
    depth: false,
};

/// How a cut that starts over looks: as the channel starts one, keeping the
/// frame shape and the finish of the cut it replaces.
struct NewCut {
    motion: MotionDefault,
    caption_style: CaptionStyle,
    caption_highlight: CaptionHighlight,
    aspect: AspectRatio,
    finish: Finish,
}

impl NewCut {
    fn of(
        project: &VideoProject,
        channel: Option<&bardo_domain::ChannelDetails>,
        saved: Option<&bardo_domain::SavedTimeline>,
    ) -> NewCut {
        NewCut {
            // A new cut's stills move as the channel says.
            motion: channel.map_or(NO_CHANNEL_MOTION, |details| details.motion()),
            // Its captions take the channel's style and highlight.
            caption_style: channel
                .map_or(CaptionStyle::default(), |details| details.caption_style()),
            caption_highlight: channel.map_or(CaptionHighlight::default(), |details| {
                details.caption_highlight()
            }),
            // It has the shape the one before it had, or the shape of the
            // project's format.
            aspect: saved.map_or_else(
                || {
                    project
                        .format(channel.map_or(VideoFormat::default(), |details| details.format()))
                        .aspect()
                },
                |saved| saved.aspect,
            ),
            // It keeps the finish it had too, or takes the channel's.
            finish: saved.map_or_else(
                || channel.map_or(Finish::None, |details| details.finish()),
                |saved| saved.finish,
            ),
        }
    }

    /// `cut`, just made, looking so, with the track in use under it.
    fn start(&self, cut: Timeline, music: Option<&MediaAsset>) -> Timeline {
        let cut = cut
            .with_caption_style(self.caption_style)
            .with_caption_highlight(self.caption_highlight)
            .with_finish(self.finish);
        match music {
            Some(music) => cut.use_music(None, music).unwrap_or(cut),
            None => cut,
        }
    }
}

/// The cut the highlight `project` plays now, and whether it is the one the
/// user saved: the saved cut while it still fits the piece and the media,
/// else the piece's stretch, started as any cut of the channel is (#708)
/// and as the video's options say (#711).
fn highlight_cut(
    project: &VideoProject,
    channel: Option<&bardo_domain::ChannelDetails>,
    (piece, video, parts): (&HighlightPiece, Option<&HighlightVideo>, &[NarratedPart]),
    saved: Option<&bardo_domain::SavedTimeline>,
    assets: &[MediaAsset],
    music: Option<&MediaAsset>,
) -> (Timeline, bool) {
    if let Some(cut) =
        saved.and_then(|saved| Timeline::restore_highlight(saved, piece, parts, assets))
    {
        return (cut, true);
    }
    let new = NewCut::of(project, channel, saved);
    let mut cut = Timeline::highlight_cut(piece, new.aspect);
    if let Some(video) = video {
        cut = cut
            .with_piece_framing(video.frame.framing())
            .with_captions_shown(video.captions);
        cut = cut
            .with_touches(video.touches.clone())
            .with_caption_language(video.language);
    }
    let cut = new.start(cut.with_parts(parts), None);
    let laid = music.and_then(|music| cut.lay_soundtrack(None, Some(music)).ok());
    (laid.unwrap_or(cut), false)
}

/// What a cut knows of a project's performed clips (#193).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PerformedCut {
    /// Where each performed clip of the narration belongs.
    pub places: Vec<PerformedPlace>,
    /// The ones a new rough cut puts on: each take's used last, in the
    /// narration's order.
    pub rough: Vec<PerformedPlace>,
    /// Each one's take, from 1, by file.
    pub takes: HashMap<String, u32>,
    /// Whether a new rough cut puts them on.
    pub in_rough_cut: bool,
}

impl PerformedCut {
    /// What `clips` (oldest first) give a cut of `narration`: those made on
    /// it whose video is among `assets`. A clip starts filling a 9:16 frame
    /// on its take's face when it knows where that is, else centered.
    pub(crate) fn of(
        clips: &[PerformedClip],
        assets: &[MediaAsset],
        narration: &Narration,
        in_rough_cut: bool,
    ) -> PerformedCut {
        let mut cut = PerformedCut {
            in_rough_cut,
            ..PerformedCut::default()
        };
        let mut latest: Vec<(u32, PerformedPlace)> = Vec::new();
        for clip in clips {
            let Some(stretch) = clip.stretch.filter(|s| s.narration == narration.id) else {
                continue;
            };
            let Some(asset) = assets
                .iter()
                .find(|asset| asset.id == clip.asset && asset.kind == MediaKind::Video)
            else {
                continue;
            };
            let framing = match (clip.face, asset.picture) {
                (Some((x, y)), Some(picture)) => {
                    let share = |value: u16| f32::from(value) / 1_000.0;
                    Framing::Crop(bardo_domain::CropPosition::centered_on(
                        picture,
                        AspectRatio::Vertical,
                        share(x),
                        share(y),
                    ))
                }
                _ => Framing::default(),
            };
            let place = PerformedPlace {
                file: asset.file.clone(),
                length: asset.duration,
                start: stretch.start,
                end: stretch.end,
                framing,
            };
            cut.takes.insert(asset.file.clone(), clip.position + 1);
            latest.retain(|(position, _)| *position != clip.position);
            latest.push((clip.position, place.clone()));
            cut.places.push(place);
        }
        latest.sort_by_key(|(_, place)| place.start);
        cut.rough = latest.into_iter().map(|(_, place)| place).collect();
        cut
    }
}

/// The file a cut's voice is read from, and what is said in it: each word
/// with its start and end in the file.
struct Voice<'a> {
    file: &'a str,
    duration: Duration,
    said: Vec<(&'a str, Duration, Duration)>,
}

impl Bardo {
    pub(crate) fn editor_project(
        &self,
        project: VideoProjectId,
    ) -> Result<VideoProject, EditorError> {
        self.themes
            .project(project)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(EditorError::ProjectNotFound)
    }

    /// What the editor shows for `project` now.
    pub fn editor_view(&self, project: VideoProjectId) -> Result<EditorView, EditorError> {
        let project = self.editor_project(project)?;
        // A loose video's own settings stand in for its channel's (#341).
        let channel = self.video_details(&project)?;
        let channel_name = channel
            .as_ref()
            .map(|details| details.name().to_owned())
            .unwrap_or_default();
        let transition = channel
            .as_ref()
            .map_or(Transition::default(), |details| details.transition());
        let motion = channel
            .as_ref()
            .map_or(NO_CHANNEL_MOTION, |details| details.motion());
        // A highlight is cut from its piece, and has neither of the rest.
        let piece = self.highlight_pieces.highlight_piece(project.id)?;
        let narration = self.narrations.narration(project.id)?;
        let plan = self.scene_plans.scene_plan(project.id)?;
        let job = self.latest_proxies_job(project.id, None);
        let problems = held_back(job.as_ref());
        let depth_job = self.latest_job_of(JobKind::StillDepth, project.id);
        let undepthed = depths_held_back(depth_job.as_ref());
        let has = |name: &str| self.files.exists(project.id, name);
        let thumbnail = |scene: &Scene| {
            let (file, at) = scene.miniature()?;
            Some((self.files.path(project.id, file), at))
        };

        // A generated track waiting for review is not in the media bin yet;
        // the one in use starts every new cut on the music track.
        let tracks = self.music_tracks.music_tracks(project.id)?;
        let mut assets = self.media_assets.media_assets(project.id)?;
        assets.retain(|asset| !tracks.holds_back(asset.id));
        // Found footage and declared imports join the bin now that credits
        // reach every post; pictures wait for found scenes (#444).
        let rights = self.media_rights.media_rights(project.id)?;
        let held_back = crate::declared_imports::held_back_files(&assets, &rights);
        assets.retain(|asset| !held_back.contains(&asset.file));
        // Brought into the media, the recording is one of its files.
        let recording = self
            .captures
            .capture(project.id)?
            .filter(|capture| has(&capture.video_file))
            .filter(|capture| {
                !assets.iter().any(|asset| {
                    asset.is_mapped()
                        && asset.name == capture.file_name
                        && asset.duration.abs_diff(capture.video.duration) < frame_time(1)
                })
            })
            .map(|capture| BinRecording {
                name: capture.file_name,
                path: self.files.path(project.id, &capture.video_file),
                duration: capture.video.duration,
            });
        let music = tracks
            .in_use()
            .and_then(|track| assets.iter().find(|asset| asset.id == track.asset))
            .cloned();
        let saved = self.timelines.saved_timeline(project.id)?;
        let performed_in_rough_cut = self.media_assets.performed_in_rough_cut(project.id)?;
        let performed = match &narration {
            Some(narration) => PerformedCut::of(
                &self.media_assets.performed_clips(project.id)?,
                &assets,
                narration,
                performed_in_rough_cut,
            ),
            None => PerformedCut::default(),
        };
        let made_as = match &piece {
            Some(_) => self.highlight_videos.highlight_video(project.id)?,
            None => None,
        };
        let parts = match &piece {
            Some(_) => self.narrated_parts.narrated_parts(project.id)?,
            None => Vec::new(),
        };
        // A highlight's music is the soundtrack it was given (#714).
        let music = match &made_as {
            Some(video) => assets
                .iter()
                .find(|asset| Some(&asset.file) == video.soundtrack_file.as_ref())
                .cloned(),
            None => music,
        };
        let channel_language = channel
            .as_ref()
            .map(|details| details.language())
            .unwrap_or_default();
        let mut caption_sources = CaptionSources::default();
        let (timeline, basis, cut_outdated) = match (&piece, &plan, &narration) {
            (Some(piece), ..) => {
                let (mut timeline, restored) = highlight_cut(
                    &project,
                    channel.as_ref(),
                    (piece, made_as.as_ref(), &parts),
                    saved.as_ref(),
                    &assets,
                    music.as_ref(),
                );
                if let Some(has) = timeline.captions().translation() {
                    caption_sources =
                        self.caption_sources(project.id, has.language, channel_language)?;
                    timeline.take_translations(&caption_sources);
                }
                let basis = CutBasis::Highlight { piece: piece.id };
                (Some(timeline), Some(basis), saved.is_some() && !restored)
            }
            (None, Some(plan), Some(narration)) => {
                let opening =
                    self.starting_opening(&project, channel.as_ref(), plan, saved.as_ref())?;
                let (timeline, restored) = project_cut(
                    &project,
                    channel.as_ref(),
                    plan,
                    narration,
                    saved.as_ref(),
                    &assets,
                    music.as_ref(),
                    &performed,
                    opening,
                );
                let basis = CutBasis::Plan {
                    scene_plan: plan.id,
                    narration: narration.id,
                };
                (Some(timeline), Some(basis), saved.is_some() && !restored)
            }
            _ => (None, None, false),
        };
        let sounds = self.commentary_sounds(&assets, &rights)?;
        let timeline = timeline.map(|timeline| {
            (timeline.with_commentary(crate::excerpts::commentary_files(&assets, &rights)))
                .with_sounding(crate::excerpts::sounding_files(&assets, &sounds))
        });
        let excerpts = self.editor_excerpts(
            project.id,
            timeline.as_ref(),
            narration.as_ref(),
            (&assets, &rights),
            sounds,
        )?;
        let mut clips = Vec::new();
        let (mut ready, mut total) = (0, 0);
        if let Some(timeline) = &timeline {
            for (index, item) in timeline.video().iter().enumerate() {
                let scene = item
                    .scene()
                    .and_then(|index| plan.as_ref()?.scenes().get(index));
                let shows = match &item.picture {
                    Picture::Scene(index) => ClipShows::Scene(*index),
                    Picture::Footage(file) => ClipShows::Footage(
                        assets
                            .iter()
                            .find(|asset| &asset.file == file)
                            .map_or_else(|| file.clone(), |asset| asset.name.clone()),
                    ),
                    Picture::Piece => ClipShows::Piece,
                    Picture::Narrated(place) => ClipShows::Narrated(*place),
                };
                // A stretch of a piece whose voice is gone would play mute.
                let mute = piece
                    .as_ref()
                    .filter(|piece| item.is_piece() && !has(&piece.voice))
                    .map(|piece| piece.voice.as_str())
                    // So would a narrator with nothing read.
                    .or_else(|| {
                        let place = item.narrated()?;
                        let part = parts.iter().find(|part| part.place == place)?;
                        let file = part.read.as_ref()?.file.as_str();
                        (!has(file)).then_some(file)
                    });
                let media = match (item.source.file(), ProxyKind::of(&item.source)) {
                    (Some(file), Some(kind)) if has(file) && mute.is_none() => {
                        if has(&proxy_name(file, kind)) {
                            ClipMedia::Ready
                        } else {
                            problems.get(file).cloned().unwrap_or(ClipMedia::Building)
                        }
                    }
                    _ => ClipMedia::Missing,
                };
                let is_clip = matches!(item.source, VideoSource::Clip { .. });
                // Where the picture starts to leave it: its end, or the
                // start of the transition out of it.
                let leaves = (index + 1 < timeline.video().len())
                    .then(|| timeline.transition_into(index + 1))
                    .flatten()
                    .map_or(item.end(), |transition| transition.start.min(item.end()));
                // A split piece of the same scene after it is no cut out
                // of the scene.
                let continues = timeline
                    .video()
                    .get(index + 1)
                    .is_some_and(|next| next.scene().is_some() && next.scene() == item.scene());
                let mouth_apart = match scene {
                    Some(scene) => self.mouth_is_apart(
                        project.id,
                        scene,
                        narration.as_ref(),
                        (timeline, item),
                    )?,
                    None => false,
                };
                let composed_scene = item
                    .scene()
                    .zip(scene)
                    .filter(|(_, scene)| {
                        scene.is_composed_scene()
                            || scene.is_custom_scene()
                            || scene.is_three_d_scene()
                    })
                    .map(|(at, scene)| ComposedInCut {
                        scene: at,
                        custom: scene.is_custom_scene(),
                        three_d: scene.is_three_d_scene(),
                        character: crate::shown_pictures::character_of(scene).is_some(),
                        // When the entrances of a written page end is not
                        // known.
                        moving_at_cut: !continues
                            && scene.is_composed_scene()
                            && composed_moving_at(
                                scene,
                                narration.as_ref(),
                                item.start + leaves.saturating_sub(item.at),
                            ),
                        mouth_apart,
                    });
                clips.push(ClipView {
                    composed_scene,
                    shows,
                    file: mute.or(item.source.file()).map(str::to_owned),
                    is_clip,
                    at: item.at,
                    duration: item.duration,
                    // Found footage plays from its in point (#444), in the
                    // file's own time: a slowed clip's played start is
                    // read back to the file's.
                    start: item.source.from()
                        + match &item.source {
                            VideoSource::Clip {
                                length,
                                stretched_from: Some(recorded),
                                ..
                            } if !length.is_zero() => Duration::from_nanos(
                                (item.start.as_nanos() * recorded.as_nanos() / length.as_nanos())
                                    as u64,
                            ),
                            _ => item.start,
                        },
                    media,
                    thumbnail: scene.and_then(thumbnail),
                    path: item
                        .source
                        .file()
                        .map(|file| self.files.path(project.id, file)),
                    // A composed or found picture came from no model.
                    image: scene
                        .filter(|scene| !scene.is_undrawn())
                        .and_then(|scene| scene.image().map(|image| image.generation.clone())),
                    composed: scene.is_some_and(Scene::shows_composed_shot),
                    found: scene.is_some_and(Scene::is_found),
                    depth_fit: match (&item.source, scene) {
                        (_, Some(scene)) => scene.depth_fit(),
                        _ => DepthFit::Never,
                    },
                    depth: item
                        .played_motion()
                        .filter(|motion| motion.depth)
                        .and_then(|_| item.source.file())
                        .map(|still| {
                            if has(&depth_name(still)) {
                                ClipDepth::Ready
                            } else {
                                undepthed.get(still).cloned().unwrap_or(ClipDepth::Reading)
                            }
                        }),
                    clip: scene
                        .filter(|scene| is_clip && !scene.is_undrawn())
                        .and_then(|scene| scene.clip().map(|clip| clip.generation.clone())),
                    slowed: match &item.source {
                        VideoSource::Clip {
                            length,
                            stretched_from: Some(recorded),
                            ..
                        } => Some(SlowedClip {
                            recorded: *recorded,
                            played: *length,
                        }),
                        _ => None,
                    },
                    text: scene.map(|scene| scene.text.clone()).unwrap_or_default(),
                    performance: timeline.sync(index).and_then(|sync| {
                        let file = item.source.file()?;
                        Some(ClipPerformance {
                            take: *performed.takes.get(file)?,
                            sync,
                            can_sync: timeline.back_in_sync(index).is_ok(),
                        })
                    }),
                });
            }
        }
        for (file, kind) in proxy_orders(timeline.as_ref(), &assets) {
            if has(&file) {
                total += 1;
                if has(&proxy_name(&file, kind)) {
                    ready += 1;
                }
            }
        }
        let scenes = plan
            .as_ref()
            .map(|plan| {
                let shown = plan.shown_sources();
                plan.scenes()
                    .iter()
                    .enumerate()
                    .map(|(index, scene)| BinScene {
                        index,
                        start: scene.start,
                        end: scene.end,
                        duration: scene.duration(),
                        source: shown[index].clone(),
                        prompt: (self.three_d_said(scene)).unwrap_or_else(|| {
                            (scene.custom_scene())
                                .filter(|_| scene.is_custom_scene())
                                .map(bardo_domain::CustomScene::subject)
                                .unwrap_or(scene.prompt().as_str())
                                .to_owned()
                        }),
                        design: (scene.composition())
                            .filter(|_| scene.is_composed_scene())
                            .and_then(StoredComposition::composition)
                            .map(Composition::design),
                        found: scene.is_found(),
                        thumbnail: thumbnail(scene),
                        waits: SceneWaits::of(scene, &shown[index]),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let peaks = |file: &str| {
            self.files
                .read(project.id, &proxy_name(file, ProxyKind::Audio))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Peaks>(&bytes).ok())
                .map(|peaks| (peaks.peaks_per_second, peaks.peaks))
        };
        let media = assets
            .into_iter()
            .map(|asset| {
                let kind = asset_proxy(&asset);
                let media = if !has(&asset.file) {
                    ClipMedia::Missing
                } else if has(&proxy_name(&asset.file, kind)) {
                    ClipMedia::Ready
                } else {
                    problems
                        .get(&asset.file)
                        .cloned()
                        .unwrap_or(ClipMedia::Building)
                };
                BinMedia {
                    peaks: (asset.kind == MediaKind::Audio)
                        .then(|| peaks(&asset.file))
                        .flatten(),
                    take: performed.takes.get(&asset.file).copied(),
                    media,
                    asset,
                }
            })
            .collect();
        // The voice of the cut and what it says: a highlight's own words
        // are read as a narration's (#708).
        let narrated: Vec<_> = parts.iter().flat_map(NarratedPart::cut_words).collect();
        let voice = match (&piece, &narration) {
            (Some(piece), _) => Some(Voice {
                file: &piece.voice,
                duration: piece.length,
                said: piece
                    .words
                    .iter()
                    .chain(&narrated)
                    .map(|word| (word.text.as_str(), word.start, word.end))
                    .collect(),
            }),
            (None, Some(narration)) => Some(Voice {
                file: &narration.audio_file,
                duration: narration.duration,
                said: narration
                    .words()
                    .map(|(text, timing)| (text, timing.start, timing.end))
                    .collect(),
            }),
            (None, None) => None,
        };
        let narration_track = voice.as_ref().map(|voice| {
            let words = timeline.as_ref().map_or_else(Vec::new, |timeline| {
                voice
                    .said
                    .iter()
                    .filter_map(|&(text, start, end)| {
                        let start = timeline.on_narration(start)?;
                        // A word cut short ends where its piece does.
                        let end = timeline
                            .on_narration(end)
                            .filter(|end| *end >= start)
                            .unwrap_or(start);
                        Some(WordMark {
                            text: text.to_owned(),
                            start,
                            end,
                        })
                    })
                    .collect()
            });
            NarrationTrack {
                file: voice.file.to_owned(),
                duration: voice.duration,
                words,
                peaks: peaks(voice.file),
                parts: (timeline.iter())
                    .flat_map(|timeline| timeline.narration())
                    .filter(|item| item.file != voice.file)
                    .filter_map(|item| Some((item.file.clone(), peaks(&item.file)?)))
                    .collect(),
            }
        });
        let words = || {
            voice
                .iter()
                .flat_map(|voice| &voice.said)
                .map(|&(_, start, end)| (start, end))
        };
        let word_boundaries = timeline
            .as_ref()
            .map_or_else(Vec::new, |timeline| timeline.word_boundaries(words()));
        let ducking = timeline
            .as_ref()
            .and_then(|timeline| timeline.ducking(words()));
        let captions = timeline
            .as_ref()
            .map_or_else(Vec::new, Timeline::caption_spans);
        let suggestions = self.suggestions_view(
            project.id,
            timeline.as_ref(),
            narration.as_ref(),
            plan.as_ref(),
        )?;
        let bridges = self.bridge_views(project.id, timeline.as_ref())?;
        let reuse = match &timeline {
            // All of a highlight is of its source, whose credit it carries: a
            // share of the cut says nothing (#709).
            Some(timeline) if !project.is_highlight() => self.reuse_of(project.id, timeline)?,
            _ => None,
        };
        let pacing = match &timeline {
            Some(timeline) => {
                self.pacing_of(&project, timeline, plan.as_ref(), narration.as_ref())?
            }
            None => None,
        };
        let faces = match &piece {
            Some(piece) => {
                let kept = self.highlight_pieces.piece_faces(piece.id)?;
                Some(Arc::new(kept.unwrap_or_else(|| {
                    PieceFaces::unseen(piece.id, PictureSize::new(1920, 1080), piece.length)
                })))
            }
            None => None,
        };
        let highlight = match made_as {
            Some(video) => {
                let language = self.published_language(project.id, channel_language)?;
                Some((video, language))
            }
            None => None,
        };
        Ok(EditorView {
            reuse,
            excerpts,
            pacing,
            graphics: match highlight {
                Some(_) => self.video_graphics(&project)?,
                None => Graphics::default(),
            },
            highlight,
            channel_language,
            caption_sources,
            faces,
            bridges,
            suggestions,
            has_performed: !performed.places.is_empty(),
            performed_in_rough_cut,
            channel_name,
            transition,
            motion,
            stale: plan
                .as_ref()
                .is_some_and(|plan| plan.is_stale(narration.as_ref())),
            has_narration: voice.is_some(),
            first_text_at: plan
                .as_ref()
                .and_then(bardo_domain::ScenePlan::first_text_at),
            timeline,
            basis,
            cut_outdated,
            word_boundaries,
            ducking,
            captions,
            clips,
            scenes,
            media,
            recording,
            narration: narration_track,
            proxies_ready: ready,
            proxies_total: total,
            job,
            depth_job,
            project,
        })
    }

    /// Opens the editor on `project` and starts building the proxies its
    /// timeline lacks. A saved cut the scenes or narration left behind is
    /// replaced by the rough cut, once, and the editor says so.
    pub fn open_editor(&self, project: VideoProjectId) -> Result<Editor, EditorError> {
        let view = self.editor_view(project)?;
        let cut_reset = view.cut_outdated;
        if let (true, Some(timeline), Some(basis)) = (cut_reset, &view.timeline, view.basis) {
            self.save_cut(project, timeline, basis)?;
        }
        let view = self.queue_missing(view)?;
        // A video run ahead says when its cut was rendered without this.
        if view.timeline.as_ref().is_some_and(|cut| !cut.is_empty())
            && let Err(error) = self
                .themes
                .cut_opened(project, whole_millis(bardo_domain::now()))
        {
            tracing::warn!(%error, "could not note that a cut was opened");
        }
        let mut editor = Editor {
            view,
            media: Arc::clone(&self.media),
            audio: Arc::clone(&self.audio),
            files: Arc::clone(&self.files),
            playhead: Duration::ZERO,
            selection: None,
            lane: None,
            playing: None,
            still: None,
            whole: None,
            error: None,
            history: History::default(),
            snapping: true,
            cut_reset,
            trial: None,
        };
        editor.show_still();
        Ok(editor)
    }

    /// Reads the editor's view again (after jobs moved), queueing proxies
    /// for media that entered the timeline. A timeline changed from outside
    /// (new scenes or narration) can no longer be undone; a cut they left
    /// behind starts over from the rough cut, as on opening.
    pub fn refresh_editor(&self, editor: &mut Editor) -> Result<(), EditorError> {
        let project = editor.project();
        let view = self.editor_view(project)?;
        if let (true, Some(timeline), Some(basis)) = (view.cut_outdated, &view.timeline, view.basis)
        {
            self.save_cut(project, timeline, basis)?;
            editor.cut_reset = true;
        }
        let view = self.queue_missing(view)?;
        // Lines filled with a translation that came meanwhile are no other
        // cut: what was done to it can still be undone.
        let mut before = editor.view.timeline.clone();
        if let Some(before) = &mut before {
            before.take_translations(&view.caption_sources);
        }
        if view.timeline != before {
            editor.history.clear();
        }
        editor.update(view);
        Ok(())
    }

    /// The finish the Dossier stage suggests for `project` (#445):
    /// *Documentary* once its scene plan has found scenes and its cut, or
    /// the cut it would start with, has none; `None` while the video has
    /// no cut to grade (no scene plan or narration yet).
    pub(crate) fn suggested_finish(
        &self,
        project: &VideoProject,
    ) -> Result<Option<Finish>, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(project.id)? else {
            return Ok(None);
        };
        if self.narrations.narration(project.id)?.is_none() {
            return Ok(None);
        }
        let current = match self.timelines.saved_timeline(project.id)? {
            Some(saved) => saved.finish,
            None => self
                .video_details(project)?
                .map_or(Finish::None, |details| details.finish()),
        };
        Ok(Finish::suggested(
            plan.scenes().iter().any(Scene::is_found),
            current,
        ))
    }

    /// Grades `project`'s cut in `finish` and saves it, from outside the
    /// editor: the Dossier stage's suggestion (#445). The cut the editor
    /// would open is the one changed, so a cut never saved is saved now;
    /// an open editor picks the change up on its next refresh, and the
    /// user changes it back in the editor as any finish. A saved cut that
    /// no longer fits its plan or narration only has its finish changed:
    /// opening the editor starts it over, keeping the finish, and says so.
    /// A video with no cut yet (no scene plan or narration) changes
    /// nothing.
    pub fn apply_finish(&self, project: VideoProjectId, finish: Finish) -> Result<(), EditorError> {
        let view = self.editor_view(project)?;
        if view.cut_outdated {
            if let Some(mut saved) = self.timelines.saved_timeline(project)?
                && saved.finish != finish
            {
                saved.finish = finish;
                self.timelines.save_timeline(&saved)?;
            }
            return Ok(());
        }
        let (Some(mut timeline), Some(basis)) = (view.timeline, view.basis) else {
            return Ok(());
        };
        match timeline.apply(&Edit::SetFinish(finish)) {
            Ok(_) => {}
            Err(EditError::NoChange) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        self.save_cut(project, &timeline, basis)?;
        Ok(())
    }

    /// What a cut of `project` is made on now: its highlight's piece, or its
    /// scene plan and narration.
    fn cut_basis(&self, project: VideoProjectId) -> Result<Option<CutBasis>, EditorError> {
        if let Some(piece) = self.highlight_pieces.highlight_piece(project)? {
            return Ok(Some(CutBasis::Highlight { piece: piece.id }));
        }
        let plan = self.scene_plans.scene_plan(project)?;
        let narration = self.narrations.narration(project)?;
        Ok(plan.zip(narration).map(|(plan, narration)| CutBasis::Plan {
            scene_plan: plan.id,
            narration: narration.id,
        }))
    }

    pub(crate) fn save_cut(
        &self,
        project: VideoProjectId,
        timeline: &Timeline,
        basis: CutBasis,
    ) -> Result<(), RepositoryError> {
        self.timelines.save_timeline(&timeline.to_saved(
            project,
            self.profile.id,
            basis,
            bardo_domain::now(),
        ))
    }

    /// Makes `action` on the editor's timeline and saves the cut. An edit
    /// that changes nothing (a trim already at its limit) is no error.
    /// Scenes or narration redone since the editor last read them take the
    /// cut the action aimed at away: the editor starts over and says so.
    pub fn edit(&self, editor: &mut Editor, action: EditAction) -> Result<(), EditorError> {
        self.change(editor, Change::Action(action))
    }

    /// Sets caption `index`'s text (trimmed, on one line); empty or too
    /// long text is refused.
    pub fn set_caption_text(
        &self,
        editor: &mut Editor,
        index: usize,
        text: &str,
    ) -> Result<(), EditorError> {
        self.change(
            editor,
            Change::Edit(Edit::SetCaptionText {
                index,
                text: text.to_owned(),
            }),
        )
    }

    /// Sets what caption `index` says in the captions' other language
    /// (#718); empty shows nothing of it on that line.
    pub fn set_translated_text(
        &self,
        editor: &mut Editor,
        index: usize,
        text: &str,
    ) -> Result<(), EditorError> {
        self.change(
            editor,
            Change::Edit(Edit::SetTranslatedText {
                index,
                text: Some(text.trim().to_owned()),
            }),
        )
    }

    /// Shows the captions as spoken, in the language they were translated
    /// into, or in both. Sends nothing.
    pub fn show_translation(
        &self,
        editor: &mut Editor,
        shown: TranslationShown,
    ) -> Result<(), EditorError> {
        let view = &editor.view;
        let Some((timeline, has)) = (view.timeline.as_ref())
            .and_then(|timeline| Some((timeline, timeline.captions().translation()?)))
        else {
            return Ok(());
        };
        let choice = CaptionLanguage {
            shown,
            language: has.language,
        };
        let edit = timeline.captions_in(choice, &view.caption_sources);
        self.change(editor, Change::Edit(edit))
    }

    /// Makes `edit` on the editor's timeline, saved and undoable like any
    /// other, and selects `selection`.
    pub(crate) fn apply_edit(
        &self,
        editor: &mut Editor,
        edit: Edit,
        selection: Option<ItemRef>,
    ) -> Result<(), EditorError> {
        self.change(editor, Change::Edit(edit))?;
        editor.select(selection);
        Ok(())
    }

    pub(crate) fn change(&self, editor: &mut Editor, change: Change) -> Result<(), EditorError> {
        let project = editor.project();
        if self.cut_basis(project)? != editor.view.basis || self.commentary_changed(editor)? {
            return self.refresh_editor(editor);
        }
        let (Some(mut timeline), Some(basis)) = (editor.view.timeline.clone(), editor.view.basis)
        else {
            return Err(EditorError::NothingToCut);
        };
        // T on a cut that has a transition keeps it and shows it.
        if let Change::Action(EditAction::TransitionAtPlayhead) = change
            && let Some(index) = timeline
                .cut_near(editor.playhead)
                .filter(|&index| timeline.video()[index].transition.is_some())
        {
            editor.select(Some(ItemRef::video(index)));
            return Ok(());
        }
        let mut history = editor.history.clone();
        let windows = timeline.windows().clone();
        // Items may have moved: the selection goes, a picked lane stays. A
        // shot's window moves none, and is looked at with its clip selected.
        let after_undo = |timeline: &Timeline| {
            (editor.lane.is_none() && *timeline.windows() == windows).then_some(None)
        };
        let made = match change {
            Change::Action(EditAction::Undo) => history
                .undo(&mut timeline)
                .map(|done| (done, after_undo(&timeline))),
            Change::Action(EditAction::Redo) => history
                .redo(&mut timeline)
                .map(|done| (done, after_undo(&timeline))),
            Change::Action(action) => {
                let (edit, selection) = editor.edit_for(action)?;
                history
                    .apply(&mut timeline, &edit)
                    .map(|()| (true, selection))
            }
            Change::Edit(edit) => history.apply(&mut timeline, &edit).map(|()| (true, None)),
            Change::Placed(edit, selection) => history
                .apply(&mut timeline, &edit)
                .map(|()| (true, Some(selection))),
        };
        let selection = match made {
            Ok((true, selection)) => selection,
            Ok((false, _)) | Err(EditError::NoChange) => return Ok(()),
            Err(error) => {
                // A failed undo leaves a history that no longer fits.
                editor.history = history;
                return Err(error.into());
            }
        };
        // Nothing that waits outside the bin reaches the cut, not even by
        // undoing its removal.
        let before: Vec<&str> = editor
            .view
            .timeline
            .as_ref()
            .map(Timeline::files)
            .unwrap_or_default();
        let assets = self.media_assets.media_assets(project)?;
        let held_back = crate::declared_imports::held_back_files(
            &assets,
            &self.media_rights.media_rights(project)?,
        );
        // Footage removed from the video since the history was made (a
        // declared import removed on the dossier's Media tab) is refused as
        // well: a cut naming a file it no longer has would be made again.
        let gone =
            |file: &str| {
                timeline.video().iter().any(
                    |item| matches!(&item.picture, Picture::Footage(footage) if footage == file),
                ) && !assets.iter().any(|asset| asset.file == file)
            };
        if timeline.files().into_iter().any(|file| {
            !before.contains(&file) && (held_back.iter().any(|held| held == file) || gone(file))
        }) {
            return Err(EditorError::HeldBack);
        }
        if !self.keeps_excerpts_of(project, &timeline)? {
            return Err(EditorError::ExcerptGone);
        }
        // A sentence an undo brought back has its translation at once.
        timeline.take_translations(&editor.view.caption_sources);
        self.save_cut(project, &timeline, basis)
            .map_err(EditorError::NotSaved)?;
        let view = self.editor_view(project)?;
        // An edit may put depth on a still that was not read yet (#480).
        let view = self.queue_missing_depths(view, false)?;
        editor.history = history;
        editor.cut_reset = false;
        editor.update(view);
        if let Some(selection) = selection {
            editor.select(selection);
        }
        Ok(())
    }

    /// Makes a new rough cut of the editor's project put each take's
    /// performed clip on, or not. A cut the user edited stays as it is; a
    /// rough cut never edited is made again at once.
    pub fn set_performed_in_rough_cut(
        &self,
        editor: &mut Editor,
        on: bool,
    ) -> Result<(), EditorError> {
        self.media_assets
            .set_performed_in_rough_cut(editor.project(), on)
            .map_err(EditorError::NotSaved)?;
        self.refresh_editor(editor)
    }

    /// Builds again the proxies that failed or were cancelled.
    pub fn retry_proxies(&self, editor: &mut Editor) -> Result<(), EditorError> {
        let view = self.editor_view(editor.project())?;
        let before = view.job.as_ref().map(Job::id);
        let view = self.queue_missing_proxies(view, true)?;
        if view.job.as_ref().map(Job::id) == before {
            return Err(EditorError::NothingToRetry);
        }
        editor.update(view);
        Ok(())
    }

    /// Queues a proxies job for the timeline's files that have none, unless
    /// one is running. Files the latest job failed on or was cancelled
    /// over wait for `retry`.
    pub(crate) fn queue_missing_proxies(
        &self,
        view: EditorView,
        retry: bool,
    ) -> Result<EditorView, EditorError> {
        if view.job.as_ref().is_some_and(|job| job.state().is_active()) {
            return Ok(view);
        }
        let project = view.project.id;
        let held = if retry {
            HashMap::new()
        } else {
            held_back(view.job.as_ref())
        };
        let assets: Vec<MediaAsset> = view.media.iter().map(|media| media.asset.clone()).collect();
        // A made bridge plays in the preview on its cut, before it is used.
        let bridges = view
            .bridges
            .iter()
            .filter(|bridge| bridge.is_ready())
            .filter_map(|bridge| Some((bridge.file.clone()?, ProxyKind::Clip)));
        let files: Vec<ProxyOrder> = proxy_orders(view.timeline.as_ref(), &assets)
            .into_iter()
            .chain(bridges)
            .filter(|(file, kind)| {
                self.files.exists(project, file)
                    && !self.files.exists(project, &proxy_name(file, *kind))
                    && !held.contains_key(file)
            })
            .map(|(file, kind)| ProxyOrder { file, kind })
            .collect();
        if files.is_empty() {
            return Ok(view);
        }
        let payload = to_json(&ProxiesPayload {
            project: project.to_string(),
            files,
            capture: None,
        });
        self.jobs
            .enqueue(Job::new(self.profile.id, JobKind::Proxies, payload))?;
        // Read again, so the clips show as building under the new job.
        self.editor_view(project)
    }

    /// Queues what the preview of `view`'s cut still needs.
    pub(crate) fn queue_missing(&self, view: EditorView) -> Result<EditorView, EditorError> {
        let view = self.queue_missing_proxies(view, false)?;
        self.queue_missing_depths(view, false)
    }

    /// Queues the depth of the stills that failed or were cancelled again.
    pub fn retry_depths(&self, editor: &mut Editor) -> Result<(), EditorError> {
        let view = self.editor_view(editor.project())?;
        let before = view.depth_job.as_ref().map(Job::id);
        let view = self.queue_missing_depths(view, true)?;
        if view.depth_job.as_ref().map(Job::id) == before {
            return Err(EditorError::NothingToRetry);
        }
        editor.update(view);
        Ok(())
    }

    /// Queues a job for the depth of the stills that move with it and have
    /// none (#480), unless one is running: once each, however many times
    /// the cut shows one. Those the latest job failed on or was cancelled
    /// over wait for `retry`.
    fn queue_missing_depths(
        &self,
        view: EditorView,
        retry: bool,
    ) -> Result<EditorView, EditorError> {
        let running = view.depth_job.as_ref();
        if running.is_some_and(|job| job.state().is_active()) {
            return Ok(view);
        }
        let project = view.project.id;
        let mut stills: Vec<String> = Vec::new();
        for clip in &view.clips {
            let waits = clip.depth.as_ref().is_some_and(|depth| match depth {
                ClipDepth::Ready => false,
                ClipDepth::Reading => true,
                ClipDepth::Failed(_) | ClipDepth::Cancelled => retry,
            });
            if let Some(still) = clip.file.as_ref().filter(|_| waits)
                && self.files.exists(project, still)
                && !stills.contains(still)
            {
                stills.push(still.clone());
            }
        }
        if stills.is_empty() {
            return Ok(view);
        }
        let payload = to_json(&DepthsPayload {
            project: project.to_string(),
            stills,
        });
        self.jobs
            .enqueue(Job::new(self.profile.id, JobKind::StillDepth, payload))?;
        self.editor_view(project)
    }
}

/// What `Bardo::change` makes: an action from the timeline, or an edit
/// that carries more than an action can (a caption's text).
pub(crate) enum Change {
    Action(EditAction),
    Edit(Edit),
    /// An edit worked out outside the timeline, and what is selected after
    /// it.
    Placed(Edit, Option<ItemRef>),
}

/// The files the latest proxies job could not do, and why: a failed job's
/// failures, or every file of a cancelled one. They wait for a retry.
fn held_back(job: Option<&Job>) -> HashMap<String, ClipMedia> {
    let mut held = HashMap::new();
    let Some(job) = job else {
        return held;
    };
    match job.state() {
        JobState::Failed => {
            let checkpoint: ProxiesCheckpoint = job
                .checkpoint()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or_default();
            for failure in checkpoint.failed {
                held.insert(failure.file, ClipMedia::ProxyFailed(failure.trouble));
            }
        }
        JobState::Cancelled => {
            if let Ok(payload) = serde_json::from_str::<ProxiesPayload>(job.payload()) {
                for order in payload.files {
                    held.insert(order.file, ClipMedia::ProxyCancelled);
                }
            }
        }
        JobState::Queued | JobState::Running | JobState::Done => {}
    }
    held
}

/// The stills the latest depth job could not read, or did not get to
/// before it was cancelled. They wait for a retry.
fn depths_held_back(job: Option<&Job>) -> HashMap<String, ClipDepth> {
    let Some(job) = job else {
        return HashMap::new();
    };
    match job.state() {
        JobState::Failed => job
            .checkpoint()
            .and_then(|text| serde_json::from_str::<ProxiesCheckpoint>(text).ok())
            .unwrap_or_default()
            .failed
            .into_iter()
            .map(|failure| (failure.file, ClipDepth::Failed(failure.detail)))
            .collect(),
        JobState::Cancelled => serde_json::from_str::<DepthsPayload>(job.payload())
            .map(|payload| payload.stills)
            .unwrap_or_default()
            .into_iter()
            .map(|still| (still, ClipDepth::Cancelled))
            .collect(),
        JobState::Queued | JobState::Running | JobState::Done => HashMap::new(),
    }
}

/// The proxy an imported file gets: a clip proxy for footage, a still
/// for a picture, waveform peaks for audio.
fn asset_proxy(asset: &MediaAsset) -> ProxyKind {
    match asset.kind {
        MediaKind::Video => ProxyKind::Clip,
        MediaKind::Picture => ProxyKind::Still,
        MediaKind::Audio => ProxyKind::Audio,
    }
}

/// Every file of the timeline, if there is one, and what it gets: pictures
/// first, in order, then the audio tracks', then imported files not placed
/// yet.
fn proxy_orders(timeline: Option<&Timeline>, assets: &[MediaAsset]) -> Vec<(String, ProxyKind)> {
    let mut orders: Vec<(String, ProxyKind)> = Vec::new();
    let video = timeline
        .into_iter()
        .flat_map(Timeline::video)
        .filter_map(|item| Some((item.source.file()?.to_owned(), ProxyKind::of(&item.source)?)));
    let audio = timeline
        .into_iter()
        .flat_map(|timeline| AudioLane::ALL.iter().flat_map(|lane| timeline.audio(*lane)))
        .map(|item| (item.file.clone(), ProxyKind::Audio));
    let bin = assets
        .iter()
        .map(|asset| (asset.file.clone(), asset_proxy(asset)));
    for order in video.chain(audio).chain(bin) {
        if !orders.contains(&order) {
            orders.push(order);
        }
    }
    orders
}

/// A media engine for tests: proxies are a few bytes, previews a few
/// frames.
#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use bardo_domain::{ProjectFiles, RgbFrame, VideoProjectId};
    use bardo_media::ffmpeg::{
        ControlOutput, Encoders, FileTags, FrameSink, FrameSize, FrameSource, FrameStream,
        GrayDepth, GraySink, GraySource, Loudness, LoudnessTarget, MediaError, MediaInfo,
        MemoryFrames, Monitor, Output, PieceCut, RenderPlan, ThumbnailSpec, VideoEncoder,
        VideoFrame, VideoPart, VideoStream, VoiceCut, Waveform,
    };
    use bardo_media::voice::VoiceSound;
    use bardo_media::{MediaEngine, PcmStream};
    use bardo_storage::MemoryProjectFiles;

    /// One render asked for, and whether it made a file.
    #[derive(Debug, Clone)]
    pub(crate) struct RenderCall {
        pub(crate) plan: RenderPlan,
        pub(crate) output: Output,
        pub(crate) loudness: Option<LoudnessTarget>,
        pub(crate) destination: PathBuf,
        pub(crate) made: bool,
    }

    /// A loudness measurement: integrated and true peak.
    pub(crate) fn loudness(integrated: f32, true_peak: f32) -> Loudness {
        Loudness {
            integrated,
            true_peak,
            range: 4.0,
            threshold: integrated - 10.0,
            target_offset: 0.0,
        }
    }

    /// One preview asked for.
    #[derive(Debug, Clone)]
    pub(crate) struct PreviewCall {
        pub(crate) plan: RenderPlan,
        pub(crate) from: Duration,
        pub(crate) size: FrameSize,
    }

    /// A video join (#645): the stretches, the size and the rate.
    pub(crate) type Join = (Vec<VideoPart>, (u32, u32), u32);

    /// Writes every proxy into `files` (memory paths name the project and
    /// file), fails sources named in `failing`, and holds proxy building
    /// while `hold` is set. Previews are three frames from the playhead.
    #[derive(Default)]
    pub(crate) struct FakeMedia {
        files: Option<Arc<MemoryProjectFiles>>,
        pub(crate) failing: Mutex<Vec<String>>,
        pub(crate) hold: AtomicBool,
        pub(crate) not_found: AtomicBool,
        pub(crate) built: Mutex<Vec<PathBuf>>,
        pub(crate) previews: Mutex<Vec<PreviewCall>>,
        /// Previews end without a picture, as ffmpeg does on a broken file.
        pub(crate) blank: AtomicBool,
        /// What probing a file finds, by the file's contents (it is the
        /// copy in the project folder that gets probed); other files are
        /// not media.
        pub(crate) probes: Mutex<HashMap<String, MediaInfo>>,
        /// The encoders that work; OpenH264 and Kvazaar unless set.
        pub(crate) encoders: Mutex<Option<Encoders>>,
        /// Encoders whose renders fail.
        pub(crate) broken_encoders: Mutex<Vec<VideoEncoder>>,
        /// What measuring the mix finds; -20 LUFS, -8 dBTP unless set.
        pub(crate) mix: Mutex<Option<Loudness>>,
        /// Holds renders (they wait to be cancelled) while set.
        pub(crate) render_hold: AtomicBool,
        pub(crate) renders: Mutex<Vec<RenderCall>>,
        /// The thumbnails composed, with where they went.
        pub(crate) thumbnails: Mutex<Vec<(ThumbnailSpec, PathBuf)>>,
        /// The end cards' text drawn (#281), with the layout it went in.
        pub(crate) cards: Mutex<Vec<(bardo_domain::CardText, bardo_domain::CardLayout)>>,
        /// The limits pictures were fitted within.
        pub(crate) fitted: Mutex<Vec<u64>>,
        /// What extracting a recording's sound writes; it fails without.
        pub(crate) sound: Mutex<Option<Vec<u8>>>,
        /// The recordings whose sound was extracted.
        pub(crate) extracted: Mutex<Vec<PathBuf>>,
        /// The speech encoded into MP3 (#575): one second of tone each.
        pub(crate) encoded: Mutex<Vec<PathBuf>>,
        /// The stretches decoded for the take analysis: from, length and
        /// frame rate.
        pub(crate) decoded: Mutex<Vec<(Duration, Duration, u32)>>,
        /// The size each gray file was written at, which probing it reads.
        gray_sizes: Mutex<HashMap<PathBuf, (u32, u32)>>,
        /// The stretches decoded for control videos.
        pub(crate) control_decoded: Mutex<Vec<Decoded>>,
        /// The control videos made, in order.
        pub(crate) controls: Arc<Mutex<Vec<ControlCall>>>,
        /// Holds control videos (they wait to be cancelled) while set.
        pub(crate) control_hold: Arc<AtomicBool>,
        /// The set pictures read.
        pub(crate) covered: Mutex<Vec<PathBuf>>,
        /// The frames taken as pictures: from what, when and within what.
        pub(crate) frames: Mutex<Vec<(PathBuf, Duration, u64)>>,
        /// The ends of bridges taken: from what, when (none for a still)
        /// and at what size.
        pub(crate) bridge_frames: Mutex<Vec<BridgeFrame>>,
        /// The tags of a source video (#705), by where the file is.
        pub(crate) tags: Mutex<HashMap<PathBuf, FileTags>>,
        /// What probing a reference video finds, by where the file is.
        pub(crate) reference_videos: Mutex<HashMap<PathBuf, MediaInfo>>,
        /// The analysis copies made: of what, from when, how long, where.
        pub(crate) analysis_copies: Mutex<Vec<AnalysisCopy>>,
        /// Where an analysis copy, or a highlight's piece (#710), says the
        /// shot changes.
        pub(crate) shot_changes: Mutex<Vec<Duration>>,
        /// The stretches of source videos (#706) whose sound was written,
        /// and whose shots were looked for.
        pub(crate) sound_parts: Mutex<Vec<(Duration, Duration)>>,
        pub(crate) shot_looks: Mutex<Vec<(Duration, Duration)>>,
        /// Holds analysis copies (they wait to be cancelled) while set.
        pub(crate) copy_hold: AtomicBool,
        /// How loud an excerpt measures; no sound unless set.
        pub(crate) excerpt_loudness: Mutex<Option<f32>>,
        /// The downloaded files read, with the demuxer forced on each.
        pub(crate) demuxers: Mutex<Vec<(PathBuf, String)>>,
        /// The boards' stills taken (#389): from what, when and how high.
        pub(crate) board_stills: Mutex<Vec<(PathBuf, Duration, u32)>>,
        /// The composed clips made (#503), in order.
        pub(crate) composed: Arc<Mutex<Vec<ComposedCall>>>,
        /// The filmed clips written (#741), in order.
        pub(crate) filmed: Arc<Mutex<Vec<FilmedCall>>>,
        /// Holds composed clips (they wait to be cancelled) while set.
        pub(crate) composed_hold: Arc<AtomicBool>,
        /// The videos joined (#645): the stretches, the size and the rate.
        pub(crate) joins: Mutex<Vec<Join>>,
        /// The motion guides encoded (#622); held by `composed_hold` too.
        pub(crate) guides: Arc<Mutex<Vec<GuideCall>>>,
        /// Composed clips fail to start while set.
        pub(crate) composed_failing: AtomicBool,
        /// How long before the moment asked for a piece (#708) starts.
        pub(crate) keyframe_before: Mutex<Duration>,
        /// Where the source of a piece really ends, when before it says.
        pub(crate) source_ends: Mutex<Option<Duration>>,
        /// How long the sound of each piece is, by where it was written.
        pub(crate) piece_sounds: Mutex<HashMap<PathBuf, Duration>>,
        /// A highlight's voice is not written while set.
        pub(crate) voices_failing: AtomicBool,
    }

    /// The voice the fake finds in a piece: the first 0.8 s of each second,
    /// so that where a word is can be told from its samples.
    pub(crate) fn filmed_voice(length: Duration) -> VoiceSound {
        let rate = bardo_media::voice::VOICE_RATE as usize;
        VoiceSound {
            channels: 1,
            samples: (0..bardo_media::voice::sample_at(length) as usize)
                .map(|at| if at % rate < rate * 4 / 5 { 1_000 } else { 0 })
                .collect(),
        }
    }

    /// The sound of a WAV file of Bardo's.
    pub(crate) fn sound_of(wav: &[u8]) -> VoiceSound {
        VoiceSound {
            channels: usize::from(wav[22]),
            samples: wav[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|sample| i16::from_le_bytes(*sample))
                .collect(),
        }
    }

    /// A composed clip made: where, at what size, with what encoder, how
    /// many frames and the last one.
    #[derive(Debug, Clone)]
    pub(crate) struct ComposedCall {
        pub(crate) destination: PathBuf,
        pub(crate) size: (u32, u32),
        pub(crate) encoder: VideoEncoder,
        pub(crate) frames: usize,
        pub(crate) last: Vec<u8>,
    }

    struct FakeComposed {
        call: ComposedCall,
        hold: Arc<AtomicBool>,
        calls: Arc<Mutex<Vec<ComposedCall>>>,
    }

    impl FrameSink for FakeComposed {
        fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
            let (width, height) = self.call.size;
            assert_eq!(frame.len(), width as usize * height as usize * 4);
            while self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.call.frames += 1;
            self.call.last.clear();
            self.call.last.extend_from_slice(frame);
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            self.calls.lock().unwrap().push(self.call);
            Ok(())
        }
    }

    /// The frames Blender drew (#735), written nowhere.
    struct FakePlate;

    impl FrameSink for FakePlate {
        fn write(&mut self, _: &[u8]) -> Result<(), MediaError> {
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            Ok(())
        }
    }

    /// One filmed clip written (#741).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct FilmedCall {
        pub(crate) destination: PathBuf,
        pub(crate) encoder: VideoEncoder,
        pub(crate) frames: usize,
    }

    struct FakeFilmedClip {
        call: FilmedCall,
        calls: Arc<Mutex<Vec<FilmedCall>>>,
    }

    impl FrameSink for FakeFilmedClip {
        fn write(&mut self, _: &[u8]) -> Result<(), MediaError> {
            self.call.frames += 1;
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            self.calls.lock().unwrap().push(self.call);
            Ok(())
        }
    }

    /// One motion guide encoded.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct GuideCall {
        pub(crate) destination: PathBuf,
        pub(crate) size: (u32, u32),
        pub(crate) fps: u32,
        pub(crate) encoder: VideoEncoder,
        pub(crate) frames: u32,
    }

    struct FakeGuide {
        call: GuideCall,
        hold: Arc<AtomicBool>,
        calls: Arc<Mutex<Vec<GuideCall>>>,
        files: Option<Arc<MemoryProjectFiles>>,
    }

    impl FrameSink for FakeGuide {
        fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
            let (width, height) = self.call.size;
            assert_eq!(frame.len(), width as usize * height as usize * 3);
            while self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.call.frames += 1;
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            if let Some(files) = &self.files {
                let mut parts = self.call.destination.iter().rev();
                let name = parts.next().unwrap().to_string_lossy().into_owned();
                let project: VideoProjectId =
                    uuid::Uuid::parse_str(&parts.next().unwrap().to_string_lossy())
                        .unwrap()
                        .into();
                files.write(project, &name, b"guide").unwrap();
            }
            self.calls.lock().unwrap().push(self.call);
            Ok(())
        }
    }

    /// The bytes of a board still the fake takes at `at`: a JPEG header
    /// and a mark no other picture holds.
    /// A real JPEG of 1280 × 720: what reads a frame may decode it.
    fn frame_bytes() -> &'static [u8] {
        static FRAME: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        FRAME.get_or_init(|| {
            let mut png = std::io::Cursor::new(Vec::new());
            image::GrayImage::new(1280, 720)
                .write_to(&mut png, image::ImageFormat::Png)
                .expect("a picture is written to memory");
            bardo_media::bounded_jpeg(png.get_ref(), 1280).expect("a PNG reads")
        })
    }

    pub(crate) fn board_still_bytes(at: Duration) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
        jpeg.extend(360u16.to_be_bytes());
        jpeg.extend(640u16.to_be_bytes());
        jpeg.extend(format!("board still at {} ms", at.as_millis()).into_bytes());
        jpeg
    }

    /// An analysis copy made: of what, from when, how long and where.
    pub(crate) type AnalysisCopy = (PathBuf, Duration, Duration, PathBuf);

    /// One end of a bridge taken: from what, when and at what size.
    pub(crate) type BridgeFrame = (PathBuf, Option<Duration>, Option<(u32, u32)>);

    /// A stretch decoded for a control video: from, length, frame rate and
    /// size.
    pub(crate) type Decoded = (Duration, Duration, u32, (u32, u32));

    /// One control video made.
    #[derive(Debug, Clone)]
    pub(crate) struct ControlCall {
        pub(crate) destination: PathBuf,
        pub(crate) output: ControlOutput,
        pub(crate) voice: VoiceCut,
        /// Cut from this recording (Recording mode), else drawn.
        pub(crate) recording: Option<PathBuf>,
        pub(crate) frames: u32,
        /// The last frame written, RGBA.
        pub(crate) last: Vec<u8>,
    }

    impl FakeMedia {
        pub(crate) fn writing_to(files: Arc<MemoryProjectFiles>) -> Self {
            Self {
                files: Some(files),
                ..Self::default()
            }
        }

        pub(crate) fn previews(&self) -> Vec<PreviewCall> {
            self.previews.lock().unwrap().clone()
        }

        pub(crate) fn renders(&self) -> Vec<RenderCall> {
            self.renders.lock().unwrap().clone()
        }

        fn check(&self, source: &Path) -> Result<(), MediaError> {
            if self.not_found.load(Ordering::SeqCst) {
                return Err(MediaError::NotFound { tried: Vec::new() });
            }
            let name = source.file_name().unwrap().to_string_lossy().into_owned();
            if self.failing.lock().unwrap().contains(&name) {
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: format!("{name}: Invalid data found when processing input"),
                });
            }
            Ok(())
        }

        /// Fails an encoder set broken, as a hardware one on an old driver.
        fn broken(&self, encoder: VideoEncoder) -> Result<(), MediaError> {
            if self.broken_encoders.lock().unwrap().contains(&encoder) {
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: "OpenEncodeSessionEx failed: unsupported device".into(),
                });
            }
            Ok(())
        }

        fn write(&self, destination: &Path) {
            self.write_bytes(destination, b"proxy");
        }

        fn write_bytes(&self, destination: &Path, bytes: &[u8]) {
            self.built.lock().unwrap().push(destination.to_owned());
            let Some(files) = &self.files else {
                // The test keeps its projects on the disk.
                if destination.parent().is_some_and(Path::is_dir) {
                    std::fs::write(destination, bytes).unwrap();
                }
                return;
            };
            let mut parts = destination.iter().rev();
            let name = parts.next().unwrap().to_string_lossy().into_owned();
            let project: VideoProjectId =
                uuid::Uuid::parse_str(&parts.next().unwrap().to_string_lossy())
                    .unwrap()
                    .into();
            files.write(project, &name, bytes).unwrap();
        }
    }

    impl MediaEngine for FakeMedia {
        fn probe_downloaded(&self, path: &Path, demuxer: &str) -> Result<MediaInfo, MediaError> {
            self.demuxers
                .lock()
                .unwrap()
                .push((path.to_path_buf(), demuxer.to_owned()));
            self.probe(path)
        }

        fn cut_piece(
            &self,
            source: &Path,
            (start, length): (Duration, Duration),
            _encoder: VideoEncoder,
            picture: &Path,
            sound: &Path,
            monitor: &dyn Monitor,
        ) -> Result<PieceCut, MediaError> {
            self.check(source)?;
            self.write(picture);
            self.write(sound);
            if monitor.should_stop() {
                return Err(MediaError::Cancelled);
            }
            // A copy starts at the keyframe before the moment asked for.
            let early = (*self.keyframe_before.lock().unwrap()).min(start);
            let end = (*self.source_ends.lock().unwrap())
                .map_or(start + length, |end| end.min(start + length));
            if end <= start {
                return Err(MediaError::PastEnd);
            }
            let length = end.saturating_sub(start - early);
            let sounds = &mut self.piece_sounds.lock().unwrap();
            sounds.insert(sound.to_owned(), length);
            Ok(PieceCut {
                start: start - early,
                length,
                copied: true,
            })
        }

        fn read_voice(&self, path: &Path) -> Result<VoiceSound, MediaError> {
            self.check(path)?;
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let project = path.parent().and_then(Path::file_name).unwrap();
            let project = uuid::Uuid::parse_str(&project.to_string_lossy()).unwrap();
            let files = self.files.as_ref().expect("the files of the videos");
            let contents = files
                .read(VideoProjectId::from(project), &name)
                .map_err(|error| MediaError::Io(std::io::Error::other(error.to_string())))?;
            Ok(if contents.starts_with(b"RIFF") {
                sound_of(&contents)
            } else if let Some(length) = self.piece_sounds.lock().unwrap().get(path) {
                filmed_voice(*length)
            } else {
                let frames = bardo_media::mp3::frames(&contents).expect("an MP3 or a WAV");
                filmed_voice(frames.duration())
            })
        }

        fn write_voice(&self, sound: &VoiceSound, destination: &Path) -> Result<(), MediaError> {
            if self.voices_failing.load(Ordering::SeqCst) {
                return Err(MediaError::Io(std::io::Error::other("the disk is full")));
            }
            self.write_bytes(destination, &sound.wav());
            Ok(())
        }

        fn probe_tagged(&self, path: &Path) -> Result<(MediaInfo, FileTags), MediaError> {
            let tags = self.tags.lock().unwrap().get(path).cloned();
            Ok((self.probe(path)?, tags.unwrap_or_default()))
        }

        fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
            if self.not_found.load(Ordering::SeqCst) {
                return Err(MediaError::NotFound { tried: Vec::new() });
            }
            if let Some(info) = self.reference_videos.lock().unwrap().get(path) {
                return Ok(info.clone());
            }
            if let Some(&(width, height)) = self.gray_sizes.lock().unwrap().get(path) {
                return Ok(MediaInfo {
                    duration: Duration::from_secs(1),
                    video: Some(VideoStream {
                        codec: "ffv1".into(),
                        width,
                        height,
                        frame_rate: (30_000, 1001),
                    }),
                    audio: None,
                });
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let contents =
                match &self.files {
                    Some(files) => {
                        let project = path.parent().and_then(Path::file_name).unwrap();
                        match uuid::Uuid::parse_str(&project.to_string_lossy()) {
                            Ok(project) => files
                                .read(VideoProjectId::from(project), &name)
                                .map_err(|error| {
                                    MediaError::Io(std::io::Error::other(error.to_string()))
                                })?,
                            // A file outside the projects: what is on disk, if
                            // anything.
                            Err(_) => std::fs::read(path).unwrap_or_default(),
                        }
                    }
                    None => std::fs::read(path)?,
                };
            self.probes
                .lock()
                .unwrap()
                .get(String::from_utf8_lossy(&contents).as_ref())
                .cloned()
                .ok_or_else(|| MediaError::Failed {
                    program: "ffprobe".into(),
                    status: "exit status: 1".into(),
                    log: format!("{name}: Invalid data found when processing input"),
                })
        }

        fn build_proxy(
            &self,
            source: &Path,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            while self.hold.load(Ordering::SeqCst) {
                if monitor.should_stop() {
                    return Err(MediaError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            self.check(source)?;
            monitor.progress(1.0);
            self.write(destination);
            Ok(())
        }

        fn build_still_proxy(&self, source: &Path, destination: &Path) -> Result<(), MediaError> {
            while self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            self.check(source)?;
            self.write(destination);
            Ok(())
        }

        fn speech_levels(&self, path: &Path, per_second: u32) -> Result<Vec<f32>, MediaError> {
            self.check(path)?;
            Ok(vec![0.8; per_second as usize * 120])
        }

        fn waveform(&self, path: &Path, peaks_per_second: u32) -> Result<Waveform, MediaError> {
            self.check(path)?;
            Ok(Waveform {
                peaks_per_second,
                peaks: vec![0.25, 0.5, 1.0],
            })
        }

        fn preview(
            &self,
            plan: &RenderPlan,
            from: Duration,
            size: FrameSize,
            _fps: (u32, u32),
        ) -> Result<FrameStream, MediaError> {
            if self.not_found.load(Ordering::SeqCst) {
                return Err(MediaError::NotFound { tried: Vec::new() });
            }
            self.previews.lock().unwrap().push(PreviewCall {
                plan: plan.clone(),
                from,
                size,
            });
            let count = if self.blank.load(Ordering::SeqCst) {
                0
            } else {
                3
            };
            let frames = (0..count)
                .map(|n| VideoFrame {
                    size,
                    at: from + bardo_domain::frame_time(n),
                    bgra: Vec::new(),
                })
                .collect();
            Ok(FrameStream::from_frames(frames))
        }

        fn preview_audio(
            &self,
            _plan: &RenderPlan,
            _from: Duration,
        ) -> Result<PcmStream, MediaError> {
            Ok(PcmStream::from_samples(2, 48_000, vec![0.0; 96]))
        }

        fn encoders(&self) -> Result<Encoders, MediaError> {
            if self.not_found.load(Ordering::SeqCst) {
                return Err(MediaError::NotFound { tried: Vec::new() });
            }
            Ok(self.encoders.lock().unwrap().clone().unwrap_or(Encoders {
                working: vec![VideoEncoder::OpenH264, VideoEncoder::Kvazaar],
            }))
        }

        fn measure_mix(
            &self,
            _plan: &RenderPlan,
            _monitor: &dyn Monitor,
        ) -> Result<Loudness, MediaError> {
            if self.not_found.load(Ordering::SeqCst) {
                return Err(MediaError::NotFound { tried: Vec::new() });
            }
            Ok(self
                .mix
                .lock()
                .unwrap()
                .unwrap_or_else(|| loudness(-20.0, -8.0)))
        }

        fn render(
            &self,
            plan: &RenderPlan,
            output: &Output,
            loudness: Option<LoudnessTarget>,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            let mut call = RenderCall {
                plan: plan.clone(),
                output: *output,
                loudness,
                destination: destination.to_owned(),
                made: false,
            };
            while self.render_hold.load(Ordering::SeqCst) {
                if monitor.should_stop() {
                    self.renders.lock().unwrap().push(call);
                    return Err(MediaError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            if self
                .broken_encoders
                .lock()
                .unwrap()
                .contains(&output.encoder)
            {
                self.renders.lock().unwrap().push(call);
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: "OpenEncodeSessionEx failed: unsupported device".into(),
                });
            }
            monitor.progress(1.0);
            self.write(destination);
            call.made = true;
            self.renders.lock().unwrap().push(call);
            Ok(())
        }

        fn measure_loudness(
            &self,
            path: &Path,
            _monitor: &dyn Monitor,
        ) -> Result<Loudness, MediaError> {
            self.check(path)?;
            Ok(loudness(-14.2, -1.6))
        }

        fn compose_thumbnail(
            &self,
            spec: &ThumbnailSpec,
            destination: &Path,
        ) -> Result<(), MediaError> {
            self.check(&spec.background)?;
            self.thumbnails
                .lock()
                .unwrap()
                .push((spec.clone(), destination.to_owned()));
            // Composed into a scratch file on disk, as ffmpeg does.
            std::fs::write(destination, b"jpeg")?;
            Ok(())
        }

        fn draw_card_text(
            &self,
            picture: &Path,
            layout: &bardo_domain::CardLayout,
            text: &bardo_domain::CardText,
            destination: &Path,
        ) -> Result<(), MediaError> {
            self.check(picture)?;
            self.cards.lock().unwrap().push((text.clone(), *layout));
            // The picture as it was: what the text covers is ffmpeg's.
            std::fs::copy(picture, destination)?;
            Ok(())
        }

        fn fit_picture(
            &self,
            source: &Path,
            destination: &Path,
            max_bytes: u64,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            let (width, height) = bardo_domain::image_dimensions(&std::fs::read(source)?)
                .ok_or_else(|| MediaError::Io(std::io::Error::other("not a picture")))?;
            self.fitted.lock().unwrap().push(max_bytes);
            // A baseline JPEG header of the same size, as ffmpeg keeps it.
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
            jpeg.extend((height as u16).to_be_bytes());
            jpeg.extend((width as u16).to_be_bytes());
            std::fs::write(destination, jpeg)?;
            Ok(())
        }

        fn small_png(
            &self,
            source: &Path,
            _side: u32,
            destination: &Path,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            let picture = std::fs::read(source)?;
            bardo_domain::image_dimensions(&picture)
                .ok_or_else(|| MediaError::Io(std::io::Error::other("not a picture")))?;
            Ok(std::fs::write(destination, picture)?)
        }

        fn frame_picture(
            &self,
            source: &Path,
            at: Duration,
            destination: &Path,
            max_bytes: u64,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            self.frames
                .lock()
                .unwrap()
                .push((source.to_path_buf(), at, max_bytes));
            std::fs::write(destination, frame_bytes())?;
            Ok(())
        }

        fn board_still(
            &self,
            source: &Path,
            at: Duration,
            lines: u32,
            destination: &Path,
            _max_bytes: u64,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            self.board_stills
                .lock()
                .unwrap()
                .push((source.to_path_buf(), at, lines));
            std::fs::write(destination, board_still_bytes(at))?;
            Ok(())
        }

        fn join_video(
            &self,
            parts: &[VideoPart],
            size: (u32, u32),
            fps: u32,
            encoder: VideoEncoder,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            for part in parts {
                self.check(&part.path)?;
            }
            self.broken(encoder)?;
            if monitor.should_stop() {
                return Err(MediaError::Cancelled);
            }
            self.joins.lock().unwrap().push((parts.to_vec(), size, fps));
            std::fs::write(destination, format!("joined {}", parts.len()))?;
            Ok(())
        }

        fn bridge_frame(
            &self,
            source: &Path,
            at: Option<Duration>,
            size: Option<(u32, u32)>,
            destination: &Path,
            _max_bytes: u64,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            self.bridge_frames
                .lock()
                .unwrap()
                .push((source.to_path_buf(), at, size));
            // A baseline JPEG header: a 1280 × 720 frame, or the size
            // asked for.
            let (width, height) = size.unwrap_or((1280, 720));
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08];
            jpeg.extend((height as u16).to_be_bytes());
            jpeg.extend((width as u16).to_be_bytes());
            std::fs::write(destination, jpeg)?;
            Ok(())
        }

        fn encode_speech(&self, source: &Path, destination: &Path) -> Result<(), MediaError> {
            self.check(source)?;
            self.encoded.lock().unwrap().push(source.to_owned());
            std::fs::write(destination, crate::testing::PART_AUDIO)?;
            Ok(())
        }

        fn extract_sound(
            &self,
            source: &Path,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            if monitor.should_stop() {
                return Err(MediaError::Cancelled);
            }
            let sound = self
                .sound
                .lock()
                .unwrap()
                .clone()
                .ok_or_else(|| MediaError::Parse("the file has no audio stream".into()))?;
            self.extracted.lock().unwrap().push(source.to_owned());
            std::fs::write(destination, sound)?;
            Ok(())
        }

        /// Tiny black frames, as many as the stretch holds.
        fn rgb_frames(
            &self,
            path: &Path,
            from: Duration,
            length: Duration,
            fps_milli: u32,
            _size: (u32, u32),
        ) -> Result<Box<dyn FrameSource>, MediaError> {
            self.check(path)?;
            self.decoded.lock().unwrap().push((from, length, fps_milli));
            let count = bardo_domain::take_frames(length, fps_milli);
            Ok(Box::new(MemoryFrames(
                (0..count).map(|_| RgbFrame::black(16, 9)).collect(),
            )))
        }

        /// Writes the raw frames, once finished.
        fn gray_writer(
            &self,
            destination: &Path,
            size: (u32, u32),
            _fps_milli: u32,
            _depth: GrayDepth,
        ) -> Result<Box<dyn GraySink>, MediaError> {
            self.gray_sizes
                .lock()
                .unwrap()
                .insert(destination.to_owned(), size);
            Ok(Box::new(RawGray {
                destination: destination.to_owned(),
                bytes: Vec::new(),
            }))
        }

        fn gray_frames(
            &self,
            path: &Path,
            (width, height): (u32, u32),
            depth: GrayDepth,
        ) -> Result<Box<dyn GraySource>, MediaError> {
            let bytes = std::fs::read(path)?;
            let frame = width as usize
                * height as usize
                * match depth {
                    GrayDepth::Eight => 1,
                    GrayDepth::Sixteen => 2,
                };
            Ok(Box::new(RawGrayFrames(
                bytes.chunks(frame).map(<[u8]>::to_vec).collect(),
            )))
        }

        /// Black frames of `size`, as many as the stretch holds.
        fn video_frames(
            &self,
            path: &Path,
            from: Duration,
            length: Duration,
            fps_milli: u32,
            size: (u32, u32),
        ) -> Result<Box<dyn FrameSource>, MediaError> {
            self.check(path)?;
            self.control_decoded
                .lock()
                .unwrap()
                .push((from, length, fps_milli, size));
            let count = bardo_domain::take_frames(length, fps_milli);
            Ok(Box::new(MemoryFrames(
                (0..count)
                    .map(|_| RgbFrame::black(size.0, size.1))
                    .collect(),
            )))
        }

        /// Counts the frames and records the clip once finished.
        fn control_writer(
            &self,
            destination: &Path,
            output: &ControlOutput,
            voice: &VoiceCut,
        ) -> Result<Box<dyn FrameSink>, MediaError> {
            self.check(&voice.path)?;
            self.broken(output.encoder)?;
            Ok(Box::new(FakeControl {
                call: ControlCall {
                    destination: destination.to_owned(),
                    output: *output,
                    voice: voice.clone(),
                    recording: None,
                    frames: 0,
                    last: Vec::new(),
                },
                hold: Arc::clone(&self.control_hold),
                calls: Arc::clone(&self.controls),
            }))
        }

        /// Counts a motion guide's RGB frames; writes its file once
        /// finished.
        fn plate_writer(
            &self,
            _: &Path,
            _: (u32, u32),
            _: bardo_media::ffmpeg::VideoEncoder,
        ) -> Result<Box<dyn bardo_media::ffmpeg::FrameSink>, MediaError> {
            Ok(Box::new(FakePlate))
        }

        fn guide_writer(
            &self,
            destination: &Path,
            size: (u32, u32),
            fps: u32,
            encoder: VideoEncoder,
        ) -> Result<Box<dyn FrameSink>, MediaError> {
            if self.composed_failing.load(Ordering::SeqCst) {
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: "the encoder refused".into(),
                });
            }
            Ok(Box::new(FakeGuide {
                call: GuideCall {
                    destination: destination.to_owned(),
                    size,
                    fps,
                    encoder,
                    frames: 0,
                },
                hold: Arc::clone(&self.composed_hold),
                calls: Arc::clone(&self.guides),
                files: self.files.clone(),
            }))
        }

        /// Writes a filmed clip's file once finished.
        fn filmed_writer(
            &self,
            destination: &Path,
            encoder: VideoEncoder,
        ) -> Result<Box<dyn FrameSink>, MediaError> {
            if self.composed_failing.load(Ordering::SeqCst) {
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: "the encoder refused".into(),
                });
            }
            Ok(Box::new(FakeFilmedClip {
                call: FilmedCall {
                    destination: destination.to_owned(),
                    encoder,
                    frames: 0,
                },
                calls: Arc::clone(&self.filmed),
            }))
        }

        /// Counts the frames and records the clip once finished.
        fn composed_writer(
            &self,
            destination: &Path,
            size: (u32, u32),
            encoder: VideoEncoder,
        ) -> Result<Box<dyn FrameSink>, MediaError> {
            if self.composed_failing.load(Ordering::SeqCst) {
                return Err(MediaError::Failed {
                    program: "ffmpeg".into(),
                    status: "exit status: 1".into(),
                    log: "the encoder refused".into(),
                });
            }
            Ok(Box::new(FakeComposed {
                call: ComposedCall {
                    destination: destination.to_owned(),
                    size,
                    encoder,
                    frames: 0,
                    last: Vec::new(),
                },
                hold: Arc::clone(&self.composed_hold),
                calls: Arc::clone(&self.composed),
            }))
        }

        fn cut_recording(
            &self,
            source: &Path,
            output: &ControlOutput,
            voice: &VoiceCut,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            self.check(&voice.path)?;
            self.broken(output.encoder)?;
            while self.control_hold.load(Ordering::SeqCst) {
                if monitor.should_stop() {
                    return Err(MediaError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            monitor.progress(1.0);
            let frames = bardo_domain::take_frames(voice.length, output.fps_milli);
            std::fs::write(destination, format!("control {frames}"))?;
            self.controls.lock().unwrap().push(ControlCall {
                destination: destination.to_owned(),
                output: *output,
                voice: voice.clone(),
                recording: Some(source.to_owned()),
                frames,
                last: Vec::new(),
            });
            Ok(())
        }

        /// A mid-gray picture of `size`, from any file that is there.
        fn cover_picture(&self, path: &Path, size: (u32, u32)) -> Result<RgbFrame, MediaError> {
            self.check(path)?;
            std::fs::metadata(path)?;
            self.covered.lock().unwrap().push(path.to_owned());
            Ok(RgbFrame {
                width: size.0,
                height: size.1,
                rgb: vec![128; size.0 as usize * size.1 as usize * 3],
            })
        }

        /// A small mid-gray still, whatever the file.
        fn whole_still(&self, path: &Path) -> Result<RgbFrame, MediaError> {
            self.check(path)?;
            Ok(RgbFrame {
                width: 90,
                height: 160,
                rgb: vec![128; 90 * 160 * 3],
            })
        }

        /// Writes a small file where the copy goes, once nothing holds
        /// it, and says the shots change where `shot_changes` says.
        fn analysis_copy(
            &self,
            source: &Path,
            start: Duration,
            length: Duration,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<Vec<Duration>, MediaError> {
            self.check(source)?;
            // As ffmpeg: the copy is there while it is written.
            std::fs::write(destination, b"analysis copy")?;
            self.analysis_copies.lock().unwrap().push((
                source.to_owned(),
                start,
                length,
                destination.to_owned(),
            ));
            while self.copy_hold.load(Ordering::SeqCst) {
                if monitor.should_stop() {
                    let _ = std::fs::remove_file(destination);
                    return Err(MediaError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            monitor.progress(1.0);
            Ok(self.shot_changes.lock().unwrap().clone())
        }

        /// Writes which stretch it is of, in milliseconds.
        fn sound_part(
            &self,
            source: &Path,
            start: Duration,
            length: Duration,
            destination: &Path,
            monitor: &dyn Monitor,
        ) -> Result<(), MediaError> {
            self.check(source)?;
            self.sound_parts.lock().unwrap().push((start, length));
            monitor.progress(1.0);
            Ok(std::fs::write(
                destination,
                format!("{} {}", start.as_millis(), (start + length).as_millis()),
            )?)
        }

        /// The pause is ten seconds before the mark.
        fn pause_before(
            &self,
            source: &Path,
            mark: Duration,
            _window: Duration,
        ) -> Result<Duration, MediaError> {
            self.check(source)?;
            Ok(mark - Duration::from_secs(10))
        }

        /// A shot changes every minute.
        fn shot_changes(
            &self,
            source: &Path,
            start: Duration,
            length: Duration,
            _notes: &Path,
            monitor: &dyn Monitor,
        ) -> Result<Vec<Duration>, MediaError> {
            self.check(source)?;
            self.shot_looks.lock().unwrap().push((start, length));
            while self.copy_hold.load(Ordering::SeqCst) {
                if monitor.should_stop() {
                    return Err(MediaError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            // A piece's are told by the test; a source's come every minute.
            if source
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("piece-"))
            {
                return Ok(self.shot_changes.lock().unwrap().clone());
            }
            Ok((1..)
                .map(|minute| Duration::from_secs(60 * minute))
                .skip_while(|at| *at < start)
                .take_while(|at| *at < start + length)
                .collect())
        }

        fn excerpt_loudness(
            &self,
            source: &Path,
            _start: Duration,
            _length: Duration,
            _monitor: &dyn Monitor,
        ) -> Result<Option<Loudness>, MediaError> {
            self.check(source)?;
            Ok(self
                .excerpt_loudness
                .lock()
                .unwrap()
                .map(|integrated| Loudness {
                    integrated,
                    true_peak: -3.0,
                    range: 6.0,
                    threshold: integrated - 10.0,
                    target_offset: 0.0,
                }))
        }
    }

    /// A control video being written: its frames are counted.
    struct FakeControl {
        call: ControlCall,
        hold: Arc<AtomicBool>,
        calls: Arc<Mutex<Vec<ControlCall>>>,
    }

    impl FrameSink for FakeControl {
        fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
            let (width, height) = self.call.output.size;
            assert_eq!(frame.len(), width as usize * height as usize * 4);
            while self.hold.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            self.call.frames += 1;
            self.call.last.clear();
            self.call.last.extend_from_slice(frame);
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            std::fs::write(
                &self.call.destination,
                format!("control {}", self.call.frames),
            )?;
            self.calls.lock().unwrap().push(self.call);
            Ok(())
        }
    }

    /// A gray file as raw frames one after another.
    struct RawGray {
        destination: PathBuf,
        bytes: Vec<u8>,
    }

    impl GraySink for RawGray {
        fn write(&mut self, frame: &[u8]) -> Result<(), MediaError> {
            self.bytes.extend_from_slice(frame);
            Ok(())
        }

        fn finish(self: Box<Self>) -> Result<(), MediaError> {
            std::fs::write(&self.destination, &self.bytes)?;
            Ok(())
        }
    }

    struct RawGrayFrames(std::collections::VecDeque<Vec<u8>>);

    impl GraySource for RawGrayFrames {
        fn next_frame(&mut self) -> Result<Option<Vec<u8>>, MediaError> {
            Ok(self.0.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::SystemTime;

    use bardo_domain::JobState;
    use bardo_media::ffmpeg::ClipSource;

    use super::*;
    use crate::BudgetConsent;
    use crate::scenes::tests::{Harness, done, project, wait_done};

    const PATIENCE: Duration = Duration::from_secs(10);

    /// Refreshes until the proxies job is over.
    fn settle(app: &Bardo, editor: &mut Editor) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            app.refresh_editor(editor).unwrap();
            if !editor.view().is_building() {
                return;
            }
            assert!(Instant::now() < deadline, "the proxies never settled");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_drawn_project_opens_as_a_rough_cut_at_its_scene_times() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let editor = app.open_editor(project.id).unwrap();
        let view = editor.view();

        assert_eq!(view.project.id, project.id);
        assert!(view.channel_name.starts_with("Space Archives"));
        assert!(!view.is_empty());
        assert_eq!(view.clips.len(), plan.scenes().len());
        for (clip, scene) in view.clips.iter().zip(plan.scenes()) {
            assert_eq!(
                clip.at,
                frame_time(bardo_domain::nearest_frame(scene.start))
            );
            assert_eq!(
                clip.file.as_deref(),
                Some(scene.image().unwrap().file.as_str())
            );
            assert!(!clip.is_clip);
            assert_eq!(clip.text, scene.text);
        }
        assert_eq!(view.scenes.len(), plan.scenes().len());
        let narration = view.narration.as_ref().unwrap();
        assert!(!narration.words.is_empty());
        assert_eq!(
            view.duration(),
            frame_time(bardo_domain::nearest_frame(narration.duration))
        );
    }

    #[test]
    fn proxies_build_in_the_background_and_clips_show_it() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        h.media.hold.store(true, Ordering::SeqCst);

        let mut editor = app.open_editor(project.id).unwrap();

        let view = editor.view();
        assert!(
            view.clips
                .iter()
                .all(|clip| clip.media == ClipMedia::Building)
        );
        assert!(view.is_building());
        assert!(!editor.can_play());
        assert_eq!(
            view.proxies_total,
            plan.scenes().len() + 1,
            "images and the narration"
        );
        assert_eq!(view.proxies_ready, 0);
        let job = view.job.clone().unwrap();
        assert_eq!(job.kind(), JobKind::Proxies);
        assert!(matches!(editor.play(), Err(EditorError::PreviewNotReady)));
        // Opening again does not queue a second job while one runs.
        app.refresh_editor(&mut editor).unwrap();
        assert_eq!(editor.view().job.as_ref().unwrap().id(), job.id());

        h.media.hold.store(false, Ordering::SeqCst);
        settle(&app, &mut editor);

        let view = editor.view();
        assert!(view.clips.iter().all(|clip| clip.media == ClipMedia::Ready));
        assert_eq!(view.proxies_ready, view.proxies_total);
        assert_eq!(
            view.narration.as_ref().unwrap().peaks,
            Some((50, vec![0.25, 0.5, 1.0]))
        );
        assert!(editor.can_play());
        for scene in plan.scenes() {
            let image = &scene.image().unwrap().file;
            assert!(h.files.exists(project.id, &format!("proxy-{image}.jpg")));
        }
        // All there: reopening queues nothing.
        let again = app.open_editor(project.id).unwrap();
        assert_eq!(again.view().job.as_ref().unwrap().id(), job.id());
    }

    #[test]
    fn the_preview_plays_from_proxies_on_the_sound_clock() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);

        editor.play().unwrap();
        assert!(editor.is_playing());
        let call = h.media.previews().pop().unwrap();
        assert_eq!(call.from, Duration::ZERO);
        assert_eq!(call.size, FrameSize::new(960, 540));
        for (clip, item) in call.plan.video.iter().zip(&editor.view().clips) {
            let ClipSource::Still(path) = &clip.source else {
                panic!("stills play their JPEG proxy: {:?}", clip.source)
            };
            assert!(path.ends_with(format!("proxy-{}.jpg", item.file.as_ref().unwrap())));
            assert_eq!(clip.duration, item.duration);
            assert_eq!(clip.framing, ffmpeg::Framing::Fit);
        }
        let narration = &call.plan.audio[0].clips[0];
        assert!(
            narration
                .source
                .ends_with(&editor.view().narration.as_ref().unwrap().file)
        );

        let now = Instant::now();
        let first = editor.tick(now).unwrap();
        assert_eq!(first.at, Duration::ZERO);
        assert!(
            h.audio.stream.lock().unwrap().playing,
            "the sound starts with the picture"
        );
        h.audio.stream.lock().unwrap().position = frame_time(2);
        let later = editor.tick(now).unwrap();
        assert_eq!(later.at, frame_time(2), "frames passed over are dropped");
        assert_eq!(editor.playhead(), frame_time(2));

        // Something else is heard: the preview stops where it was.
        h.audio.stream.lock().unwrap().playing = false;
        assert!(editor.tick(now).is_none());
        assert!(!editor.is_playing());
        assert_eq!(editor.playhead(), frame_time(2));
        editor.play().unwrap();

        editor.pause();
        assert!(!editor.is_playing());
        assert!(!h.audio.stream.lock().unwrap().playing);
        assert_eq!(editor.playhead(), frame_time(2));
    }

    #[test]
    fn playing_waits_for_the_sound_to_buffer() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        h.audio.stream.lock().unwrap().buffered = false;

        editor.play().unwrap();
        let now = Instant::now();
        assert!(editor.tick(now).is_none());
        assert!(!h.audio.stream.lock().unwrap().playing);
        // Past the patience it plays anyway.
        assert!(editor.tick(now + AUDIO_PATIENCE * 2).is_some());
    }

    #[test]
    fn seeking_while_paused_shows_that_frame_and_while_playing_restarts_there() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);

        editor.seek(frame_time(10) + Duration::from_millis(5));
        assert_eq!(editor.playhead(), frame_time(10));
        assert!(editor.needs_ticks());
        assert_eq!(h.media.previews().last().unwrap().from, frame_time(10));
        assert_eq!(editor.tick(Instant::now()).unwrap().at, frame_time(10));
        assert!(!editor.needs_ticks(), "one picture, then the stream stops");

        editor.step(2);
        assert_eq!(editor.playhead(), frame_time(12));
        editor.step(-40);
        assert_eq!(editor.playhead(), Duration::ZERO);

        editor.play().unwrap();
        editor.seek(frame_time(20));
        assert!(editor.is_playing());
        assert_eq!(h.media.previews().last().unwrap().from, frame_time(20));
        assert_eq!(h.audio.stream.lock().unwrap().streams, 2);

        let past_end = editor.view().duration() + Duration::from_secs(5);
        editor.seek(past_end);
        assert_eq!(
            editor.playhead(),
            frame_time(frame_at(editor.view().duration()) - 1),
            "the last frame"
        );
    }

    #[test]
    fn playing_reaches_the_end_and_stops_there_then_starts_over() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        editor.play().unwrap();
        editor.tick(Instant::now());
        {
            let mut sound = h.audio.stream.lock().unwrap();
            sound.position = editor.view().duration();
            sound.ended = true;
        }
        editor.tick(Instant::now());
        assert!(!editor.is_playing());
        let last = frame_time(frame_at(editor.view().duration()) - 1);
        assert_eq!(
            editor.playhead(),
            last,
            "on the last frame, which can be shown"
        );

        editor.play().unwrap();
        assert_eq!(h.media.previews().last().unwrap().from, Duration::ZERO);
    }

    #[test]
    fn sound_that_stops_early_leaves_the_picture_playing_on_the_wall_clock() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        editor.play().unwrap();
        let start = Instant::now();
        editor.tick(start);
        h.audio.stream.lock().unwrap().ended = true;
        editor.tick(start + Duration::from_millis(100));
        assert!(editor.is_playing(), "a failed sound is not the end");
        assert_eq!(editor.error(), Some(Text::EditorNoSound));
        editor.tick(start + Duration::from_millis(300));
        assert_eq!(
            editor.playhead(),
            Duration::from_millis(200),
            "timed from the switch"
        );
    }

    #[test]
    fn a_preview_that_ends_without_a_picture_says_so_and_stops_asking() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        h.media.blank.store(true, Ordering::SeqCst);

        editor.seek(frame_time(10));
        assert!(editor.tick(Instant::now()).is_none());
        assert_eq!(editor.error(), Some(Text::EditorPreviewFailed));
        assert!(!editor.needs_ticks());

        editor.play().unwrap();
        editor.tick(Instant::now());
        assert!(!editor.is_playing());
        assert_eq!(editor.error(), Some(Text::EditorPreviewFailed));
    }

    #[test]
    fn pausing_leaves_the_playhead_on_a_frame() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        editor.play().unwrap();
        editor.tick(Instant::now());
        h.audio.stream.lock().unwrap().position = Duration::from_millis(110);
        editor.tick(Instant::now());
        editor.pause();
        assert_eq!(editor.playhead(), frame_time(3));
    }

    #[test]
    fn switching_to_9_16_previews_each_clip_through_a_centered_window() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        assert_eq!(editor.aspect(), AspectRatio::Landscape);
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Vertical))
            .unwrap();
        assert_eq!(editor.aspect(), AspectRatio::Vertical);
        let call = h.media.previews().pop().unwrap();
        assert_eq!(call.size, FrameSize::new(304, 540));
        assert!(
            call.plan
                .video
                .iter()
                .all(|clip| clip.framing == ffmpeg::Framing::Crop { x: 0.5, y: 0.5 })
        );
        // The shape is the project's: it comes back on opening, and undoes.
        assert_eq!(
            app.open_editor(project.id).unwrap().aspect(),
            AspectRatio::Vertical
        );
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(editor.aspect(), AspectRatio::Landscape);
        let call = h.media.previews().pop().unwrap();
        assert_eq!(call.size, FrameSize::new(960, 540));
    }

    #[test]
    fn a_clips_crop_moves_its_window_in_the_preview_and_undoes() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Vertical))
            .unwrap();
        let left = Framing::Crop(bardo_domain::CropPosition::new(0, 500));
        app.edit(
            &mut editor,
            EditAction::SetFraming {
                index: 1,
                framing: left,
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::SetFraming {
                index: 2,
                framing: Framing::Fit,
            },
        )
        .unwrap();
        let framings = |editor: &Editor, h: &Harness| -> Vec<ffmpeg::Framing> {
            assert_eq!(editor.view().timeline.as_ref().unwrap().video().len(), 3);
            h.media
                .previews()
                .pop()
                .unwrap()
                .plan
                .video
                .iter()
                .map(|clip| clip.framing.clone())
                .collect()
        };
        let center = ffmpeg::Framing::Crop { x: 0.5, y: 0.5 };
        assert_eq!(
            framings(&editor, &h)[..3],
            [
                center.clone(),
                ffmpeg::Framing::Crop { x: 0.0, y: 0.5 },
                ffmpeg::Framing::Fit
            ]
        );
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(
            reopened.view().timeline.as_ref().unwrap().video()[1].framing,
            left,
            "saved with the cut"
        );

        app.edit(&mut editor, EditAction::Undo).unwrap();
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(
            framings(&editor, &h)[..3],
            [center.clone(), center.clone(), center]
        );
        app.edit(&mut editor, EditAction::Redo).unwrap();
        assert_eq!(
            framings(&editor, &h)[1],
            ffmpeg::Framing::Crop { x: 0.0, y: 0.5 }
        );

        // A 16:9 cut takes every picture whole, whatever its crop.
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Landscape))
            .unwrap();
        assert!(
            framings(&editor, &h)
                .iter()
                .all(|framing| *framing == ffmpeg::Framing::Fit)
        );
    }

    #[test]
    fn the_preview_shows_the_selected_clips_window_over_its_picture_in_9_16() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.select(Some(ItemRef::video(1)));
        assert_eq!(editor.framed_clip(), None, "16:9 crops nothing");
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Vertical))
            .unwrap();
        assert_eq!(editor.framed_clip(), None, "the playhead is elsewhere");
        let at = editor.view().clips[1].at;
        editor.seek(at);
        assert_eq!(editor.framed_clip(), Some(1));
        app.edit(
            &mut editor,
            EditAction::SetFraming {
                index: 1,
                framing: Framing::Fit,
            },
        )
        .unwrap();
        assert_eq!(editor.framed_clip(), None, "a fitted clip has no window");
        editor.select(Some(ItemRef::narration(0)));
        assert_eq!(editor.framed_clip(), None);
    }

    #[test]
    fn a_cut_that_starts_over_keeps_its_frame_shape() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Vertical))
            .unwrap();
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, true, BudgetConsent::Ask)
                .unwrap(),
        );
        let editor = app.open_editor(project.id).unwrap();
        assert!(editor.cut_reset());
        assert_eq!(editor.aspect(), AspectRatio::Vertical);
    }

    #[test]
    fn transitions_play_centered_on_their_cut_and_are_kept_with_it() {
        use bardo_domain::{ChannelDetails, ChannelDraft, TransitionKind};
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        let slide = Transition::new(TransitionKind::SlideLeft, 12);
        channel.details = ChannelDetails::validate(ChannelDraft {
            transition: slide,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().transition, slide, "the channel's default");
        let cuts = |editor: &Editor| -> Vec<Duration> {
            editor.view().timeline.as_ref().unwrap().video()[1..]
                .iter()
                .map(|clip| clip.at)
                .collect()
        };
        let before = cuts(&editor);
        let length = editor.view().duration();

        // T by the second cut puts the default there and selects its clip.
        editor.seek(before[1] + Duration::from_millis(200));
        app.edit(&mut editor, EditAction::TransitionAtPlayhead)
            .unwrap();
        assert_eq!(editor.selection(), Some(ItemRef::video(2)));
        let timeline = editor.view().timeline.clone().unwrap();
        assert_eq!(timeline.video()[2].transition, Some(slide));
        assert_eq!(cuts(&editor), before, "the cuts stay where they were");
        assert_eq!(editor.view().duration(), length);
        // Played as long as set, or as the clips beside it when shorter,
        // half before the cut (rounded down) and the rest after it.
        let longest = frame_at(timeline.video()[1].duration)
            .min(frame_at(timeline.video()[2].duration))
            .min(12);
        let plan = editor.preview_plan().unwrap();
        let played = plan.video[2].transition.unwrap();
        assert_eq!(played.kind, TransitionKind::SlideLeft);
        assert_eq!(frame_at(played.before + played.after), longest);
        assert_eq!(frame_at(played.before), longest / 2);
        assert_eq!(plan.video[1].transition, None);

        // Picking another one for the first cut, then one for every cut.
        let crossfade = Transition::default();
        app.edit(
            &mut editor,
            EditAction::SetTransition {
                index: 1,
                transition: Some(crossfade),
            },
        )
        .unwrap();
        let fade = Transition::new(TransitionKind::FadeBlack, 9);
        app.edit(&mut editor, EditAction::TransitionEverywhere(Some(fade)))
            .unwrap();
        let set = |editor: &Editor| -> Vec<Option<Transition>> {
            editor.view().timeline.as_ref().unwrap().video()[1..]
                .iter()
                .map(|clip| clip.transition)
                .collect()
        };
        assert!(set(&editor).iter().all(|t| *t == Some(fade)));
        // T on a cut that has one keeps it and only selects its clip.
        editor.select(None);
        editor.seek(before[0]);
        app.edit(&mut editor, EditAction::TransitionAtPlayhead)
            .unwrap();
        assert_eq!(editor.selection(), Some(ItemRef::video(1)));
        assert!(set(&editor).iter().all(|t| *t == Some(fade)));
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(set(&reopened), set(&editor), "saved with the cut");

        // Every cut at once undoes in one step.
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(set(&editor)[..2], [Some(crossfade), Some(slide)]);
        app.edit(
            &mut editor,
            EditAction::SetTransition {
                index: 1,
                transition: None,
            },
        )
        .unwrap();
        assert_eq!(editor.preview_plan().unwrap().video[1].transition, None);
    }

    #[test]
    fn a_new_cut_takes_the_channel_s_finish_and_each_clip_plays_graded_by_it() {
        use bardo_domain::{ChannelDetails, ChannelDraft};
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        channel.details = ChannelDetails::validate(ChannelDraft {
            finish: Finish::Aged,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let finish = |editor: &Editor| editor.view().timeline.as_ref().unwrap().finish();
        assert_eq!(finish(&editor), Finish::Aged, "the channel's default");

        // A clip kept as it is is conformed only; the rest take the
        // finish, and the black after the last clip none.
        app.edit(
            &mut editor,
            EditAction::SetKeptAsIs {
                index: 0,
                kept: true,
            },
        )
        .unwrap();
        let plan = playing_plan(&h, &mut editor);
        let finishes: Vec<Finish> = plan.video.iter().map(|clip| clip.finish).collect();
        assert_eq!(finishes[0], Finish::Neutral);
        let drawn = editor.view().timeline.as_ref().unwrap().video().len();
        assert!(
            finishes[1..drawn].iter().all(|f| *f == Finish::Aged),
            "{finishes:?}"
        );
        assert!(
            finishes[drawn..].iter().all(|f| *f == Finish::None),
            "{finishes:?}"
        );

        // The video's own finish is an edit: saved and undone like any.
        app.edit(&mut editor, EditAction::SetFinish(Finish::Vivid))
            .unwrap();
        assert_eq!(finish(&app.open_editor(project.id).unwrap()), Finish::Vivid);
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(finish(&editor), Finish::Aged);
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert!(!editor.view().timeline.as_ref().unwrap().video()[0].kept_as_is);
        // A channel's later change leaves a saved cut alone.
        channel.details = ChannelDetails::validate(ChannelDraft {
            finish: Finish::Cinematic,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        assert_eq!(finish(&app.open_editor(project.id).unwrap()), Finish::Aged);
    }

    #[test]
    fn stills_move_as_the_channel_says_and_the_plan_moves_them_while_they_show() {
        use bardo_domain::{ChannelDetails, ChannelDraft, MotionKind, TransitionKind};
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        let strong = MotionDefault::new(MotionPattern::Varied, MotionStrength::Strong);
        channel.details = ChannelDetails::validate(ChannelDraft {
            motion: strong,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        assert_eq!(editor.view().motion, strong, "the channel's default");
        let motions = |editor: &Editor| -> Vec<Option<Motion>> {
            editor
                .view()
                .timeline
                .as_ref()
                .unwrap()
                .video()
                .iter()
                .map(|clip| clip.motion)
                .collect()
        };
        // The new cut varies its stills' motions.
        let set = motions(&editor);
        assert_eq!(
            set[0],
            Some(Motion::new(MotionKind::ZoomIn, MotionStrength::Strong))
        );
        assert_eq!(
            set[1],
            Some(Motion::new(MotionKind::PanRight, MotionStrength::Strong))
        );

        // A still moves for its whole time on screen: into it, through
        // it, and out of it.
        app.edit(
            &mut editor,
            EditAction::SetTransition {
                index: 2,
                transition: Some(Transition::new(TransitionKind::Crossfade, 12)),
            },
        )
        .unwrap();
        let timeline = editor.view().timeline.clone().unwrap();
        let plan = editor.preview_plan().unwrap();
        let out = plan.video[2].transition.unwrap();
        let moving = plan.video[1].motion.unwrap();
        assert_eq!(moving.length, timeline.video()[1].duration + out.after);
        assert_eq!(
            (moving.from.x, moving.to.x),
            (0.0, 1.0),
            "a pan to the right"
        );
        assert_eq!(moving.from.zoom, 1.25);
        let into = plan.video[2].motion.unwrap();
        assert_eq!(into.length, out.before + timeline.video()[2].duration);

        // One motion on every still, or none, or a varied pattern: each
        // one step to undo, and kept with the cut.
        let zoom_out = Motion::new(MotionKind::ZoomOut, MotionStrength::Subtle);
        app.edit(&mut editor, EditAction::MotionEverywhere(Some(zoom_out)))
            .unwrap();
        assert!(motions(&editor).iter().all(|m| *m == Some(zoom_out)));
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(motions(&reopened), motions(&editor), "saved with the cut");
        app.edit(&mut editor, EditAction::MotionEverywhere(None))
            .unwrap();
        assert!(
            editor
                .preview_plan()
                .unwrap()
                .video
                .iter()
                .all(|clip| clip.motion.is_none())
        );
        app.edit(
            &mut editor,
            EditAction::VaryMotion {
                strength: MotionStrength::Medium,
                depth: false,
            },
        )
        .unwrap();
        assert_eq!(
            motions(&editor)[2],
            Some(Motion::new(MotionKind::ZoomOut, MotionStrength::Medium))
        );
        app.edit(&mut editor, EditAction::Undo).unwrap();
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert!(motions(&editor).iter().all(|m| *m == Some(zoom_out)));
        app.edit(
            &mut editor,
            EditAction::SetMotion {
                index: 0,
                motion: None,
            },
        )
        .unwrap();
        assert_eq!(editor.preview_plan().unwrap().video[0].motion, None);
    }

    #[test]
    fn a_failed_proxy_is_named_and_built_again_on_retry() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let broken = plan.scenes()[1].image().unwrap().file.clone();
        h.media.failing.lock().unwrap().push(broken.clone());

        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);

        let view = editor.view();
        let job = view.job.clone().unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().unwrap().kind,
            bardo_domain::JobFailureKind::Media
        );
        // The screen has its reason in its own language; the job's
        // details keep ffmpeg's.
        assert_eq!(
            view.clips[1].media,
            ClipMedia::ProxyFailed(MediaTrouble::Unreadable)
        );
        assert!(job.failure().unwrap().detail.contains("Invalid data"));
        assert_eq!(
            view.clips[0].media,
            ClipMedia::Ready,
            "the others still build"
        );
        let problems = view.problems();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].file.as_deref(), Some(broken.as_str()));
        assert!(
            editor.can_play(),
            "the preview plays, black where the proxy failed"
        );
        editor.play().unwrap();
        let call = h.media.previews().pop().unwrap();
        assert_eq!(call.plan.video[1].source, ClipSource::Black);

        // Refreshing does not try the failed file again by itself.
        app.refresh_editor(&mut editor).unwrap();
        assert_eq!(editor.view().job.as_ref().unwrap().id(), job.id());

        h.media.failing.lock().unwrap().clear();
        app.retry_proxies(&mut editor).unwrap();
        assert_ne!(editor.view().job.as_ref().unwrap().id(), job.id());
        settle(&app, &mut editor);
        assert_eq!(editor.view().clips[1].media, ClipMedia::Ready);
        assert!(matches!(
            app.retry_proxies(&mut editor),
            Err(EditorError::NothingToRetry)
        ));
    }

    #[test]
    fn a_cancelled_proxies_job_is_not_queued_again_by_itself() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.media.hold.store(true, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        let job = editor.view().job.clone().unwrap();
        // Wait until it runs, so the cancel stops a build in progress.
        let deadline = Instant::now() + PATIENCE;
        while app
            .jobs()
            .iter()
            .all(|j| j.id() != job.id() || j.state() != JobState::Running)
        {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        app.cancel_job(job.id()).unwrap();
        assert_eq!(wait_done(&app, job.id()).state(), JobState::Cancelled);
        h.media.hold.store(false, Ordering::SeqCst);

        app.refresh_editor(&mut editor).unwrap();
        let view = editor.view();
        assert_eq!(view.job.as_ref().unwrap().id(), job.id());
        // A still being written when the job stopped may have made it.
        assert!(
            view.clips
                .iter()
                .all(|clip| matches!(clip.media, ClipMedia::ProxyCancelled | ClipMedia::Ready))
        );
        assert!(!view.problems().is_empty());

        app.retry_proxies(&mut editor).unwrap();
        settle(&app, &mut editor);
        assert!(
            editor
                .view()
                .clips
                .iter()
                .all(|clip| clip.media == ClipMedia::Ready)
        );
    }

    #[test]
    fn a_scene_without_an_image_is_missing_media_and_black_in_the_preview() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let view = editor.view();
        assert!(
            view.clips
                .iter()
                .all(|clip| clip.media == ClipMedia::Missing)
        );
        assert!(view.clips.iter().all(|clip| clip.file.is_none()));
        assert_eq!(view.proxies_total, 1, "only the narration");
        assert_eq!(view.problems().len(), view.clips.len());
        editor.play().unwrap();
        let call = h.media.previews().pop().unwrap();
        assert!(
            call.plan
                .video
                .iter()
                .all(|clip| clip.source == ClipSource::Black)
        );
    }

    #[test]
    fn a_new_image_enters_the_cut_and_gets_its_proxy() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let old = plan.scenes()[0].image().unwrap().file.clone();
        let old_proxy = format!("proxy-{old}.jpg");
        assert!(h.files.exists(project.id, &old_proxy));

        done(
            &app,
            app.regenerate_scene_image(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_image(project.id, 0).unwrap();
        settle(&app, &mut editor);

        let clip = &editor.view().clips[0];
        assert_ne!(clip.file.as_deref(), Some(old.as_str()));
        assert_eq!(clip.media, ClipMedia::Ready);
        assert!(
            !h.files.exists(project.id, &old_proxy),
            "the old proxy goes with its image"
        );
    }

    #[test]
    fn a_project_without_narration_opens_empty() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        let view = editor.view();
        assert!(view.is_empty());
        assert!(!view.has_narration);
        assert!(view.clips.is_empty());
        assert!(view.job.is_none(), "nothing to build");
        assert!(!editor.can_play());
        assert!(matches!(editor.play(), Err(EditorError::PreviewNotReady)));

        let narrated = h.narrated_project(&app);
        let view = app.open_editor(narrated.id).unwrap();
        assert!(view.view().is_empty());
        assert!(view.view().has_narration);
    }

    #[test]
    fn without_ffmpeg_the_proxies_fail_and_say_so() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.media.not_found.store(true, Ordering::SeqCst);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let job = editor.view().job.clone().unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert!(
            job.failure()
                .unwrap()
                .detail
                .contains("ffmpeg was not found")
        );
        let error = EditorError::Preview(MediaError::NotFound { tried: Vec::new() });
        assert_eq!(error.message(), Text::EditorFfmpegMissing);
    }

    #[test]
    fn someone_elses_project_does_not_open() {
        let h = Harness::new();
        let app = h.start();
        assert!(matches!(
            app.open_editor(VideoProjectId::new()),
            Err(EditorError::ProjectNotFound)
        ));
    }

    /// A drawn project open in the editor with its proxies built.
    fn opened(h: &Harness, app: &Bardo) -> (VideoProject, Editor) {
        let (project, _) = h.drawn_project(app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(app, &mut editor);
        (project, editor)
    }

    fn spans(editor: &Editor) -> Vec<(Duration, Duration)> {
        editor
            .view()
            .clips
            .iter()
            .map(|clip| (clip.at, clip.duration))
            .collect()
    }

    #[test]
    fn fitting_the_scenes_starts_the_cut_over_on_the_new_times() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = opened(&h, &app);
        // The narration is made again, longer, and the cut is edited while
        // the scenes still hold the old times.
        crate::scenes::tests::narrate_again(&h, &app, &project, Duration::from_secs(4));
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        assert!(editor.view().stale);
        app.edit(&mut editor, EditAction::SetAspect(AspectRatio::Vertical))
            .unwrap();
        let on_old_times = spans(&editor);
        assert!(app.timelines.saved_timeline(project.id).unwrap().is_some());

        // Fitting keeps the plan and the narration the cut was saved under,
        // so that cut would come back as it is: it goes with the old times.
        let fitted = app.fit_scenes(project.id).unwrap();
        assert!(app.timelines.saved_timeline(project.id).unwrap().is_none());
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        assert!(!editor.view().stale);
        let starts: Vec<Duration> = fitted.scenes().iter().map(|scene| scene.start).collect();
        let cut: Vec<Duration> = spans(&editor).iter().map(|(at, _)| *at).collect();
        // Each clip starts with its scene, on the frame nearest to it.
        let frame = Duration::from_millis(34);
        assert_eq!(cut.len(), starts.len());
        assert!(
            cut.iter()
                .zip(&starts)
                .all(|(clip, scene)| clip.abs_diff(*scene) < frame),
            "{cut:?} {starts:?}"
        );
        assert_ne!(spans(&editor), on_old_times);
    }

    const REACH: Duration = Duration::from_millis(150);

    /// The test narration says a word every few milliseconds, closer than a
    /// frame; these tests put one word boundary where they need it.
    fn one_word_at(editor: &mut Editor, at: Duration) {
        editor.view.word_boundaries = vec![at];
    }

    #[test]
    fn cuts_snap_to_the_words_the_cut_keeps() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let timeline = editor.view().timeline.clone().unwrap();
        let words: Vec<(Duration, Duration)> = app
            .narrations
            .narration(editor.project())
            .unwrap()
            .unwrap()
            .words()
            .map(|(_, timing)| (timing.start, timing.end))
            .collect();
        assert!(!editor.view().word_boundaries.is_empty());
        assert_eq!(
            editor.view().word_boundaries,
            timeline.word_boundaries(words.iter().copied())
        );

        // Cutting the narration's first half away leaves its words out.
        editor.set_snapping(false);
        let middle = frame_time(frame_at(editor.view().duration()) / 2);
        editor.seek(middle);
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH })
            .unwrap();
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        assert!(editor.view().word_boundaries.iter().all(|at| *at >= middle));
    }

    #[test]
    fn splitting_cuts_the_clip_under_the_playhead_on_the_nearest_word() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        let before = spans(&editor);
        let word = Duration::from_millis(140);
        assert!(word > before[0].0 + frame_time(1) && word + frame_time(1) < before[0].1);
        one_word_at(&mut editor, word);
        editor.seek(word + Duration::from_millis(80));

        app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH })
            .unwrap();

        let cut = frame_time(nearest_frame(word));
        let after = spans(&editor);
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after[0], (before[0].0, cut - before[0].0));
        assert_eq!(after[1], (cut, before[0].1 - (cut - before[0].0)));
        assert_eq!(after[2..], before[1..]);
        assert_eq!(
            editor.view().clips[1].shows.scene(),
            Some(0),
            "both halves show scene 1"
        );
        assert_eq!(
            editor.selection(),
            Some(ItemRef::video(1)),
            "the part after the cut"
        );
        assert!(editor.can_undo());

        // Saved: the cut comes back when the project opens again.
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(spans(&reopened), after);
        assert!(!reopened.can_undo(), "the history is the session's");
        assert!(!reopened.cut_reset());
    }

    #[test]
    fn without_snapping_the_cut_stays_on_the_playhead() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let word = Duration::from_millis(140);
        one_word_at(&mut editor, word);
        let playhead = frame_time(nearest_frame(word) + 2);
        editor.seek(playhead);
        editor.set_snapping(false);
        assert_eq!(editor.snapped(playhead, REACH), (playhead, false));

        app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH })
            .unwrap();
        assert_eq!(editor.view().clips[1].at, playhead);

        // A zero reach (Alt held) does the same with snapping on.
        editor.set_snapping(true);
        one_word_at(&mut editor, word);
        assert_eq!(editor.snapped(playhead, Duration::ZERO), (playhead, false));
        assert_eq!(
            editor.snapped(playhead, REACH),
            (frame_time(nearest_frame(word)), true)
        );
    }

    #[test]
    fn a_split_needs_the_playhead_inside_an_item() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.set_snapping(false);
        let second = editor.view().clips[1].at;
        editor.seek(second);
        assert!(matches!(
            app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH }),
            Err(EditorError::NothingToCut)
        ));
        assert!(!editor.can_undo());
        assert_eq!(
            EditorError::NothingToCut.message(),
            Text::EditorNothingToCut
        );

        // A selected narration item is split before the clip under it.
        editor.seek(second + frame_time(3));
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH })
            .unwrap();
        let timeline = editor.view().timeline.as_ref().unwrap();
        assert_eq!(timeline.narration().len(), 2);
        assert_eq!(timeline.narration()[1].at, second + frame_time(3));
        assert_eq!(editor.selection(), Some(ItemRef::narration(1)));
    }

    #[test]
    fn undo_and_redo_walk_every_edit_and_save_each_step() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        let original = editor.view().timeline.clone();
        editor.select(Some(ItemRef::video(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        app.edit(&mut editor, EditAction::Reorder { from: 0, to: 1 })
            .unwrap();
        let edited = editor.view().timeline.clone();

        app.edit(&mut editor, EditAction::Undo).unwrap();
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(editor.view().timeline, original);
        assert!(!editor.can_undo() && editor.can_redo());
        assert_eq!(
            app.open_editor(project.id).unwrap().view().timeline,
            original,
            "undoing saves too"
        );
        // Nothing left to undo: nothing happens.
        app.edit(&mut editor, EditAction::Undo).unwrap();

        app.edit(&mut editor, EditAction::Redo).unwrap();
        app.edit(&mut editor, EditAction::Redo).unwrap();
        assert_eq!(editor.view().timeline, edited);
        assert!(!editor.can_redo());
    }

    /// The tours never reach the editor but through what the shell does on
    /// each step shown (`hold_for_tour`), so the walk does just that: what
    /// the test pins is that every move of both tours, with that hold, keeps
    /// the cut, its history and the selection.
    #[test]
    fn the_editor_tours_pause_playback_and_leave_the_cut_and_its_history_alone() {
        use crate::{Destination, Stage, TourMove, TourPlace};
        use bardo_domain::TourId;

        let h = Harness::new();
        let mut app = h.start();
        let (project, mut editor) = opened(&h, &app);
        // Something to undo and something to redo.
        editor.select(Some(ItemRef::video(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        app.edit(&mut editor, EditAction::Reorder { from: 0, to: 1 })
            .unwrap();
        app.edit(&mut editor, EditAction::Undo).unwrap();
        editor.select(Some(ItemRef::video(1)));
        editor.play().unwrap();
        let timeline = editor.view().timeline.clone();
        let history = editor.history.clone();
        let selection = editor.selection();

        // As the editor screen runs them: every step holds the editor, and
        // the user walks forward, back, closes, resumes and finishes.
        let show = |moved: TourMove, editor: &mut Editor| {
            assert_eq!(moved, TourMove::Show(Some(TourPlace::Stage(Stage::Edit))));
            editor.hold_for_tour();
            assert!(!editor.is_playing(), "starting the tour paused playback");
        };
        for tour in [TourId::Editor, TourId::EditorMore] {
            let first = app.start_tour(tour, Destination::Videos, false).unwrap();
            show(first, &mut editor);
            show(app.tour_next(), &mut editor);
            show(app.tour_back(), &mut editor);
            assert_eq!(app.tour_close(), TourMove::Closed);
            show(
                app.resume_tour(Destination::Videos, false).unwrap(),
                &mut editor,
            );
            loop {
                match app.tour_next() {
                    TourMove::Finished => break,
                    moved => show(moved, &mut editor),
                }
            }
        }
        app.start_tour(TourId::Editor, Destination::Videos, false)
            .unwrap();
        assert_eq!(app.tour_skip(), TourMove::Left(Destination::Videos));

        assert_eq!(editor.view().timeline, timeline);
        assert_eq!(editor.history, history);
        assert_eq!(editor.selection(), selection);
        assert!(editor.can_undo() && editor.can_redo());
        assert_eq!(
            app.open_editor(project.id).unwrap().view().timeline,
            timeline,
            "the saved cut too"
        );
    }

    #[test]
    fn trimming_a_clip_end_moves_the_clips_after_it_and_snaps_to_a_word() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let before = spans(&editor);
        let word = Duration::from_millis(140);
        one_word_at(&mut editor, word);
        let aim = word + Duration::from_millis(60);
        let end = frame_time(nearest_frame(word));
        let item = ItemRef::video(0);

        assert_eq!(
            editor.trim_preview(item, Edge::End, aim, REACH),
            Some((before[0].0, end - before[0].0)),
            "the dragged clip, snapped"
        );
        app.edit(
            &mut editor,
            EditAction::Trim {
                item,
                edge: Edge::End,
                to: aim,
                reach: REACH,
            },
        )
        .unwrap();
        let after = spans(&editor);
        assert_eq!(after[0].1, end);
        let shift = before[0].1 - end;
        assert_eq!(after[1], (before[1].0 - shift, before[1].1));
        // The narration stays: it now runs past the video.
        assert_eq!(
            editor.view().duration(),
            before.last().map(|(a, d)| *a + *d).unwrap()
        );

        // Dragged past the clip's start, it keeps a frame.
        assert_eq!(
            editor.trim_preview(item, Edge::End, Duration::ZERO, REACH),
            Some((Duration::ZERO, frame_time(1)))
        );
    }

    #[test]
    fn trimming_a_still_start_keeps_it_in_place_and_lengthens_it() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.set_snapping(false);
        let before = spans(&editor);
        let item = ItemRef::video(1);
        let aim = before[1].0 - frame_time(6);
        assert_eq!(
            editor.trim_preview(item, Edge::Start, aim, REACH),
            Some((aim, before[1].1 + frame_time(6)))
        );
        app.edit(
            &mut editor,
            EditAction::Trim {
                item,
                edge: Edge::Start,
                to: aim,
                reach: REACH,
            },
        )
        .unwrap();
        let after = spans(&editor);
        assert_eq!(after[1].0, before[1].0, "the track is magnetic");
        assert_eq!(after[1].1, before[1].1 + frame_time(6));
        assert_eq!(after[2].0, before[2].0 + frame_time(6));
    }

    #[test]
    fn reordering_drops_a_clip_between_two_others() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let clips = editor.view().clips.clone();
        let last = clips.len() - 1;
        let middle = |index: usize| clips[index].at + clips[index].duration / 2;
        let past_end = clips[last].at + clips[last].duration + Duration::from_secs(1);
        assert_eq!(editor.reorder_target(0, Duration::ZERO), Some(0));
        assert_eq!(editor.reorder_target(0, middle(1) + frame_time(1)), Some(1));
        assert_eq!(editor.reorder_target(0, past_end), Some(last));
        assert_eq!(editor.reorder_target(last, Duration::ZERO), Some(0));
        assert_eq!(editor.reorder_target(9, Duration::ZERO), None);

        app.edit(&mut editor, EditAction::Reorder { from: 0, to: last })
            .unwrap();
        let scenes: Vec<usize> = editor
            .view()
            .clips
            .iter()
            .filter_map(|clip| clip.shows.scene())
            .collect();
        assert_eq!(scenes.last(), Some(&0));
        assert_eq!(scenes[0], 1);
        assert_eq!(editor.selection(), Some(ItemRef::video(last)));
    }

    #[test]
    fn deleting_narration_leaves_silence_and_moving_it_stops_at_its_neighbour() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.set_snapping(false);
        let middle = frame_time(frame_at(editor.view().duration()) / 2);
        editor.seek(middle);
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::SplitAtPlayhead { reach: REACH })
            .unwrap();
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        assert_eq!(editor.selection(), None);
        let timeline = editor.view().timeline.clone().unwrap();
        assert_eq!(timeline.narration().len(), 1);
        assert_eq!(timeline.narration()[0].at, middle, "silence before it");
        assert!(matches!(
            app.edit(&mut editor, EditAction::DeleteSelection),
            Err(EditorError::NothingToCut)
        ));

        // The narration's words follow the cut: those cut away are gone.
        let words = &editor.view().narration.as_ref().unwrap().words;
        assert!(words.iter().all(|word| word.start >= middle));

        let item = ItemRef::narration(0);
        assert_eq!(
            editor.move_preview(item, Duration::ZERO),
            Some(Duration::ZERO)
        );
        app.edit(
            &mut editor,
            EditAction::Move {
                item,
                to: Duration::from_millis(10),
            },
        )
        .unwrap();
        assert_eq!(
            editor.view().timeline.as_ref().unwrap().narration()[0].at,
            Duration::ZERO,
            "on a frame"
        );
        // Video items do not move; they reorder.
        assert!(matches!(
            app.edit(
                &mut editor,
                EditAction::Move {
                    item: ItemRef::video(0),
                    to: Duration::ZERO,
                },
            ),
            Err(EditorError::Edit(EditError::WrongTrack))
        ));
    }

    #[test]
    fn the_preview_plays_the_edited_cut() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.set_snapping(false);
        let clip = editor.view().clips[2].clone();
        let duration = editor.view().duration();
        // Shorten the narration so the video outlasts it, then cut the
        // first clip's end.
        editor.select(Some(ItemRef::narration(0)));
        app.edit(
            &mut editor,
            EditAction::Trim {
                item: ItemRef::narration(0),
                edge: Edge::Start,
                to: frame_time(15),
                reach: REACH,
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::Trim {
                item: ItemRef::video(2),
                edge: Edge::End,
                to: clip.at + clip.duration - frame_time(5),
                reach: REACH,
            },
        )
        .unwrap();
        let calls = h.media.previews().len();
        editor.play().unwrap();
        assert_eq!(h.media.previews().len(), calls + 1);
        let plan = h.media.previews().pop().unwrap().plan;
        let end = frame_time(frame_at(clip.at + clip.duration) - 5);
        assert_eq!(plan.video[2].duration, end - clip.at);
        // The narration ends later than the video now: black fills in.
        assert_eq!(plan.video.last().unwrap().source, ClipSource::Black);
        assert_eq!(plan.duration(), duration);
        let narration = &plan.audio[0].clips[0];
        assert_eq!(
            (narration.at, narration.start),
            (frame_time(15), frame_time(15))
        );
    }

    #[test]
    fn an_edit_shows_its_picture_again_while_paused() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.tick(Instant::now());
        let calls = h.media.previews().len();
        app.edit(&mut editor, EditAction::Reorder { from: 0, to: 1 })
            .unwrap();
        assert_eq!(h.media.previews().len(), calls + 1, "the new cut's frame");
        assert!(editor.needs_ticks());
    }

    #[test]
    fn a_new_scene_plan_starts_the_cut_over_and_says_so_once() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        editor.select(Some(ItemRef::video(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();

        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, true, BudgetConsent::Ask)
                .unwrap(),
        );
        let editor = app.open_editor(project.id).unwrap();
        assert!(editor.cut_reset());
        let plan = app.scenes(project.id).unwrap().plan.unwrap();
        assert_eq!(
            editor.view().clips.len(),
            plan.scenes().len(),
            "the rough cut"
        );
        assert!(
            !app.open_editor(project.id).unwrap().cut_reset(),
            "said once"
        );
    }

    #[test]
    fn a_finish_applied_from_outside_to_a_cut_that_starts_over_still_says_so() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        editor.select(Some(ItemRef::video(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, true, BudgetConsent::Ask)
                .unwrap(),
        );

        app.apply_finish(project.id, Finish::Documentary).unwrap();
        let editor = app.open_editor(project.id).unwrap();
        assert!(editor.cut_reset(), "the cut started over and says so");
        assert_eq!(
            editor.view().timeline.as_ref().unwrap().finish(),
            Finish::Documentary,
            "keeping the finish"
        );
    }

    #[test]
    fn an_edit_after_the_scenes_were_redone_starts_the_cut_over_instead() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        editor.select(Some(ItemRef::video(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();

        // Redone while the editor is open, before it reads the jobs again.
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, true, BudgetConsent::Ask)
                .unwrap(),
        );
        app.edit(&mut editor, EditAction::Reorder { from: 0, to: 2 })
            .unwrap();

        let plan = app.scenes(project.id).unwrap().plan.unwrap();
        let rough = editor
            .view()
            .clips
            .iter()
            .filter_map(|clip| clip.shows.scene());
        assert!(rough.eq(0..plan.scenes().len()), "the rough cut, as it was");
        assert!(editor.cut_reset());
        assert!(!editor.can_undo(), "nothing of the old cut to undo");
        assert!(
            !app.open_editor(project.id).unwrap().cut_reset(),
            "the rough cut was saved"
        );
    }

    #[test]
    fn a_new_image_takes_its_scene_s_place_in_the_cut_and_ends_the_history() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        app.edit(&mut editor, EditAction::Reorder { from: 0, to: 2 })
            .unwrap();
        assert!(editor.can_undo());

        done(
            &app,
            app.regenerate_scene_image(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_image(project.id, 0).unwrap();
        settle(&app, &mut editor);

        let moved = &editor.view().clips[2];
        assert_eq!(
            moved.shows,
            ClipShows::Scene(0),
            "still where it was cut to"
        );
        let image = app.scenes(project.id).unwrap().plan.unwrap().scenes()[0]
            .image()
            .unwrap()
            .file
            .clone();
        assert_eq!(moved.file.as_deref(), Some(image.as_str()));
        assert!(!editor.can_undo(), "the timeline changed under the history");
    }

    #[test]
    fn an_edit_that_cannot_be_saved_leaves_the_cut_as_it_was() {
        struct Broken;
        impl TimelineRepository for Broken {
            fn saved_timeline(
                &self,
                _: VideoProjectId,
            ) -> Result<Option<bardo_domain::SavedTimeline>, RepositoryError> {
                Ok(None)
            }
            fn save_timeline(
                &self,
                _: &bardo_domain::SavedTimeline,
            ) -> Result<(), RepositoryError> {
                Err(RepositoryError("disk full".into()))
            }
        }
        let h = Harness::new();
        let app = h.start_with_timelines(Arc::new(Broken));
        let (_, mut editor) = opened(&h, &app);
        let before = editor.view().timeline.clone();
        editor.select(Some(ItemRef::video(0)));
        let error = app
            .edit(&mut editor, EditAction::DeleteSelection)
            .unwrap_err();
        assert_eq!(error.message(), Text::EditorEditNotSaved);
        assert_eq!(editor.view().timeline, before);
        assert!(!editor.can_undo());
    }

    #[test]
    fn a_trim_at_its_limit_changes_nothing_and_is_no_error() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let item = ItemRef::narration(0);
        app.edit(
            &mut editor,
            EditAction::Trim {
                item,
                edge: Edge::Start,
                to: Duration::ZERO,
                reach: REACH,
            },
        )
        .unwrap();
        assert!(!editor.can_undo());
    }

    fn music(gain: i16) -> LaneMix {
        LaneMix {
            gain: bardo_domain::Decibels::from_tenths(gain),
            ..LaneMix::default()
        }
    }

    /// The plan the preview plays now.
    fn playing_plan(h: &Harness, editor: &mut Editor) -> RenderPlan {
        editor.pause();
        editor.play().unwrap();
        h.media.previews().pop().unwrap().plan
    }

    #[test]
    fn levels_mutes_and_solos_change_what_the_preview_plays() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let plan = playing_plan(&h, &mut editor);
        assert_eq!(plan.audio.len(), 3, "narration, music, SFX");
        assert_eq!(plan.audio[0].clips.len(), 1);
        assert_eq!(plan.audio[0].gain_db, 0.0);

        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Narration,
                mix: music(-60),
            },
        )
        .unwrap();
        assert_eq!(playing_plan(&h, &mut editor).audio[0].gain_db, -6.0);

        let muted = LaneMix {
            muted: true,
            ..music(-60)
        };
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Narration,
                mix: muted,
            },
        )
        .unwrap();
        assert!(playing_plan(&h, &mut editor).audio[0].clips.is_empty());
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Narration,
                mix: music(-60),
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Music,
                mix: LaneMix {
                    solo: true,
                    ..LaneMix::default()
                },
            },
        )
        .unwrap();
        assert!(
            playing_plan(&h, &mut editor).audio[0].clips.is_empty(),
            "soloing the music silences the narration"
        );
    }

    #[test]
    fn fades_play_in_the_preview_and_fit_their_item() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let item = ItemRef::narration(0);
        let (_, length) = editor.view().span(item).unwrap();
        app.edit(
            &mut editor,
            EditAction::SetFades {
                item,
                fade_in: Duration::from_millis(500),
                fade_out: Duration::from_secs(3_600),
            },
        )
        .unwrap();
        let clip = playing_plan(&h, &mut editor).audio[0].clips[0].clone();
        assert_eq!(clip.fade_in, Duration::from_millis(500));
        assert_eq!(
            clip.fade_out,
            length - Duration::from_millis(500),
            "cut short to fit"
        );
        assert!(matches!(
            app.edit(
                &mut editor,
                EditAction::SetFades {
                    item: ItemRef::video(0),
                    fade_in: Duration::from_millis(500),
                    fade_out: Duration::ZERO,
                },
            ),
            Err(EditorError::Edit(EditError::WrongTrack))
        ));
    }

    #[test]
    fn the_music_ducks_under_the_narrated_words_in_the_preview() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        let envelope = editor.view().ducking.clone().unwrap();
        assert_eq!(envelope.depth, bardo_domain::DEFAULT_DUCK);
        let narration = app.narrations.narration(project.id).unwrap().unwrap();
        let first_word = narration.words().next().unwrap().1.start;
        assert_eq!(envelope.dips[0].full, first_word);

        let plan = playing_plan(&h, &mut editor);
        assert_eq!(plan.audio[0].duck, None, "the narration is not ducked");
        let duck = plan.audio[1].duck.clone().unwrap();
        assert_eq!(duck.depth_db, 12.0);
        assert_eq!(duck.dips.len(), envelope.dips.len());
        assert_eq!(duck.dips[0].full, first_word.as_secs_f64());

        app.edit(
            &mut editor,
            EditAction::SetDucking(Ducking {
                on: true,
                depth: bardo_domain::Decibels::from_tenths(200),
            }),
        )
        .unwrap();
        let plan = playing_plan(&h, &mut editor);
        assert_eq!(plan.audio[1].duck.as_ref().unwrap().depth_db, 20.0);
        app.edit(
            &mut editor,
            EditAction::SetDucking(Ducking {
                on: false,
                depth: bardo_domain::Decibels::from_tenths(200),
            }),
        )
        .unwrap();
        assert_eq!(editor.view().ducking, None);
        assert_eq!(playing_plan(&h, &mut editor).audio[1].duck, None);
    }

    #[test]
    fn mix_edits_undo_and_are_kept_with_the_cut() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        editor.select_lane(Some(AudioLane::Music));
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Music,
                mix: music(-60),
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::SetDucking(Ducking {
                on: false,
                ..Ducking::default()
            }),
        )
        .unwrap();
        assert_eq!(editor.selected_lane(), Some(AudioLane::Music));

        app.edit(&mut editor, EditAction::Undo).unwrap();
        let mix = *editor.view().timeline.as_ref().unwrap().mix();
        assert!(mix.ducking.on);
        assert_eq!(mix.lane(AudioLane::Music), music(-60));
        assert_eq!(
            editor.selected_lane(),
            Some(AudioLane::Music),
            "the lane stays picked"
        );

        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(*reopened.view().timeline.as_ref().unwrap().mix(), mix);
        assert!(!reopened.cut_reset());
    }

    #[test]
    fn the_keyboard_goes_from_clip_to_clip_and_from_track_to_track() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        let clips = spans(&editor);
        assert!(clips.len() > 1);

        // The first press takes the clip under the playhead.
        editor.seek(clips[1].0);
        assert_eq!(editor.select_beside(true), Some(clips[1].0));
        assert_eq!(editor.selection(), Some(ItemRef::video(1)));
        assert_eq!(editor.select_beside(false), Some(clips[0].0));
        assert_eq!(editor.selection(), Some(ItemRef::video(0)));
        assert_eq!(editor.playhead(), clips[0].0);
        // Past the first nothing changes.
        assert_eq!(editor.select_beside(false), None);
        assert_eq!(editor.selection(), Some(ItemRef::video(0)));

        // Down to the narration, up again to the clip at the playhead.
        assert!(editor.select_across(true));
        assert_eq!(editor.selection(), Some(ItemRef::narration(0)));
        // The music and the effects have nothing.
        assert!(!editor.select_across(true));
        assert_eq!(editor.selection(), Some(ItemRef::narration(0)));
        editor.seek(clips[1].0);
        assert!(editor.select_across(false));
        assert_eq!(editor.selection(), Some(ItemRef::video(1)));
        assert_eq!(editor.playhead(), clips[1].0);

        // With nothing selected, the clip under the playhead too.
        editor.select(None);
        assert!(editor.select_across(true));
        assert_eq!(editor.selection(), Some(ItemRef::video(1)));
        // From a lane picked for its mix, the track over it.
        editor.select_lane(Some(AudioLane::Music));
        assert!(editor.select_across(false));
        assert_eq!(editor.selection(), Some(ItemRef::narration(0)));
    }

    #[test]
    fn picking_a_lane_and_selecting_an_item_exclude_each_other() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        editor.select(Some(ItemRef::video(0)));
        editor.select_lane(Some(AudioLane::Sfx));
        assert_eq!(editor.selection(), None);
        assert_eq!(editor.selected_lane(), Some(AudioLane::Sfx));
        editor.select(Some(ItemRef::narration(0)));
        assert_eq!(editor.selected_lane(), None);

        let empty = app.open_editor(project(&app).id).unwrap();
        let mut empty = empty;
        empty.select_lane(Some(AudioLane::Music));
        assert_eq!(empty.selected_lane(), None, "no cut, no mix");
    }

    /// Makes the channel of `project` start its projects' captions in
    /// `style`.
    fn channel_captions(app: &Bardo, project: &VideoProject, style: CaptionStyle) {
        use bardo_domain::{ChannelDetails, ChannelDraft};
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        channel.details = ChannelDetails::validate(ChannelDraft {
            caption_style: style,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
    }

    fn caption_texts(editor: &Editor) -> Vec<String> {
        editor
            .view()
            .timeline
            .as_ref()
            .unwrap()
            .captions()
            .lines()
            .iter()
            .map(|caption| caption.text.clone())
            .collect()
    }

    #[test]
    fn a_narrated_project_opens_captioned_in_its_channel_s_style() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_captions(&app, &project, CaptionStyle::Punch);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);

        let narration = app.narrations.narration(project.id).unwrap().unwrap();
        let expected = bardo_domain::caption_lines(
            narration
                .words()
                .map(|(text, timing)| (text, timing.start, timing.end)),
            bardo_domain::LINE_RULES,
        );
        assert!(!expected.is_empty());
        let timeline = editor.view().timeline.clone().unwrap();
        assert_eq!(timeline.captions().lines(), expected.as_slice());
        assert_eq!(timeline.captions().style(), CaptionStyle::Punch);
        assert_eq!(editor.view().captions.len(), expected.len());

        let plan = playing_plan(&h, &mut editor);
        let captions = plan.captions.unwrap();
        assert_eq!(captions.style, CaptionStyle::Punch);
        assert_eq!(captions.lines.len(), expected.len());
        assert_eq!(captions.lines[0].text, expected[0].text);
        assert_eq!(captions.lines[0].at, expected[0].start);

        // The channel's style is for new cuts: a saved one keeps its own.
        app.edit(
            &mut editor,
            EditAction::SetCaptionStyle(CaptionStyle::Boxed),
        )
        .unwrap();
        channel_captions(&app, &project, CaptionStyle::Clean);
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(
            reopened
                .view()
                .timeline
                .as_ref()
                .unwrap()
                .captions()
                .style(),
            CaptionStyle::Boxed
        );
    }

    #[test]
    fn a_video_s_own_cut_settings_start_its_rough_cut_and_its_channel_keeps_its_own() {
        use bardo_domain::{
            MotionDefault, MotionKind, MotionPattern, MotionStrength, OwnCut, ThemeRepository,
            Transition, TransitionKind,
        };
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_captions(&app, &project, CaptionStyle::Clean);
        let channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        let own = OwnCut {
            caption_style: Some(CaptionStyle::Punch),
            caption_highlight: Some(CaptionHighlight::Pink),
            transition: Some(Transition::new(TransitionKind::SlideUp, 12)),
            motion: Some(MotionDefault::new(
                MotionPattern::Same(MotionKind::PanLeft),
                MotionStrength::Strong,
            )),
        };
        app.themes.set_own_cut(project.id, &own).unwrap();

        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let view = editor.view();
        let captions = view.timeline.as_ref().unwrap().captions();
        assert_eq!(captions.style(), CaptionStyle::Punch);
        assert_eq!(captions.highlight(), CaptionHighlight::Pink);
        assert_eq!(view.transition, own.transition.unwrap());
        assert_eq!(view.motion, own.motion.unwrap());
        // The channel holds what it held.
        let stored = app.channels.get(channel.id).unwrap().unwrap();
        assert_eq!(stored.details, channel.details);
        assert_eq!(stored.details.caption_style(), CaptionStyle::Clean);
    }

    #[test]
    fn a_new_cut_lights_the_spoken_word_in_its_channel_s_colour() {
        use bardo_domain::{ChannelDetails, ChannelDraft};
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        channel.details = ChannelDetails::validate(ChannelDraft {
            caption_highlight: CaptionHighlight::Green,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        app.channels.save(&channel).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let timeline = editor.view().timeline.clone().unwrap();
        assert_eq!(timeline.captions().highlight(), CaptionHighlight::Green);

        // Every line carries when each of its words lights up.
        let plan = playing_plan(&h, &mut editor);
        let captions = plan.captions.unwrap();
        assert_eq!(captions.highlight, CaptionHighlight::Green);
        let narration = app.narrations.narration(project.id).unwrap().unwrap();
        let (first_word, timing) = narration.words().next().unwrap();
        let line = &captions.lines[0];
        assert_eq!(
            line.words.len(),
            bardo_domain::spoken_words(&line.text).len()
        );
        assert!(line.text.starts_with(first_word));
        assert_eq!(line.words[0], timing.start);
        assert!(line.words.windows(2).all(|pair| pair[0] <= pair[1]));

        // Turned off, it is undone as one step, and the plan has no times.
        app.edit(
            &mut editor,
            EditAction::SetCaptionHighlight(CaptionHighlight::Off),
        )
        .unwrap();
        let plan = playing_plan(&h, &mut editor);
        let captions = plan.captions.unwrap();
        assert_eq!(captions.highlight, CaptionHighlight::Off);
        assert!(captions.lines.iter().all(|line| line.words.is_empty()));
        let reopened = app.open_editor(project.id).unwrap();
        let highlight = |editor: &Editor| {
            editor
                .view()
                .timeline
                .as_ref()
                .unwrap()
                .captions()
                .highlight()
        };
        assert_eq!(highlight(&reopened), CaptionHighlight::Off);
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(highlight(&editor), CaptionHighlight::Green);
    }

    #[test]
    fn caption_edits_are_saved_undone_and_previewed() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        let before = caption_texts(&editor);

        app.set_caption_text(&mut editor, 0, "  The keeper,\n awake ")
            .unwrap();
        assert_eq!(caption_texts(&editor)[0], "The keeper, awake");
        assert_eq!(
            playing_plan(&h, &mut editor).captions.unwrap().lines[0].text,
            "The keeper, awake"
        );
        assert!(matches!(
            app.set_caption_text(&mut editor, 0, "   "),
            Err(EditorError::Edit(EditError::InvalidText))
        ));
        assert_eq!(
            EditorError::Edit(EditError::InvalidText).message(),
            Text::EditorCaptionTextInvalid
        );

        // Trimming its end to the playhead's word, as a drag would.
        let item = ItemRef::caption(0);
        let (at, length) = editor.view().span(item).unwrap();
        app.edit(
            &mut editor,
            EditAction::Trim {
                item,
                edge: Edge::End,
                to: at + length / 2,
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        let (_, shorter) = editor.view().span(item).unwrap();
        assert!(shorter < length, "{shorter:?} < {length:?}");

        editor.select(Some(ItemRef::caption(1)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        assert_eq!(caption_texts(&editor).len(), before.len() - 1);
        assert_eq!(editor.selection(), None);

        app.edit(&mut editor, EditAction::ShowCaptions(false))
            .unwrap();
        assert_eq!(playing_plan(&h, &mut editor).captions, None);

        let reopened = app.open_editor(project.id).unwrap();
        let kept = reopened.view().timeline.as_ref().unwrap().captions();
        assert!(!kept.shown());
        assert_eq!(kept.lines()[0].text, "The keeper, awake");
        assert_eq!(kept.lines().len(), before.len() - 1);

        for _ in 0..4 {
            app.edit(&mut editor, EditAction::Undo).unwrap();
        }
        assert_eq!(caption_texts(&editor), before);
        assert!(editor.view().timeline.as_ref().unwrap().captions().shown());
    }

    #[test]
    fn cutting_the_narration_away_takes_its_captions_out_of_the_preview() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        assert!(!editor.view().captions.is_empty());
        editor.select(Some(ItemRef::narration(0)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        assert!(editor.view().captions.is_empty());
        assert_eq!(editor.view().span(ItemRef::caption(0)), None);
        let plan = playing_plan(&h, &mut editor);
        assert!(plan.captions.unwrap().lines.is_empty());

        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert!(!editor.view().captions.is_empty());
    }

    #[test]
    fn trimming_a_caption_a_cut_clips_moves_the_end_that_shows() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let caption = ItemRef::caption(0);
        let (at, length) = editor.view().span(caption).unwrap();
        assert!(length > frame_time(4), "a caption long enough to clip");
        // The narration now stops halfway through the first caption.
        app.edit(
            &mut editor,
            EditAction::Trim {
                item: ItemRef::narration(0),
                edge: Edge::End,
                to: at + length / 2,
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        let (at, clipped) = editor.view().span(caption).unwrap();
        assert!(clipped < length);

        let aim = frame_time(nearest_frame(at + clipped) - 1);
        let trim = |editor: &Editor| editor.trim_preview(caption, Edge::End, aim, Duration::ZERO);
        let preview = trim(&editor).unwrap();
        assert_eq!(preview, (at, aim - at));
        app.edit(
            &mut editor,
            EditAction::Trim {
                item: caption,
                edge: Edge::End,
                to: aim,
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        assert_eq!(editor.view().span(caption), Some(preview));
    }

    #[test]
    fn splitting_with_a_caption_selected_cuts_the_clip_under_the_playhead() {
        let h = Harness::new();
        let app = h.start();
        let (_, mut editor) = opened(&h, &app);
        let clips = editor.view().clips.len();
        let (at, length) = editor.view().span(ItemRef::caption(0)).unwrap();
        editor.seek(at + length / 2);
        editor.select(Some(ItemRef::caption(0)));
        app.edit(
            &mut editor,
            EditAction::SplitAtPlayhead {
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        assert_eq!(editor.view().clips.len(), clips + 1);
    }

    #[test]
    fn a_cut_saved_before_captions_gets_them_in_the_channel_style() {
        let h = Harness::new();
        let app = h.start();
        let (project, mut editor) = opened(&h, &app);
        app.edit(&mut editor, EditAction::ShowCaptions(false))
            .unwrap();
        let mut saved = app.timelines.saved_timeline(project.id).unwrap().unwrap();
        saved.captions = None;
        app.timelines.save_timeline(&saved).unwrap();
        channel_captions(&app, &project, CaptionStyle::Boxed);

        let reopened = app.open_editor(project.id).unwrap();
        let captions = reopened.view().timeline.as_ref().unwrap().captions();
        assert!(captions.shown());
        assert_eq!(captions.style(), CaptionStyle::Boxed);
        assert!(!captions.lines().is_empty());
        assert!(!reopened.cut_reset());
    }

    /// Imports `name` into the project as audio of `seconds`, or as
    /// 1080x1920 footage of `seconds` when `video`.
    fn import(
        h: &Harness,
        app: &Bardo,
        project: VideoProjectId,
        dir: &tempfile::TempDir,
        name: &str,
        seconds: u64,
        video: bool,
    ) -> MediaAsset {
        use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};
        let path = dir.path().join(name);
        // Probed by its contents: the copy is what ffmpeg reads.
        std::fs::write(&path, name.as_bytes()).unwrap();
        h.media.probes.lock().unwrap().insert(
            name.into(),
            MediaInfo {
                duration: Duration::from_secs(seconds),
                video: video.then(|| VideoStream {
                    codec: "h264".into(),
                    width: 1080,
                    height: 1920,
                    frame_rate: (30, 1),
                }),
                audio: Some(AudioStream {
                    codec: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                }),
            },
        );
        app.media_import(project).unwrap().run(&path).unwrap()
    }

    #[test]
    fn imported_media_is_in_the_bin_with_its_proxy() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let song = import(&h, &app, project.id, &dir, "bed.mp3", 90, false);
        let footage = import(&h, &app, project.id, &dir, "drone.mov", 6, true);

        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let view = editor.view();
        let ids: Vec<_> = view.media.iter().map(|media| media.asset.id).collect();
        assert_eq!(ids, [song.id, footage.id]);
        assert!(
            view.media
                .iter()
                .all(|media| media.media == ClipMedia::Ready)
        );
        assert_eq!(view.media[0].peaks, Some((50, vec![0.25, 0.5, 1.0])));
        assert_eq!(view.media[1].peaks, None);
        assert!(
            h.files
                .exists(project.id, &format!("proxy-{}.mkv", footage.file))
        );
        assert_eq!(
            view.proxies_total,
            plan.scenes().len() + 3,
            "images, the narration and both imports"
        );
        assert_eq!(view.media_file(&song.file).unwrap().asset.id, song.id);
    }

    #[test]
    fn long_footage_in_the_media_does_not_hold_back_the_preview() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);

        h.media.hold.store(true, Ordering::SeqCst);
        let dir = tempfile::tempdir().unwrap();
        import(&h, &app, project.id, &dir, "interview.mp4", 2400, true);
        app.refresh_editor(&mut editor).unwrap();
        assert!(editor.view().is_building());
        assert!(editor.can_play());

        h.media.hold.store(false, Ordering::SeqCst);
        settle(&app, &mut editor);
    }

    #[test]
    fn a_cut_with_a_performed_clip_of_a_realistic_look_needs_the_disclosure() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let performed = |name: &str, realistic: bool| {
            let take = import(&h, &app, project.id, &dir, name, 6, true);
            let clip = bardo_domain::PerformedClip {
                asset: take.id,
                project: project.id,
                capture: bardo_domain::CaptureId::new(),
                position: 0,
                model: bardo_domain::ClipModelRef::new(
                    bardo_domain::Provider::Higgsfield,
                    "fake/motion-control",
                )
                .unwrap(),
                realistic,
                used_at: SystemTime::now(),
                stretch: None,
                face: None,
            };
            bardo_domain::MediaAssetRepository::save_performed_clip(&*h.db, &take, &clip).unwrap();
            take
        };
        let stylized = performed("stylized.mp4", false);
        let realistic = performed("realistic.mp4", true);
        assert!(
            !app.needs_disclosure(project.id).unwrap(),
            "in the media bin, not on the cut"
        );

        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let place = |editor: &mut Editor, asset| {
            app.edit(
                editor,
                EditAction::Place {
                    asset,
                    track: Track::Video,
                },
            )
            .unwrap();
        };
        place(&mut editor, stylized.id);
        assert!(
            !app.needs_disclosure(project.id).unwrap(),
            "a stylized look needs none"
        );
        place(&mut editor, realistic.id);
        assert!(app.needs_disclosure(project.id).unwrap());

        // Without the realistic clip, until the look reads as a real person.
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert!(!app.needs_disclosure(project.id).unwrap());
        let narrator = app.narrator(&project).unwrap().expect("a narrator");
        let photo = dir.path().join("me.png");
        std::fs::write(&photo, crate::testing::LOOK_IMAGE).unwrap();
        app.import_look(narrator.id, &photo, true).unwrap();
        assert!(
            app.needs_disclosure(project.id).unwrap(),
            "a look that reads as a real person now"
        );
    }

    #[test]
    fn a_rough_cut_never_saved_with_realistic_performed_clips_needs_the_disclosure() {
        let h = Harness::new();
        let app = h.start();
        let (project, _, _) = three_takes(&h, &app);
        let narrator = app.narrator(&project).unwrap().expect("a narrator");
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("me.png");
        std::fs::write(&photo, crate::testing::LOOK_IMAGE).unwrap();
        app.import_look(narrator.id, &photo, true).unwrap();
        // Nobody opened the editor: the cut a render makes is the rough
        // cut, with the clips on.
        assert!(app.needs_disclosure(project.id).unwrap());
        bardo_domain::MediaAssetRepository::set_performed_in_rough_cut(&*h.db, project.id, false)
            .unwrap();
        assert!(!app.needs_disclosure(project.id).unwrap());
    }

    /// Imports `name` as a 16:9 video `length` long and saves it as a
    /// performed clip of take `position`, which covers `start..end` of the
    /// project's narration, with the take's face at `face`.
    #[allow(clippy::too_many_arguments)]
    fn performed_clip(
        h: &Harness,
        app: &Bardo,
        project: VideoProjectId,
        dir: &tempfile::TempDir,
        name: &str,
        position: u32,
        (start, end): (Duration, Duration),
        length: Duration,
        face: Option<(u16, u16)>,
    ) -> MediaAsset {
        use bardo_media::ffmpeg::{MediaInfo, VideoStream};
        let _ = (app, dir);
        // Probed by its contents, as an imported file is.
        h.media.probes.lock().unwrap().insert(
            name.into(),
            MediaInfo {
                duration: length,
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1920,
                    height: 1080,
                    frame_rate: (30, 1),
                }),
                audio: None,
            },
        );
        let id = bardo_domain::MediaAssetId::new();
        let file = MediaAsset::file_name(id, name);
        h.files.write(project, &file, name.as_bytes()).unwrap();
        let narration = h.db.narration(project).unwrap().unwrap();
        let asset = MediaAsset {
            id,
            project,
            owner: narration.owner,
            kind: MediaKind::Video,
            source: bardo_domain::AssetSource::Performed,
            file,
            name: name.trim_end_matches(".mp4").to_owned(),
            duration: length,
            picture: Some(bardo_domain::PictureSize::new(1920, 1080)),
            imported_at: SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(position)),
        };
        let clip = PerformedClip {
            asset: asset.id,
            project,
            capture: bardo_domain::CaptureId::new(),
            position,
            model: bardo_domain::ClipModelRef::new(
                bardo_domain::Provider::Higgsfield,
                "fake/video-edit",
            )
            .unwrap(),
            realistic: false,
            used_at: SystemTime::now() + Duration::from_millis(u64::from(position)),
            stretch: Some(bardo_domain::TakeStretch {
                narration: narration.id,
                start,
                end,
            }),
            face,
        };
        bardo_domain::MediaAssetRepository::save_performed_clip(&*h.db, &asset, &clip).unwrap();
        asset
    }

    /// The performed pieces of the editor's cut: their take, where they
    /// start and how long they are, and their sync.
    fn performed_pieces(editor: &Editor) -> Vec<(u32, Duration, Duration, PerformedSync)> {
        editor
            .view()
            .clips
            .iter()
            .filter_map(|clip| {
                let performance = clip.performance?;
                Some((performance.take, clip.at, clip.duration, performance.sync))
            })
            .collect()
    }

    /// Three performed takes over the three scenes of a drawn project; the
    /// third clip is a tenth of a second shorter than its take, and the
    /// first knows where the face is.
    fn three_takes(
        h: &Harness,
        app: &Bardo,
    ) -> (VideoProject, bardo_domain::ScenePlan, Vec<MediaAsset>) {
        let (project, plan) = h.drawn_project(app);
        let dir = tempfile::tempdir().unwrap();
        let scenes = plan.scenes();
        assert_eq!(scenes.len(), 3);
        let clips = (0..3)
            .map(|n| {
                let scene = &scenes[n];
                let length = scene.end - scene.start;
                let length = if n == 2 {
                    length - Duration::from_millis(100)
                } else {
                    length
                };
                performed_clip(
                    h,
                    app,
                    project.id,
                    &dir,
                    &format!("take-{n}.mp4"),
                    n as u32,
                    (scene.start, scene.end),
                    length,
                    (n == 0).then_some((250, 400)),
                )
            })
            .collect();
        (project, plan, clips)
    }

    #[test]
    fn a_rough_cut_plays_each_performed_take_in_sync_and_scenes_elsewhere() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan, clips) = three_takes(&h, &app);
        let mut editor = app.open_editor(project.id).unwrap();
        let view = editor.view();
        assert!(view.has_performed);
        assert!(view.performed_in_rough_cut);
        let at = |n: usize| frame_time(nearest_frame(plan.scenes()[n].start));
        let pieces = performed_pieces(&editor);
        assert_eq!(pieces.len(), 3, "{pieces:?}");
        for (n, (take, start, _, sync)) in pieces.iter().enumerate() {
            assert_eq!(*take, n as u32 + 1);
            assert_eq!(*start, at(n));
            assert_eq!(*sync, PerformedSync::InSync);
        }
        // The third take's scene fills the rest of its stretch.
        let third = view
            .clips
            .iter()
            .position(|clip| clip.performance.is_some_and(|p| p.take == 3))
            .unwrap();
        let after = &view.clips[third + 1];
        assert_eq!(after.shows, ClipShows::Scene(2));
        assert_eq!(after.at, view.clips[third].at + view.clips[third].duration);
        assert!(
            after.duration >= Duration::from_millis(66),
            "{:?}",
            after.duration
        );
        assert_eq!(third + 2, view.clips.len());
        // In the bin, each says its take.
        for (n, clip) in clips.iter().enumerate() {
            assert_eq!(
                view.media_file(&clip.file).unwrap().take,
                Some(n as u32 + 1)
            );
        }
        // A Short frames the first take's face from the start.
        let timeline = view.timeline.as_ref().unwrap();
        let face = timeline.video()[view
            .clips
            .iter()
            .position(|c| c.performance.is_some())
            .unwrap()]
        .framing;
        assert_eq!(
            face,
            Framing::Crop(bardo_domain::CropPosition::centered_on(
                bardo_domain::PictureSize::new(1920, 1080),
                AspectRatio::Vertical,
                0.25,
                0.4
            ))
        );
        assert_ne!(face, Framing::FILL);
        let second = &timeline.video()[view
            .clips
            .iter()
            .position(|c| c.performance.is_some_and(|p| p.take == 2))
            .unwrap()];
        assert_eq!(second.framing, Framing::FILL, "no face known: centered");

        // Turned off, a rough cut leaves them in the bin.
        app.set_performed_in_rough_cut(&mut editor, false).unwrap();
        assert!(!editor.view().performed_in_rough_cut);
        assert!(performed_pieces(&editor).is_empty());
        assert_eq!(editor.view().clips.len(), plan.scenes().len());
        app.set_performed_in_rough_cut(&mut editor, true).unwrap();
        assert_eq!(performed_pieces(&editor).len(), 3);
    }

    #[test]
    fn a_performed_clip_goes_on_the_cut_is_covered_and_goes_back_in_sync() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan, clips) = three_takes(&h, &app);
        let mut editor = app.open_editor(project.id).unwrap();
        app.set_performed_in_rough_cut(&mut editor, false).unwrap();
        settle(&app, &mut editor);
        let at = |n: usize| frame_time(nearest_frame(plan.scenes()[n].start));
        let frames = |n: u64| frame_time(n);
        let covers = |n: usize| {
            let scene = &plan.scenes()[n];
            frame_time(frame_at(clips[n].duration))
                .min(frame_time(nearest_frame(scene.end - scene.start)))
        };

        // Put on the cut: one undoable edit, selected.
        app.edit(&mut editor, EditAction::PutOnCut { asset: clips[1].id })
            .unwrap();
        assert_eq!(
            performed_pieces(&editor),
            [(2, at(1), covers(1), PerformedSync::InSync)]
        );
        let selected = editor.selected_clip().unwrap();
        assert!(editor.view().clips[selected].performance.is_some());
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert!(performed_pieces(&editor).is_empty());
        app.edit(&mut editor, EditAction::Redo).unwrap();

        // A scene over two frames of its middle; the rest plays on in sync.
        let before = editor.view().timeline.clone();
        let piece = editor
            .view()
            .clips
            .iter()
            .position(|clip| clip.performance.is_some())
            .unwrap();
        editor.seek(Duration::ZERO);
        let elsewhere = EditAction::Cover {
            index: piece,
            scene: 0,
            length: frames(2),
            reach: Duration::ZERO,
        };
        assert!(
            app.edit(&mut editor, elsewhere).is_err(),
            "the playhead is not over the clip"
        );
        editor.seek(at(1) + frames(2));
        let scene = editor.view().scene_under(editor.playhead()).unwrap();
        assert_eq!(scene, 1, "the take's own scene");
        app.edit(
            &mut editor,
            EditAction::Cover {
                index: piece,
                scene: 0,
                length: frames(2),
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        let pieces = performed_pieces(&editor);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(pieces.iter().all(|piece| piece.3 == PerformedSync::InSync));
        let covered = editor.selected_clip().unwrap();
        assert_eq!(editor.view().clips[covered].shows, ClipShows::Scene(0));
        assert_eq!(editor.view().clips[covered].duration, frames(2));
        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(editor.view().timeline, before, "the take back whole");

        // The third take, then the second scene's picture goes: the take
        // plays early, and goes back by lengthening the scene before it.
        app.edit(&mut editor, EditAction::Undo).unwrap();
        app.edit(&mut editor, EditAction::PutOnCut { asset: clips[2].id })
            .unwrap();
        editor.select(Some(ItemRef::video(1)));
        app.edit(&mut editor, EditAction::DeleteSelection).unwrap();
        let (index, clip) = editor
            .view()
            .clips
            .iter()
            .enumerate()
            .find(|(_, clip)| clip.performance.is_some())
            .unwrap();
        let performance = clip.performance.unwrap();
        assert_eq!(
            performance.sync,
            PerformedSync::Off(Shift::between(at(2), at(1)))
        );
        assert!(performance.can_sync);
        app.edit(&mut editor, EditAction::PutBackInSync { index })
            .unwrap();
        assert_eq!(performed_pieces(&editor)[0].3, PerformedSync::InSync);
        assert_eq!(editor.view().clips[index].at, at(2));
    }

    #[test]
    fn a_performed_clip_of_another_narration_is_plain_footage() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let scene = &plan.scenes()[0];
        let clip = performed_clip(
            &h,
            &app,
            project.id,
            &dir,
            "old.mp4",
            0,
            (scene.start, scene.end),
            scene.end - scene.start,
            None,
        );
        // A new narration of the project leaves it behind.
        let mut narration = h.db.narration(project.id).unwrap().unwrap();
        narration.id = bardo_domain::NarrationId::new();
        h.db.save_narration(&narration).unwrap();
        let mut editor = app.open_editor(project.id).unwrap();
        assert!(!editor.view().has_performed);
        assert_eq!(editor.view().media_file(&clip.file).unwrap().take, None);
        assert!(performed_pieces(&editor).is_empty());
        assert!(matches!(
            app.edit(&mut editor, EditAction::PutOnCut { asset: clip.id }),
            Err(EditorError::Edit(EditError::NotHeard))
        ));
    }

    #[test]
    fn media_imported_before_the_cut_gets_its_proxy() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let dir = tempfile::tempdir().unwrap();
        let song = import(&h, &app, project.id, &dir, "bed.mp3", 90, false);

        let mut editor = app.open_editor(project.id).unwrap();
        assert!(editor.view().is_empty());
        settle(&app, &mut editor);
        let media = editor.view().media_file(&song.file).unwrap();
        assert_eq!(media.media, ClipMedia::Ready, "not building forever");
        assert_eq!(editor.view().proxies_total, 1);
    }

    #[test]
    fn music_sfx_and_footage_are_placed_at_the_playhead_and_kept() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let song = import(&h, &app, project.id, &dir, "bed.mp3", 90, false);
        let whoosh = import(&h, &app, project.id, &dir, "whoosh.wav", 1, false);
        let footage = import(&h, &app, project.id, &dir, "drone.mov", 6, true);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let end = editor.view().duration();

        editor.seek(frame_time(30) + Duration::from_millis(7));
        app.edit(
            &mut editor,
            EditAction::Place {
                asset: song.id,
                track: Track::Music,
            },
        )
        .unwrap();
        let music = ItemRef::audio(AudioLane::Music, 0);
        assert_eq!(editor.selection(), Some(music));
        let timeline = editor.view().timeline.clone().unwrap();
        assert_eq!(timeline.music()[0].file, song.file);
        assert_eq!(timeline.music()[0].at, frame_time(30));
        assert_eq!(timeline.music()[0].duration, song.duration);
        assert!(
            editor.view().duration() > end,
            "the music runs past the narration"
        );
        assert!(!editor.selected_clip_pushes(), "music moves nothing");

        app.edit(
            &mut editor,
            EditAction::Place {
                asset: whoosh.id,
                track: Track::Sfx,
            },
        )
        .unwrap();
        assert_eq!(
            editor.view().timeline.as_ref().unwrap().sfx()[0].file,
            whoosh.file
        );

        editor.seek(Duration::ZERO);
        app.edit(
            &mut editor,
            EditAction::Place {
                asset: footage.id,
                track: Track::Video,
            },
        )
        .unwrap();
        assert_eq!(editor.selection(), Some(ItemRef::video(0)));
        let clip = &editor.view().clips[0];
        assert_eq!(clip.shows, ClipShows::Footage("drone.mov".into()));
        assert!(editor.selected_clip_pushes(), "the scenes play later");
        assert_eq!(clip.file.as_deref(), Some(footage.file.as_str()));
        assert!(clip.is_clip);
        assert_eq!(clip.media, ClipMedia::Ready);
        assert_eq!(clip.duration, frame_time(frame_at(footage.duration)));
        assert_eq!(editor.view().clips.len(), plan.scenes().len() + 1);

        // The preview plays all three as the render will.
        let preview = editor.preview_plan().unwrap();
        let ClipSource::Video(path) = &preview.video[0].source else {
            panic!("footage plays its proxy: {:?}", preview.video[0].source)
        };
        assert!(path.ends_with(format!("proxy-{}.mkv", footage.file)));
        let lane = |lane: AudioLane| {
            &preview.audio[AudioLane::ALL.iter().position(|l| *l == lane).unwrap()]
        };
        assert!(lane(AudioLane::Music).clips[0].source.ends_with(&song.file));
        // Audio stays where it was placed when the pictures move.
        assert_eq!(lane(AudioLane::Music).clips[0].at, frame_time(30));
        assert!(lane(AudioLane::Sfx).clips[0].source.ends_with(&whoosh.file));

        // Reopening finds the same cut.
        let placed = editor.view().timeline.clone();
        let reopened = app.open_editor(project.id).unwrap();
        assert_eq!(reopened.view().timeline, placed);
        assert!(!reopened.cut_reset());

        app.edit(&mut editor, EditAction::Undo).unwrap();
        assert_eq!(editor.view().clips.len(), plan.scenes().len());
        assert!(
            editor
                .view()
                .clips
                .iter()
                .all(|clip| clip.shows.scene().is_some())
        );
    }

    #[test]
    fn placed_music_moves_trims_and_fades_like_narration() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let song = import(&h, &app, project.id, &dir, "bed.mp3", 20, false);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        app.edit(
            &mut editor,
            EditAction::Place {
                asset: song.id,
                track: Track::Music,
            },
        )
        .unwrap();
        let music = ItemRef::audio(AudioLane::Music, 0);

        app.edit(
            &mut editor,
            EditAction::Move {
                item: music,
                to: Duration::from_secs(2),
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::Trim {
                item: music,
                edge: Edge::End,
                to: Duration::from_secs(12),
                reach: Duration::ZERO,
            },
        )
        .unwrap();
        app.edit(
            &mut editor,
            EditAction::SetFades {
                item: music,
                fade_in: Duration::from_secs(1),
                fade_out: Duration::from_secs(2),
            },
        )
        .unwrap();
        let item = editor.view().timeline.as_ref().unwrap().music()[0].clone();
        assert_eq!(item.at, Duration::from_secs(2));
        assert_eq!(item.duration, Duration::from_secs(10));
        assert_eq!(
            item.fades(),
            (Duration::from_secs(1), Duration::from_secs(2))
        );

        // Muting the music lane takes it out of the preview.
        let mut mix = editor
            .view()
            .timeline
            .as_ref()
            .unwrap()
            .mix()
            .lane(AudioLane::Music);
        mix.muted = true;
        app.edit(
            &mut editor,
            EditAction::SetLane {
                lane: AudioLane::Music,
                mix,
            },
        )
        .unwrap();
        let preview = editor.preview_plan().unwrap();
        assert!(preview.audio[1].clips.is_empty());
    }

    #[test]
    fn media_goes_only_on_tracks_of_its_kind() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let dir = tempfile::tempdir().unwrap();
        let song = import(&h, &app, project.id, &dir, "bed.mp3", 20, false);
        let footage = import(&h, &app, project.id, &dir, "drone.mov", 6, true);
        let mut editor = app.open_editor(project.id).unwrap();
        settle(&app, &mut editor);
        let before = editor.view().timeline.clone();

        for (asset, track) in [
            (song.id, Track::Video),
            (footage.id, Track::Music),
            (footage.id, Track::Sfx),
            (song.id, Track::Narration),
        ] {
            let error = app
                .edit(&mut editor, EditAction::Place { asset, track })
                .unwrap_err();
            assert!(
                matches!(error, EditorError::Edit(EditError::WrongTrack)),
                "{track:?}: {error}"
            );
        }
        let unknown = app.edit(
            &mut editor,
            EditAction::Place {
                asset: MediaAssetId::new(),
                track: Track::Music,
            },
        );
        assert!(unknown.is_err());
        assert_eq!(editor.view().timeline, before);
    }
}
