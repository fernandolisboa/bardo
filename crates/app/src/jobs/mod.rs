//! Job use cases: start, cancel and retry jobs, and group them for the jobs
//! panel. The queue itself lives in `queue`.

mod countdown;
mod kept;
mod queue;
pub(crate) mod work;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{Job, JobCost, JobFailureKind, JobId, JobKind, JobState, RepositoryError};

pub use countdown::TestJob;
pub(crate) use kept::{Keeps, Kept};
pub use queue::{JobActionError, JobContext, JobHandler, JobSettings};
pub(crate) use queue::{JobGate, JobQueue, PaidCallLog, Runner, running_ahead};
pub(crate) use work::Work;

use crate::backup::{BackupHandler, RestoreHandler};
use crate::chapters::ChaptersHandler;
use crate::clips::ClipHandler;
use crate::cut_suggestions::CutSuggestionHandler;
use crate::export::{ExportHandler, MetadataHandler};
use crate::localization::LocalizationHandler;
use crate::music_prompts::MusicPromptHandler;
use crate::music_tracks::MusicHandler;
use crate::narration_import::NarrationImportHandler;
use crate::narrations::NarrationHandler;
use crate::persona_looks::PersonaLookHandler;
use crate::production::StepMakes;
use crate::proxies::ProxyHandler;
use crate::publications::MetricsSyncHandler;
use crate::render::RenderHandler;
use crate::research::NicheResearchHandler;
use crate::scenes::SceneHandler;
use crate::scripts::ScriptHandler;
use crate::themes::ThemeHandler;
use crate::thumbnails::ThumbnailHandler;
use crate::uploads::UploadHandler;
use crate::{AppError, Bardo, BudgetConsent, SpendEstimate, Text};

/// Why an attempt failed, for a place that can show it while `job`, the one
/// it is from, still tries again by itself. It says so only then: once the
/// job failed for good, trying again is the user's.
pub fn job_failure(kind: JobFailureKind, job: Option<&Job>) -> Text {
    let retrying = job.is_some_and(|job| {
        job.is_retrying() && job.failure().is_some_and(|failure| failure.kind == kind)
    });
    match kind {
        JobFailureKind::ProviderUnavailable if retrying => Text::JobRetryingUnreachable,
        kind => Text::JobFailureKindName(kind),
    }
}

/// The handlers of the job kinds Bardo ships, as `Bardo::open` builds them.
pub(crate) struct BuiltInHandlers {
    pub(crate) research: NicheResearchHandler,
    pub(crate) themes: ThemeHandler,
    pub(crate) scripts: ScriptHandler,
    pub(crate) reviews: crate::content_review::ReviewHandler,
    pub(crate) localizations: LocalizationHandler,
    pub(crate) narrations: NarrationHandler,
    pub(crate) imports: NarrationImportHandler,
    pub(crate) captures: crate::captures::CaptureHandler,
    pub(crate) analyses: crate::take_analysis::TakeAnalysisHandler,
    pub(crate) controls: crate::control_videos::ControlVideoHandler,
    pub(crate) take_prompts: crate::performed_takes::TakePromptHandler,
    pub(crate) performed: crate::performed_takes::PerformedTakeHandler,
    pub(crate) staging: crate::performed_takes::StagingCleanupHandler,
    pub(crate) framing: crate::look_framing::LookFramingHandler,
    pub(crate) still_depths: crate::still_depths::StillDepthHandler,
    pub(crate) scenes: SceneHandler,
    pub(crate) clips: ClipHandler,
    pub(crate) bridges: crate::bridges::BridgeHandler,
    pub(crate) proxies: ProxyHandler,
    pub(crate) music_prompts: MusicPromptHandler,
    pub(crate) music: MusicHandler,
    pub(crate) thumbnails: ThumbnailHandler,
    pub(crate) looks: PersonaLookHandler,
    pub(crate) sheets: crate::product_sheets::ProductSheetHandler,
    pub(crate) learnings: crate::style_learning::StyleLearningHandler,
    pub(crate) concepts: crate::product_concepts::ProductConceptHandler,
    pub(crate) cutouts: crate::product_cutouts::ProductCutoutHandler,
    pub(crate) scene_chats: crate::scene_chat::SceneChatHandler,
    pub(crate) help: crate::help::HelpQuestionHandler,
    pub(crate) dossier_research: crate::dossier_research::DossierResearchHandler,
    pub(crate) ad_angles: crate::ad_angles::AdAngleHandler,
    pub(crate) chapters: ChaptersHandler,
    pub(crate) renders: RenderHandler,
    pub(crate) metadata: MetadataHandler,
    pub(crate) exports: ExportHandler,
    pub(crate) placements: crate::placements::PlacementHandler,
    pub(crate) metrics: MetricsSyncHandler,
    pub(crate) cuts: CutSuggestionHandler,
    pub(crate) uploads: UploadHandler,
    pub(crate) backups: BackupHandler,
    pub(crate) restores: RestoreHandler,
    pub(crate) updates: crate::updates::UpdateDownloadHandler,
    pub(crate) move_media: crate::folders::MoveMediaHandler,
    pub(crate) pack_media: crate::removal::PackMediaHandler,
    pub(crate) world_pictures: crate::world::WorldPictureHandler,
    pub(crate) pose_sheets: crate::pose_sheets::PoseSheetHandler,
    pub(crate) project_exports: crate::packages::ProjectExportHandler,
    pub(crate) project_imports: crate::packages::ProjectImportHandler,
    pub(crate) media_search: crate::media_pool::MediaSearchHandler,
    pub(crate) media_download: crate::media_pool::MediaDownloadHandler,
    pub(crate) media_review: crate::media_review::MediaReviewHandler,
    pub(crate) motion_guides: crate::motion_guides::MotionGuideHandler,
    pub(crate) scene_guides: crate::scene_guides::SceneGuideHandler,
    pub(crate) scene_writings: crate::custom_scenes::WritingHandler,
    pub(crate) three_d_writings: crate::custom_scenes::WritingHandler,
    pub(crate) filmings: crate::custom_scenes::FilmingHandler,
    pub(crate) three_d_drawings: crate::three_d::DrawingHandler,
    pub(crate) three_d_setups: crate::three_d::SetupHandler,
    pub(crate) three_d_names: crate::three_d::NamesHandler,
    pub(crate) readings: Arc<crate::readings::ReadingHandler>,
    pub(crate) highlights: crate::highlights::FindingHandler,
    pub(crate) makings: crate::highlight_videos::MakingHandler,
    pub(crate) voices: crate::highlight_voices::VoiceHandler,
    pub(crate) narrated_parts: crate::narrated_parts::PartHandler,
    pub(crate) caption_translations: crate::caption_translations::TranslationHandler,
    pub(crate) soundtracks: crate::soundtracks::SoundtrackHandler,
}

/// The handler of every job kind Bardo ships.
pub(crate) fn built_in_handlers(
    built_in: BuiltInHandlers,
) -> HashMap<JobKind, Arc<dyn JobHandler>> {
    let BuiltInHandlers {
        research,
        themes,
        scripts,
        reviews,
        localizations,
        narrations,
        imports,
        captures,
        analyses,
        controls,
        take_prompts,
        performed,
        staging,
        framing,
        still_depths,
        scenes,
        clips,
        bridges,
        proxies,
        music_prompts,
        music,
        thumbnails,
        looks,
        sheets,
        learnings,
        concepts,
        cutouts,
        scene_chats,
        help,
        dossier_research,
        ad_angles,
        chapters,
        renders,
        metadata,
        exports,
        placements,
        metrics,
        cuts,
        uploads,
        backups,
        restores,
        updates,
        move_media,
        pack_media,
        world_pictures,
        pose_sheets,
        project_exports,
        project_imports,
        media_search,
        media_download,
        media_review,
        motion_guides,
        scene_guides,
        scene_writings,
        three_d_writings,
        filmings,
        three_d_drawings,
        three_d_setups,
        three_d_names,
        readings,
        highlights,
        makings,
        voices,
        narrated_parts,
        caption_translations,
        soundtracks,
    } = built_in;
    let themes = Arc::new(themes);
    let mut handlers: HashMap<JobKind, Arc<dyn JobHandler>> = HashMap::new();
    handlers.insert(JobKind::Countdown, Arc::new(countdown::Countdown));
    handlers.insert(JobKind::NicheResearch, Arc::new(research));
    handlers.insert(JobKind::ThemeSuggestion, Arc::clone(&themes) as _);
    handlers.insert(JobKind::ThemeRanking, themes);
    let scripts = Arc::new(scripts);
    handlers.insert(JobKind::ScriptGeneration, Arc::clone(&scripts) as _);
    handlers.insert(JobKind::ClaimsCheck, Arc::clone(&scripts) as _);
    handlers.insert(JobKind::DossierCheck, scripts);
    handlers.insert(JobKind::ContentReview, Arc::new(reviews));
    handlers.insert(JobKind::Localization, Arc::new(localizations));
    handlers.insert(JobKind::Narration, Arc::new(narrations));
    handlers.insert(JobKind::NarrationImport, Arc::new(imports));
    handlers.insert(JobKind::Capture, Arc::new(captures));
    handlers.insert(JobKind::TakeAnalysis, Arc::new(analyses));
    handlers.insert(JobKind::ControlVideo, Arc::new(controls));
    handlers.insert(JobKind::TakePrompt, Arc::new(take_prompts));
    handlers.insert(JobKind::PerformedTake, Arc::new(performed));
    handlers.insert(JobKind::StagingCleanup, Arc::new(staging));
    handlers.insert(JobKind::LookFraming, Arc::new(framing));
    let scenes = Arc::new(scenes);
    handlers.insert(JobKind::ScenePlan, Arc::clone(&scenes) as _);
    handlers.insert(JobKind::SceneImages, Arc::clone(&scenes) as _);
    handlers.insert(JobKind::ShotBackdrop, scenes);
    handlers.insert(JobKind::SceneClips, Arc::new(clips));
    handlers.insert(JobKind::BridgeClip, Arc::new(bridges));
    handlers.insert(JobKind::Proxies, Arc::new(proxies));
    handlers.insert(JobKind::StillDepth, Arc::new(still_depths));
    handlers.insert(JobKind::MusicPrompt, Arc::new(music_prompts));
    handlers.insert(JobKind::Music, Arc::new(music));
    let thumbnails = Arc::new(thumbnails);
    handlers.insert(JobKind::Thumbnail, Arc::clone(&thumbnails) as _);
    handlers.insert(JobKind::ThumbnailImage, thumbnails);
    handlers.insert(JobKind::PersonaLook, Arc::new(looks));
    handlers.insert(JobKind::ProductResearch, Arc::new(sheets));
    handlers.insert(JobKind::StyleLearning, Arc::new(learnings));
    handlers.insert(JobKind::ProductConcept, Arc::new(concepts));
    handlers.insert(JobKind::ProductCutout, Arc::new(cutouts));
    handlers.insert(JobKind::SceneChat, Arc::new(scene_chats));
    handlers.insert(JobKind::HelpQuestion, Arc::new(help));
    handlers.insert(JobKind::DossierResearch, Arc::new(dossier_research));
    let ad_angles = Arc::new(ad_angles);
    handlers.insert(JobKind::AdAngleSuggestion, Arc::clone(&ad_angles) as _);
    handlers.insert(JobKind::AdAngleRanking, ad_angles);
    handlers.insert(JobKind::Chapters, Arc::new(chapters));
    handlers.insert(JobKind::Render, Arc::new(renders));
    handlers.insert(JobKind::Metadata, Arc::new(metadata));
    handlers.insert(JobKind::Export, Arc::new(exports));
    handlers.insert(JobKind::PlacementExport, Arc::new(placements));
    handlers.insert(JobKind::MetricsSync, Arc::new(metrics));
    handlers.insert(JobKind::CutSuggestions, Arc::new(cuts));
    handlers.insert(JobKind::Upload, Arc::new(uploads));
    handlers.insert(JobKind::Backup, Arc::new(backups));
    handlers.insert(JobKind::Restore, Arc::new(restores));
    handlers.insert(JobKind::UpdateDownload, Arc::new(updates));
    handlers.insert(JobKind::MoveMedia, Arc::new(move_media));
    handlers.insert(JobKind::UnpackMedia, Arc::new(pack_media.unpacking()));
    handlers.insert(JobKind::PackMedia, Arc::new(pack_media));
    handlers.insert(JobKind::WorldPicture, Arc::new(world_pictures));
    handlers.insert(JobKind::PoseSheet, Arc::new(pose_sheets));
    handlers.insert(JobKind::ProjectExport, Arc::new(project_exports));
    handlers.insert(JobKind::ProjectImport, Arc::new(project_imports));
    handlers.insert(JobKind::MediaSearch, Arc::new(media_search));
    handlers.insert(JobKind::MediaDownload, Arc::new(media_download));
    handlers.insert(JobKind::MediaReview, Arc::new(media_review));
    handlers.insert(JobKind::MotionGuide, Arc::new(motion_guides));
    handlers.insert(JobKind::SceneGuide, Arc::new(scene_guides));
    handlers.insert(JobKind::SceneWriting, Arc::new(scene_writings));
    handlers.insert(JobKind::ThreeDWriting, Arc::new(three_d_writings));
    handlers.insert(JobKind::Filming, Arc::new(filmings));
    handlers.insert(JobKind::ThreeDDrawing, Arc::new(three_d_drawings));
    handlers.insert(JobKind::ThreeDSetup, Arc::new(three_d_setups));
    handlers.insert(JobKind::ThreeDNames, Arc::new(three_d_names));
    handlers.insert(JobKind::SourceReading, readings);
    handlers.insert(JobKind::HighlightFinding, Arc::new(highlights));
    handlers.insert(JobKind::HighlightMaking, Arc::new(makings));
    handlers.insert(JobKind::HighlightVoice, Arc::new(voices));
    handlers.insert(JobKind::NarratedPart, Arc::new(narrated_parts));
    handlers.insert(JobKind::CaptionTranslation, Arc::new(caption_translations));
    handlers.insert(JobKind::Soundtrack, Arc::new(soundtracks));
    handlers
}

/// What a retried job's calls are checked against before it runs.
enum PaidAgainst {
    /// The provider's budget alone, for work of this project (or none).
    Budget(Option<bardo_domain::ProjectId>),
    /// The budget and the video's cap.
    Video(bardo_domain::VideoProjectId),
}

/// How long after a plan limit's reset time a job waiting for it starts.
const RESET_MARGIN: std::time::Duration = std::time::Duration::from_secs(60);

/// What a failed job that a Claude limit stopped offers (#549).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClaudeRouteOffer {
    /// The other route, for this job only, when it can write now: a
    /// saved key, or a Claude Code whose check did not fail.
    pub other: Option<bardo_domain::ClaudeRoute>,
    /// What the job would cost on the key, when Bardo can tell before it
    /// runs.
    pub price: Option<bardo_domain::Money>,
    /// When the plan's limit resets, when the failure says and it is
    /// still ahead.
    pub resets_at: Option<std::time::SystemTime>,
    /// Whether waiting for the reset helps: a plan limit, not a plan out
    /// of included usage or a key out of credits.
    pub waits_for_reset: bool,
    /// The plan the offer is about (#572): the Claude plan, or the ChatGPT
    /// plan for a job OpenAI's route stopped.
    pub plan: bardo_domain::Provider,
    /// A job the ChatGPT plan refused because Bardo worked on its own:
    /// *Allow it* lets Bardo use the plan on its own and runs it again.
    pub allow_on_its_own: bool,
    /// Where the plan's usage is shown, for a ChatGPT plan limit: OpenAI
    /// gives no reset time, so the job points there instead.
    pub usage_page: Option<&'static str>,
}

impl JobActionError {
    /// What the jobs panel says when cancel or retry did not happen.
    pub fn message(&self) -> Text {
        match self {
            JobActionError::Elsewhere => Text::JobRunsElsewhere,
            JobActionError::Busy => Text::RestoreWaitsForJobs,
            JobActionError::Superseded => Text::JobSuperseded,
            JobActionError::HighlightsMovedOn => Text::JobHighlightsMovedOn,
            JobActionError::PosesMovedOn => Text::JobPosesMovedOn,
            JobActionError::Restyled => Text::JobRestyled,
            JobActionError::ScenesMovedOn => Text::JobScenesMovedOn,
            JobActionError::ScenesTaken => Text::JobScenesTaken,
            JobActionError::TakeFromItsPage => Text::JobTakeFromItsPage,
            JobActionError::NarrationBusy => Text::JobNarrationBusy,
            JobActionError::ScenesBusy => Text::JobScenesBusy,
            JobActionError::SameWork => Text::JobSameWork,
            JobActionError::AsksFirst => Text::JobAsksFirst,
            JobActionError::OverBudget(_) => Text::JobOverBudget,
            _ => Text::JobNotUpdated,
        }
    }
}

/// Jobs as the panel shows them: what runs, what waits, what needs the
/// user, and what is over.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JobGroups {
    /// Oldest first.
    pub running: Vec<Job>,
    /// Next to start first, including jobs waiting to retry.
    pub queued: Vec<Job>,
    /// Oldest first.
    pub failed: Vec<Job>,
    /// Done and cancelled, newest first.
    pub finished: Vec<Job>,
}

impl JobGroups {
    pub fn group(jobs: Vec<Job>) -> Self {
        let mut groups = Self::default();
        for job in jobs {
            match job.state() {
                JobState::Running => groups.running.push(job),
                JobState::Queued => groups.queued.push(job),
                JobState::Failed => groups.failed.push(job),
                JobState::Cancelled | JobState::Done => groups.finished.push(job),
            }
        }
        groups.finished.reverse();
        groups
    }

    /// Jobs still working or waiting to.
    pub fn active(&self) -> usize {
        self.running.len() + self.queued.len()
    }

    pub fn is_empty(&self) -> bool {
        self.active() + self.failed.len() + self.finished.len() == 0
    }
}

/// How a job ended, for its row (#880).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobEnd {
    pub at: SystemTime,
    /// What its paid calls cost; `None` when it made none.
    pub cost: Option<JobCost>,
}

impl Bardo {
    /// When each job that ended did, and what it cost. Reads the database:
    /// a view reads it again when a job ends, not at every step of one.
    pub fn job_ends(&self) -> HashMap<JobId, JobEnd> {
        let read = || {
            let costs = self.cost_book.costs.job_costs(self.profile.id)?;
            let ends = self.jobs.ended()?;
            Ok::<_, RepositoryError>(
                ends.into_iter()
                    .map(|(id, at)| {
                        let cost = costs.get(&id).copied();
                        (id, JobEnd { at, cost })
                    })
                    .collect(),
            )
        };
        read().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read when jobs ended");
            HashMap::new()
        })
    }

    /// "Ended Sun, October 4, 6:00 PM · $0.21": a job that paid nothing
    /// says when alone.
    pub fn job_end_text(&self, end: &JobEnd) -> String {
        let when = self.text_with(Text::JobEnded, &[("when", &self.short_time_text(end.at))]);
        let cost = match end.cost {
            Some(JobCost { amount, unpriced }) if !amount.is_zero() => {
                let amount = self.money(amount);
                if unpriced {
                    self.text_with(Text::EstimateUnpriced, &[("line", &amount)])
                } else {
                    amount
                }
            }
            Some(JobCost { unpriced: true, .. }) => self.text(Text::JobCostUnknown).into_owned(),
            _ => return when,
        };
        format!("{when} · {cost}")
    }

    /// Every job of the profile, as of now.
    pub fn jobs(&self) -> Vec<Job> {
        self.jobs.jobs()
    }

    pub fn job_groups(&self) -> JobGroups {
        JobGroups::group(self.jobs())
    }

    /// The jobs `filter` keeps, grouped as the panel shows them.
    pub fn job_groups_for(&self, filter: crate::ProjectFilter) -> JobGroups {
        JobGroups::group(
            self.jobs()
                .into_iter()
                .filter(|job| filter.keeps(job.origin().project))
                .collect(),
        )
    }

    /// Grows whenever any job changes, so a view can poll it cheaply and
    /// re-read `jobs` only when it moved.
    pub fn jobs_revision(&self) -> u64 {
        self.jobs.revision()
    }

    pub fn job_settings(&self) -> JobSettings {
        self.jobs.settings()
    }

    /// Whether the other Bardo process (the background agent, from the
    /// app) runs the job now; it shows the progress of its last
    /// checkpoint, and cancel and retry wait until it ends.
    pub fn job_runs_elsewhere(&self, id: JobId) -> bool {
        self.jobs.held_elsewhere(id)
    }

    /// Whether this process still runs the job's handler: after a cancel
    /// the job reads cancelled at once, and its handler may still be
    /// stopping (a render removing its partial file, say).
    pub fn job_runs_here(&self, id: JobId) -> bool {
        self.jobs.runs_here(id)
    }

    /// Looks at the job queue from a test, also after the app is dropped.
    #[cfg(test)]
    pub(crate) fn queue_probe(&self) -> queue::QueueProbe {
        self.jobs.probe()
    }

    pub fn start_test_job(&self, job: TestJob) -> Result<JobId, AppError> {
        let job = Job::new(self.profile.id, JobKind::Countdown, job.payload());
        Ok(self.jobs.enqueue(job)?)
    }

    pub fn cancel_job(&self, id: JobId) -> Result<(), JobActionError> {
        self.jobs.cancel(id)
    }

    /// Queues a failed or cancelled job again; it resumes from its last
    /// checkpoint. An image or clip job with scenes still to pay for asks
    /// first when those would reach a budget or pass the video's cap, or
    /// have no price (`JobActionError::OverBudget`); so does a product's
    /// sheet job with a call still to pay for, and a script job or claims
    /// check with its script or its check still to pay for.
    pub fn retry_job(&self, id: JobId) -> Result<(), JobActionError> {
        self.retry_job_with(id, BudgetConsent::Ask)
    }

    /// `retry_job`, with the user's answer to what it asked.
    pub fn retry_job_with(&self, id: JobId, consent: BudgetConsent) -> Result<(), JobActionError> {
        self.retry_job_at(id, consent, None)
    }

    /// What a failed job that a Claude limit stopped offers (#549,
    /// ADR-0060 §4): the other Claude route for this job only, when that
    /// route can write, and for a plan limit that named its reset, trying
    /// again after it. `None` for any other job.
    pub fn claude_route_offer(&self, job: &Job) -> Option<ClaudeRouteOffer> {
        let failure = job.failure().filter(|_| job.state() == JobState::Failed)?;
        let other = failure.kind.other_route()?;
        let _writing = self.writing_for_job(job);
        if failure.kind.is_openai_route() {
            return self.openai_route_offer(job, failure.kind, other);
        }
        if failure.kind.is_google_route() {
            return self.google_route_offer(job, failure, other);
        }
        // The other Claude route does nothing for a job Claude has no part
        // left in (#570, #787).
        if !self.takes_part(job, bardo_domain::TextProvider::Claude) {
            return None;
        }
        let project = job.origin().project;
        let other_can_write = match other {
            // A key of the user's, not the plan standing in for one.
            bardo_domain::ClaudeRoute::ApiKey => matches!(
                self.saved_key_state_for(project, bardo_domain::Provider::Claude),
                crate::KeyState::Saved { .. }
            ),
            // A Claude Code in use whose check did not fail: one not
            // checked in this session is checked before it writes.
            // Nor while the job still has research on the web to pay for:
            // it stays on the used-up key whatever the route (#550).
            bardo_domain::ClaudeRoute::Plan => {
                let plan = self.claude_plan();
                plan.in_use.is_some()
                    && !plan.chosen_missing
                    && plan.outcome.as_ref().is_none_or(|outcome| outcome.passed())
                    && !self
                        .retry_calls_left(job)
                        .is_some_and(|(_, calls, _)| research_left(&calls))
            }
        };
        let price = (other_can_write && other == bardo_domain::ClaudeRoute::ApiKey)
            .then(|| {
                let (_, calls, _) = self.retry_calls_left(job)?;
                let _on_key = self.on_route(job.id(), bardo_domain::TextProvider::Claude, other);
                match self.cost_book.price(&calls) {
                    Ok((amount, false)) => Some(amount),
                    _ => None,
                }
            })
            .flatten();
        Some(ClaudeRouteOffer {
            other: other_can_write.then_some(other),
            price,
            resets_at: failure
                .resets_at()
                .filter(|at| *at > std::time::SystemTime::now()),
            waits_for_reset: failure.kind == bardo_domain::JobFailureKind::PlanLimit,
            plan: bardo_domain::Provider::ClaudePlan,
            allow_on_its_own: false,
            usage_page: None,
        })
    }

    /// What a failed job that the OpenAI route stopped offers (#572): the
    /// other OpenAI route for this job only, when it can write, with the
    /// key's price; for a job refused because Bardo worked on its own,
    /// also *Allow it*. Only while OpenAI writes and the ChatGPT plan is
    /// offered.
    fn openai_route_offer(
        &self,
        job: &Job,
        kind: bardo_domain::JobFailureKind,
        other: bardo_domain::ClaudeRoute,
    ) -> Option<ClaudeRouteOffer> {
        use bardo_domain::{ClaudeRoute, JobFailureKind, Provider, TextProvider};
        if !self.claude_route.chatgpt_offered() || !self.takes_part(job, TextProvider::OpenAi) {
            return None;
        }
        let project = job.origin().project;
        let other_can_write = match other {
            ClaudeRoute::ApiKey => matches!(
                self.saved_key_state_for(project, Provider::OpenAi),
                crate::KeyState::Saved { .. }
            ),
            // A plan signed in; and, as for Claude's, not while the job
            // still has research on the web to pay for on the key.
            ClaudeRoute::Plan => {
                self.chatgpt_plan_signed_in()
                    && !self
                        .retry_calls_left(job)
                        .is_some_and(|(_, calls, _)| research_left(&calls))
            }
        };
        let price = (other_can_write && other == ClaudeRoute::ApiKey)
            .then(|| {
                let (_, calls, _) = self.retry_calls_left(job)?;
                let _on_key = self.on_route(job.id(), TextProvider::OpenAi, other);
                match self.cost_book.price(&calls) {
                    Ok((amount, false)) => Some(amount),
                    _ => None,
                }
            })
            .flatten();
        Some(ClaudeRouteOffer {
            other: other_can_write.then_some(other),
            price,
            resets_at: None,
            waits_for_reset: false,
            plan: Provider::ChatGptPlan,
            allow_on_its_own: kind == JobFailureKind::ChatGptPlanNotOnItsOwn,
            usage_page: (kind == JobFailureKind::ChatGptPlanLimit)
                .then_some(bardo_ai::chatgpt_plan_text::USAGE_PAGE),
        })
    }

    /// What a failed job that the Google route stopped offers (#578): the
    /// other Google route for this job only, when it can write, with the
    /// key's price; after a plan limit that named its reset, also trying
    /// again after it. Only while Google writes.
    fn google_route_offer(
        &self,
        job: &Job,
        failure: &bardo_domain::JobFailure,
        other: bardo_domain::ClaudeRoute,
    ) -> Option<ClaudeRouteOffer> {
        use bardo_domain::{ClaudeRoute, JobFailureKind, Provider, TextProvider};
        if !self.takes_part(job, TextProvider::Google) {
            return None;
        }
        let other_can_write = match other {
            ClaudeRoute::ApiKey => matches!(
                self.saved_key_state_for(job.origin().project, Provider::Gemini),
                crate::KeyState::Saved { .. }
            ),
            // The terms ticked and an Antigravity in use whose check did
            // not fail: one not checked in this session is checked before
            // it writes.
            ClaudeRoute::Plan => self.claude_route.google.plan_ready(),
        };
        let price = (other_can_write && other == ClaudeRoute::ApiKey)
            .then(|| {
                let (_, calls, _) = self.retry_calls_left(job)?;
                let _on_key = self.on_route(job.id(), TextProvider::Google, other);
                match self.cost_book.price(&calls) {
                    Ok((amount, false)) => Some(amount),
                    _ => None,
                }
            })
            .flatten();
        Some(ClaudeRouteOffer {
            other: other_can_write.then_some(other),
            price,
            resets_at: failure
                .resets_at()
                .filter(|at| *at > std::time::SystemTime::now()),
            waits_for_reset: failure.kind == JobFailureKind::GooglePlanLimit,
            plan: Provider::GooglePlan,
            allow_on_its_own: false,
            usage_page: None,
        })
    }

    /// *Allow it* on a job the ChatGPT plan refused because Bardo worked
    /// on its own (#572): lets Bardo use the plan while it works on its
    /// own, as the card's choice does, and runs the job again.
    pub fn allow_plan_on_its_own_and_retry(&mut self, id: JobId) -> Result<(), JobActionError> {
        self.set_plan_on_its_own(true)
            .map_err(|crate::AppError::Repository(error)| JobActionError::Repository(error))?;
        self.retry_job(id)
    }

    /// Runs a failed job again on the other Claude route, for this job
    /// only (#549): *Use the API key for this job* after a plan limit,
    /// *Use the Claude plan for this job* after used-up API credits. The
    /// next job starts on the first route again. On the key it asks first
    /// as any retry of paid work does (`JobActionError::OverBudget`).
    pub fn retry_job_on_other_route(
        &self,
        id: JobId,
        consent: BudgetConsent,
    ) -> Result<(), JobActionError> {
        let (provider, other) = self.other_route_of(id).ok_or(JobActionError::NotFound)?;
        // What the retry would cost is asked as the job will run: on the
        // other route.
        let asked = {
            let _on_other = self.on_route(id, provider, other);
            self.retry_question_before(id, consent)
        };
        if let Some(estimate) = asked? {
            return Err(JobActionError::OverBudget(Box::new(estimate)));
        }
        // Asked before it is queued, so its run finds it; taken back when
        // it was not queued after all.
        let before = self.claude_route.asked_for(id);
        self.claude_route.ask_for(id, before.with(provider, other));
        self.retry_job_at(id, BudgetConsent::Confirmed, None)
            .inspect_err(|_| self.claude_route.ask_for(id, before))
    }

    /// What `retry_job_on_other_route` would ask now, on that route.
    pub fn other_route_question(&self, id: JobId) -> Option<SpendEstimate> {
        let (provider, other) = self.other_route_of(id)?;
        let _on_other = self.on_route(id, provider, other);
        self.retry_question(id)
    }

    /// The other route the failed job `id` offers, and whose it is.
    fn other_route_of(
        &self,
        id: JobId,
    ) -> Option<(bardo_domain::TextProvider, bardo_domain::ClaudeRoute)> {
        let jobs = self.jobs();
        let job = jobs.iter().find(|job| job.id() == id)?;
        let other = self.claude_route_offer(job)?.other?;
        Some((route_provider(job.failure()?.kind), other))
    }

    /// Has this thread price `job` as it runs with `provider`'s text on
    /// `route`, and the other providers' as they were asked for.
    fn on_route(
        &self,
        job: JobId,
        provider: bardo_domain::TextProvider,
        route: bardo_domain::ClaudeRoute,
    ) -> crate::claude_route::JobRouteScope {
        crate::claude_route::for_job(self.claude_route.asked_for(job).with(provider, route), true)
    }

    /// Whether `provider` still has text to do in `job`: the writer's part
    /// or the checker's (#787). A job that says nothing of what is left
    /// may ask either.
    fn takes_part(&self, job: &Job, provider: bardo_domain::TextProvider) -> bool {
        use crate::costs::PlannedCall;
        let left: Vec<PlannedCall> = self
            .retry_calls_left(job)
            .map(|(_, calls, _)| calls)
            .unwrap_or_default()
            .into_iter()
            .filter(|call| call.provider == bardo_domain::Provider::Claude && !call.on_the_web)
            .collect();
        if left.is_empty() {
            return self.ai_choice().text == provider || {
                let _checking = self.claude_route.choice.checking();
                self.ai_choice().text == provider
            };
        }
        left.iter()
            .any(|call| self.cost_book.answered_by(call, provider))
    }

    fn retry_question_before(
        &self,
        id: JobId,
        consent: BudgetConsent,
    ) -> Result<Option<SpendEstimate>, JobActionError> {
        Ok(self.retry_over_budget(id, consent)?)
    }

    /// Queues a job a plan limit stopped to run again once the limit has
    /// reset (*Try again after the reset*, #549): at the time the plan
    /// gave, or now when that has passed or was not given. It runs on the
    /// first route, as any job does.
    pub fn retry_job_after_reset(&self, id: JobId) -> Result<(), JobActionError> {
        let failure = self
            .jobs()
            .into_iter()
            .find(|job| job.id() == id)
            .and_then(|job| job.failure().cloned());
        let resets_at = failure
            .as_ref()
            .and_then(|failure| failure.resets_at())
            .filter(|at| *at > std::time::SystemTime::now())
            // A little after, so the plan has reset when the run starts.
            .map(|at| at + RESET_MARGIN);
        if let Some(failure) = &failure {
            self.claude_route
                .forget_route(id, route_provider(failure.kind));
        }
        self.retry_job_at(id, BudgetConsent::Ask, resets_at)
    }

    /// `retry_job_with`, to start no earlier than `at`.
    fn retry_job_at(
        &self,
        id: JobId,
        consent: BudgetConsent,
        at: Option<std::time::SystemTime>,
    ) -> Result<(), JobActionError> {
        if let Some(restore) = self
            .jobs()
            .into_iter()
            .find(|job| job.id() == id && job.kind() == JobKind::Restore)
        {
            return self.retry_restore(&restore);
        }
        if self.superseded_capture(id) {
            return Err(JobActionError::Superseded);
        }
        if self.superseded_finding(id) {
            return Err(JobActionError::HighlightsMovedOn);
        }
        if self.poses_moved_on(id) {
            return Err(JobActionError::PosesMovedOn);
        }
        if self.restyled_images(id) {
            return Err(JobActionError::Restyled);
        }
        if self.images_taken(id) || self.clips_taken(id) {
            return Err(JobActionError::ScenesTaken);
        }
        if self.unsent_take_needs_asking(id) {
            return Err(JobActionError::TakeFromItsPage);
        }
        if let Some(held) = self.retry_held(id) {
            return Err(held);
        }
        // A text job is not queued again beside another job at work on the
        // same thing, or while its own cancelled run has yet to return:
        // the two would pay for the same work. One that cannot be retried
        // at all says so itself, below.
        if self
            .jobs()
            .iter()
            .find(|job| job.id() == id)
            .is_some_and(|job| job.can_retry() && self.retry_beside_its_work(job))
        {
            return Err(JobActionError::SameWork);
        }
        if let Some(estimate) = self.retry_over_budget(id, consent)? {
            return Err(JobActionError::OverBudget(Box::new(estimate)));
        }
        if let Some(queued) = self.retry_with_paid(id, at) {
            return queued;
        }
        // A writing of custom scenes (#741) reads the cap again before each
        // scene: the yes just given goes with it.
        if consent == BudgetConsent::Confirmed
            && let Some(job) = (self.jobs().iter()).find(|job| job.id() == id && job.can_retry())
            && let Some(queued) = self.retry_agreed_writing(job)
        {
            return Ok(queued?);
        }
        self.jobs.retry_at(id, at)
    }

    /// What running `id` again would ask now, without running it: `None`
    /// when a retry would go ahead (or the job cannot be retried). For a
    /// question already on screen, whose figures the queue may have
    /// overtaken.
    pub fn retry_question(&self, id: JobId) -> Option<SpendEstimate> {
        self.retry_over_budget(id, BudgetConsent::Ask)
            .unwrap_or_else(|error| {
                tracing::warn!("could not check what a retry would cost: {error}");
                None
            })
    }

    /// What to ask before `job` is run again: the estimate of the images
    /// or clips it still has to pay for, when that reaches a budget,
    /// passes the video's cap or has no price, or of the research and the
    /// sheet a product's sheet job still has to pay for, or of the
    /// proposal and the ranking an ad angle job still has to pay for. What the job
    /// already delivered or sent is not counted again: it is in what the
    /// video has
    /// cost. The first start's answer does not carry over: the cap, the
    /// budgets and the spend may all have changed since.
    fn retry_over_budget(
        &self,
        id: JobId,
        consent: BudgetConsent,
    ) -> Result<Option<SpendEstimate>, RepositoryError> {
        let Some(job) = self.jobs().into_iter().find(|job| {
            job.id() == id && matches!(job.state(), JobState::Failed | JobState::Cancelled)
        }) else {
            return Ok(None);
        };
        // A review of several videos holds each to its own cap.
        if let Some(left) = self.reviews_of_videos_left(&job) {
            return Ok(self
                .check_videos_budget(job.origin().project, &left, consent)?
                .err());
        }
        let _writing = self.writing_for_job(&job);
        Ok(match self.retry_calls_left(&job) {
            Some((PaidAgainst::Budget(project), calls, _)) => {
                self.check_budget_for(project, &calls, consent)?.err()
            }
            Some((PaidAgainst::Video(project), calls, makes)) => self
                .check_step_budget(project, &calls, &makes, consent)?
                .err(),
            None => None,
        })
    }

    /// The calls `job` still has to pay for when it runs again, and what
    /// they are checked against; `None` for a job that says nothing
    /// before it runs.
    fn retry_calls_left(
        &self,
        job: &Job,
    ) -> Option<(PaidAgainst, Vec<crate::costs::PlannedCall>, StepMakes)> {
        let _writing = self.writing_for_job(job);
        // A product's sheet job belongs to no video: what it still has to
        // pay for is checked against the provider's budget alone. Nor do
        // a learned style's analyses; nor a product's ad angles (Claude's
        // proposal, when the job has yet to save one, and the ranking of
        // what waits for it); nor the reading of a source video (#706)
        // and the search for its highlights (#707), or the words of one
        // that is made (#709), which no video's cap was asked about; nor
        // a soundtrack, which goes under many (#714);
        // nor a product's concept image (#280), nor a character's poses
        // (#823).
        let project = job.origin().project;
        if let Some(calls) = self
            .sheet_calls_left(job)
            .or_else(|| self.learning_calls_left(job))
            .or_else(|| self.ad_angle_calls_left(job))
            .or_else(|| self.reading_calls_left(job))
            .or_else(|| self.finding_calls_left(job))
            .or_else(|| self.making_calls_left(job))
            .or_else(|| self.soundtrack_calls_left(job))
            .or_else(|| self.pose_calls_left(job))
        {
            return Some((PaidAgainst::Budget(project), calls, StepMakes::default()));
        }
        // Nor does a help question (#421): the calls it has yet to pay
        // for, against the app's budget.
        if let Some(calls) = self.help_calls_left(job) {
            return Some((PaidAgainst::Budget(None), calls, StepMakes::default()));
        }
        if let Some(calls) = self.concept_calls_left(job) {
            return Some((PaidAgainst::Budget(project), calls, StepMakes::default()));
        }
        // Nor does a review of several videos at once (#796).
        if let Some(left) = self.reviews_of_videos_left(job) {
            let calls = left.into_iter().map(|(_, call)| call).collect();
            return Some((PaidAgainst::Budget(project), calls, StepMakes::default()));
        }
        if let Some((project, calls, makes)) = self
            .images_left(job)
            .or_else(|| self.writing_calls_left(job))
            .or_else(|| self.clips_left(job))
        {
            return Some((PaidAgainst::Video(project), calls, makes));
        }
        let (project, calls) = self
            .bridge_left(job)
            .or_else(|| self.voice_calls_left(job))
            .or_else(|| self.part_calls_left(job))
            .or_else(|| self.translation_calls_left(job))
            .or_else(|| self.backdrop_left(job))
            .or_else(|| self.script_calls_left(job))
            .or_else(|| self.review_call_left(job))
            .or_else(|| self.dossier_calls_left(job))
            .or_else(|| self.media_review_calls_left(job))
            .or_else(|| self.guide_calls_left(job))?;
        Some((PaidAgainst::Video(project), calls, StepMakes::default()))
    }
}

/// Whose text route stopped a job with `kind`: Claude's, OpenAI's or
/// Google's.
fn route_provider(kind: bardo_domain::JobFailureKind) -> bardo_domain::TextProvider {
    if kind.is_openai_route() {
        bardo_domain::TextProvider::OpenAi
    } else if kind.is_google_route() {
        bardo_domain::TextProvider::Google
    } else {
        bardo_domain::TextProvider::Claude
    }
}

/// Whether `calls` hold a research on the web, which only the Claude API
/// key pays (#550): the plan cannot take such a job over.
fn research_left(calls: &[crate::costs::PlannedCall]) -> bool {
    calls.iter().any(|call| call.on_the_web)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::{Duration, Instant, SystemTime};

    use bardo_domain::{
        ApiKey, JobFailure, JobRepository, ProfileId, ProfileRepository, Progress, Provider,
        Redactor, RepositoryError, RetryPolicy, UiLanguage, UserProfile,
    };
    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::Repositories;

    /// How long a wait may take before the test fails. Generous: a loaded
    /// CI runner can stall the worker threads for over ten seconds, and a
    /// passing test never waits this long.
    const PATIENCE: Duration = Duration::from_secs(60);

    type RunFn = dyn Fn(&str, &mut JobContext) -> Result<(), JobFailure> + Send + Sync;

    /// A handler written inline in a test. Shared, so the same handler can
    /// serve the queue before and after a restart.
    struct FnHandler(Arc<RunFn>);

    impl JobHandler for FnHandler {
        fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
            (self.0)(payload, cx)
        }
    }

    fn shared_handlers(run: &Arc<RunFn>) -> HashMap<JobKind, Arc<dyn JobHandler>> {
        let mut handlers: HashMap<JobKind, Arc<dyn JobHandler>> = HashMap::new();
        handlers.insert(JobKind::Countdown, Arc::new(FnHandler(Arc::clone(run))));
        handlers
    }

    fn handlers(
        run: impl Fn(&str, &mut JobContext) -> Result<(), JobFailure> + Send + Sync + 'static,
    ) -> HashMap<JobKind, Arc<dyn JobHandler>> {
        shared_handlers(&(Arc::new(run) as Arc<RunFn>))
    }

    #[test]
    fn a_failure_says_it_is_retried_only_while_the_job_tries_again() {
        const KIND: JobFailureKind = JobFailureKind::ProviderUnavailable;
        let policy = settings().retry;
        let now = SystemTime::now();
        let mut job = Job::new(ProfileId::new(), JobKind::ScriptGeneration, "");
        assert_eq!(job_failure(KIND, None), Text::JobFailureKindName(KIND));
        for attempt in 1..=policy.max_attempts {
            job.start(job.retry_at().unwrap_or(now)).unwrap();
            job.fail_attempt(JobFailure::new(KIND, "503"), now, &policy)
                .unwrap();
            let expected = if attempt < policy.max_attempts {
                Text::JobRetryingUnreachable
            } else {
                Text::JobFailureKindName(KIND)
            };
            assert_eq!(job_failure(KIND, Some(&job)), expected, "{attempt}");
        }
        job.retry().unwrap();
        assert_eq!(
            job_failure(KIND, Some(&job)),
            Text::JobFailureKindName(KIND),
            "an older failure, of a job the user started over"
        );

        // A retry over one thing says nothing of another's failure.
        let mut job = Job::new(ProfileId::new(), JobKind::Countdown, "");
        job.start(now).unwrap();
        job.fail_attempt(
            JobFailure::new(JobFailureKind::Simulated, "on purpose"),
            now,
            &policy,
        )
        .unwrap();
        assert_eq!(
            job_failure(KIND, Some(&job)),
            Text::JobFailureKindName(KIND)
        );
    }

    /// Runs until told to stop, as a long provider call would.
    fn until_stopped(cx: &JobContext) {
        while cx.sleep(Duration::from_millis(2)) {}
    }

    fn settings() -> JobSettings {
        JobSettings {
            max_running: 2,
            retry: RetryPolicy {
                max_attempts: 3,
                first_delay: Duration::from_millis(40),
                max_delay: Duration::from_secs(1),
            },
            ..JobSettings::default()
        }
    }

    fn database_with_profile(db: Database) -> (Arc<Database>, ProfileId) {
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        (Arc::new(db), profile.id)
    }

    fn memory_db() -> (Arc<Database>, ProfileId) {
        database_with_profile(Database::open_in_memory().unwrap())
    }

    fn queue(
        db: &Arc<Database>,
        owner: ProfileId,
        handlers: HashMap<JobKind, Arc<dyn JobHandler>>,
        settings: JobSettings,
    ) -> JobQueue {
        JobQueue::start(
            Arc::clone(db) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            handlers,
            settings,
            Redactor::new(),
        )
        .unwrap()
    }

    fn enqueue(queue: &JobQueue, owner: ProfileId) -> JobId {
        queue
            .enqueue(Job::new(owner, JobKind::Countdown, "{}"))
            .unwrap()
    }

    /// Polls snapshots, as the UI does, until the job matches.
    fn wait_for(jobs: impl Fn() -> Vec<Job>, id: JobId, matches: impl Fn(&Job) -> bool) -> Job {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let job = jobs().into_iter().find(|job| job.id() == id);
            if let Some(job) = job.filter(|job| matches(job)) {
                return job;
            }
            assert!(Instant::now() < deadline, "job {id} never matched");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn stored(db: &Database, owner: ProfileId, id: JobId) -> Job {
        JobRepository::list(db, owner)
            .unwrap()
            .into_iter()
            .find(|job| job.id() == id)
            .unwrap()
    }

    #[test]
    fn a_queued_job_runs_to_done_and_is_saved() {
        let (db, owner) = memory_db();
        let q = queue(&db, owner, handlers(|_, _| Ok(())), settings());
        let id = enqueue(&q, owner);

        let done = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(done.attempts(), 1);
        assert_eq!(done.progress(), Progress::DONE);
        drop(q);
        assert_eq!(stored(&db, owner, id).state(), JobState::Done);
    }

    #[test]
    fn a_scheduled_job_waits_for_its_time_then_runs() {
        let (db, owner) = memory_db();
        let started = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&started);
        let q = queue(
            &db,
            owner,
            handlers(move |_, _| {
                *seen.lock().unwrap() = Some(SystemTime::now());
                Ok(())
            }),
            settings(),
        );
        // Not started before the test has read how it was saved.
        q.pause(true);
        let at = crate::publications::whole_millis(SystemTime::now() + Duration::from_millis(150));
        let id = q
            .enqueue(Job::scheduled(owner, JobKind::Countdown, "{}", at))
            .unwrap();
        assert_eq!(stored(&db, owner, id).run_at(), Some(at));
        q.pause(false);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        let started = started.lock().unwrap().unwrap();
        assert!(started >= at, "not before its time");
    }

    #[test]
    fn a_job_whose_time_came_goes_before_older_ones() {
        let (db, owner) = memory_db();
        let order = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&order);
        let release = Arc::new(AtomicBool::new(false));
        let go = Arc::clone(&release);
        let q = queue(
            &db,
            owner,
            handlers(move |payload, _| {
                seen.lock().unwrap().push(payload.to_owned());
                if payload == "first" {
                    while !go.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
                Ok(())
            }),
            JobSettings {
                max_running: 1,
                ..settings()
            },
        );
        let first = q
            .enqueue(Job::new(owner, JobKind::Countdown, "first"))
            .unwrap();
        wait_for(|| q.jobs(), first, |j| j.state() == JobState::Running);
        let plain = q
            .enqueue(Job::new(owner, JobKind::Countdown, "plain"))
            .unwrap();
        let scheduled = q
            .enqueue(Job::scheduled(
                owner,
                JobKind::Countdown,
                "scheduled",
                // Past: a time of this very moment may still be to come
                // when the slot frees, since it is kept rounded up.
                SystemTime::now() - Duration::from_secs(1),
            ))
            .unwrap();
        release.store(true, Ordering::SeqCst);
        wait_for(|| q.jobs(), plain, |j| j.state() == JobState::Done);
        wait_for(|| q.jobs(), scheduled, |j| j.state() == JobState::Done);
        assert_eq!(*order.lock().unwrap(), ["first", "scheduled", "plain"]);
    }

    #[test]
    fn a_job_queued_again_for_a_time_waits_for_it() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&runs);
        let q = queue(
            &db,
            owner,
            handlers(move |_, _| {
                counter.fetch_add(1, Ordering::SeqCst);
                Err(JobFailure::unexpected("boom"))
            }),
            settings(),
        );
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Failed);
        let at = crate::publications::whole_millis(SystemTime::now() + Duration::from_secs(3600));
        q.retry_at(id, Some(at)).unwrap();
        let queued = stored(&db, owner, id);
        assert_eq!(queued.state(), JobState::Queued);
        assert_eq!(queued.run_at(), Some(at));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(runs.load(Ordering::SeqCst), 1, "it waits for its time");
        assert!(
            q.retry_at(id, None).is_err(),
            "only a failed or cancelled one"
        );
    }

    #[test]
    fn a_deferred_job_waits_queued_then_runs_again_from_its_checkpoint() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let seen = Arc::clone(&runs);
        let go = Arc::new(AtomicBool::new(false));
        let let_go = Arc::clone(&go);
        let until = SystemTime::now() + Duration::from_millis(150);
        let q = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                    cx.save_checkpoint("waiting", Progress::from_permille(500))
                        .unwrap();
                    cx.defer(until);
                    while !go.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                } else {
                    assert!(SystemTime::now() >= until, "not before its time");
                    assert_eq!(cx.checkpoint(), Some("waiting"));
                    assert_eq!(cx.attempt(), 1, "the wait spent no attempt");
                }
                Ok(())
            }),
            settings(),
        );
        let id = enqueue(&q, owner);
        // Its second run waits until the test has seen it wait.
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        q.pause(true);
        let_go.store(true, Ordering::SeqCst);
        let waiting = wait_for(
            || q.jobs(),
            id,
            |j| j.state() == JobState::Queued && j.run_at().is_some(),
        );
        assert_eq!(waiting.failure(), None);
        assert_eq!(stored(&db, owner, id).state(), JobState::Queued);
        q.pause(false);
        let done = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        assert_eq!(done.attempts(), 1);
    }

    #[test]
    fn progress_is_visible_while_the_job_runs() {
        let (db, owner) = memory_db();
        let q = queue(
            &db,
            owner,
            handlers(|_, cx| {
                cx.report_progress(Progress::from_permille(420));
                until_stopped(cx);
                Ok(())
            }),
            settings(),
        );
        let before = q.revision();
        let id = enqueue(&q, owner);

        let running = wait_for(
            || q.jobs(),
            id,
            |j| j.progress() == Progress::from_permille(420),
        );
        assert_eq!(running.state(), JobState::Running);
        assert!(q.revision() > before);
    }

    #[test]
    fn cancel_stops_a_running_job_and_marks_it_cancelled() {
        let (db, owner) = memory_db();
        let stopped = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&stopped);
        let q = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                until_stopped(cx);
                seen.store(true, Ordering::SeqCst);
                // Whatever the handler returns after a cancel is ignored.
                Ok(())
            }),
            settings(),
        );
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);

        q.cancel(id).unwrap();

        assert_eq!(
            wait_for(|| q.jobs(), id, |_| stopped.load(Ordering::SeqCst)).state(),
            JobState::Cancelled
        );
        assert_eq!(stored(&db, owner, id).state(), JobState::Cancelled);
    }

    /// A handler with something to undo outside Bardo once cancelled
    /// (#291). Its first run waits for `go`, and learns of a cancel only
    /// when `listens`, any later one unless `deaf`; `heard` notes what each run learned.
    #[derive(Default)]
    struct Undoing {
        listens: bool,
        deaf: bool,
        started: AtomicBool,
        go: AtomicBool,
        heard: Mutex<Vec<bool>>,
    }

    impl JobHandler for Undoing {
        fn undoes_on_cancel(&self, _external_handle: Option<&str>) -> bool {
            true
        }

        fn run(&self, _payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
            let first = !self.started.swap(true, Ordering::SeqCst);
            while first && !self.go.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let heard = (if first { self.listens } else { !self.deaf }) && cx.cancelled();
            self.heard.lock().unwrap().push(heard);
            Err(JobFailure::unexpected("ended"))
        }
    }

    /// What each run of a job cancelled during its first one learned.
    fn heard_when_cancelled(listens: bool, deaf: bool) -> Vec<bool> {
        let (db, owner) = memory_db();
        let handler = Arc::new(Undoing {
            listens,
            deaf,
            ..Undoing::default()
        });
        let mut handlers: HashMap<JobKind, Arc<dyn JobHandler>> = HashMap::new();
        handlers.insert(JobKind::Countdown, Arc::clone(&handler) as _);
        let q = queue(&db, owner, handlers, settings());
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |_| handler.started.load(Ordering::SeqCst));
        q.cancel(id).unwrap();
        handler.go.store(true, Ordering::SeqCst);
        wait_for(
            || q.jobs(),
            id,
            |_| !handler.heard.lock().unwrap().is_empty() && !q.runs_here(id),
        );
        let job = q.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert_eq!(job.state(), JobState::Cancelled);
        handler.heard.lock().unwrap().clone()
    }

    #[test]
    fn a_run_that_learns_of_its_cancel_is_the_only_one() {
        assert_eq!(heard_when_cancelled(true, false), [true]);
    }

    #[test]
    fn a_job_cancelled_as_its_run_ends_runs_once_more_to_undo_what_it_sent() {
        assert_eq!(heard_when_cancelled(false, false), [false, true]);
        // Once, also when that run fails before it looks.
        assert_eq!(heard_when_cancelled(false, true), [false, false]);
    }

    #[test]
    fn a_job_takes_over_what_a_stopped_one_submitted() {
        let (db, owner) = memory_db();
        let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let note = Arc::clone(&seen);
        let run = handlers(move |_, cx| {
            let handle = cx.external_handle().map(str::to_owned);
            let fresh = handle.is_none();
            note.lock().unwrap().push(handle);
            if fresh {
                cx.save_external_handle("req-1,req-2").unwrap();
                until_stopped(cx);
            }
            Ok(())
        });
        let q = queue(&db, owner, run, settings());
        let from = enqueue(&q, owner);
        wait_for(
            || q.jobs(),
            from,
            |job| job.external_handle() == Some("req-1,req-2"),
        );
        let next = || Job::new(owner, JobKind::Countdown, "{}").going_on_from("req-1");
        // A job still going keeps its work.
        let taken = q.enqueue_taking_over(&[from], |_| panic!("not stopped"));
        assert_eq!(taken.unwrap(), None);

        q.cancel(from).unwrap();
        wait_for(|| q.jobs(), from, |_| !q.runs_here(from));
        // Nothing changes when the work is not there any more.
        assert_eq!(q.enqueue_taking_over(&[from], |_| None).unwrap(), None);
        assert_eq!(q.jobs().len(), 1);

        let id = q
            .enqueue_taking_over(&[from], |stopped| {
                assert_eq!(stopped[0].external_handle(), Some("req-1,req-2"));
                stopped[0].hand_over("req-2").unwrap();
                Some(next())
            })
            .unwrap()
            .unwrap();
        wait_for(|| q.jobs(), id, |job| job.state() == JobState::Done);
        assert_eq!(seen.lock().unwrap().last(), Some(&Some("req-1".to_owned())));
        assert_eq!(stored(&db, owner, from).external_handle(), Some("req-2"));

        // The one it was taken from can still be retried, for the rest.
        q.retry(from).unwrap();
        wait_for(|| q.jobs(), from, |job| job.state() == JobState::Done);
        assert_eq!(seen.lock().unwrap().last(), Some(&Some("req-2".to_owned())));
        // Done, it has nothing to hand over.
        let taken = q.enqueue_taking_over(&[from], |_| panic!("done"));
        assert_eq!(taken.unwrap(), None);
    }

    #[test]
    fn a_retry_takes_over_work_only_while_both_jobs_are_stopped() {
        let (db, owner) = memory_db();
        let seen: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
        let note = Arc::clone(&seen);
        // A job holds a request and works until it is stopped, unless it
        // goes on with one it was given.
        let run = handlers(move |_, cx| {
            note.lock()
                .unwrap()
                .push(cx.external_handle().map(str::to_owned));
            if cx.external_handle().is_none() {
                cx.save_external_handle("req").unwrap();
                until_stopped(cx);
            }
            Ok(())
        });
        let q = queue(&db, owner, run, settings());
        let start = || {
            let id = enqueue(&q, owner);
            wait_for(|| q.jobs(), id, |job| job.external_handle() == Some("req"));
            id
        };
        let stop = |id| {
            q.cancel(id).unwrap();
            wait_for(|| q.jobs(), id, |_| !q.runs_here(id));
        };
        let (older, holder) = (start(), start());
        let refused = || {
            let taken = q.retry_taking_over(older, None, &[holder], |_, _| panic!("not stopped"));
            assert!(!taken.unwrap());
        };
        refused();
        stop(older);
        refused();
        stop(holder);

        // Nothing changes when the work is not there any more.
        let taken = q.retry_taking_over(older, None, &[holder], |stopped, _| {
            stopped[0].hand_over("lost").unwrap();
            None
        });
        assert!(!taken.unwrap());
        for id in [older, holder] {
            let job = stored(&db, owner, id);
            assert_eq!(job.state(), JobState::Cancelled);
            assert_eq!(job.external_handle(), Some("req"));
        }

        let taken = q.retry_taking_over(older, None, &[holder], |stopped, job| {
            assert_eq!((stopped.len(), job.id()), (1, older));
            stopped[0].hand_over("none").unwrap();
            Some("both".to_owned())
        });
        assert!(taken.unwrap());
        wait_for(|| q.jobs(), older, |job| job.state() == JobState::Done);
        assert_eq!(seen.lock().unwrap().last(), Some(&Some("both".to_owned())));
        let left = stored(&db, owner, holder);
        assert_eq!(left.state(), JobState::Cancelled);
        assert_eq!(left.external_handle(), Some("none"));
    }

    #[test]
    fn a_handler_can_tell_a_cancel_from_the_app_closing() {
        // A cancelled job runs again only when the user asks, and a paid
        // answer on its way is given up. One stopped because the app
        // closes runs again by itself: its answer is not given up (the
        // call stays noted on the job, and the process ends anyway).
        let (db, owner) = memory_db();
        let seen: Arc<Mutex<Vec<(bool, bool)>>> = Arc::default();
        let note = Arc::clone(&seen);
        // A job reads as running a moment before its handler starts: the
        // test stops one only once its handler has looked at a fresh job.
        let started = Arc::new(AtomicU32::new(0));
        let begun = Arc::clone(&started);
        let q = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                let stop = cx.stop();
                assert!(!stop.asked() && !cx.cancelled());
                begun.fetch_add(1, Ordering::SeqCst);
                until_stopped(cx);
                note.lock().unwrap().push((stop.asked(), cx.cancelled()));
                Ok(())
            }),
            settings(),
        );
        let cancelled = enqueue(&q, owner);
        wait_for(
            || q.jobs(),
            cancelled,
            |_| started.load(Ordering::SeqCst) == 1,
        );
        q.cancel(cancelled).unwrap();
        wait_for(|| q.jobs(), cancelled, |_| !q.runs_here(cancelled));
        assert_eq!(*seen.lock().unwrap(), [(true, true)]);

        let closing = enqueue(&q, owner);
        wait_for(
            || q.jobs(),
            closing,
            |_| started.load(Ordering::SeqCst) == 2,
        );
        drop(q);
        let deadline = Instant::now() + PATIENCE;
        while seen.lock().unwrap().len() < 2 {
            assert!(Instant::now() < deadline, "the handler never stopped");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [(true, true), (false, false)],
            "told to stop, with nothing to give up and not by the user"
        );
    }

    #[test]
    fn a_run_that_lost_its_job_gives_up_what_it_waits_for() {
        // Another runner took the job: this run's paid answer on its way
        // is given up, as on a cancel, though the user cancelled nothing.
        let (db, owner) = memory_db();
        // Leases run out between ticks, as when the computer sleeps.
        let settings = JobSettings {
            lease: Duration::from_millis(120),
            tick: Duration::from_millis(400),
            ..settings()
        };
        let seen: Arc<Mutex<Vec<(bool, bool)>>> = Arc::default();
        let note = Arc::clone(&seen);
        let app = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                let stop = cx.stop();
                assert!(!stop.asked());
                until_stopped(cx);
                note.lock().unwrap().push((stop.asked(), cx.cancelled()));
                Ok(())
            }),
            settings,
        );
        let id = enqueue(&app, owner);
        wait_for(|| app.jobs(), id, |j| j.state() == JobState::Running);

        let other = second_runner(&db);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let now = SystemTime::now();
            if JobRepository::lease(&*other, id, now, now + Duration::from_secs(60)).unwrap() {
                break;
            }
            assert!(Instant::now() < deadline, "the lease never ran out");
            std::thread::sleep(Duration::from_millis(5));
        }
        while seen.lock().unwrap().is_empty() {
            assert!(Instant::now() < deadline, "the run never stopped");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(*seen.lock().unwrap(), [(true, false)]);
    }

    #[test]
    fn a_cancelled_job_runs_here_until_its_handler_returns() {
        let (db, owner) = memory_db();
        let release = Arc::new(AtomicBool::new(false));
        let gate = Arc::clone(&release);
        let q = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                until_stopped(cx);
                // Still cleaning up after the stop, as a render removing
                // its partial file is.
                while !gate.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Ok(())
            }),
            settings(),
        );
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        assert!(q.runs_here(id));

        q.cancel(id).unwrap();
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Cancelled);
        std::thread::sleep(Duration::from_millis(20));
        assert!(q.runs_here(id), "the handler has not returned yet");

        release.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + PATIENCE;
        while q.runs_here(id) {
            assert!(Instant::now() < deadline, "the handler never let go");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_cancelled_queued_job_never_runs() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&runs);
        let q = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                counter.fetch_add(1, Ordering::SeqCst);
                until_stopped(cx);
                Ok(())
            }),
            JobSettings {
                max_running: 1,
                ..settings()
            },
        );
        let first = enqueue(&q, owner);
        let second = enqueue(&q, owner);
        wait_for(|| q.jobs(), first, |j| j.state() == JobState::Running);
        assert_eq!(
            q.jobs()[1].state(),
            JobState::Queued,
            "limit of one running job"
        );

        q.cancel(second).unwrap();
        q.cancel(first).unwrap();
        wait_for(|| q.jobs(), first, |j| j.state() == JobState::Cancelled);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert_eq!(q.jobs()[1].state(), JobState::Cancelled);
    }

    #[test]
    fn known_keys_are_masked_in_failures_before_they_are_stored() {
        let (db, owner) = memory_db();
        let redactor = Redactor::new();
        redactor.add(&ApiKey::parse(Provider::Claude, "sk-ant-job-secret-0001").unwrap());
        let q = JobQueue::start(
            Arc::clone(&db) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            handlers(|_, _| {
                Err(JobFailure::new(
                    JobFailureKind::Simulated,
                    "401 for x-api-key sk-ant-job-secret-0001",
                ))
            }),
            JobSettings {
                retry: RetryPolicy {
                    max_attempts: 1,
                    ..settings().retry
                },
                ..settings()
            },
            redactor,
        )
        .unwrap();
        let id = enqueue(&q, owner);

        let failed = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Failed);
        assert_eq!(
            failed.failure().unwrap().detail,
            "401 for x-api-key [redacted]"
        );
        let stored = JobRepository::list(&*db, owner).unwrap();
        assert_eq!(
            stored[0].failure().unwrap().detail,
            "401 for x-api-key [redacted]"
        );
    }

    #[test]
    fn a_failing_job_retries_with_backoff_then_fails_until_retried_by_hand() {
        let (db, owner) = memory_db();
        // On the clock the queue waits by.
        let starts = Arc::new(Mutex::new(Vec::<SystemTime>::new()));
        let log = Arc::clone(&starts);
        let q = queue(
            &db,
            owner,
            handlers(move |_, _| {
                log.lock().unwrap().push(SystemTime::now());
                Err(JobFailure::new(
                    JobFailureKind::Simulated,
                    "provider timeout",
                ))
            }),
            settings(),
        );
        let id = enqueue(&q, owner);

        let failed = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Failed);
        assert_eq!(failed.attempts(), 3);
        assert_eq!(failed.failure().unwrap().detail, "provider timeout");
        {
            let starts = starts.lock().unwrap();
            assert_eq!(starts.len(), 3);
            assert!(starts[1] >= starts[0] + Duration::from_millis(40));
            assert!(starts[2] >= starts[1] + Duration::from_millis(80));
        }

        q.retry(id).unwrap();
        wait_for(
            || q.jobs(),
            id,
            |j| j.state() == JobState::Failed && starts.lock().unwrap().len() == 6,
        );
    }

    #[test]
    fn a_transient_failure_can_be_followed_by_success() {
        let (db, owner) = memory_db();
        let q = queue(
            &db,
            owner,
            handlers(|_, cx| {
                if cx.attempt() == 1 {
                    Err(JobFailure::new(JobFailureKind::Simulated, "blip"))
                } else {
                    Ok(())
                }
            }),
            settings(),
        );
        let id = enqueue(&q, owner);

        let done = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(done.attempts(), 2);
        assert_eq!(done.failure(), None);
    }

    #[test]
    fn a_waiting_retry_shows_the_failure_and_when_it_retries() {
        let (db, owner) = memory_db();
        let q = queue(
            &db,
            owner,
            handlers(|_, _| Err(JobFailure::new(JobFailureKind::Simulated, "blip"))),
            JobSettings {
                retry: RetryPolicy {
                    first_delay: Duration::from_secs(60),
                    ..settings().retry
                },
                ..settings()
            },
        );
        let id = enqueue(&q, owner);

        let waiting = wait_for(|| q.jobs(), id, |j| j.failure().is_some());
        assert_eq!(waiting.state(), JobState::Queued);
        assert!(waiting.retry_at().unwrap() > SystemTime::now());

        q.cancel(id).unwrap();
        assert_eq!(q.jobs()[0].state(), JobState::Cancelled);
    }

    #[test]
    fn a_panicking_handler_fails_the_job_without_retries() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&runs);
        let q = queue(
            &db,
            owner,
            handlers(move |_, _| {
                counter.fetch_add(1, Ordering::SeqCst);
                panic!("bug in handler")
            }),
            settings(),
        );
        let id = enqueue(&q, owner);

        let failed = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Failed);
        let failure = failed.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::Unexpected);
        assert!(failure.detail.contains("bug in handler"), "{failure}");
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_job_without_a_handler_fails() {
        let (db, owner) = memory_db();
        let q = queue(&db, owner, HashMap::new(), settings());
        let id = enqueue(&q, owner);
        let failed = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Failed);
        assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Unexpected);
    }

    #[test]
    fn a_job_is_the_users_own_when_queued_or_retried_and_not_when_resumed() {
        // #572: Bardo works on its own when it runs a job nobody started
        // or continued since it opened (a resumed one).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let (db, owner) = database_with_profile(Database::open(&path).unwrap());
        let seen = Arc::new(Mutex::new(Vec::<bool>::new()));
        let saw = Arc::clone(&seen);
        let run = move |_: &str, cx: &mut JobContext| {
            saw.lock().unwrap().push(cx.by_hand());
            match cx.checkpoint() {
                None => {
                    cx.save_checkpoint("step-1", Progress::from_permille(500))
                        .unwrap();
                    until_stopped(cx);
                    Ok(())
                }
                Some("step-1") => Err(JobFailure::new(JobFailureKind::NotAllowed, "refused")),
                Some(_) => Ok(()),
            }
        };
        let run: Arc<RunFn> = Arc::new(run);

        let first = queue(&db, owner, shared_handlers(&run), settings());
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.checkpoint() == Some("step-1"));
        drop(first);
        drop(db);

        let reopened = Arc::new(Database::open(&path).unwrap());
        let second = queue(&reopened, owner, shared_handlers(&run), settings());
        wait_for(|| second.jobs(), id, |j| j.state() == JobState::Failed);
        second.retry(id).unwrap();
        wait_for(|| second.jobs(), id, |j| !j.state().is_active());
        assert_eq!(*seen.lock().unwrap(), [true, false, true]);
    }

    #[test]
    fn closing_mid_job_resumes_from_the_last_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let (db, owner) = database_with_profile(Database::open(&path).unwrap());
        let resumed_from = Arc::new(Mutex::new(None::<String>));
        let seen = Arc::clone(&resumed_from);
        let run = move |_: &str, cx: &mut JobContext| match cx.checkpoint() {
            None => {
                cx.save_checkpoint("step-1", Progress::from_permille(500))
                    .unwrap();
                until_stopped(cx);
                Ok(())
            }
            Some(checkpoint) => {
                *seen.lock().unwrap() = Some(checkpoint.to_owned());
                Ok(())
            }
        };
        let run: Arc<RunFn> = Arc::new(run);

        let first = queue(&db, owner, shared_handlers(&run), settings());
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.checkpoint() == Some("step-1"));
        drop(first);
        drop(db);

        let reopened = Arc::new(Database::open(&path).unwrap());
        let left = stored(&reopened, owner, id);
        assert_eq!(left.state(), JobState::Running, "closing is not cancelling");
        assert_eq!(left.progress(), Progress::from_permille(500));

        let second = queue(&reopened, owner, shared_handlers(&run), settings());
        let done = wait_for(|| second.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(resumed_from.lock().unwrap().as_deref(), Some("step-1"));
        assert_eq!(done.attempts(), 1, "the interrupted attempt does not count");
    }

    #[test]
    fn a_resumed_job_polls_its_external_handle_instead_of_resubmitting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let (db, owner) = database_with_profile(Database::open(&path).unwrap());
        let submissions = Arc::new(AtomicU32::new(0));
        let polled = Arc::new(Mutex::new(None::<String>));
        let (submitted, seen) = (Arc::clone(&submissions), Arc::clone(&polled));
        let run: Arc<RunFn> = Arc::new(move |_: &str, cx: &mut JobContext| {
            match cx.external_handle() {
                None => {
                    submitted.fetch_add(1, Ordering::SeqCst);
                    cx.save_external_handle("provider-123").unwrap();
                    until_stopped(cx);
                }
                Some(handle) => *seen.lock().unwrap() = Some(handle.to_owned()),
            }
            Ok(())
        });

        let first = queue(&db, owner, shared_handlers(&run), settings());
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.external_handle().is_some());
        drop(first);

        let second = queue(&db, owner, shared_handlers(&run), settings());
        wait_for(|| second.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(submissions.load(Ordering::SeqCst), 1);
        assert_eq!(polled.lock().unwrap().as_deref(), Some("provider-123"));
    }

    /// A handler that takes its time to notice a stop, as one inside a
    /// provider call does: its first run waits for the stop and for
    /// `release`, then saves a provider handle and a checkpoint, and tells
    /// in `saves` how each save went. A later run tells in `resumed` what
    /// it found.
    #[derive(Default)]
    struct LateSaves {
        runs: AtomicU32,
        release: AtomicBool,
        saves: Mutex<Option<[Saved; 2]>>,
        resumed: Mutex<Option<(Option<String>, Option<String>)>>,
    }

    /// How a handler's save went.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Saved {
        Kept,
        /// Refused because the run lost the job (`SaveNotKept`).
        NotKept,
        /// Storage failed.
        Failed,
    }

    impl Saved {
        fn of(result: Result<(), RepositoryError>) -> Self {
            match result {
                Ok(()) => Saved::Kept,
                Err(error) if error.0.is::<super::queue::SaveNotKept>() => Saved::NotKept,
                Err(_) => Saved::Failed,
            }
        }
    }

    impl LateSaves {
        fn handlers(self: &Arc<Self>) -> HashMap<JobKind, Arc<dyn JobHandler>> {
            let this = Arc::clone(self);
            handlers(move |_, cx| {
                if this.runs.fetch_add(1, Ordering::SeqCst) > 0 {
                    *this.resumed.lock().unwrap() = Some((
                        cx.external_handle().map(str::to_owned),
                        cx.checkpoint().map(str::to_owned),
                    ));
                    return Ok(());
                }
                until_stopped(cx);
                while !this.release.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                let handle = Saved::of(cx.save_external_handle("provider-123"));
                let checkpoint =
                    Saved::of(cx.save_checkpoint("step-2", Progress::from_permille(900)));
                *this.saves.lock().unwrap() = Some([handle, checkpoint]);
                Ok(())
            })
        }

        /// How the first run's two saves went, once it made them.
        fn saves(&self) -> [Saved; 2] {
            let deadline = Instant::now() + PATIENCE;
            loop {
                if let Some(saves) = *self.saves.lock().unwrap() {
                    return saves;
                }
                assert!(Instant::now() < deadline, "the first run never saved");
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn resumed(&self) -> (Option<String>, Option<String>) {
            self.resumed.lock().unwrap().clone().expect("a second run")
        }
    }

    fn submitted_and_at_step_2() -> (Option<String>, Option<String>) {
        (Some("provider-123".into()), Some("step-2".into()))
    }

    #[test]
    fn a_cancelled_job_keeps_what_its_run_saves_before_it_returns() {
        let (db, owner) = memory_db();
        let late = Arc::new(LateSaves::default());
        let q = queue(&db, owner, late.handlers(), settings());
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);

        q.cancel(id).unwrap();
        late.release.store(true, Ordering::SeqCst);

        assert_eq!(late.saves(), [Saved::Kept; 2]);
        let cancelled = wait_for(|| q.jobs(), id, |_| !q.runs_here(id));
        assert_eq!(cancelled.state(), JobState::Cancelled);
        assert_eq!(cancelled.progress(), Progress::ZERO, "it shows no progress");
        let saved = stored(&db, owner, id);
        assert_eq!(saved.state(), JobState::Cancelled);
        assert_eq!(saved.external_handle(), Some("provider-123"));
        assert_eq!(saved.checkpoint(), Some("step-2"));

        // Retried by hand, it goes on from what the cancelled run handed
        // over instead of handing it over (and paying) again.
        q.retry(id).unwrap();
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(late.resumed(), submitted_and_at_step_2());
    }

    #[test]
    fn a_job_retried_while_its_cancelled_run_stops_keeps_what_that_run_saves() {
        let (db, owner) = memory_db();
        let late = Arc::new(LateSaves::default());
        let q = queue(&db, owner, late.handlers(), settings());
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);

        q.cancel(id).unwrap();
        q.retry(id).unwrap();
        late.release.store(true, Ordering::SeqCst);

        assert_eq!(late.saves(), [Saved::Kept; 2]);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(late.resumed(), submitted_and_at_step_2());
    }

    /// A handler that notes on its handle what it will not send again
    /// unasked (`;ended`), which a retry on request turns into `;asked`.
    /// Its first run saves `sent;ended` at once; then, unless `failing`
    /// (it fails for a passing reason), it waits to be told to stop and
    /// let go (`release`) and notes one more end (`;late`). Every later run
    /// tells in `found` what it resumed from.
    #[derive(Default)]
    struct Noting {
        runs: AtomicU32,
        failing: bool,
        release: AtomicBool,
        saved: AtomicBool,
        found: Mutex<Vec<Option<String>>>,
    }

    impl JobHandler for Noting {
        fn asked_again(&self, external_handle: Option<&str>) -> Option<String> {
            Some(external_handle?.replace(";ended", ";asked"))
        }

        /// What the retry asked again for stays asked.
        fn saved_after_ask(&self, asked: Option<&str>, saved: String) -> String {
            match asked {
                Some(asked) if asked.contains(";asked") => saved.replacen(";ended", ";asked", 1),
                _ => saved,
            }
        }

        fn run(&self, _payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
            if self.runs.fetch_add(1, Ordering::SeqCst) > 0 {
                self.found
                    .lock()
                    .unwrap()
                    .push(cx.external_handle().map(str::to_owned));
                return Ok(());
            }
            cx.save_external_handle("sent;ended").unwrap();
            if self.failing {
                return Err(JobFailure::new(
                    JobFailureKind::ProviderUnavailable,
                    "HTTP 503",
                ));
            }
            until_stopped(cx);
            while !self.release.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            cx.save_external_handle("sent;ended;late").unwrap();
            self.saved.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    fn noting(noting: &Arc<Noting>) -> HashMap<JobKind, Arc<dyn JobHandler>> {
        HashMap::from([(
            JobKind::Countdown,
            Arc::clone(noting) as Arc<dyn JobHandler>,
        )])
    }

    fn found(handler: &Noting) -> Vec<Option<String>> {
        handler.found.lock().unwrap().clone()
    }

    #[test]
    fn a_retry_on_request_tells_the_handler_in_the_same_save() {
        let (db, owner) = memory_db();
        let handler = Arc::new(Noting::default());
        let q = queue(&db, owner, noting(&handler), settings());
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        q.cancel(id).unwrap();
        handler.release.store(true, Ordering::SeqCst);
        wait_for(|| q.jobs(), id, |_| !q.runs_here(id));
        assert_eq!(
            stored(&db, owner, id).external_handle(),
            Some("sent;ended;late")
        );

        q.retry(id).unwrap();

        assert_eq!(
            stored(&db, owner, id).external_handle(),
            Some("sent;asked;late"),
            "saved with the retry, before any run starts"
        );
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(found(&handler), [Some("sent;asked;late".to_owned())]);
    }

    #[test]
    fn a_run_that_stops_after_a_retry_on_request_keeps_what_was_asked() {
        let (db, owner) = memory_db();
        let handler = Arc::new(Noting::default());
        let q = queue(&db, owner, noting(&handler), settings());
        let id = enqueue(&q, owner);
        wait_for(
            || q.jobs(),
            id,
            |j| j.external_handle() == Some("sent;ended"),
        );

        // The user retries before the cancelled run has returned, and that
        // run then saves again: what the retry asked for stays asked, and
        // what the run noted after it stays noted.
        q.cancel(id).unwrap();
        q.retry(id).unwrap();
        handler.release.store(true, Ordering::SeqCst);

        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(found(&handler), [Some("sent;asked;late".to_owned())]);
    }

    #[test]
    fn the_queue_trying_again_does_not_tell_the_handler_the_user_asked() {
        let (db, owner) = memory_db();
        let handler = Arc::new(Noting {
            failing: true,
            ..Noting::default()
        });
        let q = queue(&db, owner, noting(&handler), settings());
        let id = enqueue(&q, owner);

        let done = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);

        assert_eq!(done.attempts(), 2, "the queue went again on its own");
        assert_eq!(
            found(&handler),
            [Some("sent;ended".to_owned())],
            "with the note as the first attempt left it"
        );
    }

    #[test]
    fn a_run_picked_up_after_closing_does_not_tell_the_handler_the_user_asked() {
        let (db, owner) = memory_db();
        let handler = Arc::new(Noting::default());
        // The closing queue waits for the run however slow the machine is.
        let patient = JobSettings {
            closing_wait: PATIENCE,
            ..settings()
        };
        let q = queue(&db, owner, noting(&handler), patient);
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);

        // Closing tells the run to stop; it saves its note and returns.
        handler.release.store(true, Ordering::SeqCst);
        drop(q);
        assert!(handler.saved.load(Ordering::SeqCst));

        let q = queue(&db, owner, noting(&handler), settings());
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(found(&handler), [Some("sent;ended;late".to_owned())]);
    }

    #[test]
    fn a_closing_queue_keeps_what_a_run_saves_before_it_returns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let (db, owner) = database_with_profile(Database::open(&path).unwrap());
        let late = Arc::new(LateSaves::default());
        // The closing queue waits for the run however slow the machine is.
        let patient = JobSettings {
            closing_wait: PATIENCE,
            ..settings()
        };
        let first = queue(&db, owner, late.handlers(), patient);
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.state() == JobState::Running);

        // The run returns once the queue has started closing.
        let releaser = {
            let (late, queue) = (Arc::clone(&late), first.probe());
            std::thread::spawn(move || {
                while !queue.closing() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                late.release.store(true, Ordering::SeqCst);
            })
        };
        drop(first);
        releaser.join().unwrap();
        assert_eq!(late.saves(), [Saved::Kept; 2]);
        drop(db);

        let reopened = Arc::new(Database::open(&path).unwrap());
        let left = stored(&reopened, owner, id);
        assert_eq!(left.state(), JobState::Running, "closing is not cancelling");
        assert_eq!(left.external_handle(), Some("provider-123"));

        let second = queue(&reopened, owner, late.handlers(), settings());
        wait_for(|| second.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(late.resumed(), submitted_and_at_step_2());
    }

    #[test]
    fn a_run_that_outlives_its_closed_queue_is_told_its_saves_were_not_kept() {
        let (db, owner) = memory_db();
        let late = Arc::new(LateSaves::default());
        let hurried = JobSettings {
            closing_wait: Duration::from_millis(20),
            ..settings()
        };
        let q = queue(&db, owner, late.handlers(), hurried);
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);

        // The queue waits for the run a little, then closes without it.
        drop(q);
        late.release.store(true, Ordering::SeqCst);

        assert_eq!(late.saves(), [Saved::NotKept; 2]);
        let left = stored(&db, owner, id);
        assert_eq!(left.external_handle(), None);
        assert_eq!(left.checkpoint(), None);
    }

    /// A handler that notes a paid call, waits to be told to stop, then
    /// notes another and clears it, telling in `notes` how each went.
    #[derive(Default)]
    struct PaysLate {
        noted: AtomicBool,
        notes: Mutex<Option<[Saved; 3]>>,
    }

    impl PaysLate {
        fn handlers(self: &Arc<Self>) -> HashMap<JobKind, Arc<dyn JobHandler>> {
            let this = Arc::clone(self);
            handlers(move |_, cx| {
                let log = cx.paid_call_log();
                let first = Saved::of(log.note(cx.id(), Some("first".into())));
                this.noted.store(true, Ordering::SeqCst);
                until_stopped(cx);
                let second = Saved::of(log.note(cx.id(), Some("second".into())));
                let cleared = Saved::of(log.note(cx.id(), None));
                *this.notes.lock().unwrap() = Some([first, second, cleared]);
                Ok(())
            })
        }

        fn wait_noted(&self) {
            let deadline = Instant::now() + PATIENCE;
            while !self.noted.load(Ordering::SeqCst) {
                assert!(Instant::now() < deadline, "the run never noted its call");
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn notes(&self) -> [Saved; 3] {
            let deadline = Instant::now() + PATIENCE;
            loop {
                if let Some(notes) = *self.notes.lock().unwrap() {
                    return notes;
                }
                assert!(Instant::now() < deadline, "the run never ended");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    #[test]
    fn a_closing_queue_notes_no_new_paid_call_and_still_clears_one() {
        let (db, owner) = memory_db();
        let pays = Arc::new(PaysLate::default());
        // The closing queue waits for the run however slow the machine is.
        let patient = JobSettings {
            closing_wait: PATIENCE,
            ..settings()
        };
        let q = queue(&db, owner, pays.handlers(), patient);
        let id = enqueue(&q, owner);
        pays.wait_noted();
        assert_eq!(stored(&db, owner, id).paid_call(), Some("first"));

        drop(q);

        // A call noted now would be sent with nobody left to wait for it.
        assert_eq!(pays.notes(), [Saved::Kept, Saved::NotKept, Saved::Kept]);
        let left = stored(&db, owner, id);
        assert_eq!(left.state(), JobState::Running, "closing is not cancelling");
        assert_eq!(left.paid_call(), None, "the next run goes on by itself");
    }

    #[test]
    fn a_cancelled_job_notes_no_new_paid_call_and_still_clears_one() {
        let (db, owner) = memory_db();
        let pays = Arc::new(PaysLate::default());
        let q = queue(&db, owner, pays.handlers(), settings());
        let id = enqueue(&q, owner);
        pays.wait_noted();

        q.cancel(id).unwrap();

        assert_eq!(pays.notes(), [Saved::Kept, Saved::NotKept, Saved::Kept]);
        wait_for(|| q.jobs(), id, |_| !q.runs_here(id));
        let left = stored(&db, owner, id);
        assert_eq!(left.state(), JobState::Cancelled);
        assert_eq!(left.paid_call(), None);
    }

    #[test]
    fn a_run_whose_lease_another_runner_took_is_told_its_saves_were_not_kept() {
        let (db, owner) = memory_db();
        // Leases run out between ticks, as when the computer sleeps.
        let settings = JobSettings {
            lease: Duration::from_millis(120),
            tick: Duration::from_millis(400),
            ..settings()
        };
        let late = Arc::new(LateSaves::default());
        let app = queue(&db, owner, late.handlers(), settings);
        let id = enqueue(&app, owner);
        wait_for(|| app.jobs(), id, |j| j.state() == JobState::Running);

        // The other runner takes the expired lease and holds the job, as
        // while it runs it.
        let other = second_runner(&db);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let now = SystemTime::now();
            if JobRepository::lease(&*other, id, now, now + Duration::from_secs(60)).unwrap() {
                break;
            }
            assert!(Instant::now() < deadline, "the lease never ran out");
            std::thread::sleep(Duration::from_millis(5));
        }
        // This runner's next tick sees the lease gone and stops its run.
        late.release.store(true, Ordering::SeqCst);

        assert_eq!(late.saves(), [Saved::NotKept; 2]);
        let theirs = JobRepository::job(&*other, id).unwrap().unwrap();
        assert_eq!(theirs.external_handle(), None);
        assert_eq!(theirs.checkpoint(), None);
    }

    #[test]
    fn a_job_waiting_to_retry_keeps_waiting_after_a_restart() {
        let (db, owner) = memory_db();
        let mut job = Job::new(owner, JobKind::Countdown, "{}");
        job.start(SystemTime::now()).unwrap();
        job.fail_attempt(
            JobFailure::new(JobFailureKind::Simulated, "blip"),
            SystemTime::now(),
            &RetryPolicy {
                first_delay: Duration::from_secs(3600),
                ..RetryPolicy::default()
            },
        )
        .unwrap();
        JobRepository::save(&*db, &job).unwrap();

        let q = queue(&db, owner, handlers(|_, _| Ok(())), settings());
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(q.jobs()[0].state(), JobState::Queued);
    }

    #[test]
    fn a_job_retried_while_its_cancelled_run_stops_waits_for_that_run() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let running = Arc::new(AtomicU32::new(0));
        let overlapped = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let q = {
            let (runs, running, overlapped, release) = (
                Arc::clone(&runs),
                Arc::clone(&running),
                Arc::clone(&overlapped),
                Arc::clone(&release),
            );
            queue(
                &db,
                owner,
                handlers(move |_, cx| {
                    let run = runs.fetch_add(1, Ordering::SeqCst) + 1;
                    if running.fetch_add(1, Ordering::SeqCst) > 0 {
                        overlapped.store(true, Ordering::SeqCst);
                    }
                    if run == 1 {
                        until_stopped(cx);
                        // Slow to notice the stop, as a provider call is.
                        while !release.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                    }
                    running.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                }),
                settings(),
            )
        };
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        q.cancel(id).unwrap();
        q.retry(id).unwrap();

        // The retry waits while the cancelled run is still stopping.
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert_eq!(
            q.jobs().into_iter().find(|j| j.id() == id).unwrap().state(),
            JobState::Queued
        );

        // Then it runs once, and the stopped run's result is not its own.
        release.store(true, Ordering::SeqCst);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        assert!(!overlapped.load(Ordering::SeqCst), "two runs at once");
    }

    #[test]
    fn a_retried_run_can_be_cancelled_after_the_stopped_run_returned() {
        let (db, owner) = memory_db();
        let runs = Arc::new(AtomicU32::new(0));
        let release = Arc::new(AtomicBool::new(false));
        let q = {
            let (runs, release) = (Arc::clone(&runs), Arc::clone(&release));
            queue(
                &db,
                owner,
                handlers(move |_, cx| {
                    let run = runs.fetch_add(1, Ordering::SeqCst) + 1;
                    until_stopped(cx);
                    if run == 1 {
                        while !release.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                    }
                    Ok(())
                }),
                settings(),
            )
        };
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        q.cancel(id).unwrap();
        q.retry(id).unwrap();
        release.store(true, Ordering::SeqCst);
        wait_for(|| q.jobs(), id, |_| runs.load(Ordering::SeqCst) == 2);

        // The second run still hears a cancel.
        q.cancel(id).unwrap();
        let cancelled = wait_for(|| q.jobs(), id, |j| j.state() == JobState::Cancelled);
        assert_eq!(cancelled.state(), JobState::Cancelled);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(
            q.jobs().into_iter().find(|j| j.id() == id).unwrap().state(),
            JobState::Cancelled,
            "the stopped second run does not complete it"
        );
    }

    #[test]
    fn cancel_and_retry_check_the_job() {
        let (db, owner) = memory_db();
        let q = queue(
            &db,
            owner,
            handlers(|_, cx| {
                until_stopped(cx);
                Ok(())
            }),
            settings(),
        );
        assert!(matches!(
            q.cancel(JobId::new()),
            Err(JobActionError::NotFound)
        ));
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        assert!(matches!(q.retry(id), Err(JobActionError::NotAllowed(_))));
    }

    // Two runners (the app and the background agent) on one database.

    /// The same database as a second process opens it.
    fn second_runner(db: &Arc<Database>) -> Arc<Database> {
        Arc::new(db.other_runner())
    }

    fn agent_queue(
        db: &Arc<Database>,
        owner: ProfileId,
        handlers: HashMap<JobKind, Arc<dyn JobHandler>>,
        settings: JobSettings,
    ) -> JobQueue {
        JobQueue::start(
            Arc::clone(db) as Arc<dyn JobRepository>,
            owner,
            Runner {
                role: bardo_domain::RunnerRole::Agent,
                scope: None,
                paused: false,
            },
            handlers,
            settings,
            Redactor::new(),
        )
        .unwrap()
    }

    /// Quick ticks and short leases, so runners see each other soon.
    fn shared_settings() -> JobSettings {
        JobSettings {
            lease: Duration::from_millis(400),
            tick: Duration::from_millis(20),
            ..settings()
        }
    }

    #[test]
    fn two_runners_on_one_database_run_each_job_once() {
        let (db, owner) = memory_db();
        let ids: Vec<JobId> = (0..24)
            .map(|_| {
                let job = Job::new(owner, JobKind::Countdown, "{}");
                JobRepository::save(&*db, &job).unwrap();
                job.id()
            })
            .collect();
        let runs = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&runs);
        let run: Arc<RunFn> = Arc::new(move |_: &str, cx: &mut JobContext| {
            seen.lock().unwrap().push(cx.id());
            std::thread::sleep(Duration::from_millis(3));
            Ok(())
        });
        let app = queue(&db, owner, shared_handlers(&run), shared_settings());
        let agent_db = second_runner(&db);
        let agent = agent_queue(&agent_db, owner, shared_handlers(&run), shared_settings());

        for id in &ids {
            wait_for(|| app.jobs(), *id, |j| j.state() == JobState::Done);
            wait_for(|| agent.jobs(), *id, |j| j.state() == JobState::Done);
        }
        let runs = runs.lock().unwrap();
        for id in &ids {
            assert_eq!(runs.iter().filter(|run| *run == id).count(), 1, "{id}");
        }
        assert_eq!(runs.len(), ids.len());
    }

    #[test]
    fn a_job_the_other_runner_runs_is_left_to_it() {
        let (db, owner) = memory_db();
        let release = Arc::new(AtomicBool::new(false));
        let go = Arc::clone(&release);
        let agent_db = second_runner(&db);
        let agent = agent_queue(
            &agent_db,
            owner,
            handlers(move |_, cx| {
                cx.save_checkpoint("half", Progress::from_permille(500))
                    .unwrap();
                while !go.load(Ordering::SeqCst) && cx.sleep(Duration::from_millis(2)) {}
                Ok(())
            }),
            shared_settings(),
        );
        let id = enqueue(&agent, owner);
        wait_for(|| agent.jobs(), id, |j| j.checkpoint() == Some("half"));

        let ran_in_app = Arc::new(AtomicBool::new(false));
        let ran = Arc::clone(&ran_in_app);
        let app = queue(
            &db,
            owner,
            handlers(move |_, _| {
                ran.store(true, Ordering::SeqCst);
                Ok(())
            }),
            shared_settings(),
        );
        // The app sees it running elsewhere, at its last checkpoint.
        let shown = wait_for(|| app.jobs(), id, |j| j.state() == JobState::Running);
        assert_eq!(shown.progress(), Progress::from_permille(500));
        assert!(app.held_elsewhere(id));
        assert!(matches!(app.cancel(id), Err(JobActionError::Elsewhere)));
        assert_eq!(app.others()[0].role, bardo_domain::RunnerRole::Agent);

        release.store(true, Ordering::SeqCst);
        wait_for(|| app.jobs(), id, |j| j.state() == JobState::Done);
        assert!(!app.held_elsewhere(id));
        assert!(!ran_in_app.load(Ordering::SeqCst), "never ran in the app");
    }

    #[test]
    fn a_job_left_running_by_a_runner_that_died_resumes_in_the_other() {
        let (db, owner) = memory_db();
        // The agent's run never returns, as in a process that hung or was
        // killed: it stops renewing once its queue is gone.
        let unstick = Arc::new(AtomicBool::new(false));
        let stuck = Arc::clone(&unstick);
        let agent_db = second_runner(&db);
        let agent = agent_queue(
            &agent_db,
            owner,
            handlers(move |_, cx| {
                cx.save_checkpoint("step-1", Progress::from_permille(300))
                    .unwrap();
                while !stuck.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                Ok(())
            }),
            shared_settings(),
        );
        let id = enqueue(&agent, owner);
        wait_for(|| agent.jobs(), id, |j| j.checkpoint() == Some("step-1"));

        let resumed_from = Arc::new(Mutex::new(None::<String>));
        let seen = Arc::clone(&resumed_from);
        let app = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                *seen.lock().unwrap() = cx.checkpoint().map(str::to_owned);
                Ok(())
            }),
            shared_settings(),
        );
        assert!(
            wait_for(|| app.jobs(), id, |j| j.state() == JobState::Running).state()
                == JobState::Running
        );
        drop(agent);
        let done = wait_for(|| app.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(resumed_from.lock().unwrap().as_deref(), Some("step-1"));
        assert_eq!(done.attempts(), 1, "the cut attempt does not count");
        unstick.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_run_whose_lease_another_runner_took_is_not_saved_as_done() {
        let (db, owner) = memory_db();
        // Leases run out between ticks, as when the computer sleeps.
        let settings = JobSettings {
            lease: Duration::from_millis(120),
            tick: Duration::from_millis(400),
            ..settings()
        };
        let runs = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&runs);
        let app = queue(
            &db,
            owner,
            handlers(move |_, cx| {
                // The first run goes on until stopped and then returns as a
                // handler does when stopped: as if it ended well.
                if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                    cx.save_checkpoint("half", Progress::from_permille(500))
                        .unwrap();
                    until_stopped(cx);
                }
                Ok(())
            }),
            settings,
        );
        let id = enqueue(&app, owner);
        wait_for(|| app.jobs(), id, |j| j.checkpoint() == Some("half"));

        // The other runner takes the expired lease and queues the job again,
        // as it does with a job whose runner looks gone.
        let other = second_runner(&db);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let now = SystemTime::now();
            if JobRepository::lease(&*other, id, now, now + Duration::from_secs(60)).unwrap() {
                break;
            }
            assert!(Instant::now() < deadline, "the lease never ran out");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut job = JobRepository::job(&*other, id).unwrap().unwrap();
        job.interrupt().unwrap();
        JobRepository::save(&*other, &job).unwrap();
        JobRepository::release(&*other, id).unwrap();

        // The cut run's end is not saved over it: the job runs again.
        wait_for(|| app.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_paused_runner_starts_nothing_until_resumed() {
        let (db, owner) = memory_db();
        let agent = JobQueue::start(
            Arc::clone(&db) as Arc<dyn JobRepository>,
            owner,
            Runner {
                role: bardo_domain::RunnerRole::Agent,
                scope: None,
                paused: true,
            },
            handlers(|_, _| Ok(())),
            shared_settings(),
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&agent, owner);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(stored(&db, owner, id).state(), JobState::Queued);
        agent.pause(false);
        wait_for(|| agent.jobs(), id, |j| j.state() == JobState::Done);
    }

    #[test]
    fn a_runner_takes_only_the_jobs_in_its_scope() {
        let (db, owner) = memory_db();
        let mine = Job::new(owner, JobKind::Countdown, "mine");
        let other = Job::new(owner, JobKind::Countdown, "other");
        JobRepository::save(&*db, &mine).unwrap();
        JobRepository::save(&*db, &other).unwrap();
        let agent = JobQueue::start(
            Arc::clone(&db) as Arc<dyn JobRepository>,
            owner,
            Runner {
                role: bardo_domain::RunnerRole::Agent,
                scope: Some(Arc::new(|job: &Job| job.payload() == "mine")),
                paused: false,
            },
            handlers(|_, _| Ok(())),
            shared_settings(),
            Redactor::new(),
        )
        .unwrap();
        wait_for(|| agent.jobs(), mine.id(), |j| j.state() == JobState::Done);
        std::thread::sleep(Duration::from_millis(60));
        assert!(agent.jobs().iter().all(|job| job.id() != other.id()));
        assert_eq!(stored(&db, owner, other.id()).state(), JobState::Queued);
    }

    #[test]
    fn a_failed_save_changes_nothing() {
        struct Broken;
        impl JobRepository for Broken {
            fn list(&self, _: ProfileId) -> Result<Vec<Job>, RepositoryError> {
                Ok(Vec::new())
            }
            fn save(&self, _: &Job) -> Result<(), RepositoryError> {
                Err(RepositoryError("disk full".into()))
            }
        }

        let q = JobQueue::start(
            Arc::new(Broken),
            ProfileId::new(),
            Runner::app(),
            handlers(|_, _| Ok(())),
            settings(),
            Redactor::new(),
        )
        .unwrap();
        assert!(
            q.enqueue(Job::new(ProfileId::new(), JobKind::Countdown, "{}"))
                .is_err()
        );
        assert!(q.jobs().is_empty());
    }

    /// The database, except that saving a finished job fails the first
    /// `failures` times, as a write does when another runner's commit is
    /// stuck on a slow disk past the busy timeout.
    struct EndNotSaved {
        db: Arc<Database>,
        failures: Mutex<u32>,
    }

    impl EndNotSaved {
        fn new(db: &Arc<Database>, failures: u32) -> Arc<Self> {
            Arc::new(Self {
                db: Arc::clone(db),
                failures: Mutex::new(failures),
            })
        }

        fn failures_left(&self) -> u32 {
            *self.failures.lock().unwrap()
        }
    }

    impl JobRepository for EndNotSaved {
        fn list(&self, owner: ProfileId) -> Result<Vec<Job>, RepositoryError> {
            JobRepository::list(&*self.db, owner)
        }
        fn save(&self, job: &Job) -> Result<(), RepositoryError> {
            let failing = job.state() == JobState::Done && {
                let mut left = self.failures.lock().unwrap();
                let failing = *left > 0;
                *left = left.saturating_sub(1);
                failing
            };
            if failing {
                return Err(RepositoryError("database is locked".into()));
            }
            JobRepository::save(&*self.db, job)
        }
        fn job(&self, id: JobId) -> Result<Option<Job>, RepositoryError> {
            JobRepository::job(&*self.db, id)
        }
        fn lease(
            &self,
            id: JobId,
            now: SystemTime,
            until: SystemTime,
        ) -> Result<bool, RepositoryError> {
            JobRepository::lease(&*self.db, id, now, until)
        }
        fn renew(&self, ids: &[JobId], until: SystemTime) -> Result<Vec<JobId>, RepositoryError> {
            JobRepository::renew(&*self.db, ids, until)
        }
        fn release(&self, id: JobId) -> Result<(), RepositoryError> {
            JobRepository::release(&*self.db, id)
        }
        fn held_elsewhere(
            &self,
            owner: ProfileId,
            now: SystemTime,
        ) -> Result<std::collections::HashSet<JobId>, RepositoryError> {
            JobRepository::held_elsewhere(&*self.db, owner, now)
        }
        fn heartbeat(
            &self,
            role: bardo_domain::RunnerRole,
            started_at: SystemTime,
            now: SystemTime,
        ) -> Result<(), RepositoryError> {
            JobRepository::heartbeat(&*self.db, role, started_at, now)
        }
        fn runners(
            &self,
            since: SystemTime,
        ) -> Result<Vec<bardo_domain::RunnerSeen>, RepositoryError> {
            JobRepository::runners(&*self.db, since)
        }
        fn leave(&self) -> Result<(), RepositoryError> {
            JobRepository::leave(&*self.db)
        }
    }

    fn counting(runs: &Arc<AtomicU32>) -> HashMap<JobKind, Arc<dyn JobHandler>> {
        let counted = Arc::clone(runs);
        handlers(move |_, _| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }

    #[test]
    fn a_finished_run_whose_end_is_not_saved_does_not_run_again() {
        let (db, owner) = memory_db();
        let repository = EndNotSaved::new(&db, 1);
        let runs = Arc::new(AtomicU32::new(0));
        let q = JobQueue::start(
            Arc::clone(&repository) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            counting(&runs),
            shared_settings(),
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&q, owner);

        // The end is saved on a later tick, and the run is not started again.
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        let deadline = Instant::now() + PATIENCE;
        while stored(&db, owner, id).state() != JobState::Done {
            assert!(Instant::now() < deadline, "the end was never saved");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(repository.failures_left(), 0);
        // A few more ticks: nothing runs it again.
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert_eq!(stored(&db, owner, id).state(), JobState::Done);
        assert_eq!(
            q.jobs().iter().find(|j| j.id() == id).unwrap().state(),
            JobState::Done
        );
    }

    #[test]
    fn the_other_runner_leaves_a_finished_run_alone_until_its_end_is_saved() {
        let (db, owner) = memory_db();
        // The end fails to save for about 100 ticks, longer than a lease.
        let settings = JobSettings {
            lease: Duration::from_secs(1),
            ..shared_settings()
        };
        let repository = EndNotSaved::new(&db, 100);
        let runs = Arc::new(AtomicU32::new(0));
        let app = JobQueue::start(
            Arc::clone(&repository) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            counting(&runs),
            settings,
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&app, owner);
        wait_for(|| app.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(stored(&db, owner, id).state(), JobState::Running);
        assert!(app.busy(), "an unsaved end keeps the runner busy");

        // The agent starts while storage still says running.
        let agent_db = second_runner(&db);
        let agent = agent_queue(&agent_db, owner, counting(&runs), settings);
        let deadline = Instant::now() + PATIENCE;
        while stored(&db, owner, id).state() != JobState::Done {
            assert!(Instant::now() < deadline, "the end was never saved");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(repository.failures_left(), 0);
        wait_for(|| agent.jobs(), id, |j| j.state() == JobState::Done);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(!app.busy());
    }

    #[test]
    fn a_closing_runner_saves_an_unsaved_end_before_it_goes() {
        let (db, owner) = memory_db();
        // No tick comes before the close: only the closing queue saves it
        // again, and its first try fails too.
        let repository = EndNotSaved::new(&db, 3);
        let q = JobQueue::start(
            Arc::clone(&repository) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            handlers(|_, _| Ok(())),
            JobSettings {
                tick: Duration::from_secs(600),
                ..shared_settings()
            },
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(stored(&db, owner, id).state(), JobState::Running);
        drop(q);
        assert_eq!(repository.failures_left(), 0);
        assert_eq!(stored(&db, owner, id).state(), JobState::Done);
    }

    /// The database, with renewing leases failing while asked to (a busy
    /// database, a computer that slept).
    struct RenewFails {
        db: Arc<Database>,
        failing: AtomicBool,
        /// How many saves of a done job fail yet.
        end_failures: AtomicU32,
    }

    impl RenewFails {
        fn new(db: &Arc<Database>) -> Arc<Self> {
            Arc::new(Self {
                db: Arc::clone(db),
                failing: AtomicBool::new(false),
                end_failures: AtomicU32::new(0),
            })
        }

        fn fail(&self, failing: bool) {
            self.failing.store(failing, Ordering::SeqCst);
        }
    }

    impl JobRepository for RenewFails {
        fn list(&self, owner: ProfileId) -> Result<Vec<Job>, RepositoryError> {
            JobRepository::list(&*self.db, owner)
        }
        fn save(&self, job: &Job) -> Result<(), RepositoryError> {
            if job.state() == JobState::Done
                && self
                    .end_failures
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                        left.checked_sub(1)
                    })
                    .is_ok()
            {
                return Err(RepositoryError("database is locked".into()));
            }
            JobRepository::save(&*self.db, job)
        }
        fn job(&self, id: JobId) -> Result<Option<Job>, RepositoryError> {
            JobRepository::job(&*self.db, id)
        }
        fn lease(
            &self,
            id: JobId,
            now: SystemTime,
            until: SystemTime,
        ) -> Result<bool, RepositoryError> {
            JobRepository::lease(&*self.db, id, now, until)
        }
        fn renew(&self, ids: &[JobId], until: SystemTime) -> Result<Vec<JobId>, RepositoryError> {
            if self.failing.load(Ordering::SeqCst) {
                return Err(RepositoryError("database is locked".into()));
            }
            JobRepository::renew(&*self.db, ids, until)
        }
        fn release(&self, id: JobId) -> Result<(), RepositoryError> {
            JobRepository::release(&*self.db, id)
        }
        fn held_elsewhere(
            &self,
            owner: ProfileId,
            now: SystemTime,
        ) -> Result<std::collections::HashSet<JobId>, RepositoryError> {
            JobRepository::held_elsewhere(&*self.db, owner, now)
        }
        fn heartbeat(
            &self,
            role: bardo_domain::RunnerRole,
            started_at: SystemTime,
            now: SystemTime,
        ) -> Result<(), RepositoryError> {
            JobRepository::heartbeat(&*self.db, role, started_at, now)
        }
        fn runners(
            &self,
            since: SystemTime,
        ) -> Result<Vec<bardo_domain::RunnerSeen>, RepositoryError> {
            JobRepository::runners(&*self.db, since)
        }
        fn leave(&self) -> Result<(), RepositoryError> {
            JobRepository::leave(&*self.db)
        }
    }

    /// A run held at its outside work (an upload, a paid generation) until
    /// let go, that never asks whether it should stop; `then` runs before
    /// it returns.
    struct HeldRun {
        runs: AtomicU32,
        go: AtomicBool,
    }

    impl HeldRun {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                runs: AtomicU32::new(0),
                go: AtomicBool::new(false),
            })
        }

        fn handlers(
            self: &Arc<Self>,
            then: impl Fn(&mut JobContext) + Send + Sync + 'static,
        ) -> HashMap<JobKind, Arc<dyn JobHandler>> {
            let held = Arc::clone(self);
            handlers(move |_, cx| {
                if held.runs.fetch_add(1, Ordering::SeqCst) == 0 {
                    while !held.go.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    then(cx);
                }
                Ok(())
            })
        }

        fn let_go(&self) {
            self.go.store(true, Ordering::SeqCst);
        }

        fn runs(&self) -> u32 {
            self.runs.load(Ordering::SeqCst)
        }
    }

    /// Starts a queue on `repository` and a job on it, held in its first
    /// run, and makes renewing fail until the queue gives the lease up.
    fn lease_given_up(
        db: &Arc<Database>,
        owner: ProfileId,
        held: &Arc<HeldRun>,
        then: impl Fn(&mut JobContext) + Send + Sync + 'static,
    ) -> (JobQueue, Arc<RenewFails>, JobId) {
        let repository = RenewFails::new(db);
        let q = JobQueue::start(
            Arc::clone(&repository) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            held.handlers(then),
            JobSettings {
                lease: Duration::from_millis(120),
                tick: Duration::from_millis(20),
                ..settings()
            },
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Running);
        repository.fail(true);
        let probe = q.probe();
        let deadline = Instant::now() + PATIENCE;
        while !probe.gave_up(id) {
            assert!(Instant::now() < deadline, "the lease was never given up");
            std::thread::sleep(Duration::from_millis(2));
        }
        repository.fail(false);
        (q, repository, id)
    }

    /// The other runner takes the job's lease once it ran out.
    fn other_takes(other: &Database, id: JobId) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let now = SystemTime::now();
            if JobRepository::lease(other, id, now, now + Duration::from_secs(60)).unwrap() {
                return;
            }
            assert!(Instant::now() < deadline, "the lease never ran out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until the job's handler returned.
    fn returned(q: &JobQueue, id: JobId) {
        let probe = q.probe();
        let deadline = Instant::now() + PATIENCE;
        while probe.runs(id) {
            assert!(Instant::now() < deadline, "the run never returned");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn stored_until(db: &Database, owner: ProfileId, id: JobId, state: JobState) {
        let deadline = Instant::now() + PATIENCE;
        while stored(db, owner, id).state() != state {
            assert!(Instant::now() < deadline, "storage never said {state:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_run_that_ends_after_its_lease_was_given_up_is_saved_as_done() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        let (q, _repository, id) = lease_given_up(&db, owner, &held, |_| {});

        // Nobody took the job: the run's end is saved, and it does not run
        // again.
        held.let_go();
        stored_until(&db, owner, id, JobState::Done);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(held.runs(), 1);
        assert_eq!(stored(&db, owner, id).state(), JobState::Done);
    }

    #[test]
    fn a_run_that_ends_after_its_lease_was_given_up_leaves_a_job_another_runner_holds() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        let (q, _repository, id) = lease_given_up(&db, owner, &held, |_| {});

        // The other runner takes the expired lease before the run ends.
        let other = second_runner(&db);
        other_takes(&other, id);
        held.let_go();
        returned(&q, id);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            stored(&db, owner, id).state(),
            JobState::Running,
            "the end is not saved over the other runner's job"
        );
        assert_eq!(held.runs(), 1);
    }

    #[test]
    fn a_run_that_learned_it_should_stop_after_its_lease_was_given_up_is_not_saved() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        // It asks before it returns, and stops as told.
        let told = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&told);
        let (q, _repository, id) = lease_given_up(&db, owner, &held, move |cx| {
            asked.store(cx.should_stop(), Ordering::SeqCst);
        });

        held.let_go();
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert!(told.load(Ordering::SeqCst), "the run was told to stop");
        assert_eq!(held.runs(), 2, "the stopped run went again");
    }

    #[test]
    fn a_run_that_goes_on_past_a_refused_closing_note_is_saved_as_done() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        // Its last note is refused, which it only logs, as handlers do with
        // a note kept for the screen once the work is in.
        let refused = Arc::new(AtomicBool::new(false));
        let noted = Arc::clone(&refused);
        let (q, _repository, id) = lease_given_up(&db, owner, &held, move |cx| {
            let note = cx.save_checkpoint("taken in", Progress::from_permille(1000));
            noted.store(note.is_err(), Ordering::SeqCst);
        });

        held.let_go();
        stored_until(&db, owner, id, JobState::Done);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        assert!(refused.load(Ordering::SeqCst), "the run lost the job");
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(held.runs(), 1);
    }

    #[test]
    fn a_run_that_ends_after_its_lease_was_given_up_keeps_a_cancel_from_another_window() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        let (q, _repository, id) = lease_given_up(&db, owner, &held, |_| {});

        // Another window cancels the job while nobody holds its lease.
        let other = second_runner(&db);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let mut job = stored(&other, owner, id);
            job.cancel().unwrap();
            if JobRepository::save(&*other, &job).is_ok() {
                break;
            }
            assert!(Instant::now() < deadline, "the lease never ran out");
            std::thread::sleep(Duration::from_millis(5));
        }
        held.let_go();
        returned(&q, id);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(stored(&db, owner, id).state(), JobState::Cancelled);
        assert_eq!(held.runs(), 1);
    }

    #[test]
    fn an_unsaved_end_is_saved_once_another_runner_queued_the_job_and_let_go() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        let (q, repository, id) = lease_given_up(&db, owner, &held, |_| {});

        // The other runner finds the lease run out, queues the job again
        // and lets go, as it does with a job whose runner looks gone.
        let other = second_runner(&db);
        other_takes(&other, id);
        let mut job = stored(&other, owner, id);
        job.interrupt().unwrap();
        JobRepository::save(&*other, &job).unwrap();
        JobRepository::release(&*other, id).unwrap();

        // The run ends, and its first save fails (the database is busy).
        repository.end_failures.store(1, Ordering::SeqCst);
        held.let_go();
        stored_until(&db, owner, id, JobState::Done);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(held.runs(), 1, "the finished run does not go again");
        assert_eq!(repository.end_failures.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_run_that_ends_as_the_app_closes_is_saved_as_done() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let (db, owner) = database_with_profile(Database::open(&path).unwrap());
        let held = HeldRun::new();
        // The closing queue waits for the run however slow the machine is.
        let patient = JobSettings {
            closing_wait: PATIENCE,
            ..settings()
        };
        let first = queue(&db, owner, held.handlers(|_| {}), patient);
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.state() == JobState::Running);

        // The run ends once the queue has started closing.
        let letter = {
            let (held, queue) = (Arc::clone(&held), first.probe());
            std::thread::spawn(move || {
                while !queue.closing() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                held.let_go();
            })
        };
        drop(first);
        letter.join().unwrap();
        assert_eq!(stored(&db, owner, id).state(), JobState::Done);
        drop(db);

        let reopened = Arc::new(Database::open(&path).unwrap());
        let second = queue(&reopened, owner, held.handlers(|_| {}), settings());
        wait_for(|| second.jobs(), id, |j| j.state() == JobState::Done);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(held.runs(), 1, "the finished run does not go again");
    }

    #[test]
    fn a_run_that_learned_the_app_is_closing_is_not_saved_as_done() {
        let (db, owner) = memory_db();
        let held = HeldRun::new();
        let patient = JobSettings {
            closing_wait: PATIENCE,
            ..settings()
        };
        let told = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&told);
        let first = queue(
            &db,
            owner,
            held.handlers(move |cx| asked.store(cx.should_stop(), Ordering::SeqCst)),
            patient,
        );
        let id = enqueue(&first, owner);
        wait_for(|| first.jobs(), id, |j| j.state() == JobState::Running);
        let letter = {
            let (held, queue) = (Arc::clone(&held), first.probe());
            std::thread::spawn(move || {
                while !queue.closing() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                held.let_go();
            })
        };
        drop(first);
        letter.join().unwrap();
        assert!(told.load(Ordering::SeqCst), "the run was told to stop");
        assert_eq!(
            stored(&db, owner, id).state(),
            JobState::Running,
            "the next runner resumes it"
        );
    }

    #[test]
    fn a_finished_run_whose_end_is_not_saved_cannot_be_cancelled() {
        let (db, owner) = memory_db();
        let repository = EndNotSaved::new(&db, u32::MAX);
        let q = JobQueue::start(
            Arc::clone(&repository) as Arc<dyn JobRepository>,
            owner,
            Runner::app(),
            handlers(|_, _| Ok(())),
            shared_settings(),
            Redactor::new(),
        )
        .unwrap();
        let id = enqueue(&q, owner);
        wait_for(|| q.jobs(), id, |j| j.state() == JobState::Done);
        // Storage still says running; the queue keeps its own copy.
        assert_eq!(stored(&db, owner, id).state(), JobState::Running);
        assert!(matches!(q.cancel(id), Err(JobActionError::NotAllowed(_))));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            q.jobs().iter().find(|j| j.id() == id).unwrap().state(),
            JobState::Done
        );
    }

    // Use cases through `Bardo`, with the real test job.

    fn fast(steps: u32) -> TestJob {
        TestJob {
            steps,
            step: Duration::from_millis(20),
            fail_at_step: None,
        }
    }

    fn start(db: &Arc<Database>) -> Bardo {
        let repositories = Repositories {
            backups: Arc::new(bardo_storage::MemoryBackups::default()),
            installers: Arc::new(bardo_storage::MemoryInstallers::default()),
            models: Arc::new(bardo_storage::MemoryInstallers::default()),
            installer_runner: Arc::new(bardo_storage::MemoryInstallerRunner::default()),
            youtube_data: Arc::new(crate::testing::FakeYouTubeData::default()),
            profiles: Box::new(Arc::clone(db)),
            tours: Box::new(Arc::clone(db)),
            agent_task: Arc::new(bardo_storage::MemoryAgentTask::default()),
            channels: Arc::clone(db) as _,
            projects: Arc::clone(db) as _,
            jobs: Arc::clone(db) as Arc<dyn JobRepository>,
            themes: Arc::clone(db) as _,
            templates: Arc::clone(db) as _,
            scripts: Arc::clone(db) as _,
            personas: Arc::clone(db) as _,
            products: Arc::clone(db) as _,
            world: Arc::clone(db) as _,
            shown_pictures: Arc::clone(db) as _,
            sharing: Arc::clone(db) as _,
            styles: Arc::clone(db) as _,
            reference_videos: Arc::clone(db) as _,
            source_videos: Arc::clone(db) as _,
            readings: Arc::clone(db) as _,
            footage: Arc::clone(db) as _,
            highlights: Arc::clone(db) as _,
            highlight_videos: Arc::clone(db) as _,
            highlight_makings: Arc::clone(db) as _,
            runs_ahead: Arc::clone(db) as _,
            soundtracks: Arc::clone(db) as _,
            word_lists: Arc::clone(db) as _,
            channel_marks: Arc::clone(db) as _,
            narrated_parts: Arc::clone(db) as _,
            caption_translations: Arc::clone(db) as _,
            highlight_pieces: Arc::clone(db) as _,
            commentary_excerpts: Arc::clone(db) as _,
            dossiers: Arc::clone(db) as _,
            reviews: Arc::clone(db) as _,
            provider_files: Arc::clone(db) as _,
            help: Arc::clone(db) as _,
            packages: Arc::new(bardo_storage::LocalPackages::new(Arc::clone(db))),
            world_files: Arc::new(bardo_storage::MemoryWorldFiles::default()),
            ads: Arc::clone(db) as _,
            end_cards: Arc::clone(db) as _,
            ad_exports: Arc::clone(db) as _,
            narrations: Arc::clone(db) as _,
            captures: Arc::clone(db) as _,
            staging: Arc::clone(db) as _,
            scene_plans: Arc::clone(db) as _,
            scene_chats: Arc::clone(db) as _,
            timelines: Arc::clone(db) as _,
            media_assets: Arc::clone(db) as _,
            media_rights: Arc::clone(db) as _,
            media_pool: Arc::clone(db) as _,
            custom_banks: Arc::clone(db) as _,
            pool_thumbnails: Arc::new(bardo_storage::MemoryPoolThumbnails::default()),
            miniatures: Arc::new(bardo_storage::MemoryMiniatures::default()),
            bank_keys: Arc::new(bardo_storage::MemorySecretStore::default()),
            bridges: Arc::clone(db) as _,
            music_prompts: Arc::clone(db) as _,
            music_tracks: Arc::clone(db) as _,
            thumbnails: Arc::clone(db) as _,
            chapters: Arc::clone(db) as _,
            network_accounts: Arc::clone(db) as _,
            connections: Arc::clone(db) as _,
            renders: Arc::clone(db) as _,
            exports: Arc::clone(db) as _,
            publications: Arc::clone(db) as _,
            cut_suggestions: Arc::clone(db) as _,
            localizations: Arc::clone(db) as _,
            export_files: Arc::new(bardo_storage::MemoryExportFiles::default()),
            costs: Arc::clone(db) as _,
            files: Arc::new(bardo_storage::MemoryProjectFiles::default()),
            folders: Arc::clone(db) as _,
            project_folders: bardo_storage::MemoryProjectFolders::for_database(db),
            removals: Arc::clone(db) as _,
            trash: Arc::new(bardo_storage::MemoryTrash::default()),
            places: crate::test_places(),
            voice_samples: Arc::new(bardo_storage::MemoryVoiceSamples::default()),
            research: Arc::clone(db) as _,
            project_keys: Arc::clone(db) as _,
            secrets: Arc::new(MemorySecretStore::default()),
            connection_secrets: Arc::new(MemorySecretStore::default()),
        };
        Bardo::start_with(
            repositories,
            crate::testing::providers(),
            Some("en-US"),
            settings(),
        )
        .unwrap()
    }

    #[test]
    fn the_test_job_shows_live_progress_and_finishes() {
        let app = start(&Arc::new(Database::open_in_memory().unwrap()));
        app.jobs.hold_test_jobs(Some(2));
        let id = app.start_test_job(fast(5)).unwrap();

        let midway = wait_for(
            || app.jobs(),
            id,
            |j| j.state() == JobState::Running && j.progress() > Progress::ZERO,
        );
        assert!(midway.progress() < Progress::DONE);
        app.jobs.hold_test_jobs(None);
        let done = wait_for(|| app.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(done.checkpoint(), Some("5"));
        assert_eq!(app.job_groups().finished, [done]);

        // It says when it ended, and no cost: it paid for nothing.
        let end = wait_end(&app, id);
        assert_eq!(end.cost, None);
        let when = app.short_time_text(end.at);
        assert_eq!(app.job_end_text(&end), format!("Ended {when}"));
        let cost = |amount, unpriced| JobEnd {
            cost: Some(JobCost {
                amount: bardo_domain::Money::from_cents(amount),
                unpriced,
            }),
            ..end
        };
        assert_eq!(
            app.job_end_text(&cost(21, false)),
            format!("Ended {when} · $0.21")
        );
        assert_eq!(app.job_end_text(&cost(0, false)), format!("Ended {when}"));
        assert_eq!(
            app.job_end_text(&cost(0, true)),
            format!("Ended {when} · cost unknown")
        );
    }

    /// How the job ended, once the database has it.
    fn wait_end(app: &Bardo, id: JobId) -> JobEnd {
        for _ in 0..200 {
            if let Some(end) = app.job_ends().get(&id) {
                return *end;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the job never ended");
    }

    #[test]
    fn the_failing_test_job_ends_with_a_clear_error_and_can_be_retried() {
        let app = start(&Arc::new(Database::open_in_memory().unwrap()));
        let id = app
            .start_test_job(TestJob {
                fail_at_step: Some(2),
                ..fast(4)
            })
            .unwrap();

        let failed = wait_for(|| app.jobs(), id, |j| j.state() == JobState::Failed);
        assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Simulated);
        assert_eq!(failed.attempts(), 3);
        assert_eq!(
            failed.checkpoint(),
            Some("2"),
            "steps before the failure stay done"
        );
        assert_eq!(app.job_groups().failed, [failed]);

        // Paused, or it could fail again before the test looks.
        app.jobs.pause(true);
        app.retry_job(id).unwrap();
        assert_eq!(app.jobs()[0].state(), JobState::Queued);
    }

    #[test]
    fn closing_the_app_mid_test_job_resumes_it_from_the_last_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let open = || Arc::new(Database::open(&path).unwrap());

        let app = start(&open());
        let owner = app.profile().id;
        app.jobs.hold_test_jobs(Some(3));
        let id = app.start_test_job(fast(5)).unwrap();
        wait_for(|| app.jobs(), id, |j| j.checkpoint() == Some("3"));
        drop(app);

        // What the next start resumes from, read before it does.
        let closed = stored(&open(), owner, id);
        assert_eq!(closed.checkpoint(), Some("3"));
        assert_eq!(closed.progress(), Progress::of(3, 5));
        assert!(closed.state().is_active());

        let restarted = start(&open());
        let done = wait_for(|| restarted.jobs(), id, |j| j.state() == JobState::Done);
        assert_eq!(done.attempts(), 1);
    }

    #[test]
    fn groups_split_jobs_for_the_panel() {
        let owner = ProfileId::new();
        let now = SystemTime::now();
        let make = |state: JobState| {
            let mut job = Job::new(owner, JobKind::Countdown, "{}");
            if state != JobState::Queued {
                job.start(now).unwrap();
            }
            match state {
                JobState::Done => job.complete().unwrap(),
                JobState::Cancelled => job.cancel().unwrap(),
                JobState::Failed => job
                    .fail_attempt(JobFailure::unexpected("x"), now, &RetryPolicy::default())
                    .unwrap(),
                JobState::Queued | JobState::Running => {}
            }
            job
        };
        let jobs = vec![
            make(JobState::Done),
            make(JobState::Running),
            make(JobState::Queued),
            make(JobState::Failed),
            make(JobState::Cancelled),
            make(JobState::Queued),
        ];

        let groups = JobGroups::group(jobs.clone());
        assert_eq!(groups.running, [jobs[1].clone()]);
        assert_eq!(groups.queued, [jobs[2].clone(), jobs[5].clone()]);
        assert_eq!(groups.failed, [jobs[3].clone()]);
        assert_eq!(groups.finished, [jobs[4].clone(), jobs[0].clone()]);
        assert_eq!(groups.active(), 3);
        assert!(JobGroups::group(Vec::new()).is_empty());
    }

    #[test]
    fn the_plan_cannot_take_over_a_job_with_research_left() {
        use crate::costs::PlannedCall;
        use bardo_domain::CostPurpose;
        let writing = PlannedCall::new(Provider::Claude, CostPurpose::DossierWriting, 1);
        let research =
            PlannedCall::new(Provider::Claude, CostPurpose::DossierResearch, 1).on_the_web();
        assert!(!research_left(&[]));
        assert!(!research_left(std::slice::from_ref(&writing)));
        assert!(research_left(&[writing, research]));
    }
}
