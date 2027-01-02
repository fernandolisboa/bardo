use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::SystemTime;

use zeroize::Zeroize;

use crate::{Metered, ProfileId, ProjectId};

/// A service Bardo calls, with the user's own API key (PRD story 1) or,
/// for X, through the network account the user connected (#147): what
/// Costs adds spend up by, and what budgets and rates are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Provider {
    /// Anthropic's Claude API: scripts, titles, descriptions, prompts.
    Claude,
    /// Claude text written from the usage of the user's own Claude plan
    /// (Pro, Max, Ultra) through the Claude Code the user installed and
    /// signed in to (ADR-0060). Bardo neither saves a key for it nor signs
    /// in to it: it finds that program and checks it. Its runs are paid by
    /// the plan's monthly price, not in dollars.
    ClaudePlan,
    /// OpenAI's API with the user's key (#570, ADR-0061): text and web
    /// research when the user chooses it, and pictures once they can
    /// choose a picture model.
    OpenAi,
    /// OpenAI's text written from the usage of the user's ChatGPT plan
    /// (Plus or Pro), through OpenAI's *Sign in with ChatGPT* (#571,
    /// ADR-0061). Bardo signs in to it (Settings › Keys and plans); it has no
    /// key, and its requests are paid by the plan's monthly price. Offered
    /// only while the route is on (on since #590).
    ChatGptPlan,
    /// Narration and the user's voices.
    ElevenLabs,
    /// Google's Gemini API: images (Nano Banana) and video (Gemini Omni
    /// Flash).
    Gemini,
    /// Google's text written from the usage of the user's Google AI plan
    /// (Pro or Ultra), through the Antigravity command line the user
    /// installed and signed in to (#577, ADR-0061). Bardo neither saves a
    /// key for it nor signs in to it: it finds that program and checks it,
    /// and keeps no secret at all. Paid by the plan's monthly price.
    GooglePlan,
    /// Video clips through the models Higgsfield aggregates, paid from
    /// the API's dollar balance.
    Higgsfield,
    /// Video clips through Higgsfield's MCP server, paid from the credits
    /// of the user's higgsfield.ai plan (ADR-0028). Bardo signs in to it
    /// (Settings › Keys and plans); it has no API key.
    HiggsfieldPlan,
    /// Video clips straight from Kling's own API.
    Kling,
    /// Performed takes straight from BytePlus ModelArk (Seedance 2.5 with
    /// its draft mode), staged in the user's own TOS bucket.
    BytePlus,
    /// The decision engine (JEV).
    TypeSafe,
    /// Market research and public video statistics.
    YouTubeData,
    /// Firecrawl's free indexes of primary sources (the Research Index of
    /// papers and the Government Index), looked up for leads before a
    /// dossier's research pass (#670, ADR-0063). Only those lookups are
    /// used, and they cost no credits on any plan, so it has no rates or
    /// budget. Its key is saved in Settings › Keys and plans like any other
    /// (#672); its test is one free lookup.
    Firecrawl,
    /// The X API, billed per post from the credits of the user's own X
    /// developer app. Bardo signs in to it as a network (Settings ›
    /// Networks); it has no API key.
    X,
}

impl Provider {
    /// In the order the settings screen lists them.
    pub const ALL: [Provider; 15] = [
        Provider::Claude,
        Provider::ClaudePlan,
        Provider::OpenAi,
        Provider::ChatGptPlan,
        Provider::ElevenLabs,
        Provider::Gemini,
        Provider::GooglePlan,
        Provider::Higgsfield,
        Provider::HiggsfieldPlan,
        Provider::Kling,
        Provider::BytePlus,
        Provider::TypeSafe,
        Provider::YouTubeData,
        Provider::Firecrawl,
        Provider::X,
    ];

    /// Stable identifier for storage and resource keys. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::ClaudePlan => "claude-plan",
            Provider::OpenAi => "openai",
            Provider::ChatGptPlan => "chatgpt-plan",
            Provider::ElevenLabs => "elevenlabs",
            Provider::Gemini => "gemini",
            Provider::GooglePlan => "google-plan",
            Provider::Higgsfield => "higgsfield",
            Provider::HiggsfieldPlan => "higgsfield-plan",
            Provider::Kling => "kling",
            Provider::BytePlus => "byteplus",
            Provider::TypeSafe => "typesafe",
            Provider::YouTubeData => "youtube-data",
            Provider::Firecrawl => "firecrawl",
            Provider::X => "x",
        }
    }

    /// Whether Bardo calls it with an API key the user saves in Settings ›
    /// API keys. X goes through the connected network account instead,
    /// the Higgsfield plan through its own sign-in, and the Claude plan
    /// through the user's own Claude Code.
    pub fn has_key(self) -> bool {
        !matches!(
            self,
            Provider::X
                | Provider::HiggsfieldPlan
                | Provider::ClaudePlan
                | Provider::ChatGptPlan
                | Provider::GooglePlan
        )
    }

    /// Whether Bardo signs in to it as a provider (a plan's account),
    /// rather than saving a key or connecting a network.
    pub fn signs_in(self) -> bool {
        matches!(self, Provider::HiggsfieldPlan | Provider::ChatGptPlan)
    }

    /// The providers with an API key, in settings order.
    pub fn with_keys() -> impl Iterator<Item = Provider> {
        Provider::ALL
            .into_iter()
            .filter(|provider| provider.has_key())
    }

    /// Whether calls cost money. The YouTube Data API is free within a
    /// daily quota, Firecrawl's index lookups are free (ADR-0063), and the
    /// Claude, ChatGPT and Google AI plans are paid by the month (ADR-0060,
    /// ADR-0061), so none has rates or a budget.
    pub fn is_paid(self) -> bool {
        !matches!(
            self,
            Provider::YouTubeData
                | Provider::Firecrawl
                | Provider::ClaudePlan
                | Provider::ChatGptPlan
                | Provider::GooglePlan
        )
    }

    /// The providers that cost money, in settings order.
    pub fn paid() -> impl Iterator<Item = Provider> {
        Provider::ALL
            .into_iter()
            .filter(|provider| provider.is_paid())
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown provider: {0}")]
pub struct UnknownProvider(pub String);

impl FromStr for Provider {
    type Err = UnknownProvider;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Provider::ALL
            .into_iter()
            .find(|provider| provider.code() == s)
            .ok_or_else(|| UnknownProvider(s.to_owned()))
    }
}

/// Why typed text is not a usable key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum ApiKeyError {
    #[error("the key is empty")]
    Required,
    #[error("the key is too short")]
    TooShort,
    #[error("the key is too long")]
    TooLong,
    /// Spaces, line breaks or characters outside printable ASCII. Keys are
    /// sent in HTTP headers, which allow neither.
    #[error("the key has characters keys never have")]
    InvalidCharacters,
    /// Higgsfield credentials are a key ID and a secret, joined by a colon.
    #[error("expected KEY_ID:KEY_SECRET")]
    NotIdAndSecret,
    /// BytePlus credentials are five fields joined by `|` (the settings
    /// card joins them).
    #[error("expected API_KEY|ACCESS_KEY_ID|SECRET_ACCESS_KEY|BUCKET|REGION")]
    NotBytePlusCredentials,
}

impl ApiKeyError {
    pub const ALL: [ApiKeyError; 6] = [
        ApiKeyError::Required,
        ApiKeyError::TooShort,
        ApiKeyError::TooLong,
        ApiKeyError::InvalidCharacters,
        ApiKeyError::NotIdAndSecret,
        ApiKeyError::NotBytePlusCredentials,
    ];
}

/// A provider API key. Its `Debug` output never shows the key, it has no
/// `Display`, and its memory is wiped when dropped, so the only way to the
/// characters is `expose`, called where the key goes on the wire or into the
/// secret store.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// No provider issues shorter keys; a shorter value is a paste mistake.
    /// The redactor also relies on it: masking very short strings would
    /// mangle ordinary text.
    pub const MIN_CHARS: usize = 8;
    pub const MAX_CHARS: usize = 512;

    /// Validates a key as the user typed or pasted it. Surrounding
    /// whitespace (a pasted line break) is dropped.
    pub fn parse(provider: Provider, input: &str) -> Result<Self, ApiKeyError> {
        let key = input.trim();
        if key.is_empty() {
            return Err(ApiKeyError::Required);
        }
        if !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(ApiKeyError::InvalidCharacters);
        }
        if key.len() < Self::MIN_CHARS {
            return Err(ApiKeyError::TooShort);
        }
        if key.len() > Self::MAX_CHARS {
            return Err(ApiKeyError::TooLong);
        }
        if provider == Provider::Higgsfield {
            match key.split_once(':') {
                Some((id, secret))
                    if !id.is_empty() && !secret.is_empty() && !secret.contains(':') => {}
                _ => return Err(ApiKeyError::NotIdAndSecret),
            }
        }
        if provider == Provider::BytePlus {
            crate::byteplus::check_key(key)?;
        }
        Ok(Self(key.to_owned()))
    }

    /// The access token of a provider Bardo signs in to (`Provider::signs_in`),
    /// passed to its adapter where other providers get their key. OAuth
    /// access tokens can be longer than any key, so only emptiness and
    /// header-safe characters are checked.
    pub fn access_token(token: &str) -> Result<Self, ApiKeyError> {
        if token.is_empty() {
            return Err(ApiKeyError::Required);
        }
        if !token.chars().all(|c| c.is_ascii_graphic()) {
            return Err(ApiKeyError::InvalidCharacters);
        }
        Ok(Self(token.to_owned()))
    }

    /// The key itself. Only for the request header or the secret store.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The last four characters, so the user can tell which key is saved
    /// without the screen showing it.
    pub fn hint(&self) -> String {
        // A BytePlus key ends with its bucket and region: the API key's
        // end tells keys apart.
        let shown = crate::byteplus::secret_parts(&self.0).map_or(self.0.as_str(), |[api, ..]| api);
        let start = shown.len().saturating_sub(4);
        format!("…{}", &shown[start..])
    }

    /// Every string that must never reach a log: the whole key and, for
    /// keys made of parts (`KEY_ID:KEY_SECRET`), each part long enough to
    /// mask safely, since a part can travel alone. Of a BytePlus key, its
    /// three secret fields (not the bucket or region).
    pub fn sensitive_parts(&self) -> Vec<&str> {
        let mut parts = vec![self.0.as_str()];
        if let Some(secrets) = crate::byteplus::secret_parts(&self.0) {
            parts.extend(
                secrets
                    .into_iter()
                    .filter(|part| part.len() >= Self::MIN_CHARS),
            );
            return parts;
        }
        if self.0.contains(':') {
            parts.extend(
                self.0
                    .split(':')
                    .filter(|part| part.len() >= Self::MIN_CHARS),
            );
        }
        parts
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// The secret store failed. Adapters must not put key material in the
/// cause; the app redacts it again before logging anyway.
#[derive(Debug, thiserror::Error)]
#[error("secret store failed: {0}")]
pub struct SecretStoreError(#[from] pub Box<dyn std::error::Error + Send + Sync>);

/// Where provider keys live: the operating system's credential store for
/// the signed-in user (Windows Credential Manager), never files or the
/// database (ADR-0001). Keys belong to a profile, so more profiles can have
/// their own later. Background jobs read keys too, so it is thread-safe.
pub trait SecretStore: Send + Sync {
    fn get(&self, owner: ProfileId, provider: Provider)
    -> Result<Option<ApiKey>, SecretStoreError>;

    /// Saves the key, replacing any earlier one.
    fn set(
        &self,
        owner: ProfileId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError>;

    /// Removes the key. Removing a key that is not there succeeds.
    fn delete(&self, owner: ProfileId, provider: Provider) -> Result<(), SecretStoreError>;

    /// A project's own key for a provider (#343), kept apart from the
    /// profile's.
    fn project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError>;

    /// Saves a project's key, replacing any earlier one.
    fn set_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError>;

    /// Removes a project's key. Removing a key that is not there succeeds.
    fn delete_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<(), SecretStoreError>;
}

impl<T: SecretStore + ?Sized> SecretStore for Arc<T> {
    fn get(
        &self,
        owner: ProfileId,
        provider: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError> {
        (**self).get(owner, provider)
    }

    fn set(
        &self,
        owner: ProfileId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError> {
        (**self).set(owner, provider, key)
    }

    fn delete(&self, owner: ProfileId, provider: Provider) -> Result<(), SecretStoreError> {
        (**self).delete(owner, provider)
    }

    fn project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError> {
        (**self).project_key(owner, project, provider)
    }

    fn set_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError> {
        (**self).set_project_key(owner, project, provider, key)
    }

    fn delete_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<(), SecretStoreError> {
        (**self).delete_project_key(owner, project, provider)
    }
}

/// What a provider said about a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCheckOutcome {
    /// The provider accepted the key.
    Valid,
    /// Wrong, revoked or expired key.
    Rejected,
    /// The key is genuine but may not do what Bardo needs (missing
    /// permission, API not enabled for the project, IP restriction).
    NotAllowed,
    /// The key is genuine but a rate limit, quota or credit balance stops it
    /// right now.
    LimitReached,
    /// The provider is failing on its side.
    ProviderDown,
    /// No answer: offline, DNS, TLS, proxy or timeout.
    Unreachable,
    /// An answer this check does not understand.
    Unexpected,
}

impl KeyCheckOutcome {
    pub const ALL: [KeyCheckOutcome; 7] = [
        KeyCheckOutcome::Valid,
        KeyCheckOutcome::Rejected,
        KeyCheckOutcome::NotAllowed,
        KeyCheckOutcome::LimitReached,
        KeyCheckOutcome::ProviderDown,
        KeyCheckOutcome::Unreachable,
        KeyCheckOutcome::Unexpected,
    ];

    /// Stable identifier for resource keys and logs.
    pub fn code(self) -> &'static str {
        match self {
            KeyCheckOutcome::Valid => "valid",
            KeyCheckOutcome::Rejected => "rejected",
            KeyCheckOutcome::NotAllowed => "not_allowed",
            KeyCheckOutcome::LimitReached => "limit_reached",
            KeyCheckOutcome::ProviderDown => "provider_down",
            KeyCheckOutcome::Unreachable => "unreachable",
            KeyCheckOutcome::Unexpected => "unexpected",
        }
    }
}

/// The result of testing a key with a cheap authenticated call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCheck {
    pub outcome: KeyCheckOutcome,
    /// The provider's own message or the network error, in English, for the
    /// user and the log. Callers redact it before showing it.
    pub detail: Option<String>,
}

impl KeyCheck {
    pub fn new(outcome: KeyCheckOutcome, detail: Option<String>) -> Self {
        Self { outcome, detail }
    }
}

/// Why a provider call returned no result. The same causes a key check
/// tells apart, minus success, plus the two only a real call meets: a lost
/// answer and a declined request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderFailureKind {
    /// Wrong, revoked or expired key.
    Rejected,
    /// The key may not do this (missing permission, API not enabled).
    NotAllowed,
    /// A rate limit, quota or credit balance stops the call right now.
    LimitReached,
    /// The provider is failing on its side.
    ProviderDown,
    /// No answer, and asking again is safe: the request never left
    /// (offline, DNS, a refused connection, TLS, a proxy), or it was a call
    /// the provider does not bill (a read, a status check) that timed out.
    /// Clip and take submissions still report every lost connection this
    /// way and guard against paying twice by their own means (a saved
    /// request id, a note of what was sent).
    Unreachable,
    /// A paid request was sent and its answer never came: a timeout, a
    /// dropped connection, or a gateway that gave up on the provider. The
    /// provider may have done the work and billed it, so the call is not
    /// made again unless the user asks.
    AnswerLost,
    /// An answer the adapter does not understand.
    Unexpected,
    /// The provider's safety rules declined the request. Not a key
    /// problem; key checks never see it.
    Declined,
    /// The model asked for does not read with this voice: another voice or
    /// another model would.
    VoiceNotTaken,
}

/// A failed provider call.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?}: {detail}")]
pub struct ProviderFailure {
    pub kind: ProviderFailureKind,
    /// The provider's own message or the network error, in English, for
    /// logs and the jobs panel. Callers redact it before showing it.
    pub detail: String,
    /// What the call used although it gave no result, when the provider's
    /// answer says: an answer cut at the token limit is billed in full.
    /// Boxed, so a result that carries a failure stays small.
    pub billed: Option<Box<BilledUse>>,
    /// What other calls made for the same request billed, each under its
    /// own model (#575): a Google narration whose reading was heard and
    /// did not match its text bills the voice and the transcriber.
    pub also_billed: Vec<BilledUse>,
    /// Who failed the call, when it is not the provider the call was
    /// planned for: the Claude plan, for a text request the Claude route
    /// sent there (ADR-0060). Costs records what it billed under it.
    pub provider: Option<Provider>,
    /// Which limit stopped the call, when the provider's answer tells
    /// (#549): only with [`ProviderFailureKind::LimitReached`], and only
    /// from the Claude routes so far.
    pub limit: Option<LimitReason>,
}

/// Which limit stopped a call (#549, ADR-0060). The Claude route acts on
/// it: a rate limit passes by itself, used-up API credits may move the
/// request to the Claude plan, and a plan limit may move it to the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LimitReason {
    /// The API's rate limit (`rate_limit_error`, a 429): it passes by
    /// itself and never switches routes.
    RateLimit,
    /// The API key's credit balance is used up (`billing_error`, a
    /// credit-balance message).
    CreditsUsedUp,
    /// The Claude plan's usage limit is reached, until `resets_at` when
    /// Claude Code says.
    PlanLimit { resets_at: Option<SystemTime> },
    /// The plan's included usage is gone until the user buys usage
    /// credits in their Claude account (`credits_required`): no reset
    /// brings it back.
    UsageCreditsRequired,
    /// The ChatGPT plan refused a part of the request the API key takes
    /// (#572), such as JSON by schema, or the Claude plan cannot answer as
    /// it is installed (JSON through a `claude.cmd`): the request goes to the key under
    /// the rules of a plan limit, by the switch or the user's click.
    PlanCannotTake,
}

impl LimitReason {
    /// Whether it is the plan that cannot pay (or cannot take the request).
    pub fn is_plan(self) -> bool {
        matches!(
            self,
            LimitReason::PlanLimit { .. }
                | LimitReason::UsageCreditsRequired
                | LimitReason::PlanCannotTake
        )
    }
}

/// What a provider's answer says a call used, and so billed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilledUse {
    /// The model that answered, as the provider named it.
    pub model: String,
    pub usage: Metered,
}

impl ProviderFailure {
    pub fn new(kind: ProviderFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
            billed: None,
            also_billed: Vec::new(),
            provider: None,
            limit: None,
        }
    }

    /// The same failure, stopped by `reason`.
    pub fn limited(mut self, reason: LimitReason) -> Self {
        self.limit = Some(reason);
        self
    }

    /// Whether the provider refused the request before doing any of it:
    /// a limit with its reason and nothing billed. Only such a request
    /// may be sent on the other Claude route (#549).
    pub fn refused_unbilled(&self) -> bool {
        self.kind == ProviderFailureKind::LimitReached && self.billed.is_none()
    }

    /// The same failure, as `provider`'s.
    pub fn by(mut self, provider: Provider) -> Self {
        self.provider = Some(provider);
        self
    }

    /// The same failure, after another call for the same request billed
    /// `usage` under `model`.
    pub fn billed_too(mut self, model: impl Into<String>, usage: Metered) -> Self {
        self.also_billed.push(BilledUse {
            model: model.into(),
            usage,
        });
        self
    }

    /// The failure of a call whose answer reported what it used.
    pub fn billed(mut self, model: impl Into<String>, usage: Metered) -> Self {
        self.billed = Some(Box::new(BilledUse {
            model: model.into(),
            usage,
        }));
        self
    }
}

/// Tests keys against the providers. Calls the network and blocks, so the
/// app runs it off the UI thread.
pub trait KeyChecker: Send + Sync {
    fn check(&self, provider: Provider, key: &ApiKey) -> KeyCheck;
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "sk-ant-api03-abcdefghijklmnop";

    #[test]
    fn provider_codes_round_trip() {
        for provider in Provider::ALL {
            assert_eq!(provider.code().parse::<Provider>(), Ok(provider));
        }
        assert!("chatgpt".parse::<Provider>().is_err());
        assert_eq!("openai".parse(), Ok(Provider::OpenAi));
    }

    #[test]
    fn x_is_paid_per_post_without_an_api_key() {
        assert!(Provider::X.is_paid());
        assert!(!Provider::X.has_key());
        assert!(Provider::paid().any(|provider| provider == Provider::X));
        assert_eq!(
            Provider::with_keys().collect::<Vec<_>>(),
            [
                Provider::Claude,
                Provider::OpenAi,
                Provider::ElevenLabs,
                Provider::Gemini,
                Provider::Higgsfield,
                Provider::Kling,
                Provider::BytePlus,
                Provider::TypeSafe,
                Provider::YouTubeData,
                Provider::Firecrawl
            ]
        );
    }

    #[test]
    fn the_higgsfield_plan_signs_in_and_is_paid_without_an_api_key() {
        assert!(Provider::HiggsfieldPlan.signs_in());
        assert!(!Provider::HiggsfieldPlan.has_key());
        assert!(Provider::HiggsfieldPlan.is_paid());
        assert!(!Provider::Higgsfield.signs_in());
        assert_eq!(Provider::HiggsfieldPlan.code(), "higgsfield-plan");
    }

    #[test]
    fn the_claude_plan_has_no_key_no_sign_in_and_no_dollar_price() {
        assert!(!Provider::ClaudePlan.has_key());
        assert!(!Provider::ClaudePlan.signs_in());
        assert!(!Provider::ClaudePlan.is_paid());
        assert_eq!(Provider::ClaudePlan.code(), "claude-plan");
        assert_eq!("claude-plan".parse(), Ok(Provider::ClaudePlan));
        assert!(!Provider::ChatGptPlan.has_key());
        assert!(Provider::ChatGptPlan.signs_in());
        assert!(!Provider::ChatGptPlan.is_paid());
        assert_eq!(Provider::ChatGptPlan.code(), "chatgpt-plan");
        assert_eq!("chatgpt-plan".parse(), Ok(Provider::ChatGptPlan));
        assert!(Provider::with_keys().all(|provider| provider != Provider::ClaudePlan));
        assert!(!Provider::GooglePlan.has_key());
        assert!(!Provider::GooglePlan.signs_in());
        assert!(!Provider::GooglePlan.is_paid());
        assert_eq!(Provider::GooglePlan.code(), "google-plan");
        assert_eq!("google-plan".parse(), Ok(Provider::GooglePlan));
    }

    #[test]
    fn an_access_token_may_be_longer_than_any_key_but_stays_header_safe() {
        let long = "e".repeat(1_500);
        assert_eq!(ApiKey::access_token(&long).unwrap().expose(), long);
        assert_eq!(ApiKey::access_token(""), Err(ApiKeyError::Required));
        assert_eq!(
            ApiKey::access_token("a b"),
            Err(ApiKeyError::InvalidCharacters)
        );
    }

    #[test]
    fn a_pasted_key_loses_surrounding_whitespace() {
        let key = ApiKey::parse(Provider::Claude, &format!("  {KEY}\r\n")).unwrap();
        assert_eq!(key.expose(), KEY);
    }

    #[test]
    fn empty_and_blank_keys_are_required() {
        for input in ["", "   ", "\n"] {
            assert_eq!(
                ApiKey::parse(Provider::Claude, input),
                Err(ApiKeyError::Required)
            );
        }
    }

    #[test]
    fn inner_spaces_and_non_ascii_are_rejected() {
        for input in ["sk-ant abcdefgh", "sk-ant\tabcdefgh", "sk-ant-ábcdefgh"] {
            assert_eq!(
                ApiKey::parse(Provider::Claude, input),
                Err(ApiKeyError::InvalidCharacters),
                "{input:?}"
            );
        }
    }

    #[test]
    fn length_limits() {
        let short = "x".repeat(ApiKey::MIN_CHARS - 1);
        assert_eq!(
            ApiKey::parse(Provider::Gemini, &short),
            Err(ApiKeyError::TooShort)
        );
        assert!(ApiKey::parse(Provider::Gemini, &"x".repeat(ApiKey::MIN_CHARS)).is_ok());
        assert!(ApiKey::parse(Provider::Gemini, &"x".repeat(ApiKey::MAX_CHARS)).is_ok());
        assert_eq!(
            ApiKey::parse(Provider::Gemini, &"x".repeat(ApiKey::MAX_CHARS + 1)),
            Err(ApiKeyError::TooLong)
        );
    }

    #[test]
    fn higgsfield_needs_an_id_and_a_secret() {
        assert!(ApiKey::parse(Provider::Higgsfield, "key-id-1:secret-abc").is_ok());
        for input in ["only-a-secret", ":secret-abc", "key-id-1:", "a:b:c-defgh"] {
            assert_eq!(
                ApiKey::parse(Provider::Higgsfield, input),
                Err(ApiKeyError::NotIdAndSecret),
                "{input}"
            );
        }
        // Other providers do not care about colons.
        assert!(ApiKey::parse(Provider::Claude, "a:b:c-defgh").is_ok());
    }

    #[test]
    fn debug_output_never_shows_the_key() {
        let key = ApiKey::parse(Provider::Claude, KEY).unwrap();
        let shown = format!("{key:?} {:?}", Some(&key));
        assert!(!shown.contains(KEY), "{shown}");
        assert!(shown.contains("redacted"), "{shown}");
    }

    #[test]
    fn hint_shows_only_the_last_four_characters() {
        let key = ApiKey::parse(Provider::Claude, KEY).unwrap();
        assert_eq!(key.hint(), "…mnop");
    }

    #[test]
    fn sensitive_parts_include_each_long_part_of_a_compound_key() {
        let key = ApiKey::parse(Provider::Higgsfield, "id-12345:secret-67890").unwrap();
        assert_eq!(
            key.sensitive_parts(),
            ["id-12345:secret-67890", "id-12345", "secret-67890"]
        );
        let short_id = ApiKey::parse(Provider::Higgsfield, "id:secret-67890").unwrap();
        assert_eq!(
            short_id.sensitive_parts(),
            ["id:secret-67890", "secret-67890"]
        );
        let plain = ApiKey::parse(Provider::Claude, KEY).unwrap();
        assert_eq!(plain.sensitive_parts(), [KEY]);
    }
}
