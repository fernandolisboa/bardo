//! The Claude route (#548, ADR-0060): which way Claude text goes, the
//! Claude API with the saved key (the default) or the user's own Claude
//! plan through their Claude Code.
//!
//! Every text feature gets [`RoutedText`] in place of the Claude API
//! generator. It follows the route the user picked and returns which
//! provider wrote the text, so Costs records it there: a plan run at no
//! charge, under the Claude plan. With the plan first, a checked plan
//! counts as a saved Claude key wherever a feature asks for one (as the
//! Higgsfield plan does, ADR-0028 §1): the job handlers read the key
//! through the key ring, which hands them [`plan_key`] in place of a key
//! that is not saved.
//!
//! The other route takes over a request only when the user said so
//! (#549): by a setting for that direction, or by asking for it on a job
//! that failed. A switch covers a request the first route refused before
//! doing any of it (nothing billed) and the rest of that job; the next
//! job starts on the first route again. Moving to the key passes the
//! price estimate and the budget check first. What a run of a job knows
//! about its route is kept for its thread ([`for_job`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use bardo_domain::{
    ApiKey, ClaudeCode, ClaudeRoute, ClaudeRouteSwitches, GeneratedText, JobFailure, JobId,
    LimitReason, PlanLimitStatus, Provider, ProviderFailure, ProviderFailureKind, Stop,
    TextGenerator, TextProvider, TextRequest, WebResearcher,
};

use crate::claude_plan::ClaudePlanOutcome;

/// What the key ring hands a job for Claude when the plan comes first
/// and no key is saved. It never reaches Anthropic: [`RoutedText`] sends
/// nothing with it to the API, and research refuses it.
const PLAN_KEY: &str = "bardo-claude-plan-route";

/// The stand-in for a Claude key while the plan comes first.
pub(crate) fn plan_key() -> ApiKey {
    ApiKey::parse(Provider::Claude, PLAN_KEY).expect("a valid stand-in key")
}

/// Whether `key` is the plan's stand-in, not a key of the user's.
pub(crate) fn is_plan_key(key: &ApiKey) -> bool {
    key.expose() == PLAN_KEY
}

/// The route as it stands, shared by the app, the key ring and the text
/// generator the jobs use.
#[derive(Clone, Default)]
pub(crate) struct ClaudeRouteHandle {
    now: Arc<RwLock<RouteNow>>,
    /// One check before a plan run at a time.
    checking: Arc<Mutex<()>>,
    /// Whether the API key may pay a request the plan refused: the price
    /// estimate and the budget check ([`crate::costs::CostBook`]), set
    /// once the cost book exists. Without it nothing moves to the key.
    key_may_pay: Arc<OnceLock<KeyMayPay>>,
    /// Who writes text and who researches (#570): the route above is
    /// Claude's, taken only while Claude writes.
    pub(crate) choice: crate::text_choice::AiChoiceHandle,
    /// The ChatGPT plan's route (#572), set only in a build that offers
    /// it (`CHATGPT_PLAN_ROUTE_ON`): unset, OpenAI's text uses the key.
    pub(crate) chatgpt: Arc<OnceLock<crate::openai_route::ChatGptRoute>>,
    /// The Google route (#578): the Gemini key or the Google AI plan.
    pub(crate) google: crate::google_route::GoogleRouteHandle,
}

/// Says whether the key of `provider` (Claude's or OpenAI's) may pay
/// `request` now, written by `model` when the caller names it, or why not
/// (English, for the job's failure).
pub(crate) type KeyMayPay =
    Arc<dyn Fn(Provider, Option<&'static str>, &TextRequest) -> Result<(), String> + Send + Sync>;

/// A route for each text provider, where one is settled or asked for
/// (#787): one job may write with one provider and check with another, and
/// the route of one never moves the other's requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct JobRoutes {
    claude: Option<ClaudeRoute>,
    openai: Option<ClaudeRoute>,
    google: Option<ClaudeRoute>,
}

impl JobRoutes {
    /// These, with `provider`'s text on `route`.
    pub(crate) fn with(mut self, provider: TextProvider, route: ClaudeRoute) -> Self {
        self.set(provider, route);
        self
    }

    /// These, with `provider`'s text on its first route.
    fn without(mut self, provider: TextProvider) -> Self {
        *self.slot(provider) = None;
        self
    }

    fn of(self, provider: TextProvider) -> Option<ClaudeRoute> {
        match provider {
            TextProvider::Claude => self.claude,
            TextProvider::OpenAi => self.openai,
            TextProvider::Google => self.google,
        }
    }

    fn set(&mut self, provider: TextProvider, route: ClaudeRoute) {
        *self.slot(provider) = Some(route);
    }

    fn slot(&mut self, provider: TextProvider) -> &mut Option<ClaudeRoute> {
        match provider {
            TextProvider::Claude => &mut self.claude,
            TextProvider::OpenAi => &mut self.openai,
            TextProvider::Google => &mut self.google,
        }
    }
}

/// What the running job's thread knows about its text routes.
#[derive(Default)]
struct JobRoute {
    /// The route each provider of this job is settled on: the one the user
    /// asked for on the failed job, or the one a switch moved it to.
    /// Nothing switches a second time.
    settled: JobRoutes,
    /// The limit the last text request of this run failed for, with the
    /// failure's detail and whether it was OpenAI's route (#572), so the
    /// job's failure can say which.
    stopped_by: Option<StoppedBy>,
    /// Whether the user started or continued this job by hand since Bardo
    /// opened (#572): a request of any other job is Bardo working on its
    /// own, which the ChatGPT plan takes only with the user's consent.
    by_hand: bool,
}

/// The limit a text request failed for (#549, #572).
#[derive(Clone)]
pub(crate) struct StoppedBy {
    pub(crate) reason: StopReason,
    /// The failure's detail, which the job's failure carries.
    pub(crate) detail: String,
}

/// Why a text request stopped a job, for the job's failure kind.
#[derive(Clone, Copy)]
pub(crate) enum StopReason {
    /// A limit of the Claude route.
    Claude(LimitReason),
    /// A limit of the OpenAI route.
    OpenAi(LimitReason),
    /// The ChatGPT plan may not be used while Bardo works on its own.
    NotOnItsOwn,
    /// A limit of the Google route (#578).
    Google(LimitReason),
}

thread_local! {
    static JOB: RefCell<Option<JobRoute>> = const { RefCell::new(None) };
}

/// Marks this thread as a job's run until dropped. Not `Send`: the mark
/// belongs to the thread that made it.
pub(crate) struct JobRouteScope {
    previous: Option<JobRoute>,
    _thread: std::marker::PhantomData<*const ()>,
}

impl Drop for JobRouteScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        JOB.with(|job| *job.borrow_mut() = previous);
    }
}

/// Runs this thread's text as one job's until the returned guard is
/// dropped: each provider's on the route in `asked` when the user asked
/// for one for this job, else on its first route until a switch moves it.
///
/// `by_hand` says whether the user started or continued the job by hand
/// since Bardo opened (#572); a price asked on the user's behalf is.
pub(crate) fn for_job(asked: JobRoutes, by_hand: bool) -> JobRouteScope {
    let previous = JOB.with(|job| {
        job.borrow_mut().replace(JobRoute {
            settled: asked,
            stopped_by: None,
            by_hand,
        })
    });
    JobRouteScope {
        previous,
        _thread: std::marker::PhantomData,
    }
}

/// The route `provider`'s text of this thread's job is settled on, if it
/// is.
pub(crate) fn settled(provider: TextProvider) -> Option<ClaudeRoute> {
    JOB.with(|job| {
        job.borrow()
            .as_ref()
            .and_then(|job| job.settled.of(provider))
    })
}

/// Whether this thread's text is the user's own: a job the user started
/// or continued by hand since Bardo opened, or no job at all (a request
/// the user is waiting for on a screen).
pub(crate) fn by_hand() -> bool {
    JOB.with(|job| job.borrow().as_ref().is_none_or(|job| job.by_hand))
}

/// Keeps `provider`'s text of this thread's job on `route`.
pub(crate) fn settle(provider: TextProvider, route: ClaudeRoute) {
    JOB.with(|job| {
        if let Some(job) = job.borrow_mut().as_mut() {
            job.settled.set(provider, route);
        }
    });
}

pub(crate) fn note_stopped_by(stopped_by: Option<StoppedBy>) {
    JOB.with(|job| {
        if let Some(job) = job.borrow_mut().as_mut() {
            job.stopped_by = stopped_by;
        }
    });
}

/// `failure` of this thread's job, saying which Claude limit stopped it
/// when its last Claude text request failed for one and the failure is
/// that request's (it carries its detail).
pub(crate) fn job_failure(mut failure: JobFailure) -> JobFailure {
    use bardo_domain::JobFailureKind;
    let stopped_by = JOB.with(|job| job.borrow().as_ref().and_then(|job| job.stopped_by.clone()));
    let Some(StoppedBy { reason, detail }) = stopped_by else {
        return failure;
    };
    if !failure.detail.contains(&detail) {
        return failure;
    }
    match (failure.kind, reason) {
        (JobFailureKind::LimitReached, StopReason::Claude(reason)) => failure.stopped_by(reason),
        (JobFailureKind::LimitReached, StopReason::OpenAi(reason)) => {
            if let Some(kind) = JobFailureKind::of_openai_limit(reason) {
                failure.kind = kind;
            }
            failure
        }
        (JobFailureKind::LimitReached, StopReason::Google(reason)) => {
            failure.stopped_by_google(reason)
        }
        (JobFailureKind::NotAllowed, StopReason::NotOnItsOwn) => {
            failure.kind = JobFailureKind::ChatGptPlanNotOnItsOwn;
            failure
        }
        _ => failure,
    }
}

/// The plan `provider`'s text may be written on.
fn plan_of(provider: TextProvider) -> Provider {
    match provider {
        TextProvider::Claude => Provider::ClaudePlan,
        TextProvider::OpenAi => Provider::ChatGptPlan,
        TextProvider::Google => Provider::GooglePlan,
    }
}

#[derive(Default)]
struct RouteNow {
    first: ClaudeRoute,
    /// The Claude Code in use: the one the user chose, else the first
    /// found.
    program: Option<PathBuf>,
    /// The last check of each file checked in this session.
    checked: HashMap<PathBuf, ClaudePlanOutcome>,
    /// When the other route takes over a refused request.
    switches: ClaudeRouteSwitches,
    /// The jobs the user asked to run on a route of their own, for this
    /// session: a failed job run again on the other route.
    asked: HashMap<JobId, JobRoutes>,
    /// The jobs of this session with text that ended on a route other than
    /// its provider's first: asked onto it, or switched to it. The jobs
    /// panel says so.
    ran_on: HashMap<JobId, JobRoutes>,
    /// Which way OpenAI's text goes first (#572): the key until the user
    /// picks the ChatGPT plan. Read only while the plan is offered.
    openai_first: ClaudeRoute,
    /// When the other OpenAI route takes over a refused request.
    openai_switches: ClaudeRouteSwitches,
    /// Whether the user let Bardo use the ChatGPT plan while it works on
    /// its own (#571, #572).
    plan_on_its_own: bool,
}

impl ClaudeRouteHandle {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, RouteNow> {
        self.now.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, RouteNow> {
        self.now.write().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn first(&self) -> ClaudeRoute {
        self.read().first
    }

    /// Whether this build offers the ChatGPT plan's route (#572).
    pub(crate) fn chatgpt_offered(&self) -> bool {
        self.chatgpt.get().is_some()
    }

    /// The route OpenAI's text takes first: the key in a build that does
    /// not offer the ChatGPT plan, whatever was saved.
    pub(crate) fn openai_first(&self) -> ClaudeRoute {
        if self.chatgpt_offered() {
            self.read().openai_first
        } else {
            ClaudeRoute::ApiKey
        }
    }

    pub(crate) fn set_openai_first(&self, first: ClaudeRoute) {
        self.write().openai_first = first;
    }

    /// The route this thread's OpenAI text takes now: its job's, once that
    /// is settled, else the first. Always the key without the plan.
    pub(crate) fn openai_now(&self) -> ClaudeRoute {
        if !self.chatgpt_offered() {
            return ClaudeRoute::ApiKey;
        }
        settled(TextProvider::OpenAi).unwrap_or_else(|| self.openai_first())
    }

    pub(crate) fn openai_switches(&self) -> ClaudeRouteSwitches {
        if self.chatgpt_offered() {
            self.read().openai_switches
        } else {
            ClaudeRouteSwitches::default()
        }
    }

    pub(crate) fn set_openai_switches(&self, switches: ClaudeRouteSwitches) {
        self.write().openai_switches = switches;
    }

    pub(crate) fn plan_on_its_own(&self) -> bool {
        self.read().plan_on_its_own
    }

    pub(crate) fn set_plan_on_its_own(&self, on: bool) {
        self.write().plan_on_its_own = on;
    }

    /// Whether the ChatGPT plan comes first and is signed in (#572): then
    /// it counts as a saved OpenAI key wherever a feature asks for one, as
    /// the Claude plan does for Claude's.
    pub(crate) fn chatgpt_counts_as_key(&self) -> bool {
        self.choice.text() == TextProvider::OpenAi
            && self.openai_first() == ClaudeRoute::Plan
            && self
                .chatgpt
                .get()
                .is_some_and(|plan| plan.sessions.signed_in(Provider::ChatGptPlan))
    }

    /// Whether the Google AI plan comes first and may write (#578): then
    /// it counts as a saved Gemini key for Google's text, as the Claude
    /// plan does for Claude's. Nothing else the Gemini key pays sees it.
    pub(crate) fn google_counts_as_key(&self) -> bool {
        self.choice.text() == TextProvider::Google && self.google.plan_may_write()
    }

    pub(crate) fn set_first(&self, first: ClaudeRoute) {
        self.write().first = first;
    }

    /// The route this thread's Claude text takes now: its job's, once
    /// that is settled (asked for, or switched), else the first.
    pub(crate) fn now(&self) -> ClaudeRoute {
        settled(TextProvider::Claude).unwrap_or_else(|| self.first())
    }

    pub(crate) fn switches(&self) -> ClaudeRouteSwitches {
        self.read().switches
    }

    pub(crate) fn set_switches(&self, switches: ClaudeRouteSwitches) {
        self.write().switches = switches;
    }

    /// Runs the text of `job` on `routes` from its next run on, whatever
    /// comes first.
    pub(crate) fn ask_for(&self, job: JobId, routes: JobRoutes) {
        self.write().asked.insert(job, routes);
    }

    /// Runs `provider`'s text of `job` on its first route again; what was
    /// asked for another provider's stays.
    pub(crate) fn forget_route(&self, job: JobId, provider: TextProvider) {
        let left = self.asked_for(job).without(provider);
        self.ask_for(job, left);
    }

    /// The routes the user asked for `job`.
    pub(crate) fn asked_for(&self, job: JobId) -> JobRoutes {
        self.read().asked.get(&job).copied().unwrap_or_default()
    }

    /// Forgets what was asked for `job`: it is over.
    pub(crate) fn forget(&self, job: JobId) {
        self.write().asked.remove(&job);
    }

    /// Keeps the routes this thread's job settled on, when it did, as its
    /// run ends: the jobs panel says which route did the text of a job that
    /// was asked onto the other one or switched.
    pub(crate) fn note_ran_on(&self, job: JobId) {
        let routes = JOB.with(|job| job.borrow().as_ref().map(|job| job.settled));
        self.write().ran_on.insert(job, routes.unwrap_or_default());
    }

    /// The routes `job` ended on in this session that are not simply the
    /// first, each with the plan of its provider.
    pub(crate) fn ran_on(&self, job: JobId) -> Vec<(ClaudeRoute, Provider)> {
        let routes = self.read().ran_on.get(&job).copied().unwrap_or_default();
        TextProvider::ALL
            .into_iter()
            .filter_map(|provider| Some((routes.of(provider)?, plan_of(provider))))
            .collect()
    }

    /// Hands over the price estimate and budget check a switch to the
    /// key passes first. Set once; a second one is ignored.
    pub(crate) fn set_key_may_pay(&self, check: KeyMayPay) {
        let _ = self.key_may_pay.set(check);
    }

    /// Whether `provider`'s key may pay `request` now (by `model`, when
    /// named), or why not: nothing moves to a key without that check.
    pub(crate) fn key_may_pay(
        &self,
        provider: Provider,
        model: Option<&'static str>,
        request: &TextRequest,
    ) -> Result<(), String> {
        match self.key_may_pay.get() {
            Some(check) => check(provider, model, request),
            None => Err("its price could not be checked".to_owned()),
        }
    }

    pub(crate) fn program(&self) -> Option<PathBuf> {
        self.read().program.clone()
    }

    pub(crate) fn set_program(&self, program: Option<PathBuf>) {
        self.write().program = program;
    }

    /// What the last check of `program` found in this session.
    pub(crate) fn outcome(&self, program: &Path) -> Option<ClaudePlanOutcome> {
        self.read().checked.get(program).cloned()
    }

    pub(crate) fn record(&self, program: PathBuf, outcome: ClaudePlanOutcome) {
        self.write().checked.insert(program, outcome);
    }

    /// Whether the plan comes first and may write: a Claude Code is in
    /// use and no check of it failed in this session. One not checked yet
    /// is checked before its first run, which fails the job with the
    /// card's reason when the check does not pass.
    pub(crate) fn plan_counts_as_key(&self) -> bool {
        if self.choice.text() != TextProvider::Claude {
            return false;
        }
        let now = self.read();
        now.first == ClaudeRoute::Plan
            && now.program.as_ref().is_some_and(|program| {
                now.checked.get(program).is_none_or(|outcome| {
                    outcome.passed() || transient(outcome) || limit_reached(outcome)
                })
            })
    }
}

impl ClaudeRouteHandle {
    /// Held while a check runs: one check at a time, from a job, the
    /// start-up or the card.
    pub(crate) fn one_check(&self) -> std::sync::MutexGuard<'_, ()> {
        self.checking.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the last check of `program` in this session found, checked
    /// now when it was not, or when its run did not answer (that may pass
    /// the next time). `None` when `stop` was asked while it waited for
    /// another check: nothing was run.
    pub(crate) fn checked(
        &self,
        claude: &dyn ClaudeCode,
        program: &Path,
        stop: &Stop,
    ) -> Option<ClaudePlanOutcome> {
        // A limit says nothing once it has reset, or when no reset time
        // came with it: the plan is asked again.
        let limit_holds = || {
            claude.plan_limit().is_some_and(|limit| {
                limit.status == PlanLimitStatus::Refused
                    && limit.resets_at.is_some()
                    && limit.still_holds(bardo_domain::now())
            })
        };
        let settled = |outcome: Option<ClaudePlanOutcome>| {
            outcome.filter(|o| !transient(o) && (!limit_reached(o) || limit_holds()))
        };
        if let Some(outcome) = settled(self.outcome(program)) {
            return Some(outcome);
        }
        let _one = loop {
            if stop.asked() {
                return None;
            }
            match self.checking.try_lock() {
                Ok(guard) => break guard,
                Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        };
        // Another request may have checked it while this one waited.
        if let Some(outcome) = settled(self.outcome(program)) {
            return Some(outcome);
        }
        let checked = crate::claude_plan::check_now(claude, program);
        if let Some(detail) = &checked.detail {
            tracing::warn!(
                outcome = ?checked.outcome,
                "Claude plan check before a run of {}: {}",
                program.display(),
                detail.chars().take(200).collect::<String>()
            );
        }
        self.record(program.to_path_buf(), checked.outcome.clone());
        Some(checked.outcome)
    }
}

/// A check whose run did not answer: it says nothing lasting.
fn transient(outcome: &ClaudePlanOutcome) -> bool {
    matches!(
        outcome,
        ClaudePlanOutcome::Failed {
            kind: bardo_domain::ClaudeCodeFailureKind::Unreachable
                | bardo_domain::ClaudeCodeFailureKind::Failed,
            ..
        }
    )
}

/// A check the plan's limit refused.
fn limit_reached(outcome: &ClaudePlanOutcome) -> bool {
    matches!(
        outcome,
        ClaudePlanOutcome::Failed {
            kind: bardo_domain::ClaudeCodeFailureKind::LimitReached,
            ..
        }
    )
}

/// The check Bardo makes as it starts with the plan first, off the UI
/// thread, so the card and the first job know at once whether the plan
/// still answers.
pub struct ClaudePlanStartCheck {
    pub(crate) route: ClaudeRouteHandle,
    pub(crate) claude: Arc<dyn ClaudeCode>,
    pub(crate) program: PathBuf,
}

impl ClaudePlanStartCheck {
    pub fn run(self) {
        self.route
            .checked(&*self.claude, &self.program, &Stop::never());
    }
}

/// Why the plan cannot write, for the job's failure (English, for the
/// log and the jobs panel).
fn unavailable(outcome: &ClaudePlanOutcome) -> String {
    let why = match outcome {
        ClaudePlanOutcome::Passed { .. } => "it passed",
        ClaudePlanOutcome::TooOld { .. } => "Claude Code is older than Bardo needs (claude update)",
        ClaudePlanOutcome::NotSignedIn { .. } => "Claude Code is not signed in (claude auth login)",
        ClaudePlanOutcome::NotAPlan { .. } => {
            "Claude Code is signed in with something that is not a plan"
        }
        ClaudePlanOutcome::Failed { kind, .. } => match kind {
            bardo_domain::ClaudeCodeFailureKind::Missing => "the Claude Code file is not there",
            bardo_domain::ClaudeCodeFailureKind::NotClaudeCode => {
                "the chosen file is not Claude Code"
            }
            bardo_domain::ClaudeCodeFailureKind::NotThePlan => {
                "Claude Code would bill a key or a cloud provider, not the plan"
            }
            bardo_domain::ClaudeCodeFailureKind::SignInRefused => {
                "Anthropic refused Claude Code's sign-in"
            }
            bardo_domain::ClaudeCodeFailureKind::LimitReached => {
                "the plan's usage limit is reached"
            }
            bardo_domain::ClaudeCodeFailureKind::ModelMissing => "the plan lacks the model",
            bardo_domain::ClaudeCodeFailureKind::Unreachable
            | bardo_domain::ClaudeCodeFailureKind::Failed => "the check's run did not answer",
        },
    };
    format!("Claude plan unavailable: {why}; see Settings › Keys and plans")
}

fn plan_refused(kind: ProviderFailureKind, detail: String) -> ProviderFailure {
    ProviderFailure::new(kind, detail).by(Provider::ClaudePlan)
}

/// How a job reads a check that did not pass: a limit as a limit, a run
/// that did not answer as an outage it may retry, and anything the user
/// must fix on the card (sign-in, version, file) as not allowed, never as
/// a rejected key.
fn refused_kind(outcome: &ClaudePlanOutcome) -> ProviderFailureKind {
    use bardo_domain::ClaudeCodeFailureKind as Kind;
    match outcome {
        ClaudePlanOutcome::Failed {
            kind: Kind::LimitReached,
            ..
        } => ProviderFailureKind::LimitReached,
        ClaudePlanOutcome::Failed {
            kind: Kind::Unreachable | Kind::Failed,
            ..
        } => ProviderFailureKind::Unreachable,
        _ => ProviderFailureKind::NotAllowed,
    }
}

/// The text generator every feature gets, and the one place that decides
/// who answers (#570, ADR-0061 §2): the chosen text provider, then, for
/// Claude, its route (the Claude API, or the plan).
pub(crate) struct RoutedText {
    pub(crate) api: Arc<dyn TextGenerator>,
    pub(crate) claude: Arc<dyn ClaudeCode>,
    /// The user's Antigravity command line, for the Google route (#578).
    pub(crate) agy: Arc<dyn bardo_domain::Antigravity>,
    pub(crate) route: ClaudeRouteHandle,
    /// OpenAI's and Google's text adapters.
    pub(crate) others: crate::text_choice::OtherProviders,
    /// The key ring, for the chosen provider's real key in place of its
    /// stand-in.
    pub(crate) keys: Arc<dyn bardo_domain::SecretStore>,
    pub(crate) owner: bardo_domain::ProfileId,
}

/// A request that cannot go to the provider chosen now, refused with
/// nothing sent.
pub(crate) fn not_sent(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::NotAllowed, detail)
}

impl RoutedText {
    /// Writes `request` with a provider other than Claude: the one the
    /// stand-in names, which must be the one chosen now, with its real
    /// key. Nothing goes anywhere else, whatever happens to it.
    fn write_elsewhere(
        &self,
        provider: TextProvider,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let paid_by = provider.provider();
        // A failure that names nobody is that of who was asked.
        let named = |failure: ProviderFailure| match failure.provider {
            Some(_) => failure,
            None => failure.by(paid_by),
        };
        if crate::text_choice::stands_in_for(key) != Some(provider) {
            return Err(not_sent(format!(
                "the text provider changed to {} after this job started; nothing was sent, run it again",
                provider.code()
            ))
            .by(paid_by));
        }
        // OpenAI's text by its route (#572), in a build that offers the
        // ChatGPT plan; without it, on the key as below.
        if provider == TextProvider::OpenAi
            && let Some(plan) = self.route.chatgpt.get()
        {
            return self.write_openai(plan, request, stop).map_err(named);
        }
        // Google's text by its route (#578): the Gemini key or the plan.
        if provider == TextProvider::Google {
            return self.write_google(request, stop).map_err(named);
        }
        let real = crate::text_choice::key_as_saved(&*self.keys, self.owner, paid_by)
            .map_err(|error| {
                ProviderFailure::new(
                    ProviderFailureKind::Unreachable,
                    format!("could not read the {} key: {error}", paid_by.code()),
                )
                .by(paid_by)
            })?
            .ok_or_else(|| {
                ProviderFailure::new(
                    ProviderFailureKind::Rejected,
                    format!("no {} key is saved", paid_by.code()),
                )
                .by(paid_by)
            })?;
        let main = self.route.choice.now().main_model();
        let Some(writer) = self.others.writer(provider, main) else {
            return Err(not_sent(format!("{main} is not a model Bardo writes with")).by(paid_by));
        };
        let written = writer.generate_until(&real, request, stop).map_err(named);
        // No Claude limit speaks for this job's failure.
        note_stopped_by(None);
        written
    }
}

impl RoutedText {
    /// The Claude Code to write with, checked in this session first:
    /// a check that does not pass fails the request with its reason,
    /// having sent nothing.
    fn checked_program(&self, stop: &Stop) -> Result<PathBuf, ProviderFailure> {
        let Some(program) = self.route.program() else {
            return Err(plan_refused(
                ProviderFailureKind::NotAllowed,
                "Claude plan unavailable: no Claude Code was found; see Settings › Keys and plans"
                    .to_owned(),
            ));
        };
        let Some(outcome) = self.route.checked(&*self.claude, &program, stop) else {
            return Err(plan_refused(
                ProviderFailureKind::Unreachable,
                "stopped before the Claude plan was checked; nothing was sent".to_owned(),
            ));
        };
        if outcome.passed() {
            return Ok(program);
        }
        let failure = plan_refused(refused_kind(&outcome), unavailable(&outcome));
        Err(if limit_reached(&outcome) {
            // The check's own run was refused: nothing of the request
            // was sent. The reset time is the one the plan last gave.
            failure.limited(
                self.claude
                    .plan_limit()
                    .filter(|limit| limit.status == PlanLimitStatus::Refused)
                    .map_or(LimitReason::PlanLimit { resets_at: None }, |limit| {
                        limit.reason()
                    }),
            )
        } else {
            failure
        })
    }

    /// Writes `request` on `route`.
    fn write_on(
        &self,
        route: ClaudeRoute,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        match route {
            ClaudeRoute::Plan => {
                let program = self.checked_program(stop)?;
                self.claude.write(&program, request, stop)
            }
            // The stand-in is no key: nothing goes to the API with it
            // (the route changed back after the job read its key, or the
            // job was asked onto the key with none saved).
            ClaudeRoute::ApiKey if is_plan_key(key) => Err(ProviderFailure::new(
                ProviderFailureKind::Rejected,
                "no Claude key is saved",
            )),
            ClaudeRoute::ApiKey => self.api.generate_until(key, request, stop),
        }
    }

    /// The route that takes over a request `route` failed with `failure`,
    /// when the user's settings say so: only a request refused before any
    /// of it was done (a limit with nothing billed), only by the limit
    /// that direction is for, and only for a job not settled on a route
    /// yet. An API rate limit never switches: it passes by itself.
    fn switch_from(&self, route: ClaudeRoute, failure: &ProviderFailure) -> Option<ClaudeRoute> {
        if settled(TextProvider::Claude).is_some() || !failure.refused_unbilled() {
            return None;
        }
        let switches = self.route.switches();
        let wanted = match (route, failure.limit?) {
            (ClaudeRoute::Plan, reason) if reason.is_plan() => switches.to_key,
            (ClaudeRoute::ApiKey, LimitReason::CreditsUsedUp) => switches.to_plan,
            _ => false,
        };
        wanted.then(|| route.other())
    }

    /// Whether `request` may move to `other` now, or why not: the key
    /// must be one of the user's and pass the price estimate and budget
    /// check; the plan's check must pass.
    fn may_move_to(
        &self,
        other: ClaudeRoute,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<(), String> {
        match other {
            ClaudeRoute::ApiKey if is_plan_key(key) => Err("no Claude key is saved".to_owned()),
            ClaudeRoute::ApiKey => self.route.key_may_pay(Provider::Claude, None, request),
            // The plan takes over only once its check passed: the last
            // one of this session, made now when there was none.
            ClaudeRoute::Plan => {
                let Some(program) = self.route.program() else {
                    return Err("no Claude Code was found".to_owned());
                };
                match self.route.checked(&*self.claude, &program, stop) {
                    Some(outcome) if outcome.passed() => Ok(()),
                    Some(outcome) => Err(unavailable(&outcome)),
                    None => Err("stopped before the Claude plan was checked".to_owned()),
                }
            }
        }
    }
}

impl TextGenerator for RoutedText {
    fn generate_until(
        &self,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        // The video's or channel's model is gone (#607): the user picks
        // another, and nobody writes meanwhile.
        if let Some(gone) = crate::text_choice::writing_now()
            .filter(|model| crate::text_choice::offered(model).is_none())
        {
            let provider = gone.provider().provider();
            let gone = gone.model();
            let failure = not_sent(if crate::text_choice::checking_now() {
                format!(
                    "the model of the AI checks, {gone}, is no longer offered; nothing was sent: choose another under AI checks for the video, its channel or in Settings, then run it again"
                )
            } else {
                format!(
                    "the text model {gone} is no longer offered; nothing was sent: choose another for the video or its channel, then run it again"
                )
            });
            return Err(failure.by(provider));
        }
        let chosen = self.route.choice.text();
        if chosen != TextProvider::Claude {
            return self.write_elsewhere(chosen, key, request, stop);
        }
        // A stand-in for another provider's key read before the choice
        // came back to Claude: nothing goes to Anthropic with it.
        if let Some(other) = crate::text_choice::stands_in_for(key) {
            return Err(not_sent(format!(
                "the text provider changed from {} to Claude after this job started; nothing was sent, run it again",
                other.code()
            )));
        }
        let route = self.route.now();
        let mut failure = match self.write_on(route, key, request, stop) {
            Ok(written) => {
                note_stopped_by(None);
                return Ok(written);
            }
            Err(failure) => failure,
        };
        if let Some(other) = self.switch_from(route, &failure) {
            let to = match other {
                ClaudeRoute::ApiKey => Provider::Claude,
                ClaudeRoute::Plan => Provider::ClaudePlan,
            };
            // The call's note on the job follows it before it goes, so a
            // run cut short records it where it went.
            let may = self
                .may_move_to(other, key, request, stop)
                .and_then(|()| crate::costs::in_flight_moved_to(to));
            match may {
                Ok(()) => {
                    tracing::info!(
                        from = route.code(),
                        to = other.code(),
                        "the Claude route switches for the rest of this job: {}",
                        failure.detail.chars().take(200).collect::<String>()
                    );
                    // Settled before the request goes: whatever happens
                    // to it, this job never switches again, and Costs
                    // records it where it went.
                    settle(TextProvider::Claude, other);
                    failure = match self.write_on(other, key, request, stop) {
                        Ok(written) => {
                            note_stopped_by(None);
                            return Ok(written);
                        }
                        Err(failure) => failure,
                    };
                }
                Err(why) => {
                    failure.detail = format!(
                        "{} (not moved to the {}: {why})",
                        failure.detail,
                        match other {
                            ClaudeRoute::ApiKey => "API key",
                            ClaudeRoute::Plan => "Claude plan",
                        }
                    );
                }
            }
        }
        note_stopped_by(
            failure
                .limit
                .filter(|_| failure.refused_unbilled())
                .map(|reason| StoppedBy {
                    reason: StopReason::Claude(reason),
                    detail: failure.detail.clone(),
                }),
        );
        Err(failure)
    }
}

/// Web research by the research provider the user chose (#570), Claude
/// by default. Claude researches through its API whatever the Claude
/// route says (#550, ADR-0060 §1 as amended): for most pages Claude
/// Code's web tools give Claude a smaller model's answer about the page
/// rather than its text, and take none of the limits the API route sends,
/// so the research of ADR-0037 cannot be held to its sources and limits
/// on the plan. A stand-in key is refused here, with nothing sent, and a
/// research's failure never offers another route or provider.
pub(crate) struct KeyOnlyResearch {
    pub(crate) api: Arc<dyn WebResearcher>,
    pub(crate) route: ClaudeRouteHandle,
    pub(crate) others: crate::text_choice::OtherProviders,
    /// The key ring: the key a research was handed must be the chosen
    /// provider's, as saved, so no key reaches another provider.
    pub(crate) keys: Arc<dyn bardo_domain::SecretStore>,
    pub(crate) owner: bardo_domain::ProfileId,
}

impl KeyOnlyResearch {
    /// The researcher of the provider chosen now.
    fn chosen(&self) -> Result<(bardo_domain::ResearchProvider, Arc<dyn WebResearcher>), String> {
        use bardo_domain::ResearchProvider;
        let choice = self.route.choice.now();
        match choice.research {
            ResearchProvider::Claude => Ok((ResearchProvider::Claude, Arc::clone(&self.api))),
            provider => {
                let model = crate::text_choice::research_model(provider, &choice);
                self.others
                    .researcher(provider, model)
                    .map(|found| (provider, Arc::clone(found)))
                    .ok_or_else(|| format!("{} does not research on the web", provider.code()))
            }
        }
    }
}

impl WebResearcher for KeyOnlyResearch {
    fn research_until(
        &self,
        key: &ApiKey,
        request: &bardo_domain::ResearchRequest,
        stop: &Stop,
    ) -> Result<bardo_domain::ResearchNotes, ProviderFailure> {
        if is_plan_key(key) || crate::text_choice::stands_in_for(key).is_some() {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "research on the web uses its provider's API key, and none is saved",
            ));
        }
        let (provider, researcher) = self.chosen().map_err(not_sent)?;
        // The key must be the chosen provider's own: one read before the
        // choice changed is not sent anywhere.
        let saved = crate::text_choice::research_key(&*self.keys, self.owner, provider).map_err(
            |error| {
                ProviderFailure::new(
                    ProviderFailureKind::Unreachable,
                    format!("could not read the research key: {error}"),
                )
            },
        )?;
        if saved.as_ref() != Some(key) {
            return Err(not_sent(format!(
                "the research provider changed to {} after this job started; nothing was sent, run it again",
                provider.code()
            ))
            .by(provider.provider()));
        }
        let done = researcher
            .research_until(key, request, stop)
            .map_err(|failure| {
                if failure.provider.is_none() {
                    failure.by(provider.provider())
                } else {
                    failure
                }
            });
        // The job's last Claude request is this research: an earlier text
        // request's limit no longer speaks for the job's failure.
        note_stopped_by(None);
        done
    }

    fn ceiling(&self, limits: &bardo_domain::ResearchLimits, sent: u64) -> bardo_domain::Metered {
        match self.chosen() {
            Ok((_, researcher)) => researcher.ceiling(limits, sent),
            Err(_) => self.api.ceiling(limits, sent),
        }
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{ResearchLimits, ResearchRequest, TextEffort, TextFormat, TextModel};
    use std::time::SystemTime;

    use super::*;
    use crate::claude_plan::testing::{Answers, FakeClaudeCode};
    use crate::product_sheets::testing::FakeResearcher;
    use crate::testing::FakeTextGenerator;

    fn request() -> TextRequest {
        TextRequest {
            instructions: "Be brief.".into(),
            prompt: "Say hello.".into(),
            images: Vec::new(),
            format: TextFormat::Prose,
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: None,
        }
    }

    fn routed(first: ClaudeRoute) -> (RoutedText, Arc<FakeTextGenerator>, Arc<FakeClaudeCode>) {
        let api = Arc::new(FakeTextGenerator::default());
        let claude = Arc::new(FakeClaudeCode::default());
        let route = ClaudeRouteHandle::default();
        route.set_first(first);
        let text = RoutedText {
            api: Arc::clone(&api) as _,
            claude: Arc::clone(&claude) as _,
            agy: Arc::new(crate::google_plan::testing::FakeAntigravity::default()) as _,
            route,
            others: crate::text_choice::OtherProviders::default(),
            keys: Arc::new(bardo_storage::MemorySecretStore::default()),
            owner: bardo_domain::ProfileId::new(),
        };
        (text, api, claude)
    }

    fn key() -> ApiKey {
        ApiKey::parse(Provider::Claude, "sk-ant-api03-test-key-0001").unwrap()
    }

    #[test]
    fn the_stand_in_never_reaches_the_api() {
        let (text, api, _) = routed(ClaudeRoute::ApiKey);
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Rejected);
        assert!(api.requests().is_empty());
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::Claude);
    }

    #[test]
    fn the_plan_without_a_claude_code_fails_with_its_reason() {
        let (text, api, claude) = routed(ClaudeRoute::Plan);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.provider, Some(Provider::ClaudePlan));
        assert!(
            failure.detail.contains("no Claude Code was found"),
            "{failure:?}"
        );
        assert!(api.requests().is_empty() && claude.calls().is_empty());
    }

    #[test]
    fn the_plan_is_checked_once_before_its_first_run() {
        let (text, api, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(&program, Answers::signed_in());
        text.route.set_program(Some(program.clone()));
        assert!(text.route.plan_counts_as_key());
        for _ in 0..2 {
            let written = text
                .generate_until(&plan_key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(written.provider, Provider::ClaudePlan);
        }
        assert_eq!(claude.calls(), ["version", "auth", "run", "write", "write"]);
        assert!(api.requests().is_empty());
    }

    #[test]
    fn a_failed_check_stops_the_plan_counting_as_a_key() {
        let (text, _, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(
            &program,
            Answers::with_sign_in(bardo_domain::ClaudeSignIn::None),
        );
        text.route.set_program(Some(program));
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(failure.detail.contains("not signed in"), "{failure:?}");
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(!claude.calls().contains(&"write"));
        assert!(!text.route.plan_counts_as_key());
    }

    #[test]
    fn a_check_whose_run_did_not_answer_is_made_again_and_a_limit_reads_as_one() {
        use bardo_domain::ClaudeCodeFailureKind;
        let (text, _, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(
            &program,
            Answers {
                run: Err(ClaudeCodeFailureKind::Unreachable),
                ..Answers::signed_in()
            },
        );
        text.route.set_program(Some(program.clone()));
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
        assert!(text.route.plan_counts_as_key(), "it may answer next time");

        claude.answer(
            &program,
            Answers {
                run: Err(ClaudeCodeFailureKind::LimitReached),
                ..Answers::signed_in()
            },
        );
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
        assert_eq!(
            claude.calls().iter().filter(|call| **call == "run").count(),
            2,
            "checked again after the run that did not answer"
        );
    }

    #[test]
    fn requests_racing_to_the_first_run_make_one_check() {
        let (text, _, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(&program, Answers::signed_in());
        text.route.set_program(Some(program));
        let text = Arc::new(text);
        let runs: Vec<_> = (0..4)
            .map(|_| {
                let text = Arc::clone(&text);
                std::thread::spawn(move || {
                    text.generate_until(&plan_key(), &request(), &Stop::never())
                        .unwrap()
                })
            })
            .collect();
        for run in runs {
            run.join().unwrap();
        }
        let calls = claude.calls();
        assert_eq!(calls.iter().filter(|call| **call == "run").count(), 1);
        assert_eq!(calls.iter().filter(|call| **call == "write").count(), 4);
    }

    #[test]
    fn a_stopped_request_waiting_for_a_check_runs_none() {
        let (text, _, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(&program, Answers::signed_in());
        text.route.set_program(Some(program));
        let held = text.route.one_check();
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::when(|| true))
            .unwrap_err();
        drop(held);
        assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
        assert!(claude.calls().is_empty());
    }

    // ---- #549: limits and the route switch ----

    const RESET: u64 = 1_797_785_400;

    fn plan_limit() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "Claude plan: you hit your limit",
        )
        .by(Provider::ClaudePlan)
        .limited(LimitReason::PlanLimit {
            resets_at: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(RESET)),
        })
    }

    fn credits_used_up() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "Your credit balance is too low",
        )
        .limited(LimitReason::CreditsUsedUp)
    }

    fn rate_limited() -> ProviderFailure {
        ProviderFailure::new(ProviderFailureKind::LimitReached, "Too many requests")
            .limited(LimitReason::RateLimit)
    }

    /// A routed generator with a checked plan, a budget check that says
    /// `may_pay`, and the switches as given.
    fn switching(
        first: ClaudeRoute,
        switches: ClaudeRouteSwitches,
        may_pay: Result<(), &'static str>,
    ) -> (RoutedText, Arc<FakeTextGenerator>, Arc<FakeClaudeCode>) {
        let (text, api, claude) = routed(first);
        let program = PathBuf::from("claude.exe");
        claude.answer(&program, Answers::signed_in());
        text.route.set_program(Some(program.clone()));
        text.route.record(
            program,
            crate::claude_plan::check_now(&*claude, Path::new("claude.exe")).outcome,
        );
        claude.asked.lock().unwrap().clear();
        text.route.set_switches(switches);
        text.route
            .set_key_may_pay(Arc::new(move |_, _, _| may_pay.map_err(str::to_owned)));
        (text, api, claude)
    }

    const TO_KEY: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: false,
        to_key: true,
    };
    const TO_PLAN: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: true,
        to_key: false,
    };
    const BOTH: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: true,
        to_key: true,
    };
    const NEITHER: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: false,
        to_key: false,
    };

    fn writes(claude: &FakeClaudeCode) -> usize {
        claude.calls().iter().filter(|c| **c == "write").count()
    }

    #[test]
    fn with_neither_switch_a_refused_request_goes_nowhere_else() {
        // The plan first, at its limit: the key is never used.
        let (text, api, claude) = switching(ClaudeRoute::Plan, NEITHER, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, plan_limit().limit);
        assert!(api.requests().is_empty(), "no money without a yes");
        assert_eq!(writes(&claude), 1);

        // The key first, out of credits: the plan is never used.
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, NEITHER, Ok(()));
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, Some(LimitReason::CreditsUsedUp));
        assert_eq!(api.requests().len(), 1);
        assert_eq!(writes(&claude), 0);
    }

    #[test]
    fn each_switch_works_one_way_only() {
        // Only "to the plan" is on: a plan limit still stops the job.
        let (text, api, claude) = switching(ClaudeRoute::Plan, TO_PLAN, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let _job = for_job(JobRoutes::default(), true);
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());

        // Only "to the key" is on: used-up credits still stop the job.
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, TO_KEY, Ok(()));
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(api.requests().len(), 1);
        assert_eq!(writes(&claude), 0);
    }

    #[test]
    fn a_plan_limit_moves_the_request_and_the_rest_of_the_job_to_the_key() {
        let (text, api, claude) = switching(ClaudeRoute::Plan, TO_KEY, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        {
            let _job = for_job(JobRoutes::default(), true);
            let written = text
                .generate_until(&key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(written.provider, Provider::Claude);
            assert_eq!(writes(&claude), 1, "the plan refused it once");
            assert_eq!(api.requests().len(), 1, "sent once, on the key");
            assert_eq!(text.route.now(), ClaudeRoute::ApiKey);
            // The rest of the job stays on the key: the plan is not
            // asked again.
            text.generate_until(&key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(writes(&claude), 1);
            assert_eq!(api.requests().len(), 2);
        }
        // The next job starts on the first route again.
        let _next = for_job(JobRoutes::default(), true);
        assert_eq!(text.route.now(), ClaudeRoute::Plan);
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::ClaudePlan);
        assert_eq!(api.requests().len(), 2);
    }

    #[test]
    fn a_plan_out_of_included_usage_moves_to_the_key_too() {
        let (text, api, claude) = switching(ClaudeRoute::Plan, TO_KEY, Ok(()));
        claude.write_failures.lock().unwrap().push(Some(
            ProviderFailure::new(
                ProviderFailureKind::LimitReached,
                "Claude plan: out of usage",
            )
            .limited(LimitReason::UsageCreditsRequired),
        ));
        let _job = for_job(JobRoutes::default(), true);
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::Claude);
        assert_eq!(api.requests().len(), 1);
    }

    #[test]
    fn the_key_never_pays_past_the_budget_check_or_without_one() {
        // The budget check refuses: nothing is sent to the API, and the
        // failure is still the plan's limit, saying why it stayed.
        let (text, api, claude) =
            switching(ClaudeRoute::Plan, TO_KEY, Err("it would reach the budget"));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());
        assert_eq!(failure.limit, plan_limit().limit);
        assert!(
            failure.detail.contains("not moved to the API key")
                && failure.detail.contains("it would reach the budget"),
            "{}",
            failure.detail
        );
        assert_eq!(text.route.now(), ClaudeRoute::Plan, "the job did not move");

        // No check to ask (it was never handed over): nothing moves.
        let (text, api, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(&program, Answers::signed_in());
        text.route.set_program(Some(program));
        text.route.set_switches(TO_KEY);
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());

        // The plan standing in for a key is no key to move to.
        let (text, api, claude) = switching(ClaudeRoute::Plan, TO_KEY, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let failure = text
            .generate_until(&plan_key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());
        assert!(failure.detail.contains("no Claude key is saved"));
    }

    #[test]
    fn used_up_api_credits_move_the_request_and_the_rest_of_the_job_to_the_plan() {
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, TO_PLAN, Ok(()));
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        {
            let _job = for_job(JobRoutes::default(), true);
            let written = text
                .generate_until(&key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(written.provider, Provider::ClaudePlan);
            assert_eq!(api.requests().len(), 1, "the API refused it once");
            assert_eq!(writes(&claude), 1, "written once, on the plan");
            text.generate_until(&key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(api.requests().len(), 1, "the rest of the job is the plan's");
            assert_eq!(writes(&claude), 2);
        }
        let _next = for_job(JobRoutes::default(), true);
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::Claude, "credits may be back");
    }

    #[test]
    fn an_api_rate_limit_never_switches() {
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, BOTH, Ok(()));
        api.failures.lock().unwrap().push(Some(rate_limited()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, Some(LimitReason::RateLimit));
        assert_eq!(writes(&claude), 0);
        assert_eq!(text.route.now(), ClaudeRoute::ApiKey);
    }

    #[test]
    fn the_plan_takes_over_only_once_its_check_passed() {
        let (text, api, claude) = routed(ClaudeRoute::ApiKey);
        let program = PathBuf::from("claude.exe");
        claude.answer(
            &program,
            Answers::with_sign_in(bardo_domain::ClaudeSignIn::None),
        );
        text.route.set_program(Some(program));
        text.route.set_switches(TO_PLAN);
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, Some(LimitReason::CreditsUsedUp));
        assert!(
            failure.detail.contains("not moved to the Claude plan")
                && failure.detail.contains("not signed in"),
            "{}",
            failure.detail
        );
        assert_eq!(writes(&claude), 0);
        assert_eq!(text.route.now(), ClaudeRoute::ApiKey);
    }

    #[test]
    fn a_request_that_was_taken_is_never_sent_on_the_other_route() {
        // A lost answer: the plan may have counted it.
        let (text, api, claude) = switching(ClaudeRoute::Plan, BOTH, Ok(()));
        claude.write_failures.lock().unwrap().push(Some(
            ProviderFailure::new(ProviderFailureKind::AnswerLost, "Claude plan: it died")
                .limited(LimitReason::PlanLimit { resets_at: None }),
        ));
        let _job = for_job(JobRoutes::default(), true);
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());

        // A limit reached after part of the answer was written and
        // counted: not sent again either.
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit().billed(
                "claude-opus-5-6",
                bardo_domain::Metered {
                    input_tokens: 10,
                    output_tokens: 5,
                    ..Default::default()
                },
            )));
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert!(api.requests().is_empty());

        // The same on the key: a lost answer stays lost.
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, BOTH, Ok(()));
        api.failures.lock().unwrap().push(Some(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "timed out",
        )));
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(writes(&claude), 0);
    }

    #[test]
    fn a_job_switches_once_and_never_back() {
        // Both on, the plan first and at its limit, and then the key is
        // out of credits too: the request went once on each route and
        // stops there.
        let (text, api, claude) = switching(ClaudeRoute::Plan, BOTH, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, Some(LimitReason::CreditsUsedUp));
        assert_eq!(writes(&claude), 1);
        assert_eq!(api.requests().len(), 1);
        // Asked again in the same job, it goes to the key only.
        api.failures.lock().unwrap().push(Some(credits_used_up()));
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(writes(&claude), 1);
        assert_eq!(api.requests().len(), 2);
    }

    #[test]
    fn a_job_asked_onto_a_route_runs_there_whatever_comes_first() {
        // "Use the API key for this job" after a plan limit.
        let (text, _api, claude) = switching(ClaudeRoute::Plan, NEITHER, Ok(()));
        {
            let _job = for_job(
                JobRoutes::default().with(TextProvider::Claude, ClaudeRoute::ApiKey),
                true,
            );
            let written = text
                .generate_until(&key(), &request(), &Stop::never())
                .unwrap();
            assert_eq!(written.provider, Provider::Claude);
            assert_eq!(writes(&claude), 0);
        }
        // "Use the Claude plan for this job" after used-up credits; a
        // limit there does not send it back to the key, even with both
        // switches on.
        let (text, api, claude) = switching(ClaudeRoute::ApiKey, BOTH, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let _job = for_job(
            JobRoutes::default().with(TextProvider::Claude, ClaudeRoute::Plan),
            true,
        );
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, plan_limit().limit);
        assert!(api.requests().is_empty());
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::ClaudePlan);
    }

    #[test]
    fn the_jobs_failure_says_which_claude_limit_stopped_it() {
        use bardo_domain::JobFailureKind;
        let (text, _, claude) = switching(ClaudeRoute::Plan, NEITHER, Ok(()));
        claude
            .write_failures
            .lock()
            .unwrap()
            .push(Some(plan_limit()));
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        let as_job =
            |detail: String| job_failure(JobFailure::new(JobFailureKind::LimitReached, detail));
        let failed = as_job(format!("Claude: {}", failure.detail));
        assert_eq!(failed.kind, JobFailureKind::PlanLimit);
        assert_eq!(
            failed.resets_at(),
            Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(RESET))
        );
        // Another provider's limit in the same job stays what it is.
        let other = as_job("Gemini: quota exceeded".to_owned());
        assert_eq!(other.kind, JobFailureKind::LimitReached);
        // And so does any other kind of failure.
        let unexpected = job_failure(JobFailure::unexpected(failure.detail.clone()));
        assert_eq!(unexpected.kind, JobFailureKind::Unexpected);
        // A request that then succeeds clears it.
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        let later = as_job(format!("Claude: {}", failure.detail));
        assert_eq!(later.kind, JobFailureKind::LimitReached);
    }

    #[test]
    fn a_check_the_limit_refused_fails_as_the_plans_limit_until_it_resets() {
        use bardo_domain::ClaudeCodeFailureKind;
        let (text, api, claude) = routed(ClaudeRoute::Plan);
        let program = PathBuf::from("claude.exe");
        claude.answer(
            &program,
            Answers {
                run: Err(ClaudeCodeFailureKind::LimitReached),
                ..Answers::signed_in()
            },
        );
        text.route.set_program(Some(program.clone()));
        let ahead = SystemTime::now() + std::time::Duration::from_secs(3_600);
        let refused = |resets_at| bardo_domain::PlanLimit {
            status: PlanLimitStatus::Refused,
            used_percent: Some(100),
            resets_at,
            usage_credits_required: false,
            usage_credits_on: None,
        };
        *claude.limit.lock().unwrap() = Some(refused(Some(ahead)));
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
        assert_eq!(
            failure.limit,
            Some(LimitReason::PlanLimit {
                resets_at: Some(ahead)
            })
        );
        assert!(failure.refused_unbilled());
        assert!(
            text.route.plan_counts_as_key(),
            "a limit is not a missing key"
        );
        // While the limit holds, the plan is not asked again.
        text.generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        let runs = |claude: &FakeClaudeCode| claude.calls().iter().filter(|c| **c == "run").count();
        assert_eq!(runs(&claude), 1);
        // Once it has reset, it is; and the plan writes again.
        *claude.limit.lock().unwrap() = Some(refused(Some(
            SystemTime::now() - std::time::Duration::from_secs(1),
        )));
        claude.answer(&program, Answers::signed_in());
        let written = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::ClaudePlan);
        assert_eq!(runs(&claude), 2);
        assert!(api.requests().is_empty());
    }

    #[test]
    fn research_stays_on_the_key() {
        let api = Arc::new(FakeResearcher::default());
        let research = key_only(&api, &key());
        let request = ResearchRequest {
            instructions: String::new(),
            prompt: "Find it.".into(),
            images: Vec::new(),
            limits: ResearchLimits::PRODUCT,
        };
        let failure = research
            .research_until(&plan_key(), &request, &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(api.requests().is_empty());
    }

    #[test]
    fn a_research_that_hits_a_limit_offers_no_other_route() {
        use bardo_domain::JobFailureKind;
        // A text request of the job ran out of API credits first, with the
        // same words the research's failure will carry.
        let (text, api_text, _) = switching(ClaudeRoute::ApiKey, NEITHER, Ok(()));
        let _job = for_job(JobRoutes::default(), true);
        api_text
            .failures
            .lock()
            .unwrap()
            .push(Some(credits_used_up()));
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.limit, Some(LimitReason::CreditsUsedUp));
        // Then the research runs out too: it stays on the key whatever the
        // route, so the job must not offer the plan for it.
        let api = Arc::new(FakeResearcher::default());
        *api.failure.lock().unwrap() = Some(credits_used_up());
        let research = key_only(&api, &key());
        let request = ResearchRequest {
            instructions: String::new(),
            prompt: "Find it.".into(),
            images: Vec::new(),
            limits: ResearchLimits::PRODUCT,
        };
        let failure = research
            .research_until(&key(), &request, &Stop::never())
            .unwrap_err();
        let failed = job_failure(JobFailure::new(
            JobFailureKind::LimitReached,
            format!("Claude: {}", failure.detail),
        ));
        assert_eq!(failed.kind, JobFailureKind::LimitReached);
        assert_eq!(failed.kind.other_route(), None);
    }

    fn key_only(api: &Arc<FakeResearcher>, claude_key: &ApiKey) -> KeyOnlyResearch {
        let keys = Arc::new(bardo_storage::MemorySecretStore::default());
        let owner = bardo_domain::ProfileId::new();
        bardo_domain::SecretStore::set(&*keys, owner, Provider::Claude, claude_key).unwrap();
        KeyOnlyResearch {
            api: Arc::clone(api) as _,
            route: ClaudeRouteHandle::default(),
            others: crate::text_choice::OtherProviders::default(),
            keys,
            owner,
        }
    }

    fn openai_key() -> ApiKey {
        ApiKey::parse(Provider::OpenAi, "sk-proj-test-key-0001").unwrap()
    }

    /// The generator with OpenAI's two writers and a saved OpenAI key.
    fn with_openai() -> (
        RoutedText,
        Arc<FakeTextGenerator>,
        [Arc<FakeTextGenerator>; 2],
    ) {
        use TextProvider;
        let (mut text, api, _) = routed(ClaudeRoute::ApiKey);
        let writers = bardo_ai::openai::MAIN_MODELS
            .map(|model| Arc::new(FakeTextGenerator::answering_as(Provider::OpenAi, model)));
        text.others.writers = writers
            .iter()
            .zip(bardo_ai::openai::MAIN_MODELS)
            .map(|(writer, model)| crate::text_choice::TextWriter {
                provider: TextProvider::OpenAi,
                main_model: model,
                generator: Arc::clone(writer) as _,
            })
            .collect();
        bardo_domain::SecretStore::set(&*text.keys, text.owner, Provider::OpenAi, &openai_key())
            .unwrap();
        text.route.choice.set(crate::text_choice::AiChoice {
            text: TextProvider::OpenAi,
            ..Default::default()
        });
        (text, api, writers)
    }

    fn openai_stand_in() -> ApiKey {
        crate::text_choice::stand_in(TextProvider::OpenAi).unwrap()
    }

    #[test]
    fn the_chosen_provider_writes_with_its_own_key_and_model() {
        let (text, api, [sol, astra]) = with_openai();
        let written = text
            .generate_until(&openai_stand_in(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.provider, Provider::OpenAi);
        assert_eq!(written.model, "gpt-6.2-sol");
        assert_eq!(
            *sol.keys.lock().unwrap(),
            ["sk-proj-test-key-0001"],
            "the real key goes, never the stand-in"
        );
        assert!(astra.requests().is_empty());
        assert!(api.requests().is_empty(), "nothing goes to Claude");
        // The main model the user picked writes from the next request on.
        text.route.choice.set(crate::text_choice::AiChoice {
            text: TextProvider::OpenAi,
            text_model: "gpt-6.3-astra".into(),
            ..Default::default()
        });
        let written = text
            .generate_until(&openai_stand_in(), &request(), &Stop::never())
            .unwrap();
        assert_eq!(written.model, "gpt-6.3-astra");
        assert_eq!(astra.requests().len(), 1);
    }

    #[test]
    fn a_failing_provider_fails_with_its_reason_and_nothing_goes_elsewhere() {
        let (text, api, [sol, _]) = with_openai();
        *sol.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "insufficient_quota: you exceeded your current quota",
        ));
        let failure = text
            .generate_until(&openai_stand_in(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
        assert_eq!(failure.provider, Some(Provider::OpenAi));
        assert!(failure.detail.contains("insufficient_quota"));
        assert_eq!(
            crate::text_choice::failed_detail(&failure),
            "OpenAI: insufficient_quota: you exceeded your current quota"
        );
        assert!(api.requests().is_empty(), "Claude never takes over");
    }

    #[test]
    fn a_key_read_before_the_choice_changed_is_sent_nowhere() {
        // A Claude key read while Claude wrote, sent after OpenAI was
        // picked: neither provider gets it.
        let (text, api, [sol, astra]) = with_openai();
        let failure = text
            .generate_until(&key(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(sol.requests().is_empty() && astra.requests().is_empty());
        assert!(api.requests().is_empty());
        // OpenAI's stand-in, sent after Claude was picked again.
        text.route
            .choice
            .set(crate::text_choice::AiChoice::default());
        let failure = text
            .generate_until(&openai_stand_in(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(api.requests().is_empty());
        assert!(sol.requests().is_empty());
    }

    #[test]
    fn a_provider_whose_key_went_fails_as_a_missing_key() {
        let (text, api, [sol, _]) = with_openai();
        bardo_domain::SecretStore::delete(&*text.keys, text.owner, Provider::OpenAi).unwrap();
        let failure = text
            .generate_until(&openai_stand_in(), &request(), &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Rejected);
        assert_eq!(failure.provider, Some(Provider::OpenAi));
        assert!(sol.requests().is_empty() && api.requests().is_empty());
    }

    #[test]
    fn research_goes_to_the_chosen_provider_with_its_own_key_only() {
        let claude = Arc::new(FakeResearcher::default());
        let openai = Arc::new(FakeResearcher::default());
        let mut research = key_only(&claude, &key());
        research.others.researchers = vec![crate::text_choice::TextResearcher {
            provider: bardo_domain::ResearchProvider::OpenAi,
            main_model: bardo_ai::openai::MODEL,
            researcher: Arc::clone(&openai) as _,
        }];
        bardo_domain::SecretStore::set(
            &*research.keys,
            research.owner,
            Provider::OpenAi,
            &openai_key(),
        )
        .unwrap();
        let request = ResearchRequest {
            instructions: String::new(),
            prompt: "Find it.".into(),
            images: Vec::new(),
            limits: ResearchLimits::PRODUCT,
        };
        // Claude by default, with the Claude key.
        research
            .research_until(&key(), &request, &Stop::never())
            .unwrap();
        assert_eq!(claude.requests().len(), 1);
        research.route.choice.set(crate::text_choice::AiChoice {
            research: bardo_domain::ResearchProvider::OpenAi,
            ..Default::default()
        });
        // A Claude key read before the change goes nowhere.
        let failure = research
            .research_until(&key(), &request, &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(openai.requests().is_empty());
        assert_eq!(claude.requests().len(), 1);
        // OpenAI's own key researches there, and the text choice is left
        // as it was.
        research
            .research_until(&openai_key(), &request, &Stop::never())
            .unwrap();
        assert_eq!(openai.requests().len(), 1);
        assert_eq!(claude.requests().len(), 1);
        assert_eq!(research.route.choice.text(), TextProvider::Claude);
        // A text stand-in is never a research key.
        let failure = research
            .research_until(&openai_stand_in(), &request, &Stop::never())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert_eq!(openai.requests().len(), 1);
    }
}
