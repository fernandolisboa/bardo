//! Network connection use cases (ADR-0008, PRD story 83): the profile's
//! app credentials per network, and signing a network account in, checking
//! it, and disconnecting it.
//!
//! Signing in waits for the user, so it is not a job: a job resumes after a
//! restart, and a consent cannot (its callback listener and PKCE verifier
//! end with the app). Like a key test, each step is prepared here, run on a
//! background thread and handed back. A network signs in either in the
//! browser (YouTube) or with a token the user pastes from the network's
//! developer tools (Instagram), which may reach several accounts for the
//! user to choose from.
//!
//! Tokens go only to the secret store and the redactor; the database keeps
//! the connection's state. A refresh the network refuses marks the account
//! "reconnect needed" instead of failing each job that needs it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AppCredentials, AppCredentialsFieldError, ConnectedIdentity, ConnectionSecrets,
    ConnectionStatus, ConsentCallback, ConsentError, ConsentPages, ConsentReceiver, ConsentRequest,
    Forgotten, Network, NetworkAccount, NetworkAccountId, NetworkConnection,
    NetworkConnectionRepository, NetworkSignIn, PastedTokenError, ProfileId, Redactor,
    RepositoryError, SecretStoreError, SecretText, SignInFailure, SignInFailureKind, TokenGrant,
    TokenSet, TokenSetTooLarge, YouTubeDataStore, YouTubeRetention, authorization_current,
    keep_since, parse_pasted_token,
};

use crate::{Bardo, KeyState, Text};

/// How long a sign-in waits for the user to consent in the browser.
pub const CONSENT_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, thiserror::Error)]
pub enum ConnectionError {
    /// The typed app credentials break one or more field rules.
    #[error("invalid app credentials: {0:?}")]
    Invalid(Vec<AppCredentialsFieldError>),
    /// Bardo does not sign in to this network (yet).
    #[error("{0:?} has no sign-in")]
    NotOffered(Network),
    #[error("network account not found")]
    AccountNotFound,
    /// The network's app credentials are not saved in Settings.
    #[error("no app credentials for {0:?}")]
    NoAppCredentials(Network),
    #[error("the account is not connected")]
    NotConnected,
    /// The network refused a refresh; signing in again fixes it.
    #[error("the account needs to reconnect")]
    ReconnectNeeded(Network),
    #[error(transparent)]
    Consent(#[from] ConsentError),
    /// The user unticked some of the permissions on the consent screen (or
    /// in the developer tools that made the pasted token).
    #[error("not every scope was granted")]
    MissingScopes(Network),
    /// The pasted token is empty or not a token.
    #[error("the pasted token is not usable: {0:?}")]
    PastedToken(PastedTokenError),
    /// The pasted token reaches no Facebook Page.
    #[error("the token reaches no Page")]
    NoPages,
    /// None of the Pages the token reaches has an Instagram professional
    /// account linked.
    #[error("no Page has a linked account")]
    NoLinkedAccount,
    /// The account offered for choosing is gone: the choice was cancelled
    /// or replaced.
    #[error("that account is no longer offered")]
    ChoiceGone,
    /// A call to the network failed. The detail is already redacted.
    #[error("{1}")]
    SignIn(Network, SignInFailure),
    #[error(transparent)]
    TooLarge(#[from] TokenSetTooLarge),
    #[error(transparent)]
    Store(SecretStoreError),
    /// YouTube waits until the user accepts Bardo's privacy policy
    /// (ADR-0012).
    #[error("the privacy policy is not accepted")]
    PrivacyNotAccepted,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl ConnectionError {
    /// What the screen says, or `None` for field errors, which are shown
    /// next to their fields.
    pub fn message(&self) -> Option<Text> {
        Some(match self {
            ConnectionError::Invalid(_) => return None,
            ConnectionError::NotOffered(_) => Text::ConnectionNotOffered,
            ConnectionError::AccountNotFound => Text::NetworkAccountNotFound,
            ConnectionError::NoAppCredentials(network) => {
                Text::ConnectionNeedsAppCredentials(*network)
            }
            ConnectionError::NotConnected => Text::ConnectionNotConnected,
            ConnectionError::ReconnectNeeded(network) => Text::ConnectionReconnectHint(*network),
            ConnectionError::Consent(ConsentError::Denied(_)) => Text::ConnectionDenied,
            ConnectionError::Consent(ConsentError::TimedOut) => Text::ConnectionTimedOut,
            ConnectionError::Consent(ConsentError::Cancelled) => Text::ConnectionCancelled,
            ConnectionError::Consent(ConsentError::Listen(_)) => Text::ConnectionListenFailed,
            ConnectionError::Consent(ConsentError::PortInUse(_)) => Text::ConnectionPortInUse,
            ConnectionError::MissingScopes(network) => Text::ConnectionMissingScopes(*network),
            ConnectionError::PastedToken(error) => Text::PastedTokenError(*error),
            ConnectionError::NoPages => Text::ConnectionNoPages,
            ConnectionError::NoLinkedAccount => Text::ConnectionNoLinkedAccount,
            ConnectionError::ChoiceGone => Text::ConnectionChoiceGone,
            ConnectionError::SignIn(network, failure) => {
                Text::SignInFailure(*network, failure.kind)
            }
            ConnectionError::TooLarge(_) => Text::ConnectionTokensTooLarge,
            ConnectionError::Store(_) => Text::ConnectionStoreFailed,
            ConnectionError::PrivacyNotAccepted => Text::PrivacyNotAccepted,
            ConnectionError::Repository(_) => Text::ConnectionNotSaved,
        })
    }

    pub fn field_errors(&self) -> &[AppCredentialsFieldError] {
        match self {
            ConnectionError::Invalid(errors) => errors,
            _ => &[],
        }
    }
}

/// What a network account card shows about its connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    /// Bardo does not sign in to this network: export only.
    Unavailable,
    NotConnected,
    /// Waiting for the user's consent in the browser, or checking a pasted
    /// token.
    Connecting,
    /// The pasted token reaches several accounts: the user picks one.
    Choosing {
        choices: Vec<AccountChoice>,
    },
    /// Signed in; the network's name for who the tokens act as.
    Connected {
        channel: String,
    },
    /// The network refused a refresh.
    ReconnectNeeded {
        channel: String,
    },
}

/// An account a pasted token reaches, as the card offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountChoice {
    /// The network's name for the account, e.g. `@username`.
    pub name: String,
    /// Where it was found: the Facebook Page it is linked to.
    pub via: String,
}

/// One row of Settings › Networks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppCredentialsStatus {
    pub network: Network,
    /// Saved credentials show the secret's last four characters.
    pub state: KeyState,
}

/// How a disconnection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disconnected {
    /// False when the network could not be reached to revoke the tokens,
    /// or when revoking would end other connections too. Bardo forgot them
    /// anyway; the user can revoke access from the network's account
    /// settings.
    pub revoked: bool,
    /// Revoking was skipped because the network revokes app-wide and
    /// another account of this profile on the network is still connected.
    pub kept_for_others: bool,
    /// Revoking failed on the app credentials: removed from Settings, or
    /// no longer accepted by a network that revokes with them (TikTok).
    pub credentials_refused: bool,
}

/// Everything that touches tokens, shared with background work: it reads
/// and writes the secret store and the connection state, and refreshes.
#[derive(Clone)]
pub(crate) struct Connections {
    owner: ProfileId,
    secrets: Arc<dyn ConnectionSecrets>,
    states: Arc<dyn NetworkConnectionRepository>,
    sign_ins: Arc<[Arc<dyn NetworkSignIn>]>,
    redactor: Redactor,
    /// One refresh at a time, so two callers never spend the same refresh
    /// token (networks that rotate it would refuse the second).
    refreshing: Arc<Mutex<()>>,
    /// What a YouTube disconnection deletes (ADR-0012).
    youtube_data: Arc<dyn YouTubeDataStore>,
}

impl Connections {
    fn sign_in(&self, network: Network) -> Result<Arc<dyn NetworkSignIn>, ConnectionError> {
        self.sign_ins
            .iter()
            .find(|sign_in| sign_in.network() == network)
            .cloned()
            .ok_or(ConnectionError::NotOffered(network))
    }

    fn store_failure(&self, action: &str, error: SecretStoreError) -> ConnectionError {
        let cause = self.redactor.redact(&error.0.to_string());
        tracing::warn!(error = %cause, "could not {action} in the secret store");
        ConnectionError::Store(SecretStoreError(cause.into()))
    }

    /// A network call's failure, with every known secret masked, logged.
    fn sign_in_failure(&self, network: Network, failure: SignInFailure) -> ConnectionError {
        let failure = SignInFailure::new(failure.kind, self.redactor.redact(&failure.detail));
        tracing::warn!(
            network = network.code(),
            kind = ?failure.kind,
            detail = %failure.detail,
            "network sign-in call failed"
        );
        ConnectionError::SignIn(network, failure)
    }

    /// The saved app credentials, masked from then on.
    fn app_credentials(&self, network: Network) -> Result<AppCredentials, ConnectionError> {
        let credentials = self
            .secrets
            .app_credentials(self.owner, network)
            .map_err(|error| self.store_failure("read app credentials", error))?
            .ok_or(ConnectionError::NoAppCredentials(network))?;
        self.redactor.add_parts(&credentials.sensitive_parts());
        Ok(credentials)
    }

    fn state(&self, account: NetworkAccountId) -> Result<NetworkConnection, ConnectionError> {
        self.states
            .get(account)?
            .filter(|connection| connection.owner == self.owner)
            .ok_or(ConnectionError::NotConnected)
    }

    /// Who the account is connected as on the network.
    pub(crate) fn identity(
        &self,
        account: &NetworkAccount,
    ) -> Result<ConnectedIdentity, ConnectionError> {
        Ok(self.state(account.id)?.identity)
    }

    /// The account's stored connection, for a diagnostic export (issue
    /// #140). Its tokens and the network's app credentials are taught to
    /// the redactor first, so the export masks them even when nothing has
    /// used them since Bardo started. A store that cannot be read is
    /// skipped: those secrets were never loaded, so no text holds them.
    pub(crate) fn connection_for_diagnostics(
        &self,
        account: &NetworkAccount,
    ) -> Result<Option<NetworkConnection>, RepositoryError> {
        let Some(connection) = self
            .states
            .get(account.id)?
            .filter(|connection| connection.owner == self.owner)
        else {
            return Ok(None);
        };
        if let Ok(Some(tokens)) = self.secrets.tokens(self.owner, account.id) {
            self.redactor.add_parts(&tokens.sensitive_parts());
        }
        if let Ok(Some(credentials)) = self.secrets.app_credentials(self.owner, account.network) {
            self.redactor.add_parts(&credentials.sensitive_parts());
        }
        Ok(Some(connection))
    }

    /// The account's tokens, fresh: refreshed first when they expire
    /// within the network's `refresh_margin`. A refused refresh marks the
    /// account "reconnect needed". Blocks on the network when refreshing.
    pub(crate) fn access_token(
        &self,
        account: &NetworkAccount,
    ) -> Result<TokenSet, ConnectionError> {
        let _one_at_a_time = self
            .refreshing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let network = account.network;
        let state = self.state(account.id)?;
        if state.status == ConnectionStatus::ReconnectNeeded {
            return Err(ConnectionError::ReconnectNeeded(network));
        }
        let tokens = self
            .secrets
            .tokens(self.owner, account.id)
            .map_err(|error| self.store_failure("read tokens", error))?
            .ok_or(ConnectionError::NotConnected)?;
        self.redactor.add_parts(&tokens.sensitive_parts());
        let sign_in = self.sign_in(network);
        let margin = sign_in
            .as_ref()
            .map_or(TokenSet::REFRESH_MARGIN, |sign_in| sign_in.refresh_margin());
        let now = bardo_domain::now();
        if !tokens.needs_refresh_within(now, margin) {
            return Ok(tokens);
        }
        let sign_in = sign_in?;
        let credentials = self.app_credentials(network)?;
        match sign_in.refresh(&credentials, &tokens, &state.identity) {
            Ok(grant) => {
                let fresh = tokens.refreshed(&grant, now);
                self.redactor.add_parts(&fresh.sensitive_parts());
                fresh.encode()?;
                self.secrets
                    .set_tokens(self.owner, account.id, &fresh)
                    .map_err(|error| self.store_failure("save tokens", error))?;
                self.states.save(&NetworkConnection {
                    expires_at: fresh.expires_at(),
                    refreshed_at: Some(now),
                    ..state
                })?;
                tracing::info!(network = account.network.code(), "refreshed network tokens");
                Ok(fresh)
            }
            Err(failure) if failure.kind == SignInFailureKind::Refused => {
                let _ = self.sign_in_failure(network, failure);
                self.mark_reconnect_needed(state)?;
                Err(ConnectionError::ReconnectNeeded(network))
            }
            // Still valid for a while: renewing early failed, so the next
            // use tries again.
            Err(failure) if !tokens.needs_refresh(now) => {
                let _ = self.sign_in_failure(network, failure);
                Ok(tokens)
            }
            Err(failure) => Err(self.sign_in_failure(network, failure)),
        }
    }

    /// The account's stored connection status, if it has one.
    pub(crate) fn status(&self, account: NetworkAccountId) -> Option<ConnectionStatus> {
        self.state(account).ok().map(|connection| connection.status)
    }

    /// Marks "reconnect needed" every connection whose tokens are not in
    /// the secret store: a backup restored on another computer brings the
    /// connections, never their tokens (ADR-0010). A store that cannot be
    /// read changes nothing. Returns how many were marked.
    pub(crate) fn mark_signed_out(&self) -> Result<usize, RepositoryError> {
        let mut marked = 0;
        for network in Network::sign_in_networks() {
            for account in self.states.connected_on(self.owner, network)? {
                let Some(state) = self
                    .states
                    .get(account)?
                    .filter(|state| state.owner == self.owner)
                else {
                    continue;
                };
                if state.status != ConnectionStatus::Connected
                    || !matches!(self.secrets.tokens(self.owner, account), Ok(None))
                {
                    continue;
                }
                self.states.save(&NetworkConnection {
                    status: ConnectionStatus::ReconnectNeeded,
                    ..state
                })?;
                marked += 1;
            }
        }
        Ok(marked)
    }

    fn mark_reconnect_needed(&self, state: NetworkConnection) -> Result<(), ConnectionError> {
        tracing::warn!(account = %state.account, "the network refused a refresh; reconnect needed");
        self.states.save(&NetworkConnection {
            status: ConnectionStatus::ReconnectNeeded,
            ..state
        })?;
        Ok(())
    }

    /// Keeps a new connection: tokens to the secret store first, then the
    /// state, so the database never names a connection whose tokens are
    /// missing.
    fn keep(
        &self,
        account: &NetworkAccount,
        tokens: &TokenSet,
        scopes: Vec<String>,
        identity: ConnectedIdentity,
        now: SystemTime,
    ) -> Result<NetworkConnection, ConnectionError> {
        tokens.encode()?;
        self.secrets
            .set_tokens(self.owner, account.id, tokens)
            .map_err(|error| self.store_failure("save tokens", error))?;
        let connection = NetworkConnection {
            account: account.id,
            owner: self.owner,
            status: ConnectionStatus::Connected,
            identity,
            scopes,
            expires_at: tokens.expires_at(),
            connected_at: now,
            refreshed_at: None,
        };
        self.states.save(&connection)?;
        tracing::info!(
            network = account.network.code(),
            "connected network account"
        );
        Ok(connection)
    }

    /// Keeps the account a pasted token reached: its own token (a Page's)
    /// acts, the long-lived user token renews it.
    fn keep_pasted(
        &self,
        account: &NetworkAccount,
        choice: &PendingChoice,
        identity: ConnectedIdentity,
        token: SecretText,
    ) -> Result<NetworkConnection, ConnectionError> {
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: token,
                refresh_token: Some(choice.user.access_token.clone()),
                expires_in: choice.user.expires_in,
                scopes: Vec::new(),
            },
            choice.granted_at,
        );
        self.keep(
            account,
            &tokens,
            choice.user.scopes.clone(),
            identity,
            bardo_domain::now(),
        )
    }

    /// Revokes tokens that will not be kept. Best effort: nothing else
    /// holds them, so a failure leaves them unused until they expire.
    fn discard(
        &self,
        network: Network,
        sign_in: &dyn NetworkSignIn,
        credentials: &AppCredentials,
        tokens: &TokenSet,
    ) {
        if let Err(failure) = sign_in.revoke(Some(credentials), tokens) {
            let _ = self.sign_in_failure(network, failure);
        }
    }

    /// Whether another account of this profile on `account`'s network is
    /// connected, so an app-wide revocation would end it too.
    fn shares_access(&self, account: &NetworkAccount) -> Result<bool, ConnectionError> {
        Ok(self
            .states
            .connected_on(self.owner, account.network)?
            .into_iter()
            .any(|other| other != account.id))
    }

    fn disconnect(&self, account: &NetworkAccount) -> Result<Disconnected, ConnectionError> {
        // A refresh in flight would write the tokens back after they are
        // forgotten.
        let _one_at_a_time = self
            .refreshing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let sign_in = self.sign_in(account.network)?;
        let tokens = self
            .secrets
            .tokens(self.owner, account.id)
            .map_err(|error| self.store_failure("read tokens", error))?;
        let kept_for_others = sign_in.revokes_app_wide() && self.shares_access(account)?;
        let mut credentials_refused = false;
        let revoked = match &tokens {
            Some(_) if kept_for_others => false,
            Some(tokens) => {
                self.redactor.add_parts(&tokens.sensitive_parts());
                // Removed or unreadable app credentials do not stop a
                // disconnect; a network that revokes with them (TikTok)
                // reports it could not, and Bardo forgets the tokens.
                let credentials = self.app_credentials(account.network).ok();
                match sign_in.revoke(credentials.as_ref(), tokens) {
                    Ok(()) => true,
                    Err(failure) => {
                        credentials_refused = failure.kind == SignInFailureKind::ClientRejected;
                        let _ = self.sign_in_failure(account.network, failure);
                        false
                    }
                }
            }
            None => true,
        };
        self.secrets
            .delete_tokens(self.owner, account.id)
            .map_err(|error| self.store_failure("delete tokens", error))?;
        self.states.delete(account.id)?;
        // What the authorization gave goes with it (policy III.D.2).
        if account.network == Network::YouTube {
            self.forget_youtube_account(account.id, bardo_domain::now());
        }
        tracing::info!(
            network = account.network.code(),
            revoked,
            kept_for_others,
            credentials_refused,
            "disconnected network account"
        );
        Ok(Disconnected {
            revoked,
            kept_for_others,
            credentials_refused,
        })
    }
}

impl Connections {
    /// Deletes what Bardo read through the YouTube account's
    /// authorization. A failure is logged: the next upkeep tries again.
    fn forget_youtube_account(&self, account: NetworkAccountId, now: SystemTime) -> Forgotten {
        match self.youtube_data.forget_account(account, keep_since(now)) {
            Ok(forgotten) => forgotten,
            Err(error) => {
                tracing::warn!("could not delete a YouTube account's data: {error}");
                Forgotten::default()
            }
        }
    }

    /// Asks YouTube whether the connection still works: renews its tokens
    /// when due and reads who they act as, keeping a changed channel
    /// title. A refused renewal marks it "reconnect needed".
    fn confirm(&self, account: &NetworkAccount) {
        let tokens = match self.access_token(account) {
            Ok(tokens) => tokens,
            Err(error) => {
                tracing::info!(error = %error, "could not confirm a YouTube connection");
                return;
            }
        };
        let Ok(sign_in) = self.sign_in(account.network) else {
            return;
        };
        match sign_in.identity(tokens.access_token()) {
            Ok(identity) => {
                if let Ok(state) = self.state(account.id)
                    && state.identity != identity
                {
                    let _ = self.states.save(&NetworkConnection { identity, ..state });
                }
            }
            Err(failure) => {
                let _ = self.sign_in_failure(account.network, failure);
            }
        }
    }

    /// Whether background work may call `network`: YouTube only once the
    /// stored profile accepted the privacy policy (ADR-0012), read fresh
    /// since the window and the agent each hold their own copy.
    pub(crate) fn may_call(&self, network: Network) -> bool {
        network != Network::YouTube
            || self
                .youtube_data
                .privacy_accepted(self.owner)
                .unwrap_or_else(|error| {
                    tracing::warn!("could not read the privacy policy's acceptance: {error}");
                    false
                })
    }

    /// Whether any account of the owner on `network` has a connection.
    pub(crate) fn has_any(&self, network: Network) -> Result<bool, RepositoryError> {
        Ok(!self.states.connected_on(self.owner, network)?.is_empty())
    }

    /// Deletes every YouTube datum of the owner (ADR-0012).
    pub(crate) fn forget_all_youtube(&self) -> Result<Forgotten, RepositoryError> {
        self.youtube_data.forget_all(self.owner)
    }

    /// Forgets a connection whose authorization went unconfirmed past the
    /// policy's limit, with what it read: its tokens no longer work, or
    /// cannot be shown to. `None` when a renewal confirmed it meanwhile.
    fn forget_lapsed(&self, account: NetworkAccountId, now: SystemTime) -> Option<Forgotten> {
        let _one_at_a_time = self
            .refreshing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // A sync may have renewed it since the upkeep looked.
        if let Ok(state) = self.state(account)
            && authorization_current(&state, now)
        {
            return None;
        }
        if let Err(error) = self.secrets.delete_tokens(self.owner, account) {
            let _ = self.store_failure("delete tokens", error);
        }
        if let Err(error) = self.states.delete(account) {
            tracing::warn!("could not forget a lapsed connection: {error}");
        }
        tracing::info!("forgot a YouTube connection not confirmed for 30 days");
        Some(self.forget_youtube_account(account, now))
    }
}

/// The YouTube upkeep, ready to run on a background thread (ADR-0012):
/// reconfirms each YouTube connection, forgets one whose authorization
/// lapsed with what it read, then deletes the YouTube data the retention
/// rule no longer allows. Bardo runs it when it opens and once a day; the
/// background agent once a day while Bardo is closed.
pub struct YouTubeUpkeep {
    accounts: Vec<NetworkAccount>,
    connections: Connections,
    /// Whether it may call YouTube: only once the user accepted the
    /// privacy policy. Deleting needs no call.
    confirm: bool,
}

impl YouTubeUpkeep {
    /// What it deleted. Failures are logged; the next upkeep tries again.
    pub fn run(self) -> Forgotten {
        let connections = &self.connections;
        let now = bardo_domain::now();
        let mut forgotten = Forgotten::default();
        let mut authorized = Vec::new();
        for account in &self.accounts {
            if self.confirm {
                connections.confirm(account);
            }
            match connections.state(account.id) {
                Ok(state) if authorization_current(&state, now) => authorized.push(account.id),
                Ok(_) => match connections.forget_lapsed(account.id, now) {
                    Some(lapsed) => forgotten = forgotten + lapsed,
                    None => authorized.push(account.id),
                },
                Err(_) => {}
            }
        }
        let rule = YouTubeRetention::at(now, authorized);
        match connections
            .youtube_data
            .forget_expired(connections.owner, &rule)
        {
            Ok(expired) => forgotten = forgotten + expired,
            Err(error) => tracing::warn!("could not delete expired YouTube data: {error}"),
        }
        if !forgotten.is_empty() {
            tracing::info!(?forgotten, "deleted YouTube data past its time");
        }
        forgotten
    }
}

/// A sign-in in progress for `Bardo`'s view.
struct Attempt {
    generation: u64,
    cancel: Arc<AtomicBool>,
}

/// Accounts a pasted token reaches, waiting for the user to pick one. The
/// tokens stay in memory only, wiped when dropped.
struct PendingChoice {
    /// The long-lived user token and its lifetime.
    user: TokenGrant,
    accounts: Vec<(ConnectedIdentity, String, SecretText)>,
    /// When the user token was granted.
    granted_at: SystemTime,
}

/// What `Bardo` holds for connections.
pub(crate) struct ConnectionBook {
    connections: Connections,
    consent: Arc<dyn ConsentReceiver>,
    credentials: HashMap<Network, KeyState>,
    attempts: HashMap<NetworkAccountId, Attempt>,
    choices: HashMap<NetworkAccountId, PendingChoice>,
    generations: u64,
}

impl ConnectionBook {
    /// The token side, for background work.
    pub(crate) fn connections(&self) -> &Connections {
        &self.connections
    }

    /// Reads which app credentials are saved and teaches the redactor each
    /// of them. A store that cannot be read shows the network as
    /// unreadable.
    pub(crate) fn load(
        owner: ProfileId,
        secrets: Arc<dyn ConnectionSecrets>,
        states: Arc<dyn NetworkConnectionRepository>,
        sign_ins: Vec<Arc<dyn NetworkSignIn>>,
        consent: Arc<dyn ConsentReceiver>,
        redactor: Redactor,
        youtube_data: Arc<dyn YouTubeDataStore>,
    ) -> Self {
        let credentials = Network::sign_in_networks()
            .map(|network| {
                let state = match secrets.app_credentials(owner, network) {
                    Ok(Some(credentials)) => {
                        redactor.add_parts(&credentials.sensitive_parts());
                        KeyState::Saved {
                            hint: credentials.hint(),
                        }
                    }
                    Ok(None) => KeyState::NotSet,
                    Err(error) => {
                        tracing::warn!(
                            network = network.code(),
                            error = %redactor.redact(&error.to_string()),
                            "could not read the app credentials"
                        );
                        KeyState::Unreadable
                    }
                };
                (network, state)
            })
            .collect();
        Self {
            connections: Connections {
                owner,
                secrets,
                states,
                sign_ins: sign_ins.into(),
                redactor,
                refreshing: Arc::default(),
                youtube_data,
            },
            consent,
            credentials,
            attempts: HashMap::new(),
            choices: HashMap::new(),
            generations: 0,
        }
    }

    /// Whether the account has a connection, even one needing reconnect.
    pub(crate) fn is_connected(&self, account: NetworkAccountId) -> Result<bool, RepositoryError> {
        Ok(self.connections.states.get(account)?.is_some())
    }
}

/// A sign-in ready to run. The UI opens `consent_url` in the browser, runs
/// `run` on a background thread and hands the result to
/// `Bardo::record_connect`.
pub struct ConnectAttempt {
    account: NetworkAccount,
    generation: u64,
    callback: Box<dyn ConsentCallback>,
    request: ConsentRequest,
    credentials: AppCredentials,
    sign_in: Arc<dyn NetworkSignIn>,
    connections: Connections,
    cancel: Arc<AtomicBool>,
    pages: ConsentPages,
    timeout: Duration,
}

impl std::fmt::Debug for ConnectAttempt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectAttempt")
            .field("account", &self.account.id)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

/// How a sign-in ended, for `Bardo::record_connect`.
#[derive(Debug)]
pub struct ConnectResult {
    pub account: NetworkAccountId,
    generation: u64,
    pub outcome: Result<ConnectedIdentity, ConnectionError>,
}

impl ConnectAttempt {
    /// The network's consent page, for the system browser.
    pub fn consent_url(&self) -> &str {
        &self.request.url
    }

    pub fn account(&self) -> NetworkAccountId {
        self.account.id
    }

    /// Waits for the consent, trades the code for tokens, looks up the
    /// connected channel and keeps the connection. Blocks for up to
    /// `CONSENT_TIMEOUT`, or until cancelled.
    pub fn run(mut self) -> ConnectResult {
        let callback = std::mem::replace(&mut self.callback, Box::new(Spent));
        let outcome = self.finish(callback);
        if let Err(error) = &outcome {
            tracing::info!(
                network = self.account.network.code(),
                error = %error,
                "sign-in did not finish"
            );
        }
        ConnectResult {
            account: self.account.id,
            generation: self.generation,
            outcome,
        }
    }

    fn finish(
        &self,
        callback: Box<dyn ConsentCallback>,
    ) -> Result<ConnectedIdentity, ConnectionError> {
        let network = self.account.network;
        let redirect_uri = callback.redirect_uri().to_owned();
        let code = callback
            .wait(&self.request.state, self.timeout, &self.cancel, &self.pages)?
            .code;
        let connections = &self.connections;
        connections.redactor.add_parts(&[code.expose()]);
        let grant = self
            .sign_in
            .browser()
            .ok_or(ConnectionError::NotOffered(network))?
            .exchange(
                &self.credentials,
                &code,
                &self.request.verifier,
                &redirect_uri,
            )
            .map_err(|failure| connections.sign_in_failure(network, failure))?;
        let now = bardo_domain::now();
        let tokens = TokenSet::granted(&grant, now);
        connections.redactor.add_parts(&tokens.sensitive_parts());
        // From here on the tokens exist at the network: any way out that
        // does not keep them revokes them.
        let kept = (|| {
            let missing = self
                .sign_in
                .scopes()
                .iter()
                .any(|scope| !grant.scopes.iter().any(|granted| granted == scope));
            if missing {
                return Err(ConnectionError::MissingScopes(network));
            }
            let identity = self
                .sign_in
                .identity(tokens.access_token())
                .map_err(|failure| connections.sign_in_failure(network, failure))?;
            if self.cancel.load(Ordering::Relaxed) {
                return Err(ConnectionError::Consent(ConsentError::Cancelled));
            }
            connections
                .keep(&self.account, &tokens, grant.scopes.clone(), identity, now)
                .map(|connection| connection.identity)
        })();
        if kept.is_err() {
            connections.discard(network, self.sign_in.as_ref(), &self.credentials, &tokens);
        }
        kept
    }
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
    ) -> Result<bardo_domain::ConsentAnswer, ConsentError> {
        Err(ConsentError::Cancelled)
    }
}

/// A pasted-token sign-in ready to run on a background thread: trades the
/// token for a long-lived one, checks the permissions and lists the
/// accounts it reaches. Hand the result to `Bardo::record_token_connect`.
pub struct TokenConnect {
    account: NetworkAccount,
    generation: u64,
    pasted: SecretText,
    credentials: AppCredentials,
    sign_in: Arc<dyn NetworkSignIn>,
    connections: Connections,
    cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for TokenConnect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenConnect")
            .field("account", &self.account.id)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

/// What a pasted token led to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenConnected {
    /// It reached one account, now connected.
    Connected(ConnectedIdentity),
    /// It reached several: the card offers them (`ConnectionState::Choosing`)
    /// and `Bardo::choose_account` connects one.
    Choose,
}

/// How a pasted-token sign-in ended, for `Bardo::record_token_connect`.
pub struct TokenConnectResult {
    pub account: NetworkAccountId,
    generation: u64,
    outcome: Result<TokenOutcome, ConnectionError>,
}

impl std::fmt::Debug for TokenConnectResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenConnectResult")
            .field("account", &self.account)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

/// What a pasted token reached. Nothing is kept on the background
/// thread: `Bardo::record_token_connect` keeps a single account only once
/// it knows the attempt was not cancelled or replaced.
enum TokenOutcome {
    One(PendingChoice),
    Choose(PendingChoice),
}

impl TokenConnect {
    pub fn account(&self) -> NetworkAccountId {
        self.account.id
    }

    /// Blocks on the network for a few calls.
    pub fn run(self) -> TokenConnectResult {
        let outcome = self.finish();
        if let Err(error) = &outcome {
            tracing::info!(
                network = self.account.network.code(),
                error = %error,
                "sign-in did not finish"
            );
        }
        TokenConnectResult {
            account: self.account.id,
            generation: self.generation,
            outcome,
        }
    }

    /// Nothing is revoked on the way out: the grant is the one the user
    /// made in the network's developer tools, and Meta revokes app-wide,
    /// which would end the profile's other connections too. Bardo just
    /// forgets the tokens.
    fn finish(&self) -> Result<TokenOutcome, ConnectionError> {
        let network = self.account.network;
        let connections = &self.connections;
        let pasted = self
            .sign_in
            .pasted()
            .ok_or(ConnectionError::NotOffered(network))?;
        let grant = pasted
            .exchange_pasted(&self.credentials, &self.pasted)
            .map_err(|failure| connections.sign_in_failure(network, failure))?;
        let granted_at = bardo_domain::now();
        connections
            .redactor
            .add_parts(&[grant.access_token.expose()]);
        let missing = self
            .sign_in
            .scopes()
            .iter()
            .any(|scope| !grant.scopes.iter().any(|granted| granted == scope));
        if missing {
            return Err(ConnectionError::MissingScopes(network));
        }
        let found = pasted
            .discover(grant.access_token.expose())
            .map_err(|failure| connections.sign_in_failure(network, failure))?;
        connections.redactor.add_parts(
            &found
                .iter()
                .map(|page| page.token.expose())
                .collect::<Vec<_>>(),
        );
        if found.is_empty() {
            return Err(ConnectionError::NoPages);
        }
        let accounts: Vec<_> = found
            .into_iter()
            .filter_map(|page| Some((page.identity?, page.via, page.token)))
            .collect();
        if self.cancel.load(Ordering::Relaxed) {
            return Err(ConnectionError::Consent(ConsentError::Cancelled));
        }
        let choice = PendingChoice {
            user: grant,
            accounts: Vec::new(),
            granted_at,
        };
        match accounts.len() {
            0 => Err(ConnectionError::NoLinkedAccount),
            1 => Ok(TokenOutcome::One(PendingChoice { accounts, ..choice })),
            _ => Ok(TokenOutcome::Choose(PendingChoice { accounts, ..choice })),
        }
    }
}

/// A connection check ready to run on a background thread: refreshes the
/// tokens when due and reads the connected channel again.
pub struct ConnectionCheck {
    account: NetworkAccount,
    sign_in: Arc<dyn NetworkSignIn>,
    connections: Connections,
}

impl ConnectionCheck {
    pub fn account(&self) -> NetworkAccountId {
        self.account.id
    }

    pub fn run(self) -> Result<ConnectedIdentity, ConnectionError> {
        let connections = &self.connections;
        let network = self.account.network;
        let tokens = connections.access_token(&self.account)?;
        match self.sign_in.identity(tokens.access_token()) {
            // A renamed channel or account keeps its id; another id means
            // the tokens now act as someone else (a Page linked to another
            // Instagram account), which the user must confirm by
            // reconnecting.
            Ok(identity) => {
                let state = connections.state(self.account.id)?;
                if identity.id != state.identity.id {
                    tracing::warn!(
                        network = network.code(),
                        "the tokens act as another account"
                    );
                    connections.mark_reconnect_needed(state)?;
                    return Err(ConnectionError::ReconnectNeeded(network));
                }
                connections.states.save(&NetworkConnection {
                    identity: identity.clone(),
                    ..state
                })?;
                Ok(identity)
            }
            // Refused, or the tokens reach no channel or account any more
            // (an Instagram account unlinked from its Page).
            Err(failure)
                if matches!(
                    failure.kind,
                    SignInFailureKind::Refused | SignInFailureKind::NoChannel
                ) =>
            {
                connections.mark_reconnect_needed(connections.state(self.account.id)?)?;
                let _ = connections.sign_in_failure(network, failure);
                Err(ConnectionError::ReconnectNeeded(network))
            }
            Err(failure) => Err(connections.sign_in_failure(network, failure)),
        }
    }
}

/// Renewals of the profile's connections, ready to run on a background
/// thread when the app starts: each one whose tokens expire within its
/// network's margin is refreshed, so a connection lasts as long as the app
/// is opened now and then, used or not (an Instagram user token runs out
/// about 60 days after it was traded).
pub struct ConnectionRenewal {
    accounts: Vec<NetworkAccount>,
    connections: Connections,
}

impl ConnectionRenewal {
    /// Blocks on the network for each renewal due; the others cost nothing.
    /// A refused renewal marks the account "reconnect needed".
    pub fn run(self) {
        for account in &self.accounts {
            if let Err(error) = self.connections.access_token(account) {
                tracing::info!(
                    network = account.network.code(),
                    error = %error,
                    "could not renew a connection"
                );
            }
        }
    }
}

/// A disconnection ready to run on a background thread: revokes the tokens
/// at the network and forgets them.
pub struct Disconnection {
    account: NetworkAccount,
    connections: Connections,
}

impl Disconnection {
    pub fn account(&self) -> NetworkAccountId {
        self.account.id
    }

    pub fn run(self) -> Result<Disconnected, ConnectionError> {
        self.connections.disconnect(&self.account)
    }
}

impl Bardo {
    /// The networks Bardo signs in to, with whether their app credentials
    /// are saved.
    pub fn app_credentials(&self) -> Vec<AppCredentialsStatus> {
        Network::sign_in_networks()
            .map(|network| AppCredentialsStatus {
                network,
                state: self
                    .connection_book
                    .credentials
                    .get(&network)
                    .cloned()
                    .unwrap_or(KeyState::NotSet),
            })
            .collect()
    }

    /// Validates and saves the network's app credentials, replacing earlier
    /// ones. Connections made with the earlier ones may need to reconnect.
    pub fn save_app_credentials(
        &mut self,
        network: Network,
        client_id: &str,
        client_secret: &str,
    ) -> Result<(), ConnectionError> {
        if !network.signs_in() {
            return Err(ConnectionError::NotOffered(network));
        }
        self.youtube_allowed(network)?;
        let credentials = AppCredentials::parse(network, client_id, client_secret)
            .map_err(ConnectionError::Invalid)?;
        let connections = &self.connection_book.connections;
        // Masked before the store sees them, in case its error quotes them.
        connections
            .redactor
            .add_parts(&credentials.sensitive_parts());
        connections
            .secrets
            .set_app_credentials(self.profile.id, network, &credentials)
            .map_err(|error| connections.store_failure("save app credentials", error))?;
        tracing::info!(network = network.code(), "saved app credentials");
        self.connection_book.credentials.insert(
            network,
            KeyState::Saved {
                hint: credentials.hint(),
            },
        );
        Ok(())
    }

    /// The network's saved app credentials, for a settings file (issue
    /// #162); `None` when none are saved or they cannot be read.
    pub(crate) fn saved_app_credentials(&self, network: Network) -> Option<AppCredentials> {
        let connections = &self.connection_book.connections;
        let credentials = connections
            .secrets
            .app_credentials(self.profile.id, network)
            .ok()??;
        connections
            .redactor
            .add_parts(&credentials.sensitive_parts());
        Some(credentials)
    }

    /// Saves app credentials read from a settings file. YouTube's are kept
    /// without the privacy policy: its features wait for the policy, as
    /// after a restore (ADR-0012).
    pub(crate) fn keep_app_credentials(
        &mut self,
        network: Network,
        credentials: &AppCredentials,
    ) -> Result<(), ConnectionError> {
        if !network.signs_in() {
            return Err(ConnectionError::NotOffered(network));
        }
        let connections = &self.connection_book.connections;
        connections
            .redactor
            .add_parts(&credentials.sensitive_parts());
        connections
            .secrets
            .set_app_credentials(self.profile.id, network, credentials)
            .map_err(|error| connections.store_failure("save app credentials", error))?;
        tracing::info!(
            network = network.code(),
            "saved app credentials from a settings file"
        );
        self.connection_book.credentials.insert(
            network,
            KeyState::Saved {
                hint: credentials.hint(),
            },
        );
        Ok(())
    }

    /// The account's connection and its tokens, for a settings file; `None`
    /// when it is not connected or its tokens cannot be read.
    pub(crate) fn saved_sign_in(
        &self,
        account: &NetworkAccount,
    ) -> Option<(NetworkConnection, TokenSet)> {
        let connections = &self.connection_book.connections;
        let state = connections.states.get(account.id).ok()??;
        let tokens = connections
            .secrets
            .tokens(self.profile.id, account.id)
            .ok()??;
        connections.redactor.add_parts(&tokens.sensitive_parts());
        Some((state, tokens))
    }

    /// Keeps a connection read from a settings file for `account`: tokens
    /// to the secret store first, then the state, as signing in does.
    pub(crate) fn keep_sign_in(
        &self,
        account: &NetworkAccount,
        connection: NetworkConnection,
        tokens: &TokenSet,
    ) -> Result<(), ConnectionError> {
        if !account.network.signs_in() {
            return Err(ConnectionError::NotOffered(account.network));
        }
        let connections = &self.connection_book.connections;
        tokens.encode()?;
        connections.redactor.add_parts(&tokens.sensitive_parts());
        connections
            .secrets
            .set_tokens(self.profile.id, account.id, tokens)
            .map_err(|error| connections.store_failure("save tokens", error))?;
        connections.states.save(&NetworkConnection {
            account: account.id,
            owner: self.profile.id,
            expires_at: tokens.expires_at(),
            ..connection
        })?;
        tracing::info!(
            network = account.network.code(),
            "kept a connection from a settings file"
        );
        Ok(())
    }

    pub fn remove_app_credentials(&mut self, network: Network) -> Result<(), ConnectionError> {
        let connections = &self.connection_book.connections;
        connections
            .secrets
            .delete_app_credentials(self.profile.id, network)
            .map_err(|error| connections.store_failure("remove app credentials", error))?;
        tracing::info!(network = network.code(), "removed app credentials");
        self.connection_book
            .credentials
            .insert(network, KeyState::NotSet);
        Ok(())
    }

    /// The account's connection as its card shows it.
    pub fn connection_state(
        &self,
        account: &NetworkAccount,
    ) -> Result<ConnectionState, ConnectionError> {
        if !account.network.signs_in() {
            return Ok(ConnectionState::Unavailable);
        }
        if self.connection_book.attempts.contains_key(&account.id) {
            return Ok(ConnectionState::Connecting);
        }
        let book = &self.connection_book;
        if let Some(choice) = book.choices.get(&account.id) {
            return Ok(ConnectionState::Choosing {
                choices: choice
                    .accounts
                    .iter()
                    .map(|(identity, via, _)| AccountChoice {
                        name: identity.name.clone(),
                        via: via.clone(),
                    })
                    .collect(),
            });
        }
        Ok(match book.connections.states.get(account.id)? {
            Some(connection) => match connection.status {
                ConnectionStatus::Connected => ConnectionState::Connected {
                    channel: connection.identity.name,
                },
                ConnectionStatus::ReconnectNeeded => ConnectionState::ReconnectNeeded {
                    channel: connection.identity.name,
                },
            },
            None => ConnectionState::NotConnected,
        })
    }

    /// Starts tracking a sign-in of the account, cancelling an earlier one:
    /// the card shows "connecting" until it is recorded.
    fn begin_attempt(&mut self, id: NetworkAccountId) -> (u64, Arc<AtomicBool>) {
        self.cancel_connect(id);
        let book = &mut self.connection_book;
        book.generations += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        book.attempts.insert(
            id,
            Attempt {
                generation: book.generations,
                cancel: Arc::clone(&cancel),
            },
        );
        (book.generations, cancel)
    }

    /// Whether `generation` is the account's current attempt; ends it if
    /// so.
    fn end_attempt(&mut self, id: NetworkAccountId, generation: u64) -> bool {
        let book = &mut self.connection_book;
        let current = book
            .attempts
            .get(&id)
            .is_some_and(|attempt| attempt.generation == generation);
        if current {
            book.attempts.remove(&id);
        }
        current
    }

    /// Prepares a sign-in (or a reconnect) of the account in the browser:
    /// starts the callback listener and builds the consent address. An
    /// earlier attempt for the same account is cancelled. Networks that
    /// sign in with a pasted token use `connect_with_token`.
    pub fn connect(&mut self, id: NetworkAccountId) -> Result<ConnectAttempt, ConnectionError> {
        let account = self.connection_account(id)?;
        self.youtube_allowed(account.network)?;
        let connections = self.connection_book.connections.clone();
        let sign_in = connections.sign_in(account.network)?;
        let browser = sign_in
            .browser()
            .ok_or(ConnectionError::NotOffered(account.network))?;
        let credentials = connections.app_credentials(account.network)?;
        let callback = self
            .connection_book
            .consent
            .listen(browser.redirect_path(), browser.redirect_port())?;
        let request = browser.consent_request(&credentials, callback.redirect_uri());
        connections
            .redactor
            .add_parts(&[request.state.expose(), request.verifier.expose()]);
        let (generation, cancel) = self.begin_attempt(id);
        Ok(ConnectAttempt {
            account,
            generation,
            callback,
            request,
            credentials,
            sign_in,
            connections,
            cancel,
            pages: ConsentPages {
                done: self.text(Text::ConsentPageDone).into_owned(),
                failed: self.text(Text::ConsentPageFailed).into_owned(),
            },
            timeout: CONSENT_TIMEOUT,
        })
    }

    /// Prepares a sign-in (or a reconnect) of the account with a user
    /// access token the user pasted from the network's developer tools.
    /// An earlier attempt or choice for the same account is cancelled.
    pub fn connect_with_token(
        &mut self,
        id: NetworkAccountId,
        pasted: &str,
    ) -> Result<TokenConnect, ConnectionError> {
        let account = self.connection_account(id)?;
        let connections = self.connection_book.connections.clone();
        let sign_in = connections.sign_in(account.network)?;
        if sign_in.pasted().is_none() {
            return Err(ConnectionError::NotOffered(account.network));
        }
        let pasted = parse_pasted_token(pasted).map_err(ConnectionError::PastedToken)?;
        // Masked before any call can quote it.
        connections.redactor.add_parts(&[pasted.expose()]);
        let credentials = connections.app_credentials(account.network)?;
        let (generation, cancel) = self.begin_attempt(id);
        Ok(TokenConnect {
            account,
            generation,
            pasted,
            credentials,
            sign_in,
            connections,
            cancel,
        })
    }

    /// Stops waiting for the account's consent or choice. The card goes
    /// back to its earlier state at once.
    pub fn cancel_connect(&mut self, account: NetworkAccountId) {
        if let Some(attempt) = self.connection_book.attempts.remove(&account) {
            attempt.cancel.store(true, Ordering::Relaxed);
        }
        self.connection_book.choices.remove(&account);
    }

    /// Ends the account's "connecting" state with a finished sign-in.
    /// Returns `None` for an attempt that was cancelled or replaced while
    /// it ran: its outcome no longer describes the card.
    pub fn record_connect(
        &mut self,
        result: ConnectResult,
    ) -> Option<Result<ConnectedIdentity, ConnectionError>> {
        self.end_attempt(result.account, result.generation)
            .then_some(result.outcome)
    }

    /// Ends the account's "connecting" state with a finished pasted-token
    /// sign-in: a single account reached is connected (writing to the
    /// secret store and the database), several wait on the card for the
    /// user's choice. Returns `None` for an attempt cancelled or replaced
    /// while it ran; nothing of it is kept.
    pub fn record_token_connect(
        &mut self,
        result: TokenConnectResult,
    ) -> Option<Result<TokenConnected, ConnectionError>> {
        if !self.end_attempt(result.account, result.generation) {
            return None;
        }
        Some(result.outcome.and_then(|outcome| match outcome {
            TokenOutcome::One(mut choice) => {
                let account = self.connection_account(result.account)?;
                let (identity, _, token) = choice.accounts.remove(0);
                self.connection_book
                    .connections
                    .keep_pasted(&account, &choice, identity, token)
                    .map(|connection| TokenConnected::Connected(connection.identity))
            }
            TokenOutcome::Choose(choice) => {
                self.connection_book.choices.insert(result.account, choice);
                Ok(TokenConnected::Choose)
            }
        }))
    }

    /// Connects the account the user picked among those the pasted token
    /// reached (`ConnectionState::Choosing`, in that order). Writes to the
    /// secret store and the database only.
    pub fn choose_account(
        &mut self,
        id: NetworkAccountId,
        index: usize,
    ) -> Result<ConnectedIdentity, ConnectionError> {
        let account = self.connection_account(id)?;
        let mut choice = self
            .connection_book
            .choices
            .remove(&id)
            .ok_or(ConnectionError::ChoiceGone)?;
        if index >= choice.accounts.len() {
            return Err(ConnectionError::ChoiceGone);
        }
        let (identity, _, token) = choice.accounts.swap_remove(index);
        self.connection_book
            .connections
            .keep_pasted(&account, &choice, identity, token)
            .map(|connection| connection.identity)
    }

    /// Prepares a check of the account's connection.
    pub fn connection_check(
        &self,
        id: NetworkAccountId,
    ) -> Result<ConnectionCheck, ConnectionError> {
        let account = self.connection_account(id)?;
        self.youtube_allowed(account.network)?;
        let connections = self.connection_book.connections.clone();
        connections.state(id)?;
        Ok(ConnectionCheck {
            sign_in: connections.sign_in(account.network)?,
            account,
            connections,
        })
    }

    /// Prepares disconnecting the account. A sign-in in progress for it is
    /// cancelled.
    pub fn disconnection(
        &mut self,
        id: NetworkAccountId,
    ) -> Result<Disconnection, ConnectionError> {
        let account = self.connection_account(id)?;
        self.connection_book.connections.sign_in(account.network)?;
        self.cancel_connect(id);
        Ok(Disconnection {
            account,
            connections: self.connection_book.connections.clone(),
        })
    }

    /// Whether the account holds a connection (tokens Bardo keeps).
    pub(crate) fn has_connection(&self, id: NetworkAccountId) -> bool {
        matches!(self.connection_book.connections.states.get(id), Ok(Some(_)))
    }

    /// Prepares renewing the profile's connections that are due, for the
    /// app's start.
    pub fn connection_renewal(&self) -> ConnectionRenewal {
        let connections = self.connection_book.connections.clone();
        let accounts = Network::sign_in_networks()
            .flat_map(|network| {
                connections
                    .states
                    .connected_on(self.profile.id, network)
                    .unwrap_or_else(|error| {
                        tracing::warn!(error = %error, "could not list connections");
                        Vec::new()
                    })
            })
            .filter_map(|id| self.connection_account(id).ok())
            // YouTube's tokens wait for the privacy policy, so a connection
            // made before it lapses rather than lasting (ADR-0012).
            .filter(|account| connections.may_call(account.network))
            .collect();
        ConnectionRenewal {
            accounts,
            connections,
        }
    }

    /// Prepares the YouTube upkeep (ADR-0012), for a background thread.
    pub fn youtube_upkeep(&self) -> YouTubeUpkeep {
        let connections = self.connection_book.connections.clone();
        let accounts = connections
            .states
            .connected_on(self.profile.id, Network::YouTube)
            .unwrap_or_else(|error| {
                tracing::warn!(error = %error, "could not list YouTube connections");
                Vec::new()
            })
            .into_iter()
            .filter_map(|id| self.connection_account(id).ok())
            .collect();
        // Read again: the background agent's copy of the profile is as
        // old as the agent.
        let confirm = match self.profiles.load_default() {
            Ok(Some(profile)) if profile.id == self.profile.id => profile.accepted_privacy(),
            _ => self.profile.accepted_privacy(),
        };
        YouTubeUpkeep {
            accounts,
            connections,
            confirm,
        }
    }

    /// Refuses YouTube until the user accepts the privacy policy.
    fn youtube_allowed(&self, network: Network) -> Result<(), ConnectionError> {
        if network == Network::YouTube && !self.profile.accepted_privacy() {
            return Err(ConnectionError::PrivacyNotAccepted);
        }
        Ok(())
    }

    fn connection_account(&self, id: NetworkAccountId) -> Result<NetworkAccount, ConnectionError> {
        let account = self
            .network_accounts
            .get(id)?
            .filter(|account| account.owner == self.profile.id)
            .ok_or(ConnectionError::AccountNotFound)?;
        if !account.network.signs_in() {
            return Err(ConnectionError::NotOffered(account.network));
        }
        Ok(account)
    }
}

/// Test doubles for the connection ports.
#[cfg(test)]
pub(crate) mod testing {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use bardo_domain::{BrowserSignIn, SecretText, TokenGrant};

    use super::*;

    /// A receiver for tests that never sign in.
    pub(crate) struct NoConsent;

    impl ConsentReceiver for NoConsent {
        fn listen(
            &self,
            _: &str,
            _: Option<u16>,
        ) -> Result<Box<dyn ConsentCallback>, ConsentError> {
            Err(ConsentError::Listen("no browser in this test".into()))
        }
    }

    pub(crate) const REDIRECT: &str = "http://127.0.0.1:50505";

    /// Answers each wait with the next scripted outcome, and remembers the
    /// `state` it was asked to expect.
    #[derive(Default)]
    pub(crate) struct FakeConsent {
        pub(crate) outcomes: Mutex<VecDeque<Result<SecretText, ConsentError>>>,
        pub(crate) states: Arc<Mutex<Vec<String>>>,
        /// The callback path each listen was asked for.
        pub(crate) paths: Mutex<Vec<String>>,
        /// The fixed port each listen was asked for, if any.
        pub(crate) ports: Mutex<Vec<Option<u16>>>,
        /// Fails the next listen (a busy fixed port).
        pub(crate) listen_failure: Mutex<Option<ConsentError>>,
    }

    impl FakeConsent {
        pub(crate) fn will(&self, outcome: Result<&str, ConsentError>) {
            self.outcomes
                .lock()
                .unwrap()
                .push_back(outcome.map(SecretText::new));
        }
    }

    struct FakeCallback {
        outcome: Result<SecretText, ConsentError>,
        states: Arc<Mutex<Vec<String>>>,
    }

    impl ConsentCallback for FakeCallback {
        fn redirect_uri(&self) -> &str {
            REDIRECT
        }

        fn wait(
            self: Box<Self>,
            state: &SecretText,
            _: Duration,
            cancel: &AtomicBool,
            _: &ConsentPages,
        ) -> Result<bardo_domain::ConsentAnswer, ConsentError> {
            self.states.lock().unwrap().push(state.expose().to_owned());
            if cancel.load(Ordering::Relaxed) {
                return Err(ConsentError::Cancelled);
            }
            self.outcome.map(bardo_domain::ConsentAnswer::code)
        }
    }

    impl ConsentReceiver for FakeConsent {
        fn listen(
            &self,
            path: &str,
            port: Option<u16>,
        ) -> Result<Box<dyn ConsentCallback>, ConsentError> {
            self.paths.lock().unwrap().push(path.to_owned());
            self.ports.lock().unwrap().push(port);
            if let Some(failure) = self.listen_failure.lock().unwrap().take() {
                return Err(failure);
            }
            let outcome = self
                .outcomes
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Ok(SecretText::new("4/fake-code")));
            Ok(Box::new(FakeCallback {
                outcome,
                states: Arc::clone(&self.states),
            }))
        }
    }

    pub(crate) const ALL_SCOPES: [&str; 2] = ["scope.upload", "scope.manage"];

    /// One call to the fake network.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum Call {
        Exchange {
            code: String,
            verifier: String,
            redirect: String,
            client_secret: String,
        },
        Refresh(String),
        Revoke(String),
        Identity(String),
    }

    /// A network whose answers tests script. Each exchange or refresh
    /// grants numbered tokens unless a failure is set.
    pub(crate) struct FakeSignIn {
        pub(crate) network: Network,
        pub(crate) redirect_path: &'static str,
        /// The fixed callback port, for a network that matches it (X).
        pub(crate) redirect_port: Option<u16>,
        /// Whether a refresh grants a new refresh token (TikTok rotates).
        pub(crate) rotates: bool,
        pub(crate) calls: Mutex<Vec<Call>>,
        /// The client id each revoke was given, if any.
        pub(crate) revoked_with: Mutex<Vec<Option<String>>>,
        pub(crate) issued: Mutex<u32>,
        /// Lifetime of each granted access token.
        pub(crate) expires_in: Mutex<Duration>,
        pub(crate) scopes: Mutex<Vec<String>>,
        /// Overrides the access token granted (to make it huge).
        pub(crate) access_token: Mutex<Option<String>>,
        pub(crate) exchange_failure: Mutex<Option<SignInFailure>>,
        pub(crate) refresh_failure: Mutex<Option<SignInFailure>>,
        pub(crate) revoke_failure: Mutex<Option<SignInFailure>>,
        pub(crate) identity: Mutex<Result<ConnectedIdentity, SignInFailure>>,
    }

    impl Default for FakeSignIn {
        fn default() -> Self {
            Self {
                network: Network::YouTube,
                redirect_path: "/",
                redirect_port: None,
                rotates: false,
                calls: Mutex::default(),
                revoked_with: Mutex::default(),
                issued: Mutex::default(),
                expires_in: Mutex::new(Duration::from_secs(3600)),
                scopes: Mutex::new(ALL_SCOPES.map(str::to_owned).to_vec()),
                access_token: Mutex::default(),
                exchange_failure: Mutex::default(),
                refresh_failure: Mutex::default(),
                revoke_failure: Mutex::default(),
                identity: Mutex::new(Ok(ConnectedIdentity {
                    id: "UCfake-channel-0001".into(),
                    name: "Arquivos do Espaço".into(),
                })),
            }
        }
    }

    impl FakeSignIn {
        pub(crate) fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }

        fn grant(&self, with_refresh: bool) -> TokenGrant {
            let mut issued = self.issued.lock().unwrap();
            *issued += 1;
            let access = self
                .access_token
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| format!("ya29.fake-access-{:04}", *issued));
            TokenGrant {
                access_token: SecretText::new(access),
                refresh_token: with_refresh
                    .then(|| SecretText::new(format!("1//fake-refresh-{:04}", *issued))),
                expires_in: *self.expires_in.lock().unwrap(),
                scopes: self.scopes.lock().unwrap().clone(),
            }
        }
    }

    impl NetworkSignIn for FakeSignIn {
        fn network(&self) -> Network {
            self.network
        }

        fn scopes(&self) -> &'static [&'static str] {
            &ALL_SCOPES
        }

        fn browser(&self) -> Option<&dyn BrowserSignIn> {
            Some(self)
        }

        fn refresh(
            &self,
            _: &AppCredentials,
            tokens: &TokenSet,
            _: &ConnectedIdentity,
        ) -> Result<TokenGrant, SignInFailure> {
            let refresh_token = tokens.refresh_token().unwrap_or_default();
            self.calls
                .lock()
                .unwrap()
                .push(Call::Refresh(refresh_token.to_owned()));
            if refresh_token.is_empty() {
                return Err(SignInFailure::new(
                    SignInFailureKind::Refused,
                    "no refresh token",
                ));
            }
            match self.refresh_failure.lock().unwrap().clone() {
                Some(failure) => Err(failure),
                None => Ok(self.grant(self.rotates)),
            }
        }

        fn revoke(
            &self,
            credentials: Option<&AppCredentials>,
            tokens: &TokenSet,
        ) -> Result<(), SignInFailure> {
            let token = tokens.refresh_token().unwrap_or(tokens.access_token());
            self.calls
                .lock()
                .unwrap()
                .push(Call::Revoke(token.to_owned()));
            self.revoked_with
                .lock()
                .unwrap()
                .push(credentials.map(|credentials| credentials.client_id().to_owned()));
            match self.revoke_failure.lock().unwrap().clone() {
                Some(failure) => Err(failure),
                None => Ok(()),
            }
        }

        fn identity(&self, access_token: &str) -> Result<ConnectedIdentity, SignInFailure> {
            self.calls
                .lock()
                .unwrap()
                .push(Call::Identity(access_token.to_owned()));
            self.identity.lock().unwrap().clone()
        }
    }

    impl BrowserSignIn for FakeSignIn {
        fn redirect_path(&self) -> &'static str {
            self.redirect_path
        }

        fn redirect_port(&self) -> Option<u16> {
            self.redirect_port
        }

        fn consent_request(
            &self,
            credentials: &AppCredentials,
            redirect_uri: &str,
        ) -> ConsentRequest {
            ConsentRequest {
                url: format!(
                    "https://consent.test/?client_id={}&redirect_uri={redirect_uri}&state=state-0001",
                    credentials.client_id()
                ),
                state: SecretText::new("state-0001-abcdefgh"),
                verifier: SecretText::new("verifier-0001-abcdefgh"),
            }
        }

        fn exchange(
            &self,
            credentials: &AppCredentials,
            code: &SecretText,
            verifier: &SecretText,
            redirect_uri: &str,
        ) -> Result<TokenGrant, SignInFailure> {
            self.calls.lock().unwrap().push(Call::Exchange {
                code: code.expose().to_owned(),
                verifier: verifier.expose().to_owned(),
                redirect: redirect_uri.to_owned(),
                client_secret: credentials.client_secret().to_owned(),
            });
            match self.exchange_failure.lock().unwrap().clone() {
                Some(failure) => Err(failure),
                None => Ok(self.grant(true)),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod meta {
    //! A Meta-like network for the pasted-token flow.

    use std::sync::Mutex;

    use bardo_domain::{DiscoveredAccount, PastedTokenSignIn, SecretText, TokenGrant};

    use super::*;

    pub(crate) const SCOPES: [&str; 2] = ["instagram_content_publish", "pages_show_list"];
    pub(crate) const MARGIN: Duration = Duration::from_secs(7 * 86_400);
    pub(crate) const LIFETIME: Duration = Duration::from_secs(60 * 86_400);

    /// One call to the fake Meta.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum MetaCall {
        Exchange(String),
        Discover(String),
        Refresh(String),
        Revoke(String),
        Identity(String),
    }

    /// A page the fake token reaches: (Page name, linked account).
    pub(crate) type Page = (&'static str, Option<(&'static str, &'static str)>);

    pub(crate) struct FakeMeta {
        pub(crate) calls: Mutex<Vec<MetaCall>>,
        pub(crate) issued: Mutex<u32>,
        pub(crate) scopes: Mutex<Vec<String>>,
        pub(crate) pages: Mutex<Vec<Page>>,
        pub(crate) exchange_failure: Mutex<Option<SignInFailure>>,
        pub(crate) refresh_failure: Mutex<Option<SignInFailure>>,
        /// Who a Page token acts as, when `identity` is asked; by default
        /// the account linked to its Page.
        pub(crate) identity: Mutex<Option<Result<ConnectedIdentity, SignInFailure>>>,
    }

    impl Default for FakeMeta {
        fn default() -> Self {
            Self {
                calls: Mutex::default(),
                issued: Mutex::default(),
                scopes: Mutex::new(SCOPES.map(str::to_owned).to_vec()),
                pages: Mutex::new(vec![(
                    "Arquivos do Espaço",
                    Some(("17841400000000001", "arquivosdoespaco")),
                )]),
                exchange_failure: Mutex::default(),
                refresh_failure: Mutex::default(),
                identity: Mutex::default(),
            }
        }
    }

    impl FakeMeta {
        pub(crate) fn calls(&self) -> Vec<MetaCall> {
            self.calls.lock().unwrap().clone()
        }

        fn call(&self, call: MetaCall) {
            self.calls.lock().unwrap().push(call);
        }

        fn user_token(&self) -> SecretText {
            let mut issued = self.issued.lock().unwrap();
            *issued += 1;
            SecretText::new(format!("fake-user-token-{:04}", *issued))
        }

        /// The Page tokens of a user token: `page-<n>-of-<user token>`.
        fn found(&self, user_token: &str) -> Vec<DiscoveredAccount> {
            self.pages
                .lock()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(n, (via, account))| DiscoveredAccount {
                    via: (*via).into(),
                    identity: account.map(|(id, username)| ConnectedIdentity {
                        id: id.into(),
                        name: format!("@{username}"),
                    }),
                    token: SecretText::new(format!("page-{n}-of-{user_token}")),
                })
                .collect()
        }
    }

    impl NetworkSignIn for FakeMeta {
        fn network(&self) -> Network {
            Network::InstagramReels
        }

        fn scopes(&self) -> &'static [&'static str] {
            &SCOPES
        }

        fn refresh_margin(&self) -> Duration {
            MARGIN
        }

        fn refresh(
            &self,
            _: &AppCredentials,
            tokens: &TokenSet,
            identity: &ConnectedIdentity,
        ) -> Result<TokenGrant, SignInFailure> {
            let user = tokens.refresh_token().unwrap_or_default().to_owned();
            self.call(MetaCall::Refresh(user));
            if let Some(failure) = self.refresh_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let user = self.user_token();
            let page = self
                .found(user.expose())
                .into_iter()
                .find(|page| page.identity.as_ref().is_some_and(|a| a.id == identity.id))
                .ok_or_else(|| SignInFailure::new(SignInFailureKind::Refused, "gone"))?;
            Ok(TokenGrant {
                access_token: page.token,
                refresh_token: Some(user),
                expires_in: LIFETIME,
                scopes: Vec::new(),
            })
        }

        fn revoke(
            &self,
            _: Option<&AppCredentials>,
            tokens: &TokenSet,
        ) -> Result<(), SignInFailure> {
            self.call(MetaCall::Revoke(
                tokens.refresh_token().unwrap_or_default().to_owned(),
            ));
            Ok(())
        }

        fn revokes_app_wide(&self) -> bool {
            true
        }

        fn identity(&self, access_token: &str) -> Result<ConnectedIdentity, SignInFailure> {
            self.call(MetaCall::Identity(access_token.to_owned()));
            if let Some(answer) = self.identity.lock().unwrap().clone() {
                return answer;
            }
            let n: usize = access_token
                .strip_prefix("page-")
                .and_then(|rest| rest.split('-').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or_default();
            self.found("x")
                .into_iter()
                .nth(n)
                .and_then(|page| page.identity)
                .ok_or_else(|| SignInFailure::new(SignInFailureKind::NoChannel, "no account"))
        }

        fn pasted(&self) -> Option<&dyn PastedTokenSignIn> {
            Some(self)
        }
    }

    impl PastedTokenSignIn for FakeMeta {
        fn exchange_pasted(
            &self,
            credentials: &AppCredentials,
            pasted: &SecretText,
        ) -> Result<TokenGrant, SignInFailure> {
            assert_eq!(credentials.client_id(), super::tests::META_ID);
            self.call(MetaCall::Exchange(pasted.expose().to_owned()));
            if let Some(failure) = self.exchange_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            Ok(TokenGrant {
                access_token: self.user_token(),
                refresh_token: None,
                expires_in: LIFETIME,
                scopes: self.scopes.lock().unwrap().clone(),
            })
        }

        fn discover(&self, user_token: &str) -> Result<Vec<DiscoveredAccount>, SignInFailure> {
            self.call(MetaCall::Discover(user_token.to_owned()));
            Ok(self.found(user_token))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bardo_domain::{ChannelDraft, ContentLanguage, NetworkAccountDraft, ProfileRepository};
    use bardo_storage::{Database, MemorySecretStore};

    use super::meta::{FakeMeta, MetaCall};
    use super::testing::{ALL_SCOPES, Call, FakeConsent, FakeSignIn, REDIRECT};
    use super::*;
    use crate::{NetworkAccountError, Providers, Repositories, testing};

    // Fake values, split so secret scanners do not take them for real ones.
    const CLIENT_ID: &str = concat!("1234567890-abc123def456", ".apps.googleusercontent.com");
    const CLIENT_SECRET: &str = concat!("GOCSPX", "-client-secret-0001");
    pub(super) const META_ID: &str = "1234567890123456";
    const META_SECRET: &str = concat!("0123456789abcdef", "0123456789abcdef");
    const PASTED: &str = "pasted-explorer-token-0001";
    const TIKTOK_KEY: &str = concat!("awfixture", "key0000001");
    const TIKTOK_SECRET: &str = concat!("FixtureClientSecret", "0000000000000");
    const X_ID: &str = concat!("Rml4dHVyZUNsaWVudElk", "MDAwMDAxOjE6Y2k");
    const X_SECRET: &str = concat!("Fixture-X-client-secret_", "0000000000000000000000000");

    struct Harness {
        db: Arc<Database>,
        secrets: Arc<MemorySecretStore>,
        sign_in: Arc<FakeSignIn>,
        meta: Arc<FakeMeta>,
        tiktok: Arc<FakeSignIn>,
        x: Arc<FakeSignIn>,
        consent: Arc<FakeConsent>,
        youtube_data: Arc<testing::FakeYouTubeData>,
    }

    impl Harness {
        fn new() -> Self {
            Self::over(Arc::new(Database::open_in_memory().unwrap()))
        }

        fn over(db: Arc<Database>) -> Self {
            Self {
                db,
                secrets: Arc::default(),
                sign_in: Arc::default(),
                meta: Arc::default(),
                tiktok: Arc::new(FakeSignIn {
                    network: Network::TikTok,
                    redirect_path: "/callback/",
                    rotates: true,
                    expires_in: Mutex::new(Duration::from_secs(86_400)),
                    identity: Mutex::new(Ok(ConnectedIdentity {
                        id: "723f24d7-open-id".into(),
                        name: "Arquivos do Espaço".into(),
                    })),
                    ..FakeSignIn::default()
                }),
                x: Arc::new(FakeSignIn {
                    network: Network::X,
                    redirect_path: "/callback",
                    redirect_port: Some(47147),
                    rotates: true,
                    expires_in: Mutex::new(Duration::from_secs(7_200)),
                    identity: Mutex::new(Ok(ConnectedIdentity {
                        id: "1840000000000000001".into(),
                        name: "@arquivosdoespaco".into(),
                    })),
                    ..FakeSignIn::default()
                }),
                consent: Arc::default(),
                youtube_data: Arc::default(),
            }
        }

        /// A started app whose user accepted the privacy policy.
        fn start(&self) -> Bardo {
            let mut app = self.start_unaccepted();
            app.accept_privacy_policy().unwrap();
            app
        }

        fn start_unaccepted(&self) -> Bardo {
            let repositories = Repositories {
                connection_secrets: Arc::clone(&self.secrets) as _,
                youtube_data: Arc::clone(&self.youtube_data) as _,
                ..Repositories::shared(Arc::clone(&self.db), Arc::new(MemorySecretStore::default()))
            };
            let providers = Providers {
                sign_ins: vec![
                    Arc::clone(&self.sign_in) as _,
                    Arc::clone(&self.meta) as _,
                    Arc::clone(&self.tiktok) as _,
                    Arc::clone(&self.x) as _,
                ],
                consent: Arc::clone(&self.consent) as _,
                ..testing::providers()
            };
            Bardo::start(repositories, providers, Some("en-US")).unwrap()
        }

        /// A started app with a channel, its YouTube account and saved app
        /// credentials.
        fn ready(&self) -> (Bardo, NetworkAccount) {
            let mut app = self.start();
            let account = youtube_account(&app);
            app.save_app_credentials(Network::YouTube, CLIENT_ID, CLIENT_SECRET)
                .unwrap();
            (app, account)
        }

        /// A started app with a channel, its Instagram account and saved
        /// Meta app credentials.
        fn instagram(&self) -> (Bardo, NetworkAccount) {
            let mut app = self.start();
            let account = instagram_account(&app);
            app.save_app_credentials(Network::InstagramReels, META_ID, META_SECRET)
                .unwrap();
            (app, account)
        }

        /// A started app with a channel, its TikTok account and saved
        /// TikTok app credentials.
        fn tiktok(&self) -> (Bardo, NetworkAccount) {
            let mut app = self.start();
            let account = account_on(&app, Network::TikTok);
            app.save_app_credentials(Network::TikTok, TIKTOK_KEY, TIKTOK_SECRET)
                .unwrap();
            (app, account)
        }

        fn tokens(&self, app: &Bardo, account: &NetworkAccount) -> Option<TokenSet> {
            self.secrets.tokens(app.profile().id, account.id).unwrap()
        }

        fn state(&self, account: &NetworkAccount) -> Option<NetworkConnection> {
            NetworkConnectionRepository::get(&*self.db, account.id).unwrap()
        }
    }

    fn youtube_account(app: &Bardo) -> NetworkAccount {
        let channel = app
            .create_channel(ChannelDraft {
                name: format!("Space {}", app.channels().unwrap().len()),
                language: ContentLanguage::Portuguese,
                ..ChannelDraft::default()
            })
            .unwrap()
            .id;
        app.add_network_account(
            channel,
            Network::YouTube,
            NetworkAccountDraft {
                handle: "arquivosdoespaco".into(),
                ..NetworkAccountDraft::default()
            },
        )
        .unwrap()
    }

    fn account_on(app: &Bardo, network: Network) -> NetworkAccount {
        let channel = app
            .create_channel(ChannelDraft {
                name: format!("{network} {}", app.channels().unwrap().len()),
                language: ContentLanguage::Portuguese,
                ..ChannelDraft::default()
            })
            .unwrap()
            .id;
        app.add_network_account(
            channel,
            network,
            NetworkAccountDraft {
                handle: "arquivosdoespaco".into(),
                ..NetworkAccountDraft::default()
            },
        )
        .unwrap()
    }

    fn instagram_account(app: &Bardo) -> NetworkAccount {
        let channel = app
            .create_channel(ChannelDraft {
                name: format!("Reels {}", app.channels().unwrap().len()),
                language: ContentLanguage::Portuguese,
                ..ChannelDraft::default()
            })
            .unwrap()
            .id;
        app.add_network_account(
            channel,
            Network::InstagramReels,
            NetworkAccountDraft {
                handle: "arquivosdoespaco".into(),
                ..NetworkAccountDraft::default()
            },
        )
        .unwrap()
    }

    fn paste(
        app: &mut Bardo,
        account: &NetworkAccount,
        token: &str,
    ) -> Result<TokenConnected, ConnectionError> {
        let attempt = app.connect_with_token(account.id, token)?;
        let result = attempt.run();
        app.record_token_connect(result)
            .expect("the current attempt")
    }

    fn connect(
        app: &mut Bardo,
        account: &NetworkAccount,
    ) -> Result<ConnectedIdentity, ConnectionError> {
        let attempt = app.connect(account.id).unwrap();
        let result = attempt.run();
        app.record_connect(result).expect("the current attempt")
    }

    fn failure(kind: SignInFailureKind, detail: &str) -> SignInFailure {
        SignInFailure::new(kind, detail)
    }

    #[test]
    fn app_credentials_are_saved_masked_and_removed() {
        let harness = Harness::new();
        let mut app = harness.start();
        assert_eq!(
            app.app_credentials(),
            [
                AppCredentialsStatus {
                    network: Network::YouTube,
                    state: KeyState::NotSet
                },
                AppCredentialsStatus {
                    network: Network::TikTok,
                    state: KeyState::NotSet
                },
                AppCredentialsStatus {
                    network: Network::InstagramReels,
                    state: KeyState::NotSet
                },
                AppCredentialsStatus {
                    network: Network::X,
                    state: KeyState::NotSet
                }
            ]
        );
        app.save_app_credentials(Network::YouTube, &format!(" {CLIENT_ID} "), CLIENT_SECRET)
            .unwrap();
        assert_eq!(
            app.app_credentials()[0].state,
            KeyState::Saved {
                hint: "…0001".into()
            }
        );
        let stored = harness
            .secrets
            .app_credentials(app.profile().id, Network::YouTube)
            .unwrap()
            .unwrap();
        assert_eq!(stored.client_id(), CLIENT_ID);
        assert_eq!(
            app.redactor()
                .redact(&format!("id={CLIENT_ID} secret={CLIENT_SECRET}")),
            "id=[redacted] secret=[redacted]"
        );

        app.remove_app_credentials(Network::YouTube).unwrap();
        assert_eq!(app.app_credentials()[0].state, KeyState::NotSet);
        assert_eq!(
            harness
                .secrets
                .app_credentials(app.profile().id, Network::YouTube)
                .unwrap(),
            None
        );
    }

    #[test]
    fn invalid_app_credentials_report_their_fields_and_save_nothing() {
        let harness = Harness::new();
        let mut app = harness.start();
        let error = app
            .save_app_credentials(Network::YouTube, "AIzaNotAClient", "")
            .unwrap_err();
        assert_eq!(
            error.field_errors(),
            [
                AppCredentialsFieldError::ClientIdInvalid,
                AppCredentialsFieldError::ClientSecretRequired
            ]
        );
        assert_eq!(error.message(), None);
        assert_eq!(app.app_credentials()[0].state, KeyState::NotSet);
        assert!(matches!(
            app.save_app_credentials(Network::Kick, CLIENT_ID, CLIENT_SECRET),
            Err(ConnectionError::NotOffered(Network::Kick))
        ));
    }

    #[test]
    fn saved_app_credentials_are_masked_from_the_next_start() {
        let harness = Harness::new();
        harness.ready();
        let app = harness.start();
        assert_eq!(
            app.redactor().redact(CLIENT_SECRET),
            bardo_domain::Redactor::MASK
        );
        assert!(matches!(
            app.app_credentials()[0].state,
            KeyState::Saved { .. }
        ));
    }

    #[test]
    fn connecting_needs_app_credentials_and_a_network_with_sign_in() {
        let harness = Harness::new();
        let mut app = harness.start();
        let account = youtube_account(&app);
        let error = app.connect(account.id).unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::NoAppCredentials(Network::YouTube)
        ));
        assert_eq!(
            error.message(),
            Some(Text::ConnectionNeedsAppCredentials(Network::YouTube))
        );

        let channel = account.channel;
        let kick = app
            .add_network_account(
                channel,
                Network::Kick,
                NetworkAccountDraft {
                    handle: "space".into(),
                    ..NetworkAccountDraft::default()
                },
            )
            .unwrap();
        assert_eq!(
            app.connection_state(&kick).unwrap(),
            ConnectionState::Unavailable
        );
        assert!(matches!(
            app.connect(kick.id),
            Err(ConnectionError::NotOffered(Network::Kick))
        ));
        assert!(matches!(
            app.connect(NetworkAccountId::new()),
            Err(ConnectionError::AccountNotFound)
        ));
    }

    #[test]
    fn a_sign_in_shows_connecting_then_the_connected_channel() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );

        let attempt = app.connect(account.id).unwrap();
        assert!(attempt.consent_url().contains(CLIENT_ID));
        assert!(attempt.consent_url().contains(REDIRECT));
        assert!(!attempt.consent_url().contains(CLIENT_SECRET));
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connecting
        );

        let result = attempt.run();
        assert_eq!(
            app.record_connect(result).unwrap().unwrap().name,
            "Arquivos do Espaço"
        );
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "Arquivos do Espaço".into()
            }
        );
        // The callback expected this consent's state; the exchange proved
        // its verifier from the callback's address.
        assert_eq!(
            *harness.consent.states.lock().unwrap(),
            ["state-0001-abcdefgh"]
        );
        assert_eq!(
            harness.sign_in.calls(),
            [
                Call::Exchange {
                    code: "4/fake-code".into(),
                    verifier: "verifier-0001-abcdefgh".into(),
                    redirect: REDIRECT.into(),
                    client_secret: CLIENT_SECRET.into(),
                },
                Call::Identity("ya29.fake-access-0001".into()),
            ]
        );
        let tokens = harness.tokens(&app, &account).unwrap();
        assert_eq!(tokens.access_token(), "ya29.fake-access-0001");
        assert_eq!(tokens.refresh_token(), Some("1//fake-refresh-0001"));
        let state = harness.state(&account).unwrap();
        assert_eq!(state.status, ConnectionStatus::Connected);
        assert_eq!(state.identity.id, "UCfake-channel-0001");
        assert_eq!(state.scopes, ALL_SCOPES);
        assert_eq!(state.expires_at, tokens.expires_at());
        assert_eq!(state.refreshed_at, None);
        // Every secret of the sign-in is masked.
        let masked = app.redactor().redact(
            "ya29.fake-access-0001 1//fake-refresh-0001 4/fake-code verifier-0001-abcdefgh",
        );
        assert_eq!(masked, "[redacted] [redacted] [redacted] [redacted]");
    }

    #[test]
    fn the_connection_survives_a_restart() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        drop(app);
        let app = harness.start();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "Arquivos do Espaço".into()
            }
        );
    }

    #[test]
    fn a_declined_or_timed_out_consent_keeps_nothing() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        harness
            .consent
            .will(Err(ConsentError::Denied("access_denied".into())));
        let error = connect(&mut app, &account).unwrap_err();
        assert_eq!(error.message(), Some(Text::ConnectionDenied));
        harness.consent.will(Err(ConsentError::TimedOut));
        let error = connect(&mut app, &account).unwrap_err();
        assert_eq!(error.message(), Some(Text::ConnectionTimedOut));

        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
        assert!(harness.sign_in.calls().is_empty());
        assert_eq!(harness.tokens(&app, &account), None);
    }

    #[test]
    fn unticked_permissions_refuse_the_connection_and_revoke_what_was_granted() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.scopes.lock().unwrap() = vec!["scope.upload".into()];
        let error = connect(&mut app, &account).unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::MissingScopes(Network::YouTube)
        ));
        assert_eq!(
            error.message(),
            Some(Text::ConnectionMissingScopes(Network::YouTube))
        );
        assert_eq!(
            harness.sign_in.calls().last(),
            Some(&Call::Revoke("1//fake-refresh-0001".into()))
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
    }

    #[test]
    fn a_google_account_without_a_channel_is_not_connected() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.identity.lock().unwrap() =
            Err(failure(SignInFailureKind::NoChannel, "no channel"));
        let error = connect(&mut app, &account).unwrap_err();
        assert_eq!(
            error.message(),
            Some(Text::SignInFailure(
                Network::YouTube,
                SignInFailureKind::NoChannel
            ))
        );
        assert!(matches!(
            harness.sign_in.calls().last(),
            Some(Call::Revoke(_))
        ));
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn a_token_set_over_the_store_limit_is_refused_and_revoked() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.access_token.lock().unwrap() =
            Some("a".repeat(TokenSet::MAX_STORED_BYTES));
        let error = connect(&mut app, &account).unwrap_err();
        assert!(matches!(error, ConnectionError::TooLarge(_)));
        assert_eq!(error.message(), Some(Text::ConnectionTokensTooLarge));
        assert!(matches!(
            harness.sign_in.calls().last(),
            Some(Call::Revoke(_))
        ));
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
    }

    #[test]
    fn a_cancelled_sign_in_is_forgotten_at_once() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        let attempt = app.connect(account.id).unwrap();
        app.cancel_connect(account.id);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
        let result = attempt.run();
        assert!(matches!(
            result.outcome,
            Err(ConnectionError::Consent(ConsentError::Cancelled))
        ));
        assert!(app.record_connect(result).is_none());
        assert_eq!(harness.tokens(&app, &account), None);
    }

    #[test]
    fn a_new_attempt_replaces_the_earlier_one() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        let first = app.connect(account.id).unwrap();
        let second = app.connect(account.id).unwrap();
        assert!(app.record_connect(first.run()).is_none());
        assert!(app.record_connect(second.run()).unwrap().is_ok());
    }

    #[test]
    fn a_check_refreshes_only_within_the_margin_of_expiry() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();

        let identity = app.connection_check(account.id).unwrap().run().unwrap();
        assert_eq!(identity.name, "Arquivos do Espaço");
        assert!(
            !harness
                .sign_in
                .calls()
                .iter()
                .any(|call| matches!(call, Call::Refresh(_)))
        );

        // Tokens that expire within the margin are refreshed first.
        *harness.sign_in.expires_in.lock().unwrap() =
            TokenSet::REFRESH_MARGIN - Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(3600);
        *harness.sign_in.identity.lock().unwrap() = Ok(ConnectedIdentity {
            id: "UCfake-channel-0001".into(),
            name: "Space Archives".into(),
        });
        app.connection_check(account.id).unwrap().run().unwrap();
        assert!(
            harness
                .sign_in
                .calls()
                .contains(&Call::Refresh("1//fake-refresh-0002".into()))
        );
        let tokens = harness.tokens(&app, &account).unwrap();
        assert_eq!(tokens.access_token(), "ya29.fake-access-0003");
        assert_eq!(tokens.refresh_token(), Some("1//fake-refresh-0002"));
        let state = harness.state(&account).unwrap();
        assert!(state.refreshed_at.is_some());
        assert_eq!(state.expires_at, tokens.expires_at());
        // The check also follows a renamed channel.
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "Space Archives".into()
            }
        );
    }

    #[test]
    fn a_refused_refresh_needs_a_reconnect_and_a_reconnect_fixes_it() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.refresh_failure.lock().unwrap() = Some(failure(
            SignInFailureKind::Refused,
            "HTTP 400: invalid_grant: Token has been expired or revoked.",
        ));

        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::ReconnectNeeded(Network::YouTube)
        ));
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::ReconnectNeeded {
                channel: "Arquivos do Espaço".into()
            }
        );
        // Later work fails fast without asking the network again.
        let refreshes = harness.sign_in.calls().len();
        assert!(matches!(
            app.connection_check(account.id).unwrap().run(),
            Err(ConnectionError::ReconnectNeeded(Network::YouTube))
        ));
        assert_eq!(harness.sign_in.calls().len(), refreshes);

        // It survives a restart, and signing in again clears it.
        drop(app);
        let mut app = harness.start();
        assert!(matches!(
            app.connection_state(&account).unwrap(),
            ConnectionState::ReconnectNeeded { .. }
        ));
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(3600);
        connect(&mut app, &account).unwrap();
        assert!(matches!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected { .. }
        ));
    }

    #[test]
    fn other_refresh_failures_keep_the_connection() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.refresh_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::Unreachable, "dns error"));
        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        assert_eq!(
            error.message(),
            Some(Text::SignInFailure(
                Network::YouTube,
                SignInFailureKind::Unreachable
            ))
        );
        assert!(matches!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected { .. }
        ));
    }

    #[test]
    fn a_rejected_access_token_needs_a_reconnect() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        *harness.sign_in.identity.lock().unwrap() =
            Err(failure(SignInFailureKind::Refused, "HTTP 401"));
        assert!(matches!(
            app.connection_check(account.id).unwrap().run(),
            Err(ConnectionError::ReconnectNeeded(Network::YouTube))
        ));
        assert!(matches!(
            app.connection_state(&account).unwrap(),
            ConnectionState::ReconnectNeeded { .. }
        ));
    }

    #[test]
    fn checking_an_account_that_is_not_connected_says_so() {
        let harness = Harness::new();
        let (app, account) = harness.ready();
        assert!(matches!(
            app.connection_check(account.id),
            Err(ConnectionError::NotConnected)
        ));
    }

    #[test]
    fn disconnecting_revokes_and_forgets_the_tokens() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        let disconnected = app.disconnection(account.id).unwrap().run().unwrap();
        assert_eq!(
            disconnected,
            Disconnected {
                revoked: true,
                kept_for_others: false,
                credentials_refused: false
            }
        );
        assert_eq!(
            harness.sign_in.calls().last(),
            Some(&Call::Revoke("1//fake-refresh-0001".into()))
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn deleting_a_project_disconnects_its_accounts_as_disconnect_does() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        let project = app.open_project().unwrap().unwrap();
        let target = crate::Removable::Project(project.id);
        assert_eq!(app.delete_preview(target).unwrap().connected, 1);
        let name = project.name().to_owned();
        app.deletion(target, &name, false).unwrap().run().unwrap();
        assert_eq!(
            harness.sign_in.calls().last(),
            Some(&Call::Revoke("1//fake-refresh-0001".into()))
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
        assert!(app.projects().unwrap().is_empty());
    }

    #[test]
    fn a_reconnect_needed_account_can_be_disconnected() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.refresh_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::Refused, "invalid_grant"));
        let _ = app.connection_check(account.id).unwrap().run();
        app.disconnection(account.id).unwrap().run().unwrap();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn a_network_out_of_reach_still_disconnects_here() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        *harness.sign_in.revoke_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::Unreachable, "dns error"));
        let disconnected = app.disconnection(account.id).unwrap().run().unwrap();
        assert_eq!(
            disconnected,
            Disconnected {
                revoked: false,
                kept_for_others: false,
                credentials_refused: false
            }
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
    }

    #[test]
    fn disconnecting_cancels_a_sign_in_in_progress() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        let attempt = app.connect(account.id).unwrap();
        app.disconnection(account.id).unwrap().run().unwrap();
        assert!(app.record_connect(attempt.run()).is_none());
        assert_eq!(harness.state(&account), None);
    }

    #[test]
    fn a_connected_account_must_be_disconnected_before_removal() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        let error = app.remove_network_account(account.id).unwrap_err();
        assert!(matches!(error, NetworkAccountError::StillConnected));
        assert_eq!(
            error.form_message(),
            Some(Text::NetworkAccountStillConnected)
        );
        app.disconnection(account.id).unwrap().run().unwrap();
        app.remove_network_account(account.id).unwrap();
    }

    #[test]
    fn errors_never_carry_a_token() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.refresh_failure.lock().unwrap() = Some(failure(
            SignInFailureKind::NetworkDown,
            concat!(
                "HTTP 503 for refresh_token=1//fake-refresh-0001 with secret GOCSPX",
                "-client-secret-0001"
            ),
        ));
        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("1//fake-refresh-0001"), "{shown}");
        assert!(!shown.contains(CLIENT_SECRET), "{shown}");
        assert!(shown.contains("[redacted]"), "{shown}");
    }

    /// Reads every byte SQLite wrote: the database and its write-ahead log.
    fn database_bytes(path: &Path) -> Vec<u8> {
        let mut bytes = std::fs::read(path).unwrap();
        if let Ok(wal) = std::fs::read(path.with_extension("db-wal")) {
            bytes.extend(wal);
        }
        bytes
    }

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    #[test]
    fn tokens_and_app_credentials_never_reach_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let harness = Harness::over(Arc::new(Database::open(&path).unwrap()));
        let (mut app, account) = harness.ready();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(1);
        connect(&mut app, &account).unwrap();
        *harness.sign_in.expires_in.lock().unwrap() = Duration::from_secs(3600);
        app.connection_check(account.id).unwrap().run().unwrap();
        let tokens = harness.tokens(&app, &account).unwrap();
        assert_eq!(tokens.access_token(), "ya29.fake-access-0002");

        let written = database_bytes(&path);
        assert!(
            contains(&written, "UCfake-channel-0001"),
            "the state is there"
        );
        for secret in [
            "ya29.fake-access-0001",
            "ya29.fake-access-0002",
            "1//fake-refresh-0001",
            "4/fake-code",
            "verifier-0001-abcdefgh",
            CLIENT_ID,
            CLIENT_SECRET,
        ] {
            assert!(!contains(&written, secret), "{secret} reached SQLite");
        }
    }

    #[test]
    fn a_pasted_token_reaching_one_account_connects_it_with_the_page_token() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        let connected = paste(&mut app, &account, &format!("  {PASTED}\n")).unwrap();
        let expected = ConnectedIdentity {
            id: "17841400000000001".into(),
            name: "@arquivosdoespaco".into(),
        };
        assert_eq!(connected, TokenConnected::Connected(expected.clone()));
        assert_eq!(
            harness.meta.calls(),
            [
                MetaCall::Exchange(PASTED.into()),
                MetaCall::Discover("fake-user-token-0001".into()),
            ]
        );
        let tokens = harness.tokens(&app, &account).unwrap();
        assert_eq!(tokens.access_token(), "page-0-of-fake-user-token-0001");
        assert_eq!(tokens.refresh_token(), Some("fake-user-token-0001"));
        let state = harness.state(&account).unwrap();
        assert_eq!(state.identity, expected);
        assert_eq!(state.scopes, meta::SCOPES);
        assert_eq!(state.expires_at, tokens.expires_at());
        let lifetime = tokens
            .expires_at()
            .duration_since(SystemTime::now())
            .unwrap();
        assert!(
            lifetime > meta::LIFETIME - Duration::from_secs(60),
            "{lifetime:?}"
        );
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "@arquivosdoespaco".into()
            }
        );
        // What was pasted is masked from then on.
        assert_eq!(app.redactor().redact(PASTED), "[redacted]");
    }

    #[test]
    fn several_accounts_wait_for_the_users_choice() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        *harness.meta.pages.lock().unwrap() = vec![
            (
                "Arquivos do Espaço",
                Some(("17841400000000001", "arquivosdoespaco")),
            ),
            ("Padaria da Esquina", None),
            (
                "Space Archives",
                Some(("17841400000000002", "spacearchives")),
            ),
        ];
        assert_eq!(
            paste(&mut app, &account, PASTED).unwrap(),
            TokenConnected::Choose
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Choosing {
                choices: vec![
                    AccountChoice {
                        name: "@arquivosdoespaco".into(),
                        via: "Arquivos do Espaço".into()
                    },
                    AccountChoice {
                        name: "@spacearchives".into(),
                        via: "Space Archives".into()
                    },
                ]
            }
        );
        let chosen = app.choose_account(account.id, 1).unwrap();
        assert_eq!(chosen.name, "@spacearchives");
        assert_eq!(
            harness.tokens(&app, &account).unwrap().access_token(),
            "page-2-of-fake-user-token-0001"
        );
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "@spacearchives".into()
            }
        );
        assert!(matches!(
            app.choose_account(account.id, 0),
            Err(ConnectionError::ChoiceGone)
        ));
    }

    #[test]
    fn a_paste_cancelled_while_it_ran_keeps_nothing() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        let attempt = app.connect_with_token(account.id, PASTED).unwrap();
        let result = attempt.run();
        app.cancel_connect(account.id);
        assert!(app.record_token_connect(result).is_none());
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn a_cancelled_choice_keeps_nothing() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        *harness.meta.pages.lock().unwrap() = vec![
            ("One", Some(("17841400000000001", "one"))),
            ("Two", Some(("17841400000000002", "two"))),
        ];
        paste(&mut app, &account, PASTED).unwrap();
        app.cancel_connect(account.id);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
        assert!(matches!(
            app.choose_account(account.id, 0),
            Err(ConnectionError::ChoiceGone)
        ));
        assert_eq!(harness.tokens(&app, &account), None);
        // Meta revokes app-wide: nothing is revoked for a sign-in that did
        // not finish.
        assert!(
            !harness
                .meta
                .calls()
                .iter()
                .any(|call| matches!(call, MetaCall::Revoke(_)))
        );
    }

    #[test]
    fn a_token_reaching_no_page_or_no_linked_account_connects_nothing() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        *harness.meta.pages.lock().unwrap() = Vec::new();
        let error = paste(&mut app, &account, PASTED).unwrap_err();
        assert!(matches!(error, ConnectionError::NoPages));
        assert_eq!(error.message(), Some(Text::ConnectionNoPages));
        *harness.meta.pages.lock().unwrap() = vec![("Padaria da Esquina", None), ("Loja", None)];
        let error = paste(&mut app, &account, PASTED).unwrap_err();
        assert!(matches!(error, ConnectionError::NoLinkedAccount));
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn a_token_missing_a_permission_connects_nothing() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        *harness.meta.scopes.lock().unwrap() = vec!["pages_show_list".into()];
        let error = paste(&mut app, &account, PASTED).unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::MissingScopes(Network::InstagramReels)
        ));
        assert_eq!(
            error.message(),
            Some(Text::ConnectionMissingScopes(Network::InstagramReels))
        );
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.meta.calls(), [MetaCall::Exchange(PASTED.into())]);
    }

    #[test]
    fn a_pasted_token_is_checked_before_any_call() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        for (pasted, expected) in [
            (" ", PastedTokenError::Required),
            ("two words", PastedTokenError::Invalid),
        ] {
            let error = app.connect_with_token(account.id, pasted).unwrap_err();
            assert!(
                matches!(error, ConnectionError::PastedToken(found) if found == expected),
                "{error:?}"
            );
            assert_eq!(error.message(), Some(Text::PastedTokenError(expected)));
        }
        assert!(harness.meta.calls().is_empty());
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
    }

    #[test]
    fn each_network_signs_in_its_own_way() {
        let harness = Harness::new();
        let (mut app, instagram) = harness.instagram();
        assert!(matches!(
            app.connect(instagram.id),
            Err(ConnectionError::NotOffered(Network::InstagramReels))
        ));
        let youtube = youtube_account(&app);
        assert!(matches!(
            app.connect_with_token(youtube.id, PASTED),
            Err(ConnectionError::NotOffered(Network::YouTube))
        ));
        let other = Harness::new();
        let mut fresh = other.start();
        let account = instagram_account(&fresh);
        let error = fresh.connect_with_token(account.id, PASTED).unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::NoAppCredentials(Network::InstagramReels)
        ));
        assert_eq!(
            error.message(),
            Some(Text::ConnectionNeedsAppCredentials(Network::InstagramReels))
        );
    }

    #[test]
    fn an_exchange_failure_is_reported_without_the_pasted_token() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        *harness.meta.exchange_failure.lock().unwrap() = Some(failure(
            SignInFailureKind::Refused,
            &format!("HTTP 400: 190: cannot trade {PASTED} for app {META_SECRET}"),
        ));
        let error = paste(&mut app, &account, PASTED).unwrap_err();
        assert_eq!(
            error.message(),
            Some(Text::SignInFailure(
                Network::InstagramReels,
                SignInFailureKind::Refused
            ))
        );
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains(PASTED), "{shown}");
        assert!(!shown.contains(META_SECRET), "{shown}");
    }

    #[test]
    fn instagram_tokens_renew_a_week_before_the_user_token_expires() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        paste(&mut app, &account, PASTED).unwrap();
        app.connection_check(account.id).unwrap().run().unwrap();
        assert!(
            !harness
                .meta
                .calls()
                .iter()
                .any(|call| matches!(call, MetaCall::Refresh(_)))
        );

        // Six days left: renewed first.
        let mut tokens = harness.tokens(&app, &account).unwrap();
        tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(tokens.access_token()),
                refresh_token: tokens.refresh_token().map(SecretText::new),
                expires_in: meta::MARGIN - Duration::from_secs(86_400),
                scopes: Vec::new(),
            },
            SystemTime::now(),
        );
        harness
            .secrets
            .set_tokens(app.profile().id, account.id, &tokens)
            .unwrap();
        let identity = app.connection_check(account.id).unwrap().run().unwrap();
        assert_eq!(identity.name, "@arquivosdoespaco");
        assert!(
            harness
                .meta
                .calls()
                .contains(&MetaCall::Refresh("fake-user-token-0001".into()))
        );
        let renewed = harness.tokens(&app, &account).unwrap();
        assert_eq!(renewed.access_token(), "page-0-of-fake-user-token-0002");
        assert_eq!(renewed.refresh_token(), Some("fake-user-token-0002"));
        assert!(!renewed.needs_refresh_within(SystemTime::now(), meta::MARGIN));
        assert_eq!(
            harness.state(&account).unwrap().expires_at,
            renewed.expires_at()
        );
    }

    #[test]
    fn opening_the_app_renews_only_the_connections_that_are_due() {
        let harness = Harness::new();
        let (mut app, due) = harness.instagram();
        let fresh = instagram_account(&app);
        paste(&mut app, &due, PASTED).unwrap();
        paste(&mut app, &fresh, "pasted-explorer-token-0002").unwrap();
        let tokens = harness.tokens(&app, &due).unwrap();
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(tokens.access_token()),
                refresh_token: tokens.refresh_token().map(SecretText::new),
                expires_in: meta::MARGIN - Duration::from_secs(86_400),
                scopes: Vec::new(),
            },
            SystemTime::now(),
        );
        harness
            .secrets
            .set_tokens(app.profile().id, due.id, &tokens)
            .unwrap();

        app.connection_renewal().run();
        let refreshes: Vec<_> = harness
            .meta
            .calls()
            .into_iter()
            .filter(|call| matches!(call, MetaCall::Refresh(_)))
            .collect();
        assert_eq!(
            refreshes,
            [MetaCall::Refresh("fake-user-token-0001".into())]
        );
        let renewed = harness.tokens(&app, &due).unwrap();
        assert!(!renewed.needs_refresh_within(SystemTime::now(), meta::MARGIN));
        assert!(harness.state(&due).unwrap().refreshed_at.is_some());
        assert!(harness.state(&fresh).unwrap().refreshed_at.is_none());
    }

    #[test]
    fn an_early_renewal_meta_cannot_answer_keeps_the_valid_tokens() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        paste(&mut app, &account, PASTED).unwrap();
        let tokens = harness.tokens(&app, &account).unwrap();
        let soon = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(tokens.access_token()),
                refresh_token: tokens.refresh_token().map(SecretText::new),
                expires_in: Duration::from_secs(86_400),
                scopes: Vec::new(),
            },
            SystemTime::now(),
        );
        harness
            .secrets
            .set_tokens(app.profile().id, account.id, &soon)
            .unwrap();
        *harness.meta.refresh_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::NetworkDown, "HTTP 500"));
        app.connection_check(account.id).unwrap().run().unwrap();
        assert_eq!(harness.tokens(&app, &account), Some(soon));

        *harness.meta.refresh_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::Refused, "HTTP 400: 190"));
        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::ReconnectNeeded(Network::InstagramReels)
        ));
        assert_eq!(
            error.message(),
            Some(Text::ConnectionReconnectHint(Network::InstagramReels))
        );
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::ReconnectNeeded {
                channel: "@arquivosdoespaco".into()
            }
        );
        // Pasting a new token reconnects.
        paste(&mut app, &account, "pasted-explorer-token-0002").unwrap();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "@arquivosdoespaco".into()
            }
        );
    }

    #[test]
    fn a_page_now_linked_to_another_account_needs_a_reconnect() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        paste(&mut app, &account, PASTED).unwrap();
        *harness.meta.identity.lock().unwrap() = Some(Ok(ConnectedIdentity {
            id: "17841400000000099".into(),
            name: "@someoneelse".into(),
        }));
        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::ReconnectNeeded(Network::InstagramReels)
        ));
        assert_eq!(
            harness.state(&account).unwrap().identity.name,
            "@arquivosdoespaco"
        );
    }

    #[test]
    fn a_page_no_longer_linked_needs_a_reconnect() {
        let harness = Harness::new();
        let (mut app, account) = harness.instagram();
        paste(&mut app, &account, PASTED).unwrap();
        *harness.meta.identity.lock().unwrap() = Some(Err(failure(
            SignInFailureKind::NoChannel,
            "the Page has no linked Instagram account",
        )));
        let error = app.connection_check(account.id).unwrap().run().unwrap_err();
        assert!(matches!(
            error,
            ConnectionError::ReconnectNeeded(Network::InstagramReels)
        ));
        assert_eq!(
            harness.state(&account).unwrap().status,
            ConnectionStatus::ReconnectNeeded
        );
    }

    #[test]
    fn disconnecting_revokes_only_when_no_other_instagram_account_shares_the_access() {
        let harness = Harness::new();
        let (mut app, first) = harness.instagram();
        let second = instagram_account(&app);
        paste(&mut app, &first, PASTED).unwrap();
        paste(&mut app, &second, "pasted-explorer-token-0002").unwrap();

        let done = app.disconnection(first.id).unwrap().run().unwrap();
        assert_eq!(
            done,
            Disconnected {
                revoked: false,
                kept_for_others: true,
                credentials_refused: false
            }
        );
        assert_eq!(harness.tokens(&app, &first), None);
        assert_eq!(harness.state(&first), None);
        assert!(
            !harness
                .meta
                .calls()
                .iter()
                .any(|call| matches!(call, MetaCall::Revoke(_)))
        );

        let done = app.disconnection(second.id).unwrap().run().unwrap();
        assert_eq!(
            done,
            Disconnected {
                revoked: true,
                kept_for_others: false,
                credentials_refused: false
            }
        );
        assert!(
            harness
                .meta
                .calls()
                .contains(&MetaCall::Revoke("fake-user-token-0002".into()))
        );
    }

    #[test]
    fn instagram_tokens_never_reach_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let harness = Harness::over(Arc::new(Database::open(&path).unwrap()));
        let (mut app, account) = harness.instagram();
        paste(&mut app, &account, PASTED).unwrap();
        let written = database_bytes(&path);
        assert!(
            contains(&written, "17841400000000001"),
            "the state is there"
        );
        for secret in [
            PASTED,
            "fake-user-token-0001",
            "page-0-of-fake-user-token-0001",
            META_SECRET,
        ] {
            assert!(!contains(&written, secret), "{secret} reached SQLite");
        }
    }

    #[test]
    fn the_consent_pages_follow_the_interface_language() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        app.set_ui_language(bardo_domain::UiLanguage::PtBr).unwrap();
        let attempt = app.connect(account.id).unwrap();
        assert_eq!(attempt.pages.done, app.text(Text::ConsentPageDone));
        assert_ne!(
            attempt.pages.done,
            crate::Catalog::load(bardo_domain::UiLanguage::EnUs).get(Text::ConsentPageDone)
        );
    }

    #[test]
    fn tiktok_connects_in_the_browser_at_its_callback_path() {
        let harness = Harness::new();
        let (mut app, account) = harness.tiktok();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
        assert_eq!(
            connect(&mut app, &account).unwrap().name,
            "Arquivos do Espaço"
        );
        assert_eq!(*harness.consent.paths.lock().unwrap(), ["/callback/"]);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::Connected {
                channel: "Arquivos do Espaço".into()
            }
        );
        assert!(matches!(
            harness.tiktok.calls()[0],
            Call::Exchange { ref client_secret, .. } if client_secret == TIKTOK_SECRET
        ));
        assert!(harness.sign_in.calls().is_empty(), "YouTube was not asked");
        let state = harness.state(&account).unwrap();
        assert_eq!(state.identity.id, "723f24d7-open-id");
        let masked = app
            .redactor()
            .redact(&format!("{TIKTOK_KEY} {TIKTOK_SECRET}"));
        assert!(!masked.contains(TIKTOK_KEY), "{masked}");
        assert!(!masked.contains(TIKTOK_SECRET), "{masked}");
    }

    #[test]
    fn x_connects_at_its_fixed_port_and_a_busy_port_says_so() {
        let harness = Harness::new();
        let mut app = harness.start();
        let account = account_on(&app, Network::X);
        app.save_app_credentials(Network::X, X_ID, X_SECRET)
            .unwrap();
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );

        // Another program holds the port X calls back on.
        *harness.consent.listen_failure.lock().unwrap() = Some(ConsentError::PortInUse(47147));
        let error = app.connect(account.id).unwrap_err();
        assert_eq!(error.message(), Some(Text::ConnectionPortInUse));

        assert_eq!(
            connect(&mut app, &account).unwrap().name,
            "@arquivosdoespaco"
        );
        assert_eq!(*harness.consent.paths.lock().unwrap(), ["/callback"; 2]);
        assert_eq!(*harness.consent.ports.lock().unwrap(), [Some(47147); 2]);
        assert!(matches!(
            harness.x.calls()[0],
            Call::Exchange { ref client_secret, .. } if client_secret == X_SECRET
        ));
        let masked = app.redactor().redact(&format!("{X_ID} {X_SECRET}"));
        assert!(!masked.contains(X_ID), "{masked}");
        assert!(!masked.contains(X_SECRET), "{masked}");
    }

    #[test]
    fn a_tiktok_refresh_keeps_the_rotated_refresh_token() {
        let harness = Harness::new();
        let (mut app, account) = harness.tiktok();
        // A token this close to its expiry is refreshed by the next check.
        *harness.tiktok.expires_in.lock().unwrap() = Duration::from_secs(60);
        connect(&mut app, &account).unwrap();
        assert_eq!(
            harness.tokens(&app, &account).unwrap().refresh_token(),
            Some("1//fake-refresh-0001")
        );
        app.connection_check(account.id).unwrap().run().unwrap();
        assert!(
            harness
                .tiktok
                .calls()
                .contains(&Call::Refresh("1//fake-refresh-0001".into()))
        );
        let tokens = harness.tokens(&app, &account).unwrap();
        assert_eq!(tokens.access_token(), "ya29.fake-access-0002");
        assert_eq!(tokens.refresh_token(), Some("1//fake-refresh-0002"));
        assert!(harness.state(&account).unwrap().refreshed_at.is_some());
    }

    #[test]
    fn a_refused_tiktok_refresh_needs_a_reconnect() {
        let harness = Harness::new();
        let (mut app, account) = harness.tiktok();
        *harness.tiktok.expires_in.lock().unwrap() = Duration::from_secs(60);
        connect(&mut app, &account).unwrap();
        *harness.tiktok.refresh_failure.lock().unwrap() = Some(failure(
            SignInFailureKind::Refused,
            "invalid_grant: Refresh token is invalid or expired.",
        ));
        assert!(matches!(
            app.connection_check(account.id).unwrap().run(),
            Err(ConnectionError::ReconnectNeeded(Network::TikTok))
        ));
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::ReconnectNeeded {
                channel: "Arquivos do Espaço".into()
            }
        );
    }

    #[test]
    fn disconnecting_hands_the_saved_app_credentials_to_the_revocation() {
        let harness = Harness::new();
        let (mut app, account) = harness.tiktok();
        connect(&mut app, &account).unwrap();
        let disconnected = app.disconnection(account.id).unwrap().run().unwrap();
        assert!(disconnected.revoked);
        assert_eq!(
            *harness.tiktok.revoked_with.lock().unwrap(),
            [Some(TIKTOK_KEY.to_owned())]
        );

        // Without saved credentials TikTok cannot revoke; Bardo still
        // forgets the tokens.
        connect(&mut app, &account).unwrap();
        app.remove_app_credentials(Network::TikTok).unwrap();
        *harness.tiktok.revoke_failure.lock().unwrap() = Some(failure(
            SignInFailureKind::ClientRejected,
            "revoking needs the app credentials",
        ));
        let disconnected = app.disconnection(account.id).unwrap().run().unwrap();
        assert_eq!(
            disconnected,
            Disconnected {
                revoked: false,
                kept_for_others: false,
                credentials_refused: true
            }
        );
        assert_eq!(harness.tiktok.revoked_with.lock().unwrap()[1], None);
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(harness.state(&account), None);
    }

    #[test]
    fn tiktok_tokens_and_secrets_never_reach_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let harness = Harness::over(Arc::new(Database::open(&path).unwrap()));
        let (mut app, account) = harness.tiktok();
        connect(&mut app, &account).unwrap();
        let written = database_bytes(&path);
        assert!(contains(&written, "723f24d7-open-id"), "the state is there");
        for secret in [
            "ya29.fake-access-0001",
            "1//fake-refresh-0001",
            "verifier-0001-abcdefgh",
            "4/fake-code",
            TIKTOK_KEY,
            TIKTOK_SECRET,
        ] {
            assert!(!contains(&written, secret), "{secret} reached SQLite");
        }
    }

    /// Makes the connection last confirmed `days` ago, its one-hour
    /// tokens long expired.
    fn age(harness: &Harness, account: &NetworkAccount, days: u64) {
        let state = harness.state(account).unwrap();
        let then = SystemTime::now() - Duration::from_secs(days * 86_400);
        let tokens = harness
            .secrets
            .tokens(state.owner, account.id)
            .unwrap()
            .unwrap();
        let expired = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new(tokens.access_token()),
                refresh_token: tokens.refresh_token().map(SecretText::new),
                expires_in: Duration::from_secs(3600),
                scopes: Vec::new(),
            },
            then,
        );
        harness
            .secrets
            .set_tokens(state.owner, account.id, &expired)
            .unwrap();
        NetworkConnectionRepository::save(
            &*harness.db,
            &NetworkConnection {
                connected_at: then,
                refreshed_at: Some(then),
                expires_at: then + Duration::from_secs(3600),
                ..state
            },
        )
        .unwrap();
    }

    #[test]
    fn the_upkeep_confirms_each_youtube_connection_and_keeps_its_data() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        // Last confirmed 20 days ago: the upkeep renews it, and reads the
        // channel's new title.
        age(&harness, &account, 20);
        *harness.sign_in.identity.lock().unwrap() = Ok(ConnectedIdentity {
            id: "UCfake-channel-0001".into(),
            name: "Arquivos do Espaço (novo)".into(),
        });

        app.youtube_upkeep().run();
        let state = harness.state(&account).unwrap();
        assert_eq!(state.identity.name, "Arquivos do Espaço (novo)");
        assert!(state.refreshed_at.unwrap() > SystemTime::now() - Duration::from_secs(60));
        assert!(matches!(
            harness.sign_in.calls()[..],
            [.., Call::Refresh(_), Call::Identity(_)]
        ));
        assert_eq!(
            harness.youtube_data.calls(),
            [testing::YouTubeDataCall::Expired(vec![account.id])]
        );
    }

    #[test]
    fn a_connection_unconfirmed_for_thirty_days_is_forgotten_with_its_data() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        // Revoked on Google's page: the renewal is refused.
        *harness.sign_in.refresh_failure.lock().unwrap() =
            Some(failure(SignInFailureKind::Refused, "invalid_grant"));
        age(&harness, &account, 28);
        app.youtube_upkeep().run();
        assert_eq!(
            harness.state(&account).map(|state| state.status),
            Some(ConnectionStatus::ReconnectNeeded),
            "still within the 30 days"
        );
        assert_eq!(
            harness.youtube_data.calls(),
            [testing::YouTubeDataCall::Expired(vec![account.id])]
        );

        // 29 days: it would pass 30 before the next upkeep.
        age(&harness, &account, 29);
        app.youtube_upkeep().run();
        assert_eq!(harness.state(&account), None);
        assert_eq!(harness.tokens(&app, &account), None);
        assert_eq!(
            app.connection_state(&account).unwrap(),
            ConnectionState::NotConnected
        );
        assert_eq!(
            harness.youtube_data.calls()[1..],
            [
                testing::YouTubeDataCall::Account(account.id),
                testing::YouTubeDataCall::Expired(Vec::new())
            ]
        );
    }

    #[test]
    fn without_the_privacy_policy_the_upkeep_calls_nothing_and_still_deletes() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        let mut profile = app.profile().clone();
        profile.privacy = None;
        ProfileRepository::save(&*harness.db, &profile).unwrap();
        drop(app);
        let calls = harness.sign_in.calls().len();

        let mut app = harness.start_unaccepted();
        app.youtube_upkeep().run();
        assert_eq!(harness.sign_in.calls().len(), calls, "no call to YouTube");
        assert_eq!(
            harness.youtube_data.calls(),
            [testing::YouTubeDataCall::Expired(vec![account.id])]
        );
        assert!(matches!(
            app.connect(account.id),
            Err(ConnectionError::PrivacyNotAccepted)
        ));
    }

    #[test]
    fn disconnecting_youtube_deletes_what_its_authorization_gave() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        app.disconnection(account.id).unwrap().run().unwrap();
        assert_eq!(
            harness.youtube_data.calls(),
            [testing::YouTubeDataCall::Account(account.id)]
        );

        // Other networks keep theirs: their policies differ.
        let (mut app, instagram) = harness.instagram();
        paste(&mut app, &instagram, PASTED).unwrap();
        app.disconnection(instagram.id).unwrap().run().unwrap();
        assert_eq!(harness.youtube_data.calls().len(), 1);
    }

    #[test]
    fn deleting_youtube_data_on_request_deletes_it_all() {
        let harness = Harness::new();
        let app = harness.start();
        let forgotten = app.forget_youtube_data().unwrap();
        assert_eq!(forgotten.research, 1);
        assert_eq!(
            harness.youtube_data.calls(),
            [testing::YouTubeDataCall::All]
        );
    }

    #[test]
    fn a_youtube_connection_alone_makes_youtube_wait_for_the_policy() {
        let harness = Harness::new();
        let (mut app, account) = harness.ready();
        connect(&mut app, &account).unwrap();
        app.remove_app_credentials(Network::YouTube).unwrap();
        let mut profile = app.profile().clone();
        profile.privacy = None;
        ProfileRepository::save(&*harness.db, &profile).unwrap();
        drop(app);

        let app = harness.start_unaccepted();
        assert!(app.youtube_waits_for_privacy());
        // Checking calls YouTube too.
        assert!(matches!(
            app.connection_check(account.id),
            Err(ConnectionError::PrivacyNotAccepted)
        ));
    }
}
