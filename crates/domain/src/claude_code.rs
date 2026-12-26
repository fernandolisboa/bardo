//! The user's own Claude Code, through which Claude text can be written
//! from the usage of their Claude plan (ADR-0060, `docs/spec/claude-plan.md`).
//!
//! Bardo never signs in to it and never touches its sign-in: it finds the
//! program, reads its version and `claude auth status`, and makes one tiny
//! run to prove a plan run works. Which installation is used is always the
//! user's choice: a file they chose wins over the ones found, and a chosen
//! file that is gone is reported, never replaced by another.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A Claude Code version, `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClaudeCodeVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl ClaudeCodeVersion {
    /// The oldest version Bardo runs: it reports when a stored sign-in
    /// ends (`loginExpiresAt`), denies permission prompts nobody can
    /// answer (`--permission-prompts`, 2.1.259), says whether a plan may
    /// bill past its limit (`overageEnabled`, 2.1.295) and knows Claude
    /// Opus 5.6, which Bardo writes with (2.1.354).
    pub const MINIMUM: ClaudeCodeVersion = ClaudeCodeVersion::new(2, 1, 354);

    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads what `claude --version` prints, such as `2.1.318 (Claude
    /// Code)`: the first word that is three numbers joined by dots. A
    /// pre-release or build suffix (`2.1.318-beta.1`) is dropped.
    pub fn parse(text: &str) -> Option<Self> {
        text.split_whitespace().find_map(|word| {
            let word = word.trim_start_matches('v');
            let core = word.split(['-', '+']).next()?;
            let mut parts = core.split('.');
            let major = parts.next()?.parse().ok()?;
            let minor = parts.next()?.parse().ok()?;
            let patch = parts.next()?.parse().ok()?;
            parts
                .next()
                .is_none()
                .then_some(Self::new(major, minor, patch))
        })
    }

    /// Whether Bardo runs this version.
    pub fn is_supported(self) -> bool {
        self >= Self::MINIMUM
    }
}

impl fmt::Display for ClaudeCodeVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// What Claude Code would bill a request to, as `claude auth status`
/// answers in its `authMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaudeSignIn {
    /// Signed in to a Claude plan with `/login` (`claude.ai`).
    ClaudeAi,
    /// A plan's long-lived token in `CLAUDE_CODE_OAUTH_TOKEN`
    /// (`oauth_token`).
    OauthToken,
    /// Not signed in (`none`).
    None,
    /// A Console API key (`api_key`): billed in dollars, not the plan.
    ApiKey,
    /// A key from an `apiKeyHelper` script (`api_key_helper`).
    ApiKeyHelper,
    /// A cloud provider or a gateway (`third_party`).
    ThirdParty,
    /// A value this version of Bardo does not know: never taken for a
    /// plan.
    Unknown,
}

impl ClaudeSignIn {
    pub fn from_code(code: &str) -> Self {
        match code {
            "claude.ai" => Self::ClaudeAi,
            "oauth_token" => Self::OauthToken,
            "none" => Self::None,
            "api_key" => Self::ApiKey,
            "api_key_helper" => Self::ApiKeyHelper,
            "third_party" => Self::ThirdParty,
            _ => Self::Unknown,
        }
    }

    /// Whether requests would draw from a Claude plan's usage.
    pub fn is_plan(self) -> bool {
        matches!(self, Self::ClaudeAi | Self::OauthToken)
    }
}

/// `claude auth status`, as far as Bardo reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeAuth {
    pub sign_in: ClaudeSignIn,
    /// The account, when the answer names it.
    pub email: Option<String>,
    /// The latest expected end of a stored sign-in (`loginExpiresAt`),
    /// when Claude Code knows it.
    pub ends_at: Option<SystemTime>,
}

/// Why something asked of Claude Code did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaudeCodeFailureKind {
    /// The file is not there (any more).
    Missing,
    /// The file runs, but does not answer as Claude Code does.
    NotClaudeCode,
    /// It could not be started, or it said nothing in time.
    Unreachable,
    /// A plan run would have been billed to something else than the plan
    /// (`system/init` reported an `apiKeySource` other than `none`): it
    /// was ended before the request was written.
    NotThePlan,
    /// Anthropic refused the sign-in (`authentication_failed`,
    /// `oauth_org_not_allowed`, `account_on_hold`).
    SignInRefused,
    /// The plan's usage limit (`rate_limit`, `billing_error`, a refused
    /// `rate_limit_event`).
    LimitReached,
    /// The plan lacks the model (`model_not_found`).
    ModelMissing,
    /// It ended with an error Bardo does not tell apart.
    Failed,
}

/// A failure with what Claude Code said. The detail is for the log; the
/// screens speak from the kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?}: {detail}")]
pub struct ClaudeCodeFailure {
    pub kind: ClaudeCodeFailureKind,
    pub detail: String,
    /// What the run's last `rate_limit_event` said, when it had one: a
    /// refused limit's reset time and whether usage credits are needed.
    pub limit: Option<PlanLimit>,
}

/// Where the plan's usage stands, as a `rate_limit_event` puts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlanLimitStatus {
    /// Within the limit (`allowed`).
    Allowed,
    /// Near the limit: the run went on (`allowed_warning`).
    Warning,
    /// At the limit: the run was refused (`rejected`).
    Refused,
}

/// The plan's limit as Claude Code last reported it (#549): one
/// `rate_limit_event`, kept as it came. The event does not say which of
/// the plan's windows (five-hour, weekly) it is about, so neither does
/// Bardo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanLimit {
    pub status: PlanLimitStatus,
    /// How much of the limit is used, in percent (`utilization`, a
    /// fraction, rounded), when given.
    pub used_percent: Option<u8>,
    /// When the limit resets (`resetsAt`), when given.
    pub resets_at: Option<SystemTime>,
    /// The plan's included usage is gone until the user buys usage
    /// credits (`errorCode: credits_required`).
    pub usage_credits_required: bool,
    /// Whether the account has usage credits turned on, so the plan may
    /// bill past its limit (`overageEnabled`): reported with a warning
    /// only.
    pub usage_credits_on: Option<bool>,
}

impl PlanLimit {
    /// Reads `rate_limit_info` from its fields as Claude Code names them.
    /// A status this Bardo does not know reads as nothing, so a later
    /// Claude Code never refuses or warns by a word Bardo guessed at.
    pub fn from_event(
        status: &str,
        utilization: Option<f64>,
        resets_at_seconds: Option<u64>,
        error_code: Option<&str>,
        overage_enabled: Option<bool>,
    ) -> Option<Self> {
        let status = match status {
            "allowed" => PlanLimitStatus::Allowed,
            "allowed_warning" => PlanLimitStatus::Warning,
            "rejected" => PlanLimitStatus::Refused,
            _ => return None,
        };
        Some(Self {
            status,
            used_percent: utilization
                .filter(|used| used.is_finite() && *used >= 0.0)
                .map(|used| (used * 100.0).round().min(100.0) as u8),
            resets_at: resets_at_seconds
                .filter(|seconds| *seconds > 0)
                .map(|seconds| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
            usage_credits_required: status == PlanLimitStatus::Refused
                && error_code == Some("credits_required"),
            usage_credits_on: overage_enabled,
        })
    }

    /// The reason a call this limit refused failed for.
    pub fn reason(&self) -> crate::LimitReason {
        if self.usage_credits_required {
            crate::LimitReason::UsageCreditsRequired
        } else {
            crate::LimitReason::PlanLimit {
                resets_at: self.resets_at,
            }
        }
    }

    /// The same report once `now` is past its reset: a limit that has
    /// reset says nothing any more.
    pub fn still_holds(&self, now: SystemTime) -> bool {
        self.resets_at.is_none_or(|at| at > now)
    }
}

impl ClaudeCodeFailure {
    pub fn new(kind: ClaudeCodeFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
            limit: None,
        }
    }
}

/// The user's Claude Code: finding it, asking it, and one tiny plan run.
/// Each call starts the program and waits for it, so none runs on the UI
/// thread.
pub trait ClaudeCode: Send + Sync {
    /// The installations found on `PATH` and in the native installer's
    /// folder, in that order, each once.
    fn find(&self) -> Vec<PathBuf>;

    /// `claude --version`.
    fn version(&self, program: &Path) -> Result<ClaudeCodeVersion, ClaudeCodeFailure>;

    /// `claude auth status`, with exactly the environment a plan run gets.
    fn auth_status(&self, program: &Path) -> Result<ClaudeAuth, ClaudeCodeFailure>;

    /// One tiny plan run (a one-word answer at the lowest effort), isolated
    /// as every plan run is: it proves the plan answers through this
    /// program before any job relies on it.
    fn tiny_run(&self, program: &Path) -> Result<(), ClaudeCodeFailure>;

    /// Writes `request` from the plan's usage with one plan run of
    /// `program` (#548), as the Claude API route writes it: the same
    /// model and effort, prose or JSON, pictures included. It gives up
    /// when `stop` asks, as a text generator does: `Unreachable` before
    /// the request was written to the run, a lost answer after. The text
    /// comes back as the Claude plan's ([`crate::Provider::ClaudePlan`]),
    /// and so does a failure.
    fn write(
        &self,
        program: &Path,
        request: &crate::TextRequest,
        stop: &crate::Stop,
    ) -> Result<crate::GeneratedText, crate::ProviderFailure>;

    /// The plan's limit as the latest run of this session reported it
    /// (#549); `None` before any run said. Reads what is kept: it starts
    /// nothing.
    fn plan_limit(&self) -> Option<PlanLimit> {
        None
    }
}

/// When the other Claude route takes over a request the first one
/// refused (#549, ADR-0060 §4): one setting for each direction, both off
/// unless the user turns them on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ClaudeRouteSwitches {
    /// *When the API credits run out, use the Claude plan*: spends no
    /// money.
    pub to_plan: bool,
    /// *When the plan's limit is reached, use the API key*: spends money,
    /// so it passes the price estimate and the budget check first.
    pub to_key: bool,
}

impl ClaudeRoute {
    /// The other route.
    pub fn other(self) -> Self {
        match self {
            ClaudeRoute::ApiKey => ClaudeRoute::Plan,
            ClaudeRoute::Plan => ClaudeRoute::ApiKey,
        }
    }
}

/// How Bardo reaches Claude for text (#548, ADR-0060): which route comes
/// first. One setting for every text task, in Settings › Who does the work,
/// which the plan's row links to.
///
/// The same two ways serve OpenAI's text (#572, ADR-0061 §5): the API key
/// or the user's ChatGPT plan. A job's route is the way of the provider
/// that writes it: `Plan` is the Claude plan while Claude writes and the
/// ChatGPT plan while OpenAI does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClaudeRoute {
    /// The Claude API, with the saved key: the default.
    #[default]
    ApiKey,
    /// The user's own Claude plan, through their Claude Code. Chosen only
    /// once a check of the Claude Code in use passed.
    Plan,
}

impl ClaudeRoute {
    pub const ALL: [ClaudeRoute; 2] = [ClaudeRoute::ApiKey, ClaudeRoute::Plan];

    /// As stored.
    pub fn code(self) -> &'static str {
        match self {
            ClaudeRoute::ApiKey => "api-key",
            ClaudeRoute::Plan => "claude-plan",
        }
    }

    /// The stored code read back; an unknown one is the default, so a
    /// database a later Bardo wrote never routes text somewhere by itself.
    pub fn from_code(code: &str) -> Self {
        match code {
            "claude-plan" => ClaudeRoute::Plan,
            _ => ClaudeRoute::ApiKey,
        }
    }

    /// As the OpenAI route is stored (#572, ADR-0061 §5): the same two
    /// ways, the API key or the user's ChatGPT plan.
    pub fn openai_code(self) -> &'static str {
        match self {
            ClaudeRoute::ApiKey => "api-key",
            ClaudeRoute::Plan => "chatgpt-plan",
        }
    }

    /// The stored OpenAI route read back; an unknown code is the key.
    pub fn from_openai_code(code: &str) -> Self {
        match code {
            "chatgpt-plan" => ClaudeRoute::Plan,
            _ => ClaudeRoute::ApiKey,
        }
    }

    /// As the Google route is stored (#578, ADR-0061): the Gemini key or
    /// the user's Google AI plan.
    pub fn google_code(self) -> &'static str {
        match self {
            ClaudeRoute::ApiKey => "gemini-key",
            ClaudeRoute::Plan => "google-plan",
        }
    }

    /// The stored Google route read back; an unknown code is the key.
    pub fn from_google_code(code: &str) -> Self {
        match code {
            "google-plan" => ClaudeRoute::Plan,
            _ => ClaudeRoute::ApiKey,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_google_route_is_stored_by_its_own_codes() {
        for route in [ClaudeRoute::ApiKey, ClaudeRoute::Plan] {
            assert_eq!(ClaudeRoute::from_google_code(route.google_code()), route);
        }
        assert_eq!(ClaudeRoute::from_google_code("?"), ClaudeRoute::ApiKey);
    }

    #[test]
    fn versions_are_read_from_what_claude_prints() {
        assert_eq!(
            ClaudeCodeVersion::parse("2.1.318 (Claude Code)"),
            Some(ClaudeCodeVersion::new(2, 1, 318))
        );
        assert_eq!(
            ClaudeCodeVersion::parse("claude v2.2.0-beta.3\n"),
            Some(ClaudeCodeVersion::new(2, 2, 0))
        );
        assert_eq!(ClaudeCodeVersion::parse("Claude Code"), None);
        assert_eq!(ClaudeCodeVersion::parse("1.2"), None);
        assert_eq!(ClaudeCodeVersion::parse("1.2.3.4"), None);
        assert_eq!(ClaudeCodeVersion::parse(""), None);
    }

    #[test]
    fn the_route_is_stored_by_code_and_defaults_to_the_key() {
        for route in ClaudeRoute::ALL {
            assert_eq!(ClaudeRoute::from_code(route.code()), route);
        }
        assert_eq!(ClaudeRoute::default(), ClaudeRoute::ApiKey);
        assert_eq!(
            ClaudeRoute::from_code("something-later"),
            ClaudeRoute::ApiKey
        );
    }

    #[test]
    fn a_limit_event_is_read_as_it_comes() {
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_797_785_400);
        let warned = PlanLimit::from_event(
            "allowed_warning",
            Some(0.624),
            Some(1_797_785_400),
            None,
            Some(true),
        )
        .unwrap();
        assert_eq!(warned.status, PlanLimitStatus::Warning);
        assert_eq!(warned.used_percent, Some(62));
        assert_eq!(warned.resets_at, Some(at));
        assert_eq!(warned.usage_credits_on, Some(true));
        assert!(!warned.usage_credits_required);

        let refused = PlanLimit::from_event("rejected", Some(1.7), None, None, None).unwrap();
        assert_eq!(refused.used_percent, Some(100));
        assert_eq!(
            refused.reason(),
            crate::LimitReason::PlanLimit { resets_at: None }
        );
        let credits =
            PlanLimit::from_event("rejected", None, Some(5), Some("credits_required"), None)
                .unwrap();
        assert_eq!(credits.reason(), crate::LimitReason::UsageCreditsRequired);
        // Only a refusal needs credits, and an unknown status says nothing.
        let allowed = PlanLimit::from_event(
            "allowed",
            Some(f64::NAN),
            None,
            Some("credits_required"),
            None,
        )
        .unwrap();
        assert!(!allowed.usage_credits_required);
        assert_eq!(allowed.used_percent, None);
        assert_eq!(
            PlanLimit::from_event("throttled", None, None, None, None),
            None
        );
    }

    #[test]
    fn a_limit_past_its_reset_no_longer_holds() {
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100);
        let limit = PlanLimit::from_event("rejected", None, Some(100), None, None).unwrap();
        assert!(limit.still_holds(at - std::time::Duration::from_secs(1)));
        assert!(!limit.still_holds(at));
        let open = PlanLimit::from_event("rejected", None, None, None, None).unwrap();
        assert!(open.still_holds(at));
    }

    #[test]
    fn both_switches_start_off() {
        assert_eq!(
            ClaudeRouteSwitches::default(),
            ClaudeRouteSwitches {
                to_plan: false,
                to_key: false
            }
        );
        assert_eq!(ClaudeRoute::Plan.other(), ClaudeRoute::ApiKey);
        assert_eq!(ClaudeRoute::ApiKey.other(), ClaudeRoute::Plan);
    }

    #[test]
    fn the_minimum_is_2_1_354() {
        assert!(ClaudeCodeVersion::new(2, 1, 354).is_supported());
        assert!(ClaudeCodeVersion::new(2, 2, 0).is_supported());
        assert!(ClaudeCodeVersion::new(3, 0, 0).is_supported());
        assert!(!ClaudeCodeVersion::new(2, 1, 353).is_supported());
        assert!(!ClaudeCodeVersion::new(1, 9, 999).is_supported());
        assert_eq!(ClaudeCodeVersion::MINIMUM.to_string(), "2.1.354");
    }

    #[test]
    fn only_a_plan_sign_in_draws_from_the_plan() {
        let plan = ["claude.ai", "oauth_token"];
        for code in plan {
            assert!(ClaudeSignIn::from_code(code).is_plan(), "{code}");
        }
        for code in [
            "none",
            "api_key",
            "api_key_helper",
            "third_party",
            "something_new",
        ] {
            assert!(!ClaudeSignIn::from_code(code).is_plan(), "{code}");
        }
        assert_eq!(ClaudeSignIn::from_code("api_key"), ClaudeSignIn::ApiKey);
        assert_eq!(ClaudeSignIn::from_code("x"), ClaudeSignIn::Unknown);
    }
}
