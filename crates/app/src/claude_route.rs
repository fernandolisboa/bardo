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
                    .is_none_or(ClaudePlanOutcome::passed)
            })
    }
}

impl ClaudeRouteHandle {
    /// What the last check of `program` in this session found; checked
    /// now when it was not, one check at a time.
    pub(crate) fn checked(&self, claude: &dyn ClaudeCode, program: &Path) -> ClaudePlanOutcome {
        if let Some(outcome) = self.outcome(program) {
            return outcome;
        }
        let _one = self.checking.lock().unwrap_or_else(|e| e.into_inner());
        // Another request may have checked it while this one waited.
        if let Some(outcome) = self.outcome(program) {
            return outcome;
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
        checked.outcome
    }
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
        self.route.checked(&*self.claude, &self.program);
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

fn plan_refused(detail: String) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Rejected, detail).by(Provider::ClaudePlan)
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
    fn checked_program(&self) -> Result<PathBuf, ProviderFailure> {
        let Some(program) = self.route.program() else {
            return Err(plan_refused(
                "Claude plan unavailable: no Claude Code was found; see Settings › API keys"
                    .to_owned(),
            ));
        };
        let outcome = self.route.checked(&*self.claude, &program);
        if outcome.passed() {
            Ok(program)
        } else {
            Err(plan_refused(unavailable(&outcome)))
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
                let program = self.checked_program()?;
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
                ProviderFailureKind::Rejected,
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
        assert!(!claude.calls().contains(&"write"));
        assert!(!text.route.plan_counts_as_key());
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
        assert_eq!(failure.kind, ProviderFailureKind::Rejected);
        assert!(api.requests().is_empty());
    }
}
