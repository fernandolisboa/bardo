//! Jobs: long-running work (generation, render, upload, metrics sync) that
//! runs in a queue with progress, cancel, retry and resume (CONTEXT.md).
//!
//! This module holds the job state machine. Running the work, threads and
//! timing belong to the queue in `app`; time comes in as arguments.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime};

use uuid::Uuid;

use crate::{
    Holder, ProfileId, ProviderFailureKind, RepositoryError, RunAheadId, RunnerRole, RunnerSeen,
    WorkOrigin,
};

/// Identifies a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(Uuid);

impl JobId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for JobId {
    fn default() -> Self {
        Self::new()
    }
}

impl From<Uuid> for JobId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What a job does. Each kind has one handler in the queue and its own
/// payload format; slices that add long work add a kind here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobKind {
    /// Built-in test job: counts down in steps, with a checkpoint per step.
    Countdown,
    /// Fetches market data for a channel's seed niches, one checkpoint per
    /// niche.
    NicheResearch,
    /// Has Claude propose themes for a niche, then ranks them with the
    /// decision engine.
    ThemeSuggestion,
    /// Ranks a channel's themes that have no ranking (e.g. after an edit).
    ThemeRanking,
    /// Has Claude write a video project's script from the script template.
    ScriptGeneration,
    /// Reads a video project's script aloud with the persona's voice, one
    /// checkpoint per part of the text.
    Narration,
    /// Copies a recording the user made of a video project's script into
    /// the project folder and has its words timed against the script.
    NarrationImport,
    /// Has Claude split a video project's narration into scenes and write
    /// an image prompt for each.
    ScenePlan,
    /// Draws the images of some of a project's scenes, one checkpoint per
    /// scene. A scene that fails does not stop the others.
    SceneImages,
    /// Animates some of a project's scene images into video clips: submits
    /// each to the video provider, then polls them all, saving each clip as
    /// it is ready. A scene that fails does not stop the others.
    SceneClips,
    /// Makes one bridge over a cut in the editor (#363): reads the frames
    /// on both sides of it, submits them to the video provider and polls
    /// until the clip is ready, which then waits for the user's review.
    BridgeClip,
    /// Builds the editor's preview proxies of a project's media (small
    /// copies of clips and images, waveform peaks of the narration), one
    /// file after another. A file that fails does not stop the others.
    Proxies,
    /// Reads the depth of the stills a cut moves with depth, on this
    /// computer (#480).
    StillDepth,
    /// Has Claude write the prompt for a video project's music, for the
    /// user to take to a music tool.
    MusicPrompt,
    /// Has a music provider compose a video project's music from its music
    /// prompt (#169); the track waits for the user's review.
    Music,
    /// Renders a video project's cut to one file per chosen network
    /// account, in that account's preset, after the user reviewed it.
    /// Outputs already finished are not rendered again on resume.
    Render,
    /// Has Claude write each network's title, description and tags for a
    /// video project, from the metadata template.
    Metadata,
    /// Has Claude write the text of a long video's YouTube thumbnail and
    /// the prompt for its background (#182).
    Thumbnail,
    /// Has the image provider draw a background for a long video's YouTube
    /// thumbnail (#182); it joins the backgrounds to pick from.
    ThumbnailImage,
    /// Has Claude write a long video's YouTube chapters from its narration
    /// (#182).
    Chapters,
    /// Makes a version of a video project for another channel's language
    /// and country (#184): Claude adapts the script, then the new project
    /// is saved with copies of the source's pictures and media. Or, for a
    /// version, adapts its script again for review.
    Localization,
    /// Draws a persona's look (#188): Claude writes the image prompt from
    /// the user's description, then the image provider draws it, and the
    /// drawing waits for review.
    PersonaLook,
    /// Imports a capture (#189): copies the recording into the project
    /// folder, extracts its sound, checks it follows the script, voices it
    /// (the persona's voice or the user's own, cleaned), times its words
    /// and splits it into takes. Each step's result is kept, so a resumed
    /// job pays for nothing twice.
    Capture,
    /// Analyzes one take of a capture on the computer (#190): its face
    /// mesh, or its depth map and person mask, a chunk of frames per
    /// checkpoint, so a resumed job starts at the last finished chunk.
    TakeAnalysis,
    /// Builds one take's control video (#191): the take as recorded, or
    /// drawn over in Mesh or Depth mode from its analysis, with its
    /// stretch of the narration. Starts over on resume.
    ControlVideo,
    /// Has Claude write one take's prompt for its take model (#192), from
    /// the take prompt template and, for a take performed in the room, one
    /// frame of its control video.
    TakePrompt,
    /// Has a take model make one take's draft or final (#192): hands the
    /// control video and the look to the provider, submits, and keeps the
    /// provider's request as the external handle, so a resumed job polls
    /// it instead of paying again. The result waits for review.
    PerformedTake,
    /// Deletes the files staged in the user's own bucket for take models
    /// that are no longer needed (#194): a draft finished, replaced,
    /// refused or past its deadline, or a capture removed. A file whose
    /// delete fails stays listed for the next run.
    StagingCleanup,
    /// Measures the face in a persona's look on the computer (#243), for
    /// the preflight check that compares its framing with the takes'.
    LookFraming,
    /// Researches a product (docs/spec/marketing-videos.md): Claude reads
    /// the product's page and what is public about its market and writes
    /// notes, then turns the notes and the brief into a product sheet whose
    /// claims wait for review. Or writes the sheet from the brief alone.
    /// The notes are kept, so a resumed job does not research twice.
    ProductResearch,
    /// Has Claude propose ad angles for a product and a channel from the
    /// product sheet's confirmed claims, then has the decision engine rank
    /// them (docs/spec/marketing-videos.md). The angles are saved before
    /// the ranking, so a resumed job does not propose twice.
    AdAngleSuggestion,
    /// Has the decision engine rank the ad angles of a product and a
    /// channel that have no ranking, e.g. after an edit.
    AdAngleRanking,
    /// Has Claude check an ad project's script against the claims of its
    /// Brief stage, on the user's request after an edit
    /// (docs/spec/marketing-videos.md). A generated ad script is checked
    /// by the job that wrote it.
    ClaimsCheck,
    /// Has the image provider draw a backdrop for an ad's product shots
    /// (#285); it waits for the user to keep it.
    ShotBackdrop,
    /// Has Claude write a concept image's prompt for a product of kind
    /// *idea* and the image provider draw it (#280); it waits for the
    /// user's review.
    ProductConcept,
    /// Cuts a product out of its photo with a local model (#300),
    /// downloading the model first when it is not there.
    ProductCutout,
    /// Has Claude answer the user's request about a scene's image with a
    /// question or a proposal (#368, ADR-0049); nothing else is paid until
    /// the user applies an option.
    SceneChat,
    /// Learns a style from its reference videos (#384, ADR-0052): for
    /// each one, the media sidecar makes a small analysis copy of its
    /// excerpt and measures it, the copy is staged at the analysis
    /// provider, analysed and removed there. Each answer is kept before
    /// the next call, so a resumed job pays for no analysis twice.
    StyleLearning,
    /// Reads a source video for its highlights (#706): hears its range in
    /// parts, each kept as it is answered, then looks for shot changes.
    /// What is kept is never asked for again, so a resumed reading pays
    /// only for the parts still missing.
    SourceReading,
    /// Finds the highlights of a source video in what is read of it
    /// (#707): the text provider proposes, an hour of the source at a
    /// time, Bardo checks and saves, and the decision engine scores when
    /// its key is there. Each answer is kept before the next call.
    HighlightFinding,
    /// Makes a highlight's video from the source's file (#709): hears its
    /// stretch when nothing was read there and the user agreed to pay for
    /// it, then cuts the piece it plays. The words heard are kept before
    /// the cut, so a resumed job does not pay for them again.
    HighlightMaking,
    /// Makes another voice for a highlight's piece (#714): what the cut
    /// plays of it, cleaned or in a narrator's voice, each word where it
    /// was. Each part is kept before its cost is recorded.
    HighlightVoice,
    /// Writes what a narrator says at one end of a highlight, or reads it
    /// aloud (#715): one paid step a job, its answer kept before it is put
    /// to use. The text waits for the user in between.
    NarratedPart,
    /// Translates the captions of a highlight (#718): what its cut plays
    /// and nobody translated yet, in one paid step, kept before its cost is
    /// recorded.
    CaptionTranslation,
    /// Composes a soundtrack to lay under highlights (#714).
    Soundtrack,
    /// Writes a video project's export package: one folder per chosen
    /// network with its rendered file and metadata. Networks already
    /// written are not written again on resume.
    Export,
    /// Reads the public statistics of the user's YouTube publications and
    /// keeps a snapshot of each, a batch of posts per checkpoint.
    MetricsSync,
    /// Has the decision engine score a video project's candidate cut
    /// points, a stretch of the script per call and per checkpoint.
    CutSuggestions,
    /// Uploads a reviewed render to a connected network account, resumably:
    /// the network's session is kept as the external handle and the bytes
    /// it confirmed as the checkpoint, so a resumed upload sends only the
    /// rest. Then waits for the network to process the video.
    Upload,
    /// Writes a backup of the data to a `.zip` (ADR-0010): the database,
    /// and the project folders when asked. Starts over on resume.
    Backup,
    /// Unpacks and checks a backup to replace the data at the next start,
    /// holding the database meanwhile (ADR-0010). Not resumed: one cut
    /// short asks the user to start it again.
    Restore,
    /// Downloads the installer of a newer Bardo and checks it against its
    /// release's SHA-256 (ADR-0011). Starts over on resume.
    UpdateDownload,
    /// Renders an ad's cut in the shapes ad managers ask for (#283), one
    /// shape after another, each with its texts to paste. Shapes already
    /// written are not rendered again on resume.
    PlacementExport,
    /// Moves each video's media into its project's folder (#335, ADR-0047
    /// item 3): out of the old projects folder, or after its channel moved
    /// to another project. Holds the job runner and the background agent
    /// meanwhile; a video moved is not moved again on resume.
    MoveMedia,
    /// Packs an archived project's video folders into `Videos.zip` in its
    /// folder (#336), checks it, then removes the folders. Starts over on
    /// resume.
    PackMedia,
    /// Unpacks an archived project's `Videos.zip` back into its video
    /// folders (#336), checks them, removes the archive and brings the
    /// project back. Starts over on resume.
    UnpackMedia,
    /// Draws a world character's reference picture for one look from the
    /// World screen (#337); it waits for the user's review. A picture
    /// drawn is not drawn again on resume.
    WorldPicture,
    /// Draws pictures of a world character's pose sheet (#823): its first
    /// pose, poses or mouths. Each waits for the user's review, and one
    /// drawn, refused or lost is not asked for again on resume.
    PoseSheet,
    /// Writes a project package (#342): the project's records, the global
    /// items it uses and its media, in one `.bardo-project` file. Starts
    /// over on resume.
    ProjectExport,
    /// Brings a project package in as a new project (#342): its folder
    /// and media first, then its records in one transaction. Starts over
    /// on resume, unless the records went in already.
    ProjectImport,
    /// Has Claude answer a question about using Bardo (Ask Bardo, #421):
    /// at most two calls, the second after a look at more of the guide.
    /// Each paid reply is kept in the checkpoint until the answer is
    /// saved, so a resumed job pays for none twice. One at a time.
    HelpQuestion,
    /// Researches a video's topic for its dossier (#436, ADR-0055): web
    /// research passes, each with one focus, a planning call after the
    /// first, then one call that writes the entries. Each pass's notes and
    /// each answer are kept in the checkpoint as they arrive, so a resumed
    /// job pays for none twice.
    DossierResearch,
    /// Checks one of a video's scripts against the confirmed entries of its
    /// dossier (#438, ADR-0055 point 10), on request; the check that
    /// follows a script written with a dossier runs in the script job. A
    /// check saved by the job is not paid for again.
    DossierCheck,
    /// Has the model that does the AI checks review one thing made for a
    /// video (#789): its script (#790). It changes nothing, and is a job of
    /// its own so that its failure is never that of the work it read. A
    /// review saved by the job is not paid for again.
    ContentReview,
    /// Runs a video's media terms on the media banks switched on (#440):
    /// free. Each term and bank it searched is kept in the checkpoint, and
    /// what it found is in the pool already, so a resumed search asks no
    /// bank twice.
    MediaSearch,
    /// Downloads an approved candidate's file through the fetcher (#440)
    /// and keeps it as found media with its licence record: free. A
    /// stopped download starts over; the file is named by its checksum,
    /// so it is never kept twice.
    MediaDownload,
    /// Reads a video's waiting candidates' thumbnails with a model that has
    /// vision (#441): paid, a batch of 12 a call. Each batch's reviews are
    /// saved and counted in the checkpoint before the next is sent, so a
    /// resumed review pays for no batch twice.
    MediaReview,
    /// Draws a motion guide on the computer (#622, ADR-0062) with the
    /// guide renderer it names: its contact sheet, then the guide as a
    /// silent MP4. Free; starts over on resume.
    MotionGuide,
    /// Writes a scene's motion guide with the text model, draws it with
    /// the renderer it names and has the text model check it on its
    /// contact sheet (#625); the guide then waits for the user's approval.
    /// Each paid answer is kept before the next step, so a resumed job
    /// pays for none twice.
    SceneGuide,
    /// Writes custom scenes with the *Scene writing* model, has their
    /// frames checked and films them (#741, ADR-0066), one scene after the
    /// other. What was paid for is kept on each scene, so a resumed job
    /// goes on from the last answer.
    SceneWriting,
    /// Writes the scripts of 3D scenes with the *Scene writing* model and
    /// has the user's Blender draw the three frames each is checked on
    /// (#736). Kept and taken up again as [`JobKind::SceneWriting`] is;
    /// drawing the whole scene is another job.
    ThreeDWriting,
    /// Films the pages of a video's custom scenes that wait for their clip
    /// (#741) with a browser on the computer: free; a stopped clip starts
    /// over.
    Filming,
    /// Has the user's Blender draw the 3D scenes of a video that wait for
    /// their clip (#735, ADR-0067), one after the other: free. Every frame
    /// drawn is kept, so a resumed job goes on from the last one.
    ThreeDDrawing,
    /// Gets a 3D scene what it is drawn from (#735): the ground of a relief
    /// map, or a first picture of a 3D model. Free; starts over on resume.
    ThreeDSetup,
    /// Writes the names of 3D scenes over the frames Blender drew (#735):
    /// free, in seconds and with no Blender.
    ThreeDNames,
}

impl JobKind {
    pub const ALL: [JobKind; 75] = [
        JobKind::Countdown,
        JobKind::NicheResearch,
        JobKind::ThemeSuggestion,
        JobKind::ThemeRanking,
        JobKind::ScriptGeneration,
        JobKind::Narration,
        JobKind::NarrationImport,
        JobKind::ScenePlan,
        JobKind::SceneImages,
        JobKind::SceneClips,
        JobKind::BridgeClip,
        JobKind::Proxies,
        JobKind::StillDepth,
        JobKind::MusicPrompt,
        JobKind::Music,
        JobKind::Render,
        JobKind::Metadata,
        JobKind::Export,
        JobKind::MetricsSync,
        JobKind::CutSuggestions,
        JobKind::Upload,
        JobKind::Backup,
        JobKind::Restore,
        JobKind::UpdateDownload,
        JobKind::Thumbnail,
        JobKind::ThumbnailImage,
        JobKind::Chapters,
        JobKind::Localization,
        JobKind::PersonaLook,
        JobKind::Capture,
        JobKind::TakeAnalysis,
        JobKind::ControlVideo,
        JobKind::TakePrompt,
        JobKind::PerformedTake,
        JobKind::StagingCleanup,
        JobKind::LookFraming,
        JobKind::ProductResearch,
        JobKind::AdAngleSuggestion,
        JobKind::AdAngleRanking,
        JobKind::ClaimsCheck,
        JobKind::ShotBackdrop,
        JobKind::ProductConcept,
        JobKind::ProductCutout,
        JobKind::PlacementExport,
        JobKind::MoveMedia,
        JobKind::PackMedia,
        JobKind::UnpackMedia,
        JobKind::WorldPicture,
        JobKind::PoseSheet,
        JobKind::ProjectExport,
        JobKind::ProjectImport,
        JobKind::SceneChat,
        JobKind::StyleLearning,
        JobKind::HelpQuestion,
        JobKind::DossierResearch,
        JobKind::DossierCheck,
        JobKind::ContentReview,
        JobKind::MediaSearch,
        JobKind::MediaDownload,
        JobKind::MediaReview,
        JobKind::MotionGuide,
        JobKind::SceneGuide,
        JobKind::SceneWriting,
        JobKind::ThreeDWriting,
        JobKind::Filming,
        JobKind::ThreeDDrawing,
        JobKind::ThreeDSetup,
        JobKind::ThreeDNames,
        JobKind::SourceReading,
        JobKind::HighlightFinding,
        JobKind::HighlightMaking,
        JobKind::HighlightVoice,
        JobKind::NarratedPart,
        JobKind::CaptionTranslation,
        JobKind::Soundtrack,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            JobKind::Countdown => "countdown",
            JobKind::NicheResearch => "niche_research",
            JobKind::ThemeSuggestion => "theme_suggestion",
            JobKind::ThemeRanking => "theme_ranking",
            JobKind::ScriptGeneration => "script_generation",
            JobKind::Narration => "narration",
            JobKind::NarrationImport => "narration_import",
            JobKind::ScenePlan => "scene_plan",
            JobKind::SceneImages => "scene_images",
            JobKind::SceneClips => "scene_clips",
            JobKind::BridgeClip => "bridge_clip",
            JobKind::Proxies => "proxies",
            JobKind::StillDepth => "still_depth",
            JobKind::MusicPrompt => "music_prompt",
            JobKind::Music => "music",
            JobKind::Render => "render",
            JobKind::Metadata => "metadata",
            JobKind::Export => "export",
            JobKind::MetricsSync => "metrics_sync",
            JobKind::CutSuggestions => "cut_suggestions",
            JobKind::Upload => "upload",
            JobKind::Backup => "backup",
            JobKind::Restore => "restore",
            JobKind::UpdateDownload => "update_download",
            JobKind::Thumbnail => "thumbnail",
            JobKind::ThumbnailImage => "thumbnail_image",
            JobKind::Chapters => "chapters",
            JobKind::Localization => "localization",
            JobKind::PersonaLook => "persona_look",
            JobKind::Capture => "capture",
            JobKind::TakeAnalysis => "take_analysis",
            JobKind::ControlVideo => "control_video",
            JobKind::TakePrompt => "take_prompt",
            JobKind::PerformedTake => "performed_take",
            JobKind::StagingCleanup => "staging_cleanup",
            JobKind::LookFraming => "look_framing",
            JobKind::ProductResearch => "product_research",
            JobKind::AdAngleSuggestion => "ad_angle_suggestion",
            JobKind::AdAngleRanking => "ad_angle_ranking",
            JobKind::ClaimsCheck => "claims_check",
            JobKind::ShotBackdrop => "shot_backdrop",
            JobKind::ProductConcept => "product_concept",
            JobKind::ProductCutout => "product_cutout",
            JobKind::PlacementExport => "placement_export",
            JobKind::MoveMedia => "move_media",
            JobKind::PackMedia => "pack_media",
            JobKind::UnpackMedia => "unpack_media",
            JobKind::WorldPicture => "world_picture",
            JobKind::PoseSheet => "pose_sheet",
            JobKind::ProjectExport => "project_export",
            JobKind::ProjectImport => "project_import",
            JobKind::SceneChat => "scene_chat",
            JobKind::StyleLearning => "style_learning",
            JobKind::SourceReading => "source_reading",
            JobKind::HighlightFinding => "highlight_finding",
            JobKind::HighlightMaking => "highlight_making",
            JobKind::HighlightVoice => "highlight_voice",
            JobKind::NarratedPart => "narrated_part",
            JobKind::CaptionTranslation => "caption_translation",
            JobKind::Soundtrack => "soundtrack",
            JobKind::HelpQuestion => "help_question",
            JobKind::DossierResearch => "dossier_research",
            JobKind::DossierCheck => "dossier_check",
            JobKind::ContentReview => "content_review",
            JobKind::MediaSearch => "media_search",
            JobKind::MediaDownload => "media_download",
            JobKind::MediaReview => "media_review",
            JobKind::MotionGuide => "motion_guide",
            JobKind::SceneGuide => "scene_guide",
            JobKind::SceneWriting => "scene_writing",
            JobKind::ThreeDWriting => "three_d_writing",
            JobKind::Filming => "filming",
            JobKind::ThreeDDrawing => "three_d_drawing",
            JobKind::ThreeDSetup => "three_d_setup",
            JobKind::ThreeDNames => "three_d_names",
        }
    }
}

impl fmt::Display for JobKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown job kind: {0}")]
pub struct UnknownJobKind(pub String);

impl FromStr for JobKind {
    type Err = UnknownJobKind;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        JobKind::ALL
            .into_iter()
            .find(|kind| kind.code() == s)
            .ok_or_else(|| UnknownJobKind(s.to_owned()))
    }
}

/// Where a job is in its life.
///
/// ```text
/// Queued ──start──▶ Running ──complete──▶ Done
///   ▲   ◀─failed attempt (retry later)─┘ │
///   │   ◀─interrupted by a restart───────┤
///   │                                    ├──failed, no attempts left──▶ Failed
///   │                                    └──cancel──▶ Cancelled
///   └────────────── retry ◀── Failed | Cancelled
/// Queued ──cancel──▶ Cancelled
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobState {
    Queued,
    Running,
    Failed,
    Cancelled,
    Done,
}

impl JobState {
    pub const ALL: [JobState; 5] = [
        JobState::Queued,
        JobState::Running,
        JobState::Failed,
        JobState::Cancelled,
        JobState::Done,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Running => "running",
            JobState::Failed => "failed",
            JobState::Cancelled => "cancelled",
            JobState::Done => "done",
        }
    }

    /// Whether the job still has work ahead without the user acting.
    pub fn is_active(self) -> bool {
        matches!(self, JobState::Queued | JobState::Running)
    }
}

impl fmt::Display for JobState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown job state: {0}")]
pub struct UnknownJobState(pub String);

impl FromStr for JobState {
    type Err = UnknownJobState;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        JobState::ALL
            .into_iter()
            .find(|state| state.code() == s)
            .ok_or_else(|| UnknownJobState(s.to_owned()))
    }
}

/// How far a job got, in thousandths, so it stores as an integer and
/// compares exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Progress(u16);

impl Progress {
    pub const ZERO: Progress = Progress(0);
    pub const DONE: Progress = Progress(1000);

    /// `done` out of `total`, clamped to the range; an empty total is done.
    pub fn of(done: u64, total: u64) -> Self {
        if total == 0 || done >= total {
            return Self::DONE;
        }
        // done < total, so the result is below 1000.
        Self((done * 1000 / total) as u16)
    }

    /// Thousandths; values above 1000 are clamped.
    pub fn from_permille(permille: u16) -> Self {
        Self(permille.min(1000))
    }

    pub fn permille(self) -> u16 {
        self.0
    }

    /// Whole percent, rounded down.
    pub fn percent(self) -> u8 {
        (self.0 / 10) as u8
    }
}

/// Why an attempt failed, for the user (by kind) and for logs (detail).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobFailureKind {
    /// The test job failed on purpose. Transient, so it shows the backoff.
    Simulated,
    /// A defect inside Bardo: a panic, an unreadable payload, a missing
    /// handler or a failed save. Retrying would fail the same way.
    Unexpected,
    /// The provider's key is not saved. The user adds it in settings.
    MissingKey,
    /// The provider rejected the saved key.
    KeyRejected,
    /// The key may not do this (permission, API not enabled).
    NotAllowed,
    /// A quota, rate limit or credit balance stops the provider. Retrying
    /// within seconds would hit it again.
    LimitReached,
    /// The provider is down or unreachable. Transient.
    ProviderUnavailable,
    /// A paid request was sent and its answer never came: the provider may
    /// have done the work and billed it, so only the user asks again.
    AnswerLost,
    /// The provider answered in a way Bardo does not understand.
    UnexpectedAnswer,
    /// The provider took the request and then said it could not do it.
    /// Sending it again is a new request, so only the user asks again.
    RequestFailed,
    /// A media bank's file that is not there any more, or not one Bardo
    /// keeps (too large, of a format it does not read, on another site).
    DownloadRefused,
    /// The provider's safety rules declined the request.
    Declined,
    /// ffmpeg could not read or write a media file (a broken or missing
    /// file, or no ffmpeg). Retrying fails the same way until that changes.
    Media,
    /// A scheduled job's time passed without it (Bardo was closed, or busy):
    /// it waits for the user to send it now or give it a new time.
    Missed,
    /// Reading or writing files failed: a folder gone, a backup file that
    /// is not whole. Retrying fails until that changes.
    Files,
    /// The disk has no room left for what the job writes. Nothing already
    /// made is lost, and a retry goes on once there is room.
    DiskFull,
    /// The project's folder went away while the job ran (a drive
    /// unplugged, a share gone, #348): nothing was let go or drawn again.
    /// The job waits for the folder and goes on once it is back.
    FolderAway,
    /// Bardo closed before the job finished, and the job does not resume
    /// (a restore): nothing changed, and the user starts it again.
    CutShort,
    /// The job was under way in a backup that was restored: it may have
    /// finished after the backup was made (an upload that went), so Bardo
    /// does not resume it, and the user checks before starting it again.
    Restored,
    /// A downloaded file did not match the checksum its source published
    /// (an update's installer): it was deleted, and nothing ran.
    Checksum,
    /// A capture's speech does not follow the project's script (#189): the
    /// user records it again.
    OffScript,
    /// The local vision models are missing, damaged or would not run
    /// (#190): reinstalling Bardo puts them back.
    VisionModels,
    /// The work is for scenes the narration left behind (#262): nothing
    /// more is paid for them until they are fitted to the narration or
    /// planned again.
    OutOfDate,
    /// A scene's image was not drawn because a person it shows has no
    /// portrait to draw them from (#269): the portrait failed or its file
    /// will not read. The user draws the portrait, or chooses to draw that
    /// person from the description alone, then draws the scene.
    PortraitMissing,
    /// The prompt for a model that draws or animates names a real person
    /// of the video's dossier (#435): it was not sent. The user takes the
    /// name out of the prompt and asks again.
    RealPerson,
    /// A stopped job holds the very clip a follow-on was about to be sent
    /// for, already paid for (#763): it was not sent. The user's retry
    /// fetches that clip at no new cost.
    AlreadyPaid,
    /// The Claude plan's usage limit is reached (#549): nothing was
    /// written. The job waits for the user, who may run it on the API key
    /// or try again once the limit resets (the failure says when, see
    /// [`JobFailure::resets_at`]).
    PlanLimit,
    /// The Claude plan's included usage is gone until the user buys usage
    /// credits in their Claude account (#549): no reset brings it back.
    PlanCreditsRequired,
    /// The request cannot run on the Claude plan as it is installed: a JSON
    /// answer needs Claude Code's own program, and the user chose an npm
    /// install's `claude.cmd`. Nothing was sent; the user chooses
    /// `claude.exe`, or runs the job on the API key, as after a plan limit.
    PlanCannotTake,
    /// The Claude API key's credit balance is used up (#549): nothing was
    /// written. The user adds credits, or runs the job on the Claude
    /// plan.
    ApiCreditsUsedUp,
    /// The ChatGPT plan's usage limit is reached (#572): nothing was
    /// written. OpenAI gives no reset time, so Bardo names none; the user
    /// runs the job on the API key or tries again later.
    ChatGptPlanLimit,
    /// The ChatGPT plan refused a part of the request that the API key
    /// takes (#572), such as JSON by schema: nothing was written. The user
    /// runs the job on the API key, as after a plan limit.
    ChatGptPlanCannotTake,
    /// The job was not one the user started or continued by hand since
    /// Bardo opened, and the user has not let Bardo use the ChatGPT plan
    /// while it works on its own (#572, ADR-0061 §4): nothing was sent.
    /// Not a limit: no switch moves it to the key.
    ChatGptPlanNotOnItsOwn,
    /// The OpenAI API key's credit, spend or usage is used up (#572):
    /// nothing was written. The user adds credits, or runs the job on the
    /// ChatGPT plan.
    OpenAiCreditsUsedUp,
    /// The Google AI plan refused the run for its quota (#578): nothing
    /// was written. The user runs the job on the Gemini key or tries again
    /// later (the failure says when, when the program said, see
    /// [`JobFailure::resets_at`]).
    GooglePlanLimit,
    /// The request cannot run on the Google AI plan (#578): it carries
    /// pictures, or asks for a model the plan does not list. Nothing was
    /// written; the user runs the job on the Gemini key, as after a plan
    /// limit.
    GooglePlanCannotTake,
    /// The Gemini key's prepaid credit is used up (#578): nothing was
    /// written. The user adds credit, or runs the job on the Google AI
    /// plan.
    GeminiCreditsUsedUp,
    /// Too little memory is free for a local model (#300): nothing ran.
    /// The user closes something and tries again.
    LowMemory,
    /// A local model could not be downloaded from Bardo's own releases
    /// (#300). The user, who is watching, starts it again.
    ModelDownload,
    /// The cutout model found no product in the photo (#300): the photo
    /// stays a card, and another run would find the same.
    NothingToCut,
    /// No browser on this computer films custom scenes (#741): nothing was
    /// paid for it. The user picks or updates one in Settings.
    Browser,
    /// Blender cannot draw 3D scenes here as it stands (#735): it has to be
    /// tested, or the card that was picked did not pass. Settings has both.
    Blender,
    /// Blender works and could not draw this scene (#735).
    NotDrawn,
    /// The model that reads does not take the narrator's voice (#1078):
    /// nothing was read. The user picks another voice or another model.
    VoiceNotTaken,
}

impl JobFailureKind {
    pub const ALL: [JobFailureKind; 44] = [
        JobFailureKind::Simulated,
        JobFailureKind::Unexpected,
        JobFailureKind::MissingKey,
        JobFailureKind::KeyRejected,
        JobFailureKind::NotAllowed,
        JobFailureKind::LimitReached,
        JobFailureKind::ProviderUnavailable,
        JobFailureKind::AnswerLost,
        JobFailureKind::UnexpectedAnswer,
        JobFailureKind::RequestFailed,
        JobFailureKind::DownloadRefused,
        JobFailureKind::Declined,
        JobFailureKind::Media,
        JobFailureKind::Missed,
        JobFailureKind::Files,
        JobFailureKind::CutShort,
        JobFailureKind::Restored,
        JobFailureKind::DiskFull,
        JobFailureKind::Checksum,
        JobFailureKind::OffScript,
        JobFailureKind::VisionModels,
        JobFailureKind::OutOfDate,
        JobFailureKind::PortraitMissing,
        JobFailureKind::RealPerson,
        JobFailureKind::AlreadyPaid,
        JobFailureKind::PlanLimit,
        JobFailureKind::PlanCreditsRequired,
        JobFailureKind::PlanCannotTake,
        JobFailureKind::ApiCreditsUsedUp,
        JobFailureKind::ChatGptPlanLimit,
        JobFailureKind::ChatGptPlanCannotTake,
        JobFailureKind::ChatGptPlanNotOnItsOwn,
        JobFailureKind::OpenAiCreditsUsedUp,
        JobFailureKind::GooglePlanLimit,
        JobFailureKind::GooglePlanCannotTake,
        JobFailureKind::GeminiCreditsUsedUp,
        JobFailureKind::FolderAway,
        JobFailureKind::LowMemory,
        JobFailureKind::ModelDownload,
        JobFailureKind::NothingToCut,
        JobFailureKind::Browser,
        JobFailureKind::Blender,
        JobFailureKind::NotDrawn,
        JobFailureKind::VoiceNotTaken,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            JobFailureKind::Simulated => "simulated",
            JobFailureKind::Unexpected => "unexpected",
            JobFailureKind::MissingKey => "missing_key",
            JobFailureKind::KeyRejected => "key_rejected",
            JobFailureKind::NotAllowed => "not_allowed",
            JobFailureKind::LimitReached => "limit_reached",
            JobFailureKind::ProviderUnavailable => "provider_unavailable",
            JobFailureKind::AnswerLost => "answer_lost",
            JobFailureKind::UnexpectedAnswer => "unexpected_answer",
            JobFailureKind::RequestFailed => "request_failed",
            JobFailureKind::DownloadRefused => "download_refused",
            JobFailureKind::Declined => "declined",
            JobFailureKind::Media => "media",
            JobFailureKind::Missed => "missed",
            JobFailureKind::Files => "files",
            JobFailureKind::FolderAway => "folder_away",
            JobFailureKind::CutShort => "cut_short",
            JobFailureKind::Restored => "restored",
            JobFailureKind::DiskFull => "disk_full",
            JobFailureKind::Checksum => "checksum",
            JobFailureKind::OffScript => "off_script",
            JobFailureKind::VisionModels => "vision_models",
            JobFailureKind::LowMemory => "low_memory",
            JobFailureKind::ModelDownload => "model_download",
            JobFailureKind::NothingToCut => "nothing_to_cut",
            JobFailureKind::Browser => "browser",
            JobFailureKind::Blender => "blender",
            JobFailureKind::NotDrawn => "not_drawn",
            JobFailureKind::VoiceNotTaken => "voice_not_taken",
            JobFailureKind::OutOfDate => "out_of_date",
            JobFailureKind::PortraitMissing => "portrait_missing",
            JobFailureKind::RealPerson => "real_person",
            JobFailureKind::AlreadyPaid => "already_paid",
            JobFailureKind::PlanLimit => "plan_limit",
            JobFailureKind::PlanCreditsRequired => "plan_credits_required",
            JobFailureKind::PlanCannotTake => "plan_cannot_take",
            JobFailureKind::ApiCreditsUsedUp => "api_credits_used_up",
            JobFailureKind::ChatGptPlanLimit => "chatgpt_plan_limit",
            JobFailureKind::ChatGptPlanCannotTake => "chatgpt_plan_cannot_take",
            JobFailureKind::ChatGptPlanNotOnItsOwn => "chatgpt_plan_not_on_its_own",
            JobFailureKind::OpenAiCreditsUsedUp => "openai_credits_used_up",
            JobFailureKind::GooglePlanLimit => "google_plan_limit",
            JobFailureKind::GooglePlanCannotTake => "google_plan_cannot_take",
            JobFailureKind::GeminiCreditsUsedUp => "gemini_credits_used_up",
        }
    }

    /// Whether another attempt may succeed, so the queue retries it.
    pub fn is_transient(self) -> bool {
        match self {
            // A job whose folder went away waits for it (the folder gate)
            // and goes on once it is back.
            JobFailureKind::Simulated
            | JobFailureKind::ProviderUnavailable
            | JobFailureKind::FolderAway => true,
            JobFailureKind::Unexpected
            | JobFailureKind::MissingKey
            | JobFailureKind::KeyRejected
            | JobFailureKind::NotAllowed
            | JobFailureKind::LimitReached
            | JobFailureKind::AnswerLost
            | JobFailureKind::UnexpectedAnswer
            | JobFailureKind::RequestFailed
            | JobFailureKind::DownloadRefused
            | JobFailureKind::Declined
            | JobFailureKind::Media
            | JobFailureKind::Missed
            | JobFailureKind::Files
            | JobFailureKind::CutShort
            | JobFailureKind::Restored
            | JobFailureKind::DiskFull
            | JobFailureKind::Checksum
            | JobFailureKind::OffScript
            | JobFailureKind::VisionModels
            | JobFailureKind::LowMemory
            | JobFailureKind::ModelDownload
            | JobFailureKind::NothingToCut
            | JobFailureKind::Browser
            | JobFailureKind::Blender
            | JobFailureKind::NotDrawn
            | JobFailureKind::VoiceNotTaken
            | JobFailureKind::OutOfDate => false,
            JobFailureKind::PortraitMissing
            | JobFailureKind::RealPerson
            | JobFailureKind::AlreadyPaid => false,
            // The other Claude route is the user's to choose, by a
            // setting or a click: the queue never asks again by itself.
            JobFailureKind::PlanLimit
            | JobFailureKind::PlanCreditsRequired
            | JobFailureKind::PlanCannotTake
            | JobFailureKind::ApiCreditsUsedUp
            | JobFailureKind::ChatGptPlanLimit
            | JobFailureKind::ChatGptPlanCannotTake
            | JobFailureKind::ChatGptPlanNotOnItsOwn
            | JobFailureKind::OpenAiCreditsUsedUp
            | JobFailureKind::GooglePlanLimit
            | JobFailureKind::GooglePlanCannotTake
            | JobFailureKind::GeminiCreditsUsedUp => false,
        }
    }

    /// The failure of a call `reason` stopped, where the job says more
    /// than *limit reached* (#549): the Claude route's limits, each with
    /// its own way on. A rate limit stays the general kind.
    pub fn of_limit(reason: crate::LimitReason) -> Option<Self> {
        match reason {
            crate::LimitReason::RateLimit => None,
            crate::LimitReason::CreditsUsedUp => Some(JobFailureKind::ApiCreditsUsedUp),
            crate::LimitReason::PlanLimit { .. } => Some(JobFailureKind::PlanLimit),
            crate::LimitReason::UsageCreditsRequired => Some(JobFailureKind::PlanCreditsRequired),
            crate::LimitReason::PlanCannotTake => Some(JobFailureKind::PlanCannotTake),
        }
    }

    /// The failure of an OpenAI text call `reason` stopped (#572): the
    /// OpenAI route's limits, each with its own way on. A rate limit stays
    /// the general kind.
    pub fn of_openai_limit(reason: crate::LimitReason) -> Option<Self> {
        match reason {
            crate::LimitReason::RateLimit => None,
            crate::LimitReason::CreditsUsedUp => Some(JobFailureKind::OpenAiCreditsUsedUp),
            crate::LimitReason::PlanLimit { .. } | crate::LimitReason::UsageCreditsRequired => {
                Some(JobFailureKind::ChatGptPlanLimit)
            }
            crate::LimitReason::PlanCannotTake => Some(JobFailureKind::ChatGptPlanCannotTake),
        }
    }

    /// The failure of a Google text call `reason` stopped (#578): the
    /// Google route's limits, each with its own way on. A rate limit stays
    /// the general kind.
    pub fn of_google_limit(reason: crate::LimitReason) -> Option<Self> {
        match reason {
            crate::LimitReason::RateLimit => None,
            crate::LimitReason::CreditsUsedUp => Some(JobFailureKind::GeminiCreditsUsedUp),
            crate::LimitReason::PlanLimit { .. } | crate::LimitReason::UsageCreditsRequired => {
                Some(JobFailureKind::GooglePlanLimit)
            }
            crate::LimitReason::PlanCannotTake => Some(JobFailureKind::GooglePlanCannotTake),
        }
    }

    /// The route a job that failed this way may run on instead, for that
    /// job only, when the user asks: the other Claude route (#549), the
    /// other OpenAI route (#572), or the other Google route (#578).
    pub fn other_route(self) -> Option<crate::ClaudeRoute> {
        match self {
            JobFailureKind::PlanLimit
            | JobFailureKind::PlanCreditsRequired
            | JobFailureKind::PlanCannotTake
            | JobFailureKind::ChatGptPlanLimit
            | JobFailureKind::ChatGptPlanCannotTake
            | JobFailureKind::ChatGptPlanNotOnItsOwn
            | JobFailureKind::GooglePlanLimit
            | JobFailureKind::GooglePlanCannotTake => Some(crate::ClaudeRoute::ApiKey),
            JobFailureKind::ApiCreditsUsedUp
            | JobFailureKind::OpenAiCreditsUsedUp
            | JobFailureKind::GeminiCreditsUsedUp => Some(crate::ClaudeRoute::Plan),
            _ => None,
        }
    }

    /// Whether the failure is the Google route's (#578).
    pub fn is_google_route(self) -> bool {
        matches!(
            self,
            JobFailureKind::GooglePlanLimit
                | JobFailureKind::GooglePlanCannotTake
                | JobFailureKind::GeminiCreditsUsedUp
        )
    }

    /// Whether the failure is the OpenAI route's (#572), not Claude's.
    pub fn is_openai_route(self) -> bool {
        matches!(
            self,
            JobFailureKind::ChatGptPlanLimit
                | JobFailureKind::ChatGptPlanCannotTake
                | JobFailureKind::ChatGptPlanNotOnItsOwn
                | JobFailureKind::OpenAiCreditsUsedUp
        )
    }
}

impl From<ProviderFailureKind> for JobFailureKind {
    fn from(kind: ProviderFailureKind) -> Self {
        match kind {
            ProviderFailureKind::Rejected => JobFailureKind::KeyRejected,
            ProviderFailureKind::NotAllowed => JobFailureKind::NotAllowed,
            ProviderFailureKind::LimitReached => JobFailureKind::LimitReached,
            ProviderFailureKind::ProviderDown | ProviderFailureKind::Unreachable => {
                JobFailureKind::ProviderUnavailable
            }
            ProviderFailureKind::AnswerLost => JobFailureKind::AnswerLost,
            ProviderFailureKind::Unexpected => JobFailureKind::UnexpectedAnswer,
            ProviderFailureKind::Declined => JobFailureKind::Declined,
            ProviderFailureKind::VoiceNotTaken => JobFailureKind::VoiceNotTaken,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown job failure kind: {0}")]
pub struct UnknownJobFailureKind(pub String);

impl FromStr for JobFailureKind {
    type Err = UnknownJobFailureKind;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        JobFailureKind::ALL
            .into_iter()
            .find(|kind| kind.code() == s)
            .ok_or_else(|| UnknownJobFailureKind(s.to_owned()))
    }
}

/// Whether `detail` is that of a write the disk had no room for: the
/// system's error number (its words follow the system's language), or what
/// SQLite and ffmpeg say.
fn says_disk_full(detail: &str) -> bool {
    let of_the_system: &[&str] = if cfg!(windows) {
        &["(os error 112)", "(os error 39)"]
    } else {
        &["(os error 28)"]
    };
    of_the_system
        .iter()
        .chain(&["database or disk is full", "No space left on device"])
        .any(|said| detail.contains(said))
}

/// A failed attempt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {detail}", kind.code())]
pub struct JobFailure {
    pub kind: JobFailureKind,
    /// Technical detail in English, for logs and support.
    pub detail: String,
}

impl JobFailure {
    /// A failure of `kind`. One that would only say that something inside
    /// Bardo, a file or ffmpeg failed says that the disk is full instead,
    /// when the detail does.
    pub fn new(kind: JobFailureKind, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        let vague = matches!(
            kind,
            JobFailureKind::Unexpected | JobFailureKind::Files | JobFailureKind::Media
        );
        let kind = if vague && says_disk_full(&detail) {
            JobFailureKind::DiskFull
        } else {
            kind
        };
        Self { kind, detail }
    }

    pub fn unexpected(detail: impl Into<String>) -> Self {
        Self::new(JobFailureKind::Unexpected, detail)
    }

    /// `self` as the failure of a call `reason` stopped (#549): its kind
    /// says which limit, and a plan limit's reset time is kept at the
    /// head of the detail, where [`JobFailure::resets_at`] reads it back
    /// after a restart too.
    pub fn stopped_by(mut self, reason: crate::LimitReason) -> Self {
        let Some(kind) = JobFailureKind::of_limit(reason) else {
            return self;
        };
        self.kind = kind;
        if let crate::LimitReason::PlanLimit {
            resets_at: Some(at),
        } = reason
            && let Ok(since) = at.duration_since(SystemTime::UNIX_EPOCH)
        {
            self.detail = format!("{RESETS_MARK}{}] {}", since.as_secs(), self.detail);
        }
        self
    }

    /// The same failure, saying which limit of the Google route stopped
    /// it (#578), with the reset time at the head of its detail when the
    /// program gave one.
    pub fn stopped_by_google(mut self, reason: crate::LimitReason) -> Self {
        let Some(kind) = JobFailureKind::of_google_limit(reason) else {
            return self;
        };
        self.kind = kind;
        if let crate::LimitReason::PlanLimit {
            resets_at: Some(at),
        } = reason
            && let Ok(since) = at.duration_since(SystemTime::UNIX_EPOCH)
        {
            self.detail = format!("{RESETS_MARK}{}] {}", since.as_secs(), self.detail);
        }
        self
    }

    /// When the plan limit this failure names resets, when it says.
    pub fn resets_at(&self) -> Option<SystemTime> {
        if !matches!(
            self.kind,
            JobFailureKind::PlanLimit | JobFailureKind::GooglePlanLimit
        ) {
            return None;
        }
        let (seconds, _) = self.detail.strip_prefix(RESETS_MARK)?.split_once(']')?;
        let seconds: u64 = seconds.parse().ok()?;
        SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(seconds))
    }

    /// The detail without the reset time kept at its head, as the jobs
    /// panel shows it.
    pub fn detail_shown(&self) -> &str {
        match self.resets_at() {
            Some(_) => self
                .detail
                .split_once("] ")
                .map_or(self.detail.as_str(), |(_, rest)| rest),
            None => &self.detail,
        }
    }
}

/// What opens a plan limit's detail when its reset time is known:
/// `[resets <unix seconds>] `.
const RESETS_MARK: &str = "[resets ";

/// How often and how patiently a job is retried after transient failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Attempts in total, the first one included.
    pub max_attempts: u32,
    /// Wait after the first failed attempt; each later wait doubles.
    pub first_delay: Duration,
    /// Upper bound for any wait.
    pub max_delay: Duration,
}

impl RetryPolicy {
    /// Wait before the attempt after failed attempt number `failed_attempt`
    /// (1-based): `first_delay`, then doubling, capped at `max_delay`.
    pub fn delay_after(&self, failed_attempt: u32) -> Duration {
        let doublings = failed_attempt.saturating_sub(1).min(31);
        self.first_delay
            .saturating_mul(1 << doublings)
            .min(self.max_delay)
    }
}

impl Default for RetryPolicy {
    /// Four attempts, waiting 5 s, 10 s and 20 s between them.
    fn default() -> Self {
        Self {
            max_attempts: 4,
            first_delay: Duration::from_secs(5),
            max_delay: Duration::from_secs(120),
        }
    }
}

/// An action that does not apply to the job's current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("cannot {action} a job that is {from}")]
pub struct InvalidJobTransition {
    pub from: JobState,
    pub action: &'static str,
}

/// Every stored field of a job, for adapters that rebuild one. `Job::restore`
/// checks that the fields agree with each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRecord {
    pub id: JobId,
    pub owner: ProfileId,
    pub kind: JobKind,
    pub payload: String,
    pub state: JobState,
    pub progress: Progress,
    pub attempts: u32,
    pub checkpoint: Option<String>,
    pub external_handle: Option<String>,
    pub paid_call: Option<String>,
    pub failure: Option<JobFailure>,
    pub retry_at: Option<SystemTime>,
    pub run_at: Option<SystemTime>,
    /// The project, channel and video it is for, as the store found them.
    pub origin: WorkOrigin,
    /// The run ahead that queued it.
    pub run_ahead: Option<RunAheadId>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("stored job is inconsistent: {0}")]
pub struct InconsistentJob(pub &'static str);

/// A unit of long-running work and where it stands. Its fields change only
/// through the transitions below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    id: JobId,
    owner: ProfileId,
    kind: JobKind,
    payload: String,
    state: JobState,
    progress: Progress,
    attempts: u32,
    checkpoint: Option<String>,
    external_handle: Option<String>,
    /// A paid call the run sent and has no answer to yet, in the app's own
    /// format (ADR-0030): a run cut short then, by a close or a crash,
    /// leaves it, and the next run fails the job instead of paying again.
    paid_call: Option<String>,
    failure: Option<JobFailure>,
    retry_at: Option<SystemTime>,
    run_at: Option<SystemTime>,
    /// The project, channel and video it is for, with their names when it
    /// was queued: the store reads them from the payload's `project` (a
    /// video) or `channel` when it first saves the job.
    origin: WorkOrigin,
    /// The run ahead that queued it (#506), so what the run ahead did is
    /// known even when Bardo closed right after queuing the job.
    run_ahead: Option<RunAheadId>,
}

impl Job {
    /// A queued job that has not run yet. The payload is in the format the
    /// kind's handler reads.
    pub fn new(owner: ProfileId, kind: JobKind, payload: impl Into<String>) -> Self {
        Self {
            id: JobId::new(),
            owner,
            kind,
            payload: payload.into(),
            state: JobState::Queued,
            progress: Progress::ZERO,
            attempts: 0,
            checkpoint: None,
            external_handle: None,
            paid_call: None,
            failure: None,
            retry_at: None,
            run_at: None,
            origin: WorkOrigin::default(),
            run_ahead: None,
        }
    }

    /// A queued job that starts no earlier than `at`: a schedule.
    pub fn scheduled(
        owner: ProfileId,
        kind: JobKind,
        payload: impl Into<String>,
        at: SystemTime,
    ) -> Self {
        Self {
            run_at: Some(at),
            ..Self::new(owner, kind, payload)
        }
    }

    /// The job, going on from work already submitted under
    /// `external_handle`: what it took over from a stopped job (#297).
    pub fn going_on_from(self, external_handle: impl Into<String>) -> Self {
        Self {
            external_handle: Some(external_handle.into()),
            ..self
        }
    }

    /// The job, queued by a run ahead.
    pub fn of_run_ahead(self, run: Option<RunAheadId>) -> Self {
        Self {
            run_ahead: run,
            ..self
        }
    }

    /// Rebuilds a stored job, rejecting field combinations no transition
    /// produces (e.g. a failed job without its failure).
    pub fn restore(record: JobRecord) -> Result<Self, InconsistentJob> {
        if record.state == JobState::Failed && record.failure.is_none() {
            return Err(InconsistentJob("a failed job needs its failure"));
        }
        if record.retry_at.is_some() && record.state != JobState::Queued {
            return Err(InconsistentJob("only a queued job waits for a retry"));
        }
        if record.run_at.is_some() && record.state != JobState::Queued {
            return Err(InconsistentJob("only a queued job waits for its time"));
        }
        if record.state == JobState::Done && record.progress != Progress::DONE {
            return Err(InconsistentJob("a done job has full progress"));
        }
        Ok(Self {
            id: record.id,
            owner: record.owner,
            kind: record.kind,
            payload: record.payload,
            state: record.state,
            progress: record.progress,
            attempts: record.attempts,
            checkpoint: record.checkpoint,
            external_handle: record.external_handle,
            paid_call: record.paid_call,
            failure: record.failure,
            retry_at: record.retry_at,
            run_at: record.run_at,
            origin: record.origin,
            run_ahead: record.run_ahead,
        })
    }

    /// The project, channel and video it is for, as the store found them
    /// when the job was queued.
    pub fn origin(&self) -> &WorkOrigin {
        &self.origin
    }

    /// The run ahead that queued it.
    pub fn run_ahead(&self) -> Option<RunAheadId> {
        self.run_ahead
    }

    pub fn id(&self) -> JobId {
        self.id
    }

    pub fn owner(&self) -> ProfileId {
        self.owner
    }

    pub fn kind(&self) -> JobKind {
        self.kind
    }

    pub fn payload(&self) -> &str {
        &self.payload
    }

    pub fn state(&self) -> JobState {
        self.state
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    /// Whether no run ever took it up: nothing of it was sent or paid for.
    pub fn never_ran(&self) -> bool {
        self.attempts() == 0 && self.checkpoint().is_none() && self.failure().is_none()
    }

    /// Attempts started since the job was queued or last retried by hand.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Where the handler resumes from, in the handler's own format.
    pub fn checkpoint(&self) -> Option<&str> {
        self.checkpoint.as_deref()
    }

    /// The provider's id for work submitted outside Bardo, so a resumed job
    /// polls it instead of submitting (and paying) again.
    pub fn external_handle(&self) -> Option<&str> {
        self.external_handle.as_deref()
    }

    /// A paid call a run sent and had no answer to when it was cut short
    /// (`record_paid_call`).
    pub fn paid_call(&self) -> Option<&str> {
        self.paid_call.as_deref()
    }

    /// The last failed attempt: the final error of a failed job, or why a
    /// queued job is waiting for a retry.
    pub fn failure(&self) -> Option<&JobFailure> {
        self.failure.as_ref()
    }

    /// When a queued job may start again after a failed attempt.
    pub fn retry_at(&self) -> Option<SystemTime> {
        self.retry_at
    }

    /// When a queued job starts: its schedule, or the time it waits for
    /// outside Bardo (`defer`). Apart from `retry_at`, which is the backoff
    /// after a failed attempt.
    pub fn run_at(&self) -> Option<SystemTime> {
        self.run_at
    }

    /// Whether the job may start at `now`: queued, past its backoff and its
    /// time.
    pub fn is_due(&self, now: SystemTime) -> bool {
        self.state == JobState::Queued
            && self.retry_at.is_none_or(|at| at <= now)
            && self.run_at.is_none_or(|at| at <= now)
    }

    /// Whether the job is on an automatic retry: an attempt failed and the
    /// queue is to run it again, or is running it. One the user retried
    /// starts over, with no failure.
    pub fn is_retrying(&self) -> bool {
        self.state.is_active() && self.failure.is_some()
    }

    pub fn can_cancel(&self) -> bool {
        self.state.is_active()
    }

    pub fn can_retry(&self) -> bool {
        matches!(self.state, JobState::Failed | JobState::Cancelled)
    }

    /// Starts an attempt. The job must be queued and due.
    pub fn start(&mut self, now: SystemTime) -> Result<(), InvalidJobTransition> {
        if !self.is_due(now) {
            return Err(self.invalid("start"));
        }
        self.state = JobState::Running;
        self.attempts += 1;
        self.retry_at = None;
        self.run_at = None;
        Ok(())
    }

    /// Records progress and, when given, a new checkpoint.
    pub fn record_progress(
        &mut self,
        progress: Progress,
        checkpoint: Option<String>,
    ) -> Result<(), InvalidJobTransition> {
        self.expect_running("record progress of")?;
        self.progress = progress;
        if checkpoint.is_some() {
            self.checkpoint = checkpoint;
        }
        Ok(())
    }

    pub fn record_external_handle(
        &mut self,
        handle: impl Into<String>,
    ) -> Result<(), InvalidJobTransition> {
        self.expect_running("record the external handle of")?;
        self.external_handle = Some(handle.into());
        Ok(())
    }

    /// Keeps what a run saved after it was told to stop: where the next run
    /// resumes from and the provider's handle for work already submitted. A
    /// handler told to stop goes on until its next check, and what it hands
    /// to a provider meanwhile is still paid for, so the next run must find
    /// it. By then the job may be cancelled, or queued again by hand while
    /// that run still stops. Its progress stays as it was. Only for a job
    /// whose run has not returned yet, which the queue knows.
    pub fn keep_from_stopping_run(
        &mut self,
        checkpoint: Option<String>,
        external_handle: Option<String>,
    ) -> Result<(), InvalidJobTransition> {
        if !matches!(
            self.state,
            JobState::Running | JobState::Cancelled | JobState::Queued
        ) {
            return Err(self.invalid("keep what a stopping run saved for"));
        }
        if checkpoint.is_some() {
            self.checkpoint = checkpoint;
        }
        if external_handle.is_some() {
            self.external_handle = external_handle;
        }
        Ok(())
    }

    /// Keeps what is left of a stopped job once another job took over part
    /// of the work it had submitted (#297): what a retry then resumes from.
    pub fn hand_over(
        &mut self,
        external_handle: impl Into<String>,
    ) -> Result<(), InvalidJobTransition> {
        if !self.can_retry() {
            return Err(self.invalid("hand over the work of"));
        }
        self.external_handle = Some(external_handle.into());
        Ok(())
    }

    /// Notes the paid call the run sends now (`Some`), or that its answer
    /// came (`None`). Only a running job notes a call: one cancelled (or
    /// queued again by hand) meanwhile sends nothing new. A note is cleared
    /// for those too, as their run's checkpoint is kept: the call it was
    /// waiting on answered.
    pub fn record_paid_call(&mut self, call: Option<String>) -> Result<(), InvalidJobTransition> {
        let allowed = match call {
            Some(_) => self.state == JobState::Running,
            None => matches!(
                self.state,
                JobState::Running | JobState::Cancelled | JobState::Queued
            ),
        };
        if !allowed {
            return Err(self.invalid("note a paid call of"));
        }
        self.paid_call = call;
        Ok(())
    }

    pub fn complete(&mut self) -> Result<(), InvalidJobTransition> {
        self.expect_running("complete")?;
        self.paid_call = None;
        self.state = JobState::Done;
        self.progress = Progress::DONE;
        self.failure = None;
        Ok(())
    }

    /// Ends the running attempt with `failure`. A transient failure with
    /// attempts left queues the job again after the policy's backoff;
    /// anything else fails it until the user retries.
    pub fn fail_attempt(
        &mut self,
        failure: JobFailure,
        now: SystemTime,
        policy: &RetryPolicy,
    ) -> Result<(), InvalidJobTransition> {
        self.expect_running("fail")?;
        // The run answered for its call, whatever it was.
        self.paid_call = None;
        if failure.kind.is_transient() && self.attempts < policy.max_attempts {
            self.state = JobState::Queued;
            self.retry_at = Some(now + policy.delay_after(self.attempts));
        } else {
            self.state = JobState::Failed;
        }
        self.failure = Some(failure);
        Ok(())
    }

    /// Ends the running attempt without failing it and queues the job again
    /// for `until`: the handler waits on something outside Bardo (a
    /// network's publishing limit) or for its schedule. Its attempts start
    /// over, so a wait never spends the retries of a later failure.
    pub fn defer(&mut self, until: SystemTime) -> Result<(), InvalidJobTransition> {
        self.expect_running("defer")?;
        self.state = JobState::Queued;
        self.attempts = 0;
        self.failure = None;
        self.run_at = Some(until);
        Ok(())
    }

    /// Has a queued job start no earlier than `at` (a new schedule).
    pub fn wait_until(&mut self, at: SystemTime) -> Result<(), InvalidJobTransition> {
        if self.state != JobState::Queued {
            return Err(self.invalid("schedule"));
        }
        self.run_at = Some(at);
        Ok(())
    }

    /// Stops a queued or running job for good. A running handler is told to
    /// stop by the queue; its progress and its end are rejected from then
    /// on, and only what it saves to resume from is kept
    /// (`keep_from_stopping_run`).
    pub fn cancel(&mut self) -> Result<(), InvalidJobTransition> {
        if !self.can_cancel() {
            return Err(self.invalid("cancel"));
        }
        self.state = JobState::Cancelled;
        self.retry_at = None;
        self.run_at = None;
        Ok(())
    }

    /// Queues a failed or cancelled job again with a fresh set of attempts,
    /// to start now. Checkpoint and external handle stay, so it resumes
    /// where it stopped. A paid call left without an answer does not: the
    /// user asks for it again.
    pub fn retry(&mut self) -> Result<(), InvalidJobTransition> {
        if !self.can_retry() {
            return Err(self.invalid("retry"));
        }
        self.paid_call = None;
        self.state = JobState::Queued;
        self.attempts = 0;
        self.failure = None;
        self.retry_at = None;
        self.run_at = None;
        Ok(())
    }

    /// Queues a job whose attempt was cut short by the app closing. The cut
    /// attempt does not count against the retry policy.
    pub fn interrupt(&mut self) -> Result<(), InvalidJobTransition> {
        self.expect_running("interrupt")?;
        self.state = JobState::Queued;
        self.attempts = self.attempts.saturating_sub(1);
        Ok(())
    }

    fn expect_running(&self, action: &'static str) -> Result<(), InvalidJobTransition> {
        if self.state == JobState::Running {
            Ok(())
        } else {
            Err(self.invalid(action))
        }
    }

    fn invalid(&self, action: &'static str) -> InvalidJobTransition {
        InvalidJobTransition {
            from: self.state,
            action,
        }
    }
}

impl From<&Job> for JobRecord {
    fn from(job: &Job) -> Self {
        Self {
            id: job.id,
            owner: job.owner,
            kind: job.kind,
            payload: job.payload.clone(),
            state: job.state,
            progress: job.progress,
            attempts: job.attempts,
            checkpoint: job.checkpoint.clone(),
            external_handle: job.external_handle.clone(),
            paid_call: job.paid_call.clone(),
            failure: job.failure.clone(),
            retry_at: job.retry_at,
            run_at: job.run_at,
            origin: job.origin.clone(),
            run_ahead: job.run_ahead,
        }
    }
}

/// Persistence port for jobs. Shared with the queue's worker threads, so it
/// must be thread-safe.
pub trait JobRepository: Send + Sync {
    /// The owner's jobs, oldest first.
    fn list(&self, owner: ProfileId) -> Result<Vec<Job>, RepositoryError>;

    /// Inserts or updates the job. An adapter shared by several runners
    /// refuses (`JobHeldElsewhere`) a job another runner's live lease holds.
    fn save(&self, job: &Job) -> Result<(), RepositoryError>;

    /// `save` for every one of `jobs`, or for none: a job that takes over
    /// work another submitted (#297). The default saves one by one, in
    /// order, for an adapter without transactions.
    fn save_all(&self, jobs: &[Job]) -> Result<(), RepositoryError> {
        jobs.iter().try_for_each(|job| self.save(job))
    }

    /// When each of the owner's jobs that ended (done, failed or cancelled)
    /// was last saved, which is when it ended. The default knows none.
    fn ended(&self, _owner: ProfileId) -> Result<HashMap<JobId, SystemTime>, RepositoryError> {
        Ok(HashMap::new())
    }

    // Runners (`crate::runner`). The defaults suit an adapter only one
    // runner uses: every lease is its own, and no other runner exists.

    /// The stored job, fresher than a copy another runner may have changed.
    /// `None` when the adapter has no fresher copy than the caller's.
    fn job(&self, _id: JobId) -> Result<Option<Job>, RepositoryError> {
        Ok(None)
    }

    /// Takes the job for this runner until `until`, unless another
    /// runner's lease on it is live at `now`. True when this runner holds
    /// it now.
    fn lease(
        &self,
        _id: JobId,
        _now: SystemTime,
        _until: SystemTime,
    ) -> Result<bool, RepositoryError> {
        Ok(true)
    }

    /// Extends this runner's leases on `ids` until `until`, and returns the
    /// ones it no longer holds (another runner took them).
    fn renew(&self, _ids: &[JobId], _until: SystemTime) -> Result<Vec<JobId>, RepositoryError> {
        Ok(Vec::new())
    }

    /// Gives up this runner's lease on the job, if it holds one.
    fn release(&self, _id: JobId) -> Result<(), RepositoryError> {
        Ok(())
    }

    /// The owner's jobs another runner's live lease holds at `now`.
    fn held_elsewhere(
        &self,
        _owner: ProfileId,
        _now: SystemTime,
    ) -> Result<HashSet<JobId>, RepositoryError> {
        Ok(HashSet::new())
    }

    /// Of `held_elsewhere`, the jobs whose runner said it was leaving
    /// (`leave`) with its handler still busy: that process is gone or on
    /// its way out, and the lease only waits to run out.
    fn left_behind(
        &self,
        _owner: ProfileId,
        _now: SystemTime,
    ) -> Result<HashSet<JobId>, RepositoryError> {
        Ok(HashSet::new())
    }

    /// Says this runner is up, as `role`, since `started_at`.
    fn heartbeat(
        &self,
        _role: RunnerRole,
        _started_at: SystemTime,
        _now: SystemTime,
    ) -> Result<(), RepositoryError> {
        Ok(())
    }

    /// The other runners seen since `since`.
    fn runners(&self, _since: SystemTime) -> Result<Vec<RunnerSeen>, RepositoryError> {
        Ok(Vec::new())
    }

    /// This runner stops: its presence goes.
    fn leave(&self) -> Result<(), RepositoryError> {
        Ok(())
    }

    /// Holds the whole database for this runner until `until`, unless
    /// another runner's hold is live at `now` (a restore, ADR-0010). True
    /// when this runner holds it now; holding again renews it.
    fn hold(&self, _now: SystemTime, _until: SystemTime) -> Result<bool, RepositoryError> {
        Ok(true)
    }

    /// Gives up this runner's hold, if it has one.
    fn release_hold(&self) -> Result<(), RepositoryError> {
        Ok(())
    }

    /// Who holds the database at `now`, if anyone.
    fn holder(&self, _now: SystemTime) -> Result<Option<Holder>, RepositoryError> {
        Ok(None)
    }

    /// Removes any runner's hold: the window's start, as its earlier
    /// session (the only one that holds) is gone.
    fn clear_hold(&self) -> Result<(), RepositoryError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_for_want_of_room_says_the_disk_is_full() {
        let number = if cfg!(windows) { 112 } else { 28 };
        let system = std::io::Error::from_raw_os_error(number).to_string();
        for detail in [
            format!("project file scene.png: {system}"),
            "storage failed: database or disk is full".to_owned(),
            "ffmpeg: Error writing trailer: No space left on device".to_owned(),
        ] {
            for kind in [
                JobFailureKind::Unexpected,
                JobFailureKind::Files,
                JobFailureKind::Media,
            ] {
                let failure = JobFailure::new(kind, detail.clone());
                assert_eq!(failure.kind, JobFailureKind::DiskFull, "{detail}");
                assert_eq!(failure.detail, detail);
            }
        }
        // What a provider says of itself stays the provider's.
        let declined = JobFailure::new(JobFailureKind::RequestFailed, "No space left on device");
        assert_eq!(declined.kind, JobFailureKind::RequestFailed);
        let gone = JobFailure::new(JobFailureKind::Files, "scene.png is not there");
        assert_eq!(gone.kind, JobFailureKind::Files);
    }

    #[test]
    fn a_limit_with_its_reason_fails_the_job_by_that_reason() {
        use crate::LimitReason;
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_785_400);
        let limit = || JobFailure::new(JobFailureKind::LimitReached, "Claude: you hit your limit");
        let plan = limit().stopped_by(LimitReason::PlanLimit {
            resets_at: Some(at),
        });
        assert_eq!(plan.kind, JobFailureKind::PlanLimit);
        assert_eq!(plan.resets_at(), Some(at));
        assert_eq!(plan.detail_shown(), "Claude: you hit your limit");
        // The reset time survives what the database keeps.
        let stored = JobFailure::new(plan.kind.code().parse().unwrap(), plan.detail.clone());
        assert_eq!(stored.resets_at(), Some(at));

        let open = limit().stopped_by(LimitReason::PlanLimit { resets_at: None });
        assert_eq!(open.kind, JobFailureKind::PlanLimit);
        assert_eq!(open.resets_at(), None);
        assert_eq!(open.detail_shown(), open.detail);

        let credits = limit().stopped_by(LimitReason::UsageCreditsRequired);
        assert_eq!(credits.kind, JobFailureKind::PlanCreditsRequired);
        let used_up = limit().stopped_by(LimitReason::CreditsUsedUp);
        assert_eq!(used_up.kind, JobFailureKind::ApiCreditsUsedUp);
        // A rate limit passes by itself: it stays what it was.
        assert_eq!(limit().stopped_by(LimitReason::RateLimit), limit());
        // Another failure that happens to open the same way has no reset.
        let other = JobFailure::new(JobFailureKind::LimitReached, "[resets 12] x");
        assert_eq!(other.resets_at(), None);
        assert_eq!(other.detail_shown(), "[resets 12] x");
    }

    #[test]
    fn a_claude_limit_offers_the_other_route_and_is_never_retried_by_itself() {
        use crate::ClaudeRoute;
        assert_eq!(
            JobFailureKind::PlanLimit.other_route(),
            Some(ClaudeRoute::ApiKey)
        );
        assert_eq!(
            JobFailureKind::PlanCreditsRequired.other_route(),
            Some(ClaudeRoute::ApiKey)
        );
        assert_eq!(
            JobFailureKind::ApiCreditsUsedUp.other_route(),
            Some(ClaudeRoute::Plan)
        );
        assert_eq!(JobFailureKind::LimitReached.other_route(), None);
        for kind in [
            JobFailureKind::PlanLimit,
            JobFailureKind::PlanCreditsRequired,
            JobFailureKind::ApiCreditsUsedUp,
        ] {
            assert!(!kind.is_transient(), "{kind:?}");
        }
    }

    #[test]
    fn the_openai_routes_limits_have_their_own_kinds_and_ways_on() {
        use crate::{ClaudeRoute, LimitReason};
        assert_eq!(
            JobFailureKind::of_openai_limit(LimitReason::RateLimit),
            None
        );
        assert_eq!(
            JobFailureKind::of_openai_limit(LimitReason::CreditsUsedUp),
            Some(JobFailureKind::OpenAiCreditsUsedUp)
        );
        assert_eq!(
            JobFailureKind::of_openai_limit(LimitReason::PlanLimit { resets_at: None }),
            Some(JobFailureKind::ChatGptPlanLimit)
        );
        assert_eq!(
            JobFailureKind::of_openai_limit(LimitReason::PlanCannotTake),
            Some(JobFailureKind::ChatGptPlanCannotTake)
        );
        assert!(LimitReason::PlanCannotTake.is_plan());
        for kind in [
            JobFailureKind::ChatGptPlanLimit,
            JobFailureKind::ChatGptPlanCannotTake,
            JobFailureKind::ChatGptPlanNotOnItsOwn,
        ] {
            assert_eq!(kind.other_route(), Some(ClaudeRoute::ApiKey), "{kind:?}");
            assert!(kind.is_openai_route() && !kind.is_transient(), "{kind:?}");
            assert_eq!(kind.code().parse::<JobFailureKind>(), Ok(kind));
        }
        assert_eq!(
            JobFailureKind::OpenAiCreditsUsedUp.other_route(),
            Some(ClaudeRoute::Plan)
        );
        assert!(!JobFailureKind::PlanLimit.is_openai_route());
        // No reset time is ever read off the ChatGPT plan's limit.
        let failure = JobFailure::new(JobFailureKind::ChatGptPlanLimit, "limit");
        assert_eq!(failure.resets_at(), None);
    }

    #[test]
    fn the_google_routes_failures_name_their_way_on() {
        use crate::{ClaudeRoute, LimitReason};
        assert_eq!(
            JobFailureKind::of_google_limit(LimitReason::RateLimit),
            None
        );
        assert_eq!(
            JobFailureKind::of_google_limit(LimitReason::CreditsUsedUp),
            Some(JobFailureKind::GeminiCreditsUsedUp)
        );
        assert_eq!(
            JobFailureKind::of_google_limit(LimitReason::PlanLimit { resets_at: None }),
            Some(JobFailureKind::GooglePlanLimit)
        );
        assert_eq!(
            JobFailureKind::of_google_limit(LimitReason::PlanCannotTake),
            Some(JobFailureKind::GooglePlanCannotTake)
        );
        for kind in [
            JobFailureKind::GooglePlanLimit,
            JobFailureKind::GooglePlanCannotTake,
        ] {
            assert_eq!(kind.other_route(), Some(ClaudeRoute::ApiKey), "{kind:?}");
        }
        assert_eq!(
            JobFailureKind::GeminiCreditsUsedUp.other_route(),
            Some(ClaudeRoute::Plan)
        );
        for kind in [
            JobFailureKind::GooglePlanLimit,
            JobFailureKind::GooglePlanCannotTake,
            JobFailureKind::GeminiCreditsUsedUp,
        ] {
            assert!(
                kind.is_google_route() && !kind.is_openai_route(),
                "{kind:?}"
            );
            assert!(!kind.is_transient(), "{kind:?}");
            assert_eq!(kind.code().parse::<JobFailureKind>(), Ok(kind));
        }
        // A reset time the program gave rides at the head of the detail.
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000);
        let failure = JobFailure::new(JobFailureKind::LimitReached, "quota").stopped_by_google(
            LimitReason::PlanLimit {
                resets_at: Some(at),
            },
        );
        assert_eq!(failure.kind, JobFailureKind::GooglePlanLimit);
        assert_eq!(failure.resets_at(), Some(at));
        assert_eq!(failure.detail_shown(), "quota");
        let none = JobFailure::new(JobFailureKind::LimitReached, "quota")
            .stopped_by_google(LimitReason::PlanLimit { resets_at: None });
        assert_eq!(none.resets_at(), None);
    }

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)
    }

    fn policy() -> RetryPolicy {
        RetryPolicy {
            max_attempts: 3,
            first_delay: Duration::from_secs(2),
            max_delay: Duration::from_secs(60),
        }
    }

    fn queued() -> Job {
        Job::new(ProfileId::new(), JobKind::Countdown, r#"{"steps":3}"#)
    }

    fn running() -> Job {
        let mut job = queued();
        job.start(now()).unwrap();
        job
    }

    fn transient() -> JobFailure {
        JobFailure::new(JobFailureKind::Simulated, "boom")
    }

    #[test]
    fn a_new_job_is_queued_with_nothing_done() {
        let job = queued();
        assert_eq!(job.state(), JobState::Queued);
        assert_eq!(job.progress(), Progress::ZERO);
        assert_eq!(job.attempts(), 0);
        assert_eq!(job.checkpoint(), None);
        assert!(job.is_due(now()));
    }

    #[test]
    fn starting_runs_the_job_and_counts_the_attempt() {
        let job = running();
        assert_eq!(job.state(), JobState::Running);
        assert_eq!(job.attempts(), 1);
    }

    #[test]
    fn only_a_queued_job_starts() {
        let mut job = running();
        assert_eq!(
            job.start(now()),
            Err(InvalidJobTransition {
                from: JobState::Running,
                action: "start"
            })
        );
        job.complete().unwrap();
        assert!(job.start(now()).is_err());
    }

    #[test]
    fn progress_and_checkpoint_are_recorded_while_running() {
        let mut job = running();
        job.record_progress(Progress::of(1, 3), Some("1".into()))
            .unwrap();
        job.record_progress(Progress::of(2, 3), None).unwrap();
        assert_eq!(job.progress(), Progress::from_permille(666));
        assert_eq!(job.checkpoint(), Some("1"));
    }

    #[test]
    fn progress_is_rejected_unless_running() {
        let mut job = queued();
        assert!(job.record_progress(Progress::DONE, None).is_err());
        assert!(job.record_external_handle("ext-1").is_err());
    }

    #[test]
    fn completing_fills_progress_and_clears_the_last_failure() {
        let mut job = running();
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        job.start(now() + Duration::from_secs(2)).unwrap();
        job.complete().unwrap();
        assert_eq!(job.state(), JobState::Done);
        assert_eq!(job.progress(), Progress::DONE);
        assert_eq!(job.failure(), None);
    }

    #[test]
    fn a_deferred_job_waits_until_its_time_with_its_attempts_back() {
        let mut job = running();
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        job.start(now() + Duration::from_secs(2)).unwrap();
        job.record_progress(Progress::of(1, 2), Some("held".into()))
            .unwrap();
        let until = now() + Duration::from_secs(3600);
        job.defer(until).unwrap();
        assert_eq!(job.state(), JobState::Queued);
        assert_eq!(job.run_at(), Some(until));
        assert_eq!(job.retry_at(), None, "waiting is not a backoff");
        assert_eq!(job.attempts(), 0);
        assert_eq!(job.failure(), None, "waiting is not failing");
        assert_eq!(job.checkpoint(), Some("held"));
        assert!(!job.is_due(until - Duration::from_secs(1)));
        assert!(job.is_due(until));
        assert!(job.defer(until).is_err(), "only a running job");
        let restored = Job::restore(JobRecord::from(&job)).unwrap();
        assert_eq!(restored.run_at(), Some(until));
    }

    #[test]
    fn a_scheduled_job_starts_at_its_time_and_not_before() {
        let at = now() + Duration::from_secs(600);
        let mut job = Job::scheduled(ProfileId::new(), JobKind::Countdown, "{}", at);
        assert_eq!(job.run_at(), Some(at));
        assert!(!job.is_due(at - Duration::from_secs(1)));
        assert!(job.start(now()).is_err(), "too early");
        assert!(job.is_due(at));
        job.start(at).unwrap();
        assert_eq!(job.run_at(), None, "its time came");
    }

    #[test]
    fn a_backoff_and_a_time_both_hold_a_job() {
        let mut job = running();
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        let later = now() + Duration::from_secs(600);
        job.wait_until(later).unwrap();
        assert_eq!(job.retry_at(), Some(now() + Duration::from_secs(2)));
        assert!(
            !job.is_due(now() + Duration::from_secs(2)),
            "its time holds it"
        );
        assert!(job.is_due(later));
    }

    #[test]
    fn only_a_queued_job_gets_a_new_time() {
        let at = now() + Duration::from_secs(60);
        assert!(running().wait_until(at).is_err());
        let mut cancelled = queued();
        cancelled.cancel().unwrap();
        assert!(cancelled.wait_until(at).is_err());
        let mut job = queued();
        job.wait_until(at).unwrap();
        assert_eq!(job.run_at(), Some(at));
    }

    #[test]
    fn cancel_and_retry_drop_the_time_a_job_waited_for() {
        let at = now() + Duration::from_secs(600);
        let mut job = Job::scheduled(ProfileId::new(), JobKind::Countdown, "{}", at);
        job.cancel().unwrap();
        assert_eq!(job.run_at(), None);
        job.retry().unwrap();
        assert!(job.is_due(now()), "a retry starts now");
    }

    #[test]
    fn a_transient_failure_queues_a_retry_after_the_backoff() {
        let mut job = running();
        job.fail_attempt(transient(), now(), &policy()).unwrap();

        assert_eq!(job.state(), JobState::Queued);
        assert_eq!(job.retry_at(), Some(now() + Duration::from_secs(2)));
        assert_eq!(job.failure(), Some(&transient()));
        assert!(!job.is_due(now() + Duration::from_secs(1)));
        assert!(job.is_due(now() + Duration::from_secs(2)));
        assert!(job.start(now()).is_err());
    }

    #[test]
    fn backoff_doubles_until_attempts_run_out_then_the_job_fails() {
        let policy = policy();
        let mut job = running();
        let mut at = now();
        let mut waits = Vec::new();
        while job.state() == JobState::Running {
            job.fail_attempt(transient(), at, &policy).unwrap();
            if let Some(retry_at) = job.retry_at() {
                waits.push(retry_at.duration_since(at).unwrap());
                at = retry_at;
                job.start(at).unwrap();
            }
        }
        assert_eq!(waits, [Duration::from_secs(2), Duration::from_secs(4)]);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 3);
        assert_eq!(job.failure(), Some(&transient()));
        assert_eq!(job.retry_at(), None);
    }

    #[test]
    fn an_unexpected_failure_is_not_retried() {
        let mut job = running();
        job.fail_attempt(JobFailure::unexpected("panic"), now(), &policy())
            .unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.retry_at(), None);
    }

    #[test]
    fn delay_is_capped() {
        let policy = RetryPolicy {
            max_attempts: 100,
            first_delay: Duration::from_secs(5),
            max_delay: Duration::from_secs(30),
        };
        assert_eq!(policy.delay_after(1), Duration::from_secs(5));
        assert_eq!(policy.delay_after(3), Duration::from_secs(20));
        assert_eq!(policy.delay_after(4), Duration::from_secs(30));
        assert_eq!(policy.delay_after(90), Duration::from_secs(30));
    }

    #[test]
    fn queued_and_running_jobs_can_be_cancelled() {
        let mut job = queued();
        job.cancel().unwrap();
        assert_eq!(job.state(), JobState::Cancelled);

        let mut job = running();
        job.cancel().unwrap();
        assert_eq!(job.state(), JobState::Cancelled);
    }

    #[test]
    fn a_job_waiting_for_a_retry_can_be_cancelled() {
        let mut job = running();
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        job.cancel().unwrap();
        assert_eq!(job.state(), JobState::Cancelled);
        assert_eq!(job.retry_at(), None);
    }

    #[test]
    fn a_cancelled_job_ignores_late_reports_from_its_handler() {
        let mut job = running();
        job.cancel().unwrap();
        assert!(job.record_progress(Progress::DONE, None).is_err());
        assert!(job.complete().is_err());
        assert!(job.fail_attempt(transient(), now(), &policy()).is_err());
        assert_eq!(job.state(), JobState::Cancelled);
    }

    #[test]
    fn a_cancelled_job_keeps_what_its_stopping_run_saved() {
        let mut job = running();
        job.record_progress(Progress::of(1, 3), Some("1".into()))
            .unwrap();
        job.cancel().unwrap();
        assert!(job.record_external_handle("request-7").is_err());

        job.keep_from_stopping_run(None, Some("request-7".into()))
            .unwrap();
        job.keep_from_stopping_run(Some("2".into()), None).unwrap();

        assert_eq!(job.state(), JobState::Cancelled);
        assert_eq!(job.external_handle(), Some("request-7"));
        assert_eq!(job.checkpoint(), Some("2"));
        assert_eq!(job.progress(), Progress::of(1, 3));
    }

    #[test]
    fn a_job_queued_again_while_its_run_stops_keeps_what_that_run_saved() {
        let mut job = running();
        job.cancel().unwrap();
        job.retry().unwrap();

        job.keep_from_stopping_run(Some("2".into()), Some("request-7".into()))
            .unwrap();

        assert_eq!(job.state(), JobState::Queued);
        assert_eq!(job.attempts(), 0);
        assert_eq!(job.external_handle(), Some("request-7"));
        assert_eq!(job.checkpoint(), Some("2"));
        assert!(job.is_due(now()));
    }

    #[test]
    fn an_ended_job_keeps_nothing_more() {
        let mut done = running();
        done.record_external_handle("request-7").unwrap();
        done.complete().unwrap();
        assert_eq!(
            done.keep_from_stopping_run(Some("2".into()), Some("request-8".into())),
            Err(InvalidJobTransition {
                from: JobState::Done,
                action: "keep what a stopping run saved for"
            })
        );
        assert_eq!(done.external_handle(), Some("request-7"));
        assert_eq!(done.checkpoint(), None);

        let mut failed = running();
        failed
            .fail_attempt(JobFailure::unexpected("boom"), now(), &policy())
            .unwrap();
        assert!(
            failed
                .keep_from_stopping_run(None, Some("request-8".into()))
                .is_err()
        );
        assert_eq!(failed.external_handle(), None);
    }

    #[test]
    fn finished_jobs_cannot_be_cancelled() {
        let mut job = running();
        job.complete().unwrap();
        assert!(!job.can_cancel());
        assert!(job.cancel().is_err());
    }

    #[test]
    fn only_a_stopped_job_hands_its_work_over() {
        let mut job = queued().going_on_from("req-1,req-2");
        assert_eq!(job.external_handle(), Some("req-1,req-2"));
        assert!(job.hand_over("req-2").is_err());
        job.cancel().unwrap();
        job.hand_over("req-2").unwrap();
        assert_eq!(job.external_handle(), Some("req-2"));
        assert_eq!(job.state(), JobState::Cancelled);
    }

    #[test]
    fn retry_requeues_failed_and_cancelled_jobs_with_fresh_attempts() {
        let mut failed = running();
        failed
            .record_progress(Progress::of(1, 2), Some("1".into()))
            .unwrap();
        failed
            .fail_attempt(JobFailure::unexpected("x"), now(), &policy())
            .unwrap();
        failed.retry().unwrap();
        assert_eq!(failed.state(), JobState::Queued);
        assert_eq!(failed.attempts(), 0);
        assert_eq!(failed.failure(), None);
        assert!(failed.is_due(now()));
        assert_eq!(failed.checkpoint(), Some("1"), "resumes where it stopped");

        let mut cancelled = queued();
        cancelled.cancel().unwrap();
        cancelled.retry().unwrap();
        assert_eq!(cancelled.state(), JobState::Queued);
    }

    #[test]
    fn active_and_done_jobs_cannot_be_retried() {
        assert!(queued().retry().is_err());
        assert!(running().retry().is_err());
        let mut done = running();
        done.complete().unwrap();
        assert!(!done.can_retry());
        assert!(done.retry().is_err());
    }

    #[test]
    fn an_interrupted_job_is_queued_again_without_using_an_attempt() {
        let mut job = running();
        job.record_progress(Progress::of(1, 3), Some("1".into()))
            .unwrap();
        job.record_external_handle("ext-42").unwrap();
        job.interrupt().unwrap();

        assert_eq!(job.state(), JobState::Queued);
        assert_eq!(job.attempts(), 0);
        assert_eq!(job.checkpoint(), Some("1"));
        assert_eq!(job.external_handle(), Some("ext-42"));
        assert!(job.is_due(now()));
    }

    #[test]
    fn only_running_jobs_are_interrupted() {
        assert!(queued().interrupt().is_err());
    }

    #[test]
    fn progress_of_counts_and_clamps() {
        assert_eq!(Progress::of(0, 4), Progress::ZERO);
        assert_eq!(Progress::of(1, 4).permille(), 250);
        assert_eq!(Progress::of(1, 3).percent(), 33);
        assert_eq!(Progress::of(5, 4), Progress::DONE);
        assert_eq!(Progress::of(0, 0), Progress::DONE);
        assert_eq!(Progress::from_permille(5000), Progress::DONE);
    }

    #[test]
    fn codes_round_trip() {
        for kind in JobKind::ALL {
            assert_eq!(kind.code().parse(), Ok(kind));
        }
        for state in JobState::ALL {
            assert_eq!(state.code().parse(), Ok(state));
        }
        for kind in JobFailureKind::ALL {
            assert_eq!(kind.code().parse(), Ok(kind));
        }
        assert!("rendering".parse::<JobState>().is_err());
    }

    #[test]
    fn only_outages_among_provider_failures_are_retried() {
        let retried: Vec<_> = [
            ProviderFailureKind::Rejected,
            ProviderFailureKind::NotAllowed,
            ProviderFailureKind::LimitReached,
            ProviderFailureKind::ProviderDown,
            ProviderFailureKind::Unreachable,
            ProviderFailureKind::AnswerLost,
            ProviderFailureKind::Unexpected,
            ProviderFailureKind::Declined,
        ]
        .into_iter()
        .filter(|&kind| JobFailureKind::from(kind).is_transient())
        .collect();
        assert_eq!(
            retried,
            [
                ProviderFailureKind::ProviderDown,
                ProviderFailureKind::Unreachable
            ]
        );
        assert!(!JobFailureKind::MissingKey.is_transient());
    }

    #[test]
    fn a_job_is_retrying_only_until_its_automatic_attempts_end() {
        let mut job = running();
        assert!(!job.is_retrying(), "nothing failed yet");
        for _ in 1..policy().max_attempts {
            job.fail_attempt(transient(), now(), &policy()).unwrap();
            assert!(job.is_retrying(), "waits for its retry");
            job.start(job.retry_at().unwrap()).unwrap();
            assert!(job.is_retrying(), "runs its retry");
        }
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert!(!job.is_retrying(), "failed for good");
        job.retry().unwrap();
        assert!(!job.is_retrying(), "the user's retry starts over");
    }

    #[test]
    fn a_lost_answer_ends_the_job_at_once() {
        // The provider may have done and billed the work: asking again is
        // the user's call, not the queue's.
        assert_eq!(
            JobFailureKind::from(ProviderFailureKind::AnswerLost),
            JobFailureKind::AnswerLost
        );
        let mut job = running();
        job.fail_attempt(
            JobFailure::new(JobFailureKind::AnswerLost, "timed out"),
            now(),
            &policy(),
        )
        .unwrap();
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1);
    }

    #[test]
    fn a_job_round_trips_through_its_record() {
        let mut job = running();
        job.record_progress(Progress::of(1, 3), Some("1".into()))
            .unwrap();
        job.fail_attempt(transient(), now(), &policy()).unwrap();
        assert_eq!(Job::restore(JobRecord::from(&job)), Ok(job));
    }

    #[test]
    fn a_paid_call_left_by_a_cut_short_run_stays_until_the_job_ends_or_is_retried() {
        let mut job = running();
        job.record_paid_call(Some("script".into())).unwrap();
        job.interrupt().unwrap();
        assert_eq!(job.paid_call(), Some("script"), "the next run must see it");
        let restored = Job::restore(JobRecord::from(&job)).unwrap();
        assert_eq!(restored.paid_call(), Some("script"));

        job.start(now()).unwrap();
        job.fail_attempt(
            JobFailure::new(JobFailureKind::AnswerLost, "closed"),
            now(),
            &policy(),
        )
        .unwrap();
        assert_eq!(job.paid_call(), None, "the failure answers for it");

        let mut cancelled = running();
        cancelled.record_paid_call(Some("plan".into())).unwrap();
        cancelled.cancel().unwrap();
        assert!(
            cancelled.record_paid_call(Some("plan 2".into())).is_err(),
            "a cancelled job sends nothing new"
        );
        assert_eq!(cancelled.paid_call(), Some("plan"));
        cancelled.retry().unwrap();
        assert_eq!(cancelled.paid_call(), None, "a retry asks again");

        let mut answered = running();
        answered.record_paid_call(Some("plan".into())).unwrap();
        answered.cancel().unwrap();
        answered.record_paid_call(None).unwrap();
        assert_eq!(answered.paid_call(), None, "its call answered meanwhile");

        let mut done = running();
        done.record_paid_call(Some("image".into())).unwrap();
        done.record_paid_call(None).unwrap();
        done.record_paid_call(Some("image 2".into())).unwrap();
        done.complete().unwrap();
        assert_eq!(done.paid_call(), None);
        assert!(done.record_paid_call(Some("late".into())).is_err());
    }

    #[test]
    fn inconsistent_records_are_rejected() {
        let base = JobRecord::from(&queued());
        let failed_without_failure = JobRecord {
            state: JobState::Failed,
            ..base.clone()
        };
        let running_with_retry = JobRecord {
            state: JobState::Running,
            retry_at: Some(now()),
            ..base.clone()
        };
        let done_halfway = JobRecord {
            state: JobState::Done,
            progress: Progress::of(1, 2),
            ..base.clone()
        };
        let running_with_time = JobRecord {
            state: JobState::Running,
            run_at: Some(now()),
            ..base
        };
        for record in [
            failed_without_failure,
            running_with_retry,
            done_halfway,
            running_with_time,
        ] {
            assert!(Job::restore(record).is_err());
        }
    }
}
