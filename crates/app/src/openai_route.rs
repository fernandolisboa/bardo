//! The OpenAI route (#572, ADR-0061 decisions 4 and 5): which way OpenAI's
//! text goes, the OpenAI API with the saved key (the default) or the
//! user's ChatGPT plan through *Sign in with ChatGPT* (#571).
//!
//! The route is behind `CHATGPT_PLAN_ROUTE_ON` (on since #590): a build
//! that turns it off sets no [`ChatGptRoute`], so every OpenAI text request
//! uses the key, whatever a profile saved.
//!
//! It works as the Claude route does (ADR-0060 §4, `claude_route.rs`), and
//! shares its job scope: a job's route is the way of the provider that
//! writes it (key or plan), asked for on a failed job or reached by a
//! switch, and the next job starts on the first route again. Here:
//!
//! - A switch moves only a request refused before anything was written,
//!   by the limit its direction is for: used-up API credit to the plan, a
//!   plan limit (or a request the plan cannot take, such as JSON by
//!   schema) to the key, which passes the estimate and the budget check
//!   first.
//! - A request of a job the user did not start or continue by hand since
//!   Bardo opened is Bardo working on its own: without the user's consent
//!   it is not sent on the plan, fails saying so, and moves nothing to the
//!   key ([`ON_ITS_OWN`]).
//! - A plan request whose sign-in OpenAI refuses is sent again once after
//!   a renewal; refused again, the plan reads *Sign in again*.
//! - Research never runs on the plan (`KeyOnlyResearch`): the preview
//!   refuses the cap on tool calls a research's limits rest on.

use std::sync::Arc;

use bardo_domain::{
    ApiKey, ClaudeRoute, GeneratedText, LimitReason, Provider, ProviderFailure,
    ProviderFailureKind, Stop, TextProvider, TextRequest,
};

use crate::claude_route::{
    RoutedText, StopReason, StoppedBy, by_hand, note_stopped_by, settle, settled,
};
use crate::plans::{PlanError, PlanSessions};

/// The detail of a request refused because Bardo works on its own without
/// the user's consent (English, for the job's failure; its kind says it on
/// screen).
pub(crate) const ON_ITS_OWN: &str =
    "the ChatGPT plan may not be used while Bardo works on its own; nothing was sent";

/// Writes text on the ChatGPT plan with an access token (#572).
pub trait ChatGptPlanWriter: Send + Sync {
    fn write(
        &self,
        model: &str,
        token: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure>;
}

impl<T: bardo_ai::http::Transport> ChatGptPlanWriter for bardo_ai::ChatGptPlanText<T> {
    fn write(
        &self,
        model: &str,
        token: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        bardo_ai::ChatGptPlanText::write(self, model, token, request, stop)
    }
}

/// The ChatGPT plan's route, in a build that offers it: its writer and the
/// sign-in it writes with.
#[derive(Clone)]
pub(crate) struct ChatGptRoute {
    pub(crate) writer: Arc<dyn ChatGptPlanWriter>,
    pub(crate) sessions: PlanSessions,
}

fn plan_failure(kind: ProviderFailureKind, detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(kind, detail).by(Provider::ChatGptPlan)
}

/// What a job reads when the plan's sign-in cannot give a token.
fn token_failure(error: &PlanError) -> ProviderFailure {
    match error {
        PlanError::NotConnected(_) => plan_failure(
            ProviderFailureKind::NotAllowed,
            "the ChatGPT plan is not signed in; see Settings › Keys and plans",
        ),
        PlanError::ReconnectNeeded(_) | PlanError::PlanNotGranted(_) => plan_failure(
            ProviderFailureKind::NotAllowed,
            "the ChatGPT plan needs to sign in again; see Settings › Keys and plans",
        ),
        error if error.is_transient() => plan_failure(
            ProviderFailureKind::Unreachable,
            format!("the ChatGPT plan's sign-in could not be renewed now: {error}"),
        ),
        error => plan_failure(
            ProviderFailureKind::NotAllowed,
            format!("the ChatGPT plan's sign-in could not be read: {error}"),
        ),
    }
}

impl RoutedText {
    /// Writes OpenAI's `request` by the OpenAI route: on the route this
    /// job is settled on, else the first; then, when the user's switch
    /// for that direction is on, the other route for a request refused
    /// before anything was written.
    pub(crate) fn write_openai(
        &self,
        plan: &ChatGptRoute,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let route = self.route.openai_now();
        let mut failure = match self.write_openai_on(plan, route, request, stop) {
            Ok(written) => {
                note_stopped_by(None);
                return Ok(written);
            }
            Err(failure) => failure,
        };
        if let Some(other) = self.openai_switch_from(route, &failure) {
            let to = match other {
                ClaudeRoute::ApiKey => Provider::OpenAi,
                ClaudeRoute::Plan => Provider::ChatGptPlan,
            };
            let may = self
                .openai_may_move_to(plan, other, request)
                .and_then(|()| crate::costs::in_flight_moved_to(to));
            match may {
                Ok(()) => {
                    tracing::info!(
                        from = route.openai_code(),
                        to = other.openai_code(),
                        "the OpenAI route switches for the rest of this job: {}",
                        failure.detail.chars().take(200).collect::<String>()
                    );
                    settle(TextProvider::OpenAi, other);
                    failure = match self.write_openai_on(plan, other, request, stop) {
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
                            ClaudeRoute::Plan => "ChatGPT plan",
                        }
                    );
                }
            }
        }
        let stopped_by = if failure.detail.starts_with(ON_ITS_OWN) {
            Some(StoppedBy {
                reason: StopReason::NotOnItsOwn,
                detail: failure.detail.clone(),
            })
        } else {
            failure
                .limit
                .filter(|_| failure.refused_unbilled())
                .map(|reason| StoppedBy {
                    reason: StopReason::OpenAi(reason),
                    detail: failure.detail.clone(),
                })
        };
        note_stopped_by(stopped_by);
        Err(failure)
    }

    /// The model OpenAI writes `request` with: the user's main model, or
    /// the quick one.
    fn openai_model(&self, request: &TextRequest) -> &'static str {
        let choice = self.route.choice.now();
        crate::text_choice::model_id(TextProvider::OpenAi, &choice.text_model, request.model)
    }

    fn write_openai_on(
        &self,
        plan: &ChatGptRoute,
        route: ClaudeRoute,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        match route {
            ClaudeRoute::ApiKey => self.write_openai_on_key(request, stop),
            ClaudeRoute::Plan => self.write_on_plan(plan, request, stop),
        }
    }

    fn write_openai_on_key(
        &self,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let real = self
            .openai_key()
            .map_err(|failure| failure.by(Provider::OpenAi))?;
        let main = self.route.choice.now().main_model();
        let Some(writer) = self.others.writer(TextProvider::OpenAi, main) else {
            return Err(crate::claude_route::not_sent(format!(
                "{main} is not a model Bardo writes with"
            ))
            .by(Provider::OpenAi));
        };
        writer
            .generate_until(&real, request, stop)
            .map_err(|failure| {
                if failure.provider.is_none() {
                    failure.by(Provider::OpenAi)
                } else {
                    failure
                }
            })
    }

    /// The OpenAI key as saved (the job's project's own, else the app's).
    fn openai_key(&self) -> Result<ApiKey, ProviderFailure> {
        crate::text_choice::key_as_saved(&*self.keys, self.owner, Provider::OpenAi)
            .map_err(|error| {
                ProviderFailure::new(
                    ProviderFailureKind::Unreachable,
                    format!("could not read the openai key: {error}"),
                )
            })?
            .ok_or_else(|| {
                ProviderFailure::new(ProviderFailureKind::Rejected, "no openai key is saved")
            })
    }

    /// Writes `request` on the ChatGPT plan: only for the user's own job
    /// unless they let Bardo use the plan on its own, with a fresh token,
    /// and once more after a renewal when OpenAI refuses the sign-in.
    fn write_on_plan(
        &self,
        plan: &ChatGptRoute,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        if !by_hand() && !self.route.plan_on_its_own() {
            return Err(plan_failure(ProviderFailureKind::NotAllowed, ON_ITS_OWN));
        }
        let model = self.openai_model(request);
        let token = plan
            .sessions
            .plan_token(Provider::ChatGptPlan)
            .map_err(|error| token_failure(&error))?;
        match plan.writer.write(model, &token, request, stop) {
            Err(failure)
                if failure.kind == ProviderFailureKind::Rejected
                    && failure.billed.is_none()
                    && !stop.asked() =>
            {
                tracing::info!("the ChatGPT plan refused its sign-in; renewing it once");
                plan.sessions.renew(Provider::ChatGptPlan);
                let token = plan
                    .sessions
                    .plan_token(Provider::ChatGptPlan)
                    .map_err(|error| token_failure(&error))?;
                plan.writer
                    .write(model, &token, request, stop)
                    .map_err(|failure| {
                        if failure.kind == ProviderFailureKind::Rejected {
                            plan.sessions.sign_in_again(Provider::ChatGptPlan);
                            plan_failure(
                                ProviderFailureKind::NotAllowed,
                                format!(
                                    "the ChatGPT plan needs to sign in again; see Settings › Keys and plans ({})",
                                    failure.detail
                                ),
                            )
                        } else {
                            failure
                        }
                    })
            }
            written => written,
        }
    }

    /// The OpenAI route that takes over a request `route` failed with
    /// `failure`, when the user's settings say so: only a request refused
    /// before any of it was done, only by the limit that direction is for,
    /// and only for a job not settled on a route yet. A rate limit never
    /// switches, nor does a refusal to work on its own.
    fn openai_switch_from(
        &self,
        route: ClaudeRoute,
        failure: &ProviderFailure,
    ) -> Option<ClaudeRoute> {
        if settled(TextProvider::OpenAi).is_some() || !failure.refused_unbilled() {
            return None;
        }
        let switches = self.route.openai_switches();
        let wanted = match (route, failure.limit?) {
            (ClaudeRoute::Plan, reason) if reason.is_plan() => switches.to_key,
            (ClaudeRoute::ApiKey, LimitReason::CreditsUsedUp) => switches.to_plan,
            _ => false,
        };
        wanted.then(|| route.other())
    }

    /// Whether `request` may move to `other` now, or why not: the key must
    /// be saved and pass the price estimate and budget check; the plan
    /// must be signed in, and may take a job Bardo runs on its own only
    /// with the user's consent.
    fn openai_may_move_to(
        &self,
        plan: &ChatGptRoute,
        other: ClaudeRoute,
        request: &TextRequest,
    ) -> Result<(), String> {
        match other {
            ClaudeRoute::ApiKey => {
                self.openai_key().map_err(|failure| failure.detail)?;
                let model = self.openai_model(request);
                self.route
                    .key_may_pay(Provider::OpenAi, Some(model), request)
            }
            ClaudeRoute::Plan if !plan.sessions.signed_in(Provider::ChatGptPlan) => {
                Err("the ChatGPT plan is not signed in".to_owned())
            }
            ClaudeRoute::Plan if !by_hand() && !self.route.plan_on_its_own() => {
                Err("the ChatGPT plan may not be used while Bardo works on its own".to_owned())
            }
            ClaudeRoute::Plan => Ok(()),
        }
    }
}

/// Test doubles of the ChatGPT plan's route.
#[cfg(test)]
pub(crate) mod testing {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use bardo_domain::{
        ApiKey, GeneratedText, Provider, ProviderFailure, Stop, TextGenerator, TextRequest,
    };

    use super::ChatGptPlanWriter;

    /// A ChatGPT plan that answers or fails as told, in order, and keeps
    /// the model and token of each request.
    #[derive(Default)]
    pub(crate) struct FakeChatGpt {
        pub(crate) failures: Mutex<VecDeque<ProviderFailure>>,
        pub(crate) sent: Mutex<Vec<(String, String)>>,
        /// Writes the answers, as the fake API does.
        pub(crate) answers: crate::testing::FakeTextGenerator,
    }

    impl FakeChatGpt {
        pub(crate) fn failing(&self, failure: ProviderFailure) {
            self.failures.lock().unwrap().push_back(failure);
        }

        pub(crate) fn sent(&self) -> Vec<(String, String)> {
            self.sent.lock().unwrap().clone()
        }
    }

    impl ChatGptPlanWriter for FakeChatGpt {
        fn write(
            &self,
            model: &str,
            token: &ApiKey,
            request: &TextRequest,
            stop: &Stop,
        ) -> Result<GeneratedText, ProviderFailure> {
            self.sent
                .lock()
                .unwrap()
                .push((model.to_owned(), token.expose().to_owned()));
            match self.failures.lock().unwrap().pop_front() {
                Some(failure) => Err(failure),
                None => {
                    let written = self.answers.generate_until(token, request, stop)?;
                    Ok(GeneratedText {
                        model: model.to_owned(),
                        provider: Provider::ChatGptPlan,
                        ..written
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        ClaudeRouteSwitches, ConnectionSecrets, JobFailure, JobFailureKind, PlanIdentity,
        PlanSession, SecretStore, SecretText, TextEffort, TextFormat, TextGenerator, TextModel,
        TokenGrant, TokenSet,
    };

    use super::testing::FakeChatGpt;
    use super::*;
    use crate::claude_route::{ClaudeRouteHandle, JobRoutes, for_job, job_failure};
    use crate::plans::testing::{FakePlan, ISSUED_CLIENT, PLAN_SCOPE};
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

    fn openai_key() -> ApiKey {
        ApiKey::parse(Provider::OpenAi, "sk-proj-test-key-0001").unwrap()
    }

    fn stand_in() -> ApiKey {
        crate::text_choice::stand_in(TextProvider::OpenAi).unwrap()
    }

    fn plan_limit() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "subscription_sharing_usage_limit_exceeded: the plan's usage limit is reached",
        )
        .limited(LimitReason::PlanLimit { resets_at: None })
        .by(Provider::ChatGptPlan)
    }

    fn credits_used_up() -> ProviderFailure {
        ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "insufficient_quota: you exceeded your current quota",
        )
        .limited(LimitReason::CreditsUsedUp)
    }

    struct Route {
        text: RoutedText,
        claude: Arc<FakeTextGenerator>,
        sol: Arc<FakeTextGenerator>,
        plan: Arc<FakeChatGpt>,
        sign_in: Arc<FakePlan>,
    }

    /// OpenAI writes text; its key is saved, the ChatGPT plan is offered
    /// and signed in, and the route starts on `first`.
    fn route(first: ClaudeRoute, switches: ClaudeRouteSwitches) -> Route {
        let claude = Arc::new(FakeTextGenerator::default());
        let secrets = Arc::new(bardo_storage::MemorySecretStore::default());
        let owner = bardo_domain::ProfileId::new();
        let writers = bardo_ai::openai::MAIN_MODELS
            .map(|model| Arc::new(FakeTextGenerator::answering_as(Provider::OpenAi, model)));
        let others = crate::text_choice::OtherProviders {
            writers: writers
                .iter()
                .zip(bardo_ai::openai::MAIN_MODELS)
                .map(|(writer, model)| crate::text_choice::TextWriter {
                    provider: TextProvider::OpenAi,
                    main_model: model,
                    generator: Arc::clone(writer) as _,
                })
                .collect(),
            ..Default::default()
        };
        SecretStore::set(&*secrets, owner, Provider::OpenAi, &openai_key()).unwrap();
        let grant = TokenGrant {
            access_token: SecretText::new("plan-access-saved".to_owned()),
            refresh_token: Some(SecretText::new("plan-refresh-saved".to_owned())),
            expires_in: Duration::from_secs(3_600),
            scopes: Vec::new(),
        };
        let session = PlanSession::new(ISSUED_CLIENT, TokenSet::granted(&grant, SystemTime::now()))
            .unwrap()
            .with_sign_in(
                PlanIdentity {
                    subject: "user-0001".into(),
                    name: String::new(),
                },
                vec!["openid".into(), "resource.invoke".into(), PLAN_SCOPE.into()],
                None,
            )
            .unwrap();
        ConnectionSecrets::set_plan_session(&*secrets, owner, Provider::ChatGptPlan, &session)
            .unwrap();
        let sign_in = Arc::new(FakePlan::chatgpt());
        let sessions = PlanSessions::for_tests(
            owner,
            Arc::clone(&secrets) as _,
            vec![Arc::clone(&sign_in) as _],
        );
        let plan = Arc::new(FakeChatGpt::default());
        let route = ClaudeRouteHandle::default();
        let _ = route.chatgpt.set(ChatGptRoute {
            writer: Arc::clone(&plan) as _,
            sessions,
        });
        route.choice.set(crate::text_choice::AiChoice {
            text: TextProvider::OpenAi,
            ..Default::default()
        });
        route.set_openai_first(first);
        route.set_openai_switches(switches);
        route.set_key_may_pay(Arc::new(|_, _, _| Ok(())));
        let [sol, _] = writers;
        let text = RoutedText {
            api: Arc::clone(&claude) as _,
            claude: Arc::new(crate::claude_plan::testing::FakeClaudeCode::default()) as _,
            agy: Arc::new(crate::google_plan::testing::FakeAntigravity::default()) as _,
            route,
            others,
            keys: secrets,
            owner,
        };
        Route {
            text,
            claude,
            sol,
            plan,
            sign_in,
        }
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

    fn write(route: &Route) -> Result<GeneratedText, ProviderFailure> {
        route
            .text
            .generate_until(&stand_in(), &request(), &Stop::never())
    }

    #[test]
    fn the_route_ships_switched_on() {
        const { assert!(crate::plans::CHATGPT_PLAN_ROUTE_ON) };
        // The shipped build makes the ChatGPT plan's writer (#590).
        assert!(
            crate::text_choice::OtherProviders::live()
                .chatgpt_plan
                .is_some()
        );
        // A handle given no ChatGPT route (a build with it off) still
        // writes on the key whatever it was told.
        let route = ClaudeRouteHandle::default();
        route.set_openai_first(ClaudeRoute::Plan);
        assert!(!route.chatgpt_offered());
        assert_eq!(route.openai_first(), ClaudeRoute::ApiKey);
        assert_eq!(route.openai_now(), ClaudeRoute::ApiKey);
    }

    #[test]
    fn the_key_stays_the_first_route_until_the_user_picks_the_plan() {
        let route = route(ClaudeRoute::ApiKey, OFF);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::OpenAi);
        assert!(route.plan.sent().is_empty());
        assert_eq!(route.sol.requests().len(), 1);
    }

    #[test]
    fn the_plan_writes_with_its_token_and_the_main_model() {
        let route = route(ClaudeRoute::Plan, OFF);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::ChatGptPlan);
        assert_eq!(
            route.plan.sent(),
            [("gpt-6.2-sol".to_owned(), "plan-access-saved".to_owned())]
        );
        assert!(route.sol.requests().is_empty(), "nothing goes to the key");
        assert!(route.claude.requests().is_empty());
    }

    #[test]
    fn a_plan_limit_stops_the_job_and_offers_the_key_with_the_switches_off() {
        let route = route(ClaudeRoute::Plan, OFF);
        route.plan.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.provider, Some(Provider::ChatGptPlan));
        assert!(route.sol.requests().is_empty(), "never moved by itself");
        let failed = job_failure(JobFailure::new(
            JobFailureKind::LimitReached,
            format!("ChatGPT plan: {}", failure.detail),
        ));
        assert_eq!(failed.kind, JobFailureKind::ChatGptPlanLimit);
        assert_eq!(failed.kind.other_route(), Some(ClaudeRoute::ApiKey));
    }

    #[test]
    fn the_switch_to_the_key_moves_a_refused_request_and_the_rest_of_its_job() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.plan.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::OpenAi);
        assert_eq!(*route.sol.keys.lock().unwrap(), ["sk-proj-test-key-0001"]);
        // The rest of the job stays on the key, without asking the plan.
        write(&route).unwrap();
        assert_eq!(route.plan.sent().len(), 1);
        assert_eq!(route.sol.requests().len(), 2);
        // The next job starts on the plan again.
        drop(_job);
        let _next = for_job(JobRoutes::default(), true);
        assert_eq!(write(&route).unwrap().provider, Provider::ChatGptPlan);
    }

    #[test]
    fn a_request_the_plan_cannot_take_moves_by_the_plan_limits_rules() {
        let cannot_take = || {
            ProviderFailure::new(
                ProviderFailureKind::LimitReached,
                "subscription_sharing_unsupported_capability: text.format is not supported",
            )
            .limited(LimitReason::PlanCannotTake)
            .by(Provider::ChatGptPlan)
        };
        // Switch off: the job stops and says why.
        let off = route(ClaudeRoute::Plan, OFF);
        off.plan.failing(cannot_take());
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&off).unwrap_err();
        let failed = job_failure(JobFailure::new(
            JobFailureKind::LimitReached,
            failure.detail,
        ));
        assert_eq!(failed.kind, JobFailureKind::ChatGptPlanCannotTake);
        assert!(off.sol.requests().is_empty());
        drop(_job);
        // Switch on: the key takes it.
        let on = route(ClaudeRoute::Plan, TO_KEY);
        on.plan.failing(cannot_take());
        let _job = for_job(JobRoutes::default(), true);
        assert_eq!(write(&on).unwrap().provider, Provider::OpenAi);
    }

    #[test]
    fn moving_to_the_key_passes_the_estimate_and_the_budget_check() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        // The route's check can only be set once: a fresh handle carries
        // a refusing one.
        let handle = ClaudeRouteHandle::default();
        let _ = handle
            .chatgpt
            .set(route.text.route.chatgpt.get().unwrap().clone());
        handle.choice.set(route.text.route.choice.now());
        handle.set_openai_first(ClaudeRoute::Plan);
        handle.set_openai_switches(TO_KEY);
        handle.set_key_may_pay(Arc::new(move |provider, model, _| {
            seen.lock()
                .unwrap()
                .push((provider, model.map(str::to_owned)));
            Err("the month's budget would be passed".to_owned())
        }));
        let text = RoutedText {
            api: Arc::clone(&route.text.api),
            claude: Arc::clone(&route.text.claude),
            agy: Arc::clone(&route.text.agy),
            route: handle,
            others: route.text.others.clone(),
            keys: Arc::clone(&route.text.keys),
            owner: route.text.owner,
        };
        route.plan.failing(plan_limit());
        let _job = for_job(JobRoutes::default(), true);
        let failure = text
            .generate_until(&stand_in(), &request(), &Stop::never())
            .unwrap_err();
        assert!(
            failure
                .detail
                .contains("not moved to the API key: the month's budget"),
            "{failure:?}"
        );
        assert!(route.sol.requests().is_empty());
        assert_eq!(
            *asked.lock().unwrap(),
            [(Provider::OpenAi, Some("gpt-6.2-sol".to_owned()))]
        );
    }

    #[test]
    fn the_switch_to_the_plan_takes_over_when_the_api_credits_run_out() {
        let route = route(ClaudeRoute::ApiKey, TO_PLAN);
        *route.sol.failure.lock().unwrap() = Some(credits_used_up());
        let _job = for_job(JobRoutes::default(), true);
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::ChatGptPlan);
        assert_eq!(route.sol.requests().len(), 1);
    }

    #[test]
    fn only_a_request_refused_before_anything_was_written_switches() {
        // A rate limit never switches.
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.plan.failing(
            ProviderFailure::new(ProviderFailureKind::LimitReached, "rate_limit_exceeded")
                .limited(LimitReason::RateLimit)
                .by(Provider::ChatGptPlan),
        );
        let _job = for_job(JobRoutes::default(), true);
        assert!(write(&route).is_err());
        assert!(route.sol.requests().is_empty());
        drop(_job);
        // A limit after part of the answer was billed never switches.
        let route = route_billed();
        let _job = for_job(JobRoutes::default(), true);
        assert!(write(&route).is_err());
        assert!(route.sol.requests().is_empty());
    }

    fn route_billed() -> Route {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route
            .plan
            .failing(plan_limit().billed("gpt-6.2-sol", bardo_domain::Metered::default()));
        route
    }

    #[test]
    fn a_job_bardo_runs_on_its_own_needs_the_consent_and_moves_nothing() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        let _job = for_job(JobRoutes::default(), false);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(failure.detail.starts_with(ON_ITS_OWN));
        assert!(route.plan.sent().is_empty(), "nothing sent on the plan");
        assert!(route.sol.requests().is_empty(), "nothing moved to the key");
        let failed = job_failure(JobFailure::new(JobFailureKind::NotAllowed, failure.detail));
        assert_eq!(failed.kind, JobFailureKind::ChatGptPlanNotOnItsOwn);
        // The key never moves such a job to the plan either.
        drop(_job);
        let route = self::route(ClaudeRoute::ApiKey, TO_PLAN);
        *route.sol.failure.lock().unwrap() = Some(credits_used_up());
        let _job = for_job(JobRoutes::default(), false);
        let failure = write(&route).unwrap_err();
        assert!(failure.detail.contains("works on its own"), "{failure:?}");
        assert!(route.plan.sent().is_empty());
        // With the consent, it goes.
        route.text.route.set_plan_on_its_own(true);
        route.text.route.set_openai_first(ClaudeRoute::Plan);
        drop(_job);
        let _job = for_job(JobRoutes::default(), false);
        assert_eq!(write(&route).unwrap().provider, Provider::ChatGptPlan);
    }

    #[test]
    fn a_refused_sign_in_is_renewed_once_then_reads_sign_in_again() {
        let route = route(ClaudeRoute::Plan, OFF);
        let refused = || {
            ProviderFailure::new(
                ProviderFailureKind::Rejected,
                "subscription_sharing_invalid_user",
            )
            .by(Provider::ChatGptPlan)
        };
        route.plan.failing(refused());
        let written = write(&route).unwrap();
        assert_eq!(written.provider, Provider::ChatGptPlan);
        let sent = route.plan.sent();
        assert_eq!(sent.len(), 2);
        assert_ne!(sent[0].1, sent[1].1, "sent again with a renewed token");
        assert!(
            route
                .sign_in
                .calls()
                .iter()
                .any(|call| matches!(call, crate::plans::testing::PlanCall::Refresh { .. }))
        );
        // Refused twice: the plan needs a new sign-in.
        route.plan.failing(refused());
        route.plan.failing(refused());
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(failure.detail.contains("sign in again"), "{failure:?}");
        let chatgpt = route.text.route.chatgpt.get().unwrap();
        assert!(!chatgpt.sessions.signed_in(Provider::ChatGptPlan));
    }

    #[test]
    fn a_job_switches_once_even_with_both_switches_on() {
        let both = ClaudeRouteSwitches {
            to_plan: true,
            to_key: true,
        };
        let route = route(ClaudeRoute::Plan, both);
        route.plan.failing(plan_limit());
        *route.sol.failure.lock().unwrap() = Some(credits_used_up());
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.provider, Some(Provider::OpenAi));
        assert_eq!(route.plan.sent().len(), 1, "never back to the plan");
        assert_eq!(route.sol.requests().len(), 1);
        let failed = job_failure(JobFailure::new(
            JobFailureKind::LimitReached,
            failure.detail,
        ));
        assert_eq!(failed.kind, JobFailureKind::OpenAiCreditsUsedUp);
    }

    #[test]
    fn an_answer_lost_on_the_plan_moves_nothing() {
        let route = route(ClaudeRoute::Plan, TO_KEY);
        route.plan.failing(
            ProviderFailure::new(
                ProviderFailureKind::AnswerLost,
                "the ChatGPT plan's usage limit stopped the answer after it began",
            )
            .by(Provider::ChatGptPlan),
        );
        let _job = for_job(JobRoutes::default(), true);
        let failure = write(&route).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
        assert!(route.sol.requests().is_empty());
    }

    #[test]
    fn a_job_asked_onto_a_route_stays_there() {
        let route = route(ClaudeRoute::ApiKey, OFF);
        let _job = for_job(
            JobRoutes::default().with(TextProvider::OpenAi, ClaudeRoute::Plan),
            true,
        );
        assert_eq!(write(&route).unwrap().provider, Provider::ChatGptPlan);
        assert!(route.sol.requests().is_empty());
    }
}
