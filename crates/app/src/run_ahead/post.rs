//! The posts of a video that runs ahead (#510): the uploads of the accounts
//! the user ticked, each through the review and the refusals of an upload
//! from the Publish stage, once every file is exported.
//!
//! What the user ticked is posted to once in a run ahead. An account that
//! something blocks is left out and named, and the others go. A run ahead
//! never replaces a publication, never turns the synthetic-content
//! disclosure off, never acknowledges an ad's review and never sends a
//! video again after its upload failed.
//!
//! The review reads the files' streams and Instagram's limit, which take
//! time: it asks for the check a batch of posts makes
//! ([`Bardo::posting_checks`]), as the render does for its cut.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    AcceptedRisks, AccountToPost, HaltReason, Job, JobKind, JobState, Network, NetworkAccountId,
    POSTING_NETWORKS, POSTING_STATEMENT, PostLeftOut, PostSettings, PostTo, PostingFacts,
    Publication, RepositoryError, RunAhead, RunAheadStep, RunPosting, RunState, RunStep,
    RunStepKind, Stage, StepOutcome, UnseenThing, UploadFailure, VideoProject, Visibility,
    check_publish_time,
};

use super::render::{RunChecks, RunFound};
use super::{RunAheadError, RunForm, RunOrder, Taken};
use crate::jobs::running_ahead;
use crate::posting::{PlannedPost, PostBlock, PostReview};
use crate::uploads::{job_account, job_publication, upload_state_in};
use crate::{
    Bardo, ConnectionState, Text, UploadBlock, UploadChoices, UploadReviewError, UploadState,
};

/// An account of the channel the run form offers to post to.
#[derive(Debug, Clone, PartialEq)]
pub struct RunPostRow {
    pub network: Network,
    pub account: NetworkAccountId,
    pub handle: String,
    /// The connected channel's name on the network.
    pub channel: Option<String>,
    /// What keeps it from being ticked.
    pub block: Option<PostBlock>,
    /// The account's default visibility.
    pub visibility: Visibility,
}

impl RunPostRow {
    /// How the form and the statement name the account.
    pub fn name(&self) -> &str {
        self.channel.as_deref().unwrap_or(&self.handle)
    }
}

/// Why a run ahead left a ticked account out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostWhy {
    /// What the upload review would say.
    Upload(UploadBlock),
    /// The network has a publication of the video already.
    Posted,
    /// YouTube waits for Bardo's privacy policy (ADR-0012).
    Privacy,
    /// Its time went by before the video was ready.
    Past,
    PublishingLimit,
    UploadsADay,
    /// Another channel is connected than the one the user ticked.
    OtherChannel,
    /// An ad's review asks for the user.
    AdReview,
    /// Its upload did not start.
    NotStarted,
}

impl PostWhy {
    /// Those said by a run ahead itself.
    pub const OWN: [PostWhy; 8] = [
        PostWhy::Posted,
        PostWhy::Privacy,
        PostWhy::Past,
        PostWhy::PublishingLimit,
        PostWhy::UploadsADay,
        PostWhy::OtherChannel,
        PostWhy::AdReview,
        PostWhy::NotStarted,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PostWhy::Upload(block) => block.code(),
            PostWhy::Posted => PostLeftOut::POSTED,
            PostWhy::Privacy => "privacy",
            PostWhy::Past => PostLeftOut::PAST,
            PostWhy::PublishingLimit => "publishing_limit",
            PostWhy::UploadsADay => "uploads_a_day",
            PostWhy::OtherChannel => "other_channel",
            PostWhy::AdReview => "ad_review",
            PostWhy::NotStarted => "not_started",
        }
    }

    /// The strip lists no specs and no text problems, as the upload review
    /// does: it says where they are.
    fn text(self) -> Text {
        match self {
            PostWhy::Upload(UploadBlock::Specs) => Text::RunPostSpecs,
            PostWhy::Upload(UploadBlock::Problems) => Text::RunPostProblems,
            PostWhy::Upload(block) => Text::UploadBlocked(block),
            why => Text::RunPostWhy(why),
        }
    }

    /// One another version of Bardo wrote reads as an upload that did not
    /// start.
    fn from_code(code: &str) -> Self {
        Self::OWN
            .into_iter()
            .chain(UploadBlock::ALL.map(PostWhy::Upload))
            .find(|why| why.code() == code)
            .unwrap_or(PostWhy::NotStarted)
    }

    fn of_block(block: PostBlock) -> Self {
        match block {
            PostBlock::Upload(block) => PostWhy::Upload(block),
            PostBlock::Posted => PostWhy::Posted,
            PostBlock::Privacy => PostWhy::Privacy,
            PostBlock::Past => PostWhy::Past,
            PostBlock::PublishingLimit => PostWhy::PublishingLimit,
            PostBlock::UploadsADay => PostWhy::UploadsADay,
            PostBlock::Unreadable => PostWhy::NotStarted,
        }
    }

    fn of_refusal(error: UploadReviewError) -> Result<Self, RepositoryError> {
        Ok(match error {
            UploadReviewError::Repository(error) => return Err(error),
            UploadReviewError::Blocked(block) => PostWhy::Upload(block),
            UploadReviewError::ReplaceNotConfirmed => PostWhy::Posted,
            UploadReviewError::PrivacyNotAccepted => PostWhy::Privacy,
            UploadReviewError::Schedule(_) => PostWhy::Past,
            UploadReviewError::NotAcknowledged | UploadReviewError::Sponsors(_) => {
                PostWhy::AdReview
            }
            error => {
                tracing::warn!(%error, "a run ahead's upload did not start");
                PostWhy::NotStarted
            }
        })
    }
}

/// The things a step that posts to `network` and `account` is for.
fn thing_of(network: Network, account: NetworkAccountId) -> String {
    RunStep::Post(vec![AccountToPost { network, account }]).things()
}

/// The things the upload `job` is for, where its step was not noted.
pub(super) fn things_of(job: &Job) -> String {
    job_account(job)
        .map(|(network, account)| thing_of(network, account))
        .unwrap_or_default()
}

/// The time a post of `state` waits for.
fn comes_at(state: &UploadState) -> Option<SystemTime> {
    match state {
        UploadState::Scheduled(at) | UploadState::Due(at) => Some(*at),
        UploadState::OverLimit { until, .. } => Some(*until),
        _ => None,
    }
}

/// Whether a post of `state` went out, waits for its time or is on its way.
fn is_sent(state: &UploadState) -> bool {
    !matches!(
        state,
        UploadState::Failed { .. } | UploadState::Stopped | UploadState::Missed(_)
    )
}

fn unread(error: UploadReviewError) -> RepositoryError {
    match error {
        UploadReviewError::Repository(error) => error,
        error => RepositoryError(Box::new(error)),
    }
}

impl Bardo {
    // The form.

    /// The accounts of the video's channel a run ahead may post to, and the
    /// networks among the channel's that stay the user's to post on.
    pub(super) fn post_rows(
        &self,
        video: &VideoProject,
    ) -> Result<(Vec<RunPostRow>, Vec<Network>), RepositoryError> {
        let Some(channel) = video.channel else {
            return Ok(Default::default());
        };
        let accounts = self.network_accounts.list(channel)?;
        let there = self.publications.publications(video.id)?;
        let rows = POSTING_NETWORKS
            .into_iter()
            .filter(|network| self.uploads_to(*network))
            .filter_map(|network| accounts.iter().find(|account| account.network == network))
            .map(|account| {
                let posted = there
                    .iter()
                    .any(|publication| publication.network() == account.network);
                RunPostRow {
                    network: account.network,
                    account: account.id,
                    handle: account.details.handle().to_owned(),
                    channel: match self.connection_state(account) {
                        Ok(ConnectionState::Connected { channel }) => Some(channel),
                        _ => None,
                    },
                    block: self
                        .account_block(account)
                        .or(posted.then_some(PostBlock::Posted)),
                    visibility: account.details.metadata().visibility(),
                }
            })
            .collect();
        let by_hand = Network::ALL
            .into_iter()
            .filter(|network| !POSTING_NETWORKS.contains(network))
            .filter(|network| accounts.iter().any(|account| account.network == *network))
            .collect();
        Ok((rows, by_hand))
    }

    /// Whether an account of the video can be ticked: what is left of a
    /// video with everything exported.
    pub(super) fn can_post_ahead(&self, video: &VideoProject) -> bool {
        self.post_rows(video)
            .is_ok_and(|(rows, _)| rows.iter().any(|row| row.block.is_none()))
    }

    /// The posting settings the form starts with. A time kept from another
    /// video would be over: only that it waits for one is.
    pub(super) fn posting_asked(&self, mut settings: PostSettings) -> PostSettings {
        for at in [&mut settings.youtube.at, &mut settings.reel.at] {
            if at.is_some() {
                *at = Some(self.default_publish_time());
            }
        }
        settings
    }

    /// What the user ticked for posting, checked against the form as it is
    /// now; `None` where they ticked no account.
    pub(super) fn posting_ordered(
        &self,
        form: &RunForm,
        order: &RunOrder,
        now: SystemTime,
    ) -> Result<Option<RunPosting>, RunAheadError> {
        if order.choices.last != Stage::Publish || order.post_to.is_empty() {
            return Ok(None);
        }
        if order.posting_accepted != Some(POSTING_STATEMENT) {
            return Err(RunAheadError::PostingNotAccepted);
        }
        let mut accounts = Vec::new();
        for row in &form.post_rows {
            if !order.post_to.contains(&row.network) {
                continue;
            }
            let (None, Some(channel)) = (row.block, &row.channel) else {
                return Err(RunAheadError::PostingAccount);
            };
            if let Some(at) = order.choices.posting.at(row.network) {
                check_publish_time(at, now).map_err(RunAheadError::PostingTime)?;
            }
            accounts.push(PostTo {
                network: row.network,
                account: row.account,
                channel: channel.clone(),
                destination: self
                    .destination_of(row.account)
                    .ok_or(RunAheadError::PostingAccount)?,
            });
        }
        if order
            .post_to
            .iter()
            .any(|network| accounts.iter().all(|to| to.network != *network))
        {
            return Err(RunAheadError::PostingAccount);
        }
        Ok(Some(RunPosting {
            accepted: AcceptedRisks {
                at: now,
                statement: POSTING_STATEMENT,
            },
            accounts,
            left_out: Vec::new(),
        }))
    }

    /// The id on its network of who `account` is connected as.
    fn destination_of(&self, account: NetworkAccountId) -> Option<String> {
        let account = self.network_accounts.get(account).ok()??;
        self.connection_book
            .connections()
            .identity(&account)
            .ok()
            .map(|identity| identity.id)
    }

    /// The posting statement, line by line, for the accounts `ticked` in
    /// `form`. Its version is [`POSTING_STATEMENT`]: a change of what it
    /// says takes a new one.
    pub fn posting_statement(
        &self,
        form: &RunForm,
        ticked: &[Network],
        settings: &PostSettings,
    ) -> Vec<String> {
        let accounts = form
            .post_rows
            .iter()
            .filter(|row| ticked.contains(&row.network))
            .map(|row| {
                let visibility = settings.youtube.visibility.unwrap_or(row.visibility);
                let named = |says, more: &[(&str, &str)]| {
                    let network = self.text(Text::NetworkName(row.network));
                    let mut names = vec![("network", &*network), ("channel", row.name())];
                    names.extend_from_slice(more);
                    self.text_with(says, &names)
                };
                if row.network.uploads_drafts() {
                    return named(Text::RunPostingDraft, &[]);
                }
                // The zone stands by the fields of the time.
                let says = match settings.at(row.network) {
                    Some(at) => named(Text::RunPostingAt, &[("when", &self.short_time_text(at))]),
                    None if row.network == Network::YouTube => named(
                        Text::RunPostingVisible,
                        &[("visibility", &self.text(Text::VisibilityName(visibility)))],
                    ),
                    None => named(Text::RunPostingNow, &[]),
                };
                if row.network != Network::YouTube {
                    return says;
                }
                let kids = if settings.youtube.made_for_kids {
                    Text::RunPostingKids
                } else {
                    Text::RunPostingNotKids
                };
                format!("{says} {}", self.text(kids))
            });
        // A draft goes without its texts: the user adds them in the app.
        let texts = ticked
            .iter()
            .any(|network| !network.uploads_drafts())
            .then_some(Text::RunPostingTexts);
        std::iter::once(self.text(Text::RunPostingUnwatched).into_owned())
            .chain(accounts)
            .chain([self.text(Text::RunPostingFinal).into_owned()])
            .chain(
                texts
                    .into_iter()
                    .chain([Text::RunPostingRules])
                    .map(|text| self.text(text).into_owned()),
            )
            .collect()
    }

    /// What the tick under the posting statement says for the accounts
    /// `ticked`.
    pub fn posting_accept(&self, ticked: &[Network]) -> Text {
        if ticked.iter().all(|network| network.uploads_drafts()) {
            Text::RunPostingAcceptDraft
        } else {
            Text::RunPostingAccept
        }
    }

    /// What gets posted in one line, for beside *Start*, where the
    /// statement may be out of sight.
    pub fn posting_summary(
        &self,
        form: &RunForm,
        ticked: &[Network],
        settings: &PostSettings,
    ) -> String {
        let (drafts, posts): (Vec<&RunPostRow>, Vec<_>) = form
            .post_rows
            .iter()
            .filter(|row| ticked.contains(&row.network))
            .partition(|row| row.network.uploads_drafts());
        let posts: Vec<String> = posts
            .into_iter()
            .map(|row| {
                let asked = settings.youtube.visibility.unwrap_or(row.visibility);
                self.detailed(row.network, settings.at(row.network), asked)
            })
            .collect();
        let drafts: Vec<String> = drafts
            .into_iter()
            .map(|row| self.text(Text::NetworkName(row.network)).into_owned())
            .collect();
        [
            (Text::RunPostingSummary, posts),
            (Text::RunPostingSummaryDraft, drafts),
        ]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(says, names)| self.text_with(says, &[("networks", &names.join(", "))]))
        .collect::<Vec<_>>()
        .join(" ")
    }

    /// `network` with when its post goes, or who sees it where that is
    /// chosen: *YouTube (Private)*.
    fn detailed(&self, network: Network, at: Option<SystemTime>, seen_by: Visibility) -> String {
        let name = self.text(Text::NetworkName(network));
        let detail = match at {
            Some(at) => self.short_time_text(at),
            None if network == Network::YouTube => {
                self.text(Text::VisibilityName(seen_by)).into_owned()
            }
            None => return name.into_owned(),
        };
        self.text_with(
            Text::RunPostingDetail,
            &[("name", &name), ("detail", &detail)],
        )
    }

    // How it goes.

    /// Whether `job` is an upload with nothing to do until a time to come:
    /// its post's, or the one its network's limit lets it go at. The post
    /// is scheduled, and nothing waits for it.
    pub(super) fn waits_for_its_time(&self, job: &Job) -> bool {
        if job.kind() != JobKind::Upload
            || job.state() != JobState::Queued
            || job.failure().is_some()
            || job.run_at().is_none_or(|at| at <= bardo_domain::now())
        {
            return false;
        }
        if job.never_ran() {
            return true;
        }
        let publication =
            job_publication(job).and_then(|id| self.publications.publication(id).ok()?);
        publication
            .and_then(|publication| upload_state_in(&publication, std::slice::from_ref(job)))
            .is_some_and(|state| {
                matches!(state, UploadState::Due(_) | UploadState::OverLimit { .. })
            })
    }

    /// The video's posts that `run` made, with where each stands. One whose
    /// upload the user checked on or took over is still its own.
    fn own_posts(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<Vec<(Publication, UploadState)>, RepositoryError> {
        if run.posting.is_none() {
            return Ok(Vec::new());
        }
        let own = self.own_jobs(run, jobs)?;
        let noted = self.runs_ahead.unseen(run.project)?;
        Ok(self
            .publications
            .publications(run.project)?
            .into_iter()
            .filter(|publication| {
                let thing = UnseenThing::post(publication.id);
                publication
                    .upload()
                    .is_some_and(|upload| own.iter().any(|job| job.id() == upload.job))
                    || noted
                        .iter()
                        .any(|unseen| unseen.thing == thing && unseen.run == Some(run.id))
            })
            .filter_map(|publication| {
                let state = upload_state_in(&publication, jobs)?;
                Some((publication, state))
            })
            .collect())
    }

    /// Whether `run` made a post of its video.
    pub(super) fn has_own_posts(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<bool, RepositoryError> {
        Ok(!self.own_posts(run, jobs)?.is_empty())
    }

    /// What `run` reads of its posts; `None` without posting.
    pub(super) fn posting_facts(
        &self,
        run: &RunAhead,
        jobs: &[Job],
        taken: &[(RunAheadStep, StepOutcome)],
    ) -> Result<Option<PostingFacts>, RepositoryError> {
        let Some(posting) = &run.posting else {
            return Ok(None);
        };
        let own = self.own_posts(run, jobs)?;
        // Once in a run ahead, whatever became of it: only an upload that
        // was cancelled before it started is still to make.
        let tried = |to: &PostTo| {
            let thing = thing_of(to.network, to.account);
            taken.iter().any(|(step, outcome)| {
                step.kind == RunStepKind::Post
                    && *outcome != StepOutcome::NotStarted
                    && (step.things.is_empty() || step.was_for(&thing))
            })
        };
        Ok(Some(PostingFacts {
            to_post: posting
                .accounts
                .iter()
                .filter(|to| {
                    !tried(to)
                        && own.iter().all(|(post, _)| post.network() != to.network)
                        && (posting.left_out.iter()).all(|left| left.network != to.network)
                })
                .map(|to| AccountToPost {
                    network: to.network,
                    account: to.account,
                })
                .collect(),
            sent: own.iter().filter(|(_, state)| is_sent(state)).count(),
            left_out: posting.left_out.clone(),
        }))
    }

    /// Starts the uploads of `accounts`, as the upload review of each would:
    /// with no check at hand, asks for one.
    pub(super) fn take_posts(
        &self,
        run: &mut RunAhead,
        video: &VideoProject,
        accounts: &[AccountToPost],
        found: Option<RunFound>,
    ) -> Result<Taken, RepositoryError> {
        let settings = run.choices.posting;
        let posts: Vec<PlannedPost> = accounts
            .iter()
            .map(|to| PlannedPost {
                project: video.id,
                title: video.title.clone(),
                network: to.network,
                at: settings.at(to.network),
                to_watch: false,
            })
            .collect();
        let found = match found {
            Some(RunFound::Posts(found)) => {
                self.posting_checked(&found);
                Some(found)
            }
            _ => None,
        };
        let checks = self.posting_checks(&posts);
        // A file made again meanwhile is read again.
        let ready = match &found {
            Some(_) => !checks.reads_files(),
            None => checks.is_empty(),
        };
        if !ready {
            self.ask_run_check(video.id, RunChecks::Posts(checks));
            return Ok(Taken::Later);
        }
        let review = self
            .posting_review(self.review_posts(posts), &found.unwrap_or_default())
            .map_err(unread)?;
        let mut left_out = Vec::new();
        for post in review.posts.iter().chain(&review.left_out) {
            let network = post.post.network;
            let ticked = run
                .posting
                .as_ref()
                .and_then(|posting| posting.accounts.iter().find(|to| to.network == network))
                .cloned();
            let Some(ticked) = ticked else { continue };
            match self.post_ahead(run, &ticked, post)? {
                None => {}
                Some(why) => left_out.push(PostLeftOut {
                    network,
                    why: why.code().to_owned(),
                }),
            }
        }
        if let Some(posting) = run.posting.as_mut().filter(|_| !left_out.is_empty()) {
            posting.left_out.extend(left_out);
            self.runs_ahead.save_run(run)?;
        }
        Ok(Taken::Yes)
    }

    /// Starts one upload and notes its step at once: Bardo closing in
    /// between leaves none that would be sent again. Why it did not start.
    fn post_ahead(
        &self,
        run: &RunAhead,
        ticked: &PostTo,
        post: &PostReview,
    ) -> Result<Option<PostWhy>, RepositoryError> {
        let Some(review) = &post.review else {
            return Ok(Some(PostWhy::NotStarted));
        };
        // The channel named in the statement comes before what else is wrong
        // with it.
        let connected = matches!(review.connection, ConnectionState::Connected { .. });
        if connected
            && (review.account != ticked.account || review.destination() != ticked.destination)
        {
            return Ok(Some(PostWhy::OtherChannel));
        }
        // Not even one that failed: what of it is there, the user can tell.
        if review.replaces.is_some() {
            return Ok(Some(PostWhy::Posted));
        }
        if let Some(block) = post.block {
            return Ok(Some(PostWhy::of_block(block)));
        }
        let settings = &run.choices.posting;
        let length = review.render.as_ref().map(|render| render.duration);
        let first = review.choices();
        let youtube = review.network == Network::YouTube;
        let choices = UploadChoices {
            visibility: match settings.youtube.visibility {
                Some(visibility) if youtube => visibility,
                _ => first.visibility,
            },
            made_for_kids: youtube && settings.youtube.made_for_kids,
            publish_at: post.post.at,
            share_to_feed: settings.reel.feed,
            // The video may have come out shorter than the frame chosen.
            cover: Some(settings.reel.cover)
                .filter(|cover| length.is_some_and(|length| *cover < length))
                .unwrap_or(Duration::ZERO),
            thumbnail: first.thumbnail && settings.youtube.thumbnail,
            starts_at: post.goes.filter(|_| youtube),
            ..first
        };
        match running_ahead(run.id, || self.start_upload(review, choices)) {
            Ok(job) => {
                let things = thing_of(ticked.network, ticked.account);
                self.note_step(run, RunStepKind::Post, things, Some(job))?;
                Ok(None)
            }
            Err(error) => PostWhy::of_refusal(error).map(Some),
        }
    }

    /// Takes off the video the posts of `run` whose upload was cancelled
    /// before it started: nothing of them was sent.
    pub(super) fn drop_unsent_posts(&self, run: &RunAhead) -> Result<(), RepositoryError> {
        let jobs = self.jobs();
        for (post, _) in self.own_posts(run, &jobs)? {
            let unsent = post.upload().is_some_and(|upload| {
                jobs.iter().any(|job| {
                    job.id() == upload.job
                        && job.state() == JobState::Cancelled
                        && job.never_ran()
                        && !self.at_work(job)
                })
            });
            if unsent {
                self.publications.remove_publication(post.id)?;
            }
        }
        Ok(())
    }

    // What is shown.

    /// The networks of the channel the video did not go to with `run`: the
    /// user's to post on.
    fn left_to_post(&self, run: &RunAhead, own: &[(Publication, UploadState)]) -> Vec<Network> {
        let ticked = |network| {
            run.posting
                .as_ref()
                .is_some_and(|posting| posting.accounts.iter().any(|to| to.network == network))
        };
        let accounts = run
            .channel
            .and_then(|channel| self.network_accounts.list(channel).ok())
            .unwrap_or_default();
        Network::ALL
            .into_iter()
            .filter(|network| accounts.iter().any(|account| account.network == *network))
            .filter(|network| {
                !ticked(*network) && own.iter().all(|(post, _)| post.network() != *network)
            })
            .collect()
    }

    /// The posts of `run`, as they stand now, to say so.
    fn posts_to_say(&self, run: &RunAhead) -> Vec<(Publication, UploadState)> {
        self.own_posts(run, &self.jobs()).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read a run ahead's posts");
            Vec::new()
        })
    }

    /// Where the posts of `own` stand, a sentence for each way.
    fn post_lines(&self, own: &[(Publication, UploadState)]) -> Vec<String> {
        let line = |says: Text, is: fn(&UploadState) -> bool| {
            let names: Vec<String> = own
                .iter()
                .filter(|(_, state)| is(state))
                .map(|(post, state)| match (state, post.upload()) {
                    (UploadState::Published, Some(upload)) => {
                        self.detailed(post.network(), None, upload.visibility)
                    }
                    (state, Some(upload)) if comes_at(state).is_some() => {
                        self.detailed(post.network(), comes_at(state), upload.visibility)
                    }
                    _ => self.text(Text::NetworkName(post.network())).into_owned(),
                })
                .collect();
            (!names.is_empty()).then(|| self.text_with(says, &[("networks", &names.join(", "))]))
        };
        // Bardo itself sends these at their time.
        let by_bardo: Vec<String> = own
            .iter()
            .filter(|(_, state)| {
                matches!(state, UploadState::Due(_) | UploadState::OverLimit { .. })
            })
            .map(|(post, _)| self.text(Text::NetworkName(post.network())).into_owned())
            .collect();
        let open = (!by_bardo.is_empty()).then(|| {
            let says = if self.background_agent_on() {
                Text::RunPostedAgent
            } else {
                Text::RunPostedKeepOpen
            };
            self.text_with(says, &[("networks", &by_bardo.join(", "))])
        });
        [
            line(Text::RunPostedOn, |state| {
                matches!(state, UploadState::Published)
            }),
            line(Text::RunPostedLater, |state| comes_at(state).is_some()),
            open,
            line(Text::RunPostedGoing, |state| {
                matches!(
                    state,
                    UploadState::Waiting
                        | UploadState::Uploading(_)
                        | UploadState::Retrying
                        | UploadState::Processing
                )
            }),
            line(Text::RunPostedDraft, |state| {
                matches!(state, UploadState::DraftSent)
            }),
            line(Text::RunPostedFailed, |state| {
                matches!(state, UploadState::Failed { .. })
            }),
            line(Text::RunPostedStopped, |state| {
                matches!(state, UploadState::Stopped)
            }),
            line(Text::RunPostedMissed, |state| {
                matches!(state, UploadState::Missed(_))
            }),
            line(Text::RunPostedLook, |state| {
                matches!(
                    state,
                    UploadState::StillProcessing | UploadState::Restricted
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// What became of the posts of a run ahead that reached Publish, as they
    /// stand now.
    pub(super) fn posts_reached_text(&self, run: &RunAhead) -> String {
        let own = self.posts_to_say(run);
        let by_hand: Vec<String> = self
            .left_to_post(run, &own)
            .into_iter()
            .map(|network| self.text(Text::NetworkName(network)).into_owned())
            .collect();
        self.post_lines(&own)
            .into_iter()
            .chain((!by_hand.is_empty()).then(|| {
                self.text_with(Text::RunPostedByHand, &[("networks", &by_hand.join(", "))])
            }))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Where the posts of a run ahead that halted stand: some may be out.
    /// The one it halted for, whose upload is `job`, is in its reason.
    pub fn run_posts_at_halt(&self, run: &RunAhead, job: Option<&Job>) -> Option<String> {
        let RunState::Halted(halt) = &run.state else {
            return None;
        };
        let named = job
            .filter(|_| halt.reason == HaltReason::JobFailed)
            .and_then(job_publication);
        let mut own = self.posts_to_say(run);
        own.retain(|(post, _)| Some(post.id) != named);
        let lines = self.post_lines(&own);
        (!lines.is_empty()).then(|| lines.join(" "))
    }

    /// Whether an account the user ticked did not get its post in a run
    /// ahead that got to its end.
    pub fn run_fell_short(&self, run: &RunAhead) -> bool {
        run.posting.as_ref().is_some_and(|posting| {
            !posting.left_out.is_empty()
                || self
                    .posts_to_say(run)
                    .iter()
                    .any(|(_, state)| !is_sent(state) || matches!(state, UploadState::Restricted))
        })
    }

    /// The network of the post whose upload is `job`.
    pub(super) fn network_of_post(&self, job: &Job) -> Option<Network> {
        let post = self
            .publications
            .publication(job_publication(job)?)
            .ok()??;
        Some(post.network())
    }

    /// The ticked accounts a run ahead that ended did not post to, one line
    /// each with why.
    pub fn run_posts_left_out(&self, run: &RunAhead) -> Vec<String> {
        let Some(posting) = run
            .posting
            .as_ref()
            .filter(|_| run.state != RunState::Going)
        else {
            return Vec::new();
        };
        posting
            .left_out
            .iter()
            .map(|left| {
                let reason = PostWhy::from_code(&left.why).text();
                self.text_with(
                    Text::RunPostLeftOut,
                    &[
                        ("network", &self.text(Text::NetworkName(left.network))),
                        ("reason", &self.text(reason)),
                    ],
                )
            })
            .collect()
    }

    /// The refusals of a run ahead that ended: why each ticked account got
    /// no post, and why the upload `job` failed, when another place of the
    /// app solves it.
    pub(crate) fn run_post_refusals(&self, run: &RunAhead, job: Option<&Job>) -> Vec<Text> {
        let left_out = (run.posting.iter())
            .filter(|_| run.state != RunState::Going)
            .flat_map(|posting| &posting.left_out)
            .map(|left| PostWhy::from_code(&left.why).text());
        let failed = job.filter(|_| {
            matches!(&run.state, RunState::Halted(halt) if halt.reason == HaltReason::JobFailed)
        });
        let failed = failed
            .and_then(|job| self.failure_of_post(job))
            .filter(|(_, failure)| *failure == UploadFailure::ReconnectNeeded)
            .map(|_| Text::UploadFailureReconnect);
        left_out.chain(failed).collect()
    }

    /// Why the upload `job` of a run ahead failed, as the Publish stage says
    /// it.
    pub(super) fn failed_post_text(&self, job: &Job) -> Option<String> {
        let (network, failure) = self.failure_of_post(job)?;
        Some(self.upload_failure_text(&failure, network))
    }

    fn failure_of_post(&self, job: &Job) -> Option<(Network, UploadFailure)> {
        let publication = self
            .publications
            .publication(job_publication(job)?)
            .ok()??;
        match upload_state_in(&publication, std::slice::from_ref(job))? {
            UploadState::Failed { failure, .. } => Some((publication.network(), failure)),
            _ => None,
        }
    }

    /// Where a post on `network` stands, in a few words, with when it goes
    /// or who sees it.
    pub(super) fn post_state_text(
        &self,
        network: Network,
        state: &UploadState,
        seen_by: Option<Visibility>,
    ) -> String {
        let name = self.text(match state {
            UploadState::Waiting => Text::UploadStateWaiting,
            // How far it is moves on, and a list is read once.
            UploadState::Uploading(_) => Text::RunAheadStep(RunStepKind::Post),
            UploadState::Retrying => Text::UploadStateRetrying,
            UploadState::Processing => Text::UploadStateProcessing,
            UploadState::StillProcessing => Text::UploadStateStillProcessing,
            UploadState::OverLimit { .. } => Text::UploadStateOverLimit,
            UploadState::Scheduled(_) => Text::UploadStateScheduled,
            UploadState::Due(_) => Text::UploadStateDue,
            UploadState::Missed(_) => Text::UploadStateMissed,
            UploadState::Published => Text::UploadStatePublished,
            UploadState::DraftSent => Text::UploadStateDraftSent,
            UploadState::Restricted => Text::UploadStateRestricted,
            UploadState::Stopped => Text::UploadStateStopped,
            UploadState::Failed { .. } => Text::UploadStateFailed,
        });
        let detail = match (state, seen_by) {
            (UploadState::Published, Some(seen_by)) if network == Network::YouTube => {
                self.text(Text::VisibilityName(seen_by)).into_owned()
            }
            _ => match comes_at(state) {
                Some(at) => self.short_time_text(at),
                None => return name.into_owned(),
            },
        };
        self.text_with(
            Text::RunPostingDetail,
            &[("name", &name), ("detail", &detail)],
        )
    }
}
