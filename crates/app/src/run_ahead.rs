//! Running a video ahead (#506, ADR-0058, `docs/spec/run-ahead.md`): Bardo
//! takes the video's next steps by itself, up to a last stage the user
//! chose, on risks the user accepted.
//!
//! A run ahead is no job and has no way to a provider of its own. It takes
//! the step the Overview shows as the video's next one, through the call
//! that step's stage makes, and its jobs are those the stage would queue.
//! Bardo's window decides again whenever a job ends, the video changes and
//! Bardo opens ([`Bardo::advance_runs_ahead`]); what comes next is read
//! from the video and its jobs, so a restart between two steps takes none
//! twice (ADR-0030).

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use bardo_domain::{
    AcceptedRisks, CostPurpose, Dossier, DossierEntryId, EntryState, Generation, HaltReason, Job,
    JobFailureKind, JobId, JobKind, JobState, KeyOf, LAST_STAGES, Mark, Marks, Money, MoneyError,
    Provider, RISK_STATEMENT, RepositoryError, RunAhead, RunAheadChoices, RunAheadId, RunAheadStep,
    RunFacts, RunHalt, RunMove, RunNext, RunState, RunStep, RunStepKind, Script, SeenHow, Stage,
    StepKind, StepOutcome, Unseen, UnseenKind, UnseenThing, VideoProject, VideoProjectId,
    last_stages_from,
};

use crate::checker::CheckHeld;
use crate::claims_check::NarrationClaims;
use crate::costs::{BudgetConsent, PlannedCall, SpendEstimate};
use crate::dossier_check::NarrationDossier;
use crate::jobs::running_ahead;
use crate::overview::{NextStep, Posts, capitalized, next_step};
use crate::production::typed_cap;
use crate::publications::whole_millis;
use crate::readings::reading_failure;
use crate::video_models::video_of_payload;
use crate::{Bardo, CheckerError, DossierError, KeyState, ScriptError, Text};

/// The most steps a run ahead takes in one go: more than it has. Only the
/// steps that are done at once come one after another.
const STEPS_AT_ONCE: usize = 8;

/// Why a video cannot be run ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunRefusal {
    /// It has one going.
    Going,
    Archived,
    /// The folder of its project cannot be found.
    FolderAway,
    /// Posted, or its post is on its way.
    Posted,
    /// Its narration is a performance capture's: the takes are the user's
    /// to make.
    Capture,
    /// No stage Bardo runs ahead to is left.
    NothingAhead,
}

#[derive(Debug, thiserror::Error)]
pub enum RunAheadError {
    #[error("video project not found")]
    ProjectNotFound,
    #[error("the video cannot be run ahead: {0:?}")]
    Refused(RunRefusal),
    /// The risks were not accepted as they are stated now.
    #[error("the risks were not accepted")]
    RisksNotAccepted,
    /// The last stage is not one it can go through.
    #[error("the last stage is not offered")]
    LastStage,
    /// Through Dossier, with neither the research nor the story bible.
    #[error("nothing was asked of the dossier")]
    NothingAsked,
    #[error("the dossier needs a mark")]
    NoMark,
    #[error("invalid spend cap")]
    CapInvalid,
    /// The cap reads as an amount, but not as one to be sure of.
    #[error("spend cap: {0}")]
    CapAmount(MoneyError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Why the cap typed in the form was not taken.
fn cap_refused(error: ScriptError) -> RunAheadError {
    match error {
        ScriptError::CapAmount(error) => RunAheadError::CapAmount(error),
        ScriptError::Repository(error) => RunAheadError::Repository(error),
        ScriptError::ProjectNotFound => RunAheadError::ProjectNotFound,
        _ => RunAheadError::CapInvalid,
    }
}

impl RunAheadError {
    pub fn message(&self) -> Text {
        match self {
            RunAheadError::ProjectNotFound => Text::ProjectNotFound,
            RunAheadError::Refused(refusal) => refusal.message(),
            RunAheadError::RisksNotAccepted => Text::RunAheadNotAccepted,
            RunAheadError::LastStage => Text::RunAheadNothingAhead,
            RunAheadError::NothingAsked => Text::RunAheadNothingAsked,
            RunAheadError::NoMark => Text::RunAheadNoMark,
            RunAheadError::CapInvalid => Text::SpendCapInvalid,
            RunAheadError::CapAmount(error) => Text::MoneyError(*error),
            RunAheadError::Repository(_) => Text::RunAheadNotSaved,
        }
    }
}

impl RunRefusal {
    pub fn message(self) -> Text {
        match self {
            RunRefusal::Going => Text::RunAheadGoing,
            RunRefusal::Archived => Text::RunAheadArchived,
            RunRefusal::FolderAway => Text::RunAheadFolderAway,
            RunRefusal::Posted => Text::RunAheadPosted,
            RunRefusal::Capture => Text::RunAheadCapture,
            RunRefusal::NothingAhead => Text::RunAheadNothingAhead,
        }
    }
}

/// What the run form asks about a video, before anything is started.
#[derive(Debug, Clone, PartialEq)]
pub struct RunForm {
    pub project: VideoProjectId,
    pub refusal: Option<RunRefusal>,
    /// The stages it may be asked to go through, in order.
    pub last_stages: Vec<Stage>,
    /// Whether it asks what comes before the script: its dossier holds no
    /// confirmed entry.
    pub before_script: bool,
    /// The marks of the dossier it has; `None` when a research or a bible
    /// starts one, with the marks the form asks for.
    pub marks: Option<Marks>,
    /// How many entries wait for the user already: it halts at them.
    pub waiting: usize,
    /// The choices it starts with: the last ones of its channel, as far as
    /// this video has them.
    pub choices: RunAheadChoices,
    pub spent: Money,
    pub cap: Option<Money>,
}

/// What a run ahead would spend, and where it would likely halt.
#[derive(Debug, Clone, PartialEq)]
pub struct RunEstimate {
    /// Every paid step up to its last stage: a research and a story bible
    /// at the most they can cost.
    pub estimate: SpendEstimate,
    /// The cap it was held against.
    pub cap: Option<Money>,
    /// The first step it would not pay for, and why.
    pub halt: Option<RunHalt>,
}

/// What the user started a run ahead with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOrder {
    pub choices: RunAheadChoices,
    /// The spend cap as typed in the form; `None` leaves the video's.
    pub cap: Option<String>,
    /// The risk statement the user ticked, by its version.
    pub accepted: Option<u32>,
}

/// What a run ahead that is going does now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunNow {
    /// A step of its own is at work.
    Step(RunStepKind, Box<Job>),
    /// Another job of the video is: it waits.
    Waiting,
    /// Its project's folder cannot be found, or its project is archived:
    /// it goes on once it is back.
    Held,
}

/// A video's latest run ahead, as its strip shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct RunView {
    pub run: RunAhead,
    /// `None` once it ended.
    pub now: Option<RunNow>,
    /// What the video has spent, and what of it this run ahead did.
    pub spent: Money,
    pub run_spent: Money,
    pub cap: Option<Money>,
    /// The step that failed or was stopped, for what it says.
    pub job: Option<Box<Job>>,
}

/// A thing nobody looked at since a run ahead made or confirmed it.
#[derive(Debug, Clone, PartialEq)]
pub struct UnseenItem {
    pub thing: UnseenThing,
    /// What an entry says, or how a script starts.
    pub label: String,
    /// A fact or a myth with a digit in it: *Confirm all waiting* would have
    /// left it to be read.
    pub numbers: bool,
    pub made_at: SystemTime,
    /// What the job that wrote it cost; `None` for an entry, which came
    /// with others.
    pub cost: Option<Money>,
}

/// A video's unseen list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnseenList {
    /// By stage, then those with digits first.
    pub items: Vec<UnseenItem>,
    /// The flags the check of a script nobody looked at left open.
    pub flags: usize,
    /// The findings its AI review left open (#790).
    pub findings: usize,
}

impl UnseenList {
    pub fn at(&self, stage: Stage) -> impl Iterator<Item = &UnseenItem> {
        self.items
            .iter()
            .filter(move |item| item.thing.kind.stage() == stage)
    }

    pub fn is_unseen(&self, thing: UnseenThing) -> bool {
        self.items.iter().any(|item| item.thing == thing)
    }
}

/// How taking a step went.
enum Taken {
    Yes,
    /// Something else is at work on the same thing.
    Later,
    Halted(RunHalt),
}

/// Whether a video at `next` has a stage Bardo can run it ahead to: what
/// shows *Run ahead…* beside its stages.
pub fn can_run_ahead(next: &NextStep) -> bool {
    match next {
        NextStep::Do(action) => !last_stages_from(action.stage, true).is_empty(),
        NextStep::Working(stage) => LAST_STAGES.contains(stage),
        NextStep::WaitingOnPost { .. } | NextStep::Finished => false,
    }
}

/// The step a job of a run ahead is.
fn step_of(job: &Job) -> Option<RunStepKind> {
    match job.kind() {
        JobKind::ScriptGeneration | JobKind::Localization => Some(RunStepKind::WriteScript),
        JobKind::DossierResearch => Bardo::dossier_job_wrote(job).map(|(bible, _)| {
            if bible {
                RunStepKind::StoryBible
            } else {
                RunStepKind::Research
            }
        }),
        _ => None,
    }
}

/// Why an estimate that asks halts a run ahead: a run ahead answers no
/// question, so the first thing asked is the reason.
fn asked(estimate: &SpendEstimate) -> HaltReason {
    if estimate.cap.is_some() {
        return HaltReason::SpendCap;
    }
    if let Some(over) = estimate.over_budget().next() {
        return HaltReason::Budget {
            provider: KeyOf(over.provider),
        };
    }
    match estimate.unpriced.first() {
        Some((provider, model)) => HaltReason::NoPrice {
            provider: KeyOf(*provider),
            model: model.clone(),
        },
        None => HaltReason::NotStarted,
    }
}

/// Why a model that cannot do the AI checks halts a run ahead (#787).
fn checker_halt(error: CheckerError) -> HaltReason {
    match error {
        CheckerError::MissingKey(of) => HaltReason::CheckerNoKey {
            provider: KeyOf(of.provider()),
        },
        CheckerError::Gone(of) => HaltReason::CheckerGone {
            provider: KeyOf(of.provider()),
        },
    }
}

impl Bardo {
    fn run_video(&self, id: VideoProjectId) -> Result<VideoProject, RunAheadError> {
        self.themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(RunAheadError::ProjectNotFound)
    }

    /// The video's next step, as the Overview shows it; `None` when its
    /// stages do not read.
    fn next_of(&self, video: VideoProjectId) -> Option<NextStep> {
        let (stages, estimates) = self.stages_of(video)?;
        let posts = Posts::of(&self.publications.publications(video).ok()?);
        Some(next_step(&stages, posts, &estimates))
    }

    /// Whether a job of the video is at work, whoever started it. An AI
    /// review (#789) changes nothing of the video: no step waits for one.
    fn video_busy(&self, video: VideoProjectId, jobs: &[Job]) -> bool {
        jobs.iter()
            .filter(|job| job.kind() != JobKind::ContentReview)
            .any(|job| self.at_work(job) && video_of_payload(job.payload()) == Some(video))
    }

    /// Why the video cannot be run ahead, in the order the form says it.
    /// What only its stages can tell comes with `next`.
    fn run_refusal(
        &self,
        video: &VideoProject,
        next: Option<&NextStep>,
    ) -> Result<Option<RunRefusal>, RepositoryError> {
        if self.archived_videos().contains(&video.id) {
            return Ok(Some(RunRefusal::Archived));
        }
        if self.folder_book.watch.holds_video(video.id) {
            let owner = video
                .channel
                .and_then(|channel| self.project_of_channel(channel));
            let away = match owner {
                Some(owner) => self.folder_book.watch.waiting().contains(&owner),
                None => true,
            };
            return Ok(Some(if away {
                RunRefusal::FolderAway
            } else {
                RunRefusal::Archived
            }));
        }
        if self
            .runs_ahead
            .latest_run(video.id)?
            .is_some_and(|run| run.is_going())
        {
            return Ok(Some(RunRefusal::Going));
        }
        if matches!(
            next,
            Some(NextStep::WaitingOnPost { .. } | NextStep::Finished)
                | Some(NextStep::Working(Stage::Publish))
        ) {
            return Ok(Some(RunRefusal::Posted));
        }
        let narration = self.narrations.narration(video.id)?;
        if self.capture_of(narration.as_ref(), video.id)?.is_some() {
            return Ok(Some(RunRefusal::Capture));
        }
        Ok(None)
    }

    /// Whether the video shows *Run ahead…*: it has a stage to be run ahead
    /// to, and no run ahead is going.
    pub fn run_ahead_offered(&self, video: VideoProjectId) -> bool {
        self.runs_ahead
            .latest_run(video)
            .is_ok_and(|run| run.is_none_or(|run| !run.is_going()))
            && self.next_of(video).is_some_and(|next| can_run_ahead(&next))
    }

    /// The run form of a video.
    pub fn run_ahead_form(&self, video: VideoProjectId) -> Result<RunForm, RunAheadError> {
        let video = self.run_video(video)?;
        let next = self.next_of(video.id);
        let dossier = if video.is_ad() || video.is_highlight() {
            None
        } else {
            self.dossiers.dossier(video.id)?
        };
        let before_script = !video.is_ad()
            && !video.is_highlight()
            && dossier.as_ref().is_none_or(|held| held.confirmed() == 0);
        // A job at a stage may leave the video there or take it on.
        let stage = next.as_ref().and_then(NextStep::stage);
        let last_stages = stage
            .map(|stage| last_stages_from(stage, before_script))
            .unwrap_or_default();
        let refusal = self
            .run_refusal(&video, next.as_ref())?
            .or_else(|| last_stages.is_empty().then_some(RunRefusal::NothingAhead));
        let remembered = self
            .runs_ahead
            .last_run_choices(self.profile.id, video.channel)?;
        let mut choices = remembered.unwrap_or(RunAheadChoices {
            depth: self.default_research_depth(&video),
            ..RunAheadChoices::default()
        });
        if !last_stages.contains(&choices.last)
            && let Some(last) = last_stages.last()
        {
            choices.last = *last;
        }
        let marks = dossier.as_ref().map(Dossier::marks);
        if let Some(marks) = marks {
            choices.marks = marks;
        } else if choices.marks == Marks::default() && !video.is_loose() {
            // As *Start the dossier* suggests for a video from a theme.
            choices.marks = choices.marks.with(Mark::Fact, true);
        }
        choices = self.asked_of(before_script, choices);
        // Through Dossier there is nothing to do without one of them.
        if choices.last == Stage::Dossier
            && !choices.research
            && !choices.bible
            && last_stages.contains(&Stage::Script)
        {
            choices.last = Stage::Script;
        }
        Ok(RunForm {
            project: video.id,
            refusal,
            last_stages,
            before_script,
            marks,
            waiting: dossier.as_ref().map_or(0, Dossier::waiting),
            choices,
            spent: self.project_spend(video.id)?,
            cap: video.spend_cap.amount(self.video_format(&video)?),
        })
    }

    /// `choices` without what this video has no place for: a research of
    /// nothing but fiction, a story bible without fiction, and both where
    /// the form does not ask.
    fn asked_of(&self, before_script: bool, choices: RunAheadChoices) -> RunAheadChoices {
        RunAheadChoices {
            research: choices.research && before_script && choices.can_research(),
            bible: choices.bible && before_script && choices.can_write_bible(),
            ..choices
        }
    }

    /// The paid calls of each step a run ahead of the video would take, up
    /// to its last stage.
    fn run_calls(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RunAheadError> {
        let mut steps = Vec::new();
        if choices.research || choices.bible {
            let dossier = match self.dossiers.dossier(video.id)? {
                Some(dossier) => dossier,
                None => Dossier::new(video.id, choices.marks, SystemTime::now())
                    .map_err(|_| RunAheadError::NoMark)?,
            };
            let (research, bible) = self
                .dossier_calls_ahead(video, &dossier, choices.depth)
                .map_err(|error| match error {
                    DossierError::Repository(error) => RunAheadError::Repository(error),
                    _ => RunAheadError::ProjectNotFound,
                })?;
            if choices.research {
                steps.push((RunStepKind::Research, research));
            }
            if choices.bible {
                steps.push((RunStepKind::StoryBible, vec![bible]));
            }
        }
        if choices.last != Stage::Dossier {
            match self.script_calls_ahead(video) {
                Ok(mut calls) => {
                    // The dossier it is about to fill is checked against too.
                    let checks = calls
                        .iter()
                        .any(|call| call.purpose == CostPurpose::DossierCheck);
                    if !checks && !steps.is_empty() {
                        calls.push(PlannedCall::new(
                            Provider::Claude,
                            CostPurpose::DossierCheck,
                            1,
                        ));
                    }
                    steps.push((RunStepKind::WriteScript, calls));
                }
                Err(ScriptError::Repository(error)) => return Err(error.into()),
                // A template that does not read: the step says so itself.
                Err(error) => tracing::warn!(%error, "could not price a run ahead's script"),
            }
        }
        Ok(steps)
    }

    /// The key the step needs and nobody saved.
    fn missing_key(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
    ) -> Result<Option<Provider>, RepositoryError> {
        let payer = self.payer_of(video)?;
        if step == RunStepKind::Research && self.research_key_state_for(payer) == KeyState::NotSet {
            return Ok(Some(self.claude_route.choice.research().provider()));
        }
        Ok(
            (self.key_state_for(payer, Provider::Claude) == KeyState::NotSet)
                .then(|| self.claude_route.choice.text().provider()),
        )
    }

    /// What the step's `calls` lack before they can be sent: the key that
    /// writes, or what the AI checks among them need.
    fn step_lacks(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
        calls: &[PlannedCall],
    ) -> Result<Option<HaltReason>, RepositoryError> {
        if let Some(provider) = self.missing_key(video, step)? {
            return Ok(Some(HaltReason::MissingKey {
                provider: KeyOf(provider),
            }));
        }
        Ok(match self.checks_ready(self.payer_of(video)?, calls) {
            Err(CheckHeld::Checker(error)) => Some(checker_halt(error)),
            // The writer checks, and its key was looked for above.
            Ok(()) | Err(CheckHeld::WriterKey) => None,
        })
    }

    /// What a run ahead of the video with `choices` would spend, and where
    /// it would halt with `cap`, as typed in the form, as the video's.
    pub fn run_ahead_estimate(
        &self,
        video: VideoProjectId,
        choices: &RunAheadChoices,
        cap: &str,
    ) -> Result<RunEstimate, RunAheadError> {
        let cap = typed_cap(cap).map_err(cap_refused)?;
        let video = self.run_video(video)?;
        let _writing = self.writing_for(video.id);
        let payer = self.payer_of(video.id)?;
        let spent = self.project_spend(video.id)?;
        let waiting = if video.is_ad() {
            0
        } else {
            self.dossiers
                .dossier(video.id)?
                .map_or(0, |dossier| dossier.waiting())
        };
        let mut halt = (waiting > 0).then(|| {
            RunHalt::new(HaltReason::Yours {
                step: StepKind::ReviewDossier(waiting),
            })
        });
        let mut calls = Vec::new();
        let mut estimate = SpendEstimate::default();
        for (step, of_step) in self.run_calls(&video, choices)? {
            let lacks = match halt {
                Some(_) => None,
                None => self.step_lacks(video.id, step, &of_step)?,
            };
            calls.extend(of_step);
            estimate = self.estimate_for(payer, &calls)?;
            if halt.is_some() {
                continue;
            }
            halt = if lacks.is_some() {
                lacks
            } else if cap.is_some_and(|cap| spent.saturating_add(estimate.total()) > cap) {
                Some(HaltReason::SpendCap)
            } else {
                estimate.asks().then(|| asked(&estimate))
            }
            .map(|reason| RunHalt::at(reason, step));
        }
        Ok(RunEstimate {
            estimate,
            cap,
            halt,
        })
    }

    /// Starts a run ahead of the video and takes its first step. Everything
    /// the form checks is checked again.
    pub fn start_run_ahead(
        &self,
        video: VideoProjectId,
        order: &RunOrder,
    ) -> Result<RunAheadId, RunAheadError> {
        if order.accepted != Some(RISK_STATEMENT) {
            return Err(RunAheadError::RisksNotAccepted);
        }
        let form = self.run_ahead_form(video)?;
        if let Some(refusal) = form.refusal {
            return Err(RunAheadError::Refused(refusal));
        }
        let video = self.run_video(video)?;
        let mut choices = order.choices;
        if !form.last_stages.contains(&choices.last) {
            return Err(RunAheadError::LastStage);
        }
        if let Some(marks) = form.marks {
            choices.marks = marks;
        }
        if form.before_script
            && (choices.research || choices.bible)
            && choices.marks == Marks::default()
        {
            return Err(RunAheadError::NoMark);
        }
        choices = self.asked_of(form.before_script, choices);
        if choices.last == Stage::Dossier && !choices.research && !choices.bible {
            return Err(RunAheadError::NothingAsked);
        }
        if let Some(cap) = &order.cap {
            self.set_spend_cap(video.id, cap).map_err(cap_refused)?;
        }
        let now = whole_millis(SystemTime::now());
        let run = RunAhead {
            id: RunAheadId::new(),
            project: video.id,
            owner: self.profile.id,
            channel: video.channel,
            owner_project: self.payer_of(video.id)?,
            choices,
            accepted: AcceptedRisks {
                at: now,
                statement: RISK_STATEMENT,
            },
            state: RunState::Going,
            started_at: now,
            continued_at: None,
            ended_at: None,
            closed: false,
        };
        if !self.runs_ahead.start_run(&run)? {
            return Err(RunAheadError::Refused(RunRefusal::Going));
        }
        // What was asked stays asked where the video had no place for it.
        let remembered = RunAheadChoices {
            research: if form.before_script {
                choices.research
            } else {
                order.choices.research
            },
            bible: if form.before_script {
                choices.bible
            } else {
                order.choices.bible
            },
            ..choices
        };
        if let Err(error) =
            self.runs_ahead
                .save_last_run_choices(self.profile.id, video.channel, &remembered)
        {
            tracing::warn!(%error, "could not keep the choices of a run ahead");
        }
        tracing::info!(last = choices.last.code(), "started a run ahead");
        let id = run.id;
        self.advance_run(run);
        Ok(id)
    }

    /// Halts the video's run ahead: nothing new starts. A job it queued that
    /// still waits for its turn is cancelled, so it is never paid for; one at
    /// work goes on, and what it saves is unseen.
    pub fn stop_run_ahead(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        let Some(run) = self
            .runs_ahead
            .latest_run(video)?
            .filter(|run| run.owner == self.profile.id && run.is_going())
        else {
            return Ok(());
        };
        let jobs = self.jobs();
        let step = self
            .own_jobs(&run, &jobs)?
            .into_iter()
            .find(|job| self.at_work(job))
            .and_then(step_of);
        let id = run.id;
        self.end_run(
            run,
            RunState::Halted(RunHalt {
                reason: HaltReason::Stopped,
                at: step,
            }),
        )?;
        for job in jobs.iter().filter(|job| job.run_ahead() == Some(id)) {
            if let Err(error) = self.jobs.cancel_unstarted(job.id()) {
                tracing::warn!(%error, "could not cancel a stopped run ahead's job");
            }
        }
        Ok(())
    }

    /// Takes the video's halted run ahead on, with the choices and the
    /// accepted risks it started with. What it halted at is settled: the
    /// user saw it.
    pub fn continue_run_ahead(&self, video: VideoProjectId) -> Result<(), RunAheadError> {
        let video = self.run_video(video)?;
        let Some(mut run) = self
            .runs_ahead
            .latest_run(video.id)?
            .filter(RunAhead::can_continue)
        else {
            return Ok(());
        };
        // Whether anything is left to do is for the run ahead to tell.
        let next = self.next_of(video.id);
        if let Some(refusal) = self.run_refusal(&video, next.as_ref())? {
            return Err(RunAheadError::Refused(refusal));
        }
        let jobs = self.jobs();
        self.adopt_jobs(&run, &jobs)?;
        let taken = self.taken(&run, &jobs)?;
        let steps: Vec<RunAheadStep> = taken
            .into_iter()
            .map(|(step, outcome)| RunAheadStep {
                settled: step.settled || run.settles(&step, outcome),
                ..step
            })
            .collect();
        self.runs_ahead.settle_run_steps(run.id, &steps)?;
        run.state = RunState::Going;
        run.continued_at = Some(whole_millis(SystemTime::now()));
        run.ended_at = None;
        run.closed = false;
        self.runs_ahead.save_run(&run)?;
        self.advance_run(run);
        Ok(())
    }

    /// Closes what the video shows of a run ahead that ended.
    pub fn close_run_ahead(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        match self.runs_ahead.latest_run(video)? {
            Some(run) if run.owner == self.profile.id && !run.is_going() => {
                self.runs_ahead.save_run(&RunAhead {
                    closed: true,
                    ..run
                })
            }
            _ => Ok(()),
        }
    }

    /// Whether a run ahead is going, so Bardo's window keeps deciding.
    pub fn runs_ahead_go_on(&self) -> bool {
        self.runs_ahead
            .runs_going(self.profile.id)
            .is_ok_and(|runs| !runs.is_empty())
    }

    /// Takes every run ahead as far as it goes now: call it when Bardo
    /// opens, whenever a job starts, ends or is stopped, and when a video
    /// changes. Whether one of them moved.
    pub fn advance_runs_ahead(&self) -> bool {
        let runs = match self.runs_ahead.runs_going(self.profile.id) {
            Ok(runs) => runs,
            Err(error) => {
                tracing::warn!(%error, "could not read the runs ahead");
                return false;
            }
        };
        let mut moved = false;
        for run in runs {
            moved |= self.advance_run(run);
        }
        moved
    }

    fn end_run(&self, run: RunAhead, state: RunState) -> Result<(), RepositoryError> {
        let (code, halt) = state.stored();
        tracing::info!(
            state = code,
            halt = halt.unwrap_or_default(),
            "a run ahead ended"
        );
        self.runs_ahead.save_run(&RunAhead {
            state,
            ended_at: Some(whole_millis(SystemTime::now())),
            ..run
        })
    }

    /// Takes one run ahead on until it waits or ends. Whether it moved.
    fn advance_run(&self, run: RunAhead) -> bool {
        let mut moved = false;
        for _ in 0..STEPS_AT_ONCE {
            let (state, stepped) = match self.advance_once(&run) {
                Ok(step) => step,
                Err(error) => {
                    // Nothing was decided: it is read again next time.
                    tracing::warn!(%error, "could not read a run ahead's video");
                    return moved;
                }
            };
            moved |= stepped;
            if let Some(state) = state {
                if let Err(error) = self.end_run(run, state) {
                    tracing::warn!(%error, "could not keep how a run ahead ended");
                }
                return true;
            }
            if !stepped {
                return moved;
            }
        }
        moved
    }

    /// Decides once: the state it ends in, if it does, and whether it took
    /// a step.
    fn advance_once(&self, run: &RunAhead) -> Result<(Option<RunState>, bool), RepositoryError> {
        let jobs = self.jobs();
        self.adopt_jobs(run, &jobs)?;
        self.note_made(run.project)?;
        let Some(video) = self.themes.project(run.project)? else {
            return Ok((
                Some(RunState::Halted(RunHalt::new(HaltReason::Gone))),
                false,
            ));
        };
        let gone = self.archived_videos().contains(&video.id)
            || video.channel != run.channel
            || self.payer_of(video.id)? != run.owner_project;
        if !gone && self.folder_book.watch.holds_video(video.id) {
            return Ok((None, false));
        }
        let taken = self.taken(run, &jobs)?;
        let busy = self.video_busy(video.id, &jobs);
        // A video's stages are costly to read: only once nothing of it runs.
        let next = if gone || busy {
            RunNext::Working
        } else {
            match self.next_of(video.id) {
                Some(NextStep::Do(action)) => RunNext::Do {
                    stage: action.stage,
                    step: action.step,
                },
                Some(NextStep::Working(_)) => RunNext::Working,
                Some(NextStep::WaitingOnPost { .. } | NextStep::Finished) => RunNext::Posted,
                None => {
                    return Err(RepositoryError(
                        "the stages of the video do not read".into(),
                    ));
                }
            }
        };
        let (own_waiting, others_waiting) = if busy || video.is_ad() || video.is_highlight() {
            (Vec::new(), 0)
        } else {
            self.waiting_entries(run, &jobs)?
        };
        let facts = RunFacts {
            gone,
            busy,
            next,
            own_waiting,
            others_waiting,
            flags: if busy { 0 } else { self.open_flags(&video)? },
            taken,
        };
        Ok(match run.choices.decide(&facts) {
            RunMove::Wait => (None, false),
            RunMove::Reached => (Some(RunState::Reached), false),
            RunMove::Halt(halt) => (Some(RunState::Halted(halt)), false),
            RunMove::Take(step) => match self.take(run, &video, &step)? {
                Taken::Yes => (None, true),
                Taken::Later => (None, false),
                Taken::Halted(halt) => (Some(RunState::Halted(halt)), false),
            },
        })
    }

    /// The jobs the run ahead queued.
    fn own_jobs<'a>(
        &self,
        run: &RunAhead,
        jobs: &'a [Job],
    ) -> Result<Vec<&'a Job>, RepositoryError> {
        let steps: HashSet<JobId> = self
            .runs_ahead
            .run_steps(run.id)?
            .iter()
            .filter_map(|step| step.job)
            .collect();
        Ok(jobs
            .iter()
            .filter(|job| job.run_ahead() == Some(run.id) || steps.contains(&job.id()))
            .collect())
    }

    /// Notes the step of each job the run ahead queued that has none: Bardo
    /// closed between the two.
    fn adopt_jobs(&self, run: &RunAhead, jobs: &[Job]) -> Result<(), RepositoryError> {
        let queued: Vec<&Job> = jobs
            .iter()
            .filter(|job| job.run_ahead() == Some(run.id))
            .collect();
        if queued.is_empty() {
            return Ok(());
        }
        let steps = self.runs_ahead.run_steps(run.id)?;
        for job in queued {
            if steps.iter().all(|step| step.job != Some(job.id()))
                && let Some(kind) = step_of(job)
            {
                self.note_step(run, kind, String::new(), Some(job.id()))?;
            }
        }
        Ok(())
    }

    fn note_step(
        &self,
        run: &RunAhead,
        kind: RunStepKind,
        things: String,
        job: Option<JobId>,
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.add_run_step(
            run.id,
            &RunAheadStep {
                kind,
                things,
                job,
                at: whole_millis(SystemTime::now()),
                settled: false,
            },
        )
    }

    /// The steps the run ahead took and how each ended.
    fn taken(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<Vec<(RunAheadStep, StepOutcome)>, RepositoryError> {
        let by_id: HashMap<JobId, &Job> = jobs.iter().map(|job| (job.id(), job)).collect();
        Ok(self
            .runs_ahead
            .run_steps(run.id)?
            .into_iter()
            .map(|step| {
                let outcome = match step.job.and_then(|id| by_id.get(&id)) {
                    // Done at once, or a job taken off the list: what it
                    // left is read from the video, and the same step for
                    // the same things is not taken twice.
                    None => StepOutcome::Done,
                    Some(job) if self.at_work(job) => StepOutcome::Working,
                    Some(job) => match job.state() {
                        JobState::Done => StepOutcome::Done,
                        JobState::Cancelled if job.never_ran() => StepOutcome::NotStarted,
                        JobState::Cancelled => StepOutcome::Cancelled,
                        _ => StepOutcome::Failed,
                    },
                };
                (step, outcome)
            })
            .collect())
    }

    /// The waiting entries of the video's dossier this run ahead's own jobs
    /// wrote, and how many others wait.
    fn waiting_entries(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<(Vec<DossierEntryId>, usize), RepositoryError> {
        let Some(dossier) = self.dossiers.dossier(run.project)? else {
            return Ok((Vec::new(), 0));
        };
        let own: HashSet<DossierEntryId> = self
            .own_jobs(run, jobs)?
            .into_iter()
            .filter_map(Self::dossier_job_wrote)
            .flat_map(|(_, entries)| entries)
            .collect();
        let (own, others): (Vec<_>, Vec<_>) = dossier
            .entries()
            .iter()
            .filter(|entry| entry.state == EntryState::Suggested)
            .map(|entry| entry.id)
            .partition(|id| own.contains(id));
        Ok((own, others.len()))
    }

    /// The flags the check of the video's script leaves open.
    fn open_flags(&self, video: &VideoProject) -> Result<usize, RepositoryError> {
        let script = self.scripts.script(video.id)?;
        let claims = match self.narration_claims(video, script.as_ref())? {
            Some(NarrationClaims::Unbacked(open)) => open,
            _ => 0,
        };
        let dossier = match self.narration_dossier(video, script.as_ref())? {
            Some(NarrationDossier::Open(open)) => open,
            _ => 0,
        };
        Ok(claims + dossier)
    }

    /// Takes a step through the call its stage makes, asking what the stage
    /// asks.
    fn take(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        step: &RunStep,
    ) -> Result<Taken, RepositoryError> {
        let kind = step.kind();
        let queued = match step {
            RunStep::ConfirmEntries(entries) => {
                return self.confirm_entries(run, entries, step.things());
            }
            RunStep::Research => self.dossier_step(run, video, kind, || {
                self.research_dossier(video.id, run.choices.depth, "", BudgetConsent::Ask)
            }),
            RunStep::StoryBible => self.dossier_step(run, video, kind, || {
                self.write_story_bible(video.id, "", BudgetConsent::Ask)
            }),
            RunStep::WriteScript => {
                match running_ahead(run.id, || {
                    self.generate_script(video.id, BudgetConsent::Ask)
                }) {
                    Ok(job) => Ok(job),
                    Err(ScriptError::Busy) => return Ok(Taken::Later),
                    Err(ScriptError::OverBudget(estimate)) => Err(asked(&estimate)),
                    Err(ScriptError::MissingKey(_)) => Err(self.no_key(video.id, kind)?),
                    Err(ScriptError::Checker(error)) => Err(checker_halt(error)),
                    Err(ScriptError::Repository(error)) => return Err(error),
                    Err(ScriptError::BriefNotConfirmed) => Err(HaltReason::Yours {
                        step: StepKind::ConfirmBrief,
                    }),
                    Err(ScriptError::BriefNotReady) => Err(HaltReason::Yours {
                        step: StepKind::CompleteBrief,
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "a run ahead's script did not start");
                        Err(HaltReason::NotStarted)
                    }
                }
            }
        };
        match queued {
            Ok(job) => {
                self.note_step(run, kind, step.things(), Some(job))?;
                Ok(Taken::Yes)
            }
            Err(reason) => Ok(Taken::Halted(RunHalt::at(reason, kind))),
        }
    }

    fn no_key(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
    ) -> Result<HaltReason, RepositoryError> {
        let _writing = self.writing_for(video);
        Ok(match self.missing_key(video, step)? {
            Some(provider) => HaltReason::MissingKey {
                provider: KeyOf(provider),
            },
            None => HaltReason::NotStarted,
        })
    }

    /// Queues a research or a story bible, starting the dossier with the
    /// marks chosen when the video has none.
    fn dossier_step(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        kind: RunStepKind,
        queue: impl FnOnce() -> Result<JobId, DossierError>,
    ) -> Result<JobId, HaltReason> {
        match self.start_dossier(video.id, run.choices.marks) {
            Ok(_) | Err(DossierError::AlreadyStarted) => {}
            Err(error) => {
                tracing::warn!(%error, "a run ahead's dossier did not start");
                return Err(HaltReason::NotStarted);
            }
        }
        running_ahead(run.id, queue).map_err(|error| match error {
            DossierError::OverBudget(estimate) => asked(&estimate),
            DossierError::MissingKey => self
                .no_key(video.id, kind)
                .unwrap_or(HaltReason::NotStarted),
            error => {
                tracing::warn!(%error, "a run ahead's dossier step did not start");
                HaltReason::NotStarted
            }
        })
    }

    /// Confirms entries the run ahead's own jobs wrote. They are noted as
    /// unseen first: Bardo closing in between leaves none confirmed and
    /// taken for read.
    fn confirm_entries(
        &self,
        run: &RunAhead,
        entries: &[DossierEntryId],
        things: String,
    ) -> Result<Taken, RepositoryError> {
        let now = whole_millis(SystemTime::now());
        let unseen: Vec<Unseen> = entries
            .iter()
            .map(|entry| Unseen {
                project: run.project,
                thing: UnseenThing::entry(*entry),
                run: Some(run.id),
                made_at: now,
                seen: None,
            })
            .collect();
        self.runs_ahead.note_unseen(&unseen)?;
        let confirmed = self.change_dossier(run.project, |dossier, now| {
            for entry in entries {
                dossier.set_state(*entry, EntryState::Confirmed, now)?;
            }
            Ok(())
        });
        match confirmed {
            Ok(_) => {
                self.note_step(run, RunStepKind::ConfirmEntries, things, None)?;
                Ok(Taken::Yes)
            }
            Err(DossierError::Busy) => Ok(Taken::Later),
            Err(DossierError::Repository(error)) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's entries were not confirmed");
                Ok(Taken::Halted(RunHalt::at(
                    HaltReason::NotStarted,
                    RunStepKind::ConfirmEntries,
                )))
            }
        }
    }

    // What is unseen.

    /// The run ahead whose job wrote a script.
    fn run_that_wrote(&self, generation: &Generation) -> Option<RunAheadId> {
        let wrote = generation.job?;
        self.jobs()
            .iter()
            .find(|job| job.id() == wrote)
            .and_then(Job::run_ahead)
    }

    /// Notes the script a run ahead's job wrote as unseen, unless it has a
    /// state already. The job may end after its run ahead was stopped, or be
    /// retried from Jobs, so it is read from the script and not from a step.
    fn note_made(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        if self.runs_ahead.latest_run(video)?.is_none() {
            return Ok(());
        }
        let Some(script) = self.scripts.script(video)? else {
            return Ok(());
        };
        let generation = script.source().generation();
        let Some(run) = self.run_that_wrote(generation) else {
            return Ok(());
        };
        self.runs_ahead.note_unseen(&[Unseen {
            project: video,
            thing: UnseenThing::script(generation.id),
            run: Some(run),
            made_at: generation.generated_at,
            seen: None,
        }])
    }

    /// The user did something with `script` themselves.
    pub(crate) fn saw_script(&self, script: &Script, how: SeenHow) -> Result<(), RepositoryError> {
        let generation = script.source().generation();
        let thing = UnseenThing::script(generation.id);
        let now = whole_millis(SystemTime::now());
        if let Some(run) = self.run_that_wrote(generation) {
            self.runs_ahead.note_unseen(&[Unseen {
                project: generation.project,
                thing,
                run: Some(run),
                made_at: generation.generated_at,
                seen: Some((now, how)),
            }])?;
        }
        self.runs_ahead
            .mark_seen(generation.project, &[thing], now, how)
    }

    /// The user did something with entries of the video's dossier
    /// themselves.
    pub(crate) fn saw_entries(
        &self,
        video: VideoProjectId,
        entries: &[DossierEntryId],
    ) -> Result<(), RepositoryError> {
        let things: Vec<UnseenThing> = entries.iter().copied().map(UnseenThing::entry).collect();
        self.runs_ahead.mark_seen(
            video,
            &things,
            whole_millis(SystemTime::now()),
            SeenHow::Edited,
        )
    }

    /// How many things of each video nobody looked at yet, for those of
    /// `videos` with any.
    pub fn unseen_counts(
        &self,
        videos: impl IntoIterator<Item = VideoProjectId>,
    ) -> HashMap<VideoProjectId, usize> {
        videos
            .into_iter()
            .filter_map(|video| match self.unseen_list(video) {
                Ok(list) => (!list.items.is_empty()).then_some((video, list.items.len())),
                Err(error) => {
                    tracing::warn!(%error, "could not read what a run ahead left unseen");
                    None
                }
            })
            .collect()
    }

    /// What of the video nobody looked at yet.
    pub fn unseen_list(&self, video: VideoProjectId) -> Result<UnseenList, RepositoryError> {
        self.note_made(video)?;
        let unseen: Vec<Unseen> = self
            .runs_ahead
            .unseen(video)?
            .into_iter()
            .filter(|unseen| unseen.seen.is_none())
            .collect();
        if unseen.is_empty() {
            return Ok(UnseenList::default());
        }
        let Some(project) = self.themes.project(video)? else {
            return Ok(UnseenList::default());
        };
        let dossier = self.dossiers.dossier(video)?;
        let script = self.scripts.script(video)?;
        let mut items = Vec::new();
        let (mut flags, mut findings) = (0, 0);
        for one in unseen {
            match one.thing.kind {
                UnseenKind::DossierEntry => {
                    // One that is gone, or that waits after all, has
                    // nothing to look at.
                    if let Some(entry) = dossier
                        .as_ref()
                        .and_then(|dossier| dossier.entry(one.thing.id.into()))
                        .filter(|entry| entry.state == EntryState::Confirmed)
                    {
                        items.push(UnseenItem {
                            thing: one.thing,
                            label: match &entry.name {
                                Some(name) => format!("{name}: {}", entry.text),
                                None => entry.text.clone(),
                            },
                            numbers: entry.checks_numbers(),
                            made_at: one.made_at,
                            cost: None,
                        });
                    }
                }
                UnseenKind::Script => {
                    if let Some(script) = script.as_ref().filter(|script| {
                        UnseenThing::script(script.source().generation().id) == one.thing
                    }) {
                        flags = self.open_flags(&project)?;
                        findings = self.open_script_findings(video, script)?;
                        items.push(UnseenItem {
                            thing: one.thing,
                            label: script
                                .text()
                                .sentences()
                                .first()
                                .map(|first| (*first).to_owned())
                                .unwrap_or_default(),
                            numbers: false,
                            made_at: one.made_at,
                            cost: match script.source().generation().job {
                                Some(job) => Some(self.spent_by(video, &HashSet::from([job]))?),
                                None => None,
                            },
                        });
                    }
                }
            }
        }
        // By stage, those with digits first; the rest as they were noted.
        items.sort_by_key(|item| {
            let stage = item.thing.kind.stage();
            let place = Stage::ALL.iter().position(|one| *one == stage);
            (place, !item.numbers)
        });
        Ok(UnseenList {
            items,
            flags,
            findings,
        })
    }

    /// The user looked at these.
    pub fn mark_seen(
        &self,
        video: VideoProjectId,
        things: &[UnseenThing],
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.mark_seen(
            video,
            things,
            whole_millis(SystemTime::now()),
            SeenHow::Marked,
        )
    }

    // What is shown.

    fn spent_by(
        &self,
        video: VideoProjectId,
        jobs: &HashSet<JobId>,
    ) -> Result<Money, RepositoryError> {
        let rates = self.cost_book.rates()?;
        Ok(self
            .cost_book
            .costs
            .project_costs(video)?
            .into_iter()
            .filter(|record| record.job.is_some_and(|job| jobs.contains(&job)))
            .map(|record| record.priced_with(&rates).cost.amount())
            .sum())
    }

    /// The video's latest run ahead, unless the user closed it.
    pub fn run_ahead(&self, video: VideoProjectId) -> Result<Option<RunView>, RepositoryError> {
        let Some(run) = self
            .runs_ahead
            .latest_run(video)?
            .filter(|run| run.owner == self.profile.id && !run.closed)
        else {
            return Ok(None);
        };
        let Some(project) = self.themes.project(video)? else {
            return Ok(None);
        };
        let jobs = self.jobs();
        let mut own: HashSet<JobId> = self
            .own_jobs(&run, &jobs)?
            .into_iter()
            .map(Job::id)
            .collect();
        own.extend(
            self.runs_ahead
                .run_steps(run.id)?
                .iter()
                .filter_map(|step| step.job),
        );
        let latest = jobs.iter().rev().find(|job| own.contains(&job.id()));
        let job = match &run.state {
            RunState::Halted(halt) if halt.reason == HaltReason::JobFailed => {
                latest.cloned().map(Box::new)
            }
            _ => None,
        };
        Ok(Some(RunView {
            now: run.is_going().then(|| self.run_now(&run, &jobs, &own)),
            spent: self.project_spend(video)?,
            run_spent: self.spent_by(video, &own)?,
            cap: project.spend_cap.amount(self.video_format(&project)?),
            job,
            run,
        }))
    }

    fn run_now(&self, run: &RunAhead, jobs: &[Job], own: &HashSet<JobId>) -> RunNow {
        let step = jobs
            .iter()
            .find(|job| own.contains(&job.id()) && self.at_work(job));
        match step.and_then(|job| Some((step_of(job)?, job))) {
            Some((kind, job)) => RunNow::Step(kind, Box::new(job.clone())),
            None if self.folder_book.watch.holds_video(run.project) => RunNow::Held,
            None => RunNow::Waiting,
        }
    }

    /// The runs ahead the Overview says a line about: the latest of each
    /// video, going or halted, unless the user closed it.
    pub fn runs_ahead_shown(&self) -> HashMap<VideoProjectId, RunAhead> {
        match self.runs_ahead.runs_open(self.profile.id) {
            Ok(runs) => runs
                .into_iter()
                .filter(|run| run.state != RunState::Reached)
                .map(|run| (run.project, run))
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "could not read the runs ahead");
                HashMap::new()
            }
        }
    }

    /// The line a video with a run ahead has in place of its next step.
    pub fn run_line(&self, run: &RunAhead) -> String {
        match &run.state {
            RunState::Going => {
                let jobs = self.jobs();
                let own: HashSet<JobId> = self
                    .own_jobs(run, &jobs)
                    .unwrap_or_default()
                    .into_iter()
                    .map(Job::id)
                    .collect();
                self.text_with(
                    Text::RunAheadLineGoing,
                    &[("step", &self.run_now_text(&self.run_now(run, &jobs, &own)))],
                )
            }
            RunState::Halted(halt) => self.text_with(
                Text::RunAheadLineHalted,
                &[("reason", &self.run_halt_reason(halt))],
            ),
            RunState::Reached => self.run_reached_text(run),
        }
    }

    pub fn run_reached_text(&self, run: &RunAhead) -> String {
        self.text_with(
            Text::RunAheadReached,
            &[("stage", &self.text(Text::StageName(run.choices.last)))],
        )
    }

    /// What a run ahead that is going does, on a line of its own.
    pub fn run_now_line(&self, now: &RunNow) -> String {
        capitalized(&self.run_now_text(now))
    }

    /// The same inside a sentence.
    fn run_now_text(&self, now: &RunNow) -> String {
        self.text(match now {
            RunNow::Step(kind, _) => Text::RunAheadStep(*kind),
            RunNow::Waiting => Text::RunAheadWaiting,
            RunNow::Held => Text::RunAheadHeld,
        })
        .into_owned()
    }

    /// Why a run ahead halted, in a few words.
    pub fn run_halt_reason(&self, halt: &RunHalt) -> String {
        let provider = |text, provider: &KeyOf| {
            self.text_with(
                text,
                &[("provider", &self.text(Text::ProviderName(provider.0)))],
            )
        };
        match &halt.reason {
            HaltReason::SpendCap => self.text(Text::RunHaltCap).into_owned(),
            HaltReason::Budget { provider: of } => provider(Text::RunHaltBudget, of),
            HaltReason::NoPrice { model, .. } => self.text_with(
                Text::RunHaltNoPrice,
                &[("model", crate::text_choice::model_name(model))],
            ),
            HaltReason::MissingKey { provider: of } => provider(Text::RunHaltNoKey, of),
            HaltReason::CheckerNoKey { provider: of } => provider(Text::RunHaltCheckerNoKey, of),
            HaltReason::CheckerGone { provider: of } => provider(Text::RunHaltCheckerGone, of),
            HaltReason::Flags { open } => {
                self.text_with(Text::RunHaltFlags, &[("n", &open.to_string())])
            }
            HaltReason::JobFailed => match halt.at {
                Some(step) => self.text(Text::RunHaltFailed(step)).into_owned(),
                None => self.text(Text::RunHaltFailedStep).into_owned(),
            },
            HaltReason::Stopped => self.text(Text::RunHaltStopped).into_owned(),
            HaltReason::NoStepTwice => self.text(Text::RunHaltTwice).into_owned(),
            HaltReason::Yours { step } => {
                self.text_with(Text::RunHaltYours, &[("step", &self.step_text(*step))])
            }
            HaltReason::NotStarted => self.text(Text::RunHaltNotStarted).into_owned(),
            HaltReason::Gone => self.text(Text::RunHaltGone).into_owned(),
        }
    }

    /// Why its step failed, when `job` still tells, and what the user does
    /// about a halt. A run ahead tries nothing again by itself, whatever
    /// the job says of its kind.
    pub fn run_halt_detail(&self, halt: &RunHalt, job: Option<&Job>) -> String {
        match job.and_then(Job::failure) {
            Some(failure) => self.run_halt_said(halt, failure.kind),
            None => self.run_halt_advice(halt),
        }
    }

    fn run_halt_said(&self, halt: &RunHalt, kind: JobFailureKind) -> String {
        let advice = match (&halt.reason, halt.at) {
            (HaltReason::JobFailed, Some(RunStepKind::Research | RunStepKind::StoryBible)) => {
                self.text(Text::RunAdviceFailedBeforeKnown).into_owned()
            }
            (HaltReason::JobFailed, _) => self.text(Text::RunAdviceFailedKnown).into_owned(),
            _ => self.run_halt_advice(halt),
        };
        format!("{} {advice}", self.text(reading_failure(kind)))
    }

    /// What the user does about a halt.
    pub fn run_halt_advice(&self, halt: &RunHalt) -> String {
        self.text(match &halt.reason {
            HaltReason::SpendCap => Text::RunAdviceCap,
            HaltReason::Budget { .. } => Text::RunAdviceBudget,
            HaltReason::NoPrice { .. } => Text::RunAdviceNoPrice,
            HaltReason::MissingKey { .. } => Text::RunAdviceNoKey,
            HaltReason::CheckerNoKey { .. } => Text::RunAdviceCheckerNoKey,
            HaltReason::CheckerGone { .. } => Text::RunAdviceCheckerGone,
            HaltReason::Flags { .. } => Text::RunAdviceFlags,
            // One that comes before the script goes on without it.
            HaltReason::JobFailed => match halt.at {
                Some(RunStepKind::Research | RunStepKind::StoryBible) => {
                    Text::RunAdviceFailedBefore
                }
                _ => Text::RunAdviceFailed,
            },
            HaltReason::Stopped => Text::RunAdviceStopped,
            HaltReason::NoStepTwice => Text::RunAdviceTwice,
            HaltReason::Yours { .. } => Text::RunAdviceYours,
            HaltReason::NotStarted => Text::RunAdviceNotStarted,
            HaltReason::Gone => Text::RunAdviceGone,
        })
        .into_owned()
    }

    /// The risk statement, line by line, for a run ahead through `last` of a
    /// video with `cap`. Its version is [`RISK_STATEMENT`]: a change of what
    /// it says takes a new one.
    pub fn risk_statement(&self, last: Stage, cap: Option<Money>) -> Vec<String> {
        let text = |text| self.text(text).into_owned();
        vec![
            self.text_with(
                Text::RunRiskSteps,
                &[("stage", &self.text(Text::StageName(last)))],
            ),
            match cap {
                Some(cap) => self.text_with(Text::RunRiskCap, &[("cap", &self.money(cap))]),
                None => text(Text::RunRiskNoCap),
            },
            text(Text::RunRiskLost),
            text(Text::RunRiskModels),
            text(Text::RunRiskUnseen),
            text(Text::RunRiskStop),
        ]
    }
}

#[cfg(test)]
#[path = "run_ahead_tests.rs"]
mod tests;
