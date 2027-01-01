//! Plans Bardo signs in to instead of saving a key (ADR-0028): the
//! Higgsfield plan, whose credits pay for clips through Higgsfield's MCP
//! server, and the ChatGPT plan (#571, ADR-0061), whose usage pays for
//! OpenAI's text through *Sign in with ChatGPT*. The ChatGPT plan is behind
//! [`CHATGPT_PLAN_ROUTE_ON`], on since #590.
//!
//! Signing in waits for the user, so like a network's sign-in it is not a
//! job: each step is prepared here, run on a background thread and handed
//! back. It has one step more than a network's: Bardo registers itself as
//! a client first (dynamic client registration), which calls the provider,
//! so the consent address is only known once that ran.
//!
//! The client id and the tokens go only to the secret store and the
//! redactor. A refresh the provider refuses marks the plan "sign in
//! again" for the rest of the session instead of failing each clip.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_domain::{
    ApiKey, ConnectionSecrets, ConsentAnswer, ConsentCallback, ConsentError, ConsentPages,
    ConsentReceiver, PlanAccount, PlanConsentRequest, PlanSession, PlanSignIn, ProfileId, Provider,
    Redactor, SecretStoreError, SignInContext, SignInFailure, SignInFailureKind, TokenSet,
    TokenSetTooLarge,
};

/// Whether this build offers the ChatGPT plan (#571, ADR-0061 decision 4).
///
/// On since #590. Off, the route is still built and tested, but no adapter
/// for it is made, so its card is drawn nowhere, `Provider::ChatGptPlan` is
/// offered nowhere, no tour step or guide link points to it, and Bardo
/// never opens or contacts OpenAI's sign-in. A constant in the code, not a
/// setting or a value in any file a user can edit: turning it off again is
/// a change to this line, should OpenAI's terms stop covering Bardo.
pub const CHATGPT_PLAN_ROUTE_ON: bool = true;

use crate::connections::CONSENT_TIMEOUT;
use crate::{Bardo, KeyState, Text};

/// How long before it expires an access token is renewed. A clip asks for
/// the token on every step; renewing well ahead leaves room to try again
/// when a renewal fails while the token still works.
const RENEW_AHEAD: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    /// Bardo does not sign in to this provider.
    #[error("{0:?} has no sign-in")]
    NotOffered(Provider),
    #[error("the plan is not signed in")]
    NotConnected(Provider),
    /// The provider refused a refresh; signing in again fixes it.
    #[error("the plan needs to sign in again")]
    ReconnectNeeded(Provider),
    #[error(transparent)]
    Consent(#[from] ConsentError),
    /// A call to the provider failed. The detail is already redacted.
    #[error("{1}")]
    SignIn(Provider, SignInFailure),
    #[error(transparent)]
    TooLarge(#[from] TokenSetTooLarge),
    #[error(transparent)]
    Store(SecretStoreError),
    /// Bardo forgot the sign-in but the provider could not be told: the
    /// user can remove Bardo in the provider's own settings.
    #[error("the provider could not be told: {1}")]
    NotRevoked(Provider, SignInFailure),
    /// The sign-in did not grant what the plan needs (the ChatGPT plan's
    /// use): kept nothing, or the check found it missing.
    #[error("the sign-in did not grant the plan's use")]
    PlanNotGranted(Provider),
}

impl PlanError {
    /// What the settings screen says.
    pub fn message(&self) -> Text {
        match self {
            PlanError::NotOffered(_) => Text::PlanNotOffered,
            PlanError::NotConnected(_) => Text::PlanNotSignedIn,
            PlanError::ReconnectNeeded(_) => Text::PlanSignInAgainHint,
            PlanError::Consent(ConsentError::Denied(_)) => Text::PlanDenied,
            PlanError::Consent(ConsentError::TimedOut) => Text::PlanTimedOut,
            PlanError::Consent(ConsentError::Cancelled) => Text::PlanCancelled,
            PlanError::Consent(ConsentError::Listen(_)) => Text::PlanListenFailed,
            PlanError::Consent(ConsentError::PortInUse(_)) => Text::PlanPortInUse,
            PlanError::SignIn(_, failure) => Text::PlanFailure(failure.kind),
            PlanError::TooLarge(_) => Text::PlanTokensTooLarge,
            PlanError::Store(_) => Text::PlanStoreFailed,
            PlanError::PlanNotGranted(_) => Text::PlanNotGranted,
            PlanError::NotRevoked(..) => Text::PlanNotRevoked,
        }
    }

    /// Whether trying again later may work: no answer, or the provider
    /// failing or busy on its side.
    pub(crate) fn is_transient(&self) -> bool {
        matches!(
            self,
            PlanError::SignIn(
                _,
                SignInFailure {
                    kind: SignInFailureKind::Unreachable
                        | SignInFailureKind::NetworkDown
                        | SignInFailureKind::LimitReached,
                    ..
                }
            )
        )
    }
}

/// Whether the profile is signed in to a plan, as far as the app knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanState {
    NotConnected,
    Connected,
    /// The provider refused to renew the sign-in.
    ReconnectNeeded,
    /// The secret store could not be read at startup.
    Unreadable,
}

/// One plan's card in Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStatus {
    pub provider: Provider,
    pub state: PlanState,
    /// The plan and its credits as last read in this session.
    pub account: Option<PlanAccount>,
    /// A sign-in waits for the browser.
    pub connecting: bool,
    /// Whether Bardo may use the plan while it works on its own, for a
    /// plan whose terms ask for that consent (the ChatGPT plan); `None`
    /// for the others.
    pub on_its_own: Option<bool>,
}

/// The OpenAI route as Settings › AI shows it (#572, ADR-0061 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenAiRouteView {
    /// Which way OpenAI's text goes first.
    pub first: bardo_domain::ClaudeRoute,
    pub switches: bardo_domain::ClaudeRouteSwitches,
    /// The ChatGPT plan is signed in, so it can come first or take over.
    pub plan_ready: bool,
    /// An OpenAI key is saved, so it can take over from the plan.
    pub key_saved: bool,
}

/// Why the OpenAI route did not change.
#[derive(Debug, thiserror::Error)]
pub enum OpenAiRouteError {
    /// This build does not offer the ChatGPT plan.
    #[error("the ChatGPT plan is not offered")]
    NotOffered,
    /// The plan comes first only once it is signed in.
    #[error("the ChatGPT plan is not signed in")]
    PlanNotReady,
    #[error(transparent)]
    NotSaved(bardo_domain::RepositoryError),
}

impl OpenAiRouteError {
    /// What Settings says.
    pub fn message(&self) -> Text {
        match self {
            OpenAiRouteError::NotOffered => Text::PlanNotOffered,
            OpenAiRouteError::PlanNotReady => Text::OpenAiRoutePlanNeedsSignIn,
            OpenAiRouteError::NotSaved(_) => Text::ClaudeRouteNotSaved,
        }
    }
}

/// Everything that touches a plan's tokens, shared with the clip jobs: it
/// reads and writes the secret store and refreshes.
#[derive(Clone)]
pub(crate) struct PlanSessions {
    owner: ProfileId,
    secrets: Arc<dyn ConnectionSecrets>,
    sign_ins: Arc<[Arc<dyn PlanSignIn>]>,
    redactor: Redactor,
    /// One refresh at a time, so two clips never spend the same refresh
    /// token (a provider that rotates it would refuse the second).
    refreshing: Arc<Mutex<()>>,
    /// Plans whose refresh the provider refused in this session.
    reconnect: Arc<Mutex<HashSet<Provider>>>,
    /// Plans whose access token the provider refused although it had not
    /// expired: the next use renews it first.
    refused: Arc<Mutex<HashSet<Provider>>>,
    /// Renewed sign-ins the secret store would not save: used for the rest
    /// of the session (the refresh token they replace may no longer work)
    /// and saved again on the next renewal.
    unsaved: Arc<Mutex<HashMap<Provider, PlanSession>>>,
}

/// Locks a mutex even after a panic elsewhere: the sets it guards stay
/// consistent.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl PlanSessions {
    fn sign_in(&self, provider: Provider) -> Result<Arc<dyn PlanSignIn>, PlanError> {
        self.sign_ins
            .iter()
            .find(|sign_in| sign_in.provider() == provider)
            .cloned()
            .ok_or(PlanError::NotOffered(provider))
    }

    fn store_failure(&self, action: &str, error: SecretStoreError) -> PlanError {
        let cause = self.redactor.redact(&error.0.to_string());
        tracing::warn!(error = %cause, "could not {action} in the secret store");
        PlanError::Store(SecretStoreError(cause.into()))
    }

    /// A call's failure, with every known secret masked, logged.
    fn sign_in_failure(&self, provider: Provider, failure: SignInFailure) -> PlanError {
        let failure = SignInFailure::new(failure.kind, self.redactor.redact(&failure.detail));
        tracing::warn!(
            provider = provider.code(),
            kind = ?failure.kind,
            detail = %failure.detail,
            "plan sign-in call failed"
        );
        PlanError::SignIn(provider, failure)
    }

    /// The stored session (or a renewed one not saved yet), masked from
    /// then on.
    fn session(&self, provider: Provider) -> Result<Option<PlanSession>, PlanError> {
        if let Some(session) = lock(&self.unsaved).get(&provider) {
            return Ok(Some(session.clone()));
        }
        let session = self
            .secrets
            .plan_session(self.owner, provider)
            .map_err(|error| self.store_failure("read the plan's sign-in", error))?;
        if let Some(session) = &session {
            self.redactor.add_parts(&session.sensitive_parts());
        }
        Ok(session)
    }

    fn needs_reconnect(&self, provider: Provider) -> bool {
        lock(&self.reconnect).contains(&provider)
    }

    fn set_reconnect(&self, provider: Provider, needed: bool) {
        let mut reconnect = lock(&self.reconnect);
        if needed {
            reconnect.insert(provider);
        } else {
            reconnect.remove(&provider);
        }
    }

    /// The provider refused the access token (HTTP 401) before it expired:
    /// the next `access_token` renews it whatever its expiry says.
    pub(crate) fn renew(&self, provider: Provider) {
        tracing::info!(
            provider = provider.code(),
            "plan refused its access token; renewing it"
        );
        lock(&self.refused).insert(provider);
    }

    /// This computer's id for a provider that asks for one: made at the
    /// first sign-in and kept from then on, sign-outs included.
    fn host_id(&self, provider: Provider) -> Result<String, PlanError> {
        let stored = self
            .secrets
            .plan_host_id(provider)
            .map_err(|error| self.store_failure("read this computer's id", error))?;
        if let Some(id) = stored.filter(|id| is_host_id(id)) {
            return Ok(id);
        }
        let id = format!("bardo-{}", uuid::Uuid::new_v4().simple());
        self.secrets
            .set_plan_host_id(provider, &id)
            .map_err(|error| self.store_failure("save this computer's id", error))?;
        Ok(id)
    }

    /// Whether the session still has what the plan needs, for a plan that
    /// says what it needs (`PlanSignIn::required_scopes`).
    fn granted(&self, sign_in: &dyn PlanSignIn, session: &PlanSession) -> bool {
        sign_in
            .required_scopes()
            .iter()
            .all(|needed| session.scopes().iter().any(|scope| scope == needed))
    }

    /// The access token as a key the clip adapter sends, fresh: refreshed
    /// first when it expires within `RENEW_AHEAD`. A refused
    /// refresh marks the plan "sign in again". Blocks on the provider when
    /// refreshing.
    pub(crate) fn access_token(&self, provider: Provider) -> Result<ApiKey, PlanError> {
        let _one_at_a_time = lock(&self.refreshing);
        if self.needs_reconnect(provider) {
            return Err(PlanError::ReconnectNeeded(provider));
        }
        let session = self
            .session(provider)?
            .ok_or(PlanError::NotConnected(provider))?;
        let tokens = session.tokens();
        let now = bardo_domain::now();
        // A token the provider refused is renewed once; a renewal that
        // fails leaves it refused, and the caller's next call says so.
        let refused = lock(&self.refused).remove(&provider);
        if !refused && !tokens.needs_refresh_within(now, RENEW_AHEAD) {
            return self.key(provider, tokens);
        }
        let refused_refresh = |failure: SignInFailure| {
            // A client the provider no longer knows cannot sign in again:
            // the sign-in is forgotten, so the next one starts as a first.
            // A refused token keeps it, to name it at the next sign-in.
            if failure.kind == SignInFailureKind::ClientRejected
                && let Err(error) = self.secrets.delete_plan_session(self.owner, provider)
            {
                let _ = self.store_failure("delete the plan's sign-in", error);
            }
            let _ = self.sign_in_failure(provider, failure);
            self.set_reconnect(provider, true);
            Err(PlanError::ReconnectNeeded(provider))
        };
        let Some(refresh_token) = tokens.refresh_token() else {
            if !refused && !tokens.needs_refresh(now) {
                return self.key(provider, tokens);
            }
            return refused_refresh(SignInFailure::new(
                SignInFailureKind::Refused,
                "the sign-in expired and has no refresh token",
            ));
        };
        let sign_in = self.sign_in(provider)?;
        match sign_in.refresh(session.client_id(), refresh_token) {
            Ok(grant) => {
                let fresh = tokens.refreshed(&grant, now);
                self.redactor.add_parts(&fresh.sensitive_parts());
                let renewed = session.renewed(fresh, &grant.scopes);
                renewed.encode()?;
                match self
                    .secrets
                    .set_plan_session(self.owner, provider, &renewed)
                {
                    Ok(()) => {
                        lock(&self.unsaved).remove(&provider);
                    }
                    // The provider may have retired the old refresh token:
                    // the new one is kept in memory rather than lost.
                    Err(error) => {
                        let _ = self.store_failure("save the plan's renewed sign-in", error);
                        lock(&self.unsaved).insert(provider, renewed.clone());
                    }
                }
                tracing::info!(provider = provider.code(), "refreshed plan tokens");
                self.key(provider, renewed.tokens())
            }
            Err(failure)
                if matches!(
                    failure.kind,
                    SignInFailureKind::Refused | SignInFailureKind::ClientRejected
                ) =>
            {
                refused_refresh(failure)
            }
            // Still valid for a while: renewing early failed, so the next
            // use tries again.
            Err(failure) if !refused && !tokens.needs_refresh(now) => {
                let _ = self.sign_in_failure(provider, failure);
                self.key(provider, tokens)
            }
            Err(failure) => Err(self.sign_in_failure(provider, failure)),
        }
    }

    /// Whether Bardo signs in to `provider` in this build.
    pub(crate) fn offers(&self, provider: Provider) -> bool {
        self.sign_in(provider).is_ok()
    }

    /// Whether a sign-in to the plan is kept and usable as far as this
    /// session knows: not refused for good, and with the plan's scopes.
    pub(crate) fn signed_in(&self, provider: Provider) -> bool {
        if self.needs_reconnect(provider) {
            return false;
        }
        let Ok(sign_in) = self.sign_in(provider) else {
            return false;
        };
        self.session(provider)
            .ok()
            .flatten()
            .is_some_and(|session| self.granted(&*sign_in, &session))
    }

    /// The access token a plan request is sent with (#572): fresh, as
    /// [`Self::access_token`] gives it, from a sign-in that still has what
    /// the plan needs. One without the plan's scopes cannot get them by a
    /// refresh: the plan reads "sign in again" at once.
    pub(crate) fn plan_token(&self, provider: Provider) -> Result<ApiKey, PlanError> {
        let sign_in = self.sign_in(provider)?;
        if let Some(session) = self.session(provider)?
            && !self.granted(&*sign_in, &session)
        {
            self.set_reconnect(provider, true);
            return Err(PlanError::PlanNotGranted(provider));
        }
        self.access_token(provider)
    }

    /// The provider refused the plan's sign-in again after a renewal: the
    /// card turns to *Sign in again* for the rest of the session (#572).
    pub(crate) fn sign_in_again(&self, provider: Provider) {
        tracing::info!(
            provider = provider.code(),
            "plan refused its renewed sign-in; it needs a new one"
        );
        self.set_reconnect(provider, true);
    }

    /// Sessions over `secrets` and `sign_ins`, for the route's tests.
    #[cfg(test)]
    pub(crate) fn for_tests(
        owner: ProfileId,
        secrets: Arc<dyn ConnectionSecrets>,
        sign_ins: Vec<Arc<dyn PlanSignIn>>,
    ) -> Self {
        Self {
            owner,
            secrets,
            sign_ins: sign_ins.into(),
            redactor: Redactor::new(),
            refreshing: Arc::default(),
            reconnect: Arc::default(),
            refused: Arc::default(),
            unsaved: Arc::default(),
        }
    }

    fn key(&self, provider: Provider, tokens: &TokenSet) -> Result<ApiKey, PlanError> {
        ApiKey::access_token(tokens.access_token()).map_err(|_| {
            self.sign_in_failure(
                provider,
                SignInFailure::new(
                    SignInFailureKind::Unexpected,
                    "the access token has characters a header cannot carry",
                ),
            )
        })
    }

    /// Keeps a new sign-in, replacing any earlier one, unless `cancelled`
    /// is set by then. Waits for a refresh under way, so the refresh
    /// cannot write the old sign-in over it.
    fn keep(
        &self,
        provider: Provider,
        session: &PlanSession,
        cancelled: &AtomicBool,
    ) -> Result<(), PlanError> {
        session.encode()?;
        let _one_at_a_time = lock(&self.refreshing);
        if cancelled.load(Ordering::SeqCst) {
            return Err(ConsentError::Cancelled.into());
        }
        self.secrets
            .set_plan_session(self.owner, provider, session)
            .map_err(|error| self.store_failure("save the plan's sign-in", error))?;
        self.reset(provider);
        tracing::info!(provider = provider.code(), "signed in to the plan");
        Ok(())
    }

    /// Forgets the sign-in, and gives what it was, for the revocation.
    /// Waits for a refresh under way, so the refresh cannot save it again.
    fn forget(&self, provider: Provider) -> Result<Option<PlanSession>, PlanError> {
        let _one_at_a_time = lock(&self.refreshing);
        // Read through `session`, so its tokens are masked in whatever the
        // revocation reports.
        let earlier = self.session(provider).ok().flatten();
        self.secrets
            .delete_plan_session(self.owner, provider)
            .map_err(|error| self.store_failure("delete the plan's sign-in", error))?;
        self.reset(provider);
        tracing::info!(provider = provider.code(), "signed out of the plan");
        Ok(earlier)
    }

    /// Clears what this session learned about the earlier sign-in.
    fn reset(&self, provider: Provider) {
        self.set_reconnect(provider, false);
        lock(&self.refused).remove(&provider);
        lock(&self.unsaved).remove(&provider);
    }
}

/// A sign-in in progress for `Bardo`'s view.
struct Attempt {
    generation: u64,
    cancel: Arc<AtomicBool>,
}

/// What `Bardo` holds for plans.
pub(crate) struct PlanBook {
    sessions: PlanSessions,
    consent: Arc<dyn ConsentReceiver>,
    states: HashMap<Provider, PlanState>,
    accounts: HashMap<Provider, PlanAccount>,
    attempts: HashMap<Provider, Attempt>,
    generations: u64,
}

impl PlanBook {
    /// Reads which plans are signed in and teaches the redactor their
    /// tokens. A store that cannot be read shows the plan as unreadable.
    pub(crate) fn load(
        owner: ProfileId,
        secrets: Arc<dyn ConnectionSecrets>,
        sign_ins: Vec<Arc<dyn PlanSignIn>>,
        consent: Arc<dyn ConsentReceiver>,
        redactor: Redactor,
    ) -> Self {
        let sessions = PlanSessions {
            owner,
            secrets,
            sign_ins: sign_ins.into(),
            redactor,
            refreshing: Arc::default(),
            reconnect: Arc::default(),
            refused: Arc::default(),
            unsaved: Arc::default(),
        };
        let states = sessions
            .sign_ins
            .iter()
            .map(|sign_in| {
                let provider = sign_in.provider();
                let state = match sessions.session(provider) {
                    Ok(Some(_)) => PlanState::Connected,
                    Ok(None) => PlanState::NotConnected,
                    Err(_) => PlanState::Unreadable,
                };
                (provider, state)
            })
            .collect();
        Self {
            sessions,
            consent,
            states,
            accounts: HashMap::new(),
            attempts: HashMap::new(),
            generations: 0,
        }
    }

    /// The token side, for the clip jobs.
    pub(crate) fn sessions(&self) -> &PlanSessions {
        &self.sessions
    }

    fn state(&self, provider: Provider) -> PlanState {
        if self.sessions.needs_reconnect(provider) {
            return PlanState::ReconnectNeeded;
        }
        self.states
            .get(&provider)
            .copied()
            .unwrap_or(PlanState::NotConnected)
    }

    /// What the plan stands for where features ask for a key: signed in
    /// is a saved key (its hint the plan's name), signed out or refused is
    /// none.
    pub(crate) fn key_state(&self, provider: Provider) -> KeyState {
        match self.state(provider) {
            PlanState::Connected => KeyState::Saved {
                hint: self
                    .accounts
                    .get(&provider)
                    .map(|account| account.plan.clone())
                    .unwrap_or_default(),
            },
            PlanState::NotConnected | PlanState::ReconnectNeeded => KeyState::NotSet,
            PlanState::Unreadable => KeyState::Unreadable,
        }
    }
}

/// A plan sign-in ready to start. `register` calls the provider and blocks,
/// so the UI runs it on a background thread, opens the consent page it
/// gives in the browser, runs the consent's `run` on a background thread
/// too and hands the result to `Bardo::record_plan_connect`.
pub struct PlanConnect {
    provider: Provider,
    generation: u64,
    callback: Box<dyn ConsentCallback>,
    sign_in: Arc<dyn PlanSignIn>,
    sessions: PlanSessions,
    cancel: Arc<AtomicBool>,
    pages: ConsentPages,
    timeout: Duration,
}

impl std::fmt::Debug for PlanConnect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanConnect")
            .field("provider", &self.provider)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

impl PlanConnect {
    pub fn provider(&self) -> Provider {
        self.provider
    }

    /// Registers Bardo as a client that returns to the listener (or takes
    /// the provider's first-sign-in client, or the one it issued before),
    /// and builds the consent address. The `Err` is the attempt's end, for
    /// `Bardo::record_plan_connect`.
    pub fn register(self) -> Result<PlanConsent, PlanConnectResult> {
        let provider = self.provider;
        let redirect_uri = self.callback.redirect_uri().to_owned();
        // A sign-in kept before tells the provider who is back; one the
        // store cannot read is no reason not to sign in again.
        let earlier = self.sessions.session(provider).ok().flatten();
        let host_id = if self.sign_in.needs_host_id() {
            match self.sessions.host_id(provider) {
                Ok(id) => Some(id),
                Err(error) => return Err(self.end(Err(error))),
            }
        } else {
            None
        };
        let registered = self
            .sign_in
            .register(&redirect_uri, earlier.as_ref())
            .map_err(|failure| self.sessions.sign_in_failure(provider, failure));
        let client_id = match registered {
            Ok(client_id) if !self.cancel.load(Ordering::SeqCst) => client_id,
            Ok(_) => return Err(self.end(Err(ConsentError::Cancelled.into()))),
            Err(error) => return Err(self.end(Err(error))),
        };
        let request = self.sign_in.consent_request(
            &client_id,
            &SignInContext {
                redirect_uri: &redirect_uri,
                earlier: earlier.as_ref(),
                host_id: host_id.as_deref(),
            },
        );
        let consent = &request.consent;
        self.sessions
            .redactor
            .add_parts(&[consent.state.expose(), consent.verifier.expose()]);
        if let Some(nonce) = &request.nonce {
            self.sessions.redactor.add_parts(&[nonce.expose()]);
        }
        Ok(PlanConsent {
            client_id,
            redirect_uri,
            request,
            earlier,
            host_id,
            connect: self,
        })
    }

    fn end(&self, outcome: Result<PlanAccount, PlanError>) -> PlanConnectResult {
        if let Err(error) = &outcome {
            tracing::info!(provider = self.provider.code(), error = %error, "plan sign-in did not finish");
        }
        PlanConnectResult {
            provider: self.provider,
            generation: self.generation,
            outcome,
        }
    }
}

/// A plan sign-in waiting for the user's consent in the browser.
pub struct PlanConsent {
    client_id: String,
    redirect_uri: String,
    request: PlanConsentRequest,
    earlier: Option<PlanSession>,
    host_id: Option<String>,
    connect: PlanConnect,
}

impl std::fmt::Debug for PlanConsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanConsent")
            .field("provider", &self.connect.provider)
            .finish_non_exhaustive()
    }
}

impl PlanConsent {
    /// The provider's consent page, for the system browser.
    pub fn consent_url(&self) -> &str {
        &self.request.consent.url
    }

    pub fn provider(&self) -> Provider {
        self.connect.provider
    }

    /// Waits for the consent, trades the code for tokens, reads the plan
    /// and keeps the sign-in. Blocks for up to `CONSENT_TIMEOUT`, or until
    /// cancelled.
    pub fn run(mut self) -> PlanConnectResult {
        let callback = std::mem::replace(&mut self.connect.callback, Box::new(Spent));
        let outcome = self.finish(callback);
        self.connect.end(outcome)
    }

    fn finish(&self, callback: Box<dyn ConsentCallback>) -> Result<PlanAccount, PlanError> {
        let connect = &self.connect;
        let (provider, sessions) = (connect.provider, &connect.sessions);
        let answer: ConsentAnswer = callback.wait(
            &self.request.consent.state,
            connect.timeout,
            &connect.cancel,
            &connect.pages,
        )?;
        sessions.redactor.add_parts(&[answer.code.expose()]);
        let context = SignInContext {
            redirect_uri: &self.redirect_uri,
            earlier: self.earlier.as_ref(),
            host_id: self.host_id.as_deref(),
        };
        let grant = connect
            .sign_in
            .exchange(&self.client_id, &answer, &self.request, &context)
            .map_err(|failure| {
                // The saved client is not the account's any more: forget
                // the earlier sign-in, so the next one starts as a first.
                if failure.kind == SignInFailureKind::ClientRejected
                    && self.earlier.is_some()
                    && let Err(error) = sessions
                        .secrets
                        .delete_plan_session(sessions.owner, provider)
                {
                    let _ = sessions.store_failure("delete the plan's sign-in", error);
                }
                sessions.sign_in_failure(provider, failure)
            })?;
        let tokens = TokenSet::granted(&grant.tokens, bardo_domain::now());
        sessions.redactor.add_parts(&tokens.sensitive_parts());
        if let Some(id_token) = &grant.id_token {
            sessions.redactor.add_parts(&[id_token.expose()]);
        }
        let not_a_client = || {
            sessions.sign_in_failure(
                provider,
                SignInFailure::new(
                    SignInFailureKind::Unexpected,
                    "the registration gave a client id that is not one",
                ),
            )
        };
        let mut session = PlanSession::new(&grant.client_id, tokens).ok_or_else(not_a_client)?;
        if let Some(identity) = grant.identity.clone() {
            session = session
                .with_sign_in(
                    identity,
                    grant.tokens.scopes.clone(),
                    grant.id_token.clone(),
                )
                .ok_or_else(not_a_client)?;
        }
        if !sessions.granted(connect.sign_in.as_ref(), &session) {
            return Err(PlanError::PlanNotGranted(provider));
        }
        // Kept only once the tokens are shown to reach the plan.
        let mut account = connect
            .sign_in
            .account(session.tokens().access_token())
            .map_err(|failure| sessions.sign_in_failure(provider, failure))?;
        account.name = account.name.or_else(|| identity_name(&session));
        sessions.keep(provider, &session, &connect.cancel)?;
        Ok(account)
    }
}

/// The name an OpenID Connect sign-in gave, for the card.
fn identity_name(session: &PlanSession) -> Option<String> {
    session
        .identity()
        .map(|identity| identity.name.clone())
        .filter(|name| !name.is_empty())
}

/// What `host_id` keeps: Bardo's own form, nothing else.
fn is_host_id(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with("bardo-")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Stands in for the callback once `run` took it.
struct Spent;

impl ConsentCallback for Spent {
    fn redirect_uri(&self) -> &str {
        ""
    }

    fn wait(
        self: Box<Self>,
        _: &bardo_domain::SecretText,
        _: Duration,
        _: &AtomicBool,
        _: &ConsentPages,
    ) -> Result<ConsentAnswer, ConsentError> {
        Err(ConsentError::Cancelled)
    }
}

/// How a plan sign-in ended, for `Bardo::record_plan_connect`.
#[derive(Debug)]
pub struct PlanConnectResult {
    pub provider: Provider,
    generation: u64,
    pub outcome: Result<PlanAccount, PlanError>,
}

/// A read of the plan and its credits, renewing the sign-in if due. `run`
/// blocks on the provider; hand its result to `Bardo::record_plan_check`.
pub struct PlanCheck {
    provider: Provider,
    sign_in: Arc<dyn PlanSignIn>,
    sessions: PlanSessions,
    /// Pressed by the user: also proves the plan where only a finished
    /// request does (`PlanSignIn::prove`). Bardo's own check never does.
    by_user: bool,
}

impl std::fmt::Debug for PlanCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanCheck")
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

/// How a plan check ended, for `Bardo::record_plan_check`.
#[derive(Debug)]
pub struct PlanCheckResult {
    pub provider: Provider,
    pub outcome: Result<PlanAccount, PlanError>,
}

impl PlanCheck {
    pub fn provider(&self) -> Provider {
        self.provider
    }

    /// Reads the plan, and proves it when the user asked. A token the
    /// provider refuses is renewed and the call made once more; refused
    /// again, the plan needs signing in again.
    pub fn run(self) -> PlanCheckResult {
        let provider = self.provider;
        let outcome = self.check();
        PlanCheckResult { provider, outcome }
    }

    fn check(&self) -> Result<PlanAccount, PlanError> {
        let provider = self.provider;
        let session = self
            .sessions
            .session(provider)?
            .ok_or(PlanError::NotConnected(provider))?;
        // A sign-in that lacks the plan's scopes cannot be renewed into
        // one that has them: only a new sign-in can, so nothing is asked.
        if !self.sessions.granted(self.sign_in.as_ref(), &session) {
            self.sessions.set_reconnect(provider, true);
            return Err(PlanError::PlanNotGranted(provider));
        }
        let mut account = self.call(|token| self.sign_in.account(token))?;
        account.name = account.name.or_else(|| identity_name(&session));
        if self.by_user {
            self.call(|token| self.sign_in.prove(token))?;
        }
        Ok(account)
    }

    fn call<T>(&self, call: impl Fn(&str) -> Result<T, SignInFailure>) -> Result<T, PlanError> {
        let provider = self.provider;
        let once = || {
            self.sessions
                .access_token(provider)
                .map(|token| call(token.expose()))
        };
        match once()? {
            Err(failure) if failure.kind == SignInFailureKind::Refused => {
                self.sessions.renew(provider);
                match once()? {
                    Err(failure) if failure.kind == SignInFailureKind::Refused => {
                        let _ = self.sessions.sign_in_failure(provider, failure);
                        self.sessions.set_reconnect(provider, true);
                        Err(PlanError::ReconnectNeeded(provider))
                    }
                    second => {
                        second.map_err(|failure| self.sessions.sign_in_failure(provider, failure))
                    }
                }
            }
            first => first.map_err(|failure| self.sessions.sign_in_failure(provider, failure)),
        }
    }
}

/// Tells the provider to forget a sign-in Bardo already forgot (the
/// ChatGPT plan revokes its refresh token). `run` blocks on the provider
/// and tries again while it cannot be reached; hand its result to the
/// card.
pub struct PlanRevoke {
    provider: Provider,
    sign_in: Arc<dyn PlanSignIn>,
    session: PlanSession,
    redactor: Redactor,
}

impl std::fmt::Debug for PlanRevoke {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanRevoke")
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

/// How often a revocation is tried while the provider cannot be reached.
const REVOKE_ATTEMPTS: u32 = 3;

impl PlanRevoke {
    pub fn provider(&self) -> Provider {
        self.provider
    }

    /// `Ok` once the provider took it; `Err` when it could not be told,
    /// for the card to say where the user can remove Bardo themselves.
    pub fn run(self) -> Result<(), PlanError> {
        let Some(refresh_token) = self.session.tokens().refresh_token() else {
            return Ok(());
        };
        let mut pause = Duration::from_secs(1);
        for attempt in 1..=REVOKE_ATTEMPTS {
            match self.sign_in.revoke(self.session.client_id(), refresh_token) {
                Ok(()) => {
                    tracing::info!(
                        provider = self.provider.code(),
                        "revoked the plan's sign-in"
                    );
                    return Ok(());
                }
                Err(failure)
                    if attempt < REVOKE_ATTEMPTS
                        && matches!(
                            failure.kind,
                            SignInFailureKind::Unreachable | SignInFailureKind::NetworkDown
                        ) =>
                {
                    std::thread::sleep(pause);
                    pause *= 2;
                }
                Err(failure) => {
                    let failure =
                        SignInFailure::new(failure.kind, self.redactor.redact(&failure.detail));
                    tracing::warn!(
                        provider = self.provider.code(),
                        kind = ?failure.kind,
                        detail = %failure.detail,
                        "could not revoke the plan's sign-in"
                    );
                    return Err(PlanError::NotRevoked(self.provider, failure));
                }
            }
        }
        Ok(())
    }
}

impl Bardo {
    /// Every plan Bardo signs in to, in settings order.
    pub fn plans(&self) -> Vec<PlanStatus> {
        self.plan_book
            .sessions
            .sign_ins
            .iter()
            .map(|sign_in| self.plan(sign_in.provider()))
            .collect()
    }

    pub fn plan(&self, provider: Provider) -> PlanStatus {
        let book = &self.plan_book;
        PlanStatus {
            provider,
            state: book.state(provider),
            account: book.accounts.get(&provider).cloned(),
            connecting: book.attempts.contains_key(&provider),
            on_its_own: (provider == Provider::ChatGptPlan)
                .then_some(self.profile.chatgpt_plan_on_its_own),
        }
    }

    /// Lets Bardo use the ChatGPT plan while it works on its own, or stops
    /// it (#571): the express consent OpenAI's terms ask for background
    /// use. Saved at once; off by default.
    pub fn set_plan_on_its_own(&mut self, on: bool) -> Result<(), crate::AppError> {
        if self.profile.chatgpt_plan_on_its_own == on {
            return Ok(());
        }
        let profile = bardo_domain::UserProfile {
            chatgpt_plan_on_its_own: on,
            ..self.profile.clone()
        };
        self.profiles.save(&profile)?;
        self.profile = profile;
        self.claude_route.set_plan_on_its_own(on);
        tracing::info!(on, "ChatGPT plan use while Bardo works on its own changed");
        Ok(())
    }

    /// Whether the ChatGPT plan is signed in and usable as far as this
    /// session knows (#572).
    pub(crate) fn chatgpt_plan_signed_in(&self) -> bool {
        self.plan_book.sessions().signed_in(Provider::ChatGptPlan)
    }

    /// The OpenAI route as Settings › AI shows it (#572); `None` in a build
    /// that does not offer the ChatGPT plan, where nothing of it is drawn.
    pub fn openai_route(&self) -> Option<OpenAiRouteView> {
        self.claude_route
            .chatgpt_offered()
            .then(|| OpenAiRouteView {
                first: self.claude_route.openai_first(),
                switches: self.claude_route.openai_switches(),
                plan_ready: self.chatgpt_plan_signed_in(),
                key_saved: self.app_key_saved(Provider::OpenAi),
            })
    }

    /// Sends OpenAI's text first by `first` from the next job on, and keeps
    /// it (#572). The plan can come first only once it is signed in.
    pub fn set_openai_route(
        &mut self,
        first: bardo_domain::ClaudeRoute,
    ) -> Result<(), OpenAiRouteError> {
        if !self.claude_route.chatgpt_offered() {
            return Err(OpenAiRouteError::NotOffered);
        }
        if first == bardo_domain::ClaudeRoute::Plan && !self.chatgpt_plan_signed_in() {
            return Err(OpenAiRouteError::PlanNotReady);
        }
        let profile = bardo_domain::UserProfile {
            openai_route: first,
            ..self.profile.clone()
        };
        self.profiles
            .save(&profile)
            .map_err(OpenAiRouteError::NotSaved)?;
        self.profile = profile;
        self.claude_route.set_openai_first(first);
        tracing::info!(first = first.openai_code(), "OpenAI route changed");
        Ok(())
    }

    /// Turns the OpenAI route's switches on or off, and keeps them (#572).
    pub fn set_openai_switches(
        &mut self,
        switches: bardo_domain::ClaudeRouteSwitches,
    ) -> Result<(), OpenAiRouteError> {
        if !self.claude_route.chatgpt_offered() {
            return Err(OpenAiRouteError::NotOffered);
        }
        let profile = bardo_domain::UserProfile {
            openai_switches: switches,
            ..self.profile.clone()
        };
        self.profiles
            .save(&profile)
            .map_err(OpenAiRouteError::NotSaved)?;
        self.profile = profile;
        self.claude_route.set_openai_switches(switches);
        tracing::info!(
            to_plan = switches.to_plan,
            to_key = switches.to_key,
            "OpenAI route switches changed"
        );
        Ok(())
    }

    /// The reads Bardo makes as it starts, of the plans signed in that ask
    /// for one (the ChatGPT plan): each lists what the account reaches and
    /// uses none of the plan. Run them off the UI thread and hand each
    /// result to `record_plan_check`.
    pub fn plan_checks_at_start(&self) -> Vec<PlanCheck> {
        let sessions = &self.plan_book.sessions;
        sessions
            .sign_ins
            .iter()
            .filter(|sign_in| sign_in.reads_at_start())
            .filter(|sign_in| self.plan_book.state(sign_in.provider()) == PlanState::Connected)
            .map(|sign_in| PlanCheck {
                provider: sign_in.provider(),
                sign_in: Arc::clone(sign_in),
                sessions: sessions.clone(),
                by_user: false,
            })
            .collect()
    }

    /// Prepares a sign-in (or a new one after a refusal) to the plan:
    /// starts the callback listener. An earlier attempt is cancelled.
    pub fn connect_plan(&mut self, provider: Provider) -> Result<PlanConnect, PlanError> {
        let sessions = self.plan_book.sessions.clone();
        let sign_in = sessions.sign_in(provider)?;
        let callback = self
            .plan_book
            .consent
            .listen(sign_in.redirect_path(), None)?;
        let book = &mut self.plan_book;
        if let Some(earlier) = book.attempts.remove(&provider) {
            earlier.cancel.store(true, Ordering::SeqCst);
        }
        book.generations += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        book.attempts.insert(
            provider,
            Attempt {
                generation: book.generations,
                cancel: Arc::clone(&cancel),
            },
        );
        Ok(PlanConnect {
            provider,
            generation: book.generations,
            callback,
            sign_in,
            sessions,
            cancel,
            pages: ConsentPages {
                done: self.text(Text::ConsentPageDone).into_owned(),
                failed: self.text(Text::ConsentPageFailed).into_owned(),
            },
            timeout: CONSENT_TIMEOUT,
        })
    }

    /// Stops waiting for the plan's consent. The card goes back to its
    /// earlier state at once.
    pub fn cancel_plan_connect(&mut self, provider: Provider) {
        if let Some(attempt) = self.plan_book.attempts.remove(&provider) {
            attempt.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Ends the plan's "signing in" state with a finished attempt. Returns
    /// `None` for an attempt cancelled or replaced while it ran.
    pub fn record_plan_connect(
        &mut self,
        result: PlanConnectResult,
    ) -> Option<Result<PlanAccount, PlanError>> {
        let book = &mut self.plan_book;
        let current = book
            .attempts
            .get(&result.provider)
            .is_some_and(|attempt| attempt.generation == result.generation);
        if !current {
            // A cancelled attempt may have kept its sign-in just before
            // the cancel: the card shows what the store holds.
            if result.outcome.is_ok() {
                let state = match book.sessions.session(result.provider) {
                    Ok(Some(_)) => PlanState::Connected,
                    Ok(None) => PlanState::NotConnected,
                    Err(_) => PlanState::Unreadable,
                };
                book.states.insert(result.provider, state);
            }
            return None;
        }
        book.attempts.remove(&result.provider);
        if let Ok(account) = &result.outcome {
            book.states.insert(result.provider, PlanState::Connected);
            book.accounts.insert(result.provider, account.clone());
        }
        Some(result.outcome)
    }

    /// Prepares the user's check of the plan: a read of the plan and its
    /// credits, and for a plan only a finished request proves, that one
    /// tiny request.
    pub fn plan_check(&self, provider: Provider) -> Result<PlanCheck, PlanError> {
        let sessions = self.plan_book.sessions.clone();
        Ok(PlanCheck {
            provider,
            sign_in: sessions.sign_in(provider)?,
            sessions,
            by_user: true,
        })
    }

    /// Keeps what a check read: the plan and its credits, or that the
    /// plan needs signing in again.
    pub fn record_plan_check(&mut self, result: PlanCheckResult) -> Result<PlanAccount, PlanError> {
        let book = &mut self.plan_book;
        match &result.outcome {
            Ok(account) => {
                book.accounts.insert(result.provider, account.clone());
            }
            Err(PlanError::NotConnected(_)) => {
                book.states.insert(result.provider, PlanState::NotConnected);
                book.accounts.remove(&result.provider);
            }
            Err(PlanError::ReconnectNeeded(_)) => {
                book.accounts.remove(&result.provider);
            }
            Err(_) => {}
        }
        result.outcome
    }

    /// Signs out: forgets the plan's client id and tokens. Credits already
    /// spent stay spent; clips under way stop at their next step. For a
    /// provider that is told (the ChatGPT plan), gives the revocation to
    /// run off the UI thread.
    pub fn disconnect_plan(&mut self, provider: Provider) -> Result<Option<PlanRevoke>, PlanError> {
        self.cancel_plan_connect(provider);
        let book = &mut self.plan_book;
        let sign_in = book.sessions.sign_in(provider)?;
        let earlier = book.sessions.forget(provider)?;
        book.states.insert(provider, PlanState::NotConnected);
        book.accounts.remove(&provider);
        // Signed out of the ChatGPT plan, OpenAI's text goes back to the
        // key first (#572): the user picks the plan again after a new
        // sign-in, rather than every job failing for want of one.
        if provider == Provider::ChatGptPlan
            && self.claude_route.openai_first() == bardo_domain::ClaudeRoute::Plan
            && let Err(error) = self.set_openai_route(bardo_domain::ClaudeRoute::ApiKey)
        {
            tracing::warn!("the OpenAI route stays on the plan after the sign-out: {error:?}");
        }
        let book = &mut self.plan_book;
        Ok(earlier.map(|session| PlanRevoke {
            provider,
            sign_in,
            session,
            redactor: book.sessions.redactor.clone(),
        }))
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::VecDeque;

    use bardo_domain::{ConsentRequest, Credits, PlanGrant, PlanIdentity, SecretText, TokenGrant};

    use super::*;

    /// One call to the fake plan.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum PlanCall {
        Register(String),
        Consent {
            client_id: String,
            host_id: Option<String>,
            id_token_hint: Option<String>,
        },
        Exchange {
            client_id: String,
            code: String,
            verifier: String,
            redirect: String,
        },
        Refresh {
            client_id: String,
            refresh_token: String,
        },
        Account(String),
        Prove(String),
        Revoke {
            client_id: String,
            refresh_token: String,
        },
    }

    /// The client a ChatGPT-like fake starts with, and the one it issues.
    pub(crate) const FIRST_CLIENT: &str = "dynamic_agent_client";
    pub(crate) const ISSUED_CLIENT: &str = "oaiapp_fake0001";
    pub(crate) const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";

    /// A plan that signs in without a network: each refresh hands out the
    /// next numbered access token. `FakePlan::chatgpt` plays the ChatGPT
    /// plan's OpenID Connect sign-in (an issued client, a host id, an ID
    /// token, the plan's scope).
    pub(crate) struct FakePlan {
        pub(crate) provider: Provider,
        pub(crate) calls: Mutex<Vec<PlanCall>>,
        pub(crate) register: Mutex<Result<String, SignInFailure>>,
        pub(crate) exchange: Mutex<Option<SignInFailure>>,
        pub(crate) refreshes: Mutex<VecDeque<Result<(), SignInFailure>>>,
        pub(crate) account: Mutex<Result<PlanAccount, SignInFailure>>,
        pub(crate) expires_in: Mutex<Duration>,
        /// How many plan reads refuse the token first.
        pub(crate) account_refusals: Mutex<u32>,
        pub(crate) prove: Mutex<Result<(), SignInFailure>>,
        pub(crate) revoke: Mutex<VecDeque<Result<(), SignInFailure>>>,
        /// The scopes a ChatGPT-like grant carries.
        pub(crate) scopes: Mutex<Vec<String>>,
        issued: Mutex<u32>,
    }

    impl Default for FakePlan {
        fn default() -> Self {
            Self {
                provider: Provider::HiggsfieldPlan,
                calls: Mutex::default(),
                register: Mutex::new(Ok("client-0001".into())),
                exchange: Mutex::default(),
                refreshes: Mutex::default(),
                account: Mutex::new(Ok(PlanAccount {
                    plan: "plus".into(),
                    credits: Some(Credits::from_hundredths(98_250)),
                    ..PlanAccount::default()
                })),
                expires_in: Mutex::new(Duration::from_secs(3_600)),
                account_refusals: Mutex::default(),
                prove: Mutex::new(Ok(())),
                revoke: Mutex::default(),
                scopes: Mutex::new(vec!["openid".into(), "offline_access".into()]),
                issued: Mutex::new(0),
            }
        }
    }

    impl FakePlan {
        pub(crate) fn chatgpt() -> Self {
            Self {
                provider: Provider::ChatGptPlan,
                account: Mutex::new(Ok(PlanAccount {
                    models: vec!["gpt-6.2-sol".into()],
                    ..PlanAccount::default()
                })),
                scopes: Mutex::new(vec![
                    "openid".into(),
                    "resource.invoke".into(),
                    PLAN_SCOPE.into(),
                ]),
                ..Self::default()
            }
        }

        fn oidc(&self) -> bool {
            self.provider == Provider::ChatGptPlan
        }

        pub(crate) fn calls(&self) -> Vec<PlanCall> {
            self.calls.lock().unwrap().clone()
        }

        fn grant(&self) -> TokenGrant {
            let mut issued = self.issued.lock().unwrap();
            *issued += 1;
            TokenGrant {
                access_token: SecretText::new(format!("plan-access-{issued:04}")),
                refresh_token: Some(SecretText::new(format!("plan-refresh-{issued:04}"))),
                expires_in: *self.expires_in.lock().unwrap(),
                scopes: self.scopes.lock().unwrap().clone(),
            }
        }
    }

    impl PlanSignIn for FakePlan {
        fn provider(&self) -> Provider {
            self.provider
        }

        fn needs_host_id(&self) -> bool {
            self.oidc()
        }

        fn reads_at_start(&self) -> bool {
            self.oidc()
        }

        fn required_scopes(&self) -> &'static [&'static str] {
            if self.oidc() { &[PLAN_SCOPE] } else { &[] }
        }

        fn register(
            &self,
            redirect_uri: &str,
            earlier: Option<&PlanSession>,
        ) -> Result<String, SignInFailure> {
            self.calls
                .lock()
                .unwrap()
                .push(PlanCall::Register(redirect_uri.into()));
            if self.oidc() {
                return Ok(earlier
                    .map_or(FIRST_CLIENT, PlanSession::client_id)
                    .to_owned());
            }
            self.register.lock().unwrap().clone()
        }

        fn consent_request(
            &self,
            client_id: &str,
            context: &SignInContext<'_>,
        ) -> PlanConsentRequest {
            // Only the ChatGPT-like fake says what its consent carried.
            if self.oidc() {
                self.calls.lock().unwrap().push(PlanCall::Consent {
                    client_id: client_id.into(),
                    host_id: context.host_id.map(str::to_owned),
                    id_token_hint: context
                        .earlier
                        .and_then(PlanSession::id_token)
                        .map(str::to_owned),
                });
            }
            PlanConsentRequest {
                consent: ConsentRequest {
                    url: format!(
                        "https://plan.example/authorize?client_id={client_id}&redirect_uri={}",
                        context.redirect_uri
                    ),
                    state: SecretText::new("plan-state-0001"),
                    verifier: SecretText::new("plan-verifier-0001"),
                },
                nonce: self.oidc().then(|| SecretText::new("plan-nonce-0001")),
            }
        }

        fn exchange(
            &self,
            client_id: &str,
            answer: &ConsentAnswer,
            request: &PlanConsentRequest,
            context: &SignInContext<'_>,
        ) -> Result<PlanGrant, SignInFailure> {
            self.calls.lock().unwrap().push(PlanCall::Exchange {
                client_id: client_id.into(),
                code: answer.code.expose().into(),
                verifier: request.consent.verifier.expose().into(),
                redirect: context.redirect_uri.into(),
            });
            if let Some(failure) = self.exchange.lock().unwrap().take() {
                return Err(failure);
            }
            let tokens = self.grant();
            if !self.oidc() {
                return Ok(PlanGrant {
                    tokens,
                    client_id: client_id.into(),
                    identity: None,
                    id_token: None,
                });
            }
            Ok(PlanGrant {
                tokens,
                client_id: ISSUED_CLIENT.into(),
                identity: Some(PlanIdentity {
                    subject: "user-abc".into(),
                    name: "pat@example.com".into(),
                }),
                id_token: Some(SecretText::new("plan-id-token-0001")),
            })
        }

        fn refresh(
            &self,
            client_id: &str,
            refresh_token: &str,
        ) -> Result<TokenGrant, SignInFailure> {
            self.calls.lock().unwrap().push(PlanCall::Refresh {
                client_id: client_id.into(),
                refresh_token: refresh_token.into(),
            });
            let outcome = self.refreshes.lock().unwrap().pop_front().unwrap_or(Ok(()));
            outcome.map(|()| self.grant())
        }

        fn account(&self, access_token: &str) -> Result<PlanAccount, SignInFailure> {
            self.calls
                .lock()
                .unwrap()
                .push(PlanCall::Account(access_token.into()));
            let mut refusals = self.account_refusals.lock().unwrap();
            if *refusals > 0 {
                *refusals -= 1;
                return Err(SignInFailure::new(
                    SignInFailureKind::Refused,
                    "the server refused the access token",
                ));
            }
            self.account.lock().unwrap().clone()
        }

        /// Only the ChatGPT-like fake proves; the other does nothing, as
        /// the Higgsfield plan.
        fn prove(&self, access_token: &str) -> Result<(), SignInFailure> {
            if !self.oidc() {
                return Ok(());
            }
            self.calls
                .lock()
                .unwrap()
                .push(PlanCall::Prove(access_token.into()));
            self.prove.lock().unwrap().clone()
        }

        fn revoke(&self, client_id: &str, refresh_token: &str) -> Result<(), SignInFailure> {
            self.calls.lock().unwrap().push(PlanCall::Revoke {
                client_id: client_id.into(),
                refresh_token: refresh_token.into(),
            });
            self.revoke.lock().unwrap().pop_front().unwrap_or(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{Credits, SecretText, TokenGrant};
    use bardo_storage::MemorySecretStore;
    use std::time::SystemTime;

    use super::testing::{FakePlan, PlanCall};
    use super::*;
    use crate::connections::testing::{FakeConsent, REDIRECT};
    use crate::testing;
    use crate::{Providers, Repositories};

    const PLAN: Provider = Provider::HiggsfieldPlan;

    struct Harness {
        db: Arc<bardo_storage::Database>,
        secrets: Arc<MemorySecretStore>,
        plan: Arc<FakePlan>,
        consent: Arc<FakeConsent>,
    }

    impl Default for Harness {
        fn default() -> Self {
            Self {
                db: Arc::new(bardo_storage::Database::open_in_memory().unwrap()),
                secrets: Arc::default(),
                plan: Arc::default(),
                consent: Arc::default(),
            }
        }
    }

    impl Harness {
        /// Starts (or restarts) Bardo over the same database and stores.
        fn start(&self) -> Bardo {
            let repositories = Repositories {
                connection_secrets: Arc::clone(&self.secrets) as _,
                ..Repositories::shared(Arc::clone(&self.db), Arc::new(MemorySecretStore::default()))
            };
            let providers = Providers {
                plans: vec![Arc::clone(&self.plan) as _],
                consent: Arc::clone(&self.consent) as _,
                ..testing::providers()
            };
            Bardo::start(repositories, providers, Some("en-US")).unwrap()
        }

        fn session(&self, app: &Bardo) -> Option<PlanSession> {
            self.secrets.plan_session(app.profile().id, PLAN).unwrap()
        }

        /// Signs in through the fake browser.
        fn signed_in(&self) -> Bardo {
            let mut app = self.start();
            let outcome = sign_in(&mut app);
            assert!(matches!(outcome, Some(Ok(_))), "{outcome:?}");
            app
        }

        /// Bardo started over a stored sign-in whose access token expires
        /// in `secs`.
        fn stored(&self, secs: u64) -> Bardo {
            let app = self.start();
            self.store(&app, secs);
            self.start()
        }

        /// Stores a session whose access token expires in `secs`.
        fn store(&self, app: &Bardo, secs: u64) {
            let tokens = TokenSet::granted(
                &TokenGrant {
                    access_token: SecretText::new("stored-access"),
                    refresh_token: Some(SecretText::new("stored-refresh")),
                    expires_in: Duration::from_secs(secs),
                    scopes: Vec::new(),
                },
                SystemTime::now(),
            );
            let session = PlanSession::new("client-stored", tokens).unwrap();
            self.secrets
                .set_plan_session(app.profile().id, PLAN, &session)
                .unwrap();
        }
    }

    fn sign_in(app: &mut Bardo) -> Option<Result<PlanAccount, PlanError>> {
        let connect = app.connect_plan(PLAN).unwrap();
        let result = match connect.register() {
            Ok(consent) => consent.run(),
            Err(ended) => ended,
        };
        app.record_plan_connect(result)
    }

    fn token(app: &Bardo) -> Result<String, PlanError> {
        app.plan_book
            .sessions()
            .access_token(PLAN)
            .map(|key| key.expose().to_owned())
    }

    #[test]
    fn signing_in_registers_consents_and_keeps_the_client_with_its_tokens() {
        let harness = Harness::default();
        let mut app = harness.start();
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
        assert_eq!(app.provider_key(PLAN).state, KeyState::NotSet);
        harness.consent.will(Ok("plan-code-0001"));

        let connect = app.connect_plan(PLAN).unwrap();
        assert!(app.plan(PLAN).connecting);
        let consent = connect.register().unwrap();
        assert!(consent.consent_url().contains("client_id=client-0001"));
        let account = app.record_plan_connect(consent.run()).unwrap().unwrap();

        assert_eq!(account.plan, "plus");
        assert_eq!(harness.consent.paths.lock().unwrap()[0], "/callback");
        assert_eq!(
            harness.plan.calls(),
            [
                PlanCall::Register(REDIRECT.into()),
                PlanCall::Exchange {
                    client_id: "client-0001".into(),
                    code: "plan-code-0001".into(),
                    verifier: "plan-verifier-0001".into(),
                    redirect: REDIRECT.into(),
                },
                PlanCall::Account("plan-access-0001".into()),
            ]
        );
        assert_eq!(harness.consent.states.lock().unwrap()[0], "plan-state-0001");
        let session = harness.session(&app).unwrap();
        assert_eq!(session.client_id(), "client-0001");
        assert_eq!(session.tokens().access_token(), "plan-access-0001");
        let status = app.plan(PLAN);
        assert_eq!(status.state, PlanState::Connected);
        assert!(!status.connecting);
        assert_eq!(
            status.account.unwrap().credits,
            Some(Credits::from_hundredths(98_250))
        );
        assert_eq!(
            app.provider_key(PLAN).state,
            KeyState::Saved {
                hint: "plus".into()
            }
        );
    }

    #[test]
    fn a_sign_in_survives_a_restart_and_its_tokens_are_masked_from_the_start() {
        let harness = Harness::default();
        drop(harness.signed_in());
        let app = harness.start();
        assert_eq!(app.plan(PLAN).state, PlanState::Connected);
        assert_eq!(app.plan(PLAN).account, None);
        let redacted = app
            .plan_book
            .sessions()
            .redactor
            .redact("Bearer plan-access-0001 and plan-refresh-0001");
        assert!(!redacted.contains("plan-access-0001"), "{redacted}");
        assert!(!redacted.contains("plan-refresh-0001"), "{redacted}");
    }

    #[test]
    fn an_access_token_close_to_expiring_is_renewed_with_the_registered_client() {
        let harness = Harness::default();
        let app = harness.stored(60);
        assert_eq!(token(&app).unwrap(), "plan-access-0001");
        assert_eq!(
            harness.plan.calls(),
            [PlanCall::Refresh {
                client_id: "client-stored".into(),
                refresh_token: "stored-refresh".into(),
            }]
        );
        let session = harness.session(&app).unwrap();
        assert_eq!(session.client_id(), "client-stored");
        assert_eq!(session.tokens().refresh_token(), Some("plan-refresh-0001"));
        // Fresh now: no second refresh.
        assert_eq!(token(&app).unwrap(), "plan-access-0001");
        assert_eq!(harness.plan.calls().len(), 1);
    }

    #[test]
    fn a_fresh_token_is_used_as_it_is() {
        let harness = Harness::default();
        let app = harness.stored(3_600);
        assert_eq!(token(&app).unwrap(), "stored-access");
        assert!(harness.plan.calls().is_empty());
    }

    #[test]
    fn a_refused_refresh_asks_to_sign_in_again_until_the_user_does() {
        let harness = Harness::default();
        let mut app = harness.stored(60);
        harness
            .plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(SignInFailure::new(
                SignInFailureKind::Refused,
                "invalid_grant",
            )));
        assert!(matches!(token(&app), Err(PlanError::ReconnectNeeded(PLAN))));
        assert_eq!(app.plan(PLAN).state, PlanState::ReconnectNeeded);
        assert_eq!(app.provider_key(PLAN).state, KeyState::NotSet);
        // No more calls until the user signs in again.
        assert!(matches!(token(&app), Err(PlanError::ReconnectNeeded(PLAN))));
        assert_eq!(harness.plan.calls().len(), 1);

        assert!(matches!(sign_in(&mut app), Some(Ok(_))));
        assert_eq!(app.plan(PLAN).state, PlanState::Connected);
        assert!(token(&app).is_ok());
    }

    #[test]
    fn a_passing_refresh_failure_keeps_a_token_that_still_works() {
        let harness = Harness::default();
        let app = harness.stored(600);
        let offline = || SignInFailure::new(SignInFailureKind::Unreachable, "dns error");
        harness
            .plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(offline()));
        assert_eq!(token(&app).unwrap(), "stored-access");
        assert_eq!(app.plan(PLAN).state, PlanState::Connected);

        harness.store(&app, 0);
        harness
            .plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(offline()));
        let error = token(&app).unwrap_err();
        assert!(error.is_transient(), "{error:?}");
        assert_eq!(app.plan(PLAN).state, PlanState::Connected);
    }

    #[test]
    fn a_token_the_plan_refused_is_renewed_before_it_expires_once() {
        let harness = Harness::default();
        let app = harness.stored(3_600);
        app.plan_book.sessions().renew(PLAN);
        assert_eq!(token(&app).unwrap(), "plan-access-0001");
        assert_eq!(token(&app).unwrap(), "plan-access-0001", "renewed once");
        assert_eq!(harness.plan.calls().len(), 1);
    }

    #[test]
    fn a_refused_token_whose_renewal_fails_is_not_used_again() {
        let harness = Harness::default();
        let app = harness.stored(3_600);
        harness
            .plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(SignInFailure::new(
                SignInFailureKind::Unreachable,
                "dns error",
            )));
        app.plan_book.sessions().renew(PLAN);
        let error = token(&app).unwrap_err();
        assert!(error.is_transient(), "{error:?}");
    }

    #[test]
    fn a_client_the_plan_no_longer_knows_asks_to_sign_in_again() {
        let harness = Harness::default();
        let app = harness.stored(60);
        harness
            .plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(SignInFailure::new(
                SignInFailureKind::ClientRejected,
                "invalid_client",
            )));
        assert!(matches!(token(&app), Err(PlanError::ReconnectNeeded(PLAN))));
        assert_eq!(app.plan(PLAN).state, PlanState::ReconnectNeeded);
    }

    #[test]
    fn a_check_the_plan_refuses_renews_the_token_and_reads_again() {
        let harness = Harness::default();
        let mut app = harness.stored(3_600);
        *harness.plan.account_refusals.lock().unwrap() = 1;
        let check = app.plan_check(PLAN).unwrap();
        let account = app.record_plan_check(check.run()).unwrap();
        assert_eq!(account.plan, "plus");
        assert_eq!(
            harness.plan.calls(),
            [
                PlanCall::Account("stored-access".into()),
                PlanCall::Refresh {
                    client_id: "client-stored".into(),
                    refresh_token: "stored-refresh".into(),
                },
                PlanCall::Account("plan-access-0001".into()),
            ]
        );
    }

    #[test]
    fn a_renewed_sign_in_the_store_cannot_save_is_kept_for_the_session() {
        let harness = Harness::default();
        let app = harness.stored(60);
        harness.secrets.fail_writes(true);
        assert_eq!(token(&app).unwrap(), "plan-access-0001");
        // The store still has the old one; the session uses the new one
        // without spending the old refresh token again.
        assert_eq!(
            harness.session(&app).unwrap().tokens().access_token(),
            "stored-access"
        );
        assert_eq!(token(&app).unwrap(), "plan-access-0001");
        assert_eq!(harness.plan.calls().len(), 1);
    }

    #[test]
    fn signing_out_forgets_the_client_and_tokens() {
        let harness = Harness::default();
        let mut app = harness.signed_in();
        app.disconnect_plan(PLAN).unwrap();
        assert_eq!(harness.session(&app), None);
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
        assert_eq!(app.plan(PLAN).account, None);
        assert!(matches!(token(&app), Err(PlanError::NotConnected(PLAN))));
    }

    #[test]
    fn a_sign_in_that_does_not_reach_the_plan_keeps_nothing() {
        let harness = Harness::default();
        let mut app = harness.start();
        *harness.plan.account.lock().unwrap() = Err(SignInFailure::new(
            SignInFailureKind::NotAllowed,
            "Bearer plan-access-0001 lacks access",
        ));
        let outcome = sign_in(&mut app).unwrap();
        let Err(PlanError::SignIn(PLAN, failure)) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(failure.kind, SignInFailureKind::NotAllowed);
        assert!(!failure.detail.contains("plan-access-0001"), "{failure:?}");
        assert_eq!(harness.session(&app), None);
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
    }

    #[test]
    fn a_failed_registration_or_denied_consent_ends_the_attempt() {
        let harness = Harness::default();
        let mut app = harness.start();
        *harness.plan.register.lock().unwrap() = Err(SignInFailure::new(
            SignInFailureKind::Unreachable,
            "connection refused",
        ));
        let outcome = sign_in(&mut app).unwrap();
        assert!(
            matches!(&outcome, Err(error) if error.message() == Text::PlanFailure(SignInFailureKind::Unreachable))
        );
        assert!(!app.plan(PLAN).connecting);

        *harness.plan.register.lock().unwrap() = Ok("client-0002".into());
        harness
            .consent
            .will(Err(ConsentError::Denied("access_denied".into())));
        let outcome = sign_in(&mut app).unwrap();
        assert!(matches!(
            outcome,
            Err(PlanError::Consent(ConsentError::Denied(_)))
        ));
        assert_eq!(harness.session(&app), None);
    }

    #[test]
    fn a_cancelled_or_replaced_sign_in_reports_nothing() {
        let harness = Harness::default();
        let mut app = harness.start();
        let first = app.connect_plan(PLAN).unwrap();
        app.cancel_plan_connect(PLAN);
        assert!(!app.plan(PLAN).connecting);
        let ended = match first.register() {
            Ok(consent) => consent.run(),
            Err(ended) => ended,
        };
        assert!(app.record_plan_connect(ended).is_none());
        // The cancelled attempt never asked for tokens.
        assert!(
            !harness
                .plan
                .calls()
                .iter()
                .any(|call| matches!(call, PlanCall::Exchange { .. }))
        );
        assert_eq!(harness.session(&app), None);
    }

    #[test]
    fn a_check_reads_the_credits_and_notices_a_sign_out() {
        let harness = Harness::default();
        let mut app = harness.stored(3_600);
        let check = app.plan_check(PLAN).unwrap();
        let account = app.record_plan_check(check.run()).unwrap();
        assert_eq!(account.credits.unwrap().to_string(), "982.5");
        assert_eq!(
            harness.plan.calls(),
            [PlanCall::Account("stored-access".into())]
        );
        assert_eq!(app.plan(PLAN).account, Some(account));

        harness
            .secrets
            .delete_plan_session(app.profile().id, PLAN)
            .unwrap();
        let check = app.plan_check(PLAN).unwrap();
        assert!(matches!(
            app.record_plan_check(check.run()),
            Err(PlanError::NotConnected(PLAN))
        ));
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
    }

    #[test]
    fn a_plan_bardo_does_not_sign_in_to_is_refused() {
        let harness = Harness::default();
        let mut app = harness.start();
        assert!(matches!(
            app.connect_plan(Provider::Kling),
            Err(PlanError::NotOffered(Provider::Kling))
        ));
        assert_eq!(app.plans().len(), 1);
    }
}

#[cfg(test)]
mod chatgpt_tests {
    use bardo_storage::MemorySecretStore;

    use super::testing::{FakePlan, ISSUED_CLIENT, PlanCall};
    use super::*;
    use crate::connections::testing::FakeConsent;
    use crate::testing;
    use crate::{Providers, Repositories};

    const PLAN: Provider = Provider::ChatGptPlan;

    struct Harness {
        db: Arc<bardo_storage::Database>,
        secrets: Arc<MemorySecretStore>,
        plan: Arc<FakePlan>,
        consent: Arc<FakeConsent>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                db: Arc::new(bardo_storage::Database::open_in_memory().unwrap()),
                secrets: Arc::default(),
                plan: Arc::new(FakePlan::chatgpt()),
                consent: Arc::default(),
            }
        }

        fn start(&self) -> Bardo {
            let repositories = Repositories {
                connection_secrets: Arc::clone(&self.secrets) as _,
                ..Repositories::shared(Arc::clone(&self.db), Arc::new(MemorySecretStore::default()))
            };
            let providers = Providers {
                plans: vec![Arc::clone(&self.plan) as _],
                consent: Arc::clone(&self.consent) as _,
                ..testing::providers()
            };
            Bardo::start(repositories, providers, Some("en-US")).unwrap()
        }

        fn session(&self, app: &Bardo) -> Option<PlanSession> {
            self.secrets.plan_session(app.profile().id, PLAN).unwrap()
        }

        fn consents(&self) -> Vec<PlanCall> {
            self.plan
                .calls()
                .into_iter()
                .filter(|call| matches!(call, PlanCall::Consent { .. }))
                .collect()
        }
    }

    fn sign_in(app: &mut Bardo) -> Option<Result<PlanAccount, PlanError>> {
        let connect = app.connect_plan(PLAN).unwrap();
        let result = match connect.register() {
            Ok(consent) => consent.run(),
            Err(ended) => ended,
        };
        app.record_plan_connect(result)
    }

    #[test]
    fn this_build_offers_the_chatgpt_plan() {
        // Built switched off (#571), turned on by #590.
        const { assert!(CHATGPT_PLAN_ROUTE_ON) };
        let higgsfield: Arc<dyn PlanSignIn> = Arc::new(FakePlan::default());
        // The real wiring makes the ChatGPT plan's adapter, so its card is
        // drawn and its sign-in can be started.
        let live = Providers::live();
        assert!(live.plans.iter().any(|plan| plan.provider() == PLAN));
        // The switch off still makes none, and nothing can reach OpenAI's
        // sign-in.
        let off = crate::plan_sign_ins(higgsfield, false);
        assert!(off.iter().all(|plan| plan.provider() != PLAN));
    }

    #[test]
    fn with_the_route_off_no_card_and_no_setting_shows_the_plan() {
        let h = Harness::new();
        let repositories = Repositories {
            connection_secrets: Arc::clone(&h.secrets) as _,
            ..Repositories::shared(Arc::clone(&h.db), Arc::new(MemorySecretStore::default()))
        };
        let providers = Providers {
            plans: crate::plan_sign_ins(Arc::new(FakePlan::default()), false),
            consent: Arc::clone(&h.consent) as _,
            ..testing::providers()
        };
        let mut app = Bardo::start(repositories, providers, Some("en-US")).unwrap();
        assert!(app.connect_plan(PLAN).is_err());
        assert!(app.plans().iter().all(|plan| plan.provider != PLAN));
        assert!(app.plan_checks_at_start().is_empty());
        assert!(matches!(
            app.plan_check(PLAN),
            Err(PlanError::NotOffered(PLAN))
        ));
        // A key list never offers it either.
        assert!(Provider::with_keys().all(|provider| provider != PLAN));
        assert!(Provider::paid().all(|provider| provider != PLAN));
    }

    #[test]
    fn a_first_sign_in_keeps_the_issued_client_the_identity_and_the_host_id() {
        let h = Harness::new();
        let mut app = h.start();
        let account = sign_in(&mut app).unwrap().unwrap();
        assert_eq!(account.name.as_deref(), Some("pat@example.com"));
        let session = h.session(&app).unwrap();
        assert_eq!(session.client_id(), ISSUED_CLIENT);
        assert_eq!(session.identity().unwrap().subject, "user-abc");
        assert_eq!(session.id_token(), Some("plan-id-token-0001"));
        let PlanCall::Consent {
            client_id,
            host_id,
            id_token_hint,
        } = h.consents().remove(0)
        else {
            unreachable!()
        };
        assert_eq!(client_id, testing_first());
        assert_eq!(id_token_hint, None);
        let host_id = host_id.unwrap();
        assert!(host_id.starts_with("bardo-"));
        assert_eq!(h.secrets.plan_host_id(PLAN).unwrap(), Some(host_id.clone()));
        // The tokens and ID token are masked from the logs.
        let masked = app.redactor().redact("plan-access-0001 plan-id-token-0001");
        assert!(!masked.contains("plan-access-0001") && !masked.contains("plan-id-token"));

        // A later sign-in, after a sign-out, keeps the same host id.
        app.disconnect_plan(PLAN).unwrap();
        sign_in(&mut app).unwrap().unwrap();
        let PlanCall::Consent { host_id: again, .. } = h.consents().remove(1) else {
            unreachable!()
        };
        assert_eq!(again.as_deref(), Some(host_id.as_str()));
    }

    fn testing_first() -> &'static str {
        super::testing::FIRST_CLIENT
    }

    #[test]
    fn a_later_sign_in_tells_openai_who_is_back() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        sign_in(&mut app).unwrap().unwrap();
        let PlanCall::Consent {
            client_id,
            id_token_hint,
            ..
        } = h.consents().remove(1)
        else {
            unreachable!()
        };
        assert_eq!(client_id, ISSUED_CLIENT);
        assert_eq!(id_token_hint.as_deref(), Some("plan-id-token-0001"));
    }

    #[test]
    fn a_sign_in_without_the_plans_use_keeps_nothing() {
        let h = Harness::new();
        *h.plan.scopes.lock().unwrap() = vec!["openid".into(), "offline_access".into()];
        let mut app = h.start();
        let outcome = sign_in(&mut app).unwrap();
        assert!(
            matches!(outcome, Err(PlanError::PlanNotGranted(PLAN))),
            "{outcome:?}"
        );
        assert_eq!(outcome.unwrap_err().message(), Text::PlanNotGranted);
        assert!(h.session(&app).is_none());
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
    }

    #[test]
    fn bardos_own_check_reads_the_plan_and_the_users_check_proves_it() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        let app = h.start();
        let checks = app.plan_checks_at_start();
        assert_eq!(checks.len(), 1);
        let before = h.plan.calls().len();
        let result = checks.into_iter().next().unwrap().run();
        let mut app = app;
        let account = app.record_plan_check(result).unwrap();
        assert_eq!(account.name.as_deref(), Some("pat@example.com"));
        let calls = h.plan.calls()[before..].to_vec();
        assert_eq!(calls, [PlanCall::Account("plan-access-0001".into())]);
        assert!(
            !calls.iter().any(|call| matches!(call, PlanCall::Prove(_))),
            "Bardo's own check sends no request to a model"
        );

        let check = app.plan_check(PLAN).unwrap().run();
        app.record_plan_check(check).unwrap();
        assert!(
            h.plan
                .calls()
                .contains(&PlanCall::Prove("plan-access-0001".into()))
        );
    }

    #[test]
    fn a_check_refused_after_a_renewal_asks_to_sign_in_again() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        *h.plan.account_refusals.lock().unwrap() = 2;
        let check = app.plan_check(PLAN).unwrap().run();
        let outcome = app.record_plan_check(check);
        assert!(
            matches!(outcome, Err(PlanError::ReconnectNeeded(PLAN))),
            "{outcome:?}"
        );
        assert_eq!(app.plan(PLAN).state, PlanState::ReconnectNeeded);
    }

    #[test]
    fn a_client_openai_no_longer_knows_is_forgotten_for_a_first_sign_in() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        *h.plan.account_refusals.lock().unwrap() = 1;
        h.plan
            .refreshes
            .lock()
            .unwrap()
            .push_back(Err(SignInFailure::new(
                SignInFailureKind::ClientRejected,
                "invalid_client",
            )));
        let check = app.plan_check(PLAN).unwrap().run();
        let outcome = app.record_plan_check(check);
        assert!(
            matches!(outcome, Err(PlanError::ReconnectNeeded(PLAN))),
            "{outcome:?}"
        );
        assert_eq!(h.session(&app), None, "the dead client is not kept");
    }

    #[test]
    fn a_plan_the_account_cannot_use_says_so_and_is_not_tried_again() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        *h.plan.prove.lock().unwrap() = Err(SignInFailure::new(
            SignInFailureKind::NotAllowed,
            "subscription_sharing_user_not_eligible",
        ));
        let check = app.plan_check(PLAN).unwrap().run();
        let outcome = app.record_plan_check(check);
        assert_eq!(
            outcome.unwrap_err().message(),
            Text::PlanFailure(SignInFailureKind::NotAllowed)
        );
        let proves = h
            .plan
            .calls()
            .into_iter()
            .filter(|call| matches!(call, PlanCall::Prove(_)))
            .count();
        assert_eq!(proves, 1);
    }

    #[test]
    fn signing_out_forgets_everything_and_revokes_at_openai() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        let revoke = app.disconnect_plan(PLAN).unwrap().unwrap();
        // Forgotten at once, before OpenAI is told.
        assert!(h.session(&app).is_none());
        assert_eq!(app.plan(PLAN).state, PlanState::NotConnected);
        revoke.run().unwrap();
        assert!(h.plan.calls().contains(&PlanCall::Revoke {
            client_id: ISSUED_CLIENT.into(),
            refresh_token: "plan-refresh-0001".into(),
        }));
        // The host id stays: it is the computer's.
        assert!(h.secrets.plan_host_id(PLAN).unwrap().is_some());
        // Nothing to revoke once signed out.
        assert!(app.disconnect_plan(PLAN).unwrap().is_none());
    }

    #[test]
    fn a_revocation_openai_refuses_says_where_to_remove_bardo() {
        let h = Harness::new();
        let mut app = h.start();
        sign_in(&mut app).unwrap().unwrap();
        h.plan
            .revoke
            .lock()
            .unwrap()
            .push_back(Err(SignInFailure::new(
                SignInFailureKind::Unexpected,
                "HTTP 400: plan-refresh-0001 unknown",
            )));
        let error = app
            .disconnect_plan(PLAN)
            .unwrap()
            .unwrap()
            .run()
            .unwrap_err();
        assert_eq!(error.message(), Text::PlanNotRevoked);
        assert!(!error.to_string().contains("plan-refresh-0001"), "{error}");
        assert!(h.session(&app).is_none());
    }

    #[test]
    fn working_on_its_own_is_off_until_the_user_allows_it() {
        let h = Harness::new();
        let mut app = h.start();
        assert_eq!(app.plan(PLAN).on_its_own, Some(false));
        assert_eq!(app.plan(Provider::HiggsfieldPlan).on_its_own, None);
        app.set_plan_on_its_own(true).unwrap();
        assert_eq!(h.start().plan(PLAN).on_its_own, Some(true));
        let mut app = h.start();
        app.set_plan_on_its_own(false).unwrap();
        assert_eq!(h.start().plan(PLAN).on_its_own, Some(false));
    }

    // ---- #572: OpenAI's text on the ChatGPT plan, through a real job ----

    const OPENAI_KEY: &str = "sk-proj-test-key-0001";

    struct OpenAiText {
        sol: Arc<testing::FakeTextGenerator>,
        plan: Arc<crate::openai_route::testing::FakeChatGpt>,
    }

    /// Bardo with the ChatGPT plan's route on, as the shipped build starts
    /// (`CHATGPT_PLAN_ROUTE_ON`, on since #590), with stand-in writers.
    fn start_with_route(h: &Harness) -> (Bardo, OpenAiText) {
        use bardo_domain::TextProvider;
        let writers = bardo_ai::openai::MAIN_MODELS.map(|model| {
            Arc::new(testing::FakeTextGenerator::answering_as(
                Provider::OpenAi,
                model,
            ))
        });
        let plan = Arc::new(crate::openai_route::testing::FakeChatGpt::default());
        let repositories = Repositories {
            connection_secrets: Arc::clone(&h.secrets) as _,
            ..Repositories::shared(Arc::clone(&h.db), Arc::new(MemorySecretStore::default()))
        };
        let providers = Providers {
            plans: vec![Arc::clone(&h.plan) as _],
            consent: Arc::clone(&h.consent) as _,
            others: crate::text_choice::OtherProviders {
                writers: writers
                    .iter()
                    .zip(bardo_ai::openai::MAIN_MODELS)
                    .map(|(writer, model)| crate::text_choice::TextWriter {
                        provider: TextProvider::OpenAi,
                        main_model: model,
                        generator: Arc::clone(writer) as _,
                    })
                    .collect(),
                chatgpt_plan: Some(Arc::clone(&plan) as _),
                ..Default::default()
            },
            ..testing::providers()
        };
        let mut app = Bardo::start(repositories, providers, Some("en-US")).unwrap();
        app.save_provider_key(Provider::Claude, "sk-ant-api03-test-key-0001")
            .unwrap();
        app.save_provider_key(Provider::TypeSafe, "ts-test-key-0001")
            .unwrap();
        app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
        app.set_text_provider(TextProvider::OpenAi).unwrap();
        let [sol, _] = writers;
        (app, OpenAiText { sol, plan })
    }

    fn channel(app: &Bardo, name: &str) -> bardo_domain::Channel {
        app.create_channel(bardo_domain::ChannelDraft {
            name: name.into(),
            niche: "space history".into(),
            themes: vec!["lost missions".into()],
            ..bardo_domain::ChannelDraft::default()
        })
        .unwrap()
    }

    fn suggest(app: &Bardo, channel: &bardo_domain::Channel) -> bardo_domain::Job {
        let id = app
            .suggest_themes(channel.id, "space history", None, crate::BudgetConsent::Ask)
            .unwrap();
        wait_done(app, id)
    }

    fn wait_done(app: &Bardo, id: bardo_domain::JobId) -> bardo_domain::Job {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(job) = app
                .jobs()
                .into_iter()
                .find(|job| job.id() == id && !job.state().is_active())
            {
                return job;
            }
            assert!(std::time::Instant::now() < deadline, "job {id} never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_openai_route_offers_the_plan_once_signed_in_and_keeps_the_choice() {
        use bardo_domain::{ClaudeRoute, ClaudeRouteSwitches};
        let h = Harness::new();
        let (mut app, _) = start_with_route(&h);
        let view = app.openai_route().unwrap();
        assert_eq!(
            view.first,
            ClaudeRoute::ApiKey,
            "the key until the user picks"
        );
        assert!(!view.plan_ready && view.key_saved);
        assert!(!view.switches.to_plan && !view.switches.to_key);
        assert!(matches!(
            app.set_openai_route(ClaudeRoute::Plan),
            Err(OpenAiRouteError::PlanNotReady)
        ));
        sign_in(&mut app).unwrap().unwrap();
        assert!(app.openai_route().unwrap().plan_ready);
        app.set_openai_route(ClaudeRoute::Plan).unwrap();
        let switches = ClaudeRouteSwitches {
            to_plan: false,
            to_key: true,
        };
        app.set_openai_switches(switches).unwrap();
        drop(app);
        let (app, _) = start_with_route(&h);
        let view = app.openai_route().unwrap();
        assert_eq!(view.first, ClaudeRoute::Plan);
        assert_eq!(view.switches, switches);
    }

    #[test]
    fn with_the_route_off_the_openai_route_is_neither_shown_nor_set() {
        use bardo_domain::ClaudeRoute;
        let h = Harness::new();
        let mut app = h.start();
        assert!(app.openai_route().is_none());
        assert!(matches!(
            app.set_openai_route(ClaudeRoute::Plan),
            Err(OpenAiRouteError::NotOffered)
        ));
        assert!(matches!(
            app.set_openai_switches(bardo_domain::ClaudeRouteSwitches::default()),
            Err(OpenAiRouteError::NotOffered)
        ));
    }

    fn idea_records(h: &Harness, app: &Bardo) -> Vec<bardo_domain::CostRecord> {
        use bardo_domain::CostRepository;
        h.db.costs_between(
            app.profile().id,
            std::time::SystemTime::UNIX_EPOCH,
            // `at < to` in whole milliseconds: a record of this very
            // millisecond would be left out.
            std::time::SystemTime::now() + std::time::Duration::from_secs(60),
        )
        .unwrap()
        .into_iter()
        .filter(|record| record.purpose == bardo_domain::CostPurpose::ThemeIdeas)
        .collect()
    }

    fn plan_limit() -> bardo_domain::ProviderFailure {
        bardo_domain::ProviderFailure::new(
            bardo_domain::ProviderFailureKind::LimitReached,
            "subscription_sharing_usage_limit_exceeded: the usage limit is reached",
        )
        .limited(bardo_domain::LimitReason::PlanLimit { resets_at: None })
        .by(Provider::ChatGptPlan)
    }

    #[test]
    fn with_its_switch_on_a_plan_limit_moves_the_job_to_the_key_and_costs_say_so() {
        use bardo_domain::{ClaudeRoute, ClaudeRouteSwitches, JobState};
        let h = Harness::new();
        let (mut app, openai) = start_with_route(&h);
        sign_in(&mut app).unwrap().unwrap();
        app.set_openai_route(ClaudeRoute::Plan).unwrap();
        app.set_openai_switches(ClaudeRouteSwitches {
            to_plan: false,
            to_key: true,
        })
        .unwrap();
        openai.plan.failing(plan_limit());
        let job = suggest(&app, &channel(&app, "Space Archives"));
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(openai.plan.sent().len(), 1, "the refused one");
        assert_eq!(*openai.sol.keys.lock().unwrap(), [OPENAI_KEY]);
        let ideas = idea_records(&h, &app);
        assert_eq!(ideas.len(), 1);
        assert_eq!(ideas[0].provider, Provider::OpenAi, "the key paid it");
        assert_eq!(
            app.job_ran_on(job.id()),
            [(ClaudeRoute::ApiKey, Provider::ChatGptPlan)]
        );
    }

    #[test]
    fn the_switch_to_the_key_stops_at_openais_budget() {
        use bardo_domain::{ClaudeRoute, ClaudeRouteSwitches, JobState};
        let h = Harness::new();
        let (mut app, openai) = start_with_route(&h);
        sign_in(&mut app).unwrap().unwrap();
        app.set_openai_route(ClaudeRoute::Plan).unwrap();
        app.set_openai_switches(ClaudeRouteSwitches {
            to_plan: false,
            to_key: true,
        })
        .unwrap();
        app.set_budget(Provider::OpenAi, "0.01").unwrap();
        openai.plan.failing(plan_limit());
        let job = suggest(&app, &channel(&app, "Space Archives"));
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert!(
            failure.detail.contains("not moved to the API key"),
            "{failure:?}"
        );
        assert!(openai.sol.requests().is_empty(), "nothing paid");
        assert!(idea_records(&h, &app).is_empty());
    }

    #[test]
    fn signing_out_of_the_plan_puts_the_openai_route_back_on_the_key() {
        use bardo_domain::ClaudeRoute;
        let h = Harness::new();
        let (mut app, _) = start_with_route(&h);
        sign_in(&mut app).unwrap().unwrap();
        app.set_openai_route(ClaudeRoute::Plan).unwrap();
        app.disconnect_plan(PLAN).unwrap();
        assert_eq!(app.openai_route().unwrap().first, ClaudeRoute::ApiKey);
        drop(app);
        let (app, _) = start_with_route(&h);
        assert_eq!(app.openai_route().unwrap().first, ClaudeRoute::ApiKey);
    }

    #[test]
    fn a_job_on_the_chatgpt_plan_costs_nothing_and_a_limit_offers_the_key_for_that_job() {
        use bardo_domain::{ClaudeRoute, JobFailureKind, JobState};
        let h = Harness::new();
        let (mut app, openai) = start_with_route(&h);
        sign_in(&mut app).unwrap().unwrap();
        app.set_openai_route(ClaudeRoute::Plan).unwrap();
        let channel = channel(&app, "Space Archives");

        let job = suggest(&app, &channel);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(openai.plan.sent().len(), 1);
        assert!(openai.sol.requests().is_empty(), "nothing on the key");
        let month = bardo_domain::Month::of(std::time::SystemTime::now());
        let costs = app.costs(month).unwrap();
        let runs = costs.chatgpt_plan.unwrap();
        assert_eq!(runs.runs, 1);
        let openai_spent = costs
            .providers
            .iter()
            .find(|spend| spend.provider == Provider::OpenAi)
            .map(|spend| spend.spent);
        assert_eq!(
            openai_spent,
            Some(bardo_domain::Money::ZERO),
            "the plan's runs cost nothing"
        );

        openai.plan.failing(plan_limit());
        // Another channel, so its ideas are not the first job's again.
        let channel = self::channel(&app, "Ocean Archives");
        let job = suggest(&app, &channel);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::ChatGptPlanLimit
        );
        assert!(openai.sol.requests().is_empty(), "no money without a yes");
        let offer = app.claude_route_offer(&job).unwrap();
        assert_eq!(offer.plan, Provider::ChatGptPlan);
        assert_eq!(offer.other, Some(ClaudeRoute::ApiKey));
        assert!(offer.usage_page.is_some());
        assert!(!offer.waits_for_reset, "OpenAI gives no reset time");
        app.retry_job_on_other_route(job.id(), crate::BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, job.id());
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(openai.sol.requests().len(), 1);
        assert_eq!(*openai.sol.keys.lock().unwrap(), [OPENAI_KEY]);
    }
}
