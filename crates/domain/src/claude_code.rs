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
    /// answer (`--permission-prompts`, 2.1.259) and says whether a plan
    /// may bill past its limit (`overageEnabled`, 2.1.295).
    pub const MINIMUM: ClaudeCodeVersion = ClaudeCodeVersion::new(2, 1, 318);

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
}

impl ClaudeCodeFailure {
    pub fn new(kind: ClaudeCodeFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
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
}

/// How Bardo reaches Claude for text (#548, ADR-0060): which route comes
/// first. One setting for every text task, in Settings › API keys under
/// the Claude plan's card.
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_minimum_is_2_1_318() {
        assert!(ClaudeCodeVersion::new(2, 1, 318).is_supported());
        assert!(ClaudeCodeVersion::new(2, 2, 0).is_supported());
        assert!(ClaudeCodeVersion::new(3, 0, 0).is_supported());
        assert!(!ClaudeCodeVersion::new(2, 1, 317).is_supported());
        assert!(!ClaudeCodeVersion::new(1, 9, 999).is_supported());
        assert_eq!(ClaudeCodeVersion::MINIMUM.to_string(), "2.1.318");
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
