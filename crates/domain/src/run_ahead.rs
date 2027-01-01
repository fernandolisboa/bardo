//! Running a video ahead (ADR-0058, `docs/spec/run-ahead.md`): Bardo takes
//! the video's next steps by itself, up to a last stage the user chose, on
//! risks the user accepted.
//!
//! What comes next is decided here, from the video's next step and from how
//! the steps the run ahead took ended ([`RunAheadChoices::decide`]). It is
//! read from the video and its jobs each time, never from what the run
//! ahead remembers having wanted, so closing Bardo between two steps takes
//! nothing twice (ADR-0030).

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    BlockedNetwork, CandidateId, CandidateState, ChannelId, DossierEntryId, GenerationId, JobId,
    KeyOf, Marks, MediaAssetId, MediaCandidate, NarrationId, Network, NetworkAccountId, ProfileId,
    ProjectId, PublicationId, RenderId, RepositoryError, ResearchDepth, ScenePlanId, Stage,
    StepKind, ThumbnailDesign, VideoProjectId, Visibility,
};

uuid_id!(
    /// Identifies one run ahead of a video.
    RunAheadId
);

/// The version of the risk statement the run form shows. A tick is kept
/// with it: a statement that says something else takes a new number, and
/// asks again.
pub const RISK_STATEMENT: u32 = 4;

/// The version of the posting statement, which has a tick of its own.
pub const POSTING_STATEMENT: u32 = 1;

/// The networks a run ahead posts to, once the user ticks them. X asks an
/// app to show exactly what it will publish before each post, and what a
/// run ahead writes nobody has read; Kick takes no uploads.
pub const POSTING_NETWORKS: [Network; 3] =
    [Network::YouTube, Network::InstagramReels, Network::TikTok];

/// The stages a run ahead may be asked to go through, in order. The cut is
/// built from the scenes by itself, so Edit is not one to stop at.
pub const LAST_STAGES: [Stage; 7] = [
    Stage::Dossier,
    Stage::Script,
    Stage::Narration,
    Stage::Scenes,
    Stage::Clips,
    Stage::Render,
    Stage::Publish,
];

/// Whether `stage` comes after `other` in a video.
fn after(stage: Stage, other: Stage) -> bool {
    let place = |wanted: Stage| Stage::ALL.iter().position(|stage| *stage == wanted);
    place(stage) > place(other)
}

/// The last stages offered to a video whose next step is at `next`: the
/// stage it is at and the ones after it. With `dossier`, what comes before
/// the script may still be asked for, so a video about to write its script
/// can stop at its dossier.
pub fn last_stages_from(next: Stage, dossier: bool) -> Vec<Stage> {
    LAST_STAGES
        .into_iter()
        .filter(|stage| match stage {
            Stage::Dossier => dossier && !after(next, Stage::Script),
            stage => !after(next, *stage),
        })
        .collect()
}

/// What the user chose in the run form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunAheadChoices {
    /// The stage it goes through, included.
    pub last: Stage,
    /// *Research the topic first*.
    pub research: bool,
    pub depth: ResearchDepth,
    /// *Write the story bible*: only while the video uses *Fiction*.
    pub bible: bool,
    /// *Use found media* (#512): only with a research, whose terms it
    /// searches the media banks with.
    pub found_media: bool,
    /// The marks a dossier it starts has.
    pub marks: Marks,
    /// *Halt when the script has flagged statements*.
    pub halt_on_flags: bool,
    /// *Carry on to finals*, where the channel asks for drafts first
    /// (#604): each draft it accepted is finished. Off, it stops at the
    /// drafts.
    pub finals: bool,
    /// *Compose the music* (#865), for a video that would be rendered with
    /// none.
    pub music: bool,
    /// *Make the thumbnail* (#865), for a long video exported to YouTube
    /// with none saved.
    pub thumbnail: bool,
    /// How each network's post goes, once the user ticks its account. Which
    /// accounts they ticked is not here: that is never remembered.
    pub posting: PostSettings,
}

/// How a run ahead posts to YouTube: what its upload review would ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YouTubePost {
    /// `None` for the account's default.
    pub visibility: Option<Visibility>,
    /// When it is public; `None` once it is processed.
    pub at: Option<SystemTime>,
    pub made_for_kids: bool,
    /// The saved thumbnail goes with it.
    pub thumbnail: bool,
}

impl Default for YouTubePost {
    fn default() -> Self {
        Self {
            visibility: None,
            at: None,
            made_for_kids: false,
            thumbnail: true,
        }
    }
}

/// How a run ahead posts a Reel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReelPost {
    pub at: Option<SystemTime>,
    /// *Also show in Feed*.
    pub feed: bool,
    /// The frame its cover shows, from the start.
    pub cover: Duration,
}

impl Default for ReelPost {
    fn default() -> Self {
        Self {
            at: None,
            feed: true,
            cover: Duration::ZERO,
        }
    }
}

/// The settings of the posts, by network. A TikTok draft has none: its
/// creator finishes it in the TikTok app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PostSettings {
    pub youtube: YouTubePost,
    pub reel: ReelPost,
}

impl PostSettings {
    /// When the post on `network` is public, where it waits for a time.
    pub fn at(&self, network: Network) -> Option<SystemTime> {
        match network {
            Network::YouTube => self.youtube.at,
            Network::InstagramReels => self.reel.at,
            _ => None,
        }
    }
}

impl Default for RunAheadChoices {
    fn default() -> Self {
        Self {
            last: Stage::Render,
            research: false,
            depth: ResearchDepth::default(),
            bible: false,
            found_media: false,
            marks: Marks::default(),
            halt_on_flags: true,
            finals: false,
            music: true,
            thumbnail: true,
            posting: PostSettings::default(),
        }
    }
}

/// The choices as stored and as a settings file carries them. What is
/// missing, or a newer Bardo wrote, reads as what a first run ahead starts
/// with, so a later choice needs no migration.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct StoredChoices {
    last: Option<String>,
    research: Option<bool>,
    depth: Option<String>,
    bible: Option<bool>,
    found_media: Option<bool>,
    marks: Option<String>,
    halt_on_flags: Option<bool>,
    finals: Option<bool>,
    music: Option<bool>,
    thumbnail: Option<bool>,
    youtube_visibility: Option<String>,
    /// Milliseconds since 1970.
    youtube_at: Option<u64>,
    youtube_kids: Option<bool>,
    youtube_thumbnail: Option<bool>,
    reel_at: Option<u64>,
    reel_feed: Option<bool>,
    reel_cover_ms: Option<u64>,
}

fn millis(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// `None` for a time no clock holds.
fn from_millis(at: u64) -> Option<SystemTime> {
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(at))
}

impl RunAheadChoices {
    /// Whether there is something to research: a dossier of nothing but
    /// fiction has nothing.
    pub fn can_research(&self) -> bool {
        self.marks.fact || self.marks.myth
    }

    /// Whether there is a story to write a bible of.
    pub fn can_write_bible(&self) -> bool {
        self.marks.fiction
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&StoredChoices {
            last: Some(self.last.code().to_owned()),
            research: Some(self.research),
            depth: Some(self.depth.code().to_owned()),
            bible: Some(self.bible),
            found_media: Some(self.found_media),
            marks: Some(self.marks.codes()),
            halt_on_flags: Some(self.halt_on_flags),
            finals: Some(self.finals),
            music: Some(self.music),
            thumbnail: Some(self.thumbnail),
            youtube_visibility: self
                .posting
                .youtube
                .visibility
                .map(|visibility| visibility.code().to_owned()),
            youtube_at: self.posting.youtube.at.map(millis),
            youtube_kids: Some(self.posting.youtube.made_for_kids),
            youtube_thumbnail: Some(self.posting.youtube.thumbnail),
            reel_at: self.posting.reel.at.map(millis),
            reel_feed: Some(self.posting.reel.feed),
            reel_cover_ms: Some(self.posting.reel.cover.as_millis() as u64),
        })
        .expect("choices become JSON")
    }

    /// The choices a form starts with: what is missing is as in a first run
    /// ahead.
    pub fn from_json(json: &str) -> Self {
        Self::restored(serde_json::from_str(json).unwrap_or_default())
    }

    /// The choices of a run ahead that started already: it pays for nothing
    /// its form did not ask about, so what came later and starts on is off.
    pub fn of_run_json(json: &str) -> Self {
        let stored: StoredChoices = serde_json::from_str(json).unwrap_or_default();
        Self::restored(StoredChoices {
            music: Some(stored.music.unwrap_or(false)),
            thumbnail: Some(stored.thumbnail.unwrap_or(false)),
            ..stored
        })
    }

    fn restored(stored: StoredChoices) -> Self {
        let first = Self::default();
        Self {
            last: stored
                .last
                .as_deref()
                .and_then(Stage::from_code)
                .filter(|stage| LAST_STAGES.contains(stage))
                .unwrap_or(first.last),
            research: stored.research.unwrap_or(first.research),
            depth: stored
                .depth
                .as_deref()
                .map(ResearchDepth::from_code_or_default)
                .unwrap_or(first.depth),
            bible: stored.bible.unwrap_or(first.bible),
            found_media: stored.found_media.unwrap_or(first.found_media),
            marks: stored
                .marks
                .as_deref()
                .map(Marks::from_codes)
                .unwrap_or(first.marks),
            halt_on_flags: stored.halt_on_flags.unwrap_or(first.halt_on_flags),
            finals: stored.finals.unwrap_or(first.finals),
            music: stored.music.unwrap_or(first.music),
            thumbnail: stored.thumbnail.unwrap_or(first.thumbnail),
            posting: PostSettings {
                youtube: YouTubePost {
                    visibility: stored
                        .youtube_visibility
                        .and_then(|visibility| visibility.parse().ok()),
                    at: stored.youtube_at.and_then(from_millis),
                    made_for_kids: stored
                        .youtube_kids
                        .unwrap_or(first.posting.youtube.made_for_kids),
                    thumbnail: stored
                        .youtube_thumbnail
                        .unwrap_or(first.posting.youtube.thumbnail),
                },
                reel: ReelPost {
                    at: stored.reel_at.and_then(from_millis),
                    feed: stored.reel_feed.unwrap_or(first.posting.reel.feed),
                    cover: stored
                        .reel_cover_ms
                        .map_or(first.posting.reel.cover, Duration::from_millis),
                },
            },
        }
    }
}

/// The tick under the risk statement: when, and under which version of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedRisks {
    pub at: SystemTime,
    pub statement: u32,
}

/// An account the user ticked for posting, as the form named it. An account
/// connected elsewhere since is not the one they agreed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostTo {
    #[serde(with = "network_code")]
    pub network: Network,
    #[serde(with = "account_text")]
    pub account: NetworkAccountId,
    /// The connected channel's name on the network.
    pub channel: String,
    /// And its id there.
    pub destination: String,
}

/// An account a run ahead did not post to, and the code of why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostLeftOut {
    #[serde(with = "network_code")]
    pub network: Network,
    pub why: String,
}

impl PostLeftOut {
    /// The time chosen for it went by.
    pub const PAST: &str = "past";
    /// The network has a post of the video already.
    pub const POSTED: &str = "posted";

    /// Whether going on would leave it out again whatever the user does:
    /// what was chosen for it stays with the run ahead.
    fn is_over(&self) -> bool {
        [Self::PAST, Self::POSTED].contains(&self.why.as_str())
    }
}

/// What the user accepted in the tick under the posting statement: the
/// accounts it named, when, and under which version of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPosting {
    pub accepted: AcceptedRisks,
    pub accounts: Vec<PostTo>,
    /// Those something kept from going since it last went on.
    pub left_out: Vec<PostLeftOut>,
}

#[derive(Serialize, Deserialize)]
struct StoredPosting {
    accepted_at: u64,
    statement: u32,
    accounts: Vec<PostTo>,
    #[serde(default)]
    left_out: Vec<PostLeftOut>,
}

impl RunPosting {
    pub fn to_json(&self) -> String {
        serde_json::to_string(&StoredPosting {
            accepted_at: millis(self.accepted.at),
            statement: self.accepted.statement,
            accounts: self.accounts.clone(),
            left_out: self.left_out.clone(),
        })
        .expect("a posting becomes JSON")
    }

    /// One that does not read is none: nothing is posted on a tick nobody
    /// can tell the accounts of.
    pub fn from_json(json: &str) -> Option<Self> {
        let stored: StoredPosting = serde_json::from_str(json).ok()?;
        Some(Self {
            accepted: AcceptedRisks {
                at: from_millis(stored.accepted_at)?,
                statement: stored.statement,
            },
            accounts: stored.accounts,
            left_out: stored.left_out,
        })
    }
}

/// A step a run ahead takes, without the things it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStepKind {
    /// Research the topic, at the chosen depth.
    Research,
    /// Write the story bible.
    StoryBible,
    /// Confirm the entries its own jobs wrote.
    ConfirmEntries,
    /// Search the media banks with the dossier's terms.
    SearchMedia,
    /// Review the candidates its own search added.
    ReviewMedia,
    /// Approve those that pass, and download their files.
    ApproveMedia,
    WriteScript,
    /// Record the narration, with the video's narrator.
    RecordNarration,
    PlanScenes,
    /// Place a version's scenes on its narration.
    PlaceScenes,
    /// Write the custom scenes that have no page (#741).
    WriteCustomScenes,
    /// Film them again, when it did not start by itself or was stopped.
    FilmScenes,
    /// Have Blender draw the 3D scenes (#735), where a graphics card does.
    DrawThreeD,
    /// Draw the scenes with no picture, portraits first.
    DrawImages,
    /// Accept the clips its own clip jobs made.
    AcceptClips,
    /// Animate the scenes the production mode animates.
    AnimateClips,
    /// Make the finals of the drafts it accepted.
    MakeFinals,
    /// Write the prompt the music is composed from (#865).
    WriteMusicPrompt,
    /// Compose the music, as long as the narration.
    ComposeMusic,
    /// Put the track it composed in the cut, under the voice.
    PlaceMusic,
    /// Render the cut's files, or go on with a render that stopped.
    Render,
    /// Write every network's post text.
    WritePosts,
    /// Write the thumbnail's text and what its background is drawn from
    /// (#865).
    WriteThumbnail,
    /// Draw the thumbnail's background.
    DrawThumbnail,
    /// Make the thumbnail's picture, which goes with YouTube's post.
    SaveThumbnail,
    /// Export the files with their posts. Nothing is posted.
    Export,
    /// Upload or schedule the video to the accounts the user ticked.
    Post,
}

impl RunStepKind {
    pub const ALL: [RunStepKind; 27] = [
        RunStepKind::Research,
        RunStepKind::StoryBible,
        RunStepKind::ConfirmEntries,
        RunStepKind::SearchMedia,
        RunStepKind::ReviewMedia,
        RunStepKind::ApproveMedia,
        RunStepKind::WriteScript,
        RunStepKind::RecordNarration,
        RunStepKind::PlanScenes,
        RunStepKind::PlaceScenes,
        RunStepKind::WriteCustomScenes,
        RunStepKind::FilmScenes,
        RunStepKind::DrawThreeD,
        RunStepKind::DrawImages,
        RunStepKind::AcceptClips,
        RunStepKind::AnimateClips,
        RunStepKind::MakeFinals,
        RunStepKind::WriteMusicPrompt,
        RunStepKind::ComposeMusic,
        RunStepKind::PlaceMusic,
        RunStepKind::Render,
        RunStepKind::WritePosts,
        RunStepKind::WriteThumbnail,
        RunStepKind::DrawThumbnail,
        RunStepKind::SaveThumbnail,
        RunStepKind::Export,
        RunStepKind::Post,
    ];

    pub fn code(self) -> &'static str {
        match self {
            RunStepKind::Research => "research",
            RunStepKind::StoryBible => "story_bible",
            RunStepKind::ConfirmEntries => "confirm_entries",
            RunStepKind::SearchMedia => "search_media",
            RunStepKind::ReviewMedia => "review_media",
            RunStepKind::ApproveMedia => "approve_media",
            RunStepKind::WriteScript => "write_script",
            RunStepKind::RecordNarration => "record_narration",
            RunStepKind::PlanScenes => "plan_scenes",
            RunStepKind::PlaceScenes => "place_scenes",
            RunStepKind::WriteCustomScenes => "write_custom_scenes",
            RunStepKind::FilmScenes => "film_scenes",
            RunStepKind::DrawThreeD => "draw_three_d",
            RunStepKind::DrawImages => "draw_images",
            RunStepKind::AcceptClips => "accept_clips",
            RunStepKind::AnimateClips => "animate_clips",
            RunStepKind::MakeFinals => "make_finals",
            RunStepKind::WriteMusicPrompt => "write_music_prompt",
            RunStepKind::ComposeMusic => "compose_music",
            RunStepKind::PlaceMusic => "place_music",
            RunStepKind::Render => "render",
            RunStepKind::WritePosts => "write_posts",
            RunStepKind::WriteThumbnail => "write_thumbnail",
            RunStepKind::DrawThumbnail => "draw_thumbnail",
            RunStepKind::SaveThumbnail => "save_thumbnail",
            RunStepKind::Export => "export",
            RunStepKind::Post => "post",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.code() == code)
    }

    /// Whether the video does without it: a run ahead tries it once, and
    /// *Continue* goes on without what a failed one would have made.
    pub fn is_optional(self) -> bool {
        matches!(
            self,
            RunStepKind::Research
                | RunStepKind::StoryBible
                | RunStepKind::SearchMedia
                | RunStepKind::ReviewMedia
        ) || self.is_of_music()
            || self.is_of_thumbnail()
    }

    pub fn is_of_music(self) -> bool {
        matches!(
            self,
            RunStepKind::WriteMusicPrompt | RunStepKind::ComposeMusic | RunStepKind::PlaceMusic
        )
    }

    pub fn is_of_thumbnail(self) -> bool {
        matches!(
            self,
            RunStepKind::WriteThumbnail | RunStepKind::DrawThumbnail | RunStepKind::SaveThumbnail
        )
    }

    /// The stage it is taken in.
    pub fn stage(self) -> Stage {
        match self {
            RunStepKind::Research
            | RunStepKind::StoryBible
            | RunStepKind::ConfirmEntries
            | RunStepKind::SearchMedia
            | RunStepKind::ReviewMedia
            | RunStepKind::ApproveMedia => Stage::Dossier,
            RunStepKind::WriteScript => Stage::Script,
            RunStepKind::RecordNarration => Stage::Narration,
            RunStepKind::PlanScenes
            | RunStepKind::PlaceScenes
            | RunStepKind::WriteCustomScenes
            | RunStepKind::FilmScenes
            | RunStepKind::DrawThreeD
            | RunStepKind::DrawImages => Stage::Scenes,
            RunStepKind::AcceptClips | RunStepKind::AnimateClips | RunStepKind::MakeFinals => {
                Stage::Clips
            }
            // The last thing the cut gets before it is rendered.
            RunStepKind::WriteMusicPrompt
            | RunStepKind::ComposeMusic
            | RunStepKind::PlaceMusic
            | RunStepKind::Render => Stage::Render,
            RunStepKind::WritePosts
            | RunStepKind::WriteThumbnail
            | RunStepKind::DrawThumbnail
            | RunStepKind::SaveThumbnail
            | RunStepKind::Export
            | RunStepKind::Post => Stage::Publish,
        }
    }
}

/// A scene of a plan, as a step names it. Another plan's scene is another
/// thing, at the same place or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneToMake {
    pub plan: ScenePlanId,
    pub index: usize,
}

/// A file of the video to render: whose it is, and the cut it shows. The
/// same file of a cut changed since is another thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileToRender {
    pub account: NetworkAccountId,
    /// The fingerprint a render of it records ([`crate::Render::cut`]).
    pub cut: String,
}

/// What a run ahead reads of the video's render, once that is its step.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenderFacts {
    /// What keeps every file from being rendered.
    pub held: Option<RenderHold>,
    /// The files to render that no gate is known to block.
    pub files: Vec<FileToRender>,
    /// How many others a gate blocks.
    pub blocked: usize,
    /// How many files show the cut as it is.
    pub current: usize,
    /// The files of a render of its own that stopped halfway and still fits
    /// the cut: it goes on from the ones it finished.
    pub stopped: Vec<FileToRender>,
}

/// A network's export to make: its file and its post as they are now. The
/// same network with either changed since is another thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileToExport {
    pub network: Network,
    /// The fingerprint of the file and the post.
    pub made_of: String,
}

/// What a run ahead reads of the video's posts and exports, for the
/// networks whose file shows the cut as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExportFacts {
    /// None of them has a post text: writing them replaces nothing.
    pub write_texts: bool,
    /// The networks to export that nothing blocks.
    pub files: Vec<FileToExport>,
    /// The ad's review waits for the user's acknowledgements (ADR-0045).
    pub ad_review: bool,
    /// What keeps the others from being exported.
    pub held: Option<ExportHold>,
}

/// What a run ahead reads of the video's music before it renders, where the
/// user chose *Compose the music*.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MusicFacts {
    /// The video is narrated, with no music and none on its way.
    pub lacks: bool,
    /// It has a music prompt already.
    pub prompted: bool,
    /// The track its own job composed, waiting for a yes, of a video with no
    /// other music.
    pub to_place: Option<MediaAssetId>,
}

/// What a run ahead reads of a long video's thumbnail before the export,
/// where the user chose *Make the thumbnail*: at most one is so, and none
/// once a picture was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThumbnailFacts {
    /// It has a picture, or a text of the user's with nothing to draw from.
    #[default]
    Nothing,
    /// Nothing of it is there yet.
    ToWrite,
    /// It has what to draw from, and no background.
    ToDraw,
    /// It has its background: the picture is to be made.
    ToSave,
}

/// The least fit a candidate the media review read has for a run ahead to
/// approve it (#512).
pub const FOUND_FIT_MIN: u8 = 70;

/// The most candidates one run ahead approves.
pub const FOUND_APPROVED_MAX: usize = 30;

/// Whether a run ahead may approve `candidate` with nobody looking at it:
/// still waiting, read by the media review, warned of nothing at all, under
/// a licence Bardo offers, and a fit of at least [`FOUND_FIT_MIN`]. It asks
/// more than [`MediaCandidate::approvable`], and never less.
pub fn may_approve_unseen(candidate: &MediaCandidate, allow_share_alike: bool) -> bool {
    candidate.state == CandidateState::Waiting
        && candidate.approvable(allow_share_alike).is_ok()
        && candidate.warnings().is_empty()
        && candidate
            .review
            .as_ref()
            .is_some_and(|review| review.warnings.is_empty() && review.fit >= FOUND_FIT_MIN)
}

/// The candidates of `pool` a run ahead approves, at most `room`: those
/// with the best fit, and among equals the first found.
pub fn found_to_approve<'a>(
    pool: impl IntoIterator<Item = &'a MediaCandidate>,
    allow_share_alike: bool,
    room: usize,
) -> Vec<CandidateId> {
    let mut passing: Vec<&MediaCandidate> = pool
        .into_iter()
        .filter(|candidate| may_approve_unseen(candidate, allow_share_alike))
        .collect();
    passing.sort_by_key(|candidate| {
        std::cmp::Reverse(candidate.review.as_ref().map(|review| review.fit))
    });
    passing
        .into_iter()
        .take(room.min(FOUND_APPROVED_MAX))
        .map(|candidate| candidate.id)
        .collect()
}

/// What a run ahead reads of the video's media pool, where the user chose
/// *Use found media*.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundMediaFacts {
    /// The dossier has media terms, and a bank is switched on.
    pub can_search: bool,
    /// The candidates its own search added that wait for the review.
    pub to_review: Vec<CandidateId>,
    /// Those of them to approve and download ([`found_to_approve`]).
    pub to_approve: Vec<CandidateId>,
}

/// An account to post the video to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountToPost {
    pub network: Network,
    pub account: NetworkAccountId,
}

/// What a run ahead reads of the video's posts, where the user chose
/// posting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PostingFacts {
    /// The ticked accounts it has not tried since it last went on, and has
    /// never sent the video to.
    pub to_post: Vec<AccountToPost>,
    /// How many of its own posts are out, scheduled or on their way.
    pub sent: usize,
    /// The ticked accounts something kept from going.
    pub left_out: Vec<PostLeftOut>,
}

/// A step with the things it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStep {
    Research,
    StoryBible,
    ConfirmEntries(Vec<DossierEntryId>),
    SearchMedia,
    ReviewMedia(Vec<CandidateId>),
    ApproveMedia(Vec<CandidateId>),
    WriteScript,
    RecordNarration,
    PlanScenes,
    PlaceScenes,
    WriteCustomScenes(Vec<SceneToMake>),
    FilmScenes(Vec<SceneToMake>),
    DrawThreeD(Vec<SceneToMake>),
    DrawImages(Vec<SceneToMake>),
    /// By the generation of each clip.
    AcceptClips(Vec<GenerationId>),
    AnimateClips(Vec<SceneToMake>),
    /// By the generation of each draft.
    MakeFinals(Vec<GenerationId>),
    WriteMusicPrompt,
    ComposeMusic,
    PlaceMusic(MediaAssetId),
    Render(Vec<FileToRender>),
    /// Goes on with the render of these that stopped, from where it was.
    ResumeRender(Vec<FileToRender>),
    WritePosts,
    WriteThumbnail,
    DrawThumbnail,
    SaveThumbnail,
    Export(Vec<FileToExport>),
    Post(Vec<AccountToPost>),
}

impl RunStep {
    pub fn kind(&self) -> RunStepKind {
        match self {
            RunStep::Research => RunStepKind::Research,
            RunStep::StoryBible => RunStepKind::StoryBible,
            RunStep::ConfirmEntries(_) => RunStepKind::ConfirmEntries,
            RunStep::SearchMedia => RunStepKind::SearchMedia,
            RunStep::ReviewMedia(_) => RunStepKind::ReviewMedia,
            RunStep::ApproveMedia(_) => RunStepKind::ApproveMedia,
            RunStep::WriteScript => RunStepKind::WriteScript,
            RunStep::RecordNarration => RunStepKind::RecordNarration,
            RunStep::PlanScenes => RunStepKind::PlanScenes,
            RunStep::PlaceScenes => RunStepKind::PlaceScenes,
            RunStep::WriteCustomScenes(_) => RunStepKind::WriteCustomScenes,
            RunStep::FilmScenes(_) => RunStepKind::FilmScenes,
            RunStep::DrawThreeD(_) => RunStepKind::DrawThreeD,
            RunStep::DrawImages(_) => RunStepKind::DrawImages,
            RunStep::AcceptClips(_) => RunStepKind::AcceptClips,
            RunStep::AnimateClips(_) => RunStepKind::AnimateClips,
            RunStep::MakeFinals(_) => RunStepKind::MakeFinals,
            RunStep::WriteMusicPrompt => RunStepKind::WriteMusicPrompt,
            RunStep::ComposeMusic => RunStepKind::ComposeMusic,
            RunStep::PlaceMusic(_) => RunStepKind::PlaceMusic,
            RunStep::Render(_) | RunStep::ResumeRender(_) => RunStepKind::Render,
            RunStep::WritePosts => RunStepKind::WritePosts,
            RunStep::WriteThumbnail => RunStepKind::WriteThumbnail,
            RunStep::DrawThumbnail => RunStepKind::DrawThumbnail,
            RunStep::SaveThumbnail => RunStepKind::SaveThumbnail,
            RunStep::Export(_) => RunStepKind::Export,
            RunStep::Post(_) => RunStepKind::Post,
        }
    }

    /// What it is for, as one text: the same step for the same things has
    /// the same one. Empty when the step is for the whole video.
    pub fn things(&self) -> String {
        let mut things: Vec<String> = match self {
            RunStep::ConfirmEntries(entries) => entries.iter().map(ToString::to_string).collect(),
            RunStep::ReviewMedia(candidates) | RunStep::ApproveMedia(candidates) => {
                candidates.iter().map(ToString::to_string).collect()
            }
            RunStep::WriteCustomScenes(scenes)
            | RunStep::FilmScenes(scenes)
            | RunStep::DrawThreeD(scenes)
            | RunStep::DrawImages(scenes)
            | RunStep::AnimateClips(scenes) => scenes
                .iter()
                .map(|scene| format!("{}:{}", scene.plan, scene.index))
                .collect(),
            RunStep::AcceptClips(clips) | RunStep::MakeFinals(clips) => {
                clips.iter().map(ToString::to_string).collect()
            }
            RunStep::PlaceMusic(track) => vec![track.to_string()],
            RunStep::Render(files) | RunStep::ResumeRender(files) => files
                .iter()
                .map(|file| format!("{}:{}", file.account, file.cut))
                .collect(),
            RunStep::Export(files) => files
                .iter()
                .map(|file| format!("{}:{}", file.network.code(), file.made_of))
                .collect(),
            RunStep::Post(accounts) => accounts
                .iter()
                .map(|to| format!("{}:{}", to.network.code(), to.account))
                .collect(),
            RunStep::Research
            | RunStep::StoryBible
            | RunStep::SearchMedia
            | RunStep::WriteMusicPrompt
            | RunStep::ComposeMusic
            | RunStep::WritePosts
            | RunStep::WriteThumbnail
            | RunStep::DrawThumbnail
            | RunStep::SaveThumbnail
            | RunStep::WriteScript
            | RunStep::RecordNarration
            | RunStep::PlanScenes
            | RunStep::PlaceScenes => Vec::new(),
        };
        things.sort();
        things.join(",")
    }
}

/// A step a run ahead took, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunAheadStep {
    pub kind: RunStepKind,
    /// [`RunStep::things`].
    pub things: String,
    /// The job it started; `None` for a step that is a call.
    pub job: Option<JobId>,
    pub at: SystemTime,
    /// How it ended was answered by the user's *Continue*: it no longer
    /// halts anything.
    pub settled: bool,
}

impl RunAheadStep {
    /// Whether it was for `thing`, one of [`RunStep::things`].
    pub fn was_for(&self, thing: &str) -> bool {
        self.things.split(',').any(|one| one == thing)
    }

    /// Whether it did, or was to do, some of what `step` would: a scene
    /// drawn with others is not paid for again on its own.
    /// One found by its job alone, after Bardo closed in between, may have
    /// been for any of them.
    fn did_some_of(&self, step: &RunStep) -> bool {
        self.kind == step.kind()
            && (self.things.is_empty() || step.things().split(',').any(|thing| self.was_for(thing)))
    }
}

/// How a step it took ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOutcome {
    /// Its job is queued or running.
    Working,
    Done,
    Failed,
    /// Its job was cancelled in Jobs.
    Cancelled,
    /// Its job was cancelled before any run took it up: the step is still
    /// to take, and nothing was paid for it.
    NotStarted,
}

/// The video's next step, as a run ahead reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunNext {
    /// The step the Overview shows.
    Do { stage: Stage, step: StepKind },
    /// A stage is at work.
    Working,
    /// It is posted, or waits to go out.
    Posted,
}

/// What a run ahead decides from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFacts {
    /// The video was archived, left its channel, or its channel moved to
    /// another project.
    pub gone: bool,
    /// A job of the video is queued or running, or still stopping.
    pub busy: bool,
    pub next: RunNext,
    /// The waiting entries this run ahead's own jobs wrote.
    pub own_waiting: Vec<DossierEntryId>,
    /// The waiting entries it did not write.
    pub others_waiting: usize,
    pub found: FoundMediaFacts,
    /// Open flags of the check of the script, when this run ahead wrote it.
    pub flags: usize,
    /// The custom scenes with no page and no writing that stopped: those
    /// it never goes on with (#741).
    pub to_write: Vec<SceneToMake>,
    /// The custom scenes with a page and no clip of it as it is wanted.
    pub to_film: Vec<SceneToMake>,
    /// The 3D scenes to draw (#735): none where they would be drawn on the
    /// processor, since a night may not be enough.
    pub to_draw_in_3d: Vec<SceneToMake>,
    /// The scenes with a picture to draw or compose.
    pub to_draw: Vec<SceneToMake>,
    /// How many pictures drawing them would first draw for the World, and
    /// keep there.
    pub world_pictures: usize,
    /// The scenes *Animate missing* would animate.
    pub to_animate: Vec<SceneToMake>,
    /// The clips waiting for review that its own jobs made, for scenes with
    /// no clip in use but a draft it accepted itself.
    pub own_clips: Vec<GenerationId>,
    /// The other clips waiting for review.
    pub others_clips: usize,
    /// The drafts in use that it accepted, whose final can be made.
    pub drafts: Vec<GenerationId>,
    /// Those whose final can no longer be made.
    pub lost_drafts: Vec<GenerationId>,
    pub music: MusicFacts,
    pub render: RenderFacts,
    pub export: ExportFacts,
    pub thumbnail: ThumbnailFacts,
    /// `None` without posting: it ends with everything exported.
    pub posting: Option<PostingFacts>,
    /// The steps it took, the first one first, and how each ended.
    pub taken: Vec<(RunAheadStep, StepOutcome)>,
}

impl RunFacts {
    /// A video at `next`, with nothing taken and nothing waiting.
    pub fn at(next: RunNext) -> Self {
        Self {
            gone: false,
            busy: false,
            next,
            own_waiting: Vec::new(),
            others_waiting: 0,
            found: FoundMediaFacts::default(),
            flags: 0,
            to_write: Vec::new(),
            to_film: Vec::new(),
            to_draw_in_3d: Vec::new(),
            to_draw: Vec::new(),
            world_pictures: 0,
            to_animate: Vec::new(),
            own_clips: Vec::new(),
            others_clips: 0,
            drafts: Vec::new(),
            lost_drafts: Vec::new(),
            music: MusicFacts::default(),
            render: RenderFacts::default(),
            export: ExportFacts::default(),
            thumbnail: ThumbnailFacts::default(),
            posting: None,
            taken: Vec::new(),
        }
    }

    /// Whether the run ahead took a step of `kind`, however it ended: one
    /// cancelled before it ran is still to take.
    fn has_taken(&self, kind: RunStepKind) -> bool {
        self.taken
            .iter()
            .any(|(step, outcome)| step.kind == kind && *outcome != StepOutcome::NotStarted)
    }
}

/// What a run ahead does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunMove {
    Take(RunStep),
    Wait,
    Halt(RunHalt),
    /// It went through its last stage.
    Reached,
}

/// What keeps a video from being rendered at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hold", rename_all = "snake_case")]
pub enum RenderHold {
    /// The cut shows this many clips whose file is missing: they would
    /// render black.
    MissingMedia { clips: usize },
    /// A quality gate blocks every file.
    EveryFile,
    /// The product in some scenes waits for the user's check (ADR-0042).
    ProductUnchecked,
    /// The end card waits to be composed with its design.
    EndCard,
    /// Composed scenes wait for their clip.
    ToCompose,
    /// Custom scenes wait for their page, their words or their clip (#741).
    CustomScenes,
    /// 3D scenes wait for what they are drawn from, their words, their clip
    /// or its names (#735).
    ThreeDScenes,
}

/// What keeps a video's networks from being exported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hold", rename_all = "snake_case")]
pub enum ExportHold {
    /// The ad's review asks for the user's acknowledgements (ADR-0045).
    AdReview,
    /// These have no post text while others do: writing them again would
    /// replace those.
    NoText {
        #[serde(with = "network_codes")]
        networks: Vec<Network>,
    },
    /// The post texts of these break their network's rules.
    Texts {
        #[serde(with = "network_codes")]
        networks: Vec<Network>,
    },
    /// What these must credit fits neither the text nor the file
    /// (ADR-0056).
    Credits {
        #[serde(with = "network_codes")]
        networks: Vec<Network>,
    },
}

impl ExportHold {
    /// The networks it names.
    pub fn networks(&self) -> &[Network] {
        match self {
            ExportHold::AdReview => &[],
            ExportHold::NoText { networks }
            | ExportHold::Texts { networks }
            | ExportHold::Credits { networks } => networks,
        }
    }
}

/// A network by its code.
mod network_code {
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};

    use crate::Network;

    pub fn serialize<S: Serializer>(network: &Network, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(network.code())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Network, D::Error> {
        let code = String::deserialize(from)?;
        code.parse()
            .map_err(|_| D::Error::custom(format!("unknown network: {code}")))
    }
}

/// An account by its id.
mod account_text {
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};
    use uuid::Uuid;

    use crate::NetworkAccountId;

    pub fn serialize<S: Serializer>(id: &NetworkAccountId, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(id)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<NetworkAccountId, D::Error> {
        Uuid::parse_str(&String::deserialize(from)?)
            .map(NetworkAccountId::from)
            .map_err(D::Error::custom)
    }
}

/// Networks by their codes; one this Bardo does not know is left aside.
mod network_codes {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::Network;

    pub fn serialize<S: Serializer>(networks: &[Network], to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(networks.iter().map(|network| network.code()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Network>, D::Error> {
        let codes = Vec::<String>::deserialize(from)?;
        Ok(codes.iter().filter_map(|code| code.parse().ok()).collect())
    }
}

/// Why a run ahead halted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum HaltReason {
    /// The step would take the video past its spend cap.
    SpendCap,
    /// The step would reach the provider's monthly budget.
    Budget { provider: KeyOf },
    /// The step calls a model no rate covers.
    NoPrice { provider: KeyOf, model: String },
    /// The provider the step calls has no key.
    MissingKey { provider: KeyOf },
    /// The step ends in an AI check, and the model picked for the checks
    /// has no key (#787).
    CheckerNoKey { provider: KeyOf },
    /// The same, with a model its provider no longer offers.
    CheckerGone { provider: KeyOf },
    /// The script it wrote has this many flagged statements.
    Flags { open: usize },
    /// The step's job failed, and says why.
    JobFailed,
    /// The user pressed *Stop*, or cancelled its job.
    Stopped,
    /// The step came back for the same things.
    NoStepTwice,
    /// The step is the user's to take.
    Yours { step: StepKind },
    /// Drawing would keep pictures in the World, where a run ahead saves
    /// nothing.
    WorldPictures,
    /// Drafts it accepted can no longer be finished by their model.
    DraftsLost { drafts: usize },
    /// The render cannot start as the video is.
    RenderHeld { by: RenderHold },
    /// The export cannot start, or leaves a network out.
    ExportHeld { by: ExportHold },
    /// Something keeps the video from every account ticked for posting.
    PostHeld { left_out: Vec<PostLeftOut> },
    /// The step's own stage refused to start it.
    NotStarted,
    /// There is nothing left to run ahead.
    Gone,
}

/// Why a run ahead ended before its last stage, and at which step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunHalt {
    #[serde(flatten)]
    pub reason: HaltReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<RunStepKind>,
}

impl RunHalt {
    pub fn new(reason: HaltReason) -> Self {
        Self { reason, at: None }
    }

    pub fn at(reason: HaltReason, step: RunStepKind) -> Self {
        Self {
            reason,
            at: Some(step),
        }
    }

    /// Whether *Continue* can take it on.
    pub fn can_continue(&self) -> bool {
        match &self.reason {
            HaltReason::Gone => false,
            HaltReason::PostHeld { left_out } => {
                left_out.is_empty() || !left_out.iter().all(PostLeftOut::is_over)
            }
            _ => true,
        }
    }
}

/// How far a run ahead is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    Going,
    Halted(RunHalt),
    Reached,
}

impl RunState {
    /// The code and the halt it is stored under.
    pub fn stored(&self) -> (&'static str, Option<String>) {
        match self {
            RunState::Going => ("going", None),
            RunState::Halted(halt) => (
                "halted",
                Some(serde_json::to_string(halt).expect("a halt becomes JSON")),
            ),
            RunState::Reached => ("reached", None),
        }
    }

    /// A halt this Bardo does not know reads as stopped: it goes on only
    /// when asked.
    pub fn restore(state: &str, halt: Option<&str>) -> Self {
        match state {
            "going" => RunState::Going,
            "reached" => RunState::Reached,
            _ => RunState::Halted(
                halt.and_then(|halt| serde_json::from_str(halt).ok())
                    .unwrap_or(RunHalt::new(HaltReason::Stopped)),
            ),
        }
    }
}

/// One run ahead of a video.
#[derive(Debug, Clone, PartialEq)]
pub struct RunAhead {
    pub id: RunAheadId,
    pub project: VideoProjectId,
    pub owner: ProfileId,
    /// The channel and the project the video was in when it started: moved
    /// out of either, there is nothing left to run ahead.
    pub channel: Option<ChannelId>,
    pub owner_project: Option<ProjectId>,
    pub choices: RunAheadChoices,
    pub accepted: AcceptedRisks,
    pub state: RunState,
    /// The networks a quality gate left without a file since it last went
    /// on.
    pub left_out: Vec<BlockedNetwork>,
    /// The accounts it posts to; `None` where it ends with the export.
    pub posting: Option<RunPosting>,
    pub started_at: SystemTime,
    pub continued_at: Option<SystemTime>,
    pub ended_at: Option<SystemTime>,
    /// The user closed what the video shows of it.
    pub closed: bool,
}

impl RunAhead {
    pub fn is_going(&self) -> bool {
        self.state == RunState::Going
    }

    pub fn can_continue(&self) -> bool {
        matches!(&self.state, RunState::Halted(halt) if halt.can_continue())
    }

    /// Whether *Continue* settles a step it took that ended in `outcome`:
    /// the user saw how it ended. A job still at work has yet to end, and
    /// the flags of a script count until the run ahead halted for them.
    pub fn settles(&self, step: &RunAheadStep, outcome: StepOutcome) -> bool {
        match (outcome, step.kind) {
            (StepOutcome::Working, _) => false,
            (StepOutcome::Done, RunStepKind::WriteScript) => matches!(
                &self.state,
                RunState::Halted(RunHalt {
                    reason: HaltReason::Flags { .. } | HaltReason::NoStepTwice,
                    ..
                })
            ),
            _ => true,
        }
    }
}

impl RunAheadChoices {
    /// What the run ahead does next: the table of the spec, *How a run
    /// ahead goes*.
    pub fn decide(&self, facts: &RunFacts) -> RunMove {
        // Posted or scheduled by the user, unless its own posts did it.
        let own_posts = facts.posting.as_ref().is_some_and(|posts| posts.sent > 0);
        if facts.gone || (facts.next == RunNext::Posted && !own_posts) {
            return RunMove::Halt(RunHalt::new(HaltReason::Gone));
        }
        // How its own steps ended comes first: a failed or cancelled one
        // halts it even while another job of the video goes on.
        for (step, outcome) in facts.taken.iter().filter(|(step, _)| !step.settled) {
            let reason = match outcome {
                StepOutcome::Failed => HaltReason::JobFailed,
                StepOutcome::Cancelled | StepOutcome::NotStarted => HaltReason::Stopped,
                StepOutcome::Working | StepOutcome::Done => continue,
            };
            return RunMove::Halt(RunHalt::at(reason, step.kind));
        }
        if facts.busy {
            return RunMove::Wait;
        }
        let wrote_script = facts
            .taken
            .iter()
            .any(|(step, _)| step.kind == RunStepKind::WriteScript && !step.settled);
        if self.halt_on_flags && facts.flags > 0 && wrote_script {
            return RunMove::Halt(RunHalt::at(
                HaltReason::Flags { open: facts.flags },
                RunStepKind::WriteScript,
            ));
        }
        let (stage, step) = match facts.next {
            RunNext::Do { stage, step } => (stage, step),
            RunNext::Working => return RunMove::Wait,
            RunNext::Posted => return self.post(facts),
        };
        let taken = |kind| facts.has_taken(kind);
        // What comes before the script when the user asked for it, each once
        // in a run ahead: one that failed is retried from Jobs, never paid
        // for again from here.
        if step == StepKind::WriteScript {
            if self.research && !taken(RunStepKind::Research) {
                return RunMove::Take(RunStep::Research);
            }
            if self.bible && !taken(RunStepKind::StoryBible) {
                return RunMove::Take(RunStep::StoryBible);
            }
            // After the entries are confirmed: the review reads their names.
            if self.research && self.found_media {
                if facts.found.can_search && !taken(RunStepKind::SearchMedia) {
                    return RunMove::Take(RunStep::SearchMedia);
                }
                if !facts.found.to_review.is_empty() && !taken(RunStepKind::ReviewMedia) {
                    return RunMove::Take(RunStep::ReviewMedia(facts.found.to_review.clone()));
                }
                if !facts.found.to_approve.is_empty() {
                    return self
                        .take_once(facts, RunStep::ApproveMedia(facts.found.to_approve.clone()));
                }
            }
        }
        // No stage says a draft waits for its final, so it is read here:
        // once every clip is made and accepted, before the video leaves
        // its clips.
        if self.finals && after(stage, Stage::Clips) && !after(Stage::Clips, self.last) {
            if !facts.drafts.is_empty() {
                return self.take_once(facts, RunStep::MakeFinals(facts.drafts.clone()));
            }
            let lost = facts
                .lost_drafts
                .iter()
                .filter(|draft| {
                    let draft = draft.to_string();
                    !facts.taken.iter().any(|(step, _)| {
                        step.settled && step.kind == RunStepKind::MakeFinals && step.was_for(&draft)
                    })
                })
                .count();
            if lost > 0 {
                return RunMove::Halt(RunHalt::at(
                    HaltReason::DraftsLost { drafts: lost },
                    RunStepKind::MakeFinals,
                ));
            }
        }
        if after(stage, self.last) {
            return RunMove::Reached;
        }
        let yours = RunMove::Halt(RunHalt::new(HaltReason::Yours { step }));
        let step = match step {
            StepKind::ReviewDossier(_) => {
                if facts.others_waiting > 0 || facts.own_waiting.is_empty() {
                    return yours;
                }
                RunStep::ConfirmEntries(facts.own_waiting.clone())
            }
            StepKind::WriteScript => RunStep::WriteScript,
            StepKind::RecordNarration => RunStep::RecordNarration,
            StepKind::PlanScenes => RunStep::PlanScenes,
            StepKind::PlaceScenes => RunStep::PlaceScenes,
            StepKind::WriteCustomScenes(_) if !facts.to_write.is_empty() => {
                RunStep::WriteCustomScenes(facts.to_write.clone())
            }
            StepKind::FilmScenes(_) if !facts.to_film.is_empty() => {
                RunStep::FilmScenes(facts.to_film.clone())
            }
            StepKind::DrawThreeD(_) if !facts.to_draw_in_3d.is_empty() => {
                RunStep::DrawThreeD(facts.to_draw_in_3d.clone())
            }
            StepKind::DrawImages(_) if facts.world_pictures > 0 => {
                return RunMove::Halt(RunHalt::at(
                    HaltReason::WorldPictures,
                    RunStepKind::DrawImages,
                ));
            }
            StepKind::DrawImages(_) if !facts.to_draw.is_empty() => {
                RunStep::DrawImages(facts.to_draw.clone())
            }
            StepKind::ReviewClips(_) => {
                if facts.others_clips > 0 || facts.own_clips.is_empty() {
                    return yours;
                }
                RunStep::AcceptClips(facts.own_clips.clone())
            }
            // Those left may wait for something of the user's first, as a
            // picture with a product in use does for its check (ADR-0042).
            StepKind::AnimateClips(_) if !facts.to_animate.is_empty() => {
                RunStep::AnimateClips(facts.to_animate.clone())
            }
            StepKind::Render | StepKind::RenderAgain | StepKind::ResumeRender => {
                let render = &facts.render;
                if let Some(by) = render.held {
                    return RunMove::Halt(RunHalt::at(
                        HaltReason::RenderHeld { by },
                        RunStepKind::Render,
                    ));
                }
                if !render.stopped.is_empty() {
                    RunStep::ResumeRender(render.stopped.clone())
                } else if !render.files.is_empty() {
                    match self.music_step(facts) {
                        Some(step) => return RunMove::Take(step),
                        None => RunStep::Render(render.files.clone()),
                    }
                } else if self.last == Stage::Publish && render.current > 0 {
                    // What still asks for a render is what a gate left out:
                    // the files there are go on without it.
                    return self.publish(facts);
                } else if facts.taken.iter().any(|(step, outcome)| {
                    step.kind == RunStepKind::Render && *outcome == StepOutcome::Done
                }) {
                    return RunMove::Reached;
                } else if render.blocked > 0 {
                    return RunMove::Halt(RunHalt::at(
                        HaltReason::RenderHeld {
                            by: RenderHold::EveryFile,
                        },
                        RunStepKind::Render,
                    ));
                } else {
                    return yours;
                }
            }
            // A step that would replace work, or that is the user's by
            // another decision, and every step no slice gave a row yet.
            StepKind::CutHighlight
            | StepKind::ConfirmBrief
            | StepKind::DecideClaims(_)
            | StepKind::CompleteBrief
            | StepKind::ReviewScript
            | StepKind::RewriteScript
            | StepKind::RecordAgain
            | StepKind::FixTakes(_)
            | StepKind::PlanAgain
            | StepKind::WriteCustomScenes(_)
            | StepKind::CheckWords(_)
            | StepKind::FilmScenes(_)
            | StepKind::SetUpThreeD(_)
            | StepKind::DrawThreeD(_)
            | StepKind::ReviewImages(_)
            | StepKind::DrawImages(_)
            | StepKind::AnimateClips(_)
            | StepKind::BuildCut => return yours,
            StepKind::Export
            | StepKind::ExportAgain
            | StepKind::ExportRest
            | StepKind::ResumeExport => return self.publish(facts),
            StepKind::Post => return self.post(facts),
        };
        self.take_once(facts, step)
    }

    /// What the music still needs before the cut is rendered, each step once
    /// in a run ahead: what failed is retried from Jobs or left out, never
    /// paid for again from here.
    fn music_step(&self, facts: &RunFacts) -> Option<RunStep> {
        if !self.music {
            return None;
        }
        let music = &facts.music;
        if let Some(track) = music.to_place {
            return (!facts.has_taken(RunStepKind::PlaceMusic))
                .then_some(RunStep::PlaceMusic(track));
        }
        let step = match (music.lacks, music.prompted) {
            (false, _) => return None,
            (true, false) => RunStep::WriteMusicPrompt,
            (true, true) => RunStep::ComposeMusic,
        };
        (!facts.has_taken(step.kind())).then_some(step)
    }

    /// What the thumbnail still needs before YouTube's post is exported,
    /// each step once in a run ahead too.
    fn thumbnail_step(&self, facts: &RunFacts) -> Option<RunStep> {
        let step = match facts.thumbnail {
            _ if !self.thumbnail => return None,
            ThumbnailFacts::Nothing => return None,
            ThumbnailFacts::ToWrite => RunStep::WriteThumbnail,
            ThumbnailFacts::ToDraw => RunStep::DrawThumbnail,
            ThumbnailFacts::ToSave => RunStep::SaveThumbnail,
        };
        (!facts.has_taken(step.kind())).then_some(step)
    }

    /// The post texts when there are none, then the export of every network
    /// nothing blocks. An export that stopped needs no going on with: what
    /// it finished is current, and a new one makes the rest.
    fn publish(&self, facts: &RunFacts) -> RunMove {
        let export = &facts.export;
        let held = |by| {
            RunMove::Halt(RunHalt::at(
                HaltReason::ExportHeld { by },
                RunStepKind::Export,
            ))
        };
        if export.write_texts {
            return self.take_once(facts, RunStep::WritePosts);
        }
        if !export.files.is_empty() {
            if export.ad_review {
                return held(ExportHold::AdReview);
            }
            // Its text is written from the title too, so after the posts.
            let for_youtube = |file: &FileToExport| file.network == Network::YouTube;
            if export.files.iter().any(for_youtube)
                && let Some(step) = self.thumbnail_step(facts)
            {
                return RunMove::Take(step);
            }
            return self.take_once(facts, RunStep::Export(export.files.clone()));
        }
        match &export.held {
            Some(by) => held(by.clone()),
            None => self.post(facts),
        }
    }

    /// With everything written and exported: the posts, where the user chose
    /// posting, all at once. Without, posting it is the user's.
    fn post(&self, facts: &RunFacts) -> RunMove {
        let Some(posts) = &facts.posting else {
            return RunMove::Reached;
        };
        if !posts.to_post.is_empty() {
            return self.take_once(facts, RunStep::Post(posts.to_post.clone()));
        }
        if posts.sent > 0 {
            return RunMove::Reached;
        }
        let reason = if posts.left_out.is_empty() {
            // What it sent did not get there, and the user saw that it did
            // not: it never sends the video again by itself.
            HaltReason::Yours {
                step: StepKind::Post,
            }
        } else {
            HaltReason::PostHeld {
                left_out: posts.left_out.clone(),
            }
        };
        RunMove::Halt(RunHalt::at(reason, RunStepKind::Post))
    }

    /// Takes `step`, unless the run ahead took one for some of the same
    /// things and the user has not answered how it ended since.
    fn take_once(&self, facts: &RunFacts, step: RunStep) -> RunMove {
        let again = facts
            .taken
            .iter()
            .any(|(taken, _)| !taken.settled && taken.did_some_of(&step));
        if again {
            return RunMove::Halt(RunHalt::at(HaltReason::NoStepTwice, step.kind()));
        }
        RunMove::Take(step)
    }
}

/// What kind of thing is unseen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnseenKind {
    /// A dossier entry it confirmed.
    DossierEntry,
    /// A found picture or footage it approved, by its candidate.
    FoundMedia,
    /// A script it wrote, by the generation it came from.
    Script,
    /// A narration it recorded.
    Narration,
    /// A scene plan, by the generation it came from.
    Plan,
    /// A portrait of the cast.
    Portrait,
    /// The page a model wrote for a custom scene, or the attempt that did
    /// not come out right (#741).
    CustomScene,
    /// The clip Blender drew of a 3D scene (#735).
    ThreeDScene,
    /// A scene's picture.
    Picture,
    /// A scene's clip.
    Clip,
    /// The music it composed and put in the cut, by its track (#865).
    Music,
    /// A rendered file.
    Render,
    /// A network's post text, by the generation it came from.
    PostText(Network),
    /// The thumbnail it made, by what it shows (#865).
    Thumbnail,
    /// A post it made, scheduled or sent as a draft, by its publication.
    Post,
}

impl UnseenKind {
    pub const ALL: [UnseenKind; 19] = [
        UnseenKind::DossierEntry,
        UnseenKind::FoundMedia,
        UnseenKind::Script,
        UnseenKind::Narration,
        UnseenKind::Plan,
        UnseenKind::Portrait,
        UnseenKind::CustomScene,
        UnseenKind::ThreeDScene,
        UnseenKind::Picture,
        UnseenKind::Clip,
        UnseenKind::Music,
        UnseenKind::Render,
        // What is out already comes before what its texts say.
        UnseenKind::Post,
        UnseenKind::Thumbnail,
        UnseenKind::PostText(Network::YouTube),
        UnseenKind::PostText(Network::TikTok),
        UnseenKind::PostText(Network::InstagramReels),
        UnseenKind::PostText(Network::X),
        UnseenKind::PostText(Network::Kick),
    ];

    pub fn code(self) -> &'static str {
        match self {
            UnseenKind::DossierEntry => "dossier_entry",
            UnseenKind::FoundMedia => "found_media",
            UnseenKind::Script => "script",
            UnseenKind::Narration => "narration",
            UnseenKind::Plan => "plan",
            UnseenKind::Portrait => "portrait",
            UnseenKind::CustomScene => "custom_scene",
            UnseenKind::ThreeDScene => "three_d_scene",
            UnseenKind::Picture => "picture",
            UnseenKind::Clip => "clip",
            UnseenKind::Music => "music",
            UnseenKind::Render => "render",
            // One generation writes them all, so the network is part of
            // what tells them apart.
            UnseenKind::PostText(Network::YouTube) => "post_text_youtube",
            UnseenKind::PostText(Network::TikTok) => "post_text_tiktok",
            UnseenKind::PostText(Network::InstagramReels) => "post_text_instagram_reels",
            UnseenKind::PostText(Network::X) => "post_text_x",
            UnseenKind::PostText(Network::Kick) => "post_text_kick",
            UnseenKind::Thumbnail => "thumbnail",
            UnseenKind::Post => "post",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// The stage it is shown in.
    pub fn stage(self) -> Stage {
        match self {
            UnseenKind::DossierEntry | UnseenKind::FoundMedia => Stage::Dossier,
            // The music's card is under the script.
            UnseenKind::Script | UnseenKind::Music => Stage::Script,
            UnseenKind::Narration => Stage::Narration,
            UnseenKind::Plan
            | UnseenKind::Portrait
            | UnseenKind::CustomScene
            | UnseenKind::ThreeDScene
            | UnseenKind::Picture => Stage::Scenes,
            UnseenKind::Clip => Stage::Clips,
            UnseenKind::Render => Stage::Render,
            UnseenKind::PostText(_) | UnseenKind::Thumbnail | UnseenKind::Post => Stage::Publish,
        }
    }
}

/// A thing a run ahead made or confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnseenThing {
    pub kind: UnseenKind,
    pub id: Uuid,
}

impl UnseenThing {
    pub fn entry(id: DossierEntryId) -> Self {
        Self {
            kind: UnseenKind::DossierEntry,
            id: id.as_uuid(),
        }
    }

    pub fn found(id: CandidateId) -> Self {
        Self {
            kind: UnseenKind::FoundMedia,
            id: id.as_uuid(),
        }
    }

    pub fn script(id: GenerationId) -> Self {
        Self::made(UnseenKind::Script, id)
    }

    pub fn narration(id: NarrationId) -> Self {
        Self {
            kind: UnseenKind::Narration,
            id: id.as_uuid(),
        }
    }

    pub fn music(track: MediaAssetId) -> Self {
        Self {
            kind: UnseenKind::Music,
            id: track.as_uuid(),
        }
    }

    /// The picture of `design`: another design is another thing.
    pub fn thumbnail(design: &ThumbnailDesign) -> Self {
        Self {
            kind: UnseenKind::Thumbnail,
            id: design.id(),
        }
    }

    pub fn render(id: RenderId) -> Self {
        Self {
            kind: UnseenKind::Render,
            id: id.as_uuid(),
        }
    }

    pub fn post(id: PublicationId) -> Self {
        Self {
            kind: UnseenKind::Post,
            id: id.as_uuid(),
        }
    }

    /// What a writing of a custom scene made: its page or its attempt.
    pub fn custom_scene(made: &crate::WritingMade) -> Self {
        Self {
            kind: UnseenKind::CustomScene,
            id: made.id,
        }
    }

    /// What a drawing of a 3D scene made.
    pub fn three_d_scene(made: &crate::WritingMade) -> Self {
        Self {
            kind: UnseenKind::ThreeDScene,
            id: made.id,
        }
    }

    /// What a generation made: a plan, a portrait, a picture, a clip or a
    /// post text.
    pub fn made(kind: UnseenKind, id: GenerationId) -> Self {
        Self {
            kind,
            id: id.as_uuid(),
        }
    }
}

/// How something unseen was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenHow {
    /// *Mark seen*.
    Marked,
    /// The user edited it, or took it themselves.
    Edited,
    /// The user put something else in its place.
    Replaced,
}

impl SeenHow {
    pub fn code(self) -> &'static str {
        match self {
            SeenHow::Marked => "marked",
            SeenHow::Edited => "edited",
            SeenHow::Replaced => "replaced",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        match code {
            "edited" => SeenHow::Edited,
            "replaced" => SeenHow::Replaced,
            _ => SeenHow::Marked,
        }
    }
}

/// The unseen state of a thing. It belongs to the thing: once seen it stays
/// seen, whatever run ahead looks at it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unseen {
    pub project: VideoProjectId,
    pub thing: UnseenThing,
    /// The run ahead that made or confirmed it; `None` where the video came
    /// without it (a version, a package).
    pub run: Option<RunAheadId>,
    pub made_at: SystemTime,
    pub seen: Option<(SystemTime, SeenHow)>,
}

/// Persistence port for runs ahead, their steps and what is unseen.
pub trait RunAheadRepository: Send + Sync {
    /// Saves a new run ahead, unless the video has one going: `false` then,
    /// with nothing saved. The earlier ones of the video are closed.
    fn start_run(&self, run: &RunAhead) -> Result<bool, RepositoryError>;

    /// Saves the state, times, closing, left-out networks and posting of a
    /// run ahead that is there.
    fn save_run(&self, run: &RunAhead) -> Result<(), RepositoryError>;

    fn run(&self, id: RunAheadId) -> Result<Option<RunAhead>, RepositoryError>;

    /// The video's latest run ahead.
    fn latest_run(&self, project: VideoProjectId) -> Result<Option<RunAhead>, RepositoryError>;

    /// The profile's runs ahead that are going, the first started first.
    fn runs_going(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError>;

    /// The latest run ahead of each video of the profile that has one the
    /// user did not close.
    fn runs_open(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError>;

    /// The steps of a run ahead, in the order it took them.
    fn run_steps(&self, run: RunAheadId) -> Result<Vec<RunAheadStep>, RepositoryError>;

    fn add_run_step(&self, run: RunAheadId, step: &RunAheadStep) -> Result<(), RepositoryError>;

    /// Saves which steps are settled, in their order.
    fn settle_run_steps(
        &self,
        run: RunAheadId,
        steps: &[RunAheadStep],
    ) -> Result<(), RepositoryError>;

    /// Every thing of the video with an unseen state, seen or not.
    fn unseen(&self, project: VideoProjectId) -> Result<Vec<Unseen>, RepositoryError>;

    /// Notes what is unseen; a thing that has a state keeps it.
    fn note_unseen(&self, unseen: &[Unseen]) -> Result<(), RepositoryError>;

    /// Marks things of the video seen; one with no state, or already seen,
    /// is left alone.
    fn mark_seen(
        &self,
        project: VideoProjectId,
        things: &[UnseenThing],
        at: SystemTime,
        how: SeenHow,
    ) -> Result<(), RepositoryError>;

    /// The choices the last run ahead of the channel's videos had, or of
    /// the loose videos'.
    fn last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<RunAheadChoices>, RepositoryError>;

    fn save_last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        choices: &RunAheadChoices,
    ) -> Result<(), RepositoryError>;
}

impl<T: RunAheadRepository + ?Sized> RunAheadRepository for Arc<T> {
    fn start_run(&self, run: &RunAhead) -> Result<bool, RepositoryError> {
        (**self).start_run(run)
    }

    fn save_run(&self, run: &RunAhead) -> Result<(), RepositoryError> {
        (**self).save_run(run)
    }

    fn run(&self, id: RunAheadId) -> Result<Option<RunAhead>, RepositoryError> {
        (**self).run(id)
    }

    fn latest_run(&self, project: VideoProjectId) -> Result<Option<RunAhead>, RepositoryError> {
        (**self).latest_run(project)
    }

    fn runs_going(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError> {
        (**self).runs_going(owner)
    }

    fn runs_open(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError> {
        (**self).runs_open(owner)
    }

    fn run_steps(&self, run: RunAheadId) -> Result<Vec<RunAheadStep>, RepositoryError> {
        (**self).run_steps(run)
    }

    fn add_run_step(&self, run: RunAheadId, step: &RunAheadStep) -> Result<(), RepositoryError> {
        (**self).add_run_step(run, step)
    }

    fn settle_run_steps(
        &self,
        run: RunAheadId,
        steps: &[RunAheadStep],
    ) -> Result<(), RepositoryError> {
        (**self).settle_run_steps(run, steps)
    }

    fn unseen(&self, project: VideoProjectId) -> Result<Vec<Unseen>, RepositoryError> {
        (**self).unseen(project)
    }

    fn note_unseen(&self, unseen: &[Unseen]) -> Result<(), RepositoryError> {
        (**self).note_unseen(unseen)
    }

    fn mark_seen(
        &self,
        project: VideoProjectId,
        things: &[UnseenThing],
        at: SystemTime,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        (**self).mark_seen(project, things, at, how)
    }

    fn last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<RunAheadChoices>, RepositoryError> {
        (**self).last_run_choices(owner, channel)
    }

    fn save_last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        choices: &RunAheadChoices,
    ) -> Result<(), RepositoryError> {
        (**self).save_last_run_choices(owner, channel, choices)
    }
}

#[cfg(test)]
#[path = "run_ahead_tests.rs"]
mod tests;
