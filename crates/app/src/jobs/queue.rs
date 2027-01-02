//! The persistent job queue: runs due jobs on worker threads, records their
//! progress, retries transient failures with backoff and resumes interrupted
//! jobs from their last checkpoint when the app starts again.
//!
//! The UI never waits on a job. It reads snapshots (`jobs`) and watches
//! `revision` to know when to read again.
//!
//! The app and the background agent each run a queue over the same
//! database (`bardo_domain::runner`). A queue leases a job before it runs
//! it, renews its leases, says it is up and reads what the other runner
//! changed every tick, and leaves a job another runner holds alone.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use bardo_domain::{
    Holder, InvalidJobTransition, JOB_LEASE, Job, JobFailure, JobId, JobKind, JobRepository,
    JobState, ProfileId, Progress, RUNNER_ALIVE, RUNNER_TICK, Redactor, RepositoryError,
    RetryPolicy, RunAheadId, RunnerRole, RunnerSeen, Stop,
};

thread_local! {
    /// The run ahead this thread takes a step of (#506).
    static RUNNING_AHEAD: Cell<Option<RunAheadId>> = const { Cell::new(None) };
}

/// Has every job this thread queues belong to `run` while `step` runs: a
/// run ahead takes its steps through the stages' own calls, which know
/// nothing of it, and its job must be known for its own from the moment it
/// is saved.
pub(crate) fn running_ahead<T>(run: RunAheadId, step: impl FnOnce() -> T) -> T {
    struct Reset(Option<RunAheadId>);
    impl Drop for Reset {
        fn drop(&mut self) {
            RUNNING_AHEAD.set(self.0);
        }
    }
    let _reset = Reset(RUNNING_AHEAD.replace(Some(run)));
    step()
}

/// `job`, marked with the run ahead this thread takes a step of, if any.
fn of_its_run(job: Job) -> Job {
    match RUNNING_AHEAD.get() {
        Some(run) => job.of_run_ahead(Some(run)),
        None => job,
    }
}

/// Runs one kind of job. Handlers run on a worker thread, read their payload
/// and resume point from the context, and should return soon after
/// `JobContext::should_stop` turns true.
///
/// A handler told to stop still gets to save what it resumes from
/// (`save_checkpoint`, `save_external_handle`) until it returns: what it
/// handed to a provider in the meantime is paid for, and the next run must
/// find it. It checks `should_stop` before it starts anything that costs,
/// and stops at once when a save is refused.
///
/// A handler returns `Ok` when it stops early as well as when it is done.
/// The queue tells the two apart by whether the run learned it should stop
/// (from `should_stop`, `stopping`, `cancelled`, `stop` or a `sleep` that
/// woke early): a run that returns `Ok` without having learned it is saved
/// as done even when its lease was given up meanwhile or the app is
/// closing (#202). A handler must not return `Ok` early on a stop it
/// learned some other way: one that stops on a refused save returns the
/// error.
pub trait JobHandler: Send + Sync {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure>;

    /// The job was queued again on request (`JobQueue::retry`, a retry by
    /// the user), which a run cannot tell from the queue trying again
    /// after a failure that passes or from a run picked up after the app
    /// closed. `external_handle` is what the job saved; the answer
    /// replaces it, and `None` keeps it. For a handler whose saved state
    /// says what must not be sent again unless the user asks. Runs under
    /// the queue's lock: no waiting.
    fn asked_again(&self, _external_handle: Option<&str>) -> Option<String> {
        None
    }

    /// A run told to stop saves `saved` onto a job already queued again
    /// on request, whose handle `asked_again` left as `asked`: what to
    /// keep. What the user asked again for at the retry stays asked, and
    /// what the run learned after it does not. Runs under the queue's
    /// lock: no waiting.
    fn saved_after_ask(&self, _asked: Option<&str>, saved: String) -> String {
        saved
    }

    /// Whether a job cancelled while no run of it was going (it waited for
    /// a retry, say) still has something to undo outside Bardo, given what
    /// it saved: a request out at a provider that can cancel it (#291).
    /// The queue then runs the handler once more, already told that the
    /// job is cancelled (`JobContext::cancelled`); a running job's own run
    /// does it as it stops. Runs under the queue's lock: no waiting.
    fn undoes_on_cancel(&self, _external_handle: Option<&str>) -> bool {
        false
    }
}

/// Keeps jobs from starting while what they need cannot be reached: a
/// project's folder that was moved or is on a drive not plugged in
/// (ADR-0047 item 3). A job held back stays queued and starts once it
/// can.
pub(crate) trait JobGate: Send + Sync {
    /// Reads again what decides it. Called by the scheduler every tick,
    /// outside the queue's lock: it may touch the disk.
    fn refresh(&self);

    /// Whether `job` must wait. Runs under the queue's lock: no waiting.
    fn waits(&self, job: &Job) -> bool;
}

/// How the queue runs jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobSettings {
    /// Jobs running at the same time; the rest wait in the queue.
    pub max_running: usize,
    pub retry: RetryPolicy,
    /// How long a lease on a running job holds without being renewed.
    pub lease: Duration,
    /// How often the queue renews its leases, says it is up and reads what
    /// another runner changed. Well under `lease`.
    pub tick: Duration,
    /// How long a closing queue waits for its stopped handlers to return.
    /// Until then they may still save what they resume from, and the next
    /// runner finds their jobs free at once.
    pub closing_wait: Duration,
}

impl Default for JobSettings {
    fn default() -> Self {
        Self {
            max_running: 2,
            retry: RetryPolicy::default(),
            lease: JOB_LEASE,
            tick: RUNNER_TICK,
            closing_wait: Duration::from_secs(2),
        }
    }
}

/// Which jobs a runner takes.
pub(crate) type JobScope = Arc<dyn Fn(&Job) -> bool + Send + Sync>;

/// The process a queue runs in, and the jobs it takes.
#[derive(Clone)]
pub(crate) struct Runner {
    pub(crate) role: RunnerRole,
    /// Every job of the profile when `None`.
    pub(crate) scope: Option<JobScope>,
    /// Whether the queue starts paused (`JobQueue::pause`).
    pub(crate) paused: bool,
}

impl Runner {
    /// Bardo's window: every job.
    pub(crate) fn app() -> Self {
        Self {
            role: RunnerRole::App,
            scope: None,
            paused: false,
        }
    }

    fn takes(&self, job: &Job) -> bool {
        self.scope.as_ref().is_none_or(|scope| scope(job))
    }
}

/// How often a closing queue saves again the ends storage refused.
const CLOSING_RETRY: Duration = Duration::from_millis(50);
/// How often a wait looks at a clock that can be moved.
const MOVED_CLOCK_LOOK: Duration = Duration::from_millis(250);

/// Why a cancel or retry did not happen.
#[derive(Debug, thiserror::Error)]
pub enum JobActionError {
    #[error("job not found")]
    NotFound,
    /// The other Bardo process (the app or the background agent) runs it
    /// now.
    #[error("the job runs in another Bardo process")]
    Elsewhere,
    /// A restore waits until no job runs.
    #[error("jobs are running")]
    Busy,
    /// A newer narration of the project replaced what the job would make.
    #[error("a newer job replaced it")]
    Superseded,
    /// A search for highlights that another one of the same source came
    /// after (#707): run again, it would replace what that one found.
    #[error("a newer search of the source came after this one")]
    HighlightsMovedOn,
    /// A pose sheet job (#823) whose picture to draw from is no longer the
    /// one kept: what it drew would match nothing.
    #[error("the pose it draws from was replaced")]
    PosesMovedOn,
    /// An image job started when its video had another visual style: its
    /// scenes are drawn again from the Scenes stage, in the style and at
    /// the cost shown there.
    #[error("the video's visual style changed since the job started")]
    Restyled,
    /// A scene plan job that is no longer its project's latest scene job:
    /// run again, it could replace a plan made since. The newer job is
    /// the one to retry, or the Scenes stage plans again and asks first.
    #[error("a newer scene job of the project came after this one")]
    ScenesMovedOn,
    /// An image or clip job with a scene another job works on now: run
    /// again before that job is over, it would pay for the scene twice.
    #[error("another job works on the same scenes now")]
    ScenesTaken,
    /// A performed take that never reached its provider: it is made again
    /// from the capture, where its cap, test and checks are asked again.
    #[error("make the take again from its capture")]
    TakeFromItsPage,
    /// A scene job (plan, images or clips) while a narration of its
    /// project is being made: what it makes would be out of date at once.
    #[error("a narration of the project is being made")]
    NarrationBusy,
    /// A narration job while scenes of its project are being planned,
    /// drawn or animated on the current narration; and a scene job beside
    /// another scene job of its project that is queued, running or, once
    /// cancelled, still stopping: the two would pay for the same work and
    /// save over each other.
    #[error("scenes of the project are being made")]
    ScenesBusy,
    /// A job that asks Claude for text (or draws what such a text
    /// describes) beside another job at work on the same thing: queued,
    /// running or, once cancelled, still stopping, itself included. The
    /// two would pay for the same work and save over each other.
    #[error("another job is at work on the same thing")]
    SameWork,
    /// Running it again would put paid images or clips out of date, or
    /// discard them, which its stage asks about first: it starts there.
    #[error("the job starts from its stage, which asks first")]
    AsksFirst,
    /// An image or clip job whose scenes still to pay for would reach a
    /// budget or pass the video's cap, or have no price, or a product's
    /// sheet job whose calls left would: the estimate to ask about before
    /// it is run again (#268).
    #[error("the rest of the job needs a go-ahead on its cost")]
    OverBudget(Box<crate::SpendEstimate>),
    #[error(transparent)]
    NotAllowed(#[from] InvalidJobTransition),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// A handler's save came after its run lost the job: another runner holds
/// it now, or the queue closed without waiting any longer for the handler.
/// Nothing was written. The handler stops there, before it starts anything
/// the next run would need that save to find.
#[derive(Debug, thiserror::Error)]
#[error("the run was stopped and its save was not kept")]
pub struct SaveNotKept;

impl From<SaveNotKept> for RepositoryError {
    fn from(error: SaveNotKept) -> Self {
        Self(Box::new(error))
    }
}

/// Tells a running handler to stop, because the user cancelled the job,
/// the app is closing or another runner took the job. Most handlers need
/// not tell these apart. One with a paid request on its way does
/// (`JobContext::cancelled`, `JobContext::stop`).
#[derive(Default)]
struct StopSignal {
    stopped: Mutex<bool>,
    /// The user cancelled the job, whatever else stopped it.
    cancelled: AtomicBool,
    /// Another runner took the job, whatever else stopped this run.
    lost: AtomicBool,
    /// The handler learned it was told to stop: a check of the context
    /// answered so, or a wait woke early. A run that returns `Ok` without
    /// ever learning it ran to its end, since a handler stops only when it
    /// learns it should (#202). A refused save does not count: a handler
    /// that stops on one returns its error, and one that goes on past it
    /// (a closing note it only logs) runs to its end.
    seen: AtomicBool,
    changed: Condvar,
}

impl StopSignal {
    fn stop(&self) {
        *lock(&self.stopped) = true;
        self.changed.notify_all();
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.stop();
    }

    fn lose(&self) {
        self.lost.store(true, Ordering::Release);
        self.stop();
    }

    fn is_stopped(&self) -> bool {
        *lock(&self.stopped)
    }

    /// Notes that the handler learned it was told to stop.
    fn see(&self) {
        self.seen.store(true, Ordering::Release);
    }

    /// `answer`, noted as learned by the handler when true.
    fn told(&self, answer: bool) -> bool {
        if answer {
            self.see();
        }
        answer
    }

    /// Whether the handler learned it was told to stop.
    fn seen(&self) -> bool {
        self.seen.load(Ordering::Acquire)
    }

    /// Waits `duration` unless stopped first. True when the time ran out.
    fn sleep(&self, duration: Duration) -> bool {
        // A QA build's clock may be moved past the end of the wait.
        if bardo_domain::clock_moves() {
            let until = bardo_domain::now() + duration;
            while let Ok(left) = until.duration_since(bardo_domain::now())
                && !left.is_zero()
                && self.wait(left.min(MOVED_CLOCK_LOOK))
            {}
            return !self.seen();
        }
        self.wait(duration)
    }

    fn wait(&self, duration: Duration) -> bool {
        let stopped = lock(&self.stopped);
        let (stopped, _) = self
            .changed
            .wait_timeout_while(stopped, duration, |stopped| !*stopped)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        !self.told(*stopped)
    }
}

/// What a handler gets: where to resume, and how to report back.
pub struct JobContext {
    id: JobId,
    kind: JobKind,
    attempt: u32,
    checkpoint: Option<String>,
    external_handle: Option<String>,
    /// A paid call an earlier run sent and never had the answer to.
    paid_call: Option<String>,
    /// Set by `defer`: the attempt ends waiting, not done.
    deferred: Option<SystemTime>,
    /// Whether the user queued this job, or queued it again, in this
    /// runner since it started (#572).
    by_hand: bool,
    stop: Arc<StopSignal>,
    shared: Arc<Shared>,
}

impl JobContext {
    /// The running job.
    pub fn id(&self) -> JobId {
        self.id
    }

    /// The running job's kind, for handlers that serve several.
    pub fn kind(&self) -> JobKind {
        self.kind
    }

    /// Whether the user started or continued this job by hand since Bardo
    /// opened (#572): a job the queue picks up again after a restart is
    /// Bardo working on its own.
    pub fn by_hand(&self) -> bool {
        self.by_hand
    }

    /// 1 for the first attempt, counting automatic retries.
    pub fn attempt(&self) -> u32 {
        self.attempt
    }

    /// The last saved checkpoint, to resume from.
    pub fn checkpoint(&self) -> Option<&str> {
        self.checkpoint.as_deref()
    }

    /// The provider handle saved by an earlier attempt. When present, poll
    /// that work instead of submitting it again.
    pub fn external_handle(&self) -> Option<&str> {
        self.external_handle.as_deref()
    }

    /// A paid call an earlier run of the job sent and was cut short before
    /// its answer came (by a close or a crash): see `PaidCallLog`.
    pub fn paid_call(&self) -> Option<&str> {
        self.paid_call.as_deref()
    }

    /// Where the code that makes a paid call for this queue's jobs notes it.
    pub(crate) fn paid_call_log(&self) -> PaidCallLog {
        PaidCallLog(Arc::downgrade(&self.shared))
    }

    /// True once the job is cancelled or the app is closing.
    pub fn should_stop(&self) -> bool {
        self.stop.told(self.stop.is_stopped())
    }

    /// What [`Self::should_stop`] asks, for code that works while something
    /// else holds the context.
    pub(crate) fn stopping(&self) -> impl Fn() -> bool + Send + Sync + use<> {
        let stop = Arc::clone(&self.stop);
        move || stop.told(stop.is_stopped())
    }

    /// True once the user cancelled the job. A run stopped for another
    /// reason (the app is closing, another runner took the job) is
    /// started again by itself, so what it leaves behind decides whether
    /// a paid request is sent a second time; a cancelled one waits for
    /// the user.
    pub fn cancelled(&self) -> bool {
        self.stop.told(self.stop.cancelled.load(Ordering::Acquire))
    }

    /// True while the job is still cancelled: the user cancelled it and has
    /// not queued it again since. For what a cancelled run does on its way
    /// out, which a retry calls off (#291).
    pub(crate) fn stays_cancelled(&self) -> bool {
        self.cancelled()
            && self
                .shared
                .state()
                .job_mut(self.id)
                .is_some_and(|job| job.state() == JobState::Cancelled)
    }

    /// Whether the run of job `id` has yet to return, in this process or
    /// another: a cancelled job still finishes what it is in the middle of.
    pub(crate) fn still_runs(&self, id: JobId) -> bool {
        let state = self.shared.state();
        state.workers.contains_key(&id) || state.elsewhere.contains(&id)
    }

    /// For a paid answer a provider is still writing: asks once it is to
    /// be given up, because the user cancelled the job or another runner
    /// took it. Not while the app is closing: the process ends moments
    /// later and the connection with it, and a call that never came back
    /// stays noted on its job (`CostBook::paying`), so the next start does
    /// not send it again. Given up there, it would come back, lose its
    /// note, and be sent again by the run that resumes the job.
    pub fn stop(&self) -> Stop {
        let stop = Arc::clone(&self.stop);
        Stop::when(move || {
            stop.told(stop.cancelled.load(Ordering::Acquire) || stop.lost.load(Ordering::Acquire))
        })
    }

    /// Waits `duration`, waking early when told to stop. True when the full
    /// time passed, false when the handler should return.
    pub fn sleep(&self, duration: Duration) -> bool {
        self.stop.sleep(duration)
    }

    /// Waits while a test holds the test jobs at `step`
    /// (`JobQueue::hold_test_jobs`); false when told to stop.
    #[cfg(test)]
    pub(super) fn held_at(&self, step: u32) -> bool {
        while *lock(&self.shared.test_jobs_held) == Some(step) {
            if !self.sleep(Duration::from_millis(2)) {
                return false;
            }
        }
        true
    }

    /// Asks the queue to run the job again at `until` once the handler
    /// returns `Ok`, instead of counting it done: it waits on something
    /// outside Bardo (a network's publishing limit). The job stays queued,
    /// with its checkpoint and external handle, and holds no place in the
    /// queue meanwhile. A handler that defers and then fails fails as
    /// usual.
    pub fn defer(&mut self, until: SystemTime) {
        self.deferred = Some(until);
    }

    /// Shows progress in the UI. Not saved: after a restart the job shows
    /// the progress of its last checkpoint.
    pub fn report_progress(&self, progress: Progress) {
        self.shared.show_progress(self.id, progress);
    }

    /// Saves where to resume from, with the progress reached there. Kept
    /// for a run that was told to stop, too (a job cancelled meanwhile does
    /// not show the progress). `Err` when it was not saved: storage failed,
    /// or the run lost the job (`SaveNotKept`).
    pub fn save_checkpoint(
        &mut self,
        checkpoint: impl Into<String>,
        progress: Progress,
    ) -> Result<(), RepositoryError> {
        let checkpoint = checkpoint.into();
        self.checkpoint = Some(checkpoint.clone());
        self.shared.save_resume(self.id, |job| {
            if job.state() == JobState::Running {
                job.record_progress(progress, Some(checkpoint))
            } else {
                job.keep_from_stopping_run(Some(checkpoint), None)
            }
        })
    }

    /// Saves the provider's handle for submitted work before waiting on it,
    /// so a restart polls instead of paying for the work twice. Kept for a
    /// run that was told to stop, too. `Err` when it was not saved: storage
    /// failed, or the run lost the job (`SaveNotKept`).
    pub fn save_external_handle(
        &mut self,
        handle: impl Into<String>,
    ) -> Result<(), RepositoryError> {
        let handle = handle.into();
        self.external_handle = Some(handle.clone());
        let handler = self.shared.handlers.get(&self.kind);
        self.shared.save_resume(self.id, |job| match job.state() {
            JobState::Running => job.record_external_handle(handle),
            // Queued again on request while this run still stops.
            JobState::Queued => {
                let kept = match handler {
                    Some(handler) => handler.saved_after_ask(job.external_handle(), handle),
                    None => handle,
                };
                job.keep_from_stopping_run(None, Some(kept))
            }
            _ => job.keep_from_stopping_run(None, Some(handle)),
        })
    }

    /// `text` with the keys the app knows masked, for what a handler keeps
    /// in storage (a failure's detail is masked the same way).
    pub fn redact(&self, text: &str) -> String {
        self.shared.redactor.redact(text)
    }
}

struct State {
    /// Every job of the profile this runner takes, oldest first, written
    /// through to the repository and read again from it every tick (another
    /// runner may have changed it).
    jobs: Vec<Job>,
    /// Stop signals of jobs whose worker thread has not finished.
    workers: HashMap<JobId, Arc<StopSignal>>,
    /// Jobs another runner's live lease held when last read.
    elsewhere: HashSet<JobId>,
    /// The other runners up when last read.
    others: Vec<RunnerSeen>,
    /// Running jobs whose lease this runner lost: their workers are told
    /// to stop, and what a stopped handler returns is not saved, since the
    /// job is another runner's now. A run that ran to its end before it
    /// learned it should stop is saved, unless another runner holds the
    /// job (#202).
    lost: HashSet<JobId>,
    /// Jobs whose run ended here but whose end storage refused (a busy
    /// database, a full disk). The copy in `jobs` has the end; storage still
    /// says running. This runner keeps their leases and saves them again
    /// every tick, so neither it nor another runner starts them again.
    unsaved: HashSet<JobId>,
    /// When this runner last renewed its leases. Past one lease after it
    /// (renewing keeps failing), every running job is given up.
    renewed_at: SystemTime,
    /// Starts no job while true; running ones go on.
    paused: bool,
    /// A runner holds the whole database (a restore, ADR-0010): only a
    /// restore job starts.
    held: bool,
    /// The queue is closing: handlers were told to stop and may still save
    /// what they resume from while it waits for them.
    closing: bool,
    /// The queue closed: no worker saves a job from now on.
    closed: bool,
    /// When the queue next renews, says it is up and reads storage.
    next_tick: Instant,
}

impl State {
    fn job_mut(&mut self, id: JobId) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id() == id)
    }
}

struct Shared {
    repository: Arc<dyn JobRepository>,
    owner: ProfileId,
    runner: Runner,
    /// When this queue started.
    started_at: SystemTime,
    handlers: HashMap<JobKind, Arc<dyn JobHandler>>,
    settings: JobSettings,
    /// Failure details are stored and shown, so known keys are masked first.
    redactor: Redactor,
    /// Holds back jobs whose folder cannot be reached.
    gate: Option<Arc<dyn JobGate>>,
    state: Mutex<State>,
    /// Wakes the scheduler: a job was queued or finished, or the app closes.
    wake: Condvar,
    revision: AtomicU64,
    /// The jobs this queue took from the user since it started (#572):
    /// queued, or queued again, here. Any other job this runner runs (one
    /// a closed app left, one another runner queued) is Bardo working on
    /// its own. Bardo queues no text job by itself today: run ahead
    /// (ADR-0058) is not built, and the background agent runs uploads.
    by_hand: Mutex<HashSet<JobId>>,
    /// Where a test holds the test jobs (`JobQueue::hold_test_jobs`).
    #[cfg(test)]
    test_jobs_held: Mutex<Option<u32>>,
}

impl Shared {
    /// Marks `id` as the user's own; whether it was not marked yet.
    fn take_by_hand(&self, id: JobId) -> bool {
        self.by_hand
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id)
    }

    /// Marks `id` as the user's own before `queue_again` queues it, so
    /// the worker that picks it up at once already sees the mark; takes
    /// the mark back if it was not queued.
    fn by_hand_while(
        &self,
        id: JobId,
        queue_again: impl FnOnce() -> Result<(), JobActionError>,
    ) -> Result<(), JobActionError> {
        let marked = self.take_by_hand(id);
        let queued = queue_again();
        if queued.is_err() && marked {
            self.by_hand
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
        }
        queued
    }

    fn is_by_hand(&self, id: JobId) -> bool {
        self.by_hand
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&id)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn changed(&self) {
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// Masks known keys in the failure and logs it.
    fn redacted(&self, id: JobId, failure: JobFailure) -> JobFailure {
        let failure = JobFailure {
            detail: self.redactor.redact(&failure.detail),
            ..failure
        };
        tracing::warn!(job = %id, kind = failure.kind.code(), detail = %failure.detail, "job attempt failed");
        failure
    }

    /// Shows a running job's progress, in memory only. Dropped for a job
    /// that no longer runs here: cancelled meanwhile, taken by another
    /// runner, or cut by the app closing.
    fn show_progress(&self, id: JobId, progress: Progress) {
        let mut state = self.state();
        if state.closing || state.lost.contains(&id) {
            return;
        }
        if let Some(job) = state.job_mut(id)
            && job.record_progress(progress, None).is_ok()
        {
            self.changed();
        }
    }

    /// Saves what a handler resumes from (`apply` records it on the job).
    /// The handler's worker is still registered, so no other run of the job
    /// has started: the save is kept even when the job was cancelled, or
    /// queued again by hand, since the handler began, and while the queue
    /// is closing. It is refused with `SaveNotKept`, and nothing written,
    /// once another runner holds the job or the queue has closed.
    fn save_resume(
        &self,
        id: JobId,
        apply: impl FnOnce(&mut Job) -> Result<(), InvalidJobTransition>,
    ) -> Result<(), RepositoryError> {
        self.save_resume_unless(id, false, apply)
    }

    /// `save_resume`, refused as well while the queue is closing when
    /// `not_while_closing`: for a save that starts something the closing
    /// queue would not see the end of.
    fn save_resume_unless(
        &self,
        id: JobId,
        not_while_closing: bool,
        apply: impl FnOnce(&mut Job) -> Result<(), InvalidJobTransition>,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if state.closed || state.lost.contains(&id) || (not_while_closing && state.closing) {
            return Err(SaveNotKept.into());
        }
        let job = state.job_mut(id).ok_or(SaveNotKept)?;
        apply(job).map_err(|_| SaveNotKept)?;
        // The copy here has it even when storage refuses: this run's next
        // save writes it, or its end while the job still runs.
        let saved = self.repository.save(job);
        self.changed();
        saved
    }

    /// Records how a worker's attempt ended: done, failed, or waiting
    /// until `deferred`.
    fn finish(
        self: &Arc<Self>,
        id: JobId,
        result: Result<(), JobFailure>,
        deferred: Option<SystemTime>,
    ) {
        let mut state = self.state();
        let stop = state.workers.remove(&id);
        // A handler returns `Ok` when stopped as well as when done, and it
        // stops only once it learns it should: one that returns `Ok`
        // without ever learning it ran to its end (#202).
        let ran_to_end = result.is_ok() && stop.as_ref().is_some_and(|stop| !stop.seen());
        // Cancelled as it ended, which its handler never learned: it undid
        // nothing.
        let cancel_unheard =
            stop.is_some_and(|stop| stop.cancelled.load(Ordering::Acquire) && !stop.seen());
        let lost = state.lost.remove(&id);
        if lost && !(ran_to_end && self.end_still_ours(id)) {
            // Another runner has the job, or may take it, or it was
            // changed meanwhile (cancelled from another window): its copy
            // is read on the next tick, and this run's end is not saved
            // over it.
            self.changed();
            self.wake.notify_all();
            return;
        }
        if state.closed || (state.closing && !ran_to_end) {
            // The job stays running in storage, with what its handler
            // saved last, and its handler is done with it: the next runner
            // resumes it at once.
            let _ = self.repository.release(id);
            self.wake.notify_all();
            return;
        }
        // From here the end is saved, also for a run that ran to its end
        // after its lease was given up or while the queue closes. Storage
        // refuses it (`JobHeldElsewhere`) once another runner holds the
        // job, and that runner's copy wins.
        let retry = self.settings.retry;
        if let Some(job) = state.job_mut(id) {
            let ended = match result {
                Ok(()) => match deferred {
                    Some(until) => job.defer(until),
                    None => job.complete(),
                },
                Err(failure) => {
                    let failure = self.redacted(id, failure);
                    job.fail_attempt(failure, bardo_domain::now(), &retry)
                }
            };
            if ended.is_ok() {
                match self.repository.save(job) {
                    Ok(()) => {}
                    // Another runner took the job meanwhile: its copy wins
                    // on the next tick.
                    Err(error) if error.is_held_elsewhere() => {}
                    Err(error) => {
                        // Storage still says running. Releasing the lease
                        // now would let the next tick (here or in the other
                        // runner) queue the job again and run it twice:
                        // keep it, and save the end again every tick.
                        tracing::warn!(job = %id, "could not save how a job ended: {error}");
                        state.unsaved.insert(id);
                        self.changed();
                        self.wake.notify_all();
                        return;
                    }
                }
            }
        }
        let _ = self.repository.release(id);
        if cancel_unheard {
            undo_cancelled(self, &mut state, id);
        }
        // A handler may have queued the next job straight into storage
        // (a take's analysis queues its control video): tick now, which
        // reads it, rather than leave it waiting for the next tick.
        state.next_tick = Instant::now();
        self.changed();
        self.wake.notify_all();
    }

    /// Whether a run that ended here may still save its end over what
    /// storage holds: the job still waits to end there (running, or queued
    /// again by a runner that found its lease run out). One cancelled,
    /// done or failed meanwhile, from another window or by another
    /// runner's run, keeps that. Unreadable storage leaves the save to
    /// try, and storage refuses it while another runner holds the job.
    fn end_still_ours(&self, id: JobId) -> bool {
        match self.repository.job(id) {
            Ok(Some(stored)) => matches!(stored.state(), JobState::Running | JobState::Queued),
            Ok(None) => false,
            Err(_) => true,
        }
    }

    /// Saves again the ends storage refused (`State::unsaved`), and gives up
    /// each one's lease once saved.
    fn save_unsaved(&self, state: &mut State) {
        let unsaved: Vec<JobId> = state.unsaved.iter().copied().collect();
        for id in unsaved {
            let saved = match state.jobs.iter().find(|job| job.id() == id) {
                Some(_) if !self.end_still_ours(id) => true,
                Some(job) => match self.repository.save(job) {
                    Ok(()) => true,
                    Err(error) if error.is_held_elsewhere() => true,
                    Err(error) => {
                        tracing::warn!(job = %id, "could not save how a job ended: {error}");
                        false
                    }
                },
                None => true,
            };
            if saved {
                state.unsaved.remove(&id);
                let _ = self.repository.release(id);
                self.changed();
            }
        }
    }

    /// Queues a failed or cancelled job again because the user asked, and
    /// tells its handler so in the same save (`JobHandler::asked_again`).
    fn ask_again(&self, job: &mut Job) -> Result<(), InvalidJobTransition> {
        job.retry()?;
        let asked = self
            .handlers
            .get(&job.kind())
            .and_then(|handler| handler.asked_again(job.external_handle()));
        match asked {
            Some(handle) => job.keep_from_stopping_run(None, Some(handle)),
            None => Ok(()),
        }
    }

    /// Changes one job through `apply` on a copy, saves the copy and only
    /// then keeps it, so a failed save leaves the job as it was.
    fn transition(
        &self,
        id: JobId,
        apply: impl FnOnce(&mut Job) -> Result<(), InvalidJobTransition>,
    ) -> Result<JobState, JobActionError> {
        self.transition_in(&mut self.state(), id, apply)
    }

    /// `transition`, for a caller that goes on under the same lock.
    fn transition_in(
        &self,
        state: &mut State,
        id: JobId,
        apply: impl FnOnce(&mut Job) -> Result<(), InvalidJobTransition>,
    ) -> Result<JobState, JobActionError> {
        // A job whose end is not saved yet is ahead of storage, too.
        let running_here = state.workers.contains_key(&id) || state.unsaved.contains(&id);
        let job = state.job_mut(id).ok_or(JobActionError::NotFound)?;
        if !running_here && let Ok(Some(stored)) = self.repository.job(id) {
            // Another runner may have moved it on since the last tick.
            *job = stored;
        }
        let mut updated = job.clone();
        apply(&mut updated)?;
        match self.repository.save(&updated) {
            Ok(()) => {}
            Err(error) if error.is_held_elsewhere() => return Err(JobActionError::Elsewhere),
            Err(error) => return Err(error.into()),
        }
        *job = updated;
        let new_state = job.state();
        if state.unsaved.remove(&id) {
            // Saved past its end (a retry by hand): nothing left to save.
            let _ = self.repository.release(id);
        }
        if new_state == JobState::Cancelled
            && let Some(stop) = state.workers.get(&id)
        {
            stop.cancel();
        }
        self.changed();
        self.wake.notify_all();
        Ok(new_state)
    }
}

/// Notes on a running job the paid call its run sends, before it goes,
/// and clears it once the answer came (ADR-0030). Reached by job id, from
/// the code that makes the call. A run cut short in between leaves the
/// note, and the next run sees it (`JobContext::paid_call`).
#[derive(Clone)]
pub(crate) struct PaidCallLog(Weak<Shared>);

impl PaidCallLog {
    /// Saves `call` (`None` clears it) on `job`, whose run must be this
    /// queue's. `Err` when it was not saved: the run lost the job or the
    /// queue closed (`SaveNotKept`), or storage failed.
    ///
    /// A call is not noted, so not sent, once the queue started closing or
    /// the job was cancelled: its answer would come to nobody. Clearing a
    /// note is kept then, as any save of a stopping run is.
    pub(crate) fn note(&self, job: JobId, call: Option<String>) -> Result<(), RepositoryError> {
        let shared = self.0.upgrade().ok_or(SaveNotKept)?;
        let sending = call.is_some();
        shared.save_resume_unless(job, sending, |stored| stored.record_paid_call(call))
    }
}

/// See the module docs.
pub(crate) struct JobQueue {
    shared: Arc<Shared>,
    scheduler: Option<JoinHandle<()>>,
}

impl JobQueue {
    /// Loads the owner's jobs, queues again those a closed app left running,
    /// and starts scheduling.
    #[cfg(test)]
    pub(crate) fn start(
        repository: Arc<dyn JobRepository>,
        owner: ProfileId,
        runner: Runner,
        handlers: HashMap<JobKind, Arc<dyn JobHandler>>,
        settings: JobSettings,
        redactor: Redactor,
    ) -> Result<Self, RepositoryError> {
        Self::start_gated(
            repository, owner, runner, handlers, settings, redactor, None,
        )
    }

    /// `start`, holding back the jobs `gate` says must wait.
    pub(crate) fn start_gated(
        repository: Arc<dyn JobRepository>,
        owner: ProfileId,
        runner: Runner,
        handlers: HashMap<JobKind, Arc<dyn JobHandler>>,
        settings: JobSettings,
        redactor: Redactor,
        gate: Option<Arc<dyn JobGate>>,
    ) -> Result<Self, RepositoryError> {
        let now = bardo_domain::now();
        repository.heartbeat(runner.role, now, now)?;
        let others = repository.runners(now.checked_sub(RUNNER_ALIVE).unwrap_or(now))?;
        let elsewhere = repository.held_elsewhere(owner, now)?;
        let mut jobs: Vec<Job> = repository
            .list(owner)?
            .into_iter()
            .filter(|job| runner.takes(job))
            .collect();
        // Jobs a closed app (or a dead runner) left running.
        for job in jobs
            .iter_mut()
            .filter(|job| job.state() == JobState::Running && !elsewhere.contains(&job.id()))
        {
            if repository.lease(job.id(), now, now + settings.lease)? {
                job.interrupt().expect("a running job can be interrupted");
                repository.save(job)?;
                repository.release(job.id())?;
            }
        }
        let paused = runner.paused;
        let held = repository.holder(now)?.is_some();
        let shared = Arc::new(Shared {
            repository,
            owner,
            runner,
            started_at: now,
            handlers,
            settings,
            redactor,
            gate,
            state: Mutex::new(State {
                jobs,
                workers: HashMap::new(),
                elsewhere,
                others,
                lost: HashSet::new(),
                unsaved: HashSet::new(),
                renewed_at: now,
                paused,
                held,
                closing: false,
                closed: false,
                next_tick: Instant::now() + settings.tick,
            }),
            wake: Condvar::new(),
            by_hand: Mutex::default(),
            #[cfg(test)]
            test_jobs_held: Mutex::default(),
            revision: AtomicU64::new(0),
        });
        let scheduler = {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("job-scheduler".into())
                .spawn(move || schedule(&shared))
                .map_err(|error| RepositoryError(Box::new(error)))?
        };
        Ok(Self {
            shared,
            scheduler: Some(scheduler),
        })
    }

    /// Looks again for jobs to start: what held one back may have passed.
    pub(crate) fn wake(&self) {
        let _state = self.shared.state();
        self.shared.changed();
        self.shared.wake.notify_all();
    }

    /// What `wake` does, for whoever learns that a job may start now; it
    /// does nothing once the queue is gone, and keeps no queue alive.
    pub(crate) fn waker(&self) -> impl Fn() + Send + Sync + 'static {
        let shared = Arc::downgrade(&self.shared);
        move || {
            if let Some(shared) = shared.upgrade() {
                let _state = shared.state();
                shared.changed();
                shared.wake.notify_all();
            }
        }
    }

    /// Every job, oldest first, as of now.
    pub(crate) fn jobs(&self) -> Vec<Job> {
        self.shared.state().jobs.clone()
    }

    /// When each job that ended did.
    pub(crate) fn ended(&self) -> Result<HashMap<JobId, SystemTime>, RepositoryError> {
        self.shared.repository.ended(self.shared.owner)
    }

    pub(crate) fn settings(&self) -> JobSettings {
        self.shared.settings
    }

    /// The other runners (the app, the background agent) up as of the last
    /// tick.
    pub(crate) fn others(&self) -> Vec<RunnerSeen> {
        self.shared.state().others.clone()
    }

    /// Stops starting jobs while `paused`; running ones go on.
    pub(crate) fn pause(&self, paused: bool) {
        let mut state = self.shared.state();
        if state.paused != paused {
            state.paused = paused;
            self.shared.wake.notify_all();
        }
    }

    /// Holds the whole database for this runner until `until` (a
    /// restore, ADR-0010): from now on only a restore job starts here.
    /// False when another runner holds it.
    pub(crate) fn hold(&self, now: SystemTime, until: SystemTime) -> Result<bool, RepositoryError> {
        let held = self.shared.repository.hold(now, until)?;
        if held {
            self.set_held(true);
        }
        Ok(held)
    }

    /// Gives up this runner's hold; jobs start again.
    pub(crate) fn release_hold(&self) -> Result<(), RepositoryError> {
        self.shared.repository.release_hold()?;
        self.set_held(false);
        Ok(())
    }

    /// Who holds the database now, if anyone.
    pub(crate) fn holder(&self) -> Result<Option<Holder>, RepositoryError> {
        self.shared.repository.holder(bardo_domain::now())
    }

    /// Starts only a restore job while `held`; the next tick reads the
    /// hold again.
    fn set_held(&self, held: bool) {
        let mut state = self.shared.state();
        if state.held != held {
            state.held = held;
            self.shared.wake.notify_all();
        }
    }

    /// Whether a job runs in this process now, or ended here and waits for
    /// its end to be saved.
    pub(crate) fn busy(&self) -> bool {
        let state = self.shared.state();
        !state.workers.is_empty() || !state.unsaved.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn is_paused(&self) -> bool {
        self.shared.state().paused
    }

    /// Holds every test job once it has done `step` steps, for a test to
    /// look at it mid-run, until this is called with `None`.
    #[cfg(test)]
    pub(crate) fn hold_test_jobs(&self, step: Option<u32>) {
        *lock(&self.shared.test_jobs_held) = step;
    }

    /// Looks at the queue from a test, also after it is dropped.
    #[cfg(test)]
    pub(crate) fn probe(&self) -> QueueProbe {
        QueueProbe(Arc::clone(&self.shared))
    }

    /// Whether the job's handler still runs in this process. A cancelled
    /// job reads cancelled at once; its handler stops on its next check
    /// and cleans up before it returns.
    pub(crate) fn runs_here(&self, id: JobId) -> bool {
        self.shared.state().workers.contains_key(&id)
    }

    /// Whether the job runs in another runner's process as of the last
    /// tick.
    pub(crate) fn held_elsewhere(&self, id: JobId) -> bool {
        self.shared.state().elsewhere.contains(&id)
    }

    /// Jobs a closed Bardo left running with their lease still live: its
    /// process went before their handlers returned. Empty when storage
    /// cannot say.
    pub(crate) fn left_behind(&self) -> HashSet<JobId> {
        self.shared
            .repository
            .left_behind(self.shared.owner, bardo_domain::now())
            .unwrap_or_default()
    }

    /// Whether another of Bardo's windows runs jobs on the same data now
    /// (its presence is live), whichever opened first.
    pub(crate) fn other_window_up(&self) -> bool {
        let now = bardo_domain::now();
        self.shared
            .repository
            .runners(now.checked_sub(bardo_domain::RUNNER_ALIVE).unwrap_or(now))
            .is_ok_and(|others| others.iter().any(|other| other.role == RunnerRole::App))
    }

    /// Grows whenever any job changes, progress included.
    pub(crate) fn revision(&self) -> u64 {
        self.shared.revision.load(Ordering::Acquire)
    }

    /// Reads the jobs again: the names they show have changed, though no job
    /// did.
    pub(crate) fn renamed(&self) {
        let mut state = self.shared.state();
        reconcile(&self.shared, &mut state, bardo_domain::now());
    }

    pub(crate) fn enqueue(&self, job: Job) -> Result<JobId, RepositoryError> {
        let job = of_its_run(job);
        let mut state = self.shared.state();
        self.shared.repository.save(&job)?;
        let id = job.id();
        self.shared.take_by_hand(id);
        // The store fills in what the job is for (its project, channel and
        // video, with their names) when it first saves it. The job is saved
        // by now, so a failed re-read keeps the job as built rather than
        // failing a job that will run anyway.
        let job = self.shared.repository.job(id).ok().flatten().unwrap_or(job);
        state.jobs.push(job);
        self.shared.changed();
        self.shared.wake.notify_all();
        Ok(id)
    }

    /// Queues a job that takes over work the stopped jobs `from` had
    /// submitted (#297). `take` gets those jobs as storage has them now,
    /// takes the work off them (`Job::hand_over`) and gives the job that
    /// goes on with it; all of them are saved together, or none. `None`,
    /// with nothing changed, when one of them is not stopped any more, a
    /// run of it has yet to return, or `take` no longer finds the work.
    /// `take` runs under the queue's lock: no waiting, no queue calls.
    pub(crate) fn enqueue_taking_over(
        &self,
        from: &[JobId],
        take: impl FnOnce(&mut [Job]) -> Option<Job>,
    ) -> Result<Option<JobId>, RepositoryError> {
        self.change_stopped(from, |stopped| {
            let job = of_its_run(take(stopped)?);
            let id = job.id();
            stopped.push(job);
            Some(id)
        })
    }

    /// Queues the stopped job `id` again, like `retry_at`, once it took
    /// over work the stopped jobs `from` had submitted (#751). `take` takes
    /// the work off them, as for `enqueue_taking_over`, and gives the
    /// external handle the job goes on from. `false`, with nothing changed,
    /// as there; the job itself must have returned too.
    pub(crate) fn retry_taking_over(
        &self,
        id: JobId,
        at: Option<SystemTime>,
        from: &[JobId],
        take: impl FnOnce(&mut [Job], &Job) -> Option<String>,
    ) -> Result<bool, RepositoryError> {
        let all: Vec<JobId> = from.iter().copied().chain([id]).collect();
        let queued = self.change_stopped(&all, |stopped| {
            let (job, from) = stopped.split_last_mut()?;
            let handle = take(from, job)?;
            job.hand_over(handle).ok()?;
            self.shared.ask_again(job).ok()?;
            if let Some(at) = at {
                job.wait_until(at).ok()?;
            }
            Some(())
        })?;
        Ok(queued.is_some())
    }

    /// Changes the stopped jobs `ids` together through `change`, which gets
    /// them in that order as storage has them now, and may add a new one;
    /// all are saved, or none. `None`, with nothing changed, when one is not
    /// stopped any more, a run of it has yet to return, or `change` says so.
    /// The ones then queued are the user's own asks.
    fn change_stopped<T>(
        &self,
        ids: &[JobId],
        change: impl FnOnce(&mut Vec<Job>) -> Option<T>,
    ) -> Result<Option<T>, RepositoryError> {
        let mut state = self.shared.state();
        let repository = &self.shared.repository;
        let mut leased = Vec::new();
        // Leased while they are changed: the other runner may retry one.
        let changed = (|| {
            let mut jobs = Vec::with_capacity(ids.len() + 1);
            for &id in ids {
                if state.workers.contains_key(&id) || state.unsaved.contains(&id) {
                    return Ok(None);
                }
                let now = bardo_domain::now();
                if !repository.lease(id, now, now + self.shared.settings.lease)? {
                    return Ok(None);
                }
                leased.push(id);
                let known = state.job_mut(id).map(|job| job.clone());
                match repository.job(id)?.or(known) {
                    Some(job) if job.can_retry() => jobs.push(job),
                    _ => return Ok(None),
                }
            }
            let Some(result) = change(&mut jobs) else {
                return Ok(None);
            };
            repository.save_all(&jobs)?;
            for job in jobs {
                let id = job.id();
                if job.state().is_active() {
                    self.shared.take_by_hand(id);
                }
                match state.job_mut(id) {
                    Some(ours) => *ours = job,
                    // Read again as `enqueue` does: the store filled in its
                    // origin.
                    None => {
                        let job = repository.job(id).ok().flatten().unwrap_or(job);
                        state.jobs.push(job);
                    }
                }
            }
            Ok(Some(result))
        })();
        for id in leased {
            let _ = repository.release(id);
        }
        if matches!(changed, Ok(Some(_))) {
            self.shared.changed();
            self.shared.wake.notify_all();
        }
        changed
    }

    pub(crate) fn cancel(&self, id: JobId) -> Result<(), JobActionError> {
        // Under one lock: a run going now undoes what it sent itself, and
        // must not end in between and be taken for none.
        let mut state = self.shared.state();
        self.shared.transition_in(&mut state, id, Job::cancel)?;
        undo_cancelled(&self.shared, &mut state, id);
        Ok(())
    }

    /// Cancels a job no run ever took up; one that started is left alone.
    /// Whether it was cancelled.
    pub(crate) fn cancel_unstarted(&self, id: JobId) -> Result<bool, JobActionError> {
        // Under one lock, so it cannot start in between.
        let mut state = self.shared.state();
        let waits = state
            .job_mut(id)
            .is_some_and(|job| job.state() == JobState::Queued && job.never_ran());
        if waits {
            self.shared.transition_in(&mut state, id, Job::cancel)?;
        }
        Ok(waits)
    }

    /// Cancels a job that waits, whether or not an earlier run put it off;
    /// one at work is left alone. Whether it was cancelled.
    pub(crate) fn cancel_waiting(&self, id: JobId) -> Result<bool, JobActionError> {
        // Under one lock, so it cannot start in between.
        let mut state = self.shared.state();
        let waits = !state.workers.contains_key(&id)
            && (state.job_mut(id)).is_some_and(|job| job.state() == JobState::Queued);
        if waits {
            self.shared.transition_in(&mut state, id, Job::cancel)?;
        }
        Ok(waits)
    }

    pub(crate) fn retry(&self, id: JobId) -> Result<(), JobActionError> {
        self.shared.by_hand_while(id, || {
            self.shared
                .transition(id, |job| self.shared.ask_again(job))
                .map(drop)
        })
    }

    /// Queues a failed or cancelled job again, like `retry`, to start no
    /// earlier than `at` (now when `None`).
    pub(crate) fn retry_at(&self, id: JobId, at: Option<SystemTime>) -> Result<(), JobActionError> {
        self.shared.by_hand_while(id, || {
            self.shared
                .transition(id, |job| {
                    self.shared.ask_again(job)?;
                    match at {
                        Some(at) => job.wait_until(at),
                        None => Ok(()),
                    }
                })
                .map(drop)
        })
    }
}

/// What a test sees of a queue, also after the queue is dropped.
#[cfg(test)]
pub(crate) struct QueueProbe(Arc<Shared>);

#[cfg(test)]
impl QueueProbe {
    /// Whether the queue started closing: its handlers were told to stop.
    pub(crate) fn closing(&self) -> bool {
        self.0.state().closing
    }

    /// Whether the queue gave up the job's lease while its handler runs.
    pub(crate) fn gave_up(&self, id: JobId) -> bool {
        self.0.state().lost.contains(&id)
    }

    /// Whether the job's handler has not returned yet.
    pub(crate) fn runs(&self, id: JobId) -> bool {
        self.0.state().workers.contains_key(&id)
    }
}

impl Drop for JobQueue {
    /// Tells running handlers to stop and waits for the scheduler, then a
    /// little for the handlers, which may still save what they resume
    /// from. Running jobs stay running in storage, so the next start
    /// resumes them. Once this returns, no worker saves a job again: a
    /// handler still busy is refused its saves (`SaveNotKept`), and only
    /// gives up its lease when it returns.
    fn drop(&mut self) {
        {
            let mut state = self.shared.state();
            state.closing = true;
            for stop in state.workers.values() {
                stop.stop();
            }
        }
        self.shared.wake.notify_all();
        if let Some(scheduler) = self.scheduler.take() {
            let _ = scheduler.join();
        }
        // Stopped handlers give up their leases as they return (`finish`):
        // wait for them a little, so the next runner resumes their jobs at
        // once. One still busy keeps its lease until it runs out. Ends
        // storage refused are saved again meanwhile.
        let deadline = Instant::now() + self.shared.settings.closing_wait;
        let mut state = self.shared.state();
        loop {
            self.shared.save_unsaved(&mut state);
            let left = deadline.saturating_duration_since(Instant::now());
            if (state.workers.is_empty() && state.unsaved.is_empty()) || left.is_zero() {
                break;
            }
            let wait = if state.unsaved.is_empty() {
                left
            } else {
                left.min(CLOSING_RETRY)
            };
            state = self
                .shared
                .wake
                .wait_timeout(state, wait)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        // An end still refused stays running in storage: the next runner to
        // read it (the other one, if it is up) runs it again from its last
        // checkpoint.
        for id in std::mem::take(&mut state.unsaved) {
            let _ = self.shared.repository.release(id);
        }
        state.closed = true;
        drop(state);
        let _ = self.shared.repository.leave();
    }
}

/// Scheduler thread: every tick renews leases, says the runner is up and
/// reads storage again; in between it starts due jobs up to the limit, then
/// sleeps until a job changes, the earliest retry or time is due, or the
/// next tick.
fn schedule(shared: &Arc<Shared>) {
    let mut state = shared.state();
    loop {
        if state.closing {
            return;
        }
        if Instant::now() >= state.next_tick {
            if let Some(gate) = &shared.gate {
                drop(state);
                gate.refresh();
                state = shared.state();
                if state.closing {
                    return;
                }
            }
            tick(shared, &mut state);
            state.next_tick = Instant::now() + shared.settings.tick;
        }
        let now = bardo_domain::now();
        if !state.paused {
            start_due(shared, &mut state, now);
        }

        // A queued job waits for its backoff and its time, whichever is
        // later.
        let next_retry = state
            .jobs
            .iter()
            .filter(|job| job.state() == JobState::Queued)
            .filter_map(|job| job.retry_at().max(job.run_at()))
            .filter(|at| *at > now)
            .min()
            .map(|at| at.duration_since(now).unwrap_or_default());
        let next_tick = state.next_tick.saturating_duration_since(Instant::now());
        let mut wait = next_retry.map_or(next_tick, |retry| retry.min(next_tick));
        // A QA build's clock may be moved past it.
        if bardo_domain::clock_moves() {
            wait = wait.min(MOVED_CLOCK_LOOK);
        }
        state = shared
            .wake
            .wait_timeout(state, wait)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0;
    }
}

/// Starts due jobs up to the limit, each once this runner leases it.
fn start_due(shared: &Arc<Shared>, state: &mut MutexGuard<'_, State>, now: SystemTime) {
    let repository = &shared.repository;
    let mut tried = HashSet::new();
    while state.workers.len() < shared.settings.max_running {
        // A job whose cancelled run is still stopping waits for it: a job
        // never has two workers. A job whose time came goes before the
        // others, oldest time first: its time is a promise.
        let State {
            jobs,
            workers,
            elsewhere,
            unsaved,
            held: held_now,
            ..
        } = &mut **state;
        let held = *held_now;
        let gate = shared.gate.as_deref();
        let Some(index) = jobs
            .iter()
            .enumerate()
            .filter(|(_, job)| {
                job.is_due(now)
                    && (!held || job.kind() == JobKind::Restore)
                    && !gate.is_some_and(|gate| gate.waits(job))
                    && !workers.contains_key(&job.id())
                    && !unsaved.contains(&job.id())
                    && !elsewhere.contains(&job.id())
                    && !tried.contains(&job.id())
            })
            .min_by_key(|(_, job)| job.run_at().map_or((1, None), |at| (0, Some(at))))
            .map(|(index, _)| index)
        else {
            break;
        };
        let id = jobs[index].id();
        tried.insert(id);
        // A hold taken since the last tick (a media move, ADR-0047) stops
        // the start at once, not one tick later.
        if jobs[index].kind() != JobKind::Restore && matches!(repository.holder(now), Ok(Some(_))) {
            *held_now = true;
            shared.changed();
            break;
        }
        match repository.lease(id, now, now + shared.settings.lease) {
            Ok(true) => {}
            Ok(false) => {
                elsewhere.insert(id);
                continue;
            }
            Err(error) => {
                tracing::warn!(job = %id, "could not lease a job: {error}");
                continue;
            }
        }
        // What another runner did with it since this copy was read.
        match repository.job(id) {
            Ok(Some(stored)) => jobs[index] = stored,
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(job = %id, "could not read a leased job: {error}");
                let _ = repository.release(id);
                continue;
            }
        }
        let job = &mut jobs[index];
        if job.state() == JobState::Running {
            // Left running by a runner that is gone.
            job.interrupt().expect("a running job can be interrupted");
            let _ = repository.save(job);
        }
        if !job.is_due(now) {
            let _ = repository.release(id);
            shared.changed();
            continue;
        }
        job.start(now).expect("a due job starts");
        // A failed save leaves the job queued in storage; it runs now
        // and, after a restart, again.
        let _ = repository.save(job);
        let job = job.clone();
        let stop = Arc::new(StopSignal::default());
        state.workers.insert(id, Arc::clone(&stop));
        if let Err(error) = spawn_worker(shared, &job, stop) {
            state.workers.remove(&id);
            if let Some(job) = state.job_mut(id) {
                let failure = shared.redacted(
                    id,
                    JobFailure::unexpected(format!("could not start: {error}")),
                );
                let _ = job.fail_attempt(failure, now, &shared.settings.retry);
                let _ = repository.save(job);
            }
            let _ = repository.release(id);
        }
        shared.changed();
    }
}

/// Runs the handler of a job just cancelled while no run of it was going
/// (or one that ended without learning of it), when it has something to
/// undo outside Bardo (`JobHandler::undoes_on_cancel`). It goes at once, whatever the limit of
/// running jobs: what it undoes is about to start. The run is a cancelled
/// one from its first moment, so the job stays as it is but for what the
/// handler saves. Best effort: a job that cannot be leased is left alone.
fn undo_cancelled(shared: &Arc<Shared>, state: &mut State, id: JobId) {
    if state.closing || state.held || state.workers.contains_key(&id) {
        return;
    }
    let Some(job) = state.job_mut(id).map(|job| job.clone()) else {
        return;
    };
    let undoes = job.state() == JobState::Cancelled
        && shared
            .handlers
            .get(&job.kind())
            .is_some_and(|handler| handler.undoes_on_cancel(job.external_handle()));
    if !undoes {
        return;
    }
    let now = bardo_domain::now();
    if !matches!(
        shared
            .repository
            .lease(id, now, now + shared.settings.lease),
        Ok(true)
    ) {
        tracing::warn!(job = %id, "could not lease a cancelled job to undo what it sent");
        return;
    }
    let stop = Arc::new(StopSignal::default());
    stop.cancel();
    // Known from the start: a handler that fails before it looks is not
    // run again for it.
    stop.see();
    state.workers.insert(id, Arc::clone(&stop));
    if let Err(error) = spawn_worker(shared, &job, stop) {
        tracing::warn!(job = %id, "could not undo what a cancelled job sent: {error}");
        state.workers.remove(&id);
        let _ = shared.repository.release(id);
    }
    shared.changed();
}

/// Renews this runner's leases, says it is up, and reads the jobs and the
/// other runners again.
fn tick(shared: &Arc<Shared>, state: &mut MutexGuard<'_, State>) {
    let repository = &shared.repository;
    let now = bardo_domain::now();
    if let Err(error) = repository.heartbeat(shared.runner.role, shared.started_at, now) {
        tracing::warn!("could not say the job runner is up: {error}");
    }
    match repository.runners(now.checked_sub(RUNNER_ALIVE).unwrap_or(now)) {
        Ok(others) => {
            // The app shows whether the agent runs: a view watching the
            // revision reads it again when one comes or goes.
            let roles = |seen: &[RunnerSeen]| seen.iter().map(|r| r.role).collect::<HashSet<_>>();
            if roles(&others) != roles(&state.others) {
                shared.changed();
            }
            state.others = others;
        }
        Err(error) => tracing::warn!("could not read the other job runners: {error}"),
    }
    match repository.holder(now) {
        Ok(holder) => {
            if state.held != holder.is_some() {
                state.held = holder.is_some();
                shared.changed();
            }
        }
        Err(error) => tracing::warn!("could not read the database hold: {error}"),
    }
    let running: Vec<JobId> = state
        .workers
        .keys()
        .filter(|id| !state.lost.contains(id))
        .copied()
        .collect();
    let leased: Vec<JobId> = running.iter().chain(&state.unsaved).copied().collect();
    let lost = match repository.renew(&leased, now + shared.settings.lease) {
        Ok(lost) => {
            state.renewed_at = now;
            lost
        }
        Err(error) => {
            tracing::warn!("could not renew job leases: {error}");
            // Past its lease another runner may take any of them.
            let expired = now
                .duration_since(state.renewed_at)
                .is_ok_and(|since| since >= shared.settings.lease);
            // An unsaved end stays: giving it up here would queue it again
            // on this runner's own next read. Its lease runs out all the
            // same, and the other runner may then run the job again; once
            // that runner holds it, saving the end here is refused.
            if expired { running } else { Vec::new() }
        }
    };
    for id in lost {
        if state.unsaved.contains(&id) {
            // Its end was never saved and its lease is gone. Saving it again
            // below is refused while another runner holds the job, whose
            // copy then wins; a runner that only queued it again and let
            // go does not keep this finished run from being saved (#202).
            tracing::warn!(job = %id, "lost the lease on a job whose end was not saved");
            continue;
        }
        // Another runner took it, or may (this process slept past its
        // lease): this run stops, and that one's goes on.
        tracing::warn!(job = %id, "lost the lease on a running job");
        if let Some(stop) = state.workers.get(&id) {
            stop.lose();
        }
        state.lost.insert(id);
    }
    shared.save_unsaved(state);
    reconcile(shared, state, now);
}

/// Reads the runner's jobs from storage again: another runner may have
/// queued, run, finished or cancelled any of them. Jobs running here keep
/// their copy (it has the live progress). A job left running by a runner
/// that is gone is queued again.
fn reconcile(shared: &Arc<Shared>, state: &mut MutexGuard<'_, State>, now: SystemTime) {
    let repository = &shared.repository;
    let (stored, held) = match (
        repository.list(shared.owner),
        repository.held_elsewhere(shared.owner, now),
    ) {
        (Ok(stored), Ok(held)) => (stored, held),
        (Err(error), _) | (_, Err(error)) => {
            tracing::warn!("could not read the jobs again: {error}");
            return;
        }
    };
    let mut jobs = Vec::with_capacity(stored.len());
    for mut job in stored {
        let id = job.id();
        if (state.workers.contains_key(&id) || state.unsaved.contains(&id))
            && let Some(ours) = state.jobs.iter().find(|ours| ours.id() == id)
        {
            jobs.push(ours.clone());
            continue;
        }
        if !shared.runner.takes(&job) {
            continue;
        }
        if job.state() == JobState::Running
            && !held.contains(&id)
            && repository
                .lease(id, now, now + shared.settings.lease)
                .unwrap_or(false)
        {
            if let Ok(Some(stored)) = repository.job(id) {
                job = stored;
            }
            if job.state() == JobState::Running {
                job.interrupt().expect("a running job can be interrupted");
                let _ = repository.save(&job);
            }
            let _ = repository.release(id);
        }
        jobs.push(job);
    }
    // A job running here that storage lost stays until its run ends.
    for ours in &state.jobs {
        if state.workers.contains_key(&ours.id()) && !jobs.iter().any(|j| j.id() == ours.id()) {
            jobs.push(ours.clone());
        }
    }
    let changed = jobs != state.jobs || held != state.elsewhere;
    state.jobs = jobs;
    state.elsewhere = held;
    if changed {
        shared.changed();
    }
}

fn spawn_worker(shared: &Arc<Shared>, job: &Job, stop: Arc<StopSignal>) -> std::io::Result<()> {
    let handler = shared.handlers.get(&job.kind()).cloned();
    let kind = job.kind();
    let payload = job.payload().to_owned();
    // The project the job was queued for: its keys pay (#343).
    let project = job.origin().project;
    let mut cx = JobContext {
        id: job.id(),
        kind,
        attempt: job.attempts(),
        checkpoint: job.checkpoint().map(str::to_owned),
        external_handle: job.external_handle().map(str::to_owned),
        paid_call: job.paid_call().map(str::to_owned),
        deferred: None,
        by_hand: shared.is_by_hand(job.id()),
        stop,
        shared: Arc::clone(shared),
    };
    thread::Builder::new()
        .name(format!("job-{kind}"))
        .spawn(move || {
            let _keys = crate::project_keys::work_for(project);
            let result = match handler {
                None => Err(JobFailure::unexpected(format!("no handler for {kind}"))),
                Some(handler) => {
                    panic::catch_unwind(AssertUnwindSafe(|| handler.run(&payload, &mut cx)))
                        .unwrap_or_else(|panic| Err(JobFailure::unexpected(panic_message(&*panic))))
                }
            };
            let shared = Arc::clone(&cx.shared);
            shared.finish(cx.id, result, cx.deferred);
        })
        .map(drop)
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    let message = panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned());
    format!("handler panicked: {message}")
}

/// A poisoned lock only means a thread panicked while holding it; the job
/// list stays consistent because every change is a single assignment.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
