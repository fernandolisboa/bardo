//! AI reviews of what was made for a video (#789, #790,
//! docs/spec/ai-reviews.md, ADR-0071): the model that does the AI checks
//! (#787) reads one thing the user already has and says what would make it
//! better. It changes, locks and starts nothing.
//!
//! What every review shares is here: the job (its own, so that its failure
//! is never that of the work it read), one at a time for each thing, the
//! switches that have a review start when that work ends
//! ([`Bardo::start_due_reviews`]), and what became of one that did not
//! start. What each review reads and asks is in its own module: the
//! script's in [`script`], the scene plan's in [`scene_plan`], the
//! pictures' in [`pictures`], the clips' in
//! [`clips`], a dossier's entries' in [`dossier`], the narration's in
//! [`narration`], the post texts' in [`posts`].

use std::collections::HashSet;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    BridgeRepository, ContentReview, ContentReviewRepository, CostPurpose, DossierRepository,
    DueReview, ExportRepository, Finding, FindingKind, FindingWeight, GeneratedText, HeardAt, Job,
    JobFailure, JobFailureKind, JobId, JobKind, JobState, NarrationRepository, OwnReviewSwitches,
    ProfileId, ProjectFiles, Provider, RepositoryError, ReviewHeld, ReviewKind, ReviewSwitches,
    RunAheadRepository, ScenePlanRepository, ScriptRepository, SecretStore, SpeechTranscriber,
    Stop, TextGenerator, TextRequest, VideoProject, VideoProjectId,
};
use bardo_media::MediaEngine;
use serde::{Deserialize, Serialize};

use crate::checker::{CheckHeld, CheckerError};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, JobHandler};
use crate::{Bardo, Text};

mod clips;
mod dossier;
mod made;
mod narration;
mod pictures;
mod posts;
mod scene_plan;
mod script;

pub use dossier::{DossierReview, EntryFindingView, EntryReviewView};
pub use made::{MadeReview, MadeReviews};
pub use narration::{Hearing, NarrationCheck};
pub(crate) use narration::{heard_file, keep_heard, kept_words, words_from};
pub(crate) use pictures::settle_picture_reviews;
pub use posts::{PostTextsBatch, PostTextsReview};
pub(crate) use script::{ScriptNotes, call_ahead, settle_script_reviews, source_chars};
pub use script::{ScriptReview, ScriptReviews};

/// What a review job is asked for: the thing as it read then, and the
/// prompt that shows it. `project` and `review` name its work
/// ([`Work::Review`]); a job for several videos names none, and what it
/// works on is in what it reads ([`ReviewPayload::covers`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReviewPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) project: Option<String>,
    /// The project whose keys pay a job for several videos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_project: Option<String>,
    /// The kind of review, by its code.
    pub(crate) review: String,
    /// What it reads ([`ContentReview::subject`]); empty when `posts` says.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    subject: String,
    /// Whether it is a version in another language, read beside the script
    /// it was adapted from.
    #[serde(default)]
    version: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    prompt: String,
    /// What it reads in several requests, for a review of many things:
    /// `subject` and `prompt` are empty then. Each answer is kept before
    /// the next request is sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    batches: Vec<ReviewBatch>,
    /// Who hears a narration, as chosen when it was asked for, and the
    /// language it speaks (#795); for a scene plan, the language its notes
    /// are written in (#793).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transcription: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    /// The post texts it reads, a call for each video (#796).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    posts: Vec<posts::PostsOrder>,
    /// The work it followed by itself; `None` when the user asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<String>,
    /// The pictures it reads, for a review of pictures (#791).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pictures: Option<pictures::PicturesAsked>,
    /// The clips it reads, for a review of clips (#792).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clips: Option<clips::ClipsAsked>,
}

/// One request of a review sent in several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ReviewBatch {
    /// What it reads, each kept as a review of its own.
    things: Vec<BatchThing>,
    /// What it only compares them with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    beside: Vec<BatchThing>,
    prompt: String,
}

/// A thing of a batch, as it read when the review was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct BatchThing {
    /// Which one ([`bardo_domain::ReviewedThing::name`]).
    name: String,
    subject: String,
}

impl ReviewPayload {
    pub(crate) fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload)
            .map_err(|e| JobFailure::unexpected(format!("invalid review payload: {e}")))
    }

    fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::ContentReview)
            .then(|| Self::parse(job.payload()).ok())
            .flatten()
    }

    fn project_id(&self) -> Result<VideoProjectId, JobFailure> {
        uuid::Uuid::parse_str(self.project.as_deref().unwrap_or_default())
            .map(VideoProjectId::from)
            .map_err(unexpected)
    }

    /// Whether it reviews things of `kind` of `video`, alone or among
    /// others.
    fn covers(&self, video: VideoProjectId, kind: ReviewKind) -> bool {
        self.review == kind.code()
            && (self.project.as_deref() == Some(video.to_string().as_str())
                || self.posts.iter().any(|order| order.video() == Some(video)))
    }

    fn kind(&self) -> Result<ReviewKind, JobFailure> {
        ReviewKind::from_code(&self.review)
            .filter(|kind| ReviewKind::BUILT.contains(kind))
            .ok_or_else(|| JobFailure::unexpected(format!("no such review: {}", self.review)))
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// What a review's call is paid as.
pub(crate) fn purpose_of(kind: ReviewKind) -> Option<CostPurpose> {
    match kind {
        ReviewKind::Script => Some(CostPurpose::ScriptReview),
        ReviewKind::Pictures => Some(CostPurpose::PictureReview),
        ReviewKind::Dossier => Some(CostPurpose::DossierReview),
        ReviewKind::Clips => Some(CostPurpose::ClipReview),
        ReviewKind::Narration => Some(CostPurpose::NarrationReview),
        ReviewKind::PostTexts => Some(CostPurpose::PostTextsReview),
        ReviewKind::ScenePlan => Some(CostPurpose::ScenePlanReview),
    }
}

/// Whether `purpose` pays for a review: work never waits for one, nor is
/// it held by what a review lacks.
pub(crate) fn pays_a_review(purpose: CostPurpose) -> bool {
    ReviewKind::ALL
        .into_iter()
        .any(|kind| purpose_of(kind) == Some(purpose))
}

/// Runs review jobs.
pub(crate) struct ReviewHandler {
    pub(crate) owner: ProfileId,
    pub(crate) reviews: Arc<dyn ContentReviewRepository>,
    pub(crate) scripts: Arc<dyn ScriptRepository>,
    pub(crate) plans: Arc<dyn ScenePlanRepository>,
    pub(crate) bridges: Arc<dyn BridgeRepository>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) folders: Arc<crate::folders::FolderWatch>,
    pub(crate) dossiers: Arc<dyn DossierRepository>,
    /// What a run ahead confirmed and nobody looked at yet.
    pub(crate) runs_ahead: Arc<dyn RunAheadRepository>,
    pub(crate) narrations: Arc<dyn NarrationRepository>,
    pub(crate) transcribers: Vec<Arc<dyn SpeechTranscriber>>,
    pub(crate) exports: Arc<dyn ExportRepository>,
    /// A job for several videos works with each one's models.
    pub(crate) models: crate::video_models::ModelsOfVideos,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for ReviewHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload = ReviewPayload::parse(payload)?;
        match payload.kind()? {
            ReviewKind::Script => self.review_script(&payload, cx.id(), &cx.stop()),
            ReviewKind::Pictures => self.review_pictures(&payload, cx),
            ReviewKind::Clips => self.review_clips(&payload, cx),
            ReviewKind::Dossier => self.review_dossier(&payload, cx),
            ReviewKind::Narration => self.review_narration(&payload, cx),
            ReviewKind::PostTexts => self.review_posts(&payload, cx),
            ReviewKind::ScenePlan => self.review_scene_plan(&payload, cx),
        }
    }
}

impl ReviewHandler {
    /// Sends `request` once to the model that does the AI checks, paid and
    /// recorded as `call` on `project`.
    fn ask(
        &self,
        request: &TextRequest,
        call: &PlannedCall,
        project: VideoProjectId,
        job: JobId,
        stop: &Stop,
    ) -> Result<GeneratedText, JobFailure> {
        let (_checking, key) =
            crate::checker::start_checking(&self.costs.route.choice, &*self.secrets, self.owner)?;
        let paying = self.costs.paying_for_project(job, call, project)?;
        let generated = self
            .text
            .generate_until(&key, request, stop)
            .map_err(|failure| {
                // An answer that was lost or cut may still have been billed.
                self.costs
                    .record_failed_for_project(&failure, call, Some(job), project);
                JobFailure::new(
                    failure.kind.into(),
                    crate::text_choice::failed_detail(&failure),
                )
            });
        drop(paying);
        let generated = generated?;
        self.costs.record_for_project(
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: call.purpose,
                usage: generated.usage.into(),
                job: Some(job),
                reported: None,
            },
            project,
        );
        Ok(generated)
    }
}

/// An answer that is no review.
fn unreadable(provider: Provider, error: &impl std::fmt::Display) -> JobFailure {
    JobFailure::new(
        JobFailureKind::UnexpectedAnswer,
        format!("{}: {error}", crate::text_choice::provider_name(provider)),
    )
}

/// Puts back in `finding` the `<` its prompt wrote as data.
fn as_written(finding: &mut Finding) {
    for text in [&mut finding.what, &mut finding.why, &mut finding.mend] {
        *text = text.replace("&lt;", "<");
    }
}

/// Whether `request` asks for a review, for the fakes that answer it.
#[cfg(test)]
pub(crate) fn is_review(request: &bardo_domain::TextRequest) -> bool {
    script::is_review(request)
        || dossier::is_review(request)
        || pictures::is_picture_review(request)
        || clips::is_clip_review(request)
        || scene_plan::is_plan_review(request)
        || posts::is_review(request)
}

/// What a fake answers `request`, a review, when nobody said: nothing to
/// point out.
#[cfg(test)]
pub(crate) fn nothing_to_say(request: &bardo_domain::TextRequest) -> String {
    if dossier::is_review(request) {
        let every: Vec<u32> = (1..=200).collect();
        serde_json::json!({"findings": [], "held": every}).to_string()
    } else {
        r#"{"findings":[]}"#.to_owned()
    }
}

/// A finding as its stage shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingView {
    /// Its number in the review, to put it aside by.
    pub index: usize,
    /// Its place in the thing ([`bardo_domain::Finding::place`]).
    pub place: Option<usize>,
    /// The sentence of a script it is about, with its number from 1; `None`
    /// for one on the whole, or whose sentence does not exist.
    pub sentence: Option<(usize, String)>,
    pub kind: Option<FindingKind>,
    pub weight: FindingWeight,
    pub what: String,
    pub why: String,
    pub mend: String,
    /// What was heard there, and when, for a narration's.
    pub heard: Option<HeardAt>,
}

/// A review as its stage shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewView {
    /// What it read changed since.
    pub outdated: bool,
    pub open: Vec<FindingView>,
    /// Those the user put aside.
    pub dismissed: Vec<FindingView>,
    pub reviewed_at: SystemTime,
    pub model: String,
}

impl ReviewView {
    fn of(review: &ContentReview, subject: &str) -> Self {
        let (mut open, mut dismissed) = (Vec::new(), Vec::new());
        for (index, finding) in review.findings.iter().enumerate() {
            let view = FindingView {
                index,
                place: finding.place,
                sentence: finding
                    .place
                    .zip(review.sentence_of(finding))
                    .map(|(place, sentence)| (place + 1, sentence.to_owned())),
                kind: finding.kind,
                weight: finding.weight,
                what: finding.what.clone(),
                why: finding.why.clone(),
                mend: finding.mend.clone(),
                heard: finding.heard.clone(),
            };
            if finding.dismissed {
                dismissed.push(view);
            } else {
                open.push(view);
            }
        }
        Self {
            outdated: !review.reads(subject),
            open,
            dismissed,
            reviewed_at: review.reviewed_at,
            model: review.model.clone(),
        }
    }
}

/// One review's switch, as a video shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewSwitchView {
    pub kind: ReviewKind,
    /// The video's own answer; `None` follows its channel.
    pub own: Option<bool>,
    /// What its channel, or a loose video's settings, says.
    pub followed: bool,
}

/// Why an estimate that asks holds a review: nobody is there to answer.
fn held_by(estimate: &SpendEstimate) -> ReviewHeld {
    if estimate.cap.is_some() {
        ReviewHeld::Cap
    } else if estimate.over_budget().next().is_some() {
        ReviewHeld::Budget
    } else {
        ReviewHeld::NoPrice
    }
}

impl From<CheckHeld> for ReviewHeld {
    fn from(held: CheckHeld) -> Self {
        match held {
            CheckHeld::WriterKey
            | CheckHeld::Checker(CheckerError::WriterKey | CheckerError::MissingKey(_)) => {
                ReviewHeld::NoKey
            }
            CheckHeld::Checker(CheckerError::Gone(_)) => ReviewHeld::Gone,
        }
    }
}

impl Bardo {
    /// Which reviews run by themselves on `video`: its own answer, then its
    /// channel's (or what a loose video holds).
    pub(crate) fn reviews_on(
        &self,
        video: &VideoProject,
    ) -> Result<ReviewSwitches, RepositoryError> {
        let followed = self
            .video_details(video)?
            .map(|details| details.reviews())
            .unwrap_or_default();
        Ok(self.themes.own_reviews(video.id)?.over(followed))
    }

    /// The switches of the reviews this Bardo does, for `video`.
    pub fn review_switches(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<ReviewSwitchView>, RepositoryError> {
        let Some(project) = self.themes.project(video)? else {
            return Ok(Vec::new());
        };
        let followed = self
            .video_details(&project)?
            .map(|details| details.reviews())
            .unwrap_or_default();
        let own = self.themes.own_reviews(video)?;
        Ok(ReviewKind::BUILT
            .into_iter()
            .map(|kind| ReviewSwitchView {
                kind,
                own: own.get(kind),
                followed: followed.is_on(kind),
            })
            .collect())
    }

    /// Has `video` answer for itself whether the review of `kind` runs by
    /// itself, or follow its channel with `None`.
    pub fn set_video_review(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
        on: Option<bool>,
    ) -> Result<(), RepositoryError> {
        let own: OwnReviewSwitches = self.themes.own_reviews(video)?;
        self.themes.set_own_reviews(video, own.with(kind, on))
    }

    /// The latest review job of `kind` of the video.
    fn latest_review_job(&self, project: VideoProjectId, kind: ReviewKind) -> Option<Job> {
        self.jobs()
            .into_iter()
            .rev()
            .find(|job| ReviewPayload::of(job).is_some_and(|payload| payload.covers(project, kind)))
    }

    /// Whether a review of `kind` of the video is at work, by itself or
    /// with other videos'.
    pub(crate) fn review_busy(&self, project: VideoProjectId, kind: ReviewKind) -> bool {
        self.jobs().iter().any(|job| {
            job.kind() == JobKind::ContentReview
                && self.at_work(job)
                && ReviewPayload::of(job).is_some_and(|payload| payload.covers(project, kind))
        })
    }

    /// Whether `job`, a review of several videos, would run beside a review
    /// of one of them; `None` for any other job.
    pub(crate) fn review_beside_another(&self, job: &Job) -> Option<bool> {
        let payload = ReviewPayload::of(job)?;
        let kind = payload.kind().ok()?;
        Some(match payload.project_id() {
            Ok(video) => self.review_busy(video, kind),
            Err(_) => payload
                .posts
                .iter()
                .filter_map(posts::PostsOrder::video)
                .any(|video| self.review_busy(video, kind)),
        })
    }

    /// The review call that joins the estimate of the work it follows;
    /// `None` while its switch is off, or while nobody could do it: that is
    /// said once the work ends, and holds nothing.
    pub(crate) fn follows(
        &self,
        video: &VideoProject,
        kind: ReviewKind,
    ) -> Result<bool, RepositoryError> {
        Ok(self.reviews_on(video)?.is_on(kind) && self.review_lacks(video.id, kind)?.is_none())
    }

    /// Why nobody can do a review of `kind` of `video` that sends
    /// something: a narration is heard by the transcription provider, and
    /// the rest is read by the model that does the AI checks.
    fn review_lacks(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
    ) -> Result<Option<ReviewHeld>, RepositoryError> {
        Ok(match kind {
            ReviewKind::Narration => (!self.hearing_ready(video)?).then_some(ReviewHeld::NoKey),
            _ => self
                .checker_ready(self.payer_of(video)?)
                .err()
                .map(ReviewHeld::from),
        })
    }

    /// Notes that a review of `kind` is due once job `after` ends, when its
    /// switch is on. It takes the place of the video's earlier note of
    /// that kind: of any for a script, of one that did not start for
    /// pictures and clips.
    pub(crate) fn note_due_review(
        &self,
        video: &VideoProject,
        kind: ReviewKind,
        after: JobId,
        consent: BudgetConsent,
    ) -> Result<(), RepositoryError> {
        // Another script takes the place of the one before, while pictures
        // and clips made apart are read apart.
        if matches!(kind, ReviewKind::Pictures | ReviewKind::Clips) {
            self.forget_held_reviews(video.id, kind)?;
        } else {
            self.forget_due_reviews(video.id, kind)?;
        }
        if !self.reviews_on(video)?.is_on(kind) {
            return Ok(());
        }
        self.reviews.save_due_review(&DueReview {
            after,
            kind,
            project: video.id,
            confirmed: consent == BudgetConsent::Confirmed,
            held: None,
        })
    }

    /// Lets go of what is noted of the video's reviews of `kind`: another
    /// takes their place.
    fn forget_due_reviews(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
    ) -> Result<(), RepositoryError> {
        self.forget_reviews(video, kind, |_| true)
    }

    /// Lets go of those that did not start: the user has one made.
    fn forget_held_reviews(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
    ) -> Result<(), RepositoryError> {
        self.forget_reviews(video, kind, |due| due.held.is_some())
    }

    fn forget_reviews(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
        which: impl Fn(&DueReview) -> bool,
    ) -> Result<(), RepositoryError> {
        for due in self.reviews.due_reviews()? {
            if due.project == video && due.kind == kind && which(&due) {
                self.reviews.drop_due_review(due.after, due.kind)?;
            }
        }
        Ok(())
    }

    /// Whether job `after` ends in a review of `kind` still to be paid for.
    pub(crate) fn review_due_after(&self, after: JobId, kind: ReviewKind) -> bool {
        self.reviews.due_reviews().is_ok_and(|due| {
            due.iter()
                .any(|due| due.after == after && due.kind == kind && due.held.is_none())
        })
    }

    /// The review that was to follow the video's latest work of `kind` and
    /// did not start: why, and the work it was to follow.
    fn review_held(
        &self,
        video: VideoProjectId,
        kind: ReviewKind,
    ) -> Result<Option<(ReviewHeld, JobId)>, RepositoryError> {
        Ok(self
            .reviews
            .due_reviews()?
            .into_iter()
            .find(|due| due.project == video && due.kind == kind)
            .and_then(|due| Some((due.held?, due.after))))
    }

    /// Starts the reviews whose work ended: call it when Bardo opens and
    /// whenever a job ends. One whose work failed or was stopped waits for
    /// it to be run again; one that would pass the video's cap or a budget,
    /// or that nobody can do, does not start and keeps why. Whether
    /// anything changed.
    pub fn start_due_reviews(&self) -> bool {
        let due = match self.reviews.due_reviews() {
            Ok(due) => due,
            Err(error) => {
                tracing::warn!(%error, "could not read the reviews that are due");
                return false;
            }
        };
        let due: Vec<DueReview> = due.into_iter().filter(|due| due.held.is_none()).collect();
        if due.is_empty() {
            return false;
        }
        let jobs = self.jobs();
        // One queued as Bardo closed has its job and its note still.
        let followed: HashSet<String> = jobs
            .iter()
            .filter_map(|job| Some((ReviewPayload::of(job)?.after?, job)))
            .map(|(after, _)| after)
            .collect();
        let mut moved = false;
        for due in due {
            let work = jobs.iter().find(|job| job.id() == due.after);
            let ended = match work {
                Some(work) if self.at_work(work) || work.state() != JobState::Done => continue,
                Some(_) => !followed.contains(&due.after.to_string()),
                None => false,
            };
            // One is at work already, perhaps on this very text: it is
            // looked at again once that one ends, so no text is paid twice.
            if ended && self.review_busy(due.project, due.kind) {
                continue;
            }
            let done = if ended {
                self.start_due(&due)
            } else {
                self.reviews.drop_due_review(due.after, due.kind)
            };
            match done {
                Ok(()) => moved = true,
                Err(error) => {
                    tracing::warn!(%error, video = %due.project, "could not start a review");
                }
            }
        }
        moved
    }

    /// Starts one, or says why it does not.
    fn start_due(&self, due: &DueReview) -> Result<(), RepositoryError> {
        let _writing = self.writing_for(due.project);
        let drop = || self.reviews.drop_due_review(due.after, due.kind);
        let Some(video) = self.themes.project(due.project)? else {
            return drop();
        };
        // Turned off meanwhile.
        if !self.reviews_on(&video)?.is_on(due.kind) {
            return drop();
        }
        let Some((mut payload, calls)) = (match due.kind {
            ReviewKind::Script => self
                .script_review_after(&video, due.after)?
                .map(|(payload, call)| (payload, vec![call])),
            ReviewKind::Dossier => self.dossier_review_after(&video, due.after)?,
            ReviewKind::Pictures => self.picture_review_after(&video, due.after)?,
            ReviewKind::Clips => self.clip_review_after(&video, due.after)?,
            ReviewKind::Narration => self.narration_review_after(&video, due.after)?,
            ReviewKind::PostTexts => self
                .posts_review_after(&video, due.after)?
                .map(|(payload, call)| (payload, vec![call])),
            ReviewKind::ScenePlan => self.plan_review_after(&video, due.after)?,
        }) else {
            return drop();
        };
        let hold = |held| {
            self.reviews.save_due_review(&DueReview {
                held: Some(held),
                ..due.clone()
            })
        };
        // One that sends nothing lacks nothing.
        if !calls.is_empty() {
            if let Some(held) = self.review_lacks(video.id, due.kind)? {
                return hold(held);
            }
            let consent = if due.confirmed {
                BudgetConsent::Confirmed
            } else {
                BudgetConsent::Ask
            };
            if let Err(estimate) = self.check_video_budget(video.id, &calls, consent)? {
                return hold(held_by(&estimate));
            }
        }
        payload.after = Some(due.after.to_string());
        self.queue_review(&payload)?;
        drop()
    }

    fn queue_review(&self, payload: &ReviewPayload) -> Result<JobId, RepositoryError> {
        self.jobs.enqueue(Job::new(
            self.profile.id,
            JobKind::ContentReview,
            serde_json::to_string(payload).expect("a review payload serializes"),
        ))
    }

    /// The calls a review of several videos run again still pays for, each
    /// with its video; `None` for any other job.
    pub(crate) fn reviews_of_videos_left(
        &self,
        job: &Job,
    ) -> Option<Vec<(VideoProjectId, PlannedCall)>> {
        ReviewPayload::of(job).filter(|payload| payload.project.is_none())?;
        self.posts_review_left(job)
    }

    /// What a job is called in the list of jobs: its kind's name, or for an
    /// AI review the name its stage gives it, since each reads another
    /// thing, and for a pose sheet the step it draws.
    pub fn job_name(&self, job: &Job) -> Text {
        let kind = ReviewPayload::of(job).and_then(|payload| payload.kind().ok());
        match kind {
            Some(ReviewKind::Script) => Text::ScriptReviewTitle,
            Some(ReviewKind::Pictures) => Text::PictureReviewTitle,
            Some(ReviewKind::Clips) => Text::ClipReviewTitle,
            Some(ReviewKind::ScenePlan) => Text::PlanReviewTitle,
            Some(ReviewKind::Dossier) => Text::DossierReviewTitle,
            Some(ReviewKind::Narration) => Text::NarrationCheckTitle,
            Some(ReviewKind::PostTexts) => Text::PostReviewTitle,
            None => self
                .pose_job_name(job)
                .or_else(|| crate::dossier_research::job_name(job))
                .unwrap_or(Text::JobKindName(job.kind())),
        }
    }

    /// The calls a review job run again still pays for, if any.
    pub(crate) fn review_call_left(&self, job: &Job) -> Option<(VideoProjectId, Vec<PlannedCall>)> {
        let payload = ReviewPayload::of(job)?;
        let project = payload.project_id().ok()?;
        let calls = match payload.kind().ok()? {
            ReviewKind::Script => vec![self.script_review_left(&payload, project, job.id())?],
            ReviewKind::Dossier => self.dossier_review_left(&payload, project, job.id())?,
            ReviewKind::Pictures => self.picture_review_left(&payload, project, job.id())?,
            ReviewKind::Clips => self.clip_review_left(&payload, project, job.id())?,
            ReviewKind::Narration => self.narration_review_left(&payload, project)?,
            ReviewKind::PostTexts => vec![self.posts_review_left(job)?.pop()?.1],
            ReviewKind::ScenePlan => self.plan_review_left(&payload, project, job.id())?,
        };
        Some((project, calls))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod posts_tests;
