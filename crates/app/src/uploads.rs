//! Upload with review (PRD stories 84, 85 and 88; ADR-0008). At the
//! Publish stage the user opens the upload review of a connected network
//! account: the rendered file of its preset, the post's title, description
//! and tags, the connected channel it goes to, the visibility, whether it
//! is made for kids, and the synthetic-content disclosure (on when the
//! narration was read with a realistic voice, and editable).
//!
//! An upload cannot be taken back, so nothing starts from the review
//! itself: `Bardo::start_upload` takes the review the user saw and their
//! choices, reads everything again, and refuses when the render, the cut
//! or the post changed since (the user reviews again). It then keeps the
//! upload as the project's publication on that network (replacing a linked
//! post only once the user confirmed it) and queues the upload job.
//!
//! The job sends the file resumably: the network's session is the job's
//! external handle and the confirmed bytes its checkpoint, so a cancelled,
//! failed or interrupted upload resumes without sending those bytes again.
//! Then it waits for the network to process the video and records how it
//! ended: published, scheduled (private until its publish time),
//! restricted (kept private by the network although more was asked) or
//! failed with the network's reason.
//!
//! A scheduled upload (#78) is reviewed and confirmed the same way, with a
//! publish time in the user's time zone that must still be ahead when they
//! confirm. It goes up private with that time, and the network makes it
//! public by itself, with Bardo and the PC off (ADR-0006).
//!
//! A Reel (#81) is reviewed with its caption, cover frame, "also show in
//! Feed" and AI label, and its rendered file must pass Instagram's Reel
//! specs. Instagram only makes the post when asked: once the container is
//! processed, the job publishes it, within the account's publishing limit.
//! Over the limit the job waits queued, holding no place in the queue,
//! until the oldest post Bardo published in the window leaves it. A
//! container Instagram dropped (24 hours unpublished) goes again.
//!
//! A Reel scheduled in its review (#82) has a due time instead: Instagram
//! takes no publish time, so the job publishes it at that time with Bardo
//! open (`crate::scheduler`, `bardo_domain::due_step`). It sends and
//! processes the file ahead, no more than Instagram keeps a container,
//! claims the publication once due and publishes it; a post whose due time
//! passed without it waits for the user.
//!
//! A TikTok upload (#84) goes to the creator's inbox as a draft, which they
//! finish in the TikTok app: the review shows the file, the account and
//! the caption to paste there, its rendered file must pass TikTok's specs,
//! and it takes no publish time (TikTok has no scheduling field, and the
//! creator schedules the post in the app). The file goes in chunks; a
//! resumed upload goes on after the last chunk TikTok took. TikTok keeps
//! at most 5 drafts from apps waiting in 24 hours, so the review refuses a
//! sixth while Bardo's own fill the inbox, and an upload TikTok refuses
//! for that waits queued, like a Reel over its limit. Once the draft is in
//! the inbox the publication shows **draft sent**, with the caption to
//! copy and, when the narration used a realistic voice, a reminder to turn
//! on TikTok's AI-generated content label.

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AdPostReview, CommercialDisclosure, CostPurpose, DisclosureStep, DraftRoom, DueStep, Job,
    JobFailure, JobFailureKind, JobId, JobKind, JobRepository, JobState, LIMIT_RECHECK,
    MetadataProblem, Metered, Network, NetworkAccount, NetworkAccountId, NetworkAccountRepository,
    NetworkPost, Placement, Post, PostCredits, Progress, ProjectFiles, Provider, Publication,
    PublicationId, PublicationKind, PublicationRepository, ReelFile, ReelSpecProblem, Render,
    RenderRepository, RepositoryError, ScheduleProblem, SecretText, SignInFailureKind,
    SponsorError, TIKTOK_DRAFT_WINDOW, TIKTOK_PENDING_DRAFTS, ThumbnailOutcome, TikTokFile,
    TikTokSpecProblem, Upload, UploadError, UploadErrorKind, UploadFailure, UploadOutcome,
    UploadRun, UploadStatus, VideoProjectId, VideoState, VideoUpload, VideoUploader, Visibility,
    check_publish_time, check_reel, check_tiktok, disclosure_step, draft_slots, due_step,
    mp4_layout, prepare_at, sponsor_ids, unacknowledged, video_container, x_post_model,
};
use serde::{Deserialize, Serialize};

use crate::ad_publishing::AdPublishing;
use crate::connections::Connections;
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::export::{ExportError, ExportTarget, ExportView};
use crate::jobs::{JobActionError, JobContext, JobHandler};
use crate::scenes::{id, parse, to_json, unexpected};
use crate::{Bardo, ConnectionError, ConnectionState, Text};

/// Why a network account cannot upload now, first thing first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UploadBlock {
    /// Bardo does not upload to this network: export it instead.
    NotOffered,
    /// The account is not signed in to the network.
    NotConnected,
    /// The network refused the account's tokens: reconnect it.
    ReconnectNeeded,
    /// An upload of this network is running or waiting.
    Uploading,
    /// The account's inbox holds as many drafts from Bardo as TikTok lets
    /// wait in 24 hours: the next one goes once a place frees
    /// (`UploadReview::drafts_free_at`).
    DraftLimit,
    /// A render of the project is running or waiting: its files may be
    /// rewritten while they are sent.
    Rendering,
    /// Nothing rendered for the account yet.
    NoRender,
    /// The rendered file was moved or deleted (#962).
    FileGone,
    /// The cut or the preset changed since the render: render again.
    RenderOutdated,
    /// The rendered file falls short of the network's specs (a Reel's,
    /// TikTok's).
    Specs,
    /// No metadata generated yet.
    NoMetadata,
    /// The metadata breaks the network's rules.
    Problems,
    /// The render shows what its posts must credit, and neither ends on an
    /// attribution card for it nor has room in the text (#442).
    Credits,
}

impl UploadBlock {
    pub const ALL: [UploadBlock; 13] = [
        UploadBlock::NotOffered,
        UploadBlock::NotConnected,
        UploadBlock::ReconnectNeeded,
        UploadBlock::Uploading,
        UploadBlock::DraftLimit,
        UploadBlock::Rendering,
        UploadBlock::NoRender,
        UploadBlock::FileGone,
        UploadBlock::RenderOutdated,
        UploadBlock::Specs,
        UploadBlock::NoMetadata,
        UploadBlock::Problems,
        UploadBlock::Credits,
    ];

    pub fn code(self) -> &'static str {
        match self {
            UploadBlock::NotOffered => "not_offered",
            UploadBlock::NotConnected => "not_connected",
            UploadBlock::ReconnectNeeded => "reconnect_needed",
            UploadBlock::Uploading => "uploading",
            UploadBlock::DraftLimit => "draft_limit",
            UploadBlock::Rendering => "rendering",
            UploadBlock::NoRender => "no_render",
            UploadBlock::FileGone => "file_gone",
            UploadBlock::RenderOutdated => "render_outdated",
            UploadBlock::Specs => "specs",
            UploadBlock::NoMetadata => "no_metadata",
            UploadBlock::Problems => "problems",
            UploadBlock::Credits => "credits",
        }
    }
}

/// One way a rendered file falls short of what the network takes, with
/// the network's own rules.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SpecProblem {
    Reel(ReelSpecProblem),
    TikTok(TikTokSpecProblem),
}

/// What a TikTok draft in the inbox needs from the creator: the caption to
/// paste in the TikTok app (the upload takes none) and whether to turn on
/// its AI-generated content label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftNote {
    pub caption: String,
    pub synthetic: bool,
}

/// The account on `network` in a Publishing stage.
fn target_on(view: &ExportView, network: Network) -> Result<ExportTarget, UploadReviewError> {
    view.targets
        .iter()
        .find(|target| target.network == network)
        .cloned()
        .ok_or(UploadReviewError::NoAccount)
}

/// What the upload review shows for one network account.
#[derive(Debug, Clone, PartialEq)]
pub struct UploadReview {
    pub project: VideoProjectId,
    pub account: NetworkAccountId,
    pub network: Network,
    pub handle: String,
    pub connection: ConnectionState,
    /// The file that goes: the account's last render.
    pub render: Option<bardo_domain::Render>,
    /// Whether `render` was made from the cut and preset as they are now.
    pub render_current: bool,
    /// The title, description (with the account's footer) and tags as the
    /// network takes them.
    pub post: Option<Post>,
    pub problems: Vec<MetadataProblem>,
    /// What keeps the rendered file from meeting the network's specs (a
    /// Reel's, TikTok's), in the order the review lists them; empty on
    /// networks without such specs.
    pub spec_problems: Vec<SpecProblem>,
    /// When the account's inbox has room for another draft again, while
    /// Bardo's drafts fill it (TikTok); `None` when one may go now.
    pub drafts_free_at: Option<SystemTime>,
    /// The account's default visibility, picked until the user changes it.
    pub visibility: Visibility,
    /// The saved thumbnail picture that can go with a long video's YouTube
    /// upload, and where it is.
    pub thumbnail: Option<(String, std::path::PathBuf)>,
    /// What a long video's YouTube post goes without (#856); it holds nothing
    /// back. Empty on any other network.
    pub lacks: Vec<crate::PostLack>,
    /// The narration was read with a realistic voice, or the cut of a
    /// *Real facts* video shows realistic synthetic pictures: the
    /// disclosure starts on.
    pub synthetic: bool,
    /// The narrator's voice (or a performed clip) turned it on: the review
    /// says so only then (#444).
    pub voice_disclosure: bool,
    /// Why the cut turned the disclosure on (#444), shown beside it so the
    /// user sees why it was on when they turn it off.
    pub synthetic_reasons: Vec<bardo_domain::SyntheticReason>,
    /// How much of the cut shows someone else's material (#444); `None`
    /// when nothing of it does. Its notice never blocks.
    pub reuse: Option<crate::ReuseNotice>,
    /// The excerpts for commentary the rendered file shows (#479); none of
    /// their warnings blocks.
    pub excerpts: Option<crate::ExcerptsNotice>,
    /// The video is much like its channel's last ones (#476). Its notice
    /// never blocks.
    pub variety: Option<crate::VarietyNotice>,
    /// The network's publication now, which the upload replaces.
    pub replaces: Option<Publication>,
    /// What the post costs and where it leaves the network's budget, on a
    /// network that bills each post (X); `None` elsewhere.
    pub cost: Option<SpendEstimate>,
    rendering: bool,
    uploading: bool,
    /// The rendered file's size now; `None` when it is gone.
    size: Option<u64>,
    /// The connected account's id on the network (Instagram's IG user id),
    /// which the upload goes to.
    destination: String,
    /// What was reviewed (render, cut, post, publication replaced), to
    /// tell when it changed.
    stamp: String,
    /// An ad's commercial disclosure and what the user acknowledges before
    /// it goes out (#282); `None` for any other project.
    pub ad: Option<AdPublishing>,
    /// The YouTube Studio page of the uploaded video, where the user can
    /// check its *Includes paid promotion*: for a YouTube post uploaded as
    /// a paid partnership; `None` otherwise.
    pub studio_link: Option<String>,
    /// What the render shows that the post credits, in the video's
    /// language (#442); empty when there is nothing to credit or say.
    pub credits: PostCredits,
    /// Where the credits are: in the text, on the render's card, or
    /// neither, which keeps the upload from going.
    pub placement: Placement,
    /// The conditions of the licences of what the render shows.
    pub conditions: Vec<bardo_domain::LicenceCondition>,
    /// What a custom bank's description read each licence as (#443).
    pub claims: Vec<crate::LicenceClaim>,
    /// How many findings of the AI review are open on the texts that go,
    /// as they read now (#796). They never block and need no tick.
    pub open_notes: usize,
}

/// What the user picked in an ad's upload review (#282), beside
/// [`UploadChoices`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdUploadChoices {
    /// The commercial disclosure; `None` keeps the review's default.
    pub disclosure: Option<CommercialDisclosure>,
    /// The brand accounts of a paid-partnership Reel, as typed.
    pub sponsors: String,
    /// The keys of the review's items the user acknowledged.
    pub acknowledged: Vec<String>,
}

impl UploadReview {
    /// The connected channel the upload goes to.
    pub fn channel(&self) -> Option<&str> {
        match &self.connection {
            ConnectionState::Connected { channel }
            | ConnectionState::ReconnectNeeded { channel } => Some(channel),
            _ => None,
        }
    }

    /// The connected account's id on the network.
    pub(crate) fn destination(&self) -> &str {
        &self.destination
    }

    /// What keeps the account from uploading, first thing first.
    pub fn block(&self) -> Option<UploadBlock> {
        self.block_of(false)
    }

    /// [`UploadReview::block`], but for the inbox's cap when the draft may
    /// wait for its place (`hold_drafts`).
    pub(crate) fn block_of(&self, hold_drafts: bool) -> Option<UploadBlock> {
        Some(match &self.connection {
            ConnectionState::Unavailable => UploadBlock::NotOffered,
            ConnectionState::NotConnected
            | ConnectionState::Connecting
            | ConnectionState::Choosing { .. } => UploadBlock::NotConnected,
            ConnectionState::ReconnectNeeded { .. } => UploadBlock::ReconnectNeeded,
            ConnectionState::Connected { .. } if self.uploading => UploadBlock::Uploading,
            ConnectionState::Connected { .. } if self.drafts_free_at.is_some() && !hold_drafts => {
                UploadBlock::DraftLimit
            }
            ConnectionState::Connected { .. } if self.rendering => UploadBlock::Rendering,
            ConnectionState::Connected { .. } if self.render.is_none() || self.size == Some(0) => {
                UploadBlock::NoRender
            }
            ConnectionState::Connected { .. } if self.size.is_none() => UploadBlock::FileGone,
            ConnectionState::Connected { .. } if !self.render_current => {
                UploadBlock::RenderOutdated
            }
            ConnectionState::Connected { .. } if !self.spec_problems.is_empty() => {
                UploadBlock::Specs
            }
            ConnectionState::Connected { .. } if self.post.is_none() => UploadBlock::NoMetadata,
            ConnectionState::Connected { .. } if !self.problems.is_empty() => UploadBlock::Problems,
            ConnectionState::Connected { .. } if self.placement == Placement::Missing => {
                UploadBlock::Credits
            }
            ConnectionState::Connected { .. } => return None,
        })
    }

    pub fn can_upload(&self) -> bool {
        self.block().is_none()
    }

    /// The choices the review starts with.
    pub fn choices(&self) -> UploadChoices {
        UploadChoices {
            visibility: self.visibility,
            made_for_kids: false,
            synthetic: self.synthetic,
            replace: false,
            publish_at: None,
            share_to_feed: true,
            cover: Duration::ZERO,
            budget: BudgetConsent::Ask,
            thumbnail: self.thumbnail.is_some(),
            hold_draft: false,
            starts_at: None,
        }
    }

    /// Where the post goes: the network's own post page (a Reel shows its
    /// caption, cover and feed choice) or a video with a title.
    pub fn is_reel(&self) -> bool {
        self.network.uploads_reels()
    }

    /// Whether the upload lands in the creator's inbox as a draft they
    /// finish in the network's app (TikTok): no visibility, publish time or
    /// made for kids, and the caption is theirs to paste.
    pub fn is_draft(&self) -> bool {
        self.network.uploads_drafts()
    }

    /// Whether Bardo makes a post with the video and the text once the
    /// network processed it (X): no title, visibility, cover or made for
    /// kids, and the network bills the post.
    pub fn is_post(&self) -> bool {
        self.network.publishes_uploads() && !self.network.uploads_reels()
    }
}

/// What the user picked in the upload review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadChoices {
    pub visibility: Visibility,
    pub made_for_kids: bool,
    /// The synthetic-content disclosure.
    pub synthetic: bool,
    /// The user confirmed the upload replaces the network's publication.
    pub replace: bool,
    /// When the network makes the video public: it goes up private until
    /// then. A scheduled upload is public at that time, whatever
    /// `visibility` says.
    pub publish_at: Option<SystemTime>,
    /// A Reel also shows in the feed.
    pub share_to_feed: bool,
    /// The frame of a Reel its cover shows, from the start.
    pub cover: Duration,
    /// Whether the user confirmed a post that reaches the network's
    /// monthly budget (X bills each post).
    pub budget: BudgetConsent,
    /// The review's thumbnail goes with the upload (YouTube).
    pub thumbnail: bool,
    /// A TikTok draft that finds the inbox full waits for its place, as the
    /// review of its batch said (#712), rather than being refused.
    pub hold_draft: bool,
    /// The upload starts no earlier than this: the network's quota of the
    /// day is used up (YouTube, #712).
    pub starts_at: Option<SystemTime>,
}

#[derive(Debug, thiserror::Error)]
pub enum UploadReviewError {
    #[error("video project not found")]
    ProjectNotFound,
    /// The channel has no account on the network.
    #[error("the channel has no account on this network")]
    NoAccount,
    #[error("the upload is blocked: {0:?}")]
    Blocked(UploadBlock),
    /// The render, the cut or the post changed since the review: review it
    /// again.
    #[error("the upload changed since the review")]
    Changed,
    /// The network has a publication and the user did not confirm the
    /// upload replaces it.
    #[error("the upload would replace the network's publication")]
    ReplaceNotConfirmed,
    /// The upload is not stopped or failed (resume), or not waiting on the
    /// network (check again).
    #[error("the upload cannot do that now")]
    NotNow,
    /// The publish time cannot be used (already past).
    #[error("the publish time cannot be used: {0}")]
    Schedule(ScheduleProblem),
    /// Neither the network nor Bardo schedules its posts (TikTok's draft
    /// is scheduled by the creator in the TikTok app).
    #[error("the network takes no publish time")]
    NoSchedule,
    /// The cover frame is past the video's end.
    #[error("the cover is past the end of the video")]
    CoverPastEnd,
    /// YouTube waits until the user accepts Bardo's privacy policy
    /// (ADR-0012).
    #[error("the privacy policy is not accepted")]
    PrivacyNotAccepted,
    /// The post would reach the network's monthly budget (X): the screen
    /// asks, with the estimate, and the user confirms or not.
    #[error("the post would reach the budget")]
    OverBudget(SpendEstimate),
    /// An ad's review asks for acknowledgements the user did not give.
    #[error("the ad's review is not acknowledged")]
    NotAcknowledged,
    /// The brand accounts typed for a paid-partnership Reel are not usable.
    #[error("the brand accounts are not usable: {0}")]
    Sponsors(SponsorError),
    #[error(transparent)]
    Job(#[from] JobActionError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl UploadReviewError {
    /// What the Publish stage says.
    pub fn message(&self) -> Text {
        match self {
            UploadReviewError::ProjectNotFound => Text::ProjectNotFound,
            UploadReviewError::NoAccount => Text::PublicationNoAccount,
            UploadReviewError::Blocked(block) => Text::UploadBlocked(*block),
            UploadReviewError::Changed => Text::UploadChanged,
            UploadReviewError::ReplaceNotConfirmed => Text::UploadReplaceNotConfirmed,
            UploadReviewError::Schedule(problem) => Text::ScheduleProblem(*problem),
            UploadReviewError::CoverPastEnd => Text::UploadCoverPastEnd,
            UploadReviewError::PrivacyNotAccepted => Text::PrivacyNotAccepted,
            UploadReviewError::OverBudget(_) => Text::BudgetReachedTitle,
            UploadReviewError::NotAcknowledged => Text::AdNotAcknowledged,
            UploadReviewError::Sponsors(error) => Text::SponsorError(*error),
            UploadReviewError::NoSchedule
            | UploadReviewError::NotNow
            | UploadReviewError::Job(_)
            | UploadReviewError::Repository(_) => Text::UploadNotStarted,
        }
    }
}

impl From<ExportError> for UploadReviewError {
    fn from(error: ExportError) -> Self {
        match error {
            ExportError::Repository(error) => UploadReviewError::Repository(error),
            ExportError::NoAccounts => UploadReviewError::NoAccount,
            _ => UploadReviewError::ProjectNotFound,
        }
    }
}

impl From<ConnectionError> for UploadReviewError {
    fn from(error: ConnectionError) -> Self {
        match error {
            ConnectionError::Repository(error) => UploadReviewError::Repository(error),
            other => UploadReviewError::Repository(RepositoryError(Box::new(other))),
        }
    }
}

/// Where an uploaded publication stands, with its job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadState {
    /// Reviewed; the job has not started yet.
    Waiting,
    /// Sending the file.
    Uploading(Progress),
    /// A try failed on the way (the network or the connection); the queue
    /// tries again shortly.
    Retrying,
    /// The network has the file and is processing it.
    Processing,
    /// On the network, private until this time, when the network makes it
    /// public.
    Scheduled(SystemTime),
    /// Scheduled in Bardo: it publishes the post at this time (its due
    /// time), with the app open. The upload waits until it may start, or
    /// waits for that time once processed.
    Due(SystemTime),
    /// Its due time passed without it (Bardo was closed): the user sends it
    /// now, gives it a new time or cancels it.
    Missed(SystemTime),
    /// The network was still processing the video when Bardo stopped
    /// waiting for it: check again later.
    StillProcessing,
    /// Over the network's publishing limit (Instagram's), or TikTok's
    /// pending drafts cap: queued until
    /// `until`, when Bardo reads the limit again; `frees` when a place
    /// frees by then, so the post goes. `used` of `total` posts in the
    /// window, when the network said.
    OverLimit {
        until: SystemTime,
        frees: bool,
        used: Option<u32>,
        total: Option<u32>,
    },
    Published,
    /// Kept private by the network although more was asked.
    Restricted,
    /// In the creator's inbox as a draft, for them to finish and post in
    /// the network's app (TikTok).
    DraftSent,
    /// The user stopped it; it resumes from what the network has.
    Stopped,
    Failed {
        failure: UploadFailure,
        /// Whether retrying the job may get it through (a video the network
        /// rejected needs a new upload).
        retryable: bool,
    },
}

impl UploadState {
    /// Whether the upload's job is running or waiting.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            UploadState::Waiting
                | UploadState::Uploading(_)
                | UploadState::Retrying
                | UploadState::Processing
                | UploadState::OverLimit { .. }
                | UploadState::Due(_)
        )
    }

    /// Whether it may still change while Bardo is open: all but a post that
    /// went, as one that failed or was stopped can be tried again in Jobs.
    pub fn may_move(&self) -> bool {
        !matches!(self, UploadState::Published | UploadState::DraftSent)
    }
}

/// Where `upload` stands given its job (`None` when the job is gone).
pub fn upload_state(upload: &Upload, job: Option<&Job>) -> UploadState {
    let status = &upload.status;
    match status {
        UploadStatus::Published => return UploadState::Published,
        UploadStatus::Restricted => return UploadState::Restricted,
        UploadStatus::DraftSent => return UploadState::DraftSent,
        UploadStatus::Scheduled => {
            if let Some(at) = upload.publish_at {
                return UploadState::Scheduled(at);
            }
        }
        _ => {}
    }
    let Some(job) = job else {
        return match status {
            UploadStatus::Failed(failure) => UploadState::Failed {
                failure: failure.clone(),
                retryable: false,
            },
            _ => UploadState::Failed {
                failure: UploadFailure::Job(JobFailureKind::Unexpected),
                retryable: false,
            },
        };
    };
    let held = held(job);
    match job.state() {
        JobState::Running if *status == UploadStatus::Processing => UploadState::Processing,
        JobState::Running => UploadState::Uploading(job.progress()),
        JobState::Queued if job.failure().is_some() => UploadState::Retrying,
        JobState::Queued if held.is_some() => {
            let held = held.expect("checked");
            UploadState::OverLimit {
                until: from_millis(held.until),
                frees: held.frees,
                used: held.used,
                total: held.total,
            }
        }
        JobState::Queued if *status == UploadStatus::Processing => UploadState::Processing,
        JobState::Queued => UploadState::Waiting,
        JobState::Cancelled => match status {
            UploadStatus::Failed(failure) => UploadState::Failed {
                failure: failure.clone(),
                retryable: job.can_retry(),
            },
            _ => UploadState::Stopped,
        },
        JobState::Failed => UploadState::Failed {
            failure: match status {
                UploadStatus::Failed(failure) => failure.clone(),
                _ => UploadFailure::Job(
                    job.failure()
                        .map_or(JobFailureKind::Unexpected, |failure| failure.kind),
                ),
            },
            retryable: job.can_retry(),
        },
        JobState::Done => match status {
            UploadStatus::Failed(failure) => UploadState::Failed {
                failure: failure.clone(),
                retryable: false,
            },
            UploadStatus::Processing => UploadState::StillProcessing,
            // A job saves how the upload went before it ends: this one was
            // read before that, and is read again in a moment.
            _ => UploadState::Uploading(job.progress()),
        },
    }
}

/// Why `job` waits queued for the publishing limit, if it does: deferred,
/// so queued with a time and no failure, and the hold in its checkpoint.
fn held(job: &Job) -> Option<Held> {
    job.checkpoint()
        .and_then(|text| serde_json::from_str::<UploadCheckpoint>(text).ok())
        .and_then(|checkpoint| checkpoint.held)
        .filter(|_| job.state() == JobState::Queued && job.run_at().is_some())
}

/// Where a publication Bardo publishes at its due time stands, when that
/// time decides it: missed, or waiting for it (to start the upload, or to
/// publish once processed). `None` otherwise.
fn due_state(publication: &Publication, job: Option<&Job>) -> Option<UploadState> {
    let due = publication.due()?;
    if publication.is_missed() {
        return Some(UploadState::Missed(due));
    }
    let job = job?;
    let waiting = job.state() == JobState::Queued
        && job.failure().is_none()
        && job.run_at().is_some()
        && held(job).is_none();
    waiting.then_some(UploadState::Due(due))
}

/// Where an uploaded publication stands, with its job among `jobs`.
pub(crate) fn upload_state_in(publication: &Publication, jobs: &[Job]) -> Option<UploadState> {
    let upload = publication.upload()?;
    let job = jobs.iter().find(|job| job.id() == upload.job);
    Some(due_state(publication, job).unwrap_or_else(|| upload_state(upload, job)))
}

/// The upload job's payload: the publication it sends, the file and what
/// goes with it, fixed when the user confirmed the review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct UploadPayload {
    project: String,
    publication: String,
    account: String,
    network: String,
    /// The render reviewed, and its file: a run refuses to send another.
    render: String,
    file: String,
    size: u64,
    title: String,
    description: String,
    tags: Vec<String>,
    visibility: String,
    made_for_kids: bool,
    synthetic: bool,
    /// The network's video, for a job that only checks on its processing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video: Option<String>,
    /// When the network makes the video public, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    publish_at: Option<u64>,
    /// A Reel also shows in the feed.
    #[serde(default = "shown_in_feed")]
    share_to_feed: bool,
    /// A Reel's cover frame, in milliseconds from the start.
    #[serde(default)]
    cover_ms: u64,
    /// The connected account's id on the network when the user confirmed:
    /// a job refuses to send to another one. Empty in jobs from before.
    #[serde(default)]
    destination: String,
    /// The thumbnail picture in the project folder, set once the network
    /// has the video (YouTube).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thumbnail: Option<String>,
    /// An ad's paid-partnership label, sent where the network takes it
    /// with the upload (#282).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    paid_partnership: bool,
    /// The brand accounts a paid-partnership Reel names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sponsors: Vec<String>,
}

/// Whether an upload job's payload sends the thumbnail picture `file`.
pub(crate) fn sends_thumbnail(payload: &str, file: &str) -> bool {
    serde_json::from_str::<UploadPayload>(payload)
        .is_ok_and(|payload| payload.thumbnail.as_deref() == Some(file))
}

fn shown_in_feed() -> bool {
    true
}

impl UploadPayload {
    fn video(&self) -> Result<VideoUpload, JobFailure> {
        Ok(VideoUpload {
            title: self.title.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
            visibility: self.visibility.parse().map_err(unexpected)?,
            made_for_kids: self.made_for_kids,
            synthetic: self.synthetic,
            publish_at: self.publish_at.map(from_millis),
            share_to_feed: self.share_to_feed,
            cover: Duration::from_millis(self.cover_ms),
            paid_partnership: self.paid_partnership,
            sponsors: self.sponsors.clone(),
        })
    }
}

fn from_millis(millis: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
}

fn to_millis(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// How far an upload job got: the bytes the network confirmed, and the
/// video once the network has the whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct UploadCheckpoint {
    confirmed: u64,
    video: Option<String>,
    /// Waiting for the publishing limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    held: Option<Held>,
    /// The video the network dropped (Instagram expires an unpublished
    /// container): the file goes again in a new one, whatever video the
    /// payload or the job's session names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dropped: Option<String>,
    /// How many times the file went again so far.
    #[serde(default, skip_serializing_if = "is_zero")]
    restarts: u32,
    /// When the network started each session of the job in the last 24
    /// hours, in Unix milliseconds: each TikTok init may hold a draft
    /// against the inbox's cap from then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sessions: Vec<u64>,
    /// A post the job asked for and does not know the end of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    posting: Option<Posting>,
}

/// A request to publish whose end the job does not know: its answer never
/// came, the network failed on it, or Bardo closed while it waited. The
/// network may have made the post, so the job looks for it before it asks
/// again (ADR-0030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Posting {
    /// When the first such request went, in Unix milliseconds: the post
    /// is no older.
    since: u64,
    /// Its price is in Costs already, as what X may have billed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recorded: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// How many times an upload goes again in a new container before it fails:
/// a network that keeps dropping it won't take it on the next try either.
const MAX_RESTARTS: u32 = 2;

/// How often an upload that waits for TikTok's drafts cap looks for a
/// place: Bardo's own drafts may not fill it, and those ahead may be
/// cancelled.
const RECHECK_DRAFTS: Duration = Duration::from_secs(60 * 60);

/// Why a job waits queued: the publishing limit, read again `until` (Unix
/// milliseconds), with what the network said of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Held {
    until: u64,
    /// A place frees by `until` (Bardo's own oldest post leaves the
    /// window), so the post goes then; otherwise Bardo reads again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    frees: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    used: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total: Option<u32>,
}

/// The part of an upload job's progress the file takes; processing takes
/// the rest.
fn sending_progress(confirmed: u64, size: u64) -> Progress {
    Progress::of(confirmed.saturating_mul(9), size.saturating_mul(10).max(1))
}

/// A job failure and, when it ends the upload, why for the publication.
/// Transient ones leave the publication as it is: the queue tries again.
fn failure_of(error: &UploadError, network: Network) -> (JobFailure, Option<UploadFailure>) {
    let (kind, failure) = match error.kind {
        UploadErrorKind::SignedOut | UploadErrorKind::Refused => (
            JobFailureKind::KeyRejected,
            Some(UploadFailure::ReconnectNeeded),
        ),
        UploadErrorKind::QuotaExceeded => (
            JobFailureKind::LimitReached,
            Some(UploadFailure::QuotaExceeded),
        ),
        UploadErrorKind::UploadLimit => (
            JobFailureKind::LimitReached,
            Some(UploadFailure::UploadLimit),
        ),
        UploadErrorKind::NotAllowed => (
            JobFailureKind::NotAllowed,
            Some(UploadFailure::Job(JobFailureKind::NotAllowed)),
        ),
        // Refused as sent (the label, a text it has already, the length):
        // only the network's own words say what to change.
        UploadErrorKind::LabelRefused | UploadErrorKind::Duplicate | UploadErrorKind::Invalid => (
            JobFailureKind::UnexpectedAnswer,
            Some(UploadFailure::Refused(
                in_its_words(&error.detail).to_owned(),
            )),
        ),
        UploadErrorKind::RateLimited
        | UploadErrorKind::NetworkDown
        | UploadErrorKind::Unreachable => (JobFailureKind::ProviderUnavailable, None),
        // The post may be live: the job does not ask again by itself.
        UploadErrorKind::AnswerLost => (
            JobFailureKind::AnswerLost,
            Some(UploadFailure::Job(JobFailureKind::AnswerLost)),
        ),
        // Not ready and expired are handled where they come (publishing);
        // anywhere else they are answers Bardo did not expect.
        UploadErrorKind::Unexpected | UploadErrorKind::NotReady | UploadErrorKind::Expired => (
            JobFailureKind::UnexpectedAnswer,
            Some(UploadFailure::Job(JobFailureKind::UnexpectedAnswer)),
        ),
        UploadErrorKind::Local => (
            JobFailureKind::Media,
            Some(UploadFailure::Job(JobFailureKind::Media)),
        ),
        // YouTube may not schedule a time already past: the user reviews
        // the upload again with a new time.
        UploadErrorKind::Late | UploadErrorKind::ScheduleRefused => (
            JobFailureKind::NotAllowed,
            Some(UploadFailure::ScheduleMissed),
        ),
        UploadErrorKind::NotFound => (
            JobFailureKind::UnexpectedAnswer,
            Some(UploadFailure::Removed),
        ),
    };
    let detail = format!("{}: {}", network.brand(), error.detail);
    (JobFailure::new(kind, detail), failure)
}

/// `detail` as the network said it, without the `HTTP 403: ` of the log and
/// the period, which the sentence that quotes it has.
fn in_its_words(detail: &str) -> &str {
    detail
        .strip_prefix("HTTP ")
        .and_then(|rest| rest.split_once(": "))
        .filter(|(status, _)| status.parse::<u16>().is_ok())
        .map_or(detail, |(_, words)| words)
        .trim_end_matches('.')
}

/// A token for the account, as an upload wants it.
pub(crate) fn access_token(
    connections: &Connections,
    account: &NetworkAccount,
) -> Result<SecretText, UploadError> {
    match connections.access_token(account) {
        Ok(tokens) => Ok(SecretText::new(tokens.access_token())),
        Err(ConnectionError::SignIn(_, failure))
            if matches!(
                failure.kind,
                SignInFailureKind::NetworkDown
                    | SignInFailureKind::Unreachable
                    | SignInFailureKind::LimitReached
            ) =>
        {
            Err(UploadError::new(
                UploadErrorKind::Unreachable,
                format!("could not refresh the sign-in: {}", failure.detail),
            ))
        }
        Err(ConnectionError::Store(error)) => Err(UploadError::new(
            UploadErrorKind::Local,
            format!("could not read the sign-in: {error}"),
        )),
        Err(error) => Err(UploadError::new(
            UploadErrorKind::SignedOut,
            error.to_string(),
        )),
    }
}

/// The publication an upload job sends, read from its payload.
pub(crate) fn job_publication(job: &Job) -> Option<PublicationId> {
    if job.kind() != JobKind::Upload {
        return None;
    }
    let payload: UploadPayload = serde_json::from_str(job.payload()).ok()?;
    id(&payload.publication).ok()
}

/// The network and the account an upload job sends to.
pub(crate) fn job_account(job: &Job) -> Option<(Network, NetworkAccountId)> {
    if job.kind() != JobKind::Upload {
        return None;
    }
    let payload: UploadPayload = serde_json::from_str(job.payload()).ok()?;
    Some((payload.network.parse().ok()?, id(&payload.account).ok()?))
}

/// Runs uploads.
pub(crate) struct UploadHandler {
    pub(crate) publications: Arc<dyn PublicationRepository>,
    pub(crate) accounts: Arc<dyn NetworkAccountRepository>,
    pub(crate) renders: Arc<dyn RenderRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) connections: Connections,
    pub(crate) uploaders: Vec<Arc<dyn VideoUploader>>,
    /// Every job, to count the drafts an account's inbox holds.
    pub(crate) jobs: Arc<dyn JobRepository>,
    /// When this session of Bardo opened: a due time that passed before
    /// it passed while Bardo was closed (`bardo_domain::due_step`).
    pub(crate) opened_at: SystemTime,
    /// Records the posts X bills.
    pub(crate) costs: CostBook,
}

/// The upload jobs that send to `creator` (the connected identity) on
/// `network`, from any of the profile's accounts, with where each got. Jobs
/// that only check on a sent video are left out: their upload has its own
/// job.
fn creator_jobs(jobs: Vec<Job>, network: Network, creator: &str) -> Vec<(Job, UploadCheckpoint)> {
    if creator.is_empty() {
        return Vec::new();
    }
    jobs.into_iter()
        .filter(|job| job.kind() == JobKind::Upload)
        .filter(|job| {
            serde_json::from_str::<UploadPayload>(job.payload()).is_ok_and(|payload| {
                payload.network == network.code()
                    && payload.destination == creator
                    && payload.video.is_none()
            })
        })
        .map(|job| {
            let checkpoint = checkpoint_of(&job);
            (job, checkpoint)
        })
        .collect()
}

fn checkpoint_of(job: &Job) -> UploadCheckpoint {
    job.checkpoint()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

/// Whether `job` asked for a post and never knew the end of it.
pub(crate) fn asked_for_post(job: &Job) -> bool {
    checkpoint_of(job).posting.is_some()
}

/// Whether the network may have a post of the upload `job` stopped at.
/// Where the file is the post (YouTube, TikTok), a session is enough, since
/// the answer to its last bytes may have been lost; elsewhere what was sent
/// is no post until Bardo asks for it.
pub(crate) fn may_be_there(job: &Job, network: Network) -> bool {
    let Ok(payload) = serde_json::from_str::<UploadPayload>(job.payload()) else {
        return true;
    };
    let checkpoint = checkpoint_of(job);
    if checkpoint.posting.is_some() {
        return true;
    }
    // A job that only goes on with a video sent before: what became of it
    // is in the job that sent it.
    if checkpoint.dropped.is_none() && payload.video.is_some() {
        return true;
    }
    !network.schedules_in_app()
        && (checkpoint.video.is_some()
            || !checkpoint.sessions.is_empty()
            || job.external_handle().is_some())
}

/// The drafts of `jobs` (see [`creator_jobs`]) in the inbox's window, and how
/// many of them still wait to start their first. Each session a job started
/// is one, since TikTok may hold each init's draft, even one that failed
/// after it started; a job that runs or waits before its first may start one
/// any moment.
fn drafts_of(jobs: &[(Job, UploadCheckpoint)]) -> (Vec<SystemTime>, usize) {
    let sent = jobs
        .iter()
        .flat_map(|(_, checkpoint)| checkpoint.sessions.iter().copied().map(from_millis))
        .collect();
    let waiting = jobs
        .iter()
        .filter(|(job, checkpoint)| checkpoint.sessions.is_empty() && job.state().is_active())
        .count();
    (sent, waiting)
}

/// The room the inbox has for the draft of `job`, once those before it went:
/// of the uploads that wait to start one, only those queued before it count,
/// so the first of several always goes when a place frees. `jobs` are in the
/// order they were queued.
fn room_for(jobs: Vec<(Job, UploadCheckpoint)>, job: JobId, now: SystemTime) -> DraftRoom {
    let own = jobs.iter().position(|(other, _)| other.id() == job);
    let ahead: Vec<_> = jobs
        .into_iter()
        .enumerate()
        .filter(|(at, (other, checkpoint))| {
            other.id() != job
                && (!checkpoint.sessions.is_empty() || own.is_none_or(|own| *at < own))
        })
        .map(|(_, job)| job)
        .collect();
    let (sent, waiting) = drafts_of(&ahead);
    next_draft(&sent, waiting, now)
}

/// The room left for one more draft after `waiting` others go.
fn next_draft(sent: &[SystemTime], waiting: usize, now: SystemTime) -> DraftRoom {
    let slots = draft_slots(sent, now, waiting + TIKTOK_PENDING_DRAFTS as usize);
    match slots[waiting] {
        at if at > now => DraftRoom::Full { at },
        _ => DraftRoom::Room {
            left: slots[waiting..].iter().filter(|at| **at <= now).count() as u32,
        },
    }
}

/// The post X bills for `text`, as the budget check plans it.
pub(crate) fn post_call(text: &str) -> PlannedCall {
    PlannedCall::new(Provider::X, CostPurpose::Post, 1).with_model(x_post_model(text))
}

/// Why a job of a scheduled upload stops when its due time passed without
/// it: not retried, so it waits for the user.
fn missed() -> JobFailure {
    JobFailure::new(
        JobFailureKind::Missed,
        "the scheduled upload's due time passed without it",
    )
}

/// An upload job as the adapter sees it: tokens from the connection, the
/// file from the project folder, the session and confirmed bytes saved
/// with the job.
struct JobRun<'a> {
    cx: &'a mut JobContext,
    handler: &'a UploadHandler,
    account: &'a NetworkAccount,
    project: VideoProjectId,
    payload: &'a UploadPayload,
    checkpoint: UploadCheckpoint,
    /// The open file and where it is.
    reader: Option<(Box<dyn Read + Send>, u64)>,
}

impl JobRun<'_> {
    fn local(error: impl std::fmt::Display) -> UploadError {
        UploadError::new(UploadErrorKind::Local, error.to_string())
    }
}

impl UploadRun for JobRun<'_> {
    fn access_token(&mut self) -> Result<SecretText, UploadError> {
        access_token(&self.handler.connections, self.account)
    }

    fn size(&self) -> u64 {
        self.payload.size
    }

    fn read(&mut self, offset: u64, len: usize) -> Result<Vec<u8>, UploadError> {
        if self.reader.as_ref().is_none_or(|(_, at)| *at != offset) {
            let mut file = self
                .handler
                .files
                .open(self.project, &self.payload.file)
                .map_err(Self::local)?;
            let skipped = std::io::copy(&mut (&mut file).take(offset), &mut std::io::sink())
                .map_err(Self::local)?;
            if skipped != offset {
                return Err(Self::local("the file is shorter than its upload"));
            }
            self.reader = Some((file, offset));
        }
        let (file, at) = self.reader.as_mut().expect("opened above");
        let mut bytes = Vec::with_capacity(len);
        file.take(len as u64)
            .read_to_end(&mut bytes)
            .map_err(Self::local)?;
        *at += bytes.len() as u64;
        Ok(bytes)
    }

    fn session(&self) -> Option<String> {
        live_session(self.cx, &self.checkpoint)
    }

    fn session_started(&mut self, session: &str) -> Result<(), UploadError> {
        self.cx.save_external_handle(session).map_err(Self::local)?;
        self.checkpoint.confirmed = 0;
        let now = bardo_domain::now();
        let window = now.checked_sub(TIKTOK_DRAFT_WINDOW).map_or(0, to_millis);
        self.checkpoint.sessions.retain(|at| *at > window);
        self.checkpoint.sessions.push(to_millis(now));
        self.cx
            .save_checkpoint(
                to_json(&self.checkpoint),
                sending_progress(0, self.payload.size),
            )
            .map_err(Self::local)
    }

    fn confirmed(&mut self, bytes: u64) -> Result<(), UploadError> {
        self.checkpoint.confirmed = bytes;
        self.cx
            .save_checkpoint(
                to_json(&self.checkpoint),
                sending_progress(bytes, self.payload.size),
            )
            .map_err(Self::local)
    }

    fn resumed(&self) -> u64 {
        self.checkpoint.confirmed
    }

    fn should_stop(&self) -> bool {
        self.cx.should_stop()
    }

    /// The account's id on the network the user reviewed the upload for,
    /// not Bardo's account id.
    fn account(&self) -> &str {
        self.payload.destination.as_str()
    }
}

/// The upload session the job started at the network, unless it is the
/// one the network dropped.
fn live_session(cx: &JobContext, checkpoint: &UploadCheckpoint) -> Option<String> {
    cx.external_handle()
        .filter(|handle| checkpoint.dropped.as_deref() != Some(*handle))
        .map(str::to_owned)
}

/// How the publish step of a processed upload ended, short of a failure.
enum Publishing {
    Done,
    /// The run was told to stop before the post went.
    Stopped,
    /// The network is not done with it after all: check again.
    NotReady,
    /// Over the publishing limit.
    Held(Held),
    /// The network dropped it: send it again.
    Expired,
}

impl UploadHandler {
    /// Applies `step` to the stored publication and saves its upload,
    /// unless it was replaced since (also while this saves).
    fn update(
        &self,
        id: PublicationId,
        job: JobId,
        step: impl FnOnce(&mut Publication) -> Result<(), bardo_domain::InvalidUploadTransition>,
    ) -> Result<(), JobFailure> {
        let Some(mut publication) = self.publications.publication(id).map_err(unexpected)? else {
            return Ok(());
        };
        if publication.upload().is_none_or(|upload| upload.job != job) {
            return Ok(());
        }
        step(&mut publication).map_err(unexpected)?;
        self.publications
            .save_upload(&publication)
            .map(drop)
            .map_err(unexpected)
    }

    /// Claims the scheduled upload for this job's run (`bardo_domain::due`):
    /// false when another run has it, or it is no longer this job's to
    /// publish (replaced, cancelled, missed).
    fn claim(&self, id: PublicationId, job: JobId) -> Result<bool, JobFailure> {
        let Some(publication) = self.publications.publication(id).map_err(unexpected)? else {
            return Ok(false);
        };
        if publication.upload().is_none_or(|upload| upload.job != job) {
            return Ok(false);
        }
        let claimed = self
            .publications
            .claim_upload(&publication, bardo_domain::now())
            .map_err(unexpected)?;
        if !claimed {
            tracing::info!("a scheduled upload was not this run's to publish");
        }
        Ok(claimed)
    }

    /// Whether the project's render is still the one reviewed, with the
    /// same file: a render made while the upload was stopped rewrote it.
    fn render_unchanged(
        &self,
        project: VideoProjectId,
        payload: &UploadPayload,
    ) -> Result<bool, JobFailure> {
        let render = self
            .renders
            .renders(project)
            .map_err(unexpected)?
            .into_iter()
            .find(|render| render.id.to_string() == payload.render);
        Ok(render.is_some_and(|render| render.file == payload.file)
            && self
                .files
                .size(project, &payload.file)
                .is_ok_and(|size| size == payload.size))
    }

    /// Sets the video's thumbnail (YouTube) and records how it went. It
    /// never fails the upload: the video is up either way, and the user
    /// can set the picture in the network's own studio.
    #[allow(clippy::too_many_arguments)]
    fn send_thumbnail(
        &self,
        uploader: &dyn VideoUploader,
        account: &NetworkAccount,
        payload: &UploadPayload,
        file: &str,
        video: &str,
        publication: PublicationId,
        job: JobId,
    ) -> Result<(), JobFailure> {
        let project: VideoProjectId = id(&payload.project)?;
        let result = match self.files.read(project, file) {
            Ok(image) => access_token(&self.connections, account)
                .and_then(|token| uploader.set_thumbnail(&token, video, &image)),
            Err(error) => Err(UploadError::new(
                UploadErrorKind::Local,
                format!("the picture could not be read: {error}"),
            )),
        };
        if let Err(error) = &result {
            tracing::warn!("the thumbnail was not set: {error}");
        }
        let outcome = ThumbnailOutcome::of(&result);
        self.update(publication, job, |p| {
            if let Some(upload) = p.upload_mut() {
                upload.thumbnail = Some(outcome);
            }
            Ok(())
        })
    }

    /// Records why the upload failed and hands the failure to the queue.
    fn failed(
        &self,
        id: PublicationId,
        job: JobId,
        error: &UploadError,
        network: Network,
    ) -> JobFailure {
        let (failure, reason) = failure_of(error, network);
        if let Some(reason) = reason
            && let Err(error) = self.update(id, job, |p| {
                p.upload_mut().map_or(Ok(()), |upload| upload.fail(reason))
            })
        {
            tracing::warn!("could not record the upload failure: {}", error.detail);
        }
        failure
    }

    /// Marks the scheduled upload missed: it waits for the user.
    fn miss(&self, id: PublicationId, job: JobId, network: Network) -> JobFailure {
        match self.update(id, job, |p| p.upload_mut().map_or(Ok(()), Upload::miss)) {
            Ok(()) => tracing::info!(
                network = network.code(),
                "a scheduled upload missed its due time"
            ),
            Err(error) => tracing::warn!("could not mark the upload missed: {}", error.detail),
        }
        missed()
    }

    fn send(
        &self,
        cx: &mut JobContext,
        payload: &UploadPayload,
        account: &NetworkAccount,
        uploader: &dyn VideoUploader,
        checkpoint: UploadCheckpoint,
    ) -> Result<Option<UploadCheckpoint>, UploadError> {
        let project: VideoProjectId = id(&payload.project)
            .map_err(|failure| UploadError::new(UploadErrorKind::Local, failure.detail))?;
        let video = payload
            .video()
            .map_err(|failure| UploadError::new(UploadErrorKind::Local, failure.detail))?;
        let mut run = JobRun {
            cx,
            handler: self,
            account,
            project,
            payload,
            checkpoint,
            reader: None,
        };
        match uploader.upload(&video, &mut run)? {
            UploadOutcome::Stopped => Ok(None),
            UploadOutcome::Uploaded(video) => {
                let mut checkpoint = run.checkpoint;
                checkpoint.confirmed = payload.size;
                checkpoint.video = Some(video.id);
                checkpoint.dropped = None;
                run.cx
                    .save_checkpoint(to_json(&checkpoint), sending_progress(9, 10))
                    .map_err(JobRun::local)?;
                Ok(Some(checkpoint))
            }
        }
    }

    /// Whether the account is still connected to the one the user
    /// reviewed the upload for: reconnected to another, the upload would go
    /// there.
    fn check_target(
        &self,
        account: &NetworkAccount,
        payload: &UploadPayload,
    ) -> Result<bool, UploadError> {
        if payload.destination.is_empty() {
            return Ok(true);
        }
        let identity = self
            .connections
            .identity(account)
            .map_err(|error| UploadError::new(UploadErrorKind::SignedOut, error.to_string()))?;
        Ok(identity.id == payload.destination)
    }

    /// When the account is over the network's publishing limit, how long
    /// the upload waits; `None` when it may go now or the network has no
    /// limit. A limit Bardo may not read does not hold the upload: the
    /// network enforces it when publishing anyway.
    fn limit_hold(
        &self,
        uploader: &dyn VideoUploader,
        account: &NetworkAccount,
        payload: &UploadPayload,
    ) -> Result<Option<Held>, UploadError> {
        let token = access_token(&self.connections, account)?;
        let limit = match uploader.publishing_limit(&token, &payload.destination) {
            Ok(Some(limit)) => limit,
            Ok(None) => return Ok(None),
            Err(error) if error.kind == UploadErrorKind::NotAllowed => {
                tracing::warn!(
                    network = account.network.code(),
                    "could not read the publishing limit: {}",
                    error.detail
                );
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        if limit.has_room() {
            return Ok(None);
        }
        let published = self
            .publications
            .all_publications(account.owner)
            .map_err(|error| UploadError::new(UploadErrorKind::Local, error.to_string()))?
            .into_iter()
            .filter(|publication| {
                publication.account == account.id
                    && publication
                        .upload()
                        .is_some_and(|upload| upload.status == UploadStatus::Published)
            })
            .map(|publication| publication.posted_at)
            .collect::<Vec<_>>();
        let next = limit.next_try(bardo_domain::now(), &published);
        tracing::info!(
            network = account.network.code(),
            used = limit.used,
            total = limit.total,
            "an upload waits for the publishing limit"
        );
        Ok(Some(Held {
            until: to_millis(next.at),
            frees: next.frees,
            used: Some(limit.used),
            total: Some(limit.total),
        }))
    }

    /// The room in `creator`'s inbox for the draft of `job`.
    fn room_for_draft(
        &self,
        account: &NetworkAccount,
        job: JobId,
        creator: &str,
        now: SystemTime,
    ) -> DraftRoom {
        let jobs = match self.jobs.list(account.owner) {
            Ok(jobs) => jobs,
            Err(error) => {
                tracing::warn!("could not read the upload jobs: {error}");
                Vec::new()
            }
        };
        room_for(creator_jobs(jobs, account.network, creator), job, now)
    }

    /// How long an upload TikTok refused for its pending drafts cap waits:
    /// until a place frees in the window when Bardo's other drafts to
    /// `creator` fill it, else an hour (drafts from other apps fill it, and
    /// Bardo cannot tell when they leave).
    fn drafts_hold(&self, account: &NetworkAccount, job: JobId, creator: &str) -> Held {
        let now = bardo_domain::now();
        let (until, frees) = match self.room_for_draft(account, job, creator, now) {
            DraftRoom::Full { at } => (at, true),
            DraftRoom::Room { .. } => (now + RECHECK_DRAFTS, false),
        };
        tracing::info!(
            network = account.network.code(),
            "an upload waits for the inbox's drafts cap"
        );
        Held {
            until: to_millis(until),
            frees,
            used: Some(TIKTOK_PENDING_DRAFTS),
            total: Some(TIKTOK_PENDING_DRAFTS),
        }
    }

    /// Leaves the job queued until `held.until`, keeping where it got.
    fn hold(
        cx: &mut JobContext,
        checkpoint: UploadCheckpoint,
        held: Held,
        size: u64,
    ) -> Result<(), JobFailure> {
        Self::hold_and_look(cx, checkpoint, held, size, from_millis(held.until))
    }

    /// Leaves a draft queued for its place in the inbox. One may free
    /// before `held.until`, when an upload ahead of it is cancelled, so it
    /// looks now and then.
    fn hold_draft(
        cx: &mut JobContext,
        checkpoint: UploadCheckpoint,
        held: Held,
        size: u64,
    ) -> Result<(), JobFailure> {
        let again = from_millis(held.until).min(bardo_domain::now() + RECHECK_DRAFTS);
        Self::hold_and_look(cx, checkpoint, held, size, again)
    }

    fn hold_and_look(
        cx: &mut JobContext,
        mut checkpoint: UploadCheckpoint,
        held: Held,
        size: u64,
        again: SystemTime,
    ) -> Result<(), JobFailure> {
        checkpoint.held = Some(held);
        let progress = match checkpoint.video {
            Some(_) => sending_progress(9, 10),
            None => sending_progress(checkpoint.confirmed, size),
        };
        cx.save_checkpoint(to_json(&checkpoint), progress)
            .map_err(unexpected)?;
        cx.defer(again);
        Ok(())
    }

    /// Leaves a processed upload queued until its due time, holding no
    /// place in the queue, with where it got.
    fn wait_for_due(
        cx: &mut JobContext,
        mut checkpoint: UploadCheckpoint,
        due: SystemTime,
    ) -> Result<(), JobFailure> {
        checkpoint.held = None;
        cx.save_checkpoint(to_json(&checkpoint), sending_progress(9, 10))
            .map_err(unexpected)?;
        cx.defer(due);
        Ok(())
    }

    /// The network dropped `video` before it was published: the job sends
    /// the file again, from its first byte, right away, at most
    /// [`MAX_RESTARTS`] times. The checkpoint goes first, so a job stopped
    /// in between still starts over.
    fn start_over(
        &self,
        cx: &mut JobContext,
        checkpoint: &UploadCheckpoint,
        video: &str,
        publication: PublicationId,
        job: JobId,
        network: Network,
    ) -> Result<(), JobFailure> {
        if checkpoint.restarts >= MAX_RESTARTS {
            let error = UploadError::new(
                UploadErrorKind::Unexpected,
                "the network dropped the upload again",
            );
            return Err(self.failed(publication, job, &error, network));
        }
        let restarted = UploadCheckpoint {
            dropped: Some(video.to_owned()),
            restarts: checkpoint.restarts + 1,
            ..UploadCheckpoint::default()
        };
        cx.save_checkpoint(to_json(&restarted), Progress::of(0, 1))
            .map_err(unexpected)?;
        self.update(publication, job, |p| {
            p.upload_mut().map_or(Ok(()), Upload::expired)
        })?;
        tracing::info!("the network dropped an upload; it goes again");
        cx.defer(bardo_domain::now());
        Ok(())
    }

    /// Records the post X bills, under the project and its channel.
    fn record_post(&self, payload: &UploadPayload, job: JobId) {
        let Ok(project) = id::<VideoProjectId>(&payload.project) else {
            return;
        };
        self.costs.record_for_project(
            PaidCall {
                provider: Provider::X,
                model: x_post_model(&payload.description),
                purpose: CostPurpose::Post,
                usage: Metered::posts(1),
                job: Some(job),
                reported: None,
            },
            project,
        );
    }

    /// The answer to a request says `post` was made now: on the
    /// publication, and in Costs when the network bills it.
    fn published(
        &self,
        payload: &UploadPayload,
        post: NetworkPost,
        publication: PublicationId,
        job: JobId,
        network: Network,
    ) -> Result<(), JobFailure> {
        if let Some(issue) = &post.issue {
            tracing::info!(network = network.code(), %issue, "published with an issue");
        }
        tracing::info!(network = network.code(), "a post is up");
        if network.bills_posts() {
            self.record_post(payload, job);
        }
        self.update(publication, job, |p| p.published(post, bardo_domain::now()))
    }

    /// The network shows `post`, made by a request of `posting` whose
    /// answer never came: on the publication as posted when that request
    /// went, and in Costs unless that request is there already.
    fn posted(
        &self,
        payload: &UploadPayload,
        post: NetworkPost,
        posting: Posting,
        publication: PublicationId,
        job: JobId,
        network: Network,
    ) -> Result<(), JobFailure> {
        if network.bills_posts() && !posting.recorded {
            self.record_post(payload, job);
        }
        self.update(publication, job, |p| {
            p.published(post, from_millis(posting.since))
        })
    }

    /// The post an earlier request of the job made with `video`, when the
    /// job does not know how that request ended.
    fn find_post(
        &self,
        uploader: &dyn VideoUploader,
        account: &NetworkAccount,
        payload: &UploadPayload,
        video: &str,
        posting: Posting,
    ) -> Result<Option<NetworkPost>, UploadError> {
        let token = access_token(&self.connections, account)?;
        uploader.find_post(
            &token,
            &payload.destination,
            video,
            from_millis(posting.since),
        )
    }

    /// Publishes the processed upload `video`, within the publishing limit.
    ///
    /// A post cannot be asked for twice, so the job keeps that it asked
    /// before it does (`checkpoint.posting`), and a run that finds that
    /// mark looks for the post before anything else (`run`): the earlier
    /// request may have made it. A request whose answer never came fails
    /// the job once, after one look, with its price in Costs (ADR-0030).
    #[allow(clippy::too_many_arguments)]
    fn publish(
        &self,
        cx: &mut JobContext,
        checkpoint: &mut UploadCheckpoint,
        uploader: &dyn VideoUploader,
        account: &NetworkAccount,
        payload: &UploadPayload,
        video: &str,
        publication: PublicationId,
        job: JobId,
        network: Network,
    ) -> Result<Publishing, JobFailure> {
        match self.limit_hold(uploader, account, payload) {
            Ok(Some(held)) => return Ok(Publishing::Held(held)),
            Ok(None) => {}
            Err(error) => return Err(self.failed(publication, job, &error, network)),
        }
        let upload = payload.video()?;
        let token = match access_token(&self.connections, account) {
            Ok(token) => token,
            Err(error) => return Err(self.failed(publication, job, &error, network)),
        };
        // Told to stop since the run last looked: no post starts now.
        if cx.should_stop() {
            return Ok(Publishing::Stopped);
        }
        // Kept before the request goes: a run cut short while it waits for
        // the answer looks for the post before it asks again. A mark that
        // cannot be kept (the run lost the job) stops the run here.
        let earlier = checkpoint.posting;
        let posting = earlier.unwrap_or(Posting {
            since: to_millis(bardo_domain::now()),
            recorded: false,
        });
        checkpoint.posting = Some(posting);
        cx.save_checkpoint(to_json(checkpoint), sending_progress(9, 10))
            .map_err(unexpected)?;
        let error = match uploader.publish(&token, &payload.destination, video, &upload) {
            Ok(post) => {
                self.published(payload, post, publication, job, network)?;
                return Ok(Publishing::Done);
            }
            Err(error) => error,
        };
        let look = || self.find_post(uploader, account, payload, video, posting);
        match error.kind {
            // Sent, and no answer: the post may be live. One look for it;
            // when it does not show (yet), the job stops here with what
            // the network may have billed in Costs, and looks again when
            // the user retries.
            UploadErrorKind::AnswerLost => {
                // This request is not in Costs yet, whatever an earlier
                // one is.
                let asked = Posting {
                    recorded: false,
                    ..posting
                };
                if let Ok(Some(post)) = look() {
                    self.posted(payload, post, asked, publication, job, network)?;
                    return Ok(Publishing::Done);
                }
                Err(self.maybe_posted(
                    cx,
                    checkpoint,
                    asked,
                    payload,
                    publication,
                    job,
                    network,
                    &error,
                ))
            }
            // The network says it has this post already, after a request
            // of the job whose end is not known: that request made it,
            // though a look before this one did not show it.
            UploadErrorKind::Duplicate if earlier.is_some() => {
                if let Ok(Some(post)) = look() {
                    self.posted(payload, post, posting, publication, job, network)?;
                    return Ok(Publishing::Done);
                }
                Err(self.maybe_posted(
                    cx,
                    checkpoint,
                    posting,
                    payload,
                    publication,
                    job,
                    network,
                    &error,
                ))
            }
            // The network failed on the request and may have made the post
            // all the same: the mark stays for the queue's next attempt.
            UploadErrorKind::NetworkDown => Err(self.failed(publication, job, &error, network)),
            _ => {
                // Refused, or never sent: this request made no post. An
                // earlier one still may have.
                if earlier.is_none() {
                    checkpoint.posting = None;
                    cx.save_checkpoint(to_json(checkpoint), sending_progress(9, 10))
                        .map_err(unexpected)?;
                }
                match error.kind {
                    UploadErrorKind::NotReady => Ok(Publishing::NotReady),
                    UploadErrorKind::Expired => Ok(Publishing::Expired),
                    // Over the limit after all (another app published in
                    // between): read it again later.
                    UploadErrorKind::UploadLimit => Ok(Publishing::Held(Held {
                        until: to_millis(bardo_domain::now() + LIMIT_RECHECK),
                        frees: false,
                        used: None,
                        total: None,
                    })),
                    _ => Err(self.failed(publication, job, &error, network)),
                }
            }
        }
    }

    /// The post of `posting` may be live and the network does not show it:
    /// its price goes to Costs unless it is there, the upload fails saying
    /// so, and the mark stays for the user's retry to look again.
    #[allow(clippy::too_many_arguments)]
    fn maybe_posted(
        &self,
        cx: &mut JobContext,
        checkpoint: &mut UploadCheckpoint,
        posting: Posting,
        payload: &UploadPayload,
        publication: PublicationId,
        job: JobId,
        network: Network,
        error: &UploadError,
    ) -> JobFailure {
        if network.bills_posts() && !posting.recorded {
            self.record_post(payload, job);
        }
        checkpoint.posting = Some(Posting {
            recorded: network.bills_posts(),
            ..posting
        });
        let lost = UploadError::new(UploadErrorKind::AnswerLost, error.detail.clone());
        let failure = self.failed(publication, job, &lost, network);
        // After the failure is on the publication: a mark that cannot be
        // kept costs a second record at most.
        if let Err(error) = cx.save_checkpoint(to_json(checkpoint), sending_progress(9, 10)) {
            tracing::warn!("could not keep that the post is in Costs: {error}");
        }
        failure
    }
}

impl JobHandler for UploadHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: UploadPayload = parse(payload)?;
        let publication_id: PublicationId = id(&payload.publication)?;
        let job = cx.id();
        let Some(publication) = self
            .publications
            .publication(publication_id)
            .map_err(unexpected)?
        else {
            // Replaced or removed since: nothing to send.
            return Ok(());
        };
        let Some(upload) = publication.upload() else {
            return Ok(());
        };
        if upload.job != job || upload.status.is_on_network() {
            return Ok(());
        }
        let network: Network = payload.network.parse().map_err(unexpected)?;
        // Queued before the privacy policy changed, or resumed by the
        // agent: YouTube still waits for it (ADR-0012).
        if !self.connections.may_call(network) {
            return Err(JobFailure::new(
                JobFailureKind::NotAllowed,
                "accept Bardo's privacy policy in Settings › About first",
            ));
        }
        // A scheduled upload Bardo publishes itself (`bardo_domain::due`):
        // what its due time allows now. Nothing goes once it is missed.
        let due = publication.due();
        // Missed after its claim: the cut-short run may have published it,
        // so the run only asks the network what it has, and sends nothing.
        let mut check_only = false;
        if let Some(due) = due {
            if upload.is_missed() {
                return Err(missed());
            }
            match due_step(due, upload.claimed_at, bardo_domain::now(), self.opened_at) {
                DueStep::Wait(at) => {
                    cx.defer(at);
                    return Ok(());
                }
                DueStep::Prepare => {}
                DueStep::Publish => {
                    if !self.claim(publication_id, job)? {
                        return Ok(());
                    }
                }
                DueStep::Missed => {
                    let sent = cx
                        .checkpoint()
                        .and_then(|text| serde_json::from_str::<UploadCheckpoint>(text).ok())
                        .is_some_and(|checkpoint| checkpoint.video.is_some());
                    if upload.claimed_at.is_none() || !sent {
                        return Err(self.miss(publication_id, job, network));
                    }
                    check_only = true;
                }
            }
        }
        // Once the due time came, the run claims the upload before each
        // step; false when it is not this run's any more. Claimed every
        // time, not once: a run whose job another runner took meanwhile
        // (its lease ran out) stops before it publishes.
        // One that gets there too late for its first claim (the computer
        // slept meanwhile) leaves the post to the user, as one that starts
        // too late does.
        let claim_due = || -> Result<bool, JobFailure> {
            if due.is_none() {
                return Ok(true);
            }
            let stored = self
                .publications
                .publication(publication_id)
                .map_err(unexpected)?;
            let Some((due, claimed)) = stored
                .as_ref()
                .filter(|stored| stored.upload().is_some_and(|upload| upload.job == job))
                .and_then(|stored| Some((stored.due()?, stored.upload()?.claimed_at)))
            else {
                return Ok(false);
            };
            let now = bardo_domain::now();
            if now < due {
                return Ok(true);
            }
            if claimed.is_none() && due_step(due, None, now, self.opened_at) == DueStep::Missed {
                return Err(self.miss(publication_id, job, network));
            }
            self.claim(publication_id, job)
        };
        let uploader = self
            .uploaders
            .iter()
            .find(|uploader| uploader.network() == network)
            .ok_or_else(|| JobFailure::unexpected(format!("no uploader for {network:?}")))?;
        let account_id: NetworkAccountId = id(&payload.account)?;
        let Some(account) = self.accounts.get(account_id).map_err(unexpected)? else {
            let error = UploadError::new(UploadErrorKind::SignedOut, "the account was removed");
            return Err(self.failed(publication_id, job, &error, network));
        };
        match self.check_target(&account, &payload) {
            Ok(true) => {}
            // Not retryable: the user reviews the upload for the account
            // as it is connected now.
            Ok(false) => {
                return self.update(publication_id, job, |p| {
                    p.upload_mut()
                        .map_or(Ok(()), |upload| upload.fail(UploadFailure::AccountChanged))
                });
            }
            Err(error) => return Err(self.failed(publication_id, job, &error, network)),
        }
        let mut checkpoint: UploadCheckpoint = match cx.checkpoint() {
            Some(text) => parse(text)?,
            None => UploadCheckpoint::default(),
        };
        if checkpoint.dropped.is_none() {
            checkpoint.video = checkpoint.video.or_else(|| payload.video.clone());
        } else {
            // Starting over: the publication too, if the job stopped
            // before it was saved.
            self.update(publication_id, job, |p| {
                p.upload_mut().map_or(Ok(()), |upload| match upload.status {
                    UploadStatus::Uploading | UploadStatus::Processing => upload.expired(),
                    _ => Ok(()),
                })
            })?;
        }

        if check_only && checkpoint.video.is_none() {
            return Err(self.miss(publication_id, job, network));
        }
        if checkpoint.video.is_none() {
            let project: VideoProjectId = id(&payload.project)?;
            if !self.render_unchanged(project, &payload)? {
                // Not retryable: the user reviews the new render.
                return self.update(publication_id, job, |p| {
                    p.upload_mut()
                        .map_or(Ok(()), |upload| upload.fail(UploadFailure::RenderChanged))
                });
            }
            // A new post only goes up within the publishing limit; one on
            // its way finishes, and the limit is read again before it is
            // published. One scheduled for later reads it then.
            let early = due.is_some_and(|due| bardo_domain::now() < due);
            if live_session(cx, &checkpoint).is_none() && !early {
                // A draft of a batch waits for its place here, asking
                // nobody: TikTok would refuse it, and may be out of reach.
                if network.uploads_drafts()
                    && let DraftRoom::Full { .. } = self.room_for_draft(
                        &account,
                        job,
                        &payload.destination,
                        bardo_domain::now(),
                    )
                {
                    let held = self.drafts_hold(&account, job, &payload.destination);
                    return Self::hold_draft(cx, checkpoint, held, payload.size);
                }
                match self.limit_hold(uploader.as_ref(), &account, &payload) {
                    Ok(Some(held)) => return Self::hold(cx, checkpoint, held, payload.size),
                    Ok(None) => {}
                    Err(_) if cx.should_stop() => return Ok(()),
                    Err(error) => return Err(self.failed(publication_id, job, &error, network)),
                }
            }
            checkpoint.held = None;
            self.update(publication_id, job, |p| {
                p.upload_mut().map_or(Ok(()), Upload::start)
            })?;
            match self.send(cx, &payload, &account, uploader.as_ref(), checkpoint) {
                Ok(Some(sent)) => checkpoint = sent,
                // Stopped: the session and the bytes are saved.
                Ok(None) => return Ok(()),
                Err(_) if cx.should_stop() => return Ok(()),
                // TikTok holds 5 drafts from apps at most: the upload waits
                // queued for a place, like a Reel over Instagram's limit.
                Err(error)
                    if error.kind == UploadErrorKind::UploadLimit && network.uploads_drafts() =>
                {
                    let checkpoint: UploadCheckpoint = match cx.checkpoint() {
                        Some(text) => parse(text)?,
                        None => UploadCheckpoint::default(),
                    };
                    let held = self.drafts_hold(&account, job, &payload.destination);
                    return Self::hold_draft(cx, checkpoint, held, payload.size);
                }
                // Not retryable: the publish time passed before the video
                // went, and the user reviews the upload with a new one.
                Err(error)
                    if matches!(
                        error.kind,
                        UploadErrorKind::Late | UploadErrorKind::ScheduleRefused
                    ) =>
                {
                    return self.update(publication_id, job, |p| {
                        p.upload_mut()
                            .map_or(Ok(()), |upload| upload.fail(UploadFailure::ScheduleMissed))
                    });
                }
                Err(error) => return Err(self.failed(publication_id, job, &error, network)),
            }
        }
        let video = checkpoint.video.clone().expect("sent above or before");
        let link = uploader
            .link(&video)
            .map_err(|error| self.failed(publication_id, job, &error, network))?;
        // Sent by an earlier run of the job, which the user queued again
        // (a missed upload sent now or rescheduled).
        self.update(publication_id, job, |p| {
            if let Some(upload) = p.upload_mut()
                && upload.status == UploadStatus::Queued
            {
                upload.start()?;
            }
            p.sent(link)
        })?;
        // An earlier run asked for the post and never knew the end of it:
        // the network may have made it, so it is asked before anything
        // else, even where the upload stands (X drops the media of a post
        // it made, like one it never used). Nothing goes while it cannot
        // say.
        if let Some(posting) = checkpoint.posting {
            match self.find_post(uploader.as_ref(), &account, &payload, &video, posting) {
                Ok(Some(post)) => {
                    tracing::info!(
                        network = network.code(),
                        "found the post an earlier request made"
                    );
                    return self.posted(&payload, post, posting, publication_id, job, network);
                }
                Ok(None) => {}
                Err(_) if cx.should_stop() => return Ok(()),
                Err(error) => return Err(self.failed(publication_id, job, &error, network)),
            }
        }
        if !claim_due()? {
            return Ok(());
        }
        if let Some(file) = &payload.thumbnail
            && upload.thumbnail.is_none()
        {
            self.send_thumbnail(
                uploader.as_ref(),
                &account,
                &payload,
                file,
                &video,
                publication_id,
                job,
            )?;
        }

        // Wait for the network to process it, for a while: the job holds a
        // place in the queue meanwhile. Past that the video shows as still
        // processing, and the user checks again later.
        let mut polls = 0;
        loop {
            if cx.should_stop() || !claim_due()? {
                return Ok(());
            }
            let state = access_token(&self.connections, &account)
                .and_then(|token| uploader.state(&token, &video));
            if check_only
                && matches!(
                    state,
                    Ok(VideoState::Processing | VideoState::Processed | VideoState::Expired)
                )
            {
                // Not published by the cut-short run: the user decides.
                return Err(self.miss(publication_id, job, network));
            }
            let outcome = match state {
                Ok(VideoState::Processing) => {
                    if polls >= uploader.processing_polls() || !cx.sleep(uploader.poll_delay(polls))
                    {
                        return Ok(());
                    }
                    polls += 1;
                    continue;
                }
                // Instagram: processed, and Bardo makes the post, at its due
                // time when it has one.
                Ok(VideoState::Processed) => {
                    if let Some(due) = due.filter(|due| bardo_domain::now() < *due) {
                        return Self::wait_for_due(cx, checkpoint, due);
                    }
                    if !claim_due()? {
                        return Ok(());
                    }
                    match self.publish(
                        cx,
                        &mut checkpoint,
                        uploader.as_ref(),
                        &account,
                        &payload,
                        &video,
                        publication_id,
                        job,
                        network,
                    )? {
                        Publishing::Done | Publishing::Stopped => return Ok(()),
                        Publishing::Held(held) => {
                            return Self::hold(cx, checkpoint, held, payload.size);
                        }
                        Publishing::Expired => {
                            return self.start_over(
                                cx,
                                &checkpoint,
                                &video,
                                publication_id,
                                job,
                                network,
                            );
                        }
                        Publishing::NotReady => {
                            if polls >= uploader.processing_polls()
                                || !cx.sleep(uploader.poll_delay(polls))
                            {
                                return Ok(());
                            }
                            polls += 1;
                            continue;
                        }
                    }
                }
                Ok(VideoState::Expired) => {
                    return self.start_over(cx, &checkpoint, &video, publication_id, job, network);
                }
                // TikTok: the draft waits in the creator's inbox; they post
                // it in the app.
                Ok(VideoState::InInbox) => {
                    return self.update(publication_id, job, |p| p.drafted(bardo_domain::now()));
                }
                Ok(VideoState::Ready {
                    visibility,
                    publish_at,
                    published_at,
                }) => {
                    // A schedule YouTube already published has its own time.
                    let at = published_at
                        .filter(|_| visibility != Visibility::Private)
                        .unwrap_or_else(bardo_domain::now);
                    return self.update(publication_id, job, |p| {
                        p.processed(visibility, publish_at, at)
                    });
                }
                Ok(VideoState::Failed(reason)) => UploadFailure::ProcessingFailed(reason),
                Ok(VideoState::Rejected(reason)) => UploadFailure::Rejected(reason),
                Ok(VideoState::Removed) => UploadFailure::Removed,
                Err(_) if cx.should_stop() => return Ok(()),
                Err(error) => return Err(self.failed(publication_id, job, &error, network)),
            };
            // The upload worked; the network did not take the video. The job
            // is done: retrying it would not change that.
            return self.update(publication_id, job, |p| {
                p.upload_mut().map_or(Ok(()), |upload| upload.fail(outcome))
            });
        }
    }
}

/// The check of one rendered file against its network's specs (a Reel's,
/// TikTok's). It runs ffprobe, so a batch makes its own on another thread.
pub(crate) struct SpecCheck {
    project: VideoProjectId,
    network: Network,
    render: Render,
    size: u64,
    files: Arc<dyn ProjectFiles>,
    media: Arc<dyn bardo_media::MediaEngine>,
}

impl SpecCheck {
    /// The render and size it is of.
    pub(crate) fn key(&self) -> (bardo_domain::RenderId, u64) {
        (self.render.id, self.size)
    }

    pub(crate) fn run(&self) -> Vec<SpecProblem> {
        if self.network.uploads_drafts() {
            match self.read_tiktok() {
                Some(file) => check_tiktok(&file),
                None => vec![TikTokSpecProblem::Unreadable],
            }
            .into_iter()
            .map(SpecProblem::TikTok)
            .collect()
        } else {
            match self.read_reel() {
                Some(file) => check_reel(&file),
                None => vec![ReelSpecProblem::Unreadable],
            }
            .into_iter()
            .map(SpecProblem::Reel)
            .collect()
        }
    }

    fn read_tiktok(&self) -> Option<TikTokFile> {
        let mut file = self.files.open(self.project, &self.render.file).ok()?;
        let container = video_container(&mut file).ok()?;
        let info = match self
            .media
            .probe(&self.files.path(self.project, &self.render.file))
        {
            Ok(info) => info,
            Err(error) => {
                tracing::warn!("could not probe the render for TikTok's specs: {error}");
                return None;
            }
        };
        Some(TikTokFile {
            container,
            codec: info.video.as_ref().map(|video| video.codec.clone()),
            width: info.video.as_ref().map_or(0, |video| video.width),
            height: info.video.as_ref().map_or(0, |video| video.height),
            fps: info.video.as_ref().map_or(0.0, |video| video.fps()),
            duration: info.duration,
            size: self.size,
        })
    }

    fn read_reel(&self) -> Option<ReelFile> {
        let mut file = self.files.open(self.project, &self.render.file).ok()?;
        let layout = mp4_layout(&mut file).ok()?;
        let info = match self
            .media
            .probe(&self.files.path(self.project, &self.render.file))
        {
            Ok(info) => info,
            Err(error) => {
                tracing::warn!("could not probe the render for the Reel specs: {error}");
                return None;
            }
        };
        Some(ReelFile {
            layout,
            codec: info.video.as_ref().map(|video| video.codec.clone()),
            width: info.video.as_ref().map_or(0, |video| video.width),
            fps: info.video.as_ref().map_or(0.0, |video| video.fps()),
            duration: info.duration,
            size: self.size,
        })
    }
}

impl Bardo {
    /// Whether the network has an uploader.
    pub fn uploads_to(&self, network: Network) -> bool {
        self.uploaders
            .iter()
            .any(|uploader| uploader.network() == network)
    }

    /// Whether the job is running or waiting.
    pub(crate) fn job_active(&self, job: JobId) -> bool {
        self.job(job).is_some_and(|job| job.state().is_active())
    }

    /// Whether an upload of the project is running or waiting: a render
    /// would rewrite the file it sends.
    pub(crate) fn project_uploading(&self, project: VideoProjectId) -> bool {
        let project = project.to_string();
        self.jobs().iter().any(|job| {
            job.kind() == JobKind::Upload
                && job.state().is_active()
                && serde_json::from_str::<UploadPayload>(job.payload())
                    .is_ok_and(|payload| payload.project == project)
        })
    }

    fn job(&self, id: JobId) -> Option<Job> {
        self.jobs().into_iter().find(|job| job.id() == id)
    }

    /// Where an uploaded publication stands, with its job; `None` for a
    /// manual one.
    pub fn upload_state(&self, publication: &Publication) -> Option<UploadState> {
        upload_state_in(publication, &self.jobs())
    }

    /// Why `job` failed, as a list of jobs says it: an upload speaks of its
    /// account on the network, never of a provider's key.
    pub fn job_failure_text(&self, job: &Job, kind: JobFailureKind) -> String {
        match (job_account(job), kind) {
            (Some((network, _)), JobFailureKind::NotAllowed) => {
                self.upload_failure_text(&UploadFailure::Job(kind), network)
            }
            (Some((network, _)), JobFailureKind::KeyRejected) => {
                self.upload_failure_text(&UploadFailure::ReconnectNeeded, network)
            }
            _ => self.text(Text::JobFailureKindName(kind)).into_owned(),
        }
    }

    /// Why an upload to `network` failed, as the Publish stage says it.
    pub fn upload_failure_text(&self, failure: &UploadFailure, network: Network) -> String {
        let name = self.text(Text::NetworkName(network));
        let with = |text: Text, reason: &str| {
            self.text_with(text, &[("network", &name), ("reason", reason)])
        };
        match failure {
            // X's app ran out of credits (or hit its spending limit).
            UploadFailure::QuotaExceeded if network.bills_posts() => {
                self.text(Text::UploadFailureCredits).into_owned()
            }
            UploadFailure::QuotaExceeded => self.text(Text::UploadFailureQuota).into_owned(),
            UploadFailure::UploadLimit => self.text(Text::UploadFailureUploadLimit).into_owned(),
            UploadFailure::ReconnectNeeded => self.text(Text::UploadFailureReconnect).into_owned(),
            UploadFailure::Rejected(reason) => with(Text::UploadFailureRejected, reason),
            UploadFailure::Refused(reason) => with(Text::UploadFailureRefused, reason),
            UploadFailure::ProcessingFailed(reason) => with(Text::UploadFailureProcessing, reason),
            UploadFailure::Removed => with(Text::UploadFailureRemoved, ""),
            UploadFailure::RenderChanged => {
                self.text(Text::UploadFailureRenderChanged).into_owned()
            }
            UploadFailure::ScheduleMissed => {
                self.text(Text::UploadFailureScheduleMissed).into_owned()
            }
            UploadFailure::AccountChanged => with(Text::UploadFailureAccountChanged, ""),
            // A post that was sent and got no answer.
            UploadFailure::Job(JobFailureKind::AnswerLost) => {
                with(Text::UploadFailureAnswerLost, "")
            }
            // What the account or its app lacks, in the network's own words:
            // no key of a provider is involved.
            UploadFailure::Job(JobFailureKind::NotAllowed) => self
                .text(Text::SignInFailure(network, SignInFailureKind::NotAllowed))
                .into_owned(),
            UploadFailure::Job(kind) => self.text(Text::JobFailureKindName(*kind)).into_owned(),
        }
    }

    /// One spec problem as the review lists it, in the network's words.
    pub fn spec_text(&self, problem: &SpecProblem) -> String {
        match problem {
            SpecProblem::Reel(problem) => self.reel_spec_text(problem),
            SpecProblem::TikTok(problem) => self.tiktok_spec_text(problem),
        }
    }

    fn tiktok_spec_text(&self, problem: &TikTokSpecProblem) -> String {
        let text = Text::UploadTikTokSpec(problem.code());
        match problem {
            TikTokSpecProblem::Unreadable
            | TikTokSpecProblem::Container
            | TikTokSpecProblem::NoVideo => self.text(text).into_owned(),
            TikTokSpecProblem::Codec(codec) => self.text_with(text, &[("codec", codec)]),
            TikTokSpecProblem::FrameRate(hundredths) => {
                self.text_with(text, &[("fps", &self.frame_rate_text(*hundredths))])
            }
            TikTokSpecProblem::PictureSize(width, height) => self.text_with(
                text,
                &[
                    ("width", &width.to_string()),
                    ("height", &height.to_string()),
                ],
            ),
            TikTokSpecProblem::TooLong(at) => self.text_with(
                text,
                &[(
                    "duration",
                    &self.localized_decimal(&bardo_domain::format_cover_time(*at)),
                )],
            ),
            TikTokSpecProblem::TooBig(bytes) => {
                self.text_with(text, &[("size", &self.megabytes_text(*bytes))])
            }
        }
    }

    /// Frames per second from hundredths: whole when they are (`30`),
    /// with two decimals in the interface's style otherwise.
    fn frame_rate_text(&self, hundredths: u32) -> String {
        if hundredths.is_multiple_of(100) {
            format!("{}", hundredths / 100)
        } else {
            self.localized_decimal(&format!("{:.2}", f64::from(hundredths) / 100.0))
        }
    }

    /// A file size in megabytes, as the render line shows it.
    fn megabytes_text(&self, bytes: u64) -> String {
        self.text_with(
            Text::RenderSize,
            &[(
                "value",
                &self.tenths(bytes as f64 / 1_000_000.0).replace('+', ""),
            )],
        )
    }

    fn reel_spec_text(&self, problem: &ReelSpecProblem) -> String {
        let text = Text::UploadSpec(problem.code());
        let duration =
            |at: &Duration| self.localized_decimal(&bardo_domain::format_cover_time(*at));
        match problem {
            ReelSpecProblem::Unreadable
            | ReelSpecProblem::Container
            | ReelSpecProblem::MoovNotFirst
            | ReelSpecProblem::NoVideo => self.text(text).into_owned(),
            ReelSpecProblem::Codec(codec) => self.text_with(text, &[("codec", codec)]),
            ReelSpecProblem::FrameRate(hundredths) => {
                self.text_with(text, &[("fps", &self.frame_rate_text(*hundredths))])
            }
            ReelSpecProblem::TooWide(width) => {
                self.text_with(text, &[("width", &width.to_string())])
            }
            ReelSpecProblem::TooShort(at) | ReelSpecProblem::TooLong(at) => {
                self.text_with(text, &[("duration", &duration(at))])
            }
            ReelSpecProblem::TooBig(bytes) => {
                self.text_with(text, &[("size", &self.megabytes_text(*bytes))])
            }
        }
    }

    /// Why an upload waits queued for the network's limit (Instagram's
    /// publishing limit, TikTok's pending drafts cap), and when it goes or
    /// Bardo reads the limit again (`frees`, see
    /// [`UploadState::OverLimit`]).
    pub fn upload_over_limit_text(
        &self,
        network: Network,
        until: SystemTime,
        frees: bool,
        used: Option<u32>,
        total: Option<u32>,
    ) -> String {
        let when = self.publish_time_text(until);
        if network.uploads_drafts() {
            let total = total.unwrap_or(TIKTOK_PENDING_DRAFTS).to_string();
            return self.text_with(
                if frees {
                    Text::UploadDraftLimitHeldHint
                } else {
                    Text::UploadDraftLimitRecheckHint
                },
                &[("total", &total), ("when", &when)],
            );
        }
        match (used, total) {
            (Some(used), Some(total)) => self.text_with(
                if frees {
                    Text::UploadOverLimitHint
                } else {
                    Text::UploadOverLimitRecheckHint
                },
                &[
                    ("used", &used.to_string()),
                    ("total", &total.to_string()),
                    ("when", &when),
                ],
            ),
            _ => self.text_with(Text::UploadOverLimitSoonHint, &[("when", &when)]),
        }
    }

    /// What a queued job waits for, when it waits for a time: an upload
    /// over its network's limit says which, and when a place frees, which
    /// is not when it looks for one again.
    pub fn job_wait_text(&self, job: &Job) -> Option<String> {
        let at = job.run_at()?;
        let held = held(job).and_then(|held| {
            let payload: UploadPayload = serde_json::from_str(job.payload()).ok()?;
            Some((held, payload.network.parse::<Network>().ok()?))
        });
        Some(match held {
            Some((held, network)) => self.upload_over_limit_text(
                network,
                from_millis(held.until),
                held.frees,
                held.used,
                held.total,
            ),
            None => self.text_with(
                Text::JobWaitsUntil,
                &[("when", &self.publish_time_text(at))],
            ),
        })
    }

    /// Why the review refuses another TikTok draft now, and when it may go.
    pub fn draft_limit_text(&self, free_at: SystemTime) -> String {
        self.text_with(
            Text::UploadDraftLimitHint,
            &[
                ("total", &TIKTOK_PENDING_DRAFTS.to_string()),
                ("when", &self.publish_time_text(free_at)),
            ],
        )
    }

    /// What the creator still does with a TikTok draft in the inbox: the
    /// caption that went with the review, and whether to turn on the AI
    /// label. `None` for any other publication, or once its job is gone.
    pub fn draft_note(&self, publication: &Publication) -> Option<DraftNote> {
        let upload = publication.upload()?;
        if upload.status != UploadStatus::DraftSent {
            return None;
        }
        let (_, payload) = self.upload_job(upload.job).ok()?;
        Some(DraftNote {
            caption: payload.description,
            synthetic: payload.synthetic,
        })
    }

    /// The warning Instagram published the Reel with, in its words.
    pub fn upload_issue_text(&self, issue: &str) -> String {
        self.text_with(Text::UploadIssue, &[("issue", issue)])
    }

    /// The upload review of the project's account on `network`.
    pub fn upload_review(
        &self,
        project: VideoProjectId,
        network: Network,
    ) -> Result<UploadReview, UploadReviewError> {
        self.review_in(&self.export_view(project)?, project, network)
    }

    /// [`Bardo::upload_review`] within a Publishing stage already read, so
    /// the reviews of several networks read it once.
    pub(crate) fn review_in(
        &self,
        view: &ExportView,
        project: VideoProjectId,
        network: Network,
    ) -> Result<UploadReview, UploadReviewError> {
        let target = target_on(view, network)?;
        let synthetic = view.disclosure;
        let ad = view.ad.clone();
        let account = self
            .network_accounts
            .get(target.account)?
            .ok_or(UploadReviewError::NoAccount)?;
        let connection = if self.uploads_to(network) {
            self.connection_state(&account)?
        } else {
            ConnectionState::Unavailable
        };
        let post = target.post();
        let placement = target.placement();
        let replaces = target.posted.map(|post| post.publication);
        let uploading = replaces
            .as_ref()
            .and_then(Publication::upload)
            .is_some_and(|upload| self.job_active(upload.job));
        let rendering = self
            .latest_job_of(JobKind::Render, project)
            .is_some_and(|job| job.state().is_active());
        let thumbnail = target
            .thumbnail
            .clone()
            .map(|file| (file.clone(), self.files.path(project, &file)));
        let size = target
            .render
            .as_ref()
            .and_then(|render| self.files.size(project, &render.file).ok());
        // The channel too: reconnecting the account to another channel
        // sends the video elsewhere.
        let channel = match &connection {
            ConnectionState::Connected { channel }
            | ConnectionState::ReconnectNeeded { channel } => channel.as_str(),
            _ => "",
        };
        let destination = match &connection {
            ConnectionState::Connected { .. } | ConnectionState::ReconnectNeeded { .. } => self
                .connection_book
                .connections()
                .identity(&account)
                .map(|identity| identity.id)
                .unwrap_or_default(),
            _ => String::new(),
        };
        let has_specs = network.uploads_reels() || network.uploads_drafts();
        let spec_problems = match (&target.render, size) {
            // A render on its way rewrites the file: checked once it is done.
            (Some(render), Some(size)) if has_specs && size > 0 && !rendering => {
                self.spec_problems(project, network, render, size)
            }
            _ => Vec::new(),
        };
        let drafts_free_at = match network.uploads_drafts() {
            true => match self.draft_room(network, &destination) {
                DraftRoom::Room { .. } => None,
                DraftRoom::Full { at } => Some(at),
            },
            false => None,
        };
        let mut stamp = format!(
            "{}|{}|{}|{}|{synthetic}|{channel}|{destination}|{}",
            target
                .render
                .as_ref()
                .map(|render| format!("{}:{}:{size:?}", render.id, render.cut))
                .unwrap_or_default(),
            target.render_current,
            post.as_ref().map(Post::fingerprint).unwrap_or_default(),
            replaces
                .as_ref()
                .map(|publication| publication.id.to_string())
                .unwrap_or_default(),
            thumbnail
                .as_ref()
                .map(|(file, _)| file.as_str())
                .unwrap_or_default(),
        );
        // An ad's default disclosure and items too: a change to either needs
        // a new review. Any other project's stamp is as before.
        if let Some(ad) = &ad {
            stamp.push('|');
            stamp.push_str(&ad.stamp());
        }
        let studio_link = match replaces.as_ref() {
            Some(publication) if network == Network::YouTube && publication.upload().is_some() => {
                match (
                    publication.post_id(),
                    self.publications.ad_review(publication.id)?,
                ) {
                    (Some(video), Some(review)) if review.disclosure.is_paid() => {
                        Some(Bardo::studio_link(video))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let cost = match (&post, network.bills_posts()) {
            (Some(post), true) => {
                let text = post.text.as_deref().unwrap_or_default();
                Some(self.estimate(&[post_call(text)])?)
            }
            _ => None,
        };
        Ok(UploadReview {
            project,
            account: account.id,
            network,
            handle: target.handle,
            connection,
            render: target.render,
            render_current: target.render_current,
            post,
            problems: target.problems,
            visibility: target.visibility,
            thumbnail,
            lacks: match network {
                Network::YouTube => view.lacks.clone(),
                _ => Vec::new(),
            },
            synthetic,
            voice_disclosure: view.voice_disclosure,
            synthetic_reasons: view.synthetic_reasons.clone(),
            reuse: view.reuse,
            excerpts: target.excerpts,
            variety: view.variety.clone(),
            replaces,
            cost,
            rendering,
            uploading,
            size,
            destination,
            spec_problems,
            drafts_free_at,
            stamp,
            ad,
            studio_link,
            placement,
            credits: target.credits,
            conditions: target.conditions,
            claims: target.claims,
            open_notes: view
                .texts_review
                .as_ref()
                .map_or(0, |review| review.open_on(network)),
        })
    }

    /// The room left in `creator`'s inbox for drafts, counting Bardo's
    /// own: those waiting or on their way now, and those started in the last
    /// 24 hours (`bardo_domain::draft_room`).
    fn draft_room(&self, network: Network, creator: &str) -> DraftRoom {
        let (sent, waiting) = self.drafts_of(network, creator);
        next_draft(&sent, waiting, bardo_domain::now())
    }

    /// The drafts Bardo started in `creator`'s inbox, and how many more wait
    /// to go.
    pub(crate) fn drafts_of(&self, network: Network, creator: &str) -> (Vec<SystemTime>, usize) {
        drafts_of(&creator_jobs(self.jobs(), network, creator))
    }

    /// When each of the profile's YouTube uploads started, or will: each
    /// session the network opened for one takes a place in its day.
    pub(crate) fn youtube_uploads(&self, now: SystemTime) -> Vec<SystemTime> {
        self.jobs()
            .iter()
            .filter(|job| job.kind() == JobKind::Upload)
            .filter(|job| {
                serde_json::from_str::<UploadPayload>(job.payload()).is_ok_and(|payload| {
                    payload.network == Network::YouTube.code() && payload.video.is_none()
                })
            })
            .flat_map(|job| {
                let checkpoint = checkpoint_of(job);
                if checkpoint.sessions.is_empty() && job.state().is_active() {
                    return vec![job.run_at().unwrap_or(now).max(now)];
                }
                checkpoint.sessions.into_iter().map(from_millis).collect()
            })
            .collect()
    }

    /// The posts X will bill that wait for their time or are on their way,
    /// and are not in Costs yet.
    pub(crate) fn scheduled_post_calls(&self) -> Vec<PlannedCall> {
        self.jobs()
            .iter()
            .filter(|job| job.kind() == JobKind::Upload && job.state().is_active())
            .filter(|job| {
                !checkpoint_of(job)
                    .posting
                    .is_some_and(|posting| posting.recorded)
            })
            .filter_map(|job| serde_json::from_str::<UploadPayload>(job.payload()).ok())
            .filter(|payload| {
                (payload.network.parse::<Network>()).is_ok_and(|network| network.bills_posts())
            })
            .map(|payload| post_call(&payload.description))
            .collect()
    }

    /// What keeps `render` (of `size` bytes) from meeting `network`'s
    /// specs: a Reel's or TikTok's. Read once per render and size, a file
    /// Bardo could not read included: probing runs ffprobe, and the review
    /// is read again whenever a job moves. A render is of one account, so
    /// of one network.
    fn spec_problems(
        &self,
        project: VideoProjectId,
        network: Network,
        render: &Render,
        size: u64,
    ) -> Vec<SpecProblem> {
        let key = (render.id, size);
        let mut checked = self
            .spec_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(problems) = checked.get(&key) {
            return problems.clone();
        }
        let problems = SpecCheck {
            project,
            network,
            render: render.clone(),
            size,
            files: Arc::clone(&self.files),
            media: Arc::clone(&self.media),
        }
        .run();
        checked.insert(key, problems.clone());
        problems
    }

    /// The check [`Bardo::upload_review`] would make of the project's file
    /// for `network`, to run on another thread first; `None` when it is
    /// made, or there is none to make.
    pub(crate) fn spec_check(&self, view: &ExportView, network: Network) -> Option<SpecCheck> {
        if !network.uploads_reels() && !network.uploads_drafts() {
            return None;
        }
        let project = view.project;
        let render = target_on(view, network).ok()?.render?;
        let size = self.files.size(project, &render.file).ok()?;
        let checked = self
            .spec_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (size > 0 && !checked.contains_key(&(render.id, size))).then(|| SpecCheck {
            project,
            network,
            render,
            size,
            files: Arc::clone(&self.files),
            media: Arc::clone(&self.media),
        })
    }

    /// Keeps what a [`SpecCheck`] found, for the reviews to come.
    pub(crate) fn spec_checked(&self, key: (bardo_domain::RenderId, u64), found: Vec<SpecProblem>) {
        self.spec_checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(key, found);
    }

    /// Starts the upload the user reviewed, with their choices. Refuses
    /// what blocks it now, a review that no longer matches the render, cut
    /// and post, and replacing the network's publication without the
    /// user's confirmation.
    pub fn start_upload(
        &self,
        review: &UploadReview,
        choices: UploadChoices,
    ) -> Result<JobId, UploadReviewError> {
        self.start_ad_upload(review, choices, &AdUploadChoices::default())
    }

    /// [`Bardo::start_upload`] for an ad (#282), with its commercial
    /// disclosure, the brand accounts of a paid-partnership Reel and the
    /// review's items the user acknowledged: an ad with any left out does
    /// not start. The label goes where the network takes it with the
    /// upload, and the review is kept with the publication.
    pub fn start_ad_upload(
        &self,
        review: &UploadReview,
        choices: UploadChoices,
        ad_choices: &AdUploadChoices,
    ) -> Result<JobId, UploadReviewError> {
        if review.network == Network::YouTube && !self.profile.accepted_privacy() {
            return Err(UploadReviewError::PrivacyNotAccepted);
        }
        // What is stored now, not what the screen last read.
        let now = self.upload_review(review.project, review.network)?;
        if let Some(block) = now.block_of(choices.hold_draft) {
            return Err(UploadReviewError::Blocked(block));
        }
        if now.stamp != review.stamp || now.account != review.account {
            return Err(UploadReviewError::Changed);
        }
        if now.replaces.is_some() && !choices.replace {
            return Err(UploadReviewError::ReplaceNotConfirmed);
        }
        let ad_review = match &now.ad {
            None => None,
            Some(ad) => {
                if !unacknowledged(&ad.items, &ad_choices.acknowledged).is_empty() {
                    return Err(UploadReviewError::NotAcknowledged);
                }
                let disclosure = ad_choices.disclosure.unwrap_or(ad.disclosure);
                let sent = disclosure_step(now.network, disclosure) == DisclosureStep::Sent;
                let sponsors = match (sent, now.network) {
                    (true, Network::InstagramReels) => {
                        sponsor_ids(&ad_choices.sponsors).map_err(UploadReviewError::Sponsors)?
                    }
                    _ => Vec::new(),
                };
                Some(AdPostReview {
                    disclosure,
                    sponsors,
                    acknowledged: ad.keys(),
                })
            }
        };
        let paid_partnership = ad_review.as_ref().is_some_and(|review| {
            disclosure_step(now.network, review.disclosure) == DisclosureStep::Sent
        });
        let (Some(render), Some(post), Some(size)) = (&now.render, &now.post, now.size) else {
            return Err(UploadReviewError::Changed);
        };
        if now.network.bills_posts() {
            let text = post.text.as_deref().unwrap_or_default();
            self.check_video_budget(review.project, &[post_call(text)], choices.budget)?
                .map_err(UploadReviewError::OverBudget)?;
        }
        if let Some(at) = choices.publish_at {
            if !now.network.schedules_uploads() && !now.network.schedules_in_app() {
                return Err(UploadReviewError::NoSchedule);
            }
            check_publish_time(at, bardo_domain::now()).map_err(UploadReviewError::Schedule)?;
        }
        // Whole milliseconds, as stored.
        let publish_at = choices.publish_at.map(|at| from_millis(to_millis(at)));
        // Instagram takes no publish time: Bardo publishes the Reel at it,
        // and the upload starts no earlier than the network keeps it.
        let starts_at = publish_at
            .filter(|_| now.network.schedules_in_app())
            .map(prepare_at)
            .or(choices.starts_at)
            .filter(|start| *start > bardo_domain::now());
        let reel = now.is_reel();
        if reel && choices.cover >= render.duration {
            return Err(UploadReviewError::CoverPastEnd);
        }
        // A scheduled upload is public at its time.
        let visibility = match choices.publish_at {
            Some(_) => Visibility::Public,
            None => choices.visibility,
        };
        let publication_id = PublicationId::new();
        let payload = UploadPayload {
            project: now.project.to_string(),
            publication: publication_id.to_string(),
            account: now.account.to_string(),
            network: now.network.code().to_owned(),
            render: render.id.to_string(),
            file: render.file.clone(),
            size,
            title: post.title.clone().unwrap_or_default(),
            description: post.text.clone().unwrap_or_default(),
            tags: post.tags.clone(),
            visibility: visibility.code().to_owned(),
            made_for_kids: choices.made_for_kids && now.network.asks_made_for_kids(),
            synthetic: choices.synthetic,
            video: None,
            publish_at: publish_at
                .filter(|_| now.network.schedules_uploads())
                .map(to_millis),
            share_to_feed: !reel || choices.share_to_feed,
            cover_ms: if reel {
                choices.cover.as_millis() as u64
            } else {
                0
            },
            destination: now.destination.clone(),
            thumbnail: now
                .thumbnail
                .as_ref()
                .filter(|_| choices.thumbnail)
                .map(|(file, _)| file.clone()),
            paid_partnership,
            sponsors: ad_review
                .as_ref()
                .map(|review| review.sponsors.clone())
                .unwrap_or_default(),
        };
        let job = match starts_at {
            Some(at) => Job::scheduled(self.profile.id, JobKind::Upload, to_json(&payload), at),
            None => Job::new(self.profile.id, JobKind::Upload, to_json(&payload)),
        };
        let upload = match publish_at {
            Some(at) => Upload::scheduled(at, job.id()),
            None => Upload::queued(visibility, job.id()),
        };
        let reviewed_at = crate::publications::whole_millis(bardo_domain::now());
        let publication = Publication {
            id: publication_id,
            owner: self.profile.id,
            project: now.project,
            account: now.account,
            network: now.network,
            render: render.id,
            link: None,
            kind: PublicationKind::Uploaded(upload),
            posted_at: reviewed_at,
            linked_at: reviewed_at,
            checked_at: None,
            missing_since: None,
            insights_id: None,
        };
        self.publications.save_publication(&publication)?;
        if let Some(review) = &ad_review
            && let Err(error) = self.publications.save_ad_review(publication.id, review)
        {
            if let Err(error) = self.publications.remove_publication(publication.id) {
                tracing::warn!("could not remove the unreviewed upload: {error}");
            }
            return Err(error.into());
        }
        match self.jobs.enqueue(job) {
            Ok(id) => {
                tracing::info!(network = now.network.code(), "queued an upload");
                // From here its render may go out at any time: the video
                // keeps the graphics it was made in (#504).
                self.keep_graphics(now.project, render.graphics, &render.shows);
                Ok(id)
            }
            Err(error) => {
                if let Err(error) = self.publications.remove_publication(publication.id) {
                    tracing::warn!("could not remove the unqueued upload: {error}");
                }
                Err(error.into())
            }
        }
    }

    /// The upload job of the publication shown on the Publish stage, with
    /// its payload.
    fn upload_job(&self, job: JobId) -> Result<(Job, UploadPayload), UploadReviewError> {
        let job = self
            .job(job)
            .filter(|job| job.kind() == JobKind::Upload)
            .ok_or(UploadReviewError::NotNow)?;
        let payload = serde_json::from_str(job.payload())
            .map_err(|error| RepositoryError(Box::new(error)))?;
        Ok((job, payload))
    }

    /// What the upload of `job` declared: made for kids, and the
    /// synthetic-content disclosure. Both off when the job is gone.
    pub(crate) fn upload_declarations(&self, job: JobId) -> (bool, bool) {
        self.upload_job(job)
            .map(|(_, payload)| (payload.made_for_kids, payload.synthetic))
            .unwrap_or_default()
    }

    /// Resumes a stopped upload, or retries a failed one, from what the
    /// network has. Not while the project renders: the render rewrites the
    /// file being sent (and the job then refuses the new file).
    pub fn resume_upload(&self, job: JobId) -> Result<(), UploadReviewError> {
        let (_, payload) = self.upload_job(job)?;
        let project: VideoProjectId =
            id(&payload.project).map_err(|failure| RepositoryError(failure.detail.into()))?;
        if self
            .latest_job_of(JobKind::Render, project)
            .is_some_and(|job| job.state().is_active())
        {
            return Err(UploadReviewError::Blocked(UploadBlock::Rendering));
        }
        Ok(self.retry_job(job)?)
    }

    /// Checks again on a video the network was still processing when its
    /// upload job stopped waiting: a new job reads where it stands.
    pub fn check_upload(&self, publication: PublicationId) -> Result<JobId, UploadReviewError> {
        let mut publication = self
            .publications
            .publication(publication)?
            .filter(|publication| publication.owner == self.profile.id)
            .ok_or(UploadReviewError::NotNow)?;
        let network = publication.network();
        let post_id = publication.post_id().map(str::to_owned);
        let Some(upload) = publication.upload_mut() else {
            return Err(UploadReviewError::NotNow);
        };
        let (old, mut payload) = self.upload_job(upload.job)?;
        // A Reel's post id is its shortcode and an X post's its id, which
        // only come once Bardo publishes it, and a TikTok draft has none:
        // the container, media or draft is the job's.
        let video = if network.publishes_uploads() || network.uploads_drafts() {
            let checkpoint = old
                .checkpoint()
                .and_then(|text| serde_json::from_str::<UploadCheckpoint>(text).ok())
                .unwrap_or_default();
            // A job that only checked has no video of its own: its payload
            // names it.
            match checkpoint.dropped {
                Some(_) => None,
                None => checkpoint.video.or_else(|| payload.video.clone()),
            }
        } else {
            post_id
        };
        if old.state().is_active() || video.is_none() {
            return Err(UploadReviewError::NotNow);
        }
        payload.video = video;
        let job = Job::new(self.profile.id, JobKind::Upload, to_json(&payload));
        upload
            .check_again(job.id())
            .map_err(|_| UploadReviewError::NotNow)?;
        self.publications.save_publication(&publication)?;
        match self.jobs.enqueue(job) {
            Ok(id) => Ok(id),
            Err(error) => {
                // Back to the job that stopped waiting.
                if let Some(upload) = publication.upload_mut() {
                    upload.job = old.id();
                }
                if let Err(error) = self.publications.save_publication(&publication) {
                    tracing::warn!("could not restore the upload's job: {error}");
                }
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Network, NetworkPost, PostLink, PublishingLimit, ScheduleChange, ScheduleOutcome,
        SecretText, UploadError, UploadErrorKind, UploadOutcome, UploadRun, UploadedVideo,
        VideoState, VideoUpload, VideoUploader,
    };

    /// The bytes the fake sends per request.
    const CHUNK: usize = 4;

    /// How one upload attempt goes.
    #[derive(Debug, Clone, Copy)]
    pub(crate) enum Attempt {
        /// Sends the rest of the file.
        Whole,
        /// Sends this many chunks, then fails.
        FailAfter(usize, UploadErrorKind),
        /// Sends this many chunks, then waits to be stopped.
        HoldAfter(usize),
    }

    /// A network that keeps what each session received: a session it
    /// knows resumes where it stopped, as YouTube's do. As Instagram
    /// (`reels`), a processed upload waits for Bardo to publish it, within
    /// a publishing limit. As TikTok (`drafts`), a processed upload lands
    /// in the creator's inbox.
    #[derive(Default)]
    pub(crate) struct FakeUploader {
        pub(crate) reels: bool,
        pub(crate) drafts: bool,
        /// As X: a processed upload waits for Bardo to post it, with no
        /// publishing limit.
        pub(crate) posts: bool,
        /// Answers to publishing limit reads; when empty, there is no limit.
        pub(crate) limits: Mutex<VecDeque<Result<PublishingLimit, UploadErrorKind>>>,
        /// The account each limit read was for.
        pub(crate) limit_reads: Mutex<Vec<String>>,
        /// Answers to publishing; when empty, the post is made.
        pub(crate) publishes: Mutex<VecDeque<Result<NetworkPost, UploadErrorKind>>>,
        /// Every publish: the account and the upload.
        pub(crate) published: Mutex<Vec<(String, String)>>,
        /// Answers to looking for a post made earlier; when empty, the
        /// network shows none.
        pub(crate) finds: Mutex<VecDeque<Result<Option<NetworkPost>, UploadErrorKind>>>,
        /// Every such look: the account, the upload and from when.
        pub(crate) looked: Mutex<Vec<(String, String, SystemTime)>>,
        /// The videos as each publish described them.
        pub(crate) posted: Mutex<Vec<VideoUpload>>,
        /// The account each upload went to.
        pub(crate) accounts: Mutex<Vec<String>>,
        /// What each attempt said already arrived (`UploadRun::resumed`).
        pub(crate) resumed: Mutex<Vec<u64>>,
        pub(crate) attempts: Mutex<VecDeque<Attempt>>,
        /// Answers to the processing checks; when empty, the video is ready
        /// with the visibility asked.
        pub(crate) states: Mutex<VecDeque<Result<VideoState, UploadErrorKind>>>,
        sessions: Mutex<HashMap<String, Vec<u8>>>,
        /// Every chunk sent: its session and first byte.
        pub(crate) chunks: Mutex<Vec<(String, u64)>>,
        /// The videos as each attempt described them.
        pub(crate) videos: Mutex<Vec<VideoUpload>>,
        /// The whole files that arrived.
        pub(crate) files: Mutex<Vec<Vec<u8>>>,
        /// The tokens each request carried.
        pub(crate) tokens: Mutex<Vec<String>>,
        pub(crate) checks: Mutex<Vec<String>>,
        /// Answers to schedule changes; when empty, the change is taken.
        pub(crate) reschedules: Mutex<VecDeque<Result<ScheduleOutcome, UploadErrorKind>>>,
        /// Every schedule change: the video and the change.
        pub(crate) changes: Mutex<Vec<(String, ScheduleChange)>>,
        /// An attempt is holding.
        pub(crate) holding: AtomicBool,
        /// Publishing takes the post, then hangs until this is cleared, as
        /// when Bardo closes while Instagram answers.
        pub(crate) stall_publish: AtomicBool,
        /// A publish is hanging.
        pub(crate) stalled: AtomicBool,
        /// A processing check hangs until this is cleared.
        pub(crate) stall_state: AtomicBool,
        /// A processing check is hanging.
        pub(crate) state_stalled: AtomicBool,
        /// Every thumbnail set: the video and the picture.
        pub(crate) thumbnails: Mutex<Vec<(String, Vec<u8>)>>,
        /// Answers to setting a thumbnail; when empty, it is set.
        pub(crate) thumbnail_answers: Mutex<VecDeque<UploadErrorKind>>,
    }

    /// The address of the Reel the fake makes.
    pub(crate) const REEL: &str = "https://www.instagram.com/reel/C1aBcDeFgHi/";

    impl FakeUploader {
        pub(crate) fn reels() -> Self {
            Self {
                reels: true,
                ..Self::default()
            }
        }

        pub(crate) fn tiktok() -> Self {
            Self {
                drafts: true,
                ..Self::default()
            }
        }

        pub(crate) fn x() -> Self {
            Self {
                posts: true,
                ..Self::default()
            }
        }

        pub(crate) fn limit(&self, limit: Result<PublishingLimit, UploadErrorKind>) {
            self.limits.lock().unwrap().push_back(limit);
        }

        pub(crate) fn publish_answer(&self, post: Result<NetworkPost, UploadErrorKind>) {
            self.publishes.lock().unwrap().push_back(post);
        }

        pub(crate) fn find_answer(&self, post: Result<Option<NetworkPost>, UploadErrorKind>) {
            self.finds.lock().unwrap().push_back(post);
        }

        pub(crate) fn will(&self, attempt: Attempt) {
            self.attempts.lock().unwrap().push_back(attempt);
        }

        pub(crate) fn answer(&self, state: Result<VideoState, UploadErrorKind>) {
            self.states.lock().unwrap().push_back(state);
        }

        /// The network forgets its sessions, as when they expire.
        pub(crate) fn forget_sessions(&self) {
            self.sessions.lock().unwrap().clear();
        }

        pub(crate) fn chunk_starts(&self) -> Vec<u64> {
            self.chunks
                .lock()
                .unwrap()
                .iter()
                .map(|(_, at)| *at)
                .collect()
        }
    }

    impl VideoUploader for FakeUploader {
        fn set_thumbnail(
            &self,
            access_token: &SecretText,
            id: &str,
            image: &[u8],
        ) -> Result<(), UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.thumbnails
                .lock()
                .unwrap()
                .push((id.to_owned(), image.to_vec()));
            match self.thumbnail_answers.lock().unwrap().pop_front() {
                Some(kind) => Err(UploadError::new(kind, "the network refused the picture")),
                None => Ok(()),
            }
        }

        fn network(&self) -> Network {
            if self.drafts {
                Network::TikTok
            } else if self.posts {
                Network::X
            } else if self.reels {
                Network::InstagramReels
            } else {
                Network::YouTube
            }
        }

        fn link(&self, id: &str) -> Result<Option<PostLink>, UploadError> {
            if self.reels || self.drafts || self.posts {
                return Ok(None);
            }
            Ok(Some(
                PostLink::parse(
                    Network::YouTube,
                    &format!("https://www.youtube.com/watch?v={id}"),
                )
                .unwrap(),
            ))
        }

        fn publishing_limit(
            &self,
            access_token: &SecretText,
            account: &str,
        ) -> Result<Option<PublishingLimit>, UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.limit_reads.lock().unwrap().push(account.to_owned());
            match self.limits.lock().unwrap().pop_front() {
                Some(Ok(limit)) => Ok(Some(limit)),
                Some(Err(kind)) => Err(UploadError::new(kind, "the fake failed")),
                None => Ok(None),
            }
        }

        fn find_post(
            &self,
            access_token: &SecretText,
            account: &str,
            id: &str,
            since: SystemTime,
        ) -> Result<Option<NetworkPost>, UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.looked
                .lock()
                .unwrap()
                .push((account.to_owned(), id.to_owned(), since));
            match self.finds.lock().unwrap().pop_front() {
                Some(Ok(post)) => Ok(post),
                Some(Err(kind)) => Err(UploadError::new(kind, "the fake failed")),
                None => Ok(None),
            }
        }

        fn publish(
            &self,
            access_token: &SecretText,
            account: &str,
            id: &str,
            video: &VideoUpload,
        ) -> Result<NetworkPost, UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.published
                .lock()
                .unwrap()
                .push((account.to_owned(), id.to_owned()));
            self.posted.lock().unwrap().push(video.clone());
            if self.stall_publish.load(Ordering::SeqCst) {
                self.stalled.store(true, Ordering::SeqCst);
                while self.stall_publish.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                self.stalled.store(false, Ordering::SeqCst);
                return Err(UploadError::new(UploadErrorKind::NotReady, "no answer"));
            }
            match self.publishes.lock().unwrap().pop_front() {
                Some(Ok(post)) => Ok(post),
                Some(Err(kind)) => Err(UploadError::new(kind, "the fake failed")),
                None if self.posts => Ok(NetworkPost {
                    id: "1880028106020515999".into(),
                    link: PostLink::parse(Network::X, "https://x.com/i/status/1880028106020515999")
                        .ok(),
                    issue: None,
                }),
                None => Ok(NetworkPost {
                    id: "17900000000000001".into(),
                    link: Some(PostLink::parse(Network::InstagramReels, REEL).unwrap()),
                    issue: None,
                }),
            }
        }

        fn upload(
            &self,
            video: &VideoUpload,
            run: &mut dyn UploadRun,
        ) -> Result<UploadOutcome, UploadError> {
            let token = run.access_token()?;
            self.tokens.lock().unwrap().push(token.expose().to_owned());
            if run.session().is_none() && video.is_late(std::time::SystemTime::now()) {
                return Err(UploadError::new(UploadErrorKind::Late, "the fake refused"));
            }
            self.videos.lock().unwrap().push(video.clone());
            self.accounts.lock().unwrap().push(run.account().to_owned());
            self.resumed.lock().unwrap().push(run.resumed());
            let attempt = self
                .attempts
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Attempt::Whole);
            let known = run
                .session()
                .filter(|session| self.sessions.lock().unwrap().contains_key(session));
            let session = match known {
                Some(session) => session,
                None => {
                    let mut sessions = self.sessions.lock().unwrap();
                    let session = format!("https://upload.test/session-{}", sessions.len() + 1);
                    sessions.insert(session.clone(), Vec::new());
                    drop(sessions);
                    run.session_started(&session)?;
                    session
                }
            };
            let mut sent = 0;
            loop {
                let have = self.sessions.lock().unwrap()[&session].len() as u64;
                run.confirmed(have)?;
                if have == run.size() {
                    let file = self.sessions.lock().unwrap()[&session].clone();
                    let mut files = self.files.lock().unwrap();
                    files.push(file);
                    return Ok(UploadOutcome::Uploaded(UploadedVideo {
                        id: format!("Xb7kQ2mN9p{}", files.len() % 10),
                    }));
                }
                match attempt {
                    Attempt::FailAfter(chunks, kind) if sent == chunks => {
                        return Err(UploadError::new(kind, "the fake failed"));
                    }
                    Attempt::HoldAfter(chunks) if sent == chunks => {
                        self.holding.store(true, Ordering::SeqCst);
                        while !run.should_stop() {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        self.holding.store(false, Ordering::SeqCst);
                        return Ok(UploadOutcome::Stopped);
                    }
                    _ => {}
                }
                let len = CHUNK.min((run.size() - have) as usize);
                let bytes = run.read(have, len)?;
                self.chunks.lock().unwrap().push((session.clone(), have));
                self.sessions
                    .lock()
                    .unwrap()
                    .get_mut(&session)
                    .unwrap()
                    .extend_from_slice(&bytes);
                sent += 1;
            }
        }

        fn state(&self, access_token: &SecretText, id: &str) -> Result<VideoState, UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.checks.lock().unwrap().push(id.to_owned());
            if self.stall_state.load(Ordering::SeqCst) {
                self.state_stalled.store(true, Ordering::SeqCst);
                while self.stall_state.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            match self.states.lock().unwrap().pop_front() {
                // Instagram drops the container and its bytes.
                Some(Ok(VideoState::Expired)) => {
                    self.forget_sessions();
                    Ok(VideoState::Expired)
                }
                Some(Ok(state)) => Ok(state),
                None if self.reels || self.posts => Ok(VideoState::Processed),
                None if self.drafts => Ok(VideoState::InInbox),
                Some(Err(kind)) => Err(UploadError::new(kind, "the fake failed")),
                // As asked: a scheduled video stays private with its time.
                None => {
                    let last = self.videos.lock().unwrap().last().cloned();
                    let publish_at = last.as_ref().and_then(|video| video.publish_at);
                    Ok(VideoState::Ready {
                        visibility: match (&last, publish_at) {
                            (_, Some(_)) | (None, _) => bardo_domain::Visibility::Private,
                            (Some(video), None) => video.visibility,
                        },
                        publish_at,
                        published_at: None,
                    })
                }
            }
        }

        fn reschedule(
            &self,
            access_token: &SecretText,
            id: &str,
            change: &ScheduleChange,
        ) -> Result<ScheduleOutcome, UploadError> {
            self.tokens
                .lock()
                .unwrap()
                .push(access_token.expose().to_owned());
            self.changes
                .lock()
                .unwrap()
                .push((id.to_owned(), change.clone()));
            match self.reschedules.lock().unwrap().pop_front() {
                Some(Ok(outcome)) => Ok(outcome),
                Some(Err(kind)) => Err(UploadError::new(kind, "the fake failed")),
                None => Ok(ScheduleOutcome::Changed),
            }
        }

        fn poll_delay(&self, _polls: u32) -> Duration {
            Duration::from_millis(1)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, Instant, SystemTime};

    use bardo_domain::{
        CaptionStyle, ConnectedIdentity, ConnectionSecrets, ConnectionStatus, NetworkConnection,
        NetworkConnectionRepository, PersonaDetails, PersonaDraft, PersonaRepository, Provider,
        TokenGrant, TokenSet, VideoMetadataDraft,
    };

    use super::testing::Attempt;
    use super::*;
    use crate::export::tests::{Setup, generated, rendered};
    use crate::render::tests::checked;
    use crate::scenes::tests::{done, wait_done};
    use crate::{ByHand, EditAction, ExportBlock, NoFile, PostStep, PublicationError, RenderError};

    const FILE: &[u8] = b"0123456789";
    pub(crate) const ACCESS: &str = "ya29.upload-access";

    fn youtube(s: &Setup) -> NetworkAccount {
        NetworkAccountRepository::list(&*s.h.db, s.project.channel.unwrap())
            .unwrap()
            .into_iter()
            .find(|account| account.network == Network::YouTube)
            .unwrap()
    }

    /// The project rendered (its YouTube file is `FILE`) with metadata
    /// written, and its YouTube account connected.
    pub(crate) fn ready() -> Setup {
        let s = rendered();
        generated(&s);
        write_render_file(&s);
        connect(&s);
        s
    }

    /// The file of the video's render, as the fake sidecar leaves none.
    pub(crate) fn write_render_file(s: &Setup) {
        s.h.files
            .write(s.project.id, "render-youtube.mp4", FILE)
            .unwrap();
    }

    pub(crate) fn connect(s: &Setup) {
        connect_to(s, "Space Archives");
    }

    pub(crate) fn connect_to(s: &Setup, channel: &str) {
        let account = youtube(s);
        let now = SystemTime::now();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(ACCESS),
                refresh_token: Some(SecretText::new("1//refresh")),
                expires_in: Duration::from_secs(3600),
                scopes: Vec::new(),
            },
            now,
        );
        s.h.connection_secrets
            .set_tokens(s.app.profile().id, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*s.h.db,
            &NetworkConnection {
                account: account.id,
                owner: s.app.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: "UCarchives".into(),
                    name: channel.into(),
                },
                scopes: Vec::new(),
                expires_at: tokens.expires_at(),
                connected_at: now,
                refreshed_at: None,
            },
        )
        .unwrap();
    }

    pub(crate) fn review(s: &Setup) -> UploadReview {
        s.app.upload_review(s.project.id, Network::YouTube).unwrap()
    }

    pub(crate) fn start(s: &Setup, choices: UploadChoices) -> JobId {
        let review = review(s);
        s.app.start_upload(&review, choices).unwrap()
    }

    pub(crate) fn upload(s: &Setup) -> Publication {
        s.app
            .publications
            .publications(s.project.id)
            .unwrap()
            .into_iter()
            .find(|publication| publication.network() == Network::YouTube)
            .unwrap()
    }

    pub(crate) fn state(s: &Setup) -> UploadState {
        s.app.upload_state(&upload(s)).unwrap()
    }

    fn upload_jobs(app: &Bardo) -> Vec<Job> {
        app.jobs()
            .into_iter()
            .filter(|job| job.kind() == JobKind::Upload)
            .collect()
    }

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(Instant::now() < deadline, "never {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_publish_time_that_passed_before_the_upload_started_is_not_retried() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(0, UploadErrorKind::Late));
        let review = review(&s);
        let at = SystemTime::now() + std::time::Duration::from_secs(3600);
        let choices = UploadChoices {
            publish_at: Some(at),
            ..review.choices()
        };
        let job = done(&s.app, start(&s, choices));
        assert_eq!(job.attempts(), 1, "not retried by the queue");
        assert_eq!(
            state(&s),
            UploadState::Failed {
                failure: UploadFailure::ScheduleMissed,
                retryable: false,
            },
            "the user reviews it again with a new time"
        );
        let gone = UploadError::new(UploadErrorKind::NotFound, "gone");
        assert_eq!(
            failure_of(&gone, Network::YouTube).1,
            Some(UploadFailure::Removed)
        );
    }

    /// The next step of the YouTube post, as Publish reads it (#984).
    fn step(s: &Setup) -> PostStep {
        let view = s.app.export_view(s.project.id).unwrap();
        let target = target_on(&view, Network::YouTube).unwrap();
        let state = (target.posted.as_ref()).and_then(|post| s.app.upload_state(&post.publication));
        PostStep::of(&target, Some(&review(s)), state.as_ref(), false)
    }

    #[test]
    fn a_post_goes_from_its_file_to_the_network_one_step_at_a_time() {
        let s = rendered();
        write_render_file(&s);
        assert_eq!(step(&s), PostStep::Texts(ExportBlock::NoMetadata));
        generated(&s);
        assert_eq!(step(&s), PostStep::Export(ByHand::NotConnected));
        connect(&s);
        assert_eq!(step(&s), PostStep::Review);

        let job = start(&s, review(&s).choices());
        done(&s.app, job);
        assert_eq!(state(&s), UploadState::Published);
        assert_eq!(step(&s), PostStep::Open);
    }

    #[test]
    fn an_upload_that_nothing_brings_back_starts_over() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(0, UploadErrorKind::Late));
        let at = SystemTime::now() + Duration::from_secs(3600);
        let choices = UploadChoices {
            publish_at: Some(at),
            ..review(&s).choices()
        };
        done(&s.app, start(&s, choices));
        assert_eq!(step(&s), PostStep::Review);
    }

    /// What the stage reads of a target, changed one thing at a time.
    #[test]
    fn what_is_missing_first_is_the_next_step() {
        let s = ready();
        let now = review(&s);
        let view = s.app.export_view(s.project.id).unwrap();
        let ready = target_on(&view, Network::YouTube).unwrap();
        let of = |target: &ExportTarget| PostStep::of(target, Some(&now), None, false);
        assert_eq!(of(&ready), PostStep::Review);

        let gone = ExportTarget {
            file_gone: true,
            ..ready.clone()
        };
        assert_eq!(of(&gone), PostStep::Render(NoFile::Gone));
        let never = ExportTarget {
            render: None,
            ..ready.clone()
        };
        assert_eq!(of(&never), PostStep::Render(NoFile::Never));
        let outdated = ExportTarget {
            render_current: false,
            ..ready.clone()
        };
        assert_eq!(of(&outdated), PostStep::Render(NoFile::Outdated));
        // An old file comes before texts that are not right either.
        let both = ExportTarget {
            metadata: None,
            ..outdated.clone()
        };
        assert_eq!(of(&both), PostStep::Render(NoFile::Outdated));
        let writing = ExportTarget {
            rendering: true,
            ..never.clone()
        };
        assert_eq!(of(&writing), PostStep::Wait);
        // Another network's render holds the exports and the uploads.
        assert_eq!(PostStep::of(&ready, Some(&now), None, true), PostStep::Wait);
        assert_eq!(
            PostStep::of(&never, Some(&now), None, true),
            PostStep::Render(NoFile::Never)
        );

        // Exported as things are: made to be posted, whatever became of
        // its file, and before an upload.
        let exported = ExportTarget {
            last_current: true,
            ..ready.clone()
        };
        assert_eq!(of(&exported), PostStep::Link);
        let exported_gone = ExportTarget {
            last_current: true,
            ..gone.clone()
        };
        assert_eq!(of(&exported_gone), PostStep::Link);

        // A network that only exports, and a file with no account.
        assert_eq!(
            PostStep::of(&ready, None, None, false),
            PostStep::Export(ByHand::NoUpload)
        );
        let file = ExportTarget {
            file_only: true,
            ..ready.clone()
        };
        assert_eq!(
            PostStep::of(&file, None, None, false),
            PostStep::Export(ByHand::NoAccount)
        );
        let file = ExportTarget {
            last_current: true,
            ..file
        };
        assert_eq!(PostStep::of(&file, None, None, false), PostStep::Folder);

        // Every state of an upload that is not over offers something.
        let at = SystemTime::now();
        let failed = |retryable| UploadState::Failed {
            failure: UploadFailure::ScheduleMissed,
            retryable,
        };
        for (state, step) in [
            (UploadState::Scheduled(at), PostStep::Upload),
            (UploadState::Missed(at), PostStep::Upload),
            (UploadState::Stopped, PostStep::Upload),
            (UploadState::DraftSent, PostStep::Upload),
            (failed(true), PostStep::Upload),
            (failed(false), PostStep::Review),
            (UploadState::Restricted, PostStep::Open),
            (UploadState::Published, PostStep::Open),
        ] {
            assert_eq!(
                PostStep::of(&ready, Some(&now), Some(&state), false),
                step,
                "{state:?}"
            );
        }
    }

    #[test]
    fn no_upload_starts_without_a_connected_account_and_a_confirmed_review() {
        let s = rendered();
        generated(&s);
        let before = review(&s);
        assert_eq!(before.block(), Some(UploadBlock::NotConnected));
        assert!(matches!(
            s.app.start_upload(&before, before.choices()),
            Err(UploadReviewError::Blocked(UploadBlock::NotConnected))
        ));
        // Nor a draft to an unconnected TikTok account.
        assert_eq!(
            s.app
                .upload_review(s.project.id, Network::TikTok)
                .unwrap()
                .block(),
            Some(UploadBlock::NotConnected)
        );
        assert!(matches!(
            s.app.upload_review(s.project.id, Network::X),
            Err(UploadReviewError::NoAccount)
        ));

        s.h.files
            .write(s.project.id, "render-youtube.mp4", FILE)
            .unwrap();
        connect(&s);
        let review = review(&s);
        assert_eq!(review.block(), None);
        assert_eq!(review.channel(), Some("Space Archives"));
        assert_eq!(review.render.as_ref().unwrap().file, "render-youtube.mp4");
        assert_eq!(review.replaces, None);
        // Reviewing sends nothing.
        assert!(upload_jobs(&s.app).is_empty());
        assert!(s.h.uploader.videos.lock().unwrap().is_empty());
        assert!(
            s.app
                .publications
                .publications(s.project.id)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_change_after_the_review_needs_a_new_review() {
        let s = ready();

        // The post.
        let seen = review(&s);
        s.app
            .edit_metadata(
                s.project.id,
                Network::YouTube,
                VideoMetadataDraft {
                    title: "A better title".into(),
                    description: "In 1969 a probe went silent.".into(),
                    tags: vec!["nasa".into()],
                },
            )
            .unwrap();
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Changed)
        ));

        // The rendered file.
        let seen = review(&s);
        s.h.files
            .write(s.project.id, "render-youtube.mp4", b"0123456789abc")
            .unwrap();
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Changed)
        ));

        // The synthetic-content disclosure the review started with.
        let seen = review(&s);
        assert!(!seen.synthetic);
        let narrator = s
            .app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap();
        let mut flagged = narrator.clone();
        flagged.details = PersonaDetails::validate(PersonaDraft {
            realistic_voice: true,
            ..PersonaDraft::from(&narrator.details)
        })
        .unwrap();
        PersonaRepository::save(&*s.h.db, &flagged).unwrap();
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Changed)
        ));
        assert!(review(&s).synthetic, "a realistic voice turns it on");

        // The channel: the account was connected to another one.
        let seen = review(&s);
        connect_to(&s, "Other Channel");
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Changed)
        ));

        // The file: it went after the review was read (#962).
        let seen = review(&s);
        let file = seen.render.clone().unwrap().file;
        let mut bytes = Vec::new();
        let mut there = s.h.files.open(s.project.id, &file).unwrap();
        std::io::Read::read_to_end(&mut there, &mut bytes).unwrap();
        s.h.files.remove(s.project.id, &file).unwrap();
        assert_eq!(review(&s).block(), Some(UploadBlock::FileGone));
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(UploadBlock::FileGone))
        ));
        s.h.files.write(s.project.id, &file, &bytes).unwrap();

        // The cut: the render no longer matches it.
        let seen = review(&s);
        let mut editor = s.app.open_editor(s.project.id).unwrap();
        s.app
            .edit(
                &mut editor,
                EditAction::SetCaptionStyle(CaptionStyle::Punch),
            )
            .unwrap();
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(UploadBlock::RenderOutdated))
        ));
        assert_eq!(review(&s).block(), Some(UploadBlock::RenderOutdated));

        assert!(upload_jobs(&s.app).is_empty());
        assert!(s.h.uploader.videos.lock().unwrap().is_empty());
    }

    #[test]
    fn a_saved_thumbnail_is_set_once_the_video_is_up() {
        let s = ready();
        let before = review(&s);
        assert_eq!(before.thumbnail, None);
        assert!(!before.choices().thumbnail);
        let file = crate::thumbnails::tests::saved_thumbnail(&s.app, s.project.id);
        // The review before the thumbnail was saved no longer matches.
        assert!(matches!(
            s.app.start_upload(&before, before.choices()),
            Err(UploadReviewError::Changed)
        ));
        let review = review(&s);
        assert_eq!(
            review.thumbnail,
            Some((file.clone(), s.h.files.path(s.project.id, &file)))
        );
        // A check that fails once makes the job run again: the picture is
        // sent once.
        s.h.uploader.answer(Err(UploadErrorKind::NetworkDown));
        done(
            &s.app,
            s.app.start_upload(&review, review.choices()).unwrap(),
        );
        let sent = s.h.uploader.thumbnails.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1, b"jpeg");
        let publication = upload(&s);
        assert_eq!(
            publication.upload().unwrap().thumbnail,
            Some(ThumbnailOutcome::Set)
        );
        assert!(publication.post_id().is_some_and(|id| id == sent[0].0));
    }

    #[test]
    fn a_thumbnail_the_network_refuses_leaves_the_video_up() {
        let s = ready();
        crate::thumbnails::tests::saved_thumbnail(&s.app, s.project.id);
        s.h.uploader
            .thumbnail_answers
            .lock()
            .unwrap()
            .push_back(UploadErrorKind::NotAllowed);
        done(&s.app, start(&s, review(&s).choices()));
        let publication = upload(&s);
        let sent = publication.upload().unwrap();
        assert!(sent.status.is_on_network(), "{:?}", sent.status);
        assert_eq!(sent.thumbnail, Some(ThumbnailOutcome::NotAllowed));
    }

    #[test]
    fn an_unticked_thumbnail_stays_home() {
        let s = ready();
        crate::thumbnails::tests::saved_thumbnail(&s.app, s.project.id);
        let review = review(&s);
        let choices = UploadChoices {
            thumbnail: false,
            ..review.choices()
        };
        done(&s.app, s.app.start_upload(&review, choices).unwrap());
        assert!(s.h.uploader.thumbnails.lock().unwrap().is_empty());
        assert_eq!(upload(&s).upload().unwrap().thumbnail, None);
    }

    #[test]
    fn a_confirmed_upload_sends_the_file_with_the_choices_and_is_published() {
        let mut s = ready();
        let review = review(&s);
        let choices = UploadChoices {
            visibility: Visibility::Unlisted,
            made_for_kids: true,
            synthetic: true,
            replace: false,
            publish_at: None,
            share_to_feed: true,
            cover: Duration::ZERO,
            budget: BudgetConsent::Ask,
            hold_draft: false,
            starts_at: None,
            thumbnail: false,
        };
        let job = s.app.start_upload(&review, choices).unwrap();
        done(&s.app, job);

        let post = review.post.as_ref().unwrap();
        let sent = s.h.uploader.videos.lock().unwrap().clone();
        assert_eq!(
            sent,
            [VideoUpload {
                title: post.title.clone().unwrap(),
                description: post.text.clone().unwrap(),
                tags: post.tags.clone(),
                visibility: Visibility::Unlisted,
                made_for_kids: true,
                synthetic: true,
                publish_at: None,
                share_to_feed: true,
                cover: Duration::ZERO,
                paid_partnership: false,
                sponsors: Vec::new(),
            }]
        );
        assert!(
            post.text
                .as_ref()
                .unwrap()
                .contains("Sources in the channel.")
        );
        assert_eq!(*s.h.uploader.files.lock().unwrap(), [FILE.to_vec()]);
        assert_eq!(s.h.uploader.chunk_starts(), [0, 4, 8]);
        assert!(
            s.h.uploader
                .tokens
                .lock()
                .unwrap()
                .iter()
                .all(|token| token == ACCESS)
        );

        let publication = upload(&s);
        assert_eq!(publication.kind.code(), "uploaded");
        assert_eq!(
            publication.upload().unwrap().status,
            UploadStatus::Published
        );
        assert_eq!(publication.render, review.render.as_ref().unwrap().id);
        assert_eq!(
            publication.link.as_ref().unwrap().url(),
            "https://www.youtube.com/watch?v=Xb7kQ2mN9p1"
        );
        assert_eq!(state(&s), UploadState::Published);
        assert!(publication.has_public_metrics());

        // It joins the public metrics sync.
        s.h.stats.set("Xb7kQ2mN9p1", 42, Some(3));
        s.app
            .save_provider_key(Provider::YouTubeData, "AIzaSyTestKey0001abcdefghij")
            .unwrap();
        done(&s.app, s.app.sync_metrics().unwrap());
        let view = s.app.export_view(s.project.id).unwrap();
        let posted = crate::export::tests::target(&view, Network::YouTube)
            .posted
            .clone()
            .unwrap();
        assert_eq!(posted.latest().unwrap().views, 42);
    }

    #[test]
    fn a_video_kept_private_by_the_network_is_restricted_not_failed() {
        let s = ready();
        s.h.uploader.answer(Ok(VideoState::Processing));
        s.h.uploader.answer(Ok(VideoState::Ready {
            visibility: Visibility::Private,
            publish_at: None,
            published_at: None,
        }));
        let review = review(&s);
        let job = start(
            &s,
            UploadChoices {
                visibility: Visibility::Public,
                ..review.choices()
            },
        );
        done(&s.app, job);

        assert_eq!(s.h.uploader.checks.lock().unwrap().len(), 2, "polled");
        let publication = upload(&s);
        assert_eq!(
            publication.upload().unwrap().status,
            UploadStatus::Restricted
        );
        assert_eq!(state(&s), UploadState::Restricted);
        assert!(!publication.has_public_metrics());
        // Neutral: the audit is one possible cause among several, and the
        // guide lists them.
        assert_eq!(
            s.app.text(Text::UploadRestrictedHint),
            "YouTube kept this video private."
        );
    }

    #[test]
    fn a_stopped_upload_resumes_without_sending_what_arrived() {
        let s = ready();
        s.h.uploader.will(Attempt::HoldAfter(1));
        let review = review(&s);
        let job = start(&s, review.choices());
        wait_until("held", || {
            s.h.uploader
                .holding
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        assert!(matches!(state(&s), UploadState::Uploading(_)));
        // While it runs, nothing replaces it or rewrites its file.
        assert_eq!(self::review(&s).block(), Some(UploadBlock::Uploading));
        assert!(matches!(
            s.app.remove_publication(upload(&s).id),
            Err(PublicationError::Uploading)
        ));
        let render = checked(&s.app, s.project.id);
        assert!(matches!(
            s.app.start_render(&render, &render.renderable()),
            Err(RenderError::Uploading)
        ));

        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        assert_eq!(state(&s), UploadState::Stopped);
        let stopped = upload_jobs(&s.app).pop().unwrap();
        assert_eq!(
            stopped.external_handle(),
            Some("https://upload.test/session-1")
        );

        s.app.resume_upload(job).unwrap();
        done(&s.app, job);
        assert_eq!(s.h.uploader.chunk_starts(), [0, 4, 8], "no byte twice");
        assert!(
            s.h.uploader
                .chunks
                .lock()
                .unwrap()
                .iter()
                .all(|(session, _)| session == "https://upload.test/session-1")
        );
        assert_eq!(*s.h.uploader.files.lock().unwrap(), [FILE.to_vec()]);
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_resumed_youtube_upload_waits_for_a_changed_privacy_policy() {
        let s = ready();
        s.h.uploader.will(Attempt::HoldAfter(1));
        let job = start(&s, review(&s).choices());
        wait_until("held", || {
            s.h.uploader
                .holding
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        // The policy changed since (or the agent resumes it for a profile
        // that never accepted it): the stored profile says so.
        let mut profile = s.app.profile().clone();
        profile.privacy = None;
        bardo_domain::ProfileRepository::save(&*s.h.db, &profile).unwrap();

        s.app.resume_upload(job).unwrap();
        wait_done(&s.app, job);
        let resumed = upload_jobs(&s.app).pop().unwrap();
        assert_eq!(resumed.state(), JobState::Failed);
        assert_eq!(
            resumed.failure().map(|failure| failure.kind),
            Some(JobFailureKind::NotAllowed)
        );
        assert_eq!(s.h.uploader.chunk_starts(), [0], "nothing more sent");
    }

    #[test]
    fn a_render_made_while_stopped_ends_the_upload_for_a_new_review() {
        let s = ready();
        s.h.uploader.will(Attempt::HoldAfter(1));
        let review = review(&s);
        let job = start(&s, review.choices());
        wait_until("held", || {
            s.h.uploader
                .holding
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        assert_eq!(state(&s), UploadState::Stopped);

        // Stopped, the project renders again: the file is another one.
        let render = checked(&s.app, s.project.id);
        done(
            &s.app,
            s.app.start_render(&render, &render.renderable()).unwrap(),
        );
        s.h.files
            .write(s.project.id, "render-youtube.mp4", b"9876543210")
            .unwrap();

        s.app.resume_upload(job).unwrap();
        done(&s.app, job);
        assert_eq!(s.h.uploader.chunk_starts(), [0], "nothing of the new file");
        assert_eq!(
            state(&s),
            UploadState::Failed {
                failure: UploadFailure::RenderChanged,
                retryable: false,
            }
        );
        assert_eq!(
            s.app
                .upload_failure_text(&UploadFailure::RenderChanged, Network::YouTube),
            "The render changed after the review, so the rest of the file is not what you reviewed. Review the upload again."
        );

        // A new review sends the new file whole.
        let again = self::review(&s);
        assert_eq!(again.block(), None);
        let next = s
            .app
            .start_upload(
                &again,
                UploadChoices {
                    replace: true,
                    ..again.choices()
                },
            )
            .unwrap();
        done(&s.app, next);
        assert_eq!(
            *s.h.uploader.files.lock().unwrap(),
            [b"9876543210".to_vec()]
        );
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_video_still_processing_frees_the_queue_and_is_checked_again() {
        let s = ready();
        let polls = s.h.uploader.processing_polls();
        for _ in 0..=polls {
            s.h.uploader.answer(Ok(VideoState::Processing));
        }
        let review = review(&s);
        let first = start(&s, review.choices());
        done(&s.app, first);
        assert_eq!(
            s.h.uploader.checks.lock().unwrap().len(),
            polls as usize + 1
        );
        assert_eq!(state(&s), UploadState::StillProcessing);
        let publication = upload(&s);
        assert_eq!(
            publication.upload().unwrap().status,
            UploadStatus::Processing
        );
        assert!(!publication.is_posted());
        assert!(matches!(
            s.app.resume_upload(first),
            Err(UploadReviewError::Job(_))
        ));

        let check = s.app.check_upload(publication.id).unwrap();
        assert_ne!(check, first);
        done(&s.app, check);
        assert_eq!(state(&s), UploadState::Published);
        let publication = upload(&s);
        assert_eq!(publication.upload().unwrap().job, check);
        assert_eq!(s.h.uploader.chunk_starts(), [0, 4, 8], "not sent again");
        assert_eq!(s.h.uploader.videos.lock().unwrap().len(), 1);
        assert!(matches!(
            s.app.check_upload(publication.id),
            Err(UploadReviewError::NotNow)
        ));
    }

    #[test]
    fn a_dropped_connection_retries_from_what_arrived() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(2, UploadErrorKind::NetworkDown));
        let review = review(&s);
        let job = done(&s.app, start(&s, review.choices()));
        assert_eq!(job.attempts(), 2, "retried by the queue");
        assert_eq!(s.h.uploader.chunk_starts(), [0, 4, 8]);
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn an_expired_session_sends_the_file_again_in_a_new_one() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(1, UploadErrorKind::NetworkDown));
        s.h.uploader.will(Attempt::HoldAfter(0));
        let review = review(&s);
        let job = start(&s, review.choices());
        wait_until("held", || {
            s.h.uploader
                .holding
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        s.h.uploader.forget_sessions();
        s.app.retry_job(job).unwrap();
        done(&s.app, job);
        assert_eq!(s.h.uploader.chunk_starts(), [0, 0, 4, 8]);
        assert_eq!(*s.h.uploader.files.lock().unwrap(), [FILE.to_vec()]);
    }

    #[test]
    fn a_used_up_quota_stops_the_upload_without_retrying() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(0, UploadErrorKind::QuotaExceeded));
        let review = review(&s);
        let job = wait_done(&s.app, start(&s, review.choices()));
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "no retry loop");
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::LimitReached);
        assert_eq!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Failed(UploadFailure::QuotaExceeded)
        );
        assert!(matches!(
            state(&s),
            UploadState::Failed {
                failure: UploadFailure::QuotaExceeded,
                retryable: true
            }
        ));
        assert!(
            s.app
                .upload_failure_text(&UploadFailure::QuotaExceeded, Network::YouTube)
                .contains("quota")
        );
    }

    #[test]
    fn a_refused_sign_in_asks_to_reconnect() {
        let s = ready();
        s.h.uploader
            .will(Attempt::FailAfter(0, UploadErrorKind::Refused));
        let review = review(&s);
        let job = wait_done(&s.app, start(&s, review.choices()));
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1);
        assert_eq!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Failed(UploadFailure::ReconnectNeeded)
        );
    }

    #[test]
    fn a_video_the_network_rejects_fails_the_upload_for_good() {
        let s = ready();
        s.h.uploader
            .answer(Ok(VideoState::Rejected("duplicate".into())));
        let review = review(&s);
        done(&s.app, start(&s, review.choices()));
        assert_eq!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Failed(UploadFailure::Rejected("duplicate".into()))
        );
        assert_eq!(
            state(&s),
            UploadState::Failed {
                failure: UploadFailure::Rejected("duplicate".into()),
                retryable: false
            }
        );
        assert_eq!(
            s.app.upload_failure_text(
                &UploadFailure::Rejected("duplicate".into()),
                Network::YouTube
            ),
            "YouTube rejected the video (duplicate). Fix it and upload again."
        );
        // A permission taken away is the account's, not a key's.
        let text = s.app.upload_failure_text(
            &UploadFailure::Job(JobFailureKind::NotAllowed),
            Network::InstagramReels,
        );
        assert!(text.starts_with("Meta refused access."), "{text}");
        // Nor in the list of jobs, where a render keeps the plain reason.
        let jobs = s.app.jobs();
        let upload = jobs.iter().find(|job| job_account(job).is_some()).unwrap();
        let text = (s.app).job_failure_text(upload, JobFailureKind::NotAllowed);
        assert!(text.contains("YouTube Data API"), "{text}");
        let other = jobs.iter().find(|job| job_account(job).is_none()).unwrap();
        assert_eq!(
            s.app.job_failure_text(other, JobFailureKind::NotAllowed),
            s.app
                .text(Text::JobFailureKindName(JobFailureKind::NotAllowed))
        );
        // What the network says of a refused request, without the log's code.
        assert_eq!(
            in_its_words("HTTP 403: Forbidden: too long"),
            "Forbidden: too long"
        );
        assert_eq!(in_its_words("HTTP 403"), "HTTP 403");
        assert_eq!(
            s.app
                .upload_failure_text(&UploadFailure::Refused("too long".into()), Network::X),
            "X refused this upload: “too long”. Change what it asks for and upload again."
        );
        // A new upload replaces it once confirmed.
        let again = self::review(&s);
        assert_eq!(again.block(), None);
        assert!(again.replaces.is_some());
    }

    #[test]
    fn an_upload_replaces_a_linked_post_only_once_confirmed_and_back() {
        let s = ready();
        let view = s.app.export_view(s.project.id).unwrap();
        done(
            &s.app,
            s.app.start_export(&view, &[Network::YouTube]).unwrap(),
        );
        const SHORT: &str = "https://youtube.com/shorts/dQw4w9WgXcQ";
        let manual = s
            .app
            .mark_posted(s.project.id, Network::YouTube, SHORT, false)
            .unwrap();

        let review = review(&s);
        assert_eq!(review.replaces.as_ref(), Some(&manual));
        assert!(matches!(
            s.app.start_upload(&review, review.choices()),
            Err(UploadReviewError::ReplaceNotConfirmed)
        ));
        assert!(upload_jobs(&s.app).is_empty());
        let job = s
            .app
            .start_upload(
                &review,
                UploadChoices {
                    replace: true,
                    ..review.choices()
                },
            )
            .unwrap();
        done(&s.app, job);
        assert_eq!(
            s.app.publications.publications(s.project.id).unwrap().len(),
            1
        );
        assert!(upload(&s).upload().is_some());

        // And back: a pasted link replaces the upload once confirmed.
        assert!(matches!(
            s.app
                .mark_posted(s.project.id, Network::YouTube, SHORT, false),
            Err(PublicationError::ReplacesUpload)
        ));
        let linked = s
            .app
            .mark_posted(s.project.id, Network::YouTube, SHORT, true)
            .unwrap();
        assert_eq!(linked.kind, PublicationKind::Manual);
        assert_eq!(upload(&s), linked);
    }

    #[test]
    fn a_publication_and_its_upload_states_follow_the_job() {
        let s = ready();
        let failed = Upload {
            status: UploadStatus::Failed(UploadFailure::UploadLimit),
            ..Upload::queued(Visibility::Public, JobId::new())
        };
        assert_eq!(
            upload_state(&failed, None),
            UploadState::Failed {
                failure: UploadFailure::UploadLimit,
                retryable: false
            }
        );
        assert!(!upload_state(&failed, None).is_active());

        s.h.uploader.will(Attempt::HoldAfter(0));
        let review = review(&s);
        let job = start(&s, review.choices());
        wait_until("held", || {
            s.h.uploader
                .holding
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        assert!(state(&s).is_active());
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);
        assert!(!state(&s).is_active());
        // A stopped upload can be unlinked; its job then sends nothing.
        s.app.remove_publication(upload(&s).id).unwrap();
        s.app.retry_job(job).unwrap();
        done(&s.app, job);
        assert!(s.h.uploader.files.lock().unwrap().is_empty());
    }
}

/// Reels (#81): the review's specs and choices, publishing within the
/// limit, and a dropped container sent again.
#[cfg(test)]
pub(crate) mod reel_tests {
    use std::time::{Duration, Instant, SystemTime};

    use bardo_domain::{
        ConnectedIdentity, ConnectionSecrets, ConnectionStatus, NetworkConnection,
        NetworkConnectionRepository, NetworkPost, PublishingLimit, TokenGrant, TokenSet,
    };
    use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

    use super::testing::{Attempt, REEL};
    use super::*;
    use crate::export::tests::{Setup, rendered_with};
    use crate::scenes::tests::{done, wait_done};

    const IG_USER: &str = "17841400008460056";
    const ACCESS: &str = "EAAG-reel-page-token";
    const FILE: &str = "render-instagram_reels.mp4";

    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(body);
        bytes
    }

    /// A small MP4 file, its index first or last.
    fn reel_file(fast_start: bool) -> Vec<u8> {
        let ftyp = mp4_box(b"ftyp", b"isom\0\0\x02\0isomavc1");
        let moov = mp4_box(b"moov", b"index");
        let mdat = mp4_box(b"mdat", b"frames frames");
        if fast_start {
            [ftyp, moov, mdat].concat()
        } else {
            [ftyp, mdat, moov, b"!".to_vec()].concat()
        }
    }

    fn write_reel(s: &Setup, bytes: &[u8]) {
        s.h.files.write(s.project.id, FILE, bytes).unwrap();
        s.h.media.probes.lock().unwrap().insert(
            String::from_utf8_lossy(bytes).into_owned(),
            MediaInfo {
                duration: Duration::from_secs(30),
                video: Some(VideoStream {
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
    }

    fn reels(s: &Setup) -> NetworkAccount {
        NetworkAccountRepository::list(&*s.h.db, s.project.channel.unwrap())
            .unwrap()
            .into_iter()
            .find(|account| account.network == Network::InstagramReels)
            .unwrap()
    }

    fn connect_as(s: &Setup, id: &str, name: &str) {
        let account = reels(s);
        let now = SystemTime::now();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(ACCESS),
                refresh_token: Some(SecretText::new("EAAG-user-token")),
                expires_in: Duration::from_secs(60 * 24 * 60 * 60),
                scopes: Vec::new(),
            },
            now,
        );
        s.h.connection_secrets
            .set_tokens(s.app.profile().id, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*s.h.db,
            &NetworkConnection {
                account: account.id,
                owner: s.app.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: id.into(),
                    name: name.into(),
                },
                scopes: Vec::new(),
                expires_at: tokens.expires_at(),
                connected_at: now,
                refreshed_at: None,
            },
        )
        .unwrap();
    }

    /// Metadata for every account of the project, the Reel's caption with
    /// hashtags.
    pub(crate) fn generate(s: &Setup) {
        let answer = serde_json::json!({ "posts": [
            {
                "network": "youtube",
                "title": "The probe nobody found",
                "description": "In 1969 a probe went silent.",
                "tags": ["space history", "nasa"]
            },
            {
                "network": "tiktok",
                "title": "",
                "description": "The probe nobody found.",
                "tags": ["#space", "nasa"]
            },
            {
                "network": "instagram_reels",
                "title": "",
                "description": "In 1969 a probe went silent. Nobody found it.",
                "tags": ["space", "nasa"]
            }
        ]});
        s.h.text.answers.lock().unwrap().push(answer.to_string());
        done(
            &s.app,
            s.app
                .generate_metadata(s.project.id, crate::BudgetConsent::Ask)
                .unwrap(),
        );
    }

    /// The project rendered with metadata, its Instagram account connected
    /// and its Reel's file in fast start.
    pub(crate) fn ready() -> Setup {
        let s = rendered_with(&[Network::InstagramReels]);
        generate(&s);
        write_reel(&s, &reel_file(true));
        connect_as(&s, IG_USER, "@arquivosdoespaco");
        s
    }

    pub(crate) fn review(s: &Setup) -> UploadReview {
        s.app
            .upload_review(s.project.id, Network::InstagramReels)
            .unwrap()
    }

    fn start(s: &Setup, choices: UploadChoices) -> JobId {
        let review = review(s);
        s.app.start_upload(&review, choices).unwrap()
    }

    pub(crate) fn upload(s: &Setup) -> Publication {
        s.app
            .publications
            .publications(s.project.id)
            .unwrap()
            .into_iter()
            .find(|publication| publication.network() == Network::InstagramReels)
            .unwrap()
    }

    pub(crate) fn state(s: &Setup) -> UploadState {
        s.app.upload_state(&upload(s)).unwrap()
    }

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(Instant::now() < deadline, "never {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn full() -> PublishingLimit {
        PublishingLimit {
            used: 50,
            total: 50,
            window: Duration::from_secs(24 * 60 * 60),
        }
    }

    #[test]
    fn a_job_saved_before_reels_reads_with_their_defaults() {
        let payload: UploadPayload = serde_json::from_str(
            r#"{"project":"p","publication":"q","account":"a","network":"youtube",
                "render":"r","file":"f","size":1,"title":"t","description":"d",
                "tags":[],"visibility":"public","made_for_kids":false,"synthetic":false}"#,
        )
        .unwrap();
        assert!(payload.share_to_feed);
        assert_eq!(payload.cover_ms, 0);
        assert_eq!(payload.destination, "");
        let checkpoint: UploadCheckpoint =
            serde_json::from_str(r#"{"confirmed":4,"video":null}"#).unwrap();
        assert_eq!(checkpoint.held, None);
        assert_eq!(checkpoint.dropped, None);
        assert_eq!(
            to_json(&UploadCheckpoint {
                confirmed: 4,
                ..UploadCheckpoint::default()
            }),
            r#"{"confirmed":4,"video":null}"#
        );
    }

    #[test]
    fn spec_problems_read_with_their_numbers() {
        let s = ready();
        let text = |problem| s.app.reel_spec_text(&problem);
        assert_eq!(
            text(ReelSpecProblem::Codec("vp9".into())),
            "Video codec vp9: Instagram takes H.264 or HEVC."
        );
        assert_eq!(
            text(ReelSpecProblem::FrameRate(1500)),
            "15 frames per second: Instagram takes 23 to 60."
        );
        assert_eq!(
            text(ReelSpecProblem::FrameRate(2397)),
            "23.97 frames per second: Instagram takes 23 to 60."
        );
        assert_eq!(
            text(ReelSpecProblem::TooShort(Duration::from_millis(2_500))),
            "0:02.5 long: a Reel is at least 3 seconds."
        );
        assert!(text(ReelSpecProblem::TooBig(312_400_000)).contains("312.4"));
    }

    #[test]
    fn no_reel_goes_up_without_a_confirmed_review_of_a_file_that_meets_the_specs() {
        let s = rendered_with(&[Network::InstagramReels]);
        generate(&s);
        write_reel(&s, &reel_file(false));
        connect_as(&s, IG_USER, "@arquivosdoespaco");

        let seen = review(&s);
        assert!(seen.is_reel());
        assert_eq!(
            seen.spec_problems,
            [SpecProblem::Reel(ReelSpecProblem::MoovNotFirst)]
        );
        assert_eq!(seen.block(), Some(UploadBlock::Specs));
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(UploadBlock::Specs))
        ));
        assert_eq!(
            s.app.reel_spec_text(&ReelSpecProblem::MoovNotFirst),
            "The file's index comes after the media (not fast start)."
        );

        // A file that meets them, reviewed before it changed: review again.
        write_reel(&s, &reel_file(true));
        let review = review(&s);
        assert_eq!(review.block(), None);
        assert_eq!(review.channel(), Some("@arquivosdoespaco"));
        let caption = review.post.as_ref().unwrap().text.clone().unwrap();
        assert!(caption.ends_with("#space #nasa"), "{caption}");
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(_) | UploadReviewError::Changed)
        ));
        // Nor a due time already past, nor a cover past the end.
        let earlier = SystemTime::now() - Duration::from_secs(60);
        assert!(matches!(
            s.app.start_upload(
                &review,
                UploadChoices {
                    publish_at: Some(earlier),
                    ..review.choices()
                }
            ),
            Err(UploadReviewError::Schedule(ScheduleProblem::Past))
        ));
        let end = review.render.as_ref().unwrap().duration;
        assert!(matches!(
            s.app.start_upload(
                &review,
                UploadChoices {
                    cover: end + Duration::from_secs(1),
                    ..review.choices()
                }
            ),
            Err(UploadReviewError::CoverPastEnd)
        ));
        assert!(s.h.reels.videos.lock().unwrap().is_empty(), "nothing sent");
        assert!(s.h.reels.limit_reads.lock().unwrap().is_empty());
        assert!(
            s.app
                .publications
                .publications(s.project.id)
                .unwrap()
                .is_empty()
        );

        done(
            &s.app,
            s.app.start_upload(&review, review.choices()).unwrap(),
        );
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_confirmed_reel_goes_up_with_its_choices_and_bardo_publishes_it() {
        let s = ready();
        let review = review(&s);
        let caption = review.post.as_ref().unwrap().text.clone().unwrap();
        let cover = review.render.as_ref().unwrap().duration / 2;
        let choices = UploadChoices {
            synthetic: true,
            share_to_feed: false,
            cover,
            ..review.choices()
        };
        done(&s.app, s.app.start_upload(&review, choices).unwrap());

        let sent = s.h.reels.videos.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].description, caption);
        assert!(sent[0].synthetic);
        assert!(!sent[0].share_to_feed);
        assert_eq!(
            sent[0].cover,
            Duration::from_millis(cover.as_millis() as u64)
        );
        assert_eq!(sent[0].publish_at, None);
        assert_eq!(*s.h.reels.accounts.lock().unwrap(), [IG_USER]);
        assert_eq!(*s.h.reels.files.lock().unwrap(), [reel_file(true)]);
        // The limit before the container and again before publishing.
        assert_eq!(*s.h.reels.limit_reads.lock().unwrap(), [IG_USER, IG_USER]);
        let published = s.h.reels.published.lock().unwrap().clone();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].0, IG_USER);
        assert_eq!(
            published[0].1,
            *s.h.reels.checks.lock().unwrap().last().unwrap()
        );
        assert!(
            s.h.reels
                .tokens
                .lock()
                .unwrap()
                .iter()
                .all(|token| token == ACCESS)
        );

        let publication = upload(&s);
        let upload = publication.upload().unwrap();
        assert_eq!(upload.status, UploadStatus::Published);
        assert_eq!(upload.issue, None);
        assert_eq!(publication.link.as_ref().unwrap().url(), REEL);
        assert_eq!(state(&s), UploadState::Published);
        assert!(
            s.h.uploader.videos.lock().unwrap().is_empty(),
            "not YouTube"
        );
    }

    #[test]
    fn a_reel_over_the_publishing_limit_waits_queued_and_says_when_it_goes() {
        let s = ready();
        s.h.reels.limit(Ok(full()));
        let review = review(&s);
        let before = SystemTime::now();
        let job = start(&s, review.choices());
        wait_until("held", || {
            matches!(state(&s), UploadState::OverLimit { .. })
        });

        let UploadState::OverLimit {
            until,
            frees,
            used,
            total,
        } = state(&s)
        else {
            unreachable!()
        };
        assert_eq!((used, total), (Some(50), Some(50)));
        assert!(!frees, "other apps filled it: Bardo only reads it again");
        // No post of Bardo's in the window: read again in an hour.
        let hour = Duration::from_secs(3600);
        assert!(until >= before + hour - Duration::from_secs(1));
        assert!(until <= SystemTime::now() + hour + Duration::from_secs(1));
        assert!(state(&s).is_active());
        assert_eq!(self::review(&s).block(), Some(UploadBlock::Uploading));
        assert!(s.h.reels.videos.lock().unwrap().is_empty(), "nothing sent");
        let queued = s.app.jobs().into_iter().find(|j| j.id() == job).unwrap();
        assert_eq!(queued.state(), JobState::Queued);
        assert_eq!(queued.attempts(), 0, "waiting is not a failed attempt");
        assert!(
            s.app
                .upload_over_limit_text(Network::InstagramReels, until, frees, used, total)
                .contains("and 50 went out, some through other apps")
        );

        // Stopped while it waits, it resumes and goes when there is room.
        s.app.cancel_job(job).unwrap();
        assert_eq!(state(&s), UploadState::Stopped);
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);
        assert_eq!(state(&s), UploadState::Published);
        assert_eq!(*s.h.reels.files.lock().unwrap(), [reel_file(true)]);
    }

    #[test]
    fn a_reel_refused_over_the_limit_when_publishing_waits_for_the_next_read() {
        let s = ready();
        s.h.reels.publish_answer(Err(UploadErrorKind::UploadLimit));
        let job = start(&s, review(&s).choices());
        wait_until("held", || {
            matches!(state(&s), UploadState::OverLimit { .. })
        });
        let UploadState::OverLimit { used, total, .. } = state(&s) else {
            unreachable!()
        };
        assert_eq!((used, total), (None, None));
        assert_eq!(s.h.reels.files.lock().unwrap().len(), 1, "the file went");
        assert_eq!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Processing
        );
        s.app.cancel_job(job).unwrap();
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);
        assert_eq!(state(&s), UploadState::Published);
        assert_eq!(s.h.reels.files.lock().unwrap().len(), 1, "not sent again");
        assert_eq!(s.h.reels.published.lock().unwrap().len(), 2);
    }

    #[test]
    fn an_expired_container_sends_the_file_again_and_then_publishes() {
        let s = ready();
        s.h.reels.answer(Ok(VideoState::Expired));
        let job = done(&s.app, start(&s, review(&s).choices()));

        assert_eq!(
            *s.h.reels.files.lock().unwrap(),
            [reel_file(true), reel_file(true)]
        );
        let size = reel_file(true).len() as u64;
        let starts = s.h.reels.chunk_starts();
        assert_eq!(starts.first(), Some(&0));
        assert_eq!(starts.iter().filter(|at| **at == 0).count(), 2);
        assert!(starts.iter().all(|at| *at < size));
        assert_eq!(s.h.reels.published.lock().unwrap().len(), 1);
        assert_eq!(job.attempts(), 1, "starting over is not a failed attempt");
        assert!(job.failure().is_none());
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_reel_instagram_keeps_dropping_goes_again_twice_and_then_fails() {
        let s = ready();
        for _ in 0..=MAX_RESTARTS {
            s.h.reels.answer(Ok(VideoState::Expired));
        }
        let job = wait_done(&s.app, start(&s, review(&s).choices()));

        assert_eq!(
            s.h.reels.files.lock().unwrap().len(),
            1 + MAX_RESTARTS as usize
        );
        assert!(job.failure().is_some(), "{:?}", job.state());
        assert!(s.h.reels.published.lock().unwrap().is_empty());
    }

    #[test]
    fn what_instagram_published_without_shows_on_the_publication() {
        let s = ready();
        s.h.reels.publish_answer(Ok(NetworkPost {
            id: "17900000000000001".into(),
            link: None,
            issue: Some("The audio could not be added to the reel".into()),
        }));
        done(&s.app, start(&s, review(&s).choices()));

        let publication = upload(&s);
        assert_eq!(
            publication.upload().unwrap().issue.as_deref(),
            Some("The audio could not be added to the reel")
        );
        assert_eq!(publication.link, None, "made, without a known address");
        assert_eq!(
            publication.upload().unwrap().network_id.as_deref(),
            Some("17900000000000001"),
            "its media id is kept to read its insights"
        );
        assert_eq!(state(&s), UploadState::Published);
        assert_eq!(
            s.app
                .upload_issue_text("The audio could not be added to the reel"),
            "Instagram published the Reel with a warning: The audio could not be added to the reel"
        );
    }

    #[test]
    fn a_published_reel_reads_its_insights_by_media_id_linked_or_not() {
        let s = ready();
        done(&s.app, start(&s, review(&s).choices()));
        s.h.instagram_insights.set("17900000000000001", 800);
        done(&s.app, s.app.sync_metrics().unwrap());
        assert_eq!(
            s.h.instagram_insights.reads(),
            [vec!["17900000000000001".to_owned()]]
        );
        assert!(s.h.instagram_insights.pages().is_empty(), "no listing");
        assert!(
            s.h.instagram_insights
                .tokens
                .lock()
                .unwrap()
                .iter()
                .all(|t| t == ACCESS)
        );

        // Exported and linked as the post the user made: the media id
        // stays.
        let view = s.app.export_view(s.project.id).unwrap();
        done(
            &s.app,
            s.app
                .start_export(&view, &[Network::InstagramReels])
                .unwrap(),
        );
        let linked = s
            .app
            .mark_posted(s.project.id, Network::InstagramReels, REEL, true)
            .unwrap();
        assert_eq!(linked.kind, PublicationKind::Manual);
        assert_eq!(linked.insights_id.as_deref(), Some("17900000000000001"));
        done(&s.app, s.app.sync_metrics().unwrap());
        assert!(s.h.instagram_insights.pages().is_empty());
        let snapshots = s.app.publications.snapshots(linked.id).unwrap();
        assert_eq!(snapshots.len(), 2, "the history goes on");
        assert_eq!(snapshots[1].views, 800);
    }

    #[test]
    fn a_reel_not_ready_to_publish_is_checked_again_first() {
        let s = ready();
        s.h.reels.publish_answer(Err(UploadErrorKind::NotReady));
        done(&s.app, start(&s, review(&s).choices()));
        assert_eq!(s.h.reels.published.lock().unwrap().len(), 2);
        assert_eq!(s.h.reels.checks.lock().unwrap().len(), 2);
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_limit_bardo_may_not_read_does_not_hold_the_reel() {
        let s = ready();
        s.h.reels.limit(Err(UploadErrorKind::NotAllowed));
        done(&s.app, start(&s, review(&s).choices()));
        assert_eq!(state(&s), UploadState::Published);
    }

    #[test]
    fn a_reel_still_processing_is_checked_again_on_its_container() {
        let s = ready();
        let polls = s.h.reels.processing_polls();
        // Still processing after the upload and after the first check.
        for _ in 0..2 * (polls + 1) {
            s.h.reels.answer(Ok(VideoState::Processing));
        }
        done(&s.app, start(&s, review(&s).choices()));
        assert_eq!(state(&s), UploadState::StillProcessing);

        let check = s.app.check_upload(upload(&s).id).unwrap();
        done(&s.app, check);
        assert_eq!(state(&s), UploadState::StillProcessing);
        let check = s.app.check_upload(upload(&s).id).unwrap();
        done(&s.app, check);
        assert_eq!(state(&s), UploadState::Published);
        let checks = s.h.reels.checks.lock().unwrap().clone();
        assert!(checks.iter().all(|id| *id == checks[0]), "{checks:?}");
        assert_eq!(s.h.reels.files.lock().unwrap().len(), 1, "not sent again");
    }

    #[test]
    fn a_reel_never_goes_to_another_account_than_the_one_reviewed() {
        let s = ready();
        s.h.reels.will(Attempt::HoldAfter(1));
        let job = start(&s, review(&s).choices());
        wait_until("held", || {
            s.h.reels.holding.load(std::sync::atomic::Ordering::SeqCst)
        });
        s.app.cancel_job(job).unwrap();
        wait_done(&s.app, job);

        connect_as(&s, "17841400000000001", "@another");
        s.app.resume_upload(job).unwrap();
        wait_done(&s.app, job);
        assert_eq!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Failed(UploadFailure::AccountChanged)
        );
        assert_eq!(s.h.reels.chunk_starts(), [0], "nothing more sent");
        assert!(s.h.reels.published.lock().unwrap().is_empty());
    }
}

#[cfg(test)]
mod tiktok_tests {
    use std::time::{Duration, Instant, SystemTime};

    use bardo_domain::{
        ConnectedIdentity, ConnectionSecrets, ConnectionStatus, NetworkConnection,
        NetworkConnectionRepository, TIKTOK_DRAFT_WINDOW, TokenGrant, TokenSet,
    };
    use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

    use super::testing::Attempt;
    use super::*;
    use crate::export::tests::{Setup, rendered_with};
    use crate::scenes::tests::{done, wait_done};

    const OPEN_ID: &str = "-000OpenIdOfTheCreator";
    const ACCESS: &str = "act.tiktok-access-token";
    const FILE: &str = "render-tiktok.mp4";

    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(body);
        bytes
    }

    /// A small MP4 file.
    fn tiktok_file() -> Vec<u8> {
        [
            mp4_box(b"ftyp", b"isom\0\0\x02\0isomavc1"),
            mp4_box(b"mdat", b"frames frames"),
            mp4_box(b"moov", b"index"),
        ]
        .concat()
    }

    /// Writes the render with what ffprobe reads of it.
    fn write_render(s: &Setup, bytes: &[u8], frame_rate: (u32, u32)) {
        s.h.files.write(s.project.id, FILE, bytes).unwrap();
        s.h.media.probes.lock().unwrap().insert(
            String::from_utf8_lossy(bytes).into_owned(),
            MediaInfo {
                duration: Duration::from_secs(45),
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1080,
                    height: 1920,
                    frame_rate,
                }),
                audio: Some(AudioStream {
                    codec: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                }),
            },
        );
    }

    fn tiktok(s: &Setup) -> NetworkAccount {
        NetworkAccountRepository::list(&*s.h.db, s.project.channel.unwrap())
            .unwrap()
            .into_iter()
            .find(|account| account.network == Network::TikTok)
            .unwrap()
    }

    fn connect(s: &Setup) {
        let account = tiktok(s);
        let now = SystemTime::now();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(ACCESS),
                refresh_token: Some(SecretText::new("rft.tiktok-refresh-token")),
                expires_in: Duration::from_secs(24 * 60 * 60),
                scopes: Vec::new(),
            },
            now,
        );
        s.h.connection_secrets
            .set_tokens(s.app.profile().id, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*s.h.db,
            &NetworkConnection {
                account: account.id,
                owner: s.app.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: OPEN_ID.into(),
                    name: "@arquivosdoespaco".into(),
                },
                scopes: Vec::new(),
                expires_at: tokens.expires_at(),
                connected_at: now,
                refreshed_at: None,
            },
        )
        .unwrap();
    }

    fn generate(s: &Setup) {
        let answer = serde_json::json!({ "posts": [
            {
                "network": "youtube",
                "title": "The probe nobody found",
                "description": "In 1969 a probe went silent.",
                "tags": ["space history", "nasa"]
            },
            {
                "network": "tiktok",
                "title": "",
                "description": "The probe nobody found.",
                "tags": ["#space", "nasa"]
            }
        ]});
        s.h.text.answers.lock().unwrap().push(answer.to_string());
        done(
            &s.app,
            s.app
                .generate_metadata(s.project.id, crate::BudgetConsent::Ask)
                .unwrap(),
        );
    }

    /// The project rendered with metadata, its TikTok account connected
    /// and its file within TikTok's specs.
    fn ready() -> Setup {
        let s = rendered_with(&[]);
        generate(&s);
        write_render(&s, &tiktok_file(), (30, 1));
        connect(&s);
        s
    }

    fn review(s: &Setup) -> UploadReview {
        s.app.upload_review(s.project.id, Network::TikTok).unwrap()
    }

    fn start(s: &Setup, choices: UploadChoices) -> JobId {
        let review = review(s);
        s.app.start_upload(&review, choices).unwrap()
    }

    fn draft(s: &Setup) -> Publication {
        s.app
            .publications
            .publications(s.project.id)
            .unwrap()
            .into_iter()
            .find(|publication| publication.network() == Network::TikTok)
            .unwrap()
    }

    fn state(s: &Setup) -> UploadState {
        s.app.upload_state(&draft(s)).unwrap()
    }

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(Instant::now() < deadline, "never {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn tiktok_spec_problems_read_with_their_numbers() {
        let s = ready();
        let text = |problem| s.app.spec_text(&SpecProblem::TikTok(problem));
        assert_eq!(
            text(TikTokSpecProblem::Codec("av1".into())),
            "Video codec av1: TikTok takes H.264, H.265, VP8 or VP9."
        );
        assert_eq!(
            text(TikTokSpecProblem::FrameRate(2000)),
            "20 frames per second: TikTok takes 23 to 60."
        );
        assert_eq!(
            text(TikTokSpecProblem::PictureSize(320, 568)),
            "320×568 pixels: TikTok takes 360 to 4096 pixels per side."
        );
        assert_eq!(
            text(TikTokSpecProblem::TooLong(Duration::from_secs(612))),
            "10:12 long: TikTok takes up to 10 minutes from apps."
        );
        assert!(text(TikTokSpecProblem::TooBig(4_100_000_000)).contains("4100"));
    }

    #[test]
    fn no_draft_goes_without_a_confirmed_review_of_a_file_that_meets_the_specs() {
        let s = rendered_with(&[]);
        generate(&s);
        write_render(&s, &tiktok_file(), (20, 1));
        connect(&s);

        let seen = review(&s);
        assert!(seen.is_draft());
        assert_eq!(
            seen.spec_problems,
            [SpecProblem::TikTok(TikTokSpecProblem::FrameRate(2000))]
        );
        assert_eq!(seen.block(), Some(UploadBlock::Specs));
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(UploadBlock::Specs))
        ));

        // A file within them: the review shows the account and the caption.
        let fixed = [tiktok_file(), b"30fps".to_vec()].concat();
        write_render(&s, &fixed, (30, 1));
        let review = review(&s);
        assert_eq!(review.block(), None);
        assert_eq!(review.channel(), Some("@arquivosdoespaco"));
        let caption = review.post.as_ref().unwrap().text.clone().unwrap();
        assert!(caption.contains("#space"), "{caption}");
        // Not the review of the earlier file.
        assert!(matches!(
            s.app.start_upload(&seen, seen.choices()),
            Err(UploadReviewError::Blocked(_) | UploadReviewError::Changed)
        ));
        // TikTok takes no publish time, and Bardo schedules no drafts.
        let later = SystemTime::now() + Duration::from_secs(3600);
        assert!(matches!(
            s.app.start_upload(
                &review,
                UploadChoices {
                    publish_at: Some(later),
                    ..review.choices()
                }
            ),
            Err(UploadReviewError::NoSchedule)
        ));
        assert!(s.h.tiktok.videos.lock().unwrap().is_empty(), "nothing sent");
        assert!(
            s.app
                .publications
                .publications(s.project.id)
                .unwrap()
                .is_empty()
        );

        done(
            &s.app,
            s.app.start_upload(&review, review.choices()).unwrap(),
        );
        assert_eq!(state(&s), UploadState::DraftSent);
    }

    #[test]
    fn a_confirmed_draft_lands_in_the_inbox_with_the_caption_to_paste() {
        let s = ready();
        let review = review(&s);
        let caption = review.post.as_ref().unwrap().text.clone().unwrap();
        let before = SystemTime::now() - Duration::from_secs(1);
        done(
            &s.app,
            start(
                &s,
                UploadChoices {
                    synthetic: true,
                    ..review.choices()
                },
            ),
        );

        let sent = s.h.tiktok.videos.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].description, caption);
        assert_eq!(*s.h.tiktok.accounts.lock().unwrap(), [OPEN_ID]);
        assert_eq!(*s.h.tiktok.files.lock().unwrap(), [tiktok_file()]);
        assert!(
            s.h.tiktok
                .tokens
                .lock()
                .unwrap()
                .iter()
                .all(|t| t == ACCESS)
        );

        let publication = draft(&s);
        assert_eq!(
            publication.upload().unwrap().status,
            UploadStatus::DraftSent
        );
        assert_eq!(publication.link, None, "no post until the creator posts it");
        // Read before the job ended, it is still on its way, and did not fail.
        let before_the_end = Upload {
            status: UploadStatus::Uploading,
            ..publication.upload().unwrap().clone()
        };
        let job = (s.app.jobs().into_iter())
            .find(|job| job.id() == before_the_end.job)
            .unwrap();
        assert_eq!(job.state(), JobState::Done);
        assert!(upload_state(&before_the_end, Some(&job)).is_active());
        assert!(publication.posted_at >= before);
        assert_eq!(state(&s), UploadState::DraftSent);
        assert!(!state(&s).is_active());
        assert_eq!(
            s.app.draft_note(&publication),
            Some(DraftNote {
                caption,
                synthetic: true,
            })
        );
        assert!(
            s.h.uploader.videos.lock().unwrap().is_empty(),
            "not YouTube"
        );
        assert!(s.h.reels.videos.lock().unwrap().is_empty(), "not Instagram");
    }

    #[test]
    fn the_posted_draft_links_without_an_export() {
        let s = ready();
        done(&s.app, start(&s, review(&s).choices()));
        let render = draft(&s).render;
        assert!(
            s.app.exports.exports(s.project.id).unwrap().is_empty(),
            "never exported"
        );

        let link = "https://www.tiktok.com/@arquivosdoespaco/video/7301234567890123456";
        let linked = s
            .app
            .mark_posted(s.project.id, Network::TikTok, link, false)
            .unwrap();
        assert_eq!(linked.kind, PublicationKind::Manual);
        assert_eq!(linked.render, render, "the draft's render");
        assert_eq!(linked.link.as_ref().unwrap().url(), link);
        assert_eq!(s.app.draft_note(&linked), None);
        // The metrics sync the link queues may have checked it meanwhile.
        let read = draft(&s);
        assert_eq!(
            (read.id, read.kind, read.render, read.link),
            (linked.id, linked.kind, linked.render, linked.link)
        );
    }

    #[test]
    fn a_sixth_draft_in_a_day_is_refused_at_the_review() {
        let s = ready();
        let first = SystemTime::now();
        for sent in 0..TIKTOK_PENDING_DRAFTS {
            let review = review(&s);
            assert_eq!(review.drafts_free_at, None, "after {sent}");
            let choices = UploadChoices {
                replace: sent > 0,
                ..review.choices()
            };
            done(&s.app, s.app.start_upload(&review, choices).unwrap());
        }
        assert_eq!(s.h.tiktok.files.lock().unwrap().len(), 5);

        let full = review(&s);
        assert_eq!(full.block(), Some(UploadBlock::DraftLimit));
        let free_at = full.drafts_free_at.unwrap();
        assert!(free_at >= first + TIKTOK_DRAFT_WINDOW - Duration::from_secs(1));
        assert!(free_at <= SystemTime::now() + TIKTOK_DRAFT_WINDOW);
        assert!(matches!(
            s.app.start_upload(
                &full,
                UploadChoices {
                    replace: true,
                    ..full.choices()
                }
            ),
            Err(UploadReviewError::Blocked(UploadBlock::DraftLimit))
        ));
        assert!(
            s.app
                .draft_limit_text(free_at)
                .starts_with("TikTok takes at most 5 drafts from apps in 24 hours")
        );
        assert_eq!(s.h.tiktok.files.lock().unwrap().len(), 5, "no sixth");
    }

    #[test]
    fn tiktok_refusing_more_drafts_holds_the_upload_until_it_reads_again() {
        let s = ready();
        s.h.tiktok
            .will(Attempt::FailAfter(0, UploadErrorKind::UploadLimit));
        let before = SystemTime::now();
        let job = start(&s, review(&s).choices());
        wait_until("held", || {
            matches!(state(&s), UploadState::OverLimit { .. })
        });

        let UploadState::OverLimit { until, frees, .. } = state(&s) else {
            unreachable!()
        };
        // No draft of Bardo's in the window: other apps filled it.
        assert!(!frees);
        let hour = Duration::from_secs(3600);
        assert!(until >= before + hour - Duration::from_secs(1));
        assert!(until <= SystemTime::now() + hour + Duration::from_secs(1));
        let queued = s.app.jobs().into_iter().find(|j| j.id() == job).unwrap();
        assert_eq!(queued.state(), JobState::Queued);
        assert_eq!(queued.attempts(), 0, "waiting is not a failed attempt");
        assert!(
            s.app
                .upload_over_limit_text(Network::TikTok, until, frees, None, None)
                .starts_with("TikTok refused more drafts for now")
        );

        s.app.cancel_job(job).unwrap();
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);
        assert_eq!(state(&s), UploadState::DraftSent);
    }

    #[test]
    fn each_init_counts_as_a_draft_to_the_creator_from_any_account() {
        let s = ready();
        let now = SystemTime::now();
        let millis = |ago: u64| to_millis(now - Duration::from_secs(ago));
        let job = |creator: &str, sessions: &[u64], active: bool| {
            let payload = serde_json::json!({
                "project": "p", "publication": "q", "account": "any", "network": "tiktok",
                "render": "r", "file": "f", "size": 1, "title": "", "description": "",
                "tags": [], "visibility": "private", "made_for_kids": false,
                "synthetic": false, "destination": creator,
            });
            let mut job = Job::new(s.app.profile().id, JobKind::Upload, payload.to_string());
            job.start(now).unwrap();
            let checkpoint = UploadCheckpoint {
                sessions: sessions.to_vec(),
                ..UploadCheckpoint::default()
            };
            job.record_progress(Progress::of(0, 1), Some(to_json(&checkpoint)))
                .unwrap();
            if !active {
                job.complete().unwrap();
            }
            job
        };
        let jobs = vec![
            // Started over once: two inits, two drafts TikTok may hold.
            job(OPEN_ID, &[millis(7_200), millis(3_000)], false),
            // Waiting to start: counts from now.
            job(OPEN_ID, &[], true),
            // Another creator's, and one past the window, do not count.
            job("-000AnotherCreator", &[millis(60)], false),
            job(OPEN_ID, &[], false),
        ];
        let (sent, waiting) = drafts_of(&creator_jobs(jobs, Network::TikTok, OPEN_ID));
        assert_eq!((sent.len(), waiting), (2, 1));
        assert_eq!(next_draft(&sent, waiting, now), DraftRoom::Room { left: 2 });
        assert!(creator_jobs(Vec::new(), Network::TikTok, "").is_empty());
    }

    #[test]
    fn a_tiktok_upload_short_of_the_inbox_links_its_post_once_confirmed() {
        let s = ready();
        s.h.tiktok.answer(Ok(VideoState::Failed("internal".into())));
        wait_done(&s.app, start(&s, review(&s).choices()));
        assert!(matches!(state(&s), UploadState::Failed { .. }));

        let link = "https://www.tiktok.com/@arquivosdoespaco/video/7301234567890123456";
        assert!(matches!(
            s.app
                .mark_posted(s.project.id, Network::TikTok, link, false),
            Err(crate::PublicationError::ReplacesUpload)
        ));
        let linked = s
            .app
            .mark_posted(s.project.id, Network::TikTok, link, true)
            .unwrap();
        assert_eq!(linked.kind, PublicationKind::Manual);
    }

    #[test]
    fn a_draft_resumes_from_the_bytes_tiktok_confirmed() {
        let s = ready();
        s.h.tiktok
            .will(Attempt::FailAfter(2, UploadErrorKind::NetworkDown));
        let job = wait_done(&s.app, start(&s, review(&s).choices()));
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(job.attempts(), 2, "retried by the queue");
        assert_eq!(*s.h.tiktok.resumed.lock().unwrap(), [0, 8]);
        let starts = s.h.tiktok.chunk_starts();
        assert_eq!(starts[..3], [0, 4, 8]);
        assert!(
            starts.windows(2).all(|pair| pair[0] < pair[1]),
            "none twice"
        );
        assert_eq!(*s.h.tiktok.files.lock().unwrap(), [tiktok_file()]);
        assert_eq!(state(&s), UploadState::DraftSent);
    }
}

/// X posts (#147): the review's text, label and price, the post Bardo
/// makes once X processed the video, and what it costs.
#[cfg(test)]
mod x_tests {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        ConnectedIdentity, ConnectionSecrets, ConnectionStatus, CostRepository, Money,
        NetworkConnection, NetworkConnectionRepository, PostLink, TokenGrant, TokenSet,
    };

    use super::*;
    use crate::export::tests::{Setup, rendered_with};
    use crate::scenes::tests::{done, wait_done};

    const USER_ID: &str = "1840000000000000001";
    const ACCESS: &str = "x-access-token";
    const TEXT: &str = "Nobody found the probe. #space";

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(std::time::Instant::now() < deadline, "never {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn x_account(s: &Setup) -> NetworkAccount {
        NetworkAccountRepository::list(&*s.h.db, s.project.channel.unwrap())
            .unwrap()
            .into_iter()
            .find(|account| account.network == Network::X)
            .unwrap()
    }

    fn connect(s: &Setup) {
        let account = x_account(s);
        let now = SystemTime::now();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(ACCESS),
                refresh_token: Some(SecretText::new("x-refresh-token")),
                expires_in: Duration::from_secs(2 * 60 * 60),
                scopes: Vec::new(),
            },
            now,
        );
        s.h.connection_secrets
            .set_tokens(s.app.profile().id, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*s.h.db,
            &NetworkConnection {
                account: account.id,
                owner: s.app.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: USER_ID.into(),
                    name: "@arquivosdoespaco".into(),
                },
                scopes: Vec::new(),
                expires_at: tokens.expires_at(),
                connected_at: now,
                refreshed_at: None,
            },
        )
        .unwrap();
    }

    fn generate(s: &Setup, x_text: &str) {
        let answer = serde_json::json!({ "posts": [
            {
                "network": "youtube",
                "title": "The probe nobody found",
                "description": "In 1969 a probe went silent.",
                "tags": ["space history", "nasa"]
            },
            {
                "network": "tiktok",
                "title": "",
                "description": "The probe nobody found.",
                "tags": ["#space", "nasa"]
            },
            {
                "network": "x",
                "title": "",
                "description": x_text,
                "tags": []
            }
        ]});
        s.h.text.answers.lock().unwrap().push(answer.to_string());
        done(
            &s.app,
            s.app
                .generate_metadata(s.project.id, crate::BudgetConsent::Ask)
                .unwrap(),
        );
    }

    /// The project rendered with metadata and its X account connected.
    fn ready(x_text: &str) -> Setup {
        let s = rendered_with(&[Network::X]);
        generate(&s, x_text);
        connect(&s);
        s
    }

    fn review(s: &Setup) -> UploadReview {
        s.app.upload_review(s.project.id, Network::X).unwrap()
    }

    fn upload(s: &Setup) -> Publication {
        s.app
            .publications
            .publications(s.project.id)
            .unwrap()
            .into_iter()
            .find(|publication| publication.network() == Network::X)
            .unwrap()
    }

    fn posts_recorded(s: &Setup) -> Vec<bardo_domain::CostRecord> {
        CostRepository::recent_costs(&*s.h.db, s.app.profile().id, CostPurpose::Post, 10).unwrap()
    }

    #[test]
    fn a_reviewed_post_goes_once_processed_with_its_text_and_ai_label_and_is_billed() {
        let s = ready(TEXT);
        let review = review(&s);
        assert!(review.is_post());
        assert!(!review.is_reel() && !review.is_draft());
        assert_eq!(review.block(), None);
        assert_eq!(review.post.as_ref().unwrap().title, None);
        let cost = review.cost.as_ref().expect("X bills the post");
        assert_eq!(cost.total(), Money::from_micros(15_000));

        let job = s
            .app
            .start_upload(
                &review,
                UploadChoices {
                    synthetic: true,
                    ..review.choices()
                },
            )
            .unwrap();
        done(&s.app, job);

        let posted = s.h.x.posted.lock().unwrap().clone();
        assert_eq!(posted.len(), 1);
        assert_eq!(
            Some(&posted[0].description),
            review.post.as_ref().unwrap().text.as_ref()
        );
        assert!(posted[0].synthetic, "X's label goes with the post");
        assert_eq!(s.h.x.published.lock().unwrap()[0].0, USER_ID);
        let publication = upload(&s);
        assert_eq!(
            s.app.upload_state(&publication),
            Some(UploadState::Published)
        );
        assert_eq!(
            publication.link.unwrap().url(),
            "https://x.com/i/status/1880028106020515999"
        );
        let recorded = posts_recorded(&s);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].provider, Provider::X);
        assert_eq!(recorded[0].model, "post");
        assert_eq!(recorded[0].usage, Metered::posts(1));
        assert_eq!(recorded[0].cost.amount(), Money::from_micros(15_000));
        assert_eq!(recorded[0].project, Some(s.project.id));
    }

    #[test]
    fn a_post_with_a_link_is_priced_and_recorded_as_one() {
        let s = ready("The full story: https://example.com/probe");
        let review = review(&s);
        assert_eq!(
            review.cost.as_ref().unwrap().total(),
            Money::from_micros(200_000)
        );
        let job = s.app.start_upload(&review, review.choices()).unwrap();
        done(&s.app, job);
        assert_eq!(posts_recorded(&s)[0].model, "post-with-link");
    }

    #[test]
    fn a_post_that_reaches_the_x_budget_waits_for_the_users_word() {
        let s = ready(TEXT);
        s.app.set_budget(Provider::X, "0.01").unwrap();
        let review = review(&s);
        let Err(UploadReviewError::OverBudget(estimate)) =
            s.app.start_upload(&review, review.choices())
        else {
            panic!("the post reaches the budget");
        };
        assert_eq!(estimate.over_budget().count(), 1);
        assert!(
            s.app
                .publications
                .publications(s.project.id)
                .unwrap()
                .is_empty()
        );

        let job = s
            .app
            .start_upload(
                &review,
                UploadChoices {
                    budget: BudgetConsent::Confirmed,
                    ..review.choices()
                },
            )
            .unwrap();
        done(&s.app, job);
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    #[test]
    fn an_app_out_of_credits_fails_the_post_with_what_to_do_and_costs_nothing() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::QuotaExceeded));
        let review = review(&s);
        let job = s.app.start_upload(&review, review.choices()).unwrap();
        wait_done(&s.app, job);
        let Some(UploadState::Failed { failure, .. }) = s.app.upload_state(&upload(&s)) else {
            panic!("the post failed");
        };
        assert_eq!(failure, UploadFailure::QuotaExceeded);
        assert!(
            s.app
                .upload_failure_text(&failure, Network::X)
                .contains("credits")
        );
        assert!(posts_recorded(&s).is_empty());
    }

    /// The post X shows for the upload, as a look for it answers.
    fn live_post() -> NetworkPost {
        NetworkPost {
            id: "1880028106020515777".into(),
            link: PostLink::parse(Network::X, "https://x.com/i/status/1880028106020515777").ok(),
            issue: None,
        }
    }

    fn posts_asked(s: &Setup) -> usize {
        s.h.x.published.lock().unwrap().len()
    }

    fn looks(s: &Setup) -> usize {
        s.h.x.looked.lock().unwrap().len()
    }

    fn start(s: &Setup) -> JobId {
        let review = review(s);
        s.app.start_upload(&review, review.choices()).unwrap()
    }

    #[test]
    fn a_post_whose_answer_is_lost_finishes_with_the_post_x_shows() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::AnswerLost));
        s.h.x.find_answer(Ok(Some(live_post())));
        let before = SystemTime::now();
        let job = done(&s.app, start(&s));

        assert_eq!(job.attempts(), 1);
        assert_eq!(posts_asked(&s), 1, "asked once");
        let looked = s.h.x.looked.lock().unwrap().clone();
        assert_eq!(looked.len(), 1);
        assert_eq!(looked[0].0, USER_ID);
        assert_eq!(looked[0].1, s.h.x.published.lock().unwrap()[0].1);
        let since = looked[0].2;
        assert!(since + Duration::from_secs(1) >= before && since <= SystemTime::now());
        let publication = upload(&s);
        assert_eq!(
            s.app.upload_state(&publication),
            Some(UploadState::Published)
        );
        assert_eq!(
            publication.link.unwrap().url(),
            "https://x.com/i/status/1880028106020515777"
        );
        let recorded = posts_recorded(&s);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].job, Some(job.id()));
    }

    /// A post whose answer never came and that X does not show: the job
    /// failed once, with the post's price in Costs.
    fn lost_post() -> (Setup, JobId) {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::AnswerLost));
        let job = wait_done(&s.app, start(&s));
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!(job.attempts(), 1, "not sent again by the queue");
        assert_eq!(posts_asked(&s), 1);
        assert_eq!(looks(&s), 1, "looked for once");
        let id = job.id();
        (s, id)
    }

    #[test]
    fn a_post_whose_answer_is_lost_and_does_not_show_fails_once_and_is_in_costs() {
        let (s, job) = lost_post();
        let Some(UploadState::Failed { failure, .. }) = s.app.upload_state(&upload(&s)) else {
            panic!("the post failed");
        };
        assert_eq!(failure, UploadFailure::Job(JobFailureKind::AnswerLost));
        let text = s.app.upload_failure_text(&failure, Network::X);
        assert!(text.contains("may be live"), "{text}");
        let recorded = posts_recorded(&s);
        assert_eq!(recorded.len(), 1, "what X may have billed");
        assert_eq!(recorded[0].provider, Provider::X);
        assert_eq!(recorded[0].model, "post");
        assert_eq!(recorded[0].cost.amount(), Money::from_micros(15_000));
        assert_eq!(recorded[0].job, Some(job));
        assert_eq!(recorded[0].project, Some(s.project.id));
    }

    #[test]
    fn a_retry_after_a_lost_answer_takes_the_post_x_shows_by_then() {
        let (s, job) = lost_post();
        s.h.x.find_answer(Ok(Some(live_post())));
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);

        assert_eq!(posts_asked(&s), 1, "not posted twice");
        let publication = upload(&s);
        assert_eq!(
            s.app.upload_state(&publication),
            Some(UploadState::Published)
        );
        assert_eq!(
            publication.link.unwrap().url(),
            "https://x.com/i/status/1880028106020515777"
        );
        assert_eq!(posts_recorded(&s).len(), 1, "in Costs already");
        // Both looks go from when the first request went, and the post is
        // dated then, not at the retry.
        let looked = s.h.x.looked.lock().unwrap().clone();
        assert_eq!(looked.len(), 2);
        assert_eq!(looked[0].2, looked[1].2);
        assert_eq!(upload(&s).posted_at, looked[0].2);
    }

    #[test]
    fn a_retry_looks_for_the_post_before_it_asks_where_the_upload_stands() {
        // X no longer has the media a day later, whether the post was
        // made with it or not: the upload must not start over on that.
        let (s, job) = lost_post();
        s.h.x.find_answer(Ok(Some(live_post())));
        s.h.x.answer(Ok(VideoState::Expired));
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);

        assert_eq!(posts_asked(&s), 1, "not posted twice");
        assert_eq!(s.h.x.files.lock().unwrap().len(), 1, "not sent again");
        assert_eq!(
            s.app.upload_state(&upload(&s)),
            Some(UploadState::Published)
        );
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    #[test]
    fn a_duplicate_refusal_after_a_request_x_failed_on_says_the_post_may_be_live() {
        // X made the post despite its 502, its list did not show it yet
        // when the queue tried again, and it refuses the same text.
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::NetworkDown));
        s.h.x.publish_answer(Err(UploadErrorKind::Duplicate));
        let job = wait_done(&s.app, start(&s));
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!((looks(&s), posts_asked(&s)), (2, 2));
        let Some(UploadState::Failed { failure, .. }) = s.app.upload_state(&upload(&s)) else {
            panic!("the post failed");
        };
        assert_eq!(failure, UploadFailure::Job(JobFailureKind::AnswerLost));
        assert_eq!(posts_recorded(&s).len(), 1, "the post X made");

        // Retried once X lists it: taken, and not recorded again.
        s.h.x.find_answer(Ok(Some(live_post())));
        s.app.resume_upload(job.id()).unwrap();
        done(&s.app, job.id());
        assert_eq!(posts_asked(&s), 2);
        assert_eq!(posts_recorded(&s).len(), 1);

        // The list shows it right after the refusal: the upload ends posted.
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::NetworkDown));
        s.h.x.publish_answer(Err(UploadErrorKind::Duplicate));
        s.h.x.find_answer(Ok(None));
        s.h.x.find_answer(Ok(Some(live_post())));
        done(&s.app, start(&s));
        assert_eq!(
            s.app.upload_state(&upload(&s)),
            Some(UploadState::Published)
        );
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    #[test]
    fn a_duplicate_refusal_of_a_first_request_is_only_a_refusal() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::Duplicate));
        let job = wait_done(&s.app, start(&s));
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::UnexpectedAnswer
        );
        assert!(matches!(
            upload(&s).upload().unwrap().status,
            UploadStatus::Failed(UploadFailure::Refused(_))
        ));
        assert_eq!((looks(&s), posts_asked(&s)), (0, 1));
        assert!(posts_recorded(&s).is_empty());
    }

    #[test]
    fn a_job_stopped_while_it_checks_the_upload_does_not_post() {
        let s = ready(TEXT);
        s.h.x.stall_state.store(true, Ordering::SeqCst);
        let job = start(&s);
        wait_until("checking", || s.h.x.state_stalled.load(Ordering::SeqCst));
        s.app.cancel_job(job).unwrap();
        s.h.x.stall_state.store(false, Ordering::SeqCst);
        wait_until("the run ended", || !s.app.jobs.runs_here(job));
        assert_eq!(posts_asked(&s), 0, "no post starts once told to stop");
        assert!(posts_recorded(&s).is_empty());
    }

    #[test]
    fn a_retry_after_a_lost_answer_posts_again_when_x_still_shows_none() {
        let (s, job) = lost_post();
        s.app.resume_upload(job).unwrap();
        done(&s.app, job);

        assert_eq!(looks(&s), 2, "looked for before it went again");
        assert_eq!(posts_asked(&s), 2);
        assert_eq!(
            s.app.upload_state(&upload(&s)),
            Some(UploadState::Published)
        );
        assert_eq!(posts_recorded(&s).len(), 2, "every request X may bill");
    }

    #[test]
    fn a_post_x_failed_on_is_looked_for_before_the_queue_sends_it_again() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::NetworkDown));
        s.h.x.find_answer(Ok(Some(live_post())));
        let job = done(&s.app, start(&s));
        assert_eq!(job.attempts(), 2, "retried by the queue");
        assert_eq!(posts_asked(&s), 1, "X made it despite its answer");
        assert_eq!(looks(&s), 1);
        assert_eq!(
            upload(&s).link.unwrap().url(),
            "https://x.com/i/status/1880028106020515777"
        );
        assert_eq!(posts_recorded(&s).len(), 1);

        // Not there: the post goes again.
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::NetworkDown));
        let job = done(&s.app, start(&s));
        assert_eq!(job.attempts(), 2);
        assert_eq!((looks(&s), posts_asked(&s)), (1, 2));
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    #[test]
    fn nothing_goes_again_while_x_cannot_say_whether_the_post_is_there() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::NetworkDown));
        s.h.x.find_answer(Err(UploadErrorKind::NetworkDown));
        let job = wait_done(&s.app, start(&s));
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::ProviderUnavailable
        );
        assert_eq!(posts_asked(&s), 1);
        assert!(posts_recorded(&s).is_empty());

        // Retried once X answers: it looks first, then posts.
        s.app.resume_upload(job.id()).unwrap();
        done(&s.app, job.id());
        assert_eq!((looks(&s), posts_asked(&s)), (2, 2));
    }

    #[test]
    fn a_post_that_never_left_or_that_x_refused_is_not_looked_for() {
        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::Unreachable));
        let job = done(&s.app, start(&s));
        assert_eq!(job.attempts(), 2, "retried by the queue");
        assert_eq!((looks(&s), posts_asked(&s)), (0, 2));
        assert_eq!(posts_recorded(&s).len(), 1);

        let s = ready(TEXT);
        s.h.x.publish_answer(Err(UploadErrorKind::Invalid));
        let job = wait_done(&s.app, start(&s));
        assert_eq!(job.state(), JobState::Failed);
        s.app.resume_upload(job.id()).unwrap();
        done(&s.app, job.id());
        assert_eq!((looks(&s), posts_asked(&s)), (0, 2));
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    #[test]
    fn a_post_bardo_closed_on_is_looked_for_when_it_opens_again() {
        let s = ready(TEXT);
        s.h.x.stall_publish.store(true, Ordering::SeqCst);
        let job = start(&s);
        wait_until("posting", || s.h.x.stalled.load(Ordering::SeqCst));
        s.h.x.find_answer(Ok(Some(live_post())));
        let s = s.restart();
        done(&s.app, job);
        s.h.x.stall_publish.store(false, Ordering::SeqCst);

        assert_eq!(posts_asked(&s), 1, "not posted twice");
        assert_eq!(looks(&s), 1);
        assert_eq!(
            upload(&s).link.unwrap().url(),
            "https://x.com/i/status/1880028106020515777"
        );
        assert_eq!(posts_recorded(&s).len(), 1);
    }

    /// A post due now that Bardo closed on while X answered, opened again
    /// long after its time.
    fn due_post_cut_short() -> (Setup, JobId) {
        const MINUTE: Duration = Duration::from_secs(60);
        let s = ready(TEXT);
        s.h.x.stall_publish.store(true, Ordering::SeqCst);
        let mut delay = Duration::from_millis(300);
        let job = loop {
            let review = review(&s);
            let choices = UploadChoices {
                publish_at: Some(crate::publications::whole_millis(SystemTime::now() + delay)),
                ..review.choices()
            };
            match s.app.start_upload(&review, choices) {
                Ok(job) => break job,
                Err(UploadReviewError::Schedule(ScheduleProblem::Past)) if delay < MINUTE => {
                    delay *= 2;
                }
                Err(error) => panic!("not scheduled: {error:?}"),
            }
        };
        wait_until("posting", || s.h.x.stalled.load(Ordering::SeqCst));
        let mut publication = upload(&s);
        let due = publication.upload_mut().unwrap();
        due.publish_at = Some(crate::publications::whole_millis(
            SystemTime::now() - 30 * MINUTE,
        ));
        due.claimed_at = Some(crate::publications::whole_millis(
            SystemTime::now() - 29 * MINUTE,
        ));
        s.app.publications.save_publication(&publication).unwrap();
        (s, job)
    }

    #[test]
    fn a_due_post_cut_short_long_before_bardo_opens_again_takes_what_x_shows() {
        let (s, job) = due_post_cut_short();
        s.h.x.find_answer(Ok(Some(live_post())));
        let s = s.restart();
        done(&s.app, job);
        s.h.x.stall_publish.store(false, Ordering::SeqCst);
        assert_eq!(posts_asked(&s), 1, "not posted twice");
        assert_eq!(
            s.app.upload_state(&upload(&s)),
            Some(UploadState::Published)
        );
        assert_eq!(posts_recorded(&s).len(), 1);
        assert!(s.app.missed_posts().unwrap().is_empty());
    }

    #[test]
    fn a_due_post_cut_short_is_not_missed_while_x_cannot_say() {
        let (s, job) = due_post_cut_short();
        s.h.x.find_answer(Err(UploadErrorKind::NetworkDown));
        s.h.x.find_answer(Err(UploadErrorKind::NetworkDown));
        let s = s.restart();
        let ended = wait_done(&s.app, job);
        s.h.x.stall_publish.store(false, Ordering::SeqCst);
        assert_eq!(
            ended.failure().unwrap().kind,
            JobFailureKind::ProviderUnavailable
        );
        assert_eq!(posts_asked(&s), 1);
        assert!(s.app.missed_posts().unwrap().is_empty());
    }

    #[test]
    fn a_due_post_cut_short_that_x_does_not_show_waits_for_the_user() {
        let (s, job) = due_post_cut_short();
        let s = s.restart();
        let ended = wait_done(&s.app, job);
        s.h.x.stall_publish.store(false, Ordering::SeqCst);
        assert_eq!(ended.failure().unwrap().kind, JobFailureKind::Missed);
        assert_eq!((looks(&s), posts_asked(&s)), (1, 1));
        assert_eq!(s.app.missed_posts().unwrap().len(), 1);
        assert!(posts_recorded(&s).is_empty());
    }

    #[test]
    fn a_scheduled_post_waits_for_its_time_in_bardo() {
        let s = ready(TEXT);
        let review = review(&s);
        let due = SystemTime::now() + Duration::from_secs(3 * 24 * 60 * 60);
        s.app
            .start_upload(
                &review,
                UploadChoices {
                    publish_at: Some(due),
                    ..review.choices()
                },
            )
            .unwrap();
        let publication = upload(&s);
        assert!(publication.due().is_some());
        assert!(matches!(
            s.app.upload_state(&publication),
            Some(UploadState::Due(_))
        ));
        assert!(s.h.x.files.lock().unwrap().is_empty(), "nothing goes yet");
    }
}
