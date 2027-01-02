//! The Google route (#578, ADR-0061): which way Google's text goes, the
//! Gemini API with the saved key (the default) or the user's own Google AI
//! plan through their Antigravity command line (#577).
//!
//! It works as the Claude route does (ADR-0060 §4, `claude_route.rs`) and
//! shares its job scope: a job's route is the way of the provider that
//! writes it (key or plan), asked for on a failed job or reached by a
//! switch, and the next job starts on the first route again. Here:
//!
//! - The plan writes only with the terms ticked and once a check of the
//!   program in use passed in this session (one not checked yet is
//!   checked before its first run, as the Claude plan's is).
//! - A switch moves only a request refused before anything was written,
//!   by the limit its direction is for: the Gemini key's used-up credit to
//!   the plan, a plan limit (or a request the plan cannot take: pictures,
//!   a model it does not list) to the key, which passes the estimate and
//!   the budget check first.
//! - The route is about Google's text only: pictures, speech,
//!   transcription, music and research by Google stay on the Gemini key
//!   whatever it says.
//! - No consent to work on its own is asked: Google's terms set no such
//!   condition (spec, *The Google AI plan*).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use bardo_domain::{
    Antigravity, AntigravityFailureKind, ApiKey, ClaudeRoute, ClaudeRouteSwitches, GeneratedText,
    LimitReason, Provider, ProviderFailure, ProviderFailureKind, Stop, TextProvider, TextRequest,
};

use crate::claude_route::{RoutedText, StopReason, StoppedBy, note_stopped_by, settle, settled};
use crate::google_plan::{GooglePlanChecked, GooglePlanOutcome};

/// The Google route as it stands, shared by the app, the key ring, the
/// cost book and the text generator the jobs use.
#[derive(Clone, Default)]
pub(crate) struct GoogleRouteHandle {
    now: Arc<RwLock<GoogleNow>>,
    /// One check before a plan run at a time.
    checking: Arc<Mutex<()>>,
}

#[derive(Default)]
struct GoogleNow {
    /// Which way comes first: the Gemini key until the user picks the plan.
    first: ClaudeRoute,
    /// When the other route takes over a refused request.
    switches: ClaudeRouteSwitches,
    /// The Antigravity command line in use: the one the user chose, else
    /// the first found.
    program: Option<PathBuf>,
    /// Whether the user ticked that they read what Google's terms say.
    terms: bool,
    /// What the last check of each file found in this session, from the
    /// card or before a job's run.
    checked: HashMap<PathBuf, GooglePlanChecked>,
}

impl GoogleRouteHandle {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, GoogleNow> {
        self.now.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, GoogleNow> {
        self.now.write().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn first(&self) -> ClaudeRoute {
        self.read().first
    }

    pub(crate) fn set_first(&self, first: ClaudeRoute) {
        self.write().first = first;
    }

    /// The route this thread's Google text takes now: its job's, once that
    /// is settled, else the first.
    pub(crate) fn now(&self) -> ClaudeRoute {
        settled(TextProvider::Google).unwrap_or_else(|| self.first())
    }

    pub(crate) fn switches(&self) -> ClaudeRouteSwitches {
        self.read().switches
    }

    /// Whether a request the plan refuses moves to the Gemini key by the
    /// user's switch: not in a job already settled on a route.
    pub(crate) fn moves_to_key(&self) -> bool {
        settled(TextProvider::Google).is_none() && self.switches().to_key
    }

    pub(crate) fn set_switches(&self, switches: ClaudeRouteSwitches) {
        self.write().switches = switches;
    }

    pub(crate) fn program(&self) -> Option<PathBuf> {
        self.read().program.clone()
    }

    pub(crate) fn set_program(&self, program: Option<PathBuf>) {
        self.write().program = program;
    }

    pub(crate) fn terms(&self) -> bool {
        self.read().terms
    }

    pub(crate) fn set_terms(&self, ticked: bool) {
        self.write().terms = ticked;
    }

    /// What the last check of `program` found in this session.
    pub(crate) fn last(&self, program: &Path) -> Option<GooglePlanChecked> {
        self.read().checked.get(program).cloned()
    }

    pub(crate) fn record(&self, checked: GooglePlanChecked) {
        self.write()
            .checked
            .insert(checked.program.clone(), checked);
    }

    /// Whether the plan comes first and may write: the terms are ticked, a
    /// program is in use and no check of it failed for good in this
    /// session. Then it counts as a saved Gemini key for Google's text
    /// wherever a feature asks for one, as the Claude plan does for
    /// Claude's (one not checked yet is checked before its first run).
    pub(crate) fn plan_may_write(&self) -> bool {
        self.first() == ClaudeRoute::Plan && self.plan_ready()
    }

    /// Whether the plan could write when asked: the terms are ticked, a
    /// program is in use and no check of it failed for good in this
    /// session.
    pub(crate) fn plan_ready(&self) -> bool {
        let now = self.read();
        now.terms
            && now.program.as_ref().is_some_and(|program| {
                now.checked.get(program).is_none_or(|checked| {
                    may_check_again(&checked.outcome) || checked.outcome.passed()
                })
            })
    }

    /// What the last check of `program` in this session found, checked
    /// now when there was none, or when the last one says nothing lasting
    /// (a run that did not answer, a limit with no reset ahead). `None`
    /// when `stop` was asked while another check ran: nothing was run.
    pub(crate) fn checked(
        &self,
        agy: &dyn Antigravity,
        program: &Path,
        stop: &Stop,
    ) -> Option<GooglePlanChecked> {
        let settled = |checked: Option<GooglePlanChecked>| {
            checked.filter(|checked| {
                !may_check_again(&checked.outcome)
                    || (is_limit(&checked.outcome) && limit_holds(checked, bardo_domain::now()))
            })
        };
        if let Some(checked) = settled(self.last(program)) {
            return Some(checked);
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
        if let Some(checked) = settled(self.last(program)) {
            return Some(checked);
        }
        let checked = crate::google_plan::check_until(agy, program, self.terms(), stop);
        if stop.asked() {
            // Given up for the job's stop: what it found says nothing.
            return None;
        }
        if let Some(detail) = &checked.detail {
            tracing::warn!(
                outcome = ?checked.outcome,
                "Google AI plan check before a run of {}: {}",
                program.display(),
                detail.chars().take(200).collect::<String>()
            );
        }
        self.record(checked.clone());
        Some(checked)
    }

    /// Marks the plan as not to be trusted until it is checked again: a
    /// run showed a tool that was not denied (#578).
    fn distrust(&self, program: &Path) {
        let mut now = self.write();
        if let Some(checked) = now.checked.get_mut(program) {
            checked.outcome = GooglePlanOutcome::Failed {
                version: checked.outcome.version(),
                kind: AntigravityFailureKind::ToolsNotDenied,
            };
        }
    }

    /// Keeps the quota the program gave after a refusal on the last check
    /// of `program`, so the card shows it.
    fn keep_quota(&self, program: &Path, quota: bardo_domain::AntigravityQuota) {
        if let Some(checked) = self.write().checked.get_mut(program) {
            checked.quota = Some(quota);
        }
    }
}

/// A check whose outcome says nothing lasting: its run did not answer, or
/// the plan's quota refused it (which a reset lifts).
fn may_check_again(outcome: &GooglePlanOutcome) -> bool {
    matches!(
        outcome,
        GooglePlanOutcome::Failed {
            kind: AntigravityFailureKind::Unreachable
                | AntigravityFailureKind::Failed
                | AntigravityFailureKind::LimitReached,
            ..
        }
    )
}

fn is_limit(outcome: &GooglePlanOutcome) -> bool {
    matches!(
        outcome,
        GooglePlanOutcome::Failed {
            kind: AntigravityFailureKind::LimitReached,
            ..
        }
    )
}

/// The earliest time a used-up quota bucket fills again, when the program
/// said.
fn quota_reset(quota: Option<&bardo_domain::AntigravityQuota>) -> Option<SystemTime> {
    quota?
        .buckets
        .iter()
        .filter(|bucket| bucket.remaining_percent == Some(0))
        .filter_map(|bucket| bucket.resets_at)
        .min()
}

/// Whether a limit a check found still holds at `now`: only while the
/// reset the program gave is ahead.
fn limit_holds(checked: &GooglePlanChecked, now: SystemTime) -> bool {
    quota_reset(checked.quota.as_ref()).is_some_and(|at| at > now)
}

fn plan_failure(kind: ProviderFailureKind, detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(kind, detail).by(Provider::GooglePlan)
}

/// Why the plan cannot write, for the job's failure (English, for the log
/// and the jobs panel).
fn unavailable(outcome: &GooglePlanOutcome) -> String {
    let why = match outcome {
        GooglePlanOutcome::Passed { .. } => "it passed",
        GooglePlanOutcome::TooOld { .. } => {
            "the Antigravity command line is older than Bardo needs (agy update)"
        }
        GooglePlanOutcome::NotSignedIn { .. } => {
            "the Antigravity command line is not signed in: open a terminal, run agy and sign in there"
        }
        GooglePlanOutcome::NotThePlan { .. } => {
            "the Antigravity command line's settings send its requests to a key or a cloud project"
        }
        GooglePlanOutcome::NoModel { .. } => "the plan lists none of Bardo's Gemini models",
        GooglePlanOutcome::WaitsForTerms { .. } => "the terms on the plan's card are not ticked",
        GooglePlanOutcome::InitLate { .. } => {
            "the Antigravity command line shows its tools only after a message, so no request is written to it"
        }
        GooglePlanOutcome::Failed { kind, .. } => match kind {
            AntigravityFailureKind::Missing => "the Antigravity command line file is not there",
            AntigravityFailureKind::NotAntigravity => {
                "the chosen file is not the Antigravity command line"
            }
            AntigravityFailureKind::NotSignedIn => {
                "the Antigravity command line is not signed in: open a terminal, run agy and sign in there"
            }
            AntigravityFailureKind::ToolsNotDenied => "a run of it did not show every tool denied",
            AntigravityFailureKind::LimitReached => "the plan's quota is used up",
            AntigravityFailureKind::ModelMissing => "the plan lacks the model",
            AntigravityFailureKind::Unreachable | AntigravityFailureKind::Failed => {
                "the check's run did not answer"
            }
        },
    };
    format!("Google AI plan unavailable: {why}; see Settings › Keys and plans")
}

impl RoutedText {
    /// Writes Google's `request` by the Google route: on the route this
    /// job is settled on, else the first; then, when the user's switch for
    /// that direction is on, the other route for a request refused before
    /// anything was written.
    pub(crate) fn write_google(
        &self,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let route = self.route.google.now();
        let mut failure = match self.write_google_on(route, request, stop) {
            Ok(written) => {
                note_stopped_by(None);
                return Ok(written);
            }
            Err(failure) => failure,
        };
        if let Some(other) = self.google_switch_from(route, &failure) {
            let to = match other {
                ClaudeRoute::ApiKey => Provider::Gemini,
                ClaudeRoute::Plan => Provider::GooglePlan,
            };
            let may = self
                .google_may_move_to(other, request, stop)
                .and_then(|()| crate::costs::in_flight_moved_to(to));
            match may {
                Ok(()) => {
                    tracing::info!(
                        from = route.google_code(),
                        to = other.google_code(),
                        "the Google route switches for the rest of this job: {}",
                        failure.detail.chars().take(200).collect::<String>()
                    );
                    settle(TextProvider::Google, other);
                    failure = match self.write_google_on(other, request, stop) {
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
                            ClaudeRoute::ApiKey => "Gemini key",
                            ClaudeRoute::Plan => "Google AI plan",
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
                    reason: StopReason::Google(reason),
                    detail: failure.detail.clone(),
                }),
        );
        Err(failure)
    }

    /// The Gemini model Google writes `request` with: the user's main
    /// model, or the quick one.
    fn google_model(&self, request: &TextRequest) -> &'static str {
        let choice = self.route.choice.now();
        crate::text_choice::model_id(TextProvider::Google, &choice.text_model, request.model)
    }

    fn write_google_on(
        &self,
        route: ClaudeRoute,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        match route {
            ClaudeRoute::ApiKey => self.write_google_on_key(request, stop),
            ClaudeRoute::Plan => self.write_on_google_plan(request, stop),
        }
    }

    fn write_google_on_key(
        &self,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let real = self
            .gemini_key()
            .map_err(|failure| failure.by(Provider::Gemini))?;
        let main = self.route.choice.now().main_model();
        let Some(writer) = self.others.writer(TextProvider::Google, main) else {
            return Err(crate::claude_route::not_sent(format!(
                "{main} is not a model Bardo writes with"
            ))
            .by(Provider::Gemini));
        };
        writer
            .generate_until(&real, request, stop)
            .map_err(|failure| {
                if failure.provider.is_none() {
                    failure.by(Provider::Gemini)
                } else {
                    failure
                }
            })
    }

    /// The Gemini key as saved (the job's project's own, else the app's).
    fn gemini_key(&self) -> Result<ApiKey, ProviderFailure> {
        crate::text_choice::key_as_saved(&*self.keys, self.owner, Provider::Gemini)
            .map_err(|error| {
                ProviderFailure::new(
                    ProviderFailureKind::Unreachable,
                    format!("could not read the gemini key: {error}"),
                )
            })?
            .ok_or_else(|| {
                ProviderFailure::new(ProviderFailureKind::Rejected, "no gemini key is saved")
            })
    }

    /// The program the plan writes with, checked in this session first: a
    /// check that does not pass fails the request with its reason, having
    /// sent nothing; with it the slugs `agy models` listed.
    fn checked_antigravity(
        &self,
        stop: &Stop,
    ) -> Result<(PathBuf, bardo_domain::AntigravityModels), ProviderFailure> {
        let google = &self.route.google;
        let Some(program) = google.program() else {
            return Err(plan_failure(
                ProviderFailureKind::NotAllowed,
                "Google AI plan unavailable: no Antigravity command line was found; see Settings › Keys and plans",
            ));
        };
        if !google.terms() {
            return Err(plan_failure(
                ProviderFailureKind::NotAllowed,
                unavailable(&GooglePlanOutcome::WaitsForTerms {
                    version: bardo_domain::AntigravityVersion::MINIMUM,
                    models: Vec::new(),
                }),
            ));
        }
        let Some(checked) = google.checked(&*self.agy, &program, stop) else {
            return Err(plan_failure(
                ProviderFailureKind::Unreachable,
                "stopped before the Google AI plan was checked; nothing was sent",
            ));
        };
        match checked.outcome {
            GooglePlanOutcome::Passed { listed, .. } => Ok((program, listed)),
            ref outcome if is_limit(outcome) => Err(plan_failure(
                ProviderFailureKind::LimitReached,
                unavailable(outcome),
            )
            .limited(LimitReason::PlanLimit {
                resets_at: quota_reset(checked.quota.as_ref()),
            })),
            ref outcome if may_check_again(outcome) => Err(plan_failure(
                ProviderFailureKind::Unreachable,
                unavailable(outcome),
            )),
            ref outcome => Err(plan_failure(
                ProviderFailureKind::NotAllowed,
                unavailable(outcome),
            )),
        }
    }

    /// Writes `request` on the Google AI plan: through a checked program,
    /// with the slug for the model and effort the key route would send.
    fn write_on_google_plan(
        &self,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        if !request.images.is_empty() {
            // Text only, whatever the check would say: the request may go
            // to the key as after a plan limit.
            return Err(plan_failure(
                ProviderFailureKind::LimitReached,
                "the plan takes text only, and this request carries pictures; nothing was sent",
            )
            .limited(LimitReason::PlanCannotTake));
        }
        let (program, listed) = self.checked_antigravity(stop)?;
        let model = self.google_model(request);
        let (effort, _) = bardo_ai::gemini_text::effort_settings(request.effort, model);
        let Some(slug) = listed.slug_for(model, effort) else {
            // A model the plan does not list goes to the key under a plan
            // limit's rules: no other model takes over by itself.
            return Err(plan_failure(
                ProviderFailureKind::LimitReached,
                format!("the Google AI plan does not list {model}; nothing was sent"),
            )
            .limited(LimitReason::PlanCannotTake));
        };
        let written = self.agy.write(&program, slug, model, request, stop);
        let Err(mut failure) = written else {
            return written;
        };
        failure = failure.by(Provider::GooglePlan);
        if failure.detail.contains("a tool ran") || failure.detail.contains("tools were not denied")
        {
            self.route.google.distrust(&program);
        }
        if let Some(LimitReason::PlanLimit { resets_at: None }) = failure.limit {
            // The quota may say when it fills again; the card shows it.
            match self.agy.quota(&program) {
                Ok(quota) => {
                    let resets_at = quota_reset(Some(&quota));
                    self.route.google.keep_quota(&program, quota);
                    failure = failure.limited(LimitReason::PlanLimit { resets_at });
                }
                Err(error) => {
                    tracing::info!(
                        "Google AI plan quota not read after a refusal: {:?}",
                        error.kind
                    );
                }
            }
        }
        Err(failure)
    }

    /// The Google route that takes over a request `route` failed with
    /// `failure`, when the user's settings say so: only a request refused
    /// before any of it was done, only by the limit that direction is for,
    /// and only for a job not settled on a route yet. A rate limit never
    /// switches.
    fn google_switch_from(
        &self,
        route: ClaudeRoute,
        failure: &ProviderFailure,
    ) -> Option<ClaudeRoute> {
        if settled(TextProvider::Google).is_some() || !failure.refused_unbilled() {
            return None;
        }
        let switches = self.route.google.switches();
        let wanted = match (route, failure.limit?) {
            (ClaudeRoute::Plan, reason) if reason.is_plan() => switches.to_key,
            (ClaudeRoute::ApiKey, LimitReason::CreditsUsedUp) => switches.to_plan,
            _ => false,
        };
        wanted.then(|| route.other())
    }

    /// Whether `request` may move to `other` now, or why not: the key must
    /// be saved and pass the price estimate and budget check; the plan's
    /// terms must be ticked and its check pass.
    fn google_may_move_to(
        &self,
        other: ClaudeRoute,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<(), String> {
        match other {
            ClaudeRoute::ApiKey => {
                self.gemini_key().map_err(|failure| failure.detail)?;
                let model = self.google_model(request);
                self.route
                    .key_may_pay(Provider::Gemini, Some(model), request)
            }
            ClaudeRoute::Plan => self
                .checked_antigravity(stop)
                .map(|_| ())
                .map_err(|failure| failure.detail),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use bardo_domain::{
        JobFailure, JobFailureKind, SecretStore, TextEffort, TextFormat, TextGenerator, TextImage,
        TextModel,
    };

    use super::*;
    use crate::claude_route::JobRoutes;
    use crate::claude_route::{ClaudeRouteHandle, for_job, job_failure};
    use crate::google_plan::testing::{Answers, FakeAntigravity};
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

    fn gemini_key() -> ApiKey {
        ApiKey::parse(Provider::Gemini, "AIzaSyTestKey0000000000000000000000001").unwrap()
    }

    fn stand_in() -> ApiKey {
        crate::text_choice::stand_in(TextProvider::Google).unwrap()
    }

    fn plan_limit() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "Google AI plan: You have exhausted your quota on this model.",
        )
        .limited(LimitReason::PlanLimit { resets_at: None })
        .by(Provider::GooglePlan)
    }

    fn credits_used_up() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "Your prepayment credits are depleted.",
        )
        .limited(LimitReason::CreditsUsedUp)
    }

    const PROGRAM: &str = "/bin/agy";

    struct Route {
        text: RoutedText,
        neon: Arc<FakeTextGenerator>,
        agy: Arc<FakeAntigravity>,
    }

    /// Google writes text; its key is saved, the plan's terms are ticked
    /// and its program answers as signed in; the route starts on `first`.
    fn route(first: ClaudeRoute, switches: ClaudeRouteSwitches) -> Route {
        route_with(first, switches, Arc::new(|_, _, _| Ok(())))
    }

    fn route_with(
        first: ClaudeRoute,
        switches: ClaudeRouteSwitches,
        key_may_pay: crate::claude_route::KeyMayPay,
    ) -> Route {
        let secrets = Arc::new(bardo_storage::MemorySecretStore::default());
        let owner = bardo_domain::ProfileId::new();
        let writers = bardo_ai::gemini_text::MAIN_MODELS
            .map(|model| Arc::new(FakeTextGenerator::answering_as(Provider::Gemini, model)));
        let others = crate::text_choice::OtherProviders {
            writers: writers
                .iter()
                .zip(bardo_ai::gemini_text::MAIN_MODELS)
                .map(|(writer, model)| crate::text_choice::TextWriter {
                    provider: TextProvider::Google,
                    main_model: model,
                    generator: Arc::clone(writer) as _,
                })
                .collect(),
            ..Default::default()
        };
        SecretStore::set(&*secrets, owner, Provider::Gemini, &gemini_key()).unwrap();
        let agy = Arc::new(FakeAntigravity::default());
        agy.answer(Path::new(PROGRAM), Answers::signed_in());
        let route = ClaudeRouteHandle::default();
        route.choice.set(crate::text_choice::AiChoice {
            text: TextProvider::Google,
            ..Default::default()
        });
        route.google.set_first(first);
        route.google.set_switches(switches);
        route.google.set_program(Some(PathBuf::from(PROGRAM)));
        route.google.set_terms(true);
        route.set_key_may_pay(key_may_pay);
        let [neon, ..] = writers;
        let text = RoutedText {
            api: Arc::new(FakeTextGenerator::default()) as _,
            claude: Arc::new(crate::claude_plan::testing::FakeClaudeCode::default()) as _,
            agy: Arc::clone(&agy) as _,
            route,
            others,
            keys: secrets,
            owner,
        };
        Route { text, neon, agy }
    }

    const OFF: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: false,
        to_key: false,
    };
    const TO_KEY: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: false,
        to_key: true,
    };
    const TO_PLAN: ClaudeRouteSwitches = ClaudeRouteSwitches {
        to_plan: true,
        to_key: false,
    };

    fn write_request(
        route: &Route,
        request: &TextRequest,
    ) -> Result<GeneratedText, ProviderFailure> {
        route
            .text
            .generate_until(&stand_in(), request, &Stop::never())
    }

    fn write(route: &Route) -> Result<GeneratedText, ProviderFailure> {
        write_request(route, &request())
    }

    fn failed_as(failure: ProviderFailure) -> JobFailure {
        job_failure(JobFailure::new(failure.kind.into(), failure.detail))
    }

    #[test]
    fn the_key_stays_the_first_route_until_the_user_picks_the_plan() {
        let route = route(ClaudeRoute::ApiKey, OFF);
        let _job = for_job(JobRoutes::default(), true);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::Gemini);
        assert_eq!(route.neon.requests().len(), 1);
        assert!(route.agy.written().is_empty());
    }

    #[test]
    fn the_plan_is_checked_once_then_writes_with_the_slug_for_the_model_and_effort() {
        let route = route(ClaudeRoute::Plan, OFF);
        let _job = for_job(JobRoutes::default(), true);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::GooglePlan);
        // Everyday effort is medium: the plan lists low and high for Neon,
        // and the lower of two as near is taken.
        assert_eq!(
            route.agy.written(),
            [("gemini-4-neon-low".to_owned(), "gemini-4-neon".to_owned())]
        );
        let careful = TextRequest {
            effort: TextEffort::Careful,
            ..request()
        };
        write_request(&route, &careful).unwrap();
        assert_eq!(route.agy.written()[1].0, "gemini-4-neon-high");
        // The check ran once: its tiny run before the first request only.
        let runs = route
            .agy
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("run "))
            .count();
        assert_eq!(runs, 1);
        assert!(route.neon.requests().is_empty());
    }

    #[test]
    fn without_the_tick_the_plan_writes_nothing() {
        let route = route(ClaudeRoute::Plan, OFF);
        route.text.route.google.set_terms(false);
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(failure.detail.contains("terms"), "{failure:?}");
        assert!(route.agy.calls().is_empty(), "nothing asked of the program");
        assert!(!route.text.route.google.plan_may_write());
    }

    #[test]
    fn a_plan_limit_stops_the_job_and_offers_the_key_with_the_switches_off() {
        let route = route(ClaudeRoute::Plan, OFF);
        route.agy.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert!(route.neon.requests().is_empty());
        let failed = failed_as(failure);
        assert_eq!(failed.kind, JobFailureKind::GooglePlanLimit);
        assert_eq!(failed.kind.other_route(), Some(ClaudeRoute::ApiKey));
        // The program's quota named no reset (the fake's bucket has none).
        assert_eq!(failed.resets_at(), None);
        assert!(route.agy.calls().iter().any(|call| call == "quota"));
    }

    #[test]
    fn a_reset_the_quota_names_rides_on_the_jobs_failure() {
        let route = route(ClaudeRoute::Plan, OFF);
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(4_000_000_000);
        let mut answers = Answers::signed_in();
        answers.quota = Ok(bardo_domain::AntigravityQuota {
            buckets: vec![bardo_domain::QuotaBucket {
                name: "Gemini 4 Neon".into(),
                remaining_percent: Some(0),
                resets_at: Some(at),
            }],
        });
        route.agy.answer(Path::new(PROGRAM), answers);
        route.agy.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let failed = failed_as(write(&route).unwrap_err());
        assert_eq!(failed.kind, JobFailureKind::GooglePlanLimit);
        assert_eq!(failed.resets_at(), Some(at));
    }

    #[test]
    fn the_switch_to_the_key_moves_a_refused_request_and_the_rest_of_its_job() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.agy.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        assert_eq!(write(&route).unwrap().provider, Provider::Gemini);
        // The rest of the job stays on the key, the plan untried.
        assert_eq!(write(&route).unwrap().provider, Provider::Gemini);
        assert_eq!(route.agy.written().len(), 1);
        assert_eq!(route.neon.requests().len(), 2);
        drop(_job);
        // The next job starts on the plan again.
        let _job = for_job(JobRoutes::default(), true);
        assert_eq!(write(&route).unwrap().provider, Provider::GooglePlan);
    }

    #[test]
    fn a_request_the_plan_cannot_take_moves_by_the_plan_limits_rules() {
        let mut pictured = request();
        pictured.images.push(TextImage {
            bytes: vec![1],
            format: bardo_domain::ImageFormat::Png,
            label: None,
        });
        let off = route(ClaudeRoute::Plan, OFF);
        off.agy.failing(
            plan_failure(ProviderFailureKind::LimitReached, "text only")
                .limited(LimitReason::PlanCannotTake),
        );
        let _job = for_job(JobRoutes::default(), true);
        let failed = failed_as(write_request(&off, &pictured).unwrap_err());
        assert_eq!(failed.kind, JobFailureKind::GooglePlanCannotTake);
        drop(_job);
        // A quick-model request the plan does not list goes the same way,
        // and with the switch on the key takes it.
        let on = route(ClaudeRoute::Plan, TO_KEY);
        let quick = TextRequest {
            model: TextModel::Quick,
            ..request()
        };
        let _job = for_job(JobRoutes::default(), true);
        let written = write_request(&on, &quick).unwrap();
        assert_eq!(written.provider, Provider::Gemini);
        assert!(on.agy.written().is_empty(), "nothing ran on the plan");
    }

    #[test]
    fn moving_to_the_key_passes_the_estimate_and_the_budget_check() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        let route = route_with(
            ClaudeRoute::Plan,
            TO_KEY,
            Arc::new(move |provider, model, _| {
                seen.lock()
                    .unwrap()
                    .push((provider, model.map(str::to_owned)));
                Err("the month's budget would be passed".to_owned())
            }),
        );
        route.agy.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert!(
            failure
                .detail
                .contains("not moved to the Gemini key: the month's budget"),
            "{failure:?}"
        );
        assert!(route.neon.requests().is_empty());
        assert_eq!(
            *asked.lock().unwrap(),
            [(Provider::Gemini, Some("gemini-4-neon".to_owned()))]
        );
    }

    #[test]
    fn the_switch_to_the_plan_takes_over_when_the_keys_credit_runs_out() {
        let route = route(ClaudeRoute::ApiKey, TO_PLAN);
        *route.neon.failure.lock().unwrap() = Some(credits_used_up());
        let _job = for_job(JobRoutes::default(), true);
        assert_eq!(write(&route).unwrap().provider, Provider::GooglePlan);
        drop(_job);
        // Switch off: the job stops, saying the key's credit ran out.
        let route = self::route(ClaudeRoute::ApiKey, OFF);
        *route.neon.failure.lock().unwrap() = Some(credits_used_up());
        let _job = for_job(JobRoutes::default(), true);
        let failed = failed_as(write(&route).unwrap_err());
        assert_eq!(failed.kind, JobFailureKind::GeminiCreditsUsedUp);
        assert_eq!(failed.kind.other_route(), Some(ClaudeRoute::Plan));
    }

    #[test]
    fn only_a_request_refused_before_anything_was_written_switches() {
        // A rate limit never switches.
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.agy.failing(
            plan_failure(ProviderFailureKind::LimitReached, "rate limit")
                .limited(LimitReason::RateLimit),
        );
        let _job = for_job(JobRoutes::default(), true);
        assert!(write(&route).is_err());
        assert!(route.neon.requests().is_empty());
        drop(_job);
        // A lost answer never switches.
        let route = self::route(ClaudeRoute::Plan, TO_KEY);
        route
            .agy
            .failing(plan_failure(ProviderFailureKind::AnswerLost, "died"));
        let _job = for_job(JobRoutes::default(), true);
        assert_eq!(
            write(&route).unwrap_err().kind,
            ProviderFailureKind::AnswerLost
        );
        assert!(route.neon.requests().is_empty());
    }

    #[test]
    fn a_job_asked_onto_the_key_stays_there() {
        let route = route(ClaudeRoute::Plan, OFF);
        let _job = for_job(
            JobRoutes::default().with(TextProvider::Google, ClaudeRoute::ApiKey),
            true,
        );
        assert_eq!(write(&route).unwrap().provider, Provider::Gemini);
        assert!(route.agy.written().is_empty());
    }

    #[test]
    fn a_tool_that_ran_distrusts_the_plan_until_it_is_checked_again() {
        let route = route(ClaudeRoute::Plan, OFF);
        route.agy.failing(plan_failure(
            ProviderFailureKind::NotAllowed,
            "Google AI plan: a tool ran (read_file), so the run was ended",
        ));
        let _job = for_job(JobRoutes::default(), true);
        assert!(write(&route).is_err());
        let failure = write(&route).unwrap_err();
        assert!(failure.detail.contains("did not show every tool denied"));
        assert_eq!(route.agy.written().len(), 1, "no second run");
        assert!(!route.text.route.google.plan_may_write());
    }

    #[test]
    fn a_check_that_fails_for_good_stops_the_plan_with_its_reason() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        let mut answers = Answers::signed_in();
        answers.signed_in = Ok(false);
        route.agy.answer(Path::new(PROGRAM), answers);
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(failure.detail.contains("not signed in"), "{failure:?}");
        // Not a limit: the switch moves nothing.
        assert!(route.neon.requests().is_empty());
    }

    #[test]
    fn a_program_that_shows_its_tools_late_never_gets_a_request() {
        let route = route(ClaudeRoute::Plan, OFF);
        let mut answers = Answers::signed_in();
        answers.init_before_input = false;
        route.agy.answer(Path::new(PROGRAM), answers);
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(route.agy.written().is_empty());
    }

    #[test]
    fn the_route_changes_nothing_for_another_text_provider() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.text.route.choice.set(crate::text_choice::AiChoice {
            text: TextProvider::Claude,
            ..Default::default()
        });
        let key = ApiKey::parse(Provider::Claude, "sk-ant-api03-test").unwrap();
        let _job = for_job(JobRoutes::default(), true);
        route
            .text
            .generate_until(&key, &request(), &Stop::never())
            .unwrap();
        assert!(route.agy.calls().is_empty());
    }
}
