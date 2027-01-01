//! The render of a video that runs ahead (#508): every file the Render
//! stage's review offers, but for those a quality gate blocks.
//!
//! The review needs ffmpeg for its last gates (which encoders work, how
//! loud the mix is) and that takes a few seconds, so the run ahead asks for
//! the check ([`Bardo::take_run_check`]), Bardo's window runs it off its
//! own thread, and what it found takes the run ahead on
//! ([`Bardo::run_checked`]).

use bardo_domain::{
    BlockedNetwork, FileToRender, Gate, HaltReason, Job, JobState, NetworkAccountId, RenderFacts,
    RenderHold, RepositoryError, RunAhead, RunAheadStep, RunHalt, RunState, RunStep, RunStepKind,
    SceneClip, Stage, StepKind, ThumbnailDesign, VideoProject, VideoProjectId,
};

use super::{RunNow, Taken};
use crate::jobs::{JobActionError, running_ahead};
use crate::posting::{PostingChecks, PostingFound};
use crate::render::{
    CheckFound, RenderChecks, RenderError, RenderReview, RenderTarget, render_job_accounts,
};
use crate::thumbnails::{ThumbnailComposer, ThumbnailError};
use crate::{Bardo, Text};

/// What is read off the UI thread before a run ahead goes on.
pub struct RunCheck {
    pub video: VideoProjectId,
    pub checks: RunChecks,
}

pub enum RunChecks {
    /// The cut, before its files are rendered.
    Cut(Box<RenderChecks>),
    /// The files and the accounts' limits, before the video is posted
    /// (#510).
    Posts(PostingChecks),
    /// The thumbnail's picture, made before it goes with the export (#865).
    Thumbnail(Box<ThumbnailComposer>),
}

/// What a [`RunCheck`] found; of the cut, or why it could not look.
pub enum RunFound {
    Cut(Result<CheckFound, RenderError>),
    Posts(PostingFound),
    /// The design the picture shows.
    Thumbnail(Result<ThumbnailDesign, ThumbnailError>),
}

impl RunChecks {
    /// Blocks on ffmpeg, on ffprobe or on the network.
    pub fn run(self) -> RunFound {
        match self {
            RunChecks::Cut(checks) => RunFound::Cut(checks.run()),
            RunChecks::Posts(checks) => RunFound::Posts(checks.run()),
            RunChecks::Thumbnail(composer) => RunFound::Thumbnail(composer.run()),
        }
    }
}

/// The one check runs ahead have at a time.
#[derive(Default)]
pub(crate) enum RunChecking {
    #[default]
    None,
    /// Nobody runs it yet.
    Asked(Box<RunCheck>),
    At(VideoProjectId, RunNow),
}

impl RunChecking {
    fn video(&self) -> Option<VideoProjectId> {
        self.now().map(|(video, _)| video)
    }

    /// The video checked, and what its run ahead does meanwhile.
    fn now(&self) -> Option<(VideoProjectId, RunNow)> {
        match self {
            RunChecking::None => None,
            RunChecking::Asked(check) => Some((check.video, check.now())),
            RunChecking::At(video, now) => Some((*video, now.clone())),
        }
    }
}

impl RunCheck {
    fn now(&self) -> RunNow {
        match self.checks {
            RunChecks::Cut(_) => RunNow::Checking,
            RunChecks::Posts(_) => RunNow::CheckingPosts,
            RunChecks::Thumbnail(_) => RunNow::MakingThumbnail,
        }
    }
}

fn unread(error: RenderError) -> RepositoryError {
    match error {
        RenderError::Repository(error) => error,
        error => RepositoryError(Box::new(error)),
    }
}

/// What keeps every file of the review from being rendered.
fn held(review: &RenderReview) -> Option<RenderHold> {
    if review.cut.missing_media > 0 {
        Some(RenderHold::MissingMedia {
            clips: review.cut.missing_media,
        })
    } else if !review.unchecked_products.is_empty() {
        Some(RenderHold::ProductUnchecked)
    } else if review.end_card_waits {
        Some(RenderHold::EndCard)
    } else if review.scenes_to_compose {
        Some(RenderHold::ToCompose)
    } else if review.custom_holds.all() > 0 {
        Some(RenderHold::CustomScenes)
    } else if review.three_d_holds.all() > 0 {
        Some(RenderHold::ThreeDScenes)
    } else {
        None
    }
}

/// The files of the review to render: the accounts' that are missing or out
/// of date, and those no account stands behind that are out of date. A video
/// with no account and nothing rendered gets the file of every network.
/// `ordered` are those the run ahead was already rendering.
fn wanted<'a>(review: &'a RenderReview, ordered: &[NetworkAccountId]) -> Vec<&'a RenderTarget> {
    let first = review
        .targets
        .iter()
        .all(|target| target.file_only && target.last.is_none());
    review
        .targets
        .iter()
        .filter(|target| {
            !target.last_current
                && (!target.file_only
                    || first
                    || target.last.is_some()
                    || ordered.contains(&target.account))
        })
        .collect()
}

/// The gate that keeps `target` without a file. Before the check nobody can
/// tell whether an encoder works, so what the last check of the run ahead
/// found (`left_out`) stands while the file is asked in the same codec.
fn blocked(target: &RenderTarget, left_out: &[BlockedNetwork]) -> Option<BlockedNetwork> {
    BlockedNetwork::of(target.network, &target.gates).or_else(|| {
        left_out
            .iter()
            .find(|left| {
                left.network == target.network && left.gate == Gate::NoEncoder(target.preset.codec)
            })
            .cloned()
    })
}

fn to_render(review: &RenderReview, target: &RenderTarget) -> Option<FileToRender> {
    Some(FileToRender {
        account: target.account,
        cut: review.cut_of(target)?.to_owned(),
    })
}

impl Bardo {
    /// The check a run ahead waits for: call it after
    /// [`Bardo::advance_runs_ahead`], run it off the UI thread and give what
    /// it found to [`Bardo::run_checked`]. Each is handed out once.
    pub fn take_run_check(&self) -> Option<RunCheck> {
        let mut checking = self.run_checking();
        match std::mem::take(&mut *checking) {
            RunChecking::Asked(check) => {
                *checking = RunChecking::At(check.video, check.now());
                Some(*check)
            }
            other => {
                *checking = other;
                None
            }
        }
    }

    /// Takes the video's run ahead on with what its check found.
    /// Whether it moved.
    pub fn run_checked(&self, video: VideoProjectId, found: RunFound) -> bool {
        let mut checking = self.run_checking();
        if checking.video() == Some(video) {
            *checking = RunChecking::None;
        }
        drop(checking);
        // It may have been stopped meanwhile.
        match self.runs_ahead.latest_run(video) {
            Ok(Some(run)) if run.is_going() && run.owner == self.profile.id => {
                self.advance_run(run, Some(found))
            }
            Ok(_) => false,
            Err(error) => {
                tracing::warn!(%error, "could not read a checked video's run ahead");
                false
            }
        }
    }

    /// What a check of the video's is about, while one is made.
    pub(super) fn run_checks(&self, video: VideoProjectId) -> Option<RunNow> {
        let (checked, now) = self.run_checking().now()?;
        (checked == video).then_some(now)
    }

    /// Asks for a check, unless one is made: they go one at a time, and a
    /// run ahead that waits asks again.
    pub(super) fn ask_run_check(&self, video: VideoProjectId, checks: RunChecks) {
        let mut checking = self.run_checking();
        if checking.video().is_none() {
            *checking = RunChecking::Asked(Box::new(RunCheck { video, checks }));
        }
    }

    fn run_checking(&self) -> std::sync::MutexGuard<'_, RunChecking> {
        self.run_checking
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What a run ahead reads of the video's render, and the networks a gate
    /// leaves without a file.
    pub(super) fn render_facts(
        &self,
        run: Option<&RunAhead>,
        video: &VideoProject,
        jobs: &[Job],
    ) -> Result<(RenderFacts, Vec<BlockedNetwork>), RepositoryError> {
        let review = match self.render_review(video.id) {
            Ok(review) => review,
            Err(RenderError::NoCut) => return Ok(Default::default()),
            Err(error) => return Err(unread(error)),
        };
        let steps = match run {
            Some(run) => self.runs_ahead.run_steps(run.id)?,
            None => Vec::new(),
        };
        let ordered = Self::ordered_files(&steps, jobs);
        let left_out = run.map(|run| &*run.left_out).unwrap_or_default();
        let mut facts = RenderFacts {
            held: held(&review),
            current: review
                .targets
                .iter()
                .filter(|target| target.last_current)
                .count(),
            ..RenderFacts::default()
        };
        let mut out = Vec::new();
        for target in wanted(&review, &ordered) {
            match blocked(target, left_out) {
                Some(left) => out.push(left),
                None => facts.files.extend(to_render(&review, target)),
            }
        }
        facts.blocked = out.len();
        if let Some(job) = self.stopped_render(video, &steps) {
            let left = review.left_of(&job).unwrap_or_default();
            // It goes on only where it would leave nothing out.
            if facts
                .files
                .iter()
                .all(|file| left.iter().any(|(account, _)| *account == file.account))
            {
                facts.stopped = left
                    .into_iter()
                    .map(|(account, cut)| FileToRender { account, cut })
                    .collect();
            }
        }
        Ok((facts, out))
    }

    /// The files the render jobs of `steps` were for.
    fn ordered_files(steps: &[RunAheadStep], jobs: &[Job]) -> Vec<NetworkAccountId> {
        steps
            .iter()
            .filter(|step| step.kind == RunStepKind::Render)
            .filter_map(|step| jobs.iter().find(|job| Some(job.id()) == step.job))
            .flat_map(render_job_accounts)
            .collect()
    }

    /// The video's last render, when it is one of `steps`, stopped halfway
    /// and the user has seen that it did.
    fn stopped_render(&self, video: &VideoProject, steps: &[RunAheadStep]) -> Option<Job> {
        self.latest_render_job(video.id).filter(|job| {
            matches!(job.state(), JobState::Failed | JobState::Cancelled)
                && job.can_retry()
                && !self.at_work(job)
                && steps.iter().any(|step| step.job == Some(job.id()))
                && steps
                    .iter()
                    .filter(|step| step.job == Some(job.id()))
                    .all(|step| step.settled)
        })
    }

    /// Keeps which networks a gate leaves the run ahead's video without a
    /// file of.
    pub(super) fn leave_out(
        &self,
        run: &mut RunAhead,
        left_out: Vec<BlockedNetwork>,
    ) -> Result<(), RepositoryError> {
        if run.left_out == left_out {
            return Ok(());
        }
        run.left_out = left_out;
        self.runs_ahead.save_run(run)
    }

    /// Renders the video's files as the Render stage does once its review is
    /// checked: with no check at hand, asks for one.
    pub(super) fn take_render(
        &self,
        run: &mut RunAhead,
        video: &VideoProject,
        jobs: &[Job],
        found: Option<RunFound>,
    ) -> Result<Taken, RepositoryError> {
        let halted = |reason| Ok(Taken::Halted(RunHalt::at(reason, RunStepKind::Render)));
        // The check of another video, or of this one, goes on.
        if found.is_none() && self.run_checking().video().is_some() {
            return Ok(Taken::Later);
        }
        let review = self.render_review(video.id).map_err(unread)?;
        let found = match found {
            Some(RunFound::Cut(Ok(found))) => Some(found),
            Some(RunFound::Cut(Err(error))) => {
                tracing::warn!(%error, "a run ahead's cut could not be checked");
                return halted(HaltReason::NotStarted);
            }
            _ => None,
        };
        let checks = self.render_checks(&review);
        let review = match &found {
            Some(found) => review.checked(found),
            None => review,
        };
        // Not checked yet, or changed while it was.
        if !review.is_checked() {
            self.ask_run_check(video.id, RunChecks::Cut(Box::new(checks)));
            return Ok(Taken::Later);
        }
        let steps = self.runs_ahead.run_steps(run.id)?;
        let mut files = Vec::new();
        let mut left_out = Vec::new();
        for target in wanted(&review, &Self::ordered_files(&steps, jobs)) {
            match BlockedNetwork::of(target.network, &target.gates) {
                Some(left) => left_out.push(left),
                None => files.extend(to_render(&review, target)),
            }
        }
        self.leave_out(run, left_out)?;
        if files.is_empty() {
            // Those there are go on without what a gate blocks.
            if run.choices.last == Stage::Publish
                && review.targets.iter().any(|target| target.last_current)
            {
                return Ok(Taken::Yes);
            }
            return halted(HaltReason::RenderHeld {
                by: RenderHold::EveryFile,
            });
        }
        let chosen: Vec<NetworkAccountId> = files.iter().map(|file| file.account).collect();
        match running_ahead(run.id, || self.start_render(&review, &chosen)) {
            Ok(job) => {
                let things = RunStep::Render(files).things();
                self.note_step(run, RunStepKind::Render, things, Some(job))?;
                Ok(Taken::Yes)
            }
            Err(error) => match error {
                RenderError::AlreadyRendering
                | RenderError::Exporting
                | RenderError::Uploading
                | RenderError::CutChanged
                | RenderError::NotChecked => Ok(Taken::Later),
                RenderError::Repository(error) => Err(error),
                RenderError::ProductUnchecked => halted(HaltReason::RenderHeld {
                    by: RenderHold::ProductUnchecked,
                }),
                RenderError::EndCardOutOfDate => halted(HaltReason::RenderHeld {
                    by: RenderHold::EndCard,
                }),
                RenderError::ScenesToCompose => halted(HaltReason::RenderHeld {
                    by: RenderHold::ToCompose,
                }),
                RenderError::CustomScenes => halted(HaltReason::RenderHeld {
                    by: RenderHold::CustomScenes,
                }),
                RenderError::ThreeDScenes => halted(HaltReason::RenderHeld {
                    by: RenderHold::ThreeDScenes,
                }),
                error => {
                    tracing::warn!(%error, "a run ahead's render did not start");
                    halted(HaltReason::NotStarted)
                }
            },
        }
    }

    /// Goes on with the run ahead's render that stopped, from the files it
    /// finished.
    pub(super) fn take_resumed_render(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        step: &RunStep,
    ) -> Result<Taken, RepositoryError> {
        let Some(job) = self.latest_render_job(video.id) else {
            return Ok(Taken::Later);
        };
        // The step first: Bardo closing in between finds a step that did not
        // end, and halts, where the job alone would go on unasked.
        self.note_step(run, step.kind(), step.things(), Some(job.id()))?;
        match self.retry_job(job.id()) {
            Ok(()) => Ok(Taken::Yes),
            Err(JobActionError::Repository(error)) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's render did not go on");
                Ok(Taken::Halted(RunHalt::at(
                    HaltReason::NotStarted,
                    RunStepKind::Render,
                )))
            }
        }
    }

    /// The networks a run ahead that ended left without a file, by name:
    /// the unseen list and the Render stage say why. With every file
    /// blocked, the halt says it already.
    pub fn run_left_out(&self, run: &RunAhead) -> Option<String> {
        let said = match &run.state {
            RunState::Going => true,
            RunState::Halted(halt) => matches!(
                halt.reason,
                HaltReason::RenderHeld {
                    by: RenderHold::EveryFile
                }
            ),
            RunState::Reached => false,
        };
        if said || run.left_out.is_empty() {
            return None;
        }
        let mut names: Vec<String> = Vec::new();
        for left in &run.left_out {
            let name = self.text(Text::NetworkName(left.network)).into_owned();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Some(self.text_with(Text::RunAheadLeftOut, &[("networks", &names.join(", "))]))
    }

    /// Whether a scene of the video shows a draft of its clip.
    pub(super) fn has_draft_clips(&self, video: VideoProjectId) -> Result<bool, RepositoryError> {
        Ok(self.scene_plans.scene_plan(video)?.is_some_and(|plan| {
            plan.scenes()
                .iter()
                .any(|scene| scene.clip().is_some_and(SceneClip::is_draft))
        }))
    }

    /// Those the unseen list still names: the user may have rendered one
    /// since.
    pub(super) fn still_left_out(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<String>, RepositoryError> {
        let Some(run) = self.runs_ahead.latest_run(video)? else {
            return Ok(Vec::new());
        };
        let renders = match run.left_out.is_empty() {
            true => return Ok(Vec::new()),
            false => self.renders.renders(video)?,
        };
        let since = run.ended_at.unwrap_or(run.started_at);
        let left: Vec<BlockedNetwork> = run
            .left_out
            .into_iter()
            .filter(|left| {
                !renders
                    .iter()
                    .any(|render| render.network == left.network && render.rendered_at >= since)
            })
            .collect();
        Ok(self.left_out_lines(&left))
    }

    fn left_out_lines(&self, left_out: &[BlockedNetwork]) -> Vec<String> {
        left_out
            .iter()
            .map(|left| {
                self.text_with(
                    Text::BatchBlocked,
                    &[
                        ("network", &self.text(Text::NetworkName(left.network))),
                        ("reason", &self.gate_text(&left.gate)),
                    ],
                )
            })
            .collect()
    }

    /// Why a render is held, in a few words.
    pub(super) fn render_hold_text(&self, hold: RenderHold) -> String {
        match hold {
            RenderHold::MissingMedia { clips } => {
                self.text_with(Text::RunHaltRenderMedia, &[("n", &clips.to_string())])
            }
            hold => self
                .text(match hold {
                    RenderHold::EveryFile => Text::RunHaltRenderBlocked,
                    RenderHold::ProductUnchecked => Text::RunHaltRenderProduct,
                    RenderHold::EndCard => Text::RunHaltRenderEndCard,
                    RenderHold::CustomScenes => Text::RunHaltRenderCustom,
                    RenderHold::ThreeDScenes => Text::RunHaltRenderThreeD,
                    _ => Text::RunHaltRenderCompose,
                })
                .into_owned(),
        }
    }

    pub(super) fn render_hold_advice(hold: RenderHold) -> Text {
        match hold {
            RenderHold::MissingMedia { .. } => Text::RunAdviceRenderMedia,
            RenderHold::EveryFile => Text::RunAdviceRenderBlocked,
            RenderHold::ProductUnchecked => Text::RunAdviceRenderProduct,
            RenderHold::EndCard => Text::RunAdviceRenderEndCard,
            RenderHold::ToCompose => Text::RunAdviceRenderCompose,
            RenderHold::CustomScenes => Text::RunAdviceRenderCustom,
            RenderHold::ThreeDScenes => Text::RunAdviceRenderThreeD,
        }
    }
}

/// The steps that read the video's render.
pub(super) fn renders(step: StepKind) -> bool {
    matches!(
        step,
        StepKind::Render | StepKind::RenderAgain | StepKind::ResumeRender
    )
}
