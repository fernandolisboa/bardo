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
//! that is not saved. Nothing switches routes by itself yet (#549).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use bardo_domain::{
    ApiKey, ClaudeCode, ClaudeRoute, GeneratedText, Provider, ProviderFailure, ProviderFailureKind,
    Stop, TextGenerator, TextRequest, WebResearcher,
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
}

#[derive(Default)]
struct RouteNow {
    first: ClaudeRoute,
    /// The Claude Code in use: the one the user chose, else the first
    /// found.
    program: Option<PathBuf>,
    /// The last check of each file checked in this session.
    checked: HashMap<PathBuf, ClaudePlanOutcome>,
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

    pub(crate) fn set_first(&self, first: ClaudeRoute) {
        self.write().first = first;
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
        let now = self.read();
        now.first == ClaudeRoute::Plan
            && now.program.as_ref().is_some_and(|program| {
                now.checked
                    .get(program)
                    .is_none_or(|outcome| outcome.passed() || transient(outcome))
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
        let settled = |outcome: Option<ClaudePlanOutcome>| outcome.filter(|o| !transient(o));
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
    format!("Claude plan unavailable: {why}; see Settings › API keys")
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

/// The text generator every feature gets: the Claude API, or the plan,
/// as the route says.
pub(crate) struct RoutedText {
    pub(crate) api: Arc<dyn TextGenerator>,
    pub(crate) claude: Arc<dyn ClaudeCode>,
    pub(crate) route: ClaudeRouteHandle,
}

impl RoutedText {
    /// The Claude Code to write with, checked in this session first:
    /// a check that does not pass fails the request with its reason,
    /// having sent nothing.
    fn checked_program(&self, stop: &Stop) -> Result<PathBuf, ProviderFailure> {
        let Some(program) = self.route.program() else {
            return Err(plan_refused(
                ProviderFailureKind::NotAllowed,
                "Claude plan unavailable: no Claude Code was found; see Settings › API keys"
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
            Ok(program)
        } else {
            Err(plan_refused(refused_kind(&outcome), unavailable(&outcome)))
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
        match self.route.first() {
            ClaudeRoute::Plan => {
                let program = self.checked_program(stop)?;
                self.claude.write(&program, request, stop)
            }
            // The route changed back after the job read its key: the
            // stand-in is no key, and nothing goes to the API with it.
            ClaudeRoute::ApiKey if is_plan_key(key) => Err(ProviderFailure::new(
                ProviderFailureKind::Rejected,
                "no Claude key is saved",
            )),
            ClaudeRoute::ApiKey => self.api.generate_until(key, request, stop),
        }
    }
}

/// Web research through the Claude API whatever the route says: it moves
/// to the plan in its own slice (#550), so the plan's stand-in key is
/// refused here, with nothing sent.
pub(crate) struct KeyOnlyResearch {
    pub(crate) api: Arc<dyn WebResearcher>,
}

impl WebResearcher for KeyOnlyResearch {
    fn research_until(
        &self,
        key: &ApiKey,
        request: &bardo_domain::ResearchRequest,
        stop: &Stop,
    ) -> Result<bardo_domain::ResearchNotes, ProviderFailure> {
        if is_plan_key(key) {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "research on the web uses the Claude API key, and none is saved",
            ));
        }
        self.api.research_until(key, request, stop)
    }

    fn ceiling(&self, limits: &bardo_domain::ResearchLimits, sent: u64) -> bardo_domain::Metered {
        self.api.ceiling(limits, sent)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{ResearchLimits, ResearchRequest, TextEffort, TextFormat, TextModel};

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
            route,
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

    #[test]
    fn research_stays_on_the_key() {
        let api = Arc::new(FakeResearcher::default());
        let research = KeyOnlyResearch {
            api: Arc::clone(&api) as _,
        };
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
}
