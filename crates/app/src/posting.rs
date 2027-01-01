//! Posting a batch (#712, docs/spec/highlights.md): the finished videos of a
//! source, laid out on a calendar and reviewed once.
//!
//! 1. [`Bardo::posting_offer`] says what there is to post: the videos made
//!    from the source that are done, and for each the accounts it has not
//!    gone to.
//! 2. [`PostingDraft`] is what the user is laying out: accounts, times,
//!    first day, order, and what they changed by hand. It is not kept: a
//!    batch nobody confirmed never happened.
//! 3. [`Bardo::posting_checks`] reads what the review needs and takes time
//!    (the files' specs, Instagram's limit) off the UI thread.
//! 4. [`Bardo::review_posts`] reads the upload review of each post, the same
//!    one the Publish stage shows, and [`Bardo::posting_review`] fits them
//!    all in each network's limits. What is blocked is left out and named.
//! 5. [`Bardo::start_post`] starts one post of the confirmed review with
//!    [`Bardo::start_upload`], which reads everything again. One that is
//!    refused leaves the others alone.
//!
//! From there each post is an ordinary upload: YouTube holds a scheduled
//! video until its time, Bardo or the background agent makes a Reel or an X
//! post at its own, and a TikTok draft goes when the inbox has room.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    CalendarProblem, DateOrder, Job, JobId, Network, NetworkAccount, NetworkAccountId,
    POSTING_LEAD, PostingOrder, Publication, PublishingLimit, RenderId, RepositoryError,
    ScheduleProblem, SourceVideoId, TIKTOK_PENDING_DRAFTS, UploadFailure, UploadStatus,
    VideoProjectId, VideoUploader, YOUTUBE_UPLOADS_A_DAY, Zone, default_first_day,
    default_posting_hours, draft_slots, posting_slots, within_limit, youtube_starts,
    youtube_uploads_today,
};

use crate::connections::Connections;
use crate::costs::CapReached;
use crate::export::{ExportError, ExportView};
use crate::uploads::{
    SpecCheck, SpecProblem, access_token, asked_for_post, may_be_there, post_call, upload_state_in,
};
use crate::{
    Bardo, BudgetConsent, ConnectionState, HighlightError, MadeState, SpendEstimate, Text,
    UploadBlock, UploadChoices, UploadReview, UploadReviewError, UploadState,
};

/// An account of the channel a batch can post to.
#[derive(Debug, Clone, PartialEq)]
pub struct PostingAccount {
    pub network: Network,
    pub handle: String,
    /// What keeps every post of it from going, seen before any is reviewed.
    pub block: Option<PostBlock>,
}

/// A finished video of the source with an account it has not gone to.
#[derive(Debug, Clone, PartialEq)]
pub struct PostingVideo {
    pub project: VideoProjectId,
    pub title: String,
    pub score: Option<u8>,
    /// Where its highlight starts in the source.
    pub start: Duration,
    /// Nobody watched it to the end.
    pub to_watch: bool,
    /// The accounts it can go to.
    pub open: Vec<Network>,
}

/// What of a source there is to post.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PostingOffer {
    pub accounts: Vec<PostingAccount>,
    pub videos: Vec<PostingVideo>,
    /// Videos still being made, stopped, or with no file.
    pub not_ready: usize,
    /// Finished ones that went, or are on their way, to every account.
    pub posted: usize,
}

/// What the user lays out: every change they make, over what the calendar
/// gives.
#[derive(Debug, Clone, PartialEq)]
pub struct PostingDraft {
    pub offer: PostingOffer,
    accounts: BTreeSet<Network>,
    /// As typed, one for each post of a day.
    pub times: Vec<String>,
    pub first_day: String,
    pub order: PostingOrder,
    /// The times set by hand.
    set: HashMap<VideoProjectId, SystemTime>,
    /// The accounts ticked or unticked on one highlight.
    ticked: HashMap<(VideoProjectId, Network), bool>,
    removed: Vec<VideoProjectId>,
}

/// A highlight of the draft, with where and when it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedHighlight {
    pub project: VideoProjectId,
    pub title: String,
    pub score: Option<u8>,
    pub to_watch: bool,
    pub at: SystemTime,
    /// Whether the user set `at` by hand.
    pub by_hand: bool,
    pub networks: Vec<Network>,
}

impl PlannedHighlight {
    /// Whether one of its accounts posts at a time: a TikTok draft has none.
    pub fn is_timed(&self) -> bool {
        self.networks
            .iter()
            .any(|network| !network.uploads_drafts())
    }
}

/// One highlight on one account.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedPost {
    pub project: VideoProjectId,
    pub title: String,
    pub network: Network,
    /// When it is public; `None` for a draft, which its creator posts.
    pub at: Option<SystemTime>,
    pub to_watch: bool,
}

impl PostingDraft {
    fn new(offer: PostingOffer, first_day: String, times: Vec<String>) -> Self {
        Self {
            accounts: offer
                .accounts
                .iter()
                .filter(|account| account.block.is_none())
                .map(|account| account.network)
                .collect(),
            offer,
            times,
            first_day,
            order: PostingOrder::default(),
            set: HashMap::new(),
            ticked: HashMap::new(),
            removed: Vec::new(),
        }
    }

    pub fn posts_to(&self, network: Network) -> bool {
        self.accounts.contains(&network)
    }

    /// Ticks an account for every highlight, or unticks it. What was changed
    /// on one of them for it is forgotten.
    pub fn set_account(&mut self, network: Network, on: bool) {
        if on {
            self.accounts.insert(network);
        } else {
            self.accounts.remove(&network);
        }
        self.ticked.retain(|(_, of), _| *of != network);
    }

    /// Whether any account ticked posts at a time.
    pub fn is_timed(&self) -> bool {
        self.accounts
            .iter()
            .chain(
                self.ticked
                    .iter()
                    .filter(|(_, on)| **on)
                    .map(|((_, network), _)| network),
            )
            .any(|network| !network.uploads_drafts())
    }

    pub fn tick(&mut self, project: VideoProjectId, network: Network, on: bool) {
        self.ticked.insert((project, network), on);
    }

    /// Sets when one highlight goes.
    pub fn set_time(&mut self, project: VideoProjectId, at: SystemTime) {
        self.set.insert(project, at);
    }

    /// Gives a highlight back its time of the calendar.
    pub fn clear_time(&mut self, project: VideoProjectId) {
        self.set.remove(&project);
    }

    /// What there is to post, read again while the draft is open. What the
    /// user changed stays, and a new video joins the calendar.
    pub fn refresh(&mut self, offer: PostingOffer) {
        for account in &offer.accounts {
            let was = self
                .offer
                .accounts
                .iter()
                .any(|old| old.network == account.network && old.block.is_none());
            if !was && account.block.is_none() {
                self.accounts.insert(account.network);
            }
            if account.block.is_some() {
                self.accounts.remove(&account.network);
            }
        }
        self.offer = offer;
    }

    /// Takes a highlight out. The later ones that follow the calendar move
    /// up; those set by hand stay.
    pub fn remove(&mut self, project: VideoProjectId) {
        self.set.remove(&project);
        self.removed.push(project);
    }

    pub fn removed(&self) -> usize {
        self.removed.len()
    }

    pub fn restore(&mut self) {
        self.removed.clear();
    }

    /// The highlights in the order they go, those of one moment in the
    /// order of the calendar. A draft-only highlight keeps its place in it.
    pub fn highlights(
        &self,
        dates: DateOrder,
        zone: &Zone,
        now: SystemTime,
    ) -> Result<Vec<PlannedHighlight>, CalendarProblem> {
        let mut videos: Vec<&PostingVideo> = self
            .offer
            .videos
            .iter()
            .filter(|video| !self.removed.contains(&video.project))
            .collect();
        match self.order {
            PostingOrder::BestFirst => {
                videos.sort_by_key(|video| (std::cmp::Reverse(video.score), video.start));
            }
            PostingOrder::Source => videos.sort_by_key(|video| video.start),
        }
        let slots = if self.is_timed() {
            posting_slots(
                &self.first_day,
                &self.times,
                dates,
                zone,
                now,
                now + POSTING_LEAD,
                videos.len(),
            )?
        } else {
            vec![now; videos.len()]
        };
        let mut planned: Vec<PlannedHighlight> = videos
            .into_iter()
            .zip(slots)
            .map(|(video, slot)| {
                let set = self.set.get(&video.project).copied();
                PlannedHighlight {
                    project: video.project,
                    title: video.title.clone(),
                    score: video.score,
                    to_watch: video.to_watch,
                    at: set.unwrap_or(slot),
                    by_hand: set.is_some(),
                    networks: video
                        .open
                        .iter()
                        .copied()
                        .filter(|network| {
                            self.ticked
                                .get(&(video.project, *network))
                                .copied()
                                .unwrap_or_else(|| self.accounts.contains(network))
                        })
                        .collect(),
                }
            })
            .collect();
        planned.sort_by_key(|highlight| highlight.at);
        Ok(planned)
    }
}

/// Every post of `highlights`, in the order they go.
pub fn planned_posts(highlights: &[PlannedHighlight]) -> Vec<PlannedPost> {
    highlights
        .iter()
        .flat_map(|highlight| {
            highlight.networks.iter().map(|network| PlannedPost {
                project: highlight.project,
                title: highlight.title.clone(),
                network: *network,
                at: (!network.uploads_drafts()).then_some(highlight.at),
                to_watch: highlight.to_watch,
            })
        })
        .collect()
}

/// Why a post of a batch is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostBlock {
    /// What the review of a single upload would say.
    Upload(UploadBlock),
    /// It went to this account meanwhile, or waits there: a second post is
    /// asked for on the video itself.
    Posted,
    /// YouTube waits for Bardo's privacy policy (ADR-0012).
    Privacy,
    /// Its time went by.
    Past,
    /// The account publishes as many posts around its time as Instagram
    /// allows.
    PublishingLimit,
    /// YouTube's uploads of the day run out, and the next day's come too
    /// late for its time.
    UploadsADay,
    /// It could not be read.
    Unreadable,
}

impl PostBlock {
    /// Those said by the batch itself.
    pub const OWN: [PostBlock; 6] = [
        PostBlock::Posted,
        PostBlock::Privacy,
        PostBlock::Past,
        PostBlock::PublishingLimit,
        PostBlock::UploadsADay,
        PostBlock::Unreadable,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PostBlock::Upload(block) => block.code(),
            PostBlock::Posted => "posted",
            PostBlock::Privacy => "privacy",
            PostBlock::Past => "past",
            PostBlock::PublishingLimit => "publishing_limit",
            PostBlock::UploadsADay => "uploads_a_day",
            PostBlock::Unreadable => "unreadable",
        }
    }
}

/// A post of the batch as its review shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PostReview {
    pub post: PlannedPost,
    /// `None` when the post could not be read.
    pub review: Option<UploadReview>,
    pub block: Option<PostBlock>,
    /// The synthetic-content disclosure, as the user leaves it.
    pub synthetic: bool,
    /// When the network's limit lets the file go, when that is later than
    /// now.
    pub goes: Option<SystemTime>,
}

/// A post of a video, as its tile among the videos made says it.
#[derive(Debug, Clone, PartialEq)]
pub struct MadePost {
    pub network: Network,
    pub state: Option<UploadState>,
}

/// How the posts of a confirmed batch stand now. One the user cancelled
/// since is in none of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PostingTally {
    pub coming: usize,
    pub sent: usize,
    /// Failed, missed or kept private.
    pub needs_you: usize,
}

impl PostingTally {
    pub fn of<'a>(states: impl IntoIterator<Item = &'a UploadState>) -> Self {
        let mut tally = Self::default();
        for state in states {
            match state {
                UploadState::Published | UploadState::DraftSent => tally.sent += 1,
                UploadState::Failed { .. }
                | UploadState::Missed(_)
                | UploadState::Restricted
                | UploadState::StillProcessing => tally.needs_you += 1,
                UploadState::Stopped => {}
                UploadState::Waiting
                | UploadState::Uploading(_)
                | UploadState::Retrying
                | UploadState::Processing
                | UploadState::OverLimit { .. }
                | UploadState::Scheduled(_)
                | UploadState::Due(_) => tally.coming += 1,
            }
        }
        tally
    }

    /// Whether one of them still moves: its job may end, or be cancelled.
    pub fn moves(&self) -> bool {
        self.coming > 0
    }
}

/// What the user picks for all the posts of a batch at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostingChoices {
    pub made_for_kids: bool,
    pub share_to_feed: bool,
    pub budget: BudgetConsent,
}

impl Default for PostingChoices {
    fn default() -> Self {
        Self {
            made_for_kids: false,
            share_to_feed: true,
            budget: BudgetConsent::Ask,
        }
    }
}

/// Where a batch leaves a network's own limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkLimit {
    /// The uploads a day of the user's Google Cloud project.
    YouTube {
        /// Of today's, before the batch.
        used: u32,
        new: usize,
        total: u32,
        /// Those that go up on a later day.
        later: usize,
    },
    /// The posts the account may publish in the moving window.
    Instagram {
        used: u32,
        new: usize,
        total: u32,
        left_out: usize,
    },
    /// Instagram did not say: each post finds out at its time.
    InstagramUnread { new: usize },
    /// The drafts the inbox takes in 24 hours.
    TikTok {
        now: usize,
        later: usize,
        total: u32,
        /// When the last one goes.
        last: SystemTime,
    },
}

/// The one review of a batch.
#[derive(Debug, Clone, PartialEq)]
pub struct PostingReview {
    /// Those that go, then none of the blocked ones.
    pub posts: Vec<PostReview>,
    pub left_out: Vec<PostReview>,
    /// The titles of the highlights that go and nobody watched.
    pub unwatched: Vec<String>,
    pub limits: Vec<NetworkLimit>,
    /// What the X posts cost together, with those scheduled before.
    pub cost: Option<SpendEstimate>,
    /// The X posts scheduled before that `cost` counts: their money is not
    /// spent yet, so the budget alone would not know of them.
    pub cost_scheduled: usize,
}

impl PostingReview {
    /// Whether the user is asked about the money first.
    pub fn asks(&self) -> bool {
        self.cost.as_ref().is_some_and(SpendEstimate::asks)
    }

    pub fn goes_to(&self, network: Network) -> bool {
        self.posts.iter().any(|post| post.post.network == network)
    }

    /// Whether Bardo itself makes one of the posts at its time.
    pub fn needs_bardo(&self) -> bool {
        self.posts
            .iter()
            .any(|post| post.post.network.schedules_in_app())
    }
}

/// What the review reads that takes time, to run on another thread.
#[derive(Default)]
pub struct PostingChecks {
    specs: Vec<SpecCheck>,
    limits: Vec<LimitRead>,
}

struct LimitRead {
    account: NetworkAccount,
    connections: Connections,
    uploader: Arc<dyn VideoUploader>,
}

/// What [`PostingChecks::run`] read.
#[derive(Default)]
pub struct PostingFound {
    specs: Vec<((RenderId, u64), Vec<SpecProblem>)>,
    limits: HashMap<NetworkAccountId, PublishingLimit>,
}

impl PostingChecks {
    /// Whether there is nothing to read.
    pub(crate) fn is_empty(&self) -> bool {
        self.specs.is_empty() && self.limits.is_empty()
    }

    /// Whether a file's streams are still to read.
    pub(crate) fn reads_files(&self) -> bool {
        !self.specs.is_empty()
    }

    /// These and `more`: an account's limit is read once.
    pub fn join(&mut self, more: PostingChecks) {
        self.specs.extend(more.specs);
        for read in more.limits {
            if !(self.limits.iter()).any(|limit| limit.account.id == read.account.id) {
                self.limits.push(read);
            }
        }
    }

    /// Blocks on ffprobe and on the network. A limit that cannot be read is
    /// left out: the review says so.
    pub fn run(self) -> PostingFound {
        PostingFound {
            specs: self
                .specs
                .iter()
                .map(|check| (check.key(), check.run()))
                .collect(),
            limits: self
                .limits
                .into_iter()
                .filter_map(|read| {
                    let limit = read
                        .connections
                        .identity(&read.account)
                        .map_err(|error| error.to_string())
                        .and_then(|identity| {
                            let token = access_token(&read.connections, &read.account)
                                .map_err(|error| error.detail)?;
                            read.uploader
                                .publishing_limit(&token, &identity.id)
                                .map_err(|error| error.detail)
                        });
                    match limit {
                        Ok(limit) => limit.map(|limit| (read.account.id, limit)),
                        Err(error) => {
                            tracing::warn!("could not read a publishing limit: {error}");
                            None
                        }
                    }
                })
                .collect(),
        }
    }
}

/// Whether a batch may send a video to a network that has `publication` of
/// it already: only when nothing of it can be there. Anything else goes on
/// from the video's Publish stage, which asks the network first.
fn may_go_again(publication: &Publication, jobs: &[Job]) -> bool {
    if publication.is_missed() {
        return false;
    }
    let Some(upload) = publication.upload() else {
        return false;
    };
    let job = jobs.iter().find(|job| job.id() == upload.job);
    if job.is_some_and(|job| job.state().is_active()) {
        return false;
    }
    match &upload.status {
        // The network has the file and will not make a post of it.
        UploadStatus::Failed(UploadFailure::ProcessingFailed(_) | UploadFailure::Rejected(_)) => {
            !job.is_some_and(asked_for_post)
        }
        // Stopped by the user, by the job or before either: the job knows
        // how far it got. Without it, nobody does.
        UploadStatus::Failed(_)
        | UploadStatus::Queued
        | UploadStatus::Uploading
        | UploadStatus::Processing => {
            job.is_some_and(|job| !may_be_there(job, publication.network()))
        }
        _ => false,
    }
}

impl Bardo {
    /// What of `source` there is to post; `None` under *No project*, where
    /// there is no channel and so no account.
    pub fn posting_offer(
        &self,
        source: SourceVideoId,
    ) -> Result<Option<PostingOffer>, HighlightError> {
        let own = self.own_source(source)?;
        let Some(channel) = self.highlight_channel(&own)? else {
            return Ok(None);
        };
        let mut offer = PostingOffer::default();
        for account in self.network_accounts.list(channel.id)? {
            if !self.uploads_to(account.network) {
                continue;
            }
            offer.accounts.push(PostingAccount {
                network: account.network,
                handle: account.details.handle().to_owned(),
                block: self.account_block(&account),
            });
        }
        offer.accounts.sort_by_key(|account| {
            Network::ALL
                .iter()
                .position(|network| *network == account.network)
        });
        let scores: BTreeMap<_, _> = self
            .highlights
            .highlights(source)?
            .into_iter()
            .filter_map(|highlight| {
                let score = highlight.ranking.as_ref()?.score().value();
                Some((highlight.id.to_string(), score))
            })
            .collect();
        let jobs = self.jobs();
        for made in self.made_videos(source)? {
            if !matches!(made.state, MadeState::Made(goal) if goal.renders()) {
                offer.not_ready += 1;
                continue;
            }
            let posted = self.publications.publications(made.project)?;
            let open: Vec<Network> = offer
                .accounts
                .iter()
                .map(|account| account.network)
                .filter(|network| {
                    posted
                        .iter()
                        .filter(|publication| publication.network() == *network)
                        .all(|publication| may_go_again(publication, &jobs))
                })
                .collect();
            if open.is_empty() && !offer.accounts.is_empty() {
                offer.posted += 1;
                continue;
            }
            offer.videos.push(PostingVideo {
                project: made.project,
                title: made.title,
                score: made
                    .highlight
                    .and_then(|highlight| scores.get(&highlight.to_string()).copied()),
                start: made.start,
                to_watch: made.to_watch,
                open,
            });
        }
        Ok(Some(offer))
    }

    /// What keeps every post of `account` from going, seen before any is
    /// reviewed.
    pub(crate) fn account_block(&self, account: &NetworkAccount) -> Option<PostBlock> {
        match self.connection_state(account) {
            Ok(ConnectionState::Connected { .. })
                if account.network == Network::YouTube && !self.privacy_accepted() =>
            {
                Some(PostBlock::Privacy)
            }
            Ok(ConnectionState::Connected { .. }) => None,
            Ok(ConnectionState::ReconnectNeeded { .. }) => {
                Some(PostBlock::Upload(UploadBlock::ReconnectNeeded))
            }
            _ => Some(PostBlock::Upload(UploadBlock::NotConnected)),
        }
    }

    /// Where the posts of each of `videos` are, in the networks' order. One
    /// linked by hand has no state of its own.
    pub fn made_posts(
        &self,
        videos: &[VideoProjectId],
    ) -> Result<HashMap<VideoProjectId, Vec<MadePost>>, RepositoryError> {
        let jobs = self.jobs();
        videos
            .iter()
            .map(|video| {
                let posts = self
                    .publications
                    .publications(*video)?
                    .iter()
                    .map(|publication| MadePost {
                        network: publication.network(),
                        state: upload_state_in(publication, &jobs),
                    })
                    .collect();
                Ok((*video, posts))
            })
            .collect()
    }

    fn may_post_again(&self, publication: &Publication) -> bool {
        may_go_again(publication, &self.jobs())
    }

    /// A draft of `offer`: every connected account, three a day from
    /// tomorrow, the best first.
    pub fn posting_draft(&self, offer: PostingOffer) -> PostingDraft {
        let first_day = default_first_day(bardo_domain::now(), &self.zone, self.date_order());
        PostingDraft::new(offer, first_day, self.posting_times(3))
    }

    /// The times of day a calendar of `a_day` posts starts with, as the
    /// fields take them.
    pub fn posting_times(&self, a_day: usize) -> Vec<String> {
        default_posting_hours(a_day)
            .into_iter()
            .map(|hour| {
                self.catalog.time(&bardo_domain::LocalTime {
                    hour,
                    ..bardo_domain::local_time(SystemTime::UNIX_EPOCH, &Zone::utc())
                })
            })
            .collect()
    }

    fn date_order(&self) -> DateOrder {
        self.catalog.date_order()
    }

    /// The highlights of `draft` with where and when each goes.
    pub fn planned_highlights(
        &self,
        draft: &PostingDraft,
    ) -> Result<Vec<PlannedHighlight>, CalendarProblem> {
        draft.highlights(self.date_order(), &self.zone, bardo_domain::now())
    }

    /// What the review of `posts` needs read off the UI thread. Each video
    /// is read once: with many, take one at a time and join what they
    /// need ([`PostingChecks::join`]).
    pub fn posting_checks(&self, posts: &[PlannedPost]) -> PostingChecks {
        let mut specs = Vec::new();
        for posts in posts.chunk_by(|a, b| a.project == b.project) {
            let mut checked = posts
                .iter()
                .map(|post| post.network)
                .filter(|network| network.uploads_reels() || network.uploads_drafts())
                .peekable();
            if checked.peek().is_none() {
                continue;
            }
            // The review says what could not be read.
            if let Ok(view) = self.export_view(posts[0].project) {
                specs.extend(checked.filter_map(|network| self.spec_check(&view, network)));
            }
        }
        let mut limits: Vec<LimitRead> = Vec::new();
        for post in posts.iter().filter(|post| post.network.uploads_reels()) {
            let Some(account) = self.posting_account(post) else {
                continue;
            };
            let uploader = self
                .uploaders
                .iter()
                .find(|uploader| uploader.network() == post.network);
            if let Some(uploader) = uploader
                && !limits.iter().any(|read| read.account.id == account.id)
            {
                limits.push(LimitRead {
                    account,
                    connections: self.connection_book.connections().clone(),
                    uploader: Arc::clone(uploader),
                });
            }
        }
        PostingChecks { specs, limits }
    }

    fn posting_account(&self, post: &PlannedPost) -> Option<NetworkAccount> {
        let channel = self.themes.project(post.project).ok()??.channel?;
        self.network_accounts
            .list(channel)
            .ok()?
            .into_iter()
            .find(|account| account.network == post.network)
    }

    /// Keeps the specs `found` read, for the reviews to use.
    pub fn posting_checked(&self, found: &PostingFound) {
        for (key, problems) in &found.specs {
            self.spec_checked(*key, problems.clone());
        }
    }

    /// The reviews of one video's posts. The video is read once for all of
    /// them: with many videos, take one at a time and let the window draw
    /// in between.
    pub fn review_posts(&self, posts: Vec<PlannedPost>) -> Vec<PostReview> {
        let mut reviews = Vec::with_capacity(posts.len());
        for posts in posts.chunk_by(|a, b| a.project == b.project) {
            let view = self.export_view(posts[0].project);
            reviews.extend(
                posts
                    .iter()
                    .map(|post| self.review_post(view.as_ref(), post.clone())),
            );
        }
        reviews
    }

    /// The review of one post: what a single upload's shows, and what keeps
    /// it out of the batch. The networks' limits come after, with all of
    /// them ([`Bardo::posting_review`]).
    fn review_post(
        &self,
        view: Result<&ExportView, &ExportError>,
        post: PlannedPost,
    ) -> PostReview {
        let review = match view.map_err(ToString::to_string).and_then(|view| {
            self.review_in(view, post.project, post.network)
                .map_err(|error| error.to_string())
        }) {
            Ok(review) => review,
            Err(error) => {
                tracing::warn!("could not review a post of a batch: {error}");
                return PostReview {
                    post,
                    review: None,
                    block: Some(PostBlock::Unreadable),
                    synthetic: false,
                    goes: None,
                };
            }
        };
        let block = if review
            .replaces
            .as_ref()
            .is_some_and(|publication| !self.may_post_again(publication))
        {
            Some(PostBlock::Posted)
        } else if post.network == Network::YouTube && !self.privacy_accepted() {
            Some(PostBlock::Privacy)
        } else if let Some(block) = review.block_of(true) {
            Some(PostBlock::Upload(block))
        } else if post.at.is_some_and(|at| at <= bardo_domain::now()) {
            Some(PostBlock::Past)
        } else {
            None
        };
        PostReview {
            synthetic: review.synthetic,
            post,
            review: Some(review),
            block,
            goes: None,
        }
    }

    /// Puts the reviews of every post together, within each network's
    /// limit.
    pub fn posting_review(
        &self,
        mut posts: Vec<PostReview>,
        found: &PostingFound,
    ) -> Result<PostingReview, UploadReviewError> {
        let now = bardo_domain::now();
        let mut limits = Vec::new();
        limits.extend(self.fit_youtube(&mut posts, now));
        limits.extend(self.fit_instagram(&mut posts, found, now)?);
        limits.extend(self.fit_tiktok(&mut posts, now));
        let (left_out, posts): (Vec<_>, Vec<_>) =
            posts.into_iter().partition(|post| post.block.is_some());
        let mut unwatched: Vec<(VideoProjectId, String)> = Vec::new();
        for post in posts.iter().filter(|post| post.post.to_watch) {
            if !unwatched
                .iter()
                .any(|(video, _)| *video == post.post.project)
            {
                unwatched.push((post.post.project, post.post.title.clone()));
            }
        }
        let (cost, cost_scheduled) = self.posting_cost(&posts)?;
        Ok(PostingReview {
            cost,
            cost_scheduled,
            unwatched: unwatched.into_iter().map(|(_, title)| title).collect(),
            posts,
            left_out,
            limits,
        })
    }

    fn fit_youtube(&self, posts: &mut [PostReview], now: SystemTime) -> Option<NetworkLimit> {
        let mut taken = self.youtube_uploads(now);
        let used = youtube_uploads_today(&taken, now);
        let (mut new, mut later) = (0, 0);
        for post in open_posts(posts, Network::YouTube) {
            let start = youtube_starts(&taken, now, 1)[0];
            if post
                .post
                .at
                .is_some_and(|at| start > now && start + POSTING_LEAD > at)
            {
                post.block = Some(PostBlock::UploadsADay);
                continue;
            }
            taken.push(start);
            new += 1;
            if start > now {
                post.goes = Some(start);
                later += 1;
            }
        }
        let any = posts.iter().any(|post| {
            post.post.network == Network::YouTube
                && matches!(post.block, None | Some(PostBlock::UploadsADay))
        });
        any.then_some(NetworkLimit::YouTube {
            used,
            new,
            total: YOUTUBE_UPLOADS_A_DAY,
            later,
        })
    }

    fn fit_instagram(
        &self,
        posts: &mut [PostReview],
        found: &PostingFound,
        now: SystemTime,
    ) -> Result<Option<NetworkLimit>, UploadReviewError> {
        let Some(account) = open_posts(posts, Network::InstagramReels)
            .next()
            .and_then(|post| Some(post.review.as_ref()?.account))
        else {
            return Ok(None);
        };
        let planned: Vec<SystemTime> = open_posts(posts, Network::InstagramReels)
            .map(|post| post.post.at.unwrap_or(now))
            .collect();
        let Some(limit) = found.limits.get(&account) else {
            return Ok(Some(NetworkLimit::InstagramUnread { new: planned.len() }));
        };
        let (mut published, mut scheduled) = (Vec::new(), Vec::new());
        for publication in self.publications.all_publications(self.profile.id)? {
            if publication.account != account {
                continue;
            }
            let Some(upload) = publication.upload() else {
                continue;
            };
            if upload.status == UploadStatus::Published {
                published.push(publication.posted_at);
            } else if self.job_active(upload.job) {
                scheduled.push(publication.due().unwrap_or(now).max(now));
            }
        }
        let fits = within_limit(limit, now, &published, &scheduled, &planned);
        let left_out = fits.iter().filter(|fits| !**fits).count();
        for (post, fits) in open_posts(posts, Network::InstagramReels).zip(fits) {
            if !fits {
                post.block = Some(PostBlock::PublishingLimit);
            }
        }
        Ok(Some(NetworkLimit::Instagram {
            used: limit.used,
            new: planned.len() - left_out,
            total: limit.total,
            left_out,
        }))
    }

    fn fit_tiktok(&self, posts: &mut [PostReview], now: SystemTime) -> Option<NetworkLimit> {
        let creator = open_posts(posts, Network::TikTok)
            .next()?
            .review
            .as_ref()?
            .destination()
            .to_owned();
        let new = open_posts(posts, Network::TikTok).count();
        let (sent, waiting) = self.drafts_of(Network::TikTok, &creator);
        let slots = draft_slots(&sent, now, waiting + new).split_off(waiting);
        let later = slots.iter().filter(|at| **at > now).count();
        let last = slots.last().copied().unwrap_or(now);
        for (post, at) in open_posts(posts, Network::TikTok).zip(slots) {
            post.goes = (at > now).then_some(at);
        }
        Some(NetworkLimit::TikTok {
            now: new - later,
            later,
            total: TIKTOK_PENDING_DRAFTS,
            last,
        })
    }

    /// What the posts X bills cost together, against its budget and each
    /// video's own cap, and how many scheduled before are counted in it.
    fn posting_cost(
        &self,
        posts: &[PostReview],
    ) -> Result<(Option<SpendEstimate>, usize), UploadReviewError> {
        let mut calls = Vec::new();
        let mut cap = None;
        let mut payer = None;
        let mut videos = HashSet::new();
        for post in posts.iter().filter(|post| post.post.network.bills_posts()) {
            videos.insert(post.post.project);
            let text = post
                .review
                .as_ref()
                .and_then(|review| review.post.as_ref()?.text.as_deref())
                .unwrap_or_default();
            let call = post_call(text);
            if cap.is_none()
                && let Err(over) = self.check_video_budget(
                    post.post.project,
                    std::slice::from_ref(&call),
                    BudgetConsent::Ask,
                )?
            {
                cap = over.cap;
            }
            if payer.is_none() {
                payer = self
                    .themes
                    .project(post.post.project)?
                    .and_then(|video| video.channel)
                    .and_then(|channel| self.project_of_channel(channel));
            }
            calls.push(call);
        }
        if calls.is_empty() {
            return Ok((None, 0));
        }
        let scheduled = self.scheduled_post_calls();
        let count = scheduled.len();
        calls.extend(scheduled);
        let mut estimate = self.estimate_for(payer, &calls)?;
        estimate.cap = cap.map(|cap: CapReached| CapReached {
            one_of_several: videos.len() > 1,
            ..cap
        });
        Ok((Some(estimate), count))
    }

    /// Starts one post of a review the user confirmed. Reads it all again:
    /// what changed since is refused, and the others are not touched.
    pub fn start_post(
        &self,
        post: &PostReview,
        choices: PostingChoices,
    ) -> Result<JobId, UploadReviewError> {
        let Some(review) = post.review.as_ref().filter(|_| post.block.is_none()) else {
            return Err(UploadReviewError::Changed);
        };
        // The earlier try may have gone on, and through, since the review.
        let there = self
            .publications
            .publications(post.post.project)?
            .into_iter()
            .find(|publication| publication.network() == post.post.network);
        if there.is_some_and(|publication| !self.may_post_again(&publication)) {
            return Err(UploadReviewError::Changed);
        }
        self.start_upload(
            review,
            UploadChoices {
                made_for_kids: choices.made_for_kids,
                share_to_feed: choices.share_to_feed,
                budget: choices.budget,
                synthetic: post.synthetic,
                replace: review.replaces.is_some(),
                publish_at: post.post.at,
                hold_draft: true,
                starts_at: post.goes.filter(|_| post.post.network == Network::YouTube),
                ..review.choices()
            },
        )
    }

    /// Why the calendar cannot be laid out, as its fields say it.
    pub fn calendar_problem_text(&self, problem: CalendarProblem) -> String {
        match problem {
            CalendarProblem::FirstDay(ScheduleProblem::Past) => {
                self.text(Text::PostingFirstDayPast).into_owned()
            }
            CalendarProblem::FirstDay(problem) => {
                self.text(Text::ScheduleProblem(problem)).into_owned()
            }
            CalendarProblem::Time(_) => self
                .text(Text::ScheduleProblem(ScheduleProblem::Time))
                .into_owned(),
            CalendarProblem::Repeated(_) => self.text(Text::PostingTimeRepeated).into_owned(),
        }
    }

    /// Where a batch leaves a network's limit, in words.
    pub fn network_limit_text(&self, limit: &NetworkLimit) -> String {
        let n = |n: usize| n.to_string();
        match *limit {
            NetworkLimit::YouTube {
                used,
                new,
                total,
                later,
            } => {
                let mut text = self.text_with(
                    Text::PostingLimitYouTube,
                    &[
                        ("new", &n(new)),
                        ("used", &used.to_string()),
                        ("total", &total.to_string()),
                    ],
                );
                if later > 0 {
                    text.push(' ');
                    text.push_str(
                        &self.text_with(Text::PostingLimitYouTubeLater, &[("count", &n(later))]),
                    );
                }
                text
            }
            NetworkLimit::Instagram {
                used,
                new,
                total,
                left_out,
            } => {
                let mut text = self.text_with(
                    Text::PostingLimitInstagram,
                    &[
                        ("new", &n(new)),
                        ("used", &used.to_string()),
                        ("total", &total.to_string()),
                    ],
                );
                if left_out > 0 {
                    text.push(' ');
                    text.push_str(&self.text_with(
                        Text::PostingLimitInstagramLeftOut,
                        &[("count", &n(left_out))],
                    ));
                }
                text
            }
            NetworkLimit::InstagramUnread { new } => {
                self.text_with(Text::PostingLimitInstagramUnread, &[("new", &n(new))])
            }
            NetworkLimit::TikTok {
                now,
                later: 0,
                total,
                ..
            } => self.text_with(
                Text::PostingLimitTikTok,
                &[("now", &n(now)), ("total", &total.to_string())],
            ),
            NetworkLimit::TikTok {
                now,
                later,
                total,
                last,
            } => self.text_with(
                Text::PostingLimitTikTokHeld,
                &[
                    ("now", &n(now)),
                    ("later", &n(later)),
                    ("total", &total.to_string()),
                    ("when", &self.short_time_text(last)),
                ],
            ),
        }
    }
}

impl Bardo {
    /// How a confirmed batch stands, with how many its review left out;
    /// empty when there is nothing to say.
    pub fn posting_tally_text(&self, tally: PostingTally, left_out: usize) -> String {
        [
            (Text::PostingTallyNeedsYou, tally.needs_you),
            (Text::PostingTallyComing, tally.coming),
            (Text::PostingTallySent, tally.sent),
            (Text::PostingTallyLeftOut, left_out),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(text, count)| self.text_with(text, &[("count", &count.to_string())]))
        .collect::<Vec<_>>()
        .join(" ")
    }
}

/// The posts to `network` nothing blocks yet, in the order they go.
fn open_posts(posts: &mut [PostReview], network: Network) -> impl Iterator<Item = &mut PostReview> {
    posts
        .iter_mut()
        .filter(move |post| post.post.network == network && post.block.is_none())
}

#[cfg(test)]
mod tests;
