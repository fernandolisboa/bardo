//! Secret stores for provider keys, network app credentials and OAuth
//! tokens. None of them touches the database or any file Bardo writes
//! (ADR-0001, ADR-0008).

use std::collections::HashMap;
use std::sync::Mutex;

use bardo_domain::{
    ApiKey, AppCredentials, BankCode, BankKey, BankKeys, ConnectionSecrets, Network,
    NetworkAccountId, PlanSession, ProfileId, ProjectId, Provider, SecretStore, SecretStoreError,
    TokenSet,
};
use zeroize::Zeroizing;

/// The secret store of this platform: Windows Credential Manager on
/// Windows. Elsewhere (development builds on Linux or macOS) keys are kept
/// in memory and forgotten when the app closes.
pub fn platform_secret_store() -> Result<Box<dyn SecretStore>, SecretStoreError> {
    #[cfg(windows)]
    {
        Ok(Box::new(CredentialManager::new()?))
    }
    #[cfg(not(windows))]
    {
        Ok(Box::new(elsewhere("keys")))
    }
}

/// Where this platform keeps network app credentials and OAuth tokens: the
/// same store as provider keys.
pub fn platform_connection_secrets() -> Result<Box<dyn ConnectionSecrets>, SecretStoreError> {
    #[cfg(windows)]
    {
        Ok(Box::new(CredentialManager::new()?))
    }
    #[cfg(not(windows))]
    {
        Ok(Box::new(elsewhere("connections")))
    }
}

/// Where this platform keeps media banks' keys (#440): the same store as
/// provider keys.
pub fn platform_bank_keys() -> Result<Box<dyn BankKeys>, SecretStoreError> {
    #[cfg(windows)]
    {
        Ok(Box::new(CredentialManager::new()?))
    }
    #[cfg(not(windows))]
    {
        Ok(Box::new(elsewhere("banks")))
    }
}

#[cfg(not(windows))]
fn elsewhere(_kind: &str) -> MemorySecretStore {
    #[cfg(feature = "qa-replay")]
    return MemorySecretStore::of_the_trial(_kind);
    #[cfg(not(feature = "qa-replay"))]
    MemorySecretStore::default()
}

/// Keys in process memory only. For tests and non-Windows development.
/// Keeps Credential Manager's size limit, so tests see what Windows does.
#[derive(Default)]
pub struct MemorySecretStore {
    /// Everything kept, by credential name.
    blobs: Mutex<HashMap<String, Zeroizing<String>>>,
    #[cfg(all(feature = "qa-replay", not(windows)))]
    file: Option<std::path::PathBuf>,
    /// Refuses every write of a credential, as a locked or full store would.
    fail_writes: std::sync::atomic::AtomicBool,
}

impl MemorySecretStore {
    /// From now on, refuses (or takes again) every credential write.
    pub fn fail_writes(&self, fail: bool) {
        self.fail_writes
            .store(fail, std::sync::atomic::Ordering::SeqCst);
    }

    fn key(&self, target: &str, provider: Provider) -> Result<Option<ApiKey>, SecretStoreError> {
        self.blobs()
            .get(target)
            .map(|stored| ApiKey::parse(provider, stored).map_err(|_| malformed("key")))
            .transpose()
    }

    fn blobs(&self) -> std::sync::MutexGuard<'_, HashMap<String, Zeroizing<String>>> {
        self.blobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn put(&self, target: String, value: Zeroizing<String>) -> Result<(), SecretStoreError> {
        if self.fail_writes.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SecretStoreError("the store refused the write".into()));
        }
        if value.len() > MAX_BLOB_BYTES {
            return Err(too_long(value.len()));
        }
        self.keep(target, value);
        Ok(())
    }

    fn keep(&self, target: String, value: Zeroizing<String>) {
        let mut blobs = self.blobs();
        blobs.insert(target, value);
        self.write_down(&blobs);
    }

    fn forget(&self, target: &str) {
        let mut blobs = self.blobs();
        blobs.remove(target);
        self.write_down(&blobs);
    }

    #[cfg(not(all(feature = "qa-replay", not(windows))))]
    fn write_down(&self, _: &HashMap<String, Zeroizing<String>>) {}
}

/// A QA build tried on Linux (`e2e/qa/local`) keeps its stand-in keys from
/// one start to the next, as Credential Manager does on the Windows runner:
/// in the file `BARDO_QA_SECRETS` names. No other build has this.
#[cfg(all(feature = "qa-replay", not(windows)))]
impl MemorySecretStore {
    fn of_the_trial(kind: &str) -> Self {
        let file = std::env::var_os("BARDO_QA_SECRETS")
            .map(|file| std::path::PathBuf::from(file).with_extension(kind));
        let kept: HashMap<String, String> = file
            .as_ref()
            .and_then(|file| std::fs::read(file).ok())
            .and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default();
        let blobs = kept
            .into_iter()
            .map(|(target, value)| (target, Zeroizing::new(value)))
            .collect();
        Self {
            blobs: Mutex::new(blobs),
            file,
            ..Self::default()
        }
    }

    fn write_down(&self, blobs: &HashMap<String, Zeroizing<String>>) {
        let Some(file) = &self.file else { return };
        let plain: HashMap<&str, &str> = blobs
            .iter()
            .map(|(target, value)| (target.as_str(), value.as_str()))
            .collect();
        let written = serde_json::to_vec(&plain).map(|kept| std::fs::write(file, kept));
        if !matches!(written, Ok(Ok(()))) {
            tracing::warn!("the trial's keys were not kept");
        }
    }
}

impl BankKeys for MemorySecretStore {
    fn bank_key(
        &self,
        owner: ProfileId,
        bank: BankCode,
    ) -> Result<Option<BankKey>, SecretStoreError> {
        self.blobs()
            .get(&bank_target(owner, bank))
            .map(|stored| BankKey::parse(stored).map_err(|_| malformed("bank key")))
            .transpose()
    }

    fn set_bank_key(
        &self,
        owner: ProfileId,
        bank: BankCode,
        key: &BankKey,
    ) -> Result<(), SecretStoreError> {
        self.put(
            bank_target(owner, bank),
            Zeroizing::new(key.expose().to_owned()),
        )
    }

    fn delete_bank_key(&self, owner: ProfileId, bank: BankCode) -> Result<(), SecretStoreError> {
        if self.fail_writes.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SecretStoreError("the store refused the change".into()));
        }
        self.forget(&bank_target(owner, bank));
        Ok(())
    }
}

impl ConnectionSecrets for MemorySecretStore {
    fn app_credentials(
        &self,
        owner: ProfileId,
        network: Network,
    ) -> Result<Option<AppCredentials>, SecretStoreError> {
        self.blobs()
            .get(&app_credentials_target(owner, network))
            .map(|stored| {
                AppCredentials::decode(network, stored).ok_or_else(|| malformed("app credentials"))
            })
            .transpose()
    }

    fn set_app_credentials(
        &self,
        owner: ProfileId,
        network: Network,
        credentials: &AppCredentials,
    ) -> Result<(), SecretStoreError> {
        self.put(app_credentials_target(owner, network), credentials.encode())
    }

    fn delete_app_credentials(
        &self,
        owner: ProfileId,
        network: Network,
    ) -> Result<(), SecretStoreError> {
        self.forget(&app_credentials_target(owner, network));
        Ok(())
    }

    fn tokens(
        &self,
        owner: ProfileId,
        account: NetworkAccountId,
    ) -> Result<Option<TokenSet>, SecretStoreError> {
        self.blobs()
            .get(&tokens_target(owner, account))
            .map(|stored| TokenSet::decode(stored).ok_or_else(|| malformed("tokens")))
            .transpose()
    }

    fn set_tokens(
        &self,
        owner: ProfileId,
        account: NetworkAccountId,
        tokens: &TokenSet,
    ) -> Result<(), SecretStoreError> {
        let encoded = tokens
            .encode()
            .map_err(|error| SecretStoreError(Box::new(error)))?;
        self.put(tokens_target(owner, account), encoded)
    }

    fn delete_tokens(
        &self,
        owner: ProfileId,
        account: NetworkAccountId,
    ) -> Result<(), SecretStoreError> {
        self.forget(&tokens_target(owner, account));
        Ok(())
    }

    fn plan_session(
        &self,
        owner: ProfileId,
        provider: Provider,
    ) -> Result<Option<PlanSession>, SecretStoreError> {
        read_plan_session(self, &plan_target(owner, provider))
    }

    fn set_plan_session(
        &self,
        owner: ProfileId,
        provider: Provider,
        session: &PlanSession,
    ) -> Result<(), SecretStoreError> {
        write_plan_session(self, &plan_target(owner, provider), session)
    }

    fn delete_plan_session(
        &self,
        owner: ProfileId,
        provider: Provider,
    ) -> Result<(), SecretStoreError> {
        split::remove(self, &plan_target(owner, provider))
    }

    fn plan_host_id(&self, provider: Provider) -> Result<Option<String>, SecretStoreError> {
        Ok(self
            .blobs()
            .get(&host_target(provider))
            .map(|id| id.as_str().to_owned()))
    }

    fn set_plan_host_id(&self, provider: Provider, host_id: &str) -> Result<(), SecretStoreError> {
        self.put(host_target(provider), Zeroizing::new(host_id.to_owned()))
    }
}

impl split::Blobs for MemorySecretStore {
    fn read_blob(&self, target: &str) -> Result<Option<Zeroizing<String>>, SecretStoreError> {
        Ok(self.blobs().get(target).cloned())
    }

    fn write_blob(&self, target: &str, text: &str) -> Result<(), SecretStoreError> {
        self.put(target.to_owned(), Zeroizing::new(text.to_owned()))
    }

    fn remove_blob(&self, target: &str) -> Result<(), SecretStoreError> {
        self.forget(target);
        Ok(())
    }
}

fn read_plan_session(
    store: &impl split::Blobs,
    target: &str,
) -> Result<Option<PlanSession>, SecretStoreError> {
    split::read(store, target)?
        .map(|stored| PlanSession::decode(&stored).ok_or_else(|| malformed("plan session")))
        .transpose()
}

fn write_plan_session(
    store: &impl split::Blobs,
    target: &str,
    session: &PlanSession,
) -> Result<(), SecretStoreError> {
    let encoded = session
        .encode()
        .map_err(|error| SecretStoreError(Box::new(error)))?;
    split::write(store, target, &encoded)
}

/// A secret longer than one credential holds (a ChatGPT plan's sign-in,
/// whose tokens are long, ADR-0061), kept over several. The credential
/// named by the target holds the secret itself when it fits, as every
/// secret was kept before; otherwise a head that names a generation and
/// how many parts it has, the parts under `target/generation/n`. A new
/// secret's parts are written first and the head last, so a write that
/// stops half-way leaves the earlier secret whole; the earlier parts go
/// once the head names the new ones.
mod split {
    use bardo_domain::SecretStoreError;
    use zeroize::Zeroizing;

    use super::{MAX_BLOB_BYTES, malformed};

    const HEAD: &str = "bardo-parts-1";
    /// `PlanSession::MAX_STORED_BYTES` over parts of one credential each.
    const MAX_PARTS: usize = bardo_domain::PlanSession::MAX_STORED_BYTES / MAX_BLOB_BYTES;

    pub(super) trait Blobs {
        fn read_blob(&self, target: &str) -> Result<Option<Zeroizing<String>>, SecretStoreError>;
        fn write_blob(&self, target: &str, text: &str) -> Result<(), SecretStoreError>;
        fn remove_blob(&self, target: &str) -> Result<(), SecretStoreError>;
    }

    /// The generation and part count a head names; `None` for a secret
    /// kept whole.
    fn head(stored: &str) -> Option<Option<(&str, usize)>> {
        let rest = stored.strip_prefix(HEAD)?.strip_prefix('\n');
        Some(rest.and_then(|rest| {
            let (generation, count) = rest.split_once('\n')?;
            let count: usize = count.parse().ok()?;
            let fits = !generation.is_empty()
                && generation.chars().all(|c| c.is_ascii_alphanumeric())
                && (1..=MAX_PARTS).contains(&count);
            fits.then_some((generation, count))
        }))
    }

    fn part(target: &str, generation: &str, index: usize) -> String {
        format!("{target}/{generation}/{index}")
    }

    pub(super) fn read(
        store: &impl Blobs,
        target: &str,
    ) -> Result<Option<Zeroizing<String>>, SecretStoreError> {
        let Some(stored) = store.read_blob(target)? else {
            return Ok(None);
        };
        let (generation, count) = match head(&stored) {
            None => return Ok(Some(stored)),
            Some(None) => return Err(malformed("parts")),
            Some(Some(parts)) => parts,
        };
        let mut whole = Zeroizing::new(String::new());
        for index in 0..count {
            let piece = store
                .read_blob(&part(target, generation, index))?
                .ok_or_else(|| malformed("parts"))?;
            whole.push_str(&piece);
        }
        Ok(Some(whole))
    }

    pub(super) fn write(
        store: &impl Blobs,
        target: &str,
        text: &str,
    ) -> Result<(), SecretStoreError> {
        let earlier = store.read_blob(target)?;
        if text.len() <= MAX_BLOB_BYTES && !text.starts_with(HEAD) {
            store.write_blob(target, text)?;
        } else {
            let generation = uuid::Uuid::new_v4().simple().to_string();
            let pieces = pieces(text);
            if pieces.len() > MAX_PARTS {
                return Err(super::too_long(text.len()));
            }
            let written = pieces
                .iter()
                .enumerate()
                .try_for_each(|(index, piece)| {
                    store.write_blob(&part(target, &generation, index), piece)
                })
                .and_then(|()| {
                    store.write_blob(target, &format!("{HEAD}\n{generation}\n{}", pieces.len()))
                });
            if let Err(error) = written {
                // No head names the new parts: take them back, so no
                // token is left where nothing would find it.
                for index in 0..pieces.len() {
                    let _ = store.remove_blob(&part(target, &generation, index));
                }
                return Err(error);
            }
        }
        remove_parts(store, target, earlier.as_deref().map(|e| e.as_str()));
        Ok(())
    }

    /// Removes the parts first and the head last, so a failure leaves a
    /// head that still names what is left, and is an error: a sign-out
    /// that could not remove a token says so.
    pub(super) fn remove(store: &impl Blobs, target: &str) -> Result<(), SecretStoreError> {
        let earlier = store.read_blob(target)?;
        if let Some(Some((generation, count))) = earlier.as_deref().and_then(|e| head(e)) {
            for index in 0..count {
                store.remove_blob(&part(target, generation, index))?;
            }
        }
        store.remove_blob(target)
    }

    /// The parts an earlier head named, unless the head now names them.
    /// A part left behind holds a secret that no longer works; it is
    /// logged, not an error.
    fn remove_parts(store: &impl Blobs, target: &str, earlier: Option<&str>) {
        let Some(Some((generation, count))) = earlier.and_then(head) else {
            return;
        };
        let current = store.read_blob(target).ok().flatten();
        if current
            .as_deref()
            .and_then(|stored| head(stored))
            .flatten()
            .is_some_and(|(now, _)| now == generation)
        {
            return;
        }
        for index in 0..count {
            if let Err(error) = store.remove_blob(&part(target, generation, index)) {
                tracing::warn!(error = %error.0, "could not remove an earlier part of a secret");
            }
        }
    }

    /// `text` cut into pieces of at most one credential, at character
    /// boundaries.
    fn pieces(text: &str) -> Vec<&str> {
        let mut pieces = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let mut end = rest.len().min(MAX_BLOB_BYTES);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            let (piece, tail) = rest.split_at(end);
            pieces.push(piece);
            rest = tail;
        }
        pieces
    }
}

impl SecretStore for MemorySecretStore {
    fn get(
        &self,
        owner: ProfileId,
        provider: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError> {
        self.key(&credential_target(owner, provider), provider)
    }

    fn set(
        &self,
        owner: ProfileId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError> {
        self.keep(
            credential_target(owner, provider),
            Zeroizing::new(key.expose().to_owned()),
        );
        Ok(())
    }

    fn delete(&self, owner: ProfileId, provider: Provider) -> Result<(), SecretStoreError> {
        self.forget(&credential_target(owner, provider));
        Ok(())
    }

    fn project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError> {
        self.key(
            &project_credential_target(owner, project, provider),
            provider,
        )
    }

    fn set_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
        key: &ApiKey,
    ) -> Result<(), SecretStoreError> {
        if self.fail_writes.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SecretStoreError("the store refused the write".into()));
        }
        self.keep(
            project_credential_target(owner, project, provider),
            Zeroizing::new(key.expose().to_owned()),
        );
        Ok(())
    }

    fn delete_project_key(
        &self,
        owner: ProfileId,
        project: ProjectId,
        provider: Provider,
    ) -> Result<(), SecretStoreError> {
        if self.fail_writes.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(SecretStoreError("the store refused the change".into()));
        }
        self.forget(&project_credential_target(owner, project, provider));
        Ok(())
    }
}

/// Name of the credential holding a profile's key for a provider, as
/// Windows Credential Manager lists it (under "Generic Credentials").
pub fn credential_target(owner: ProfileId, provider: Provider) -> String {
    format!("Bardo/{owner}/{}", provider.code())
}

/// Name of the credential holding a project's own key for a provider
/// (#343), beside the profile's keys.
pub fn project_credential_target(
    owner: ProfileId,
    project: ProjectId,
    provider: Provider,
) -> String {
    format!("Bardo/{owner}/project/{project}/{}", provider.code())
}

/// Name of the credential holding a profile's app credentials for a
/// network.
pub fn app_credentials_target(owner: ProfileId, network: Network) -> String {
    format!("Bardo/{owner}/app/{}", network.code())
}

/// Name of the credential holding a network account's OAuth tokens.
pub fn tokens_target(owner: ProfileId, account: NetworkAccountId) -> String {
    format!("Bardo/{owner}/tokens/{account}")
}

/// Name of the credential holding the sign-in of a provider Bardo signs
/// in to (ADR-0028): its client id and tokens.
pub fn plan_target(owner: ProfileId, provider: Provider) -> String {
    format!("Bardo/{owner}/plan/{}", provider.code())
}

/// Name of the credential holding this computer's id for a plan that asks
/// for one (the ChatGPT plan's host id): one per computer, not per profile.
pub fn host_target(provider: Provider) -> String {
    format!("Bardo/host/{}", provider.code())
}

/// Name of the credential holding a profile's key for a media bank
/// (#440).
pub fn bank_target(owner: ProfileId, bank: BankCode) -> String {
    format!("Bardo/{owner}/bank/{}", bank.code())
}

/// What one generic Windows credential holds
/// (`CRED_MAX_CREDENTIAL_BLOB_SIZE`). App credentials and tokens are stored
/// as UTF-8 bytes, so this is their limit in bytes.
const MAX_BLOB_BYTES: usize = TokenSet::MAX_STORED_BYTES;

fn too_long(bytes: usize) -> SecretStoreError {
    SecretStoreError(Box::new(StoreFailure(format!(
        "the secret is {bytes} bytes, over the {MAX_BLOB_BYTES} a credential holds"
    ))))
}

fn malformed(what: &str) -> SecretStoreError {
    SecretStoreError(Box::new(StoreFailure(format!(
        "the stored {what} are malformed"
    ))))
}

/// A secret store failure, described without the failing value: some
/// platform errors carry the raw secret bytes, so they are never wrapped.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct StoreFailure(String);

/// How many times a change to a credential is made before it counts as not
/// kept, and how many reads after each one may still show the earlier
/// state (`kept`).
const CHANGE_ATTEMPTS: u32 = 4;
const SETTLE_READS: u32 = 20;

/// How long to wait between those reads.
#[cfg_attr(not(windows), allow(dead_code))]
const SETTLE_PAUSE: std::time::Duration = std::time::Duration::from_millis(5);

/// Makes a change through `apply` and returns once `shows` reads it back,
/// making it again when a few reads in a row (`SETTLE_READS`, `pause`
/// between them) do not show it. False when it never shows.
///
/// On GitHub's Windows runners, a read right after a successful
/// `CredWriteW` or `CredDeleteW` now and then returned the state from
/// before it (#200): in about one run in ten of the storage tests, on some
/// machines and not others, more often while another process wrote
/// credentials in the same logon. Twice the change showed within 17 ms of
/// the wrong read; once a deleted credential was still there 5 s later.
/// The cause is in Credential Manager and not known; Bardo's calls map one
/// to one onto the Windows API, which reported success each time.
#[cfg_attr(not(windows), allow(dead_code))]
fn kept<E>(
    mut apply: impl FnMut() -> Result<(), E>,
    mut shows: impl FnMut() -> Result<bool, E>,
    mut pause: impl FnMut(),
) -> Result<bool, E> {
    for _ in 0..CHANGE_ATTEMPTS {
        apply()?;
        for read in 1..=SETTLE_READS {
            if shows()? {
                return Ok(true);
            }
            if read < SETTLE_READS {
                pause();
            }
        }
    }
    Ok(false)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn not_kept(action: &str) -> SecretStoreError {
    SecretStoreError(Box::new(StoreFailure(format!(
        "could not {action} the credential: Credential Manager did not keep the change"
    ))))
}

#[cfg(windows)]
pub use credential_manager::CredentialManager;

#[cfg(windows)]
mod credential_manager {
    use std::collections::HashMap;
    use std::sync::Arc;

    use bardo_domain::{
        ApiKey, AppCredentials, BankCode, BankKey, BankKeys, ConnectionSecrets, Network,
        NetworkAccountId, PlanSession, ProfileId, ProjectId, Provider, SecretStore,
        SecretStoreError, TokenSet,
    };
    use keyring_core::Entry;
    use keyring_core::api::CredentialStoreApi as _;
    use windows_native_keyring_store::Store;
    use zeroize::Zeroizing;

    use super::{
        MAX_BLOB_BYTES, SETTLE_PAUSE, StoreFailure, app_credentials_target, bank_target,
        credential_target, host_target, kept, malformed, not_kept, plan_target,
        project_credential_target, read_plan_session, split, tokens_target, too_long,
        write_plan_session,
    };

    /// Generic credentials in Windows Credential Manager, readable only by
    /// the signed-in Windows user. Persistence is local to this computer:
    /// keys do not roam with a domain profile.
    pub struct CredentialManager {
        store: Arc<Store>,
    }

    impl CredentialManager {
        pub fn new() -> Result<Self, SecretStoreError> {
            let store = Store::new().map_err(|error| failure("open", &error))?;
            Ok(Self { store })
        }

        fn entry(&self, owner: ProfileId, provider: Provider) -> Result<Entry, SecretStoreError> {
            let target = credential_target(owner, provider);
            let modifiers = HashMap::from([("target", target.as_str()), ("persistence", "Local")]);
            let owner = owner.to_string();
            self.store
                .build(provider.code(), &owner, Some(&modifiers))
                .map_err(|error| failure("address", &error))
        }

        /// A project's own key for a provider (#343).
        fn project_entry(
            &self,
            owner: ProfileId,
            project: ProjectId,
            provider: Provider,
        ) -> Result<Entry, SecretStoreError> {
            let target = project_credential_target(owner, project, provider);
            let modifiers = HashMap::from([("target", target.as_str()), ("persistence", "Local")]);
            let user = format!("{owner}/{project}");
            self.store
                .build(provider.code(), &user, Some(&modifiers))
                .map_err(|error| failure("address", &error))
        }

        fn read_key(entry: &Entry, provider: Provider) -> Result<Option<ApiKey>, SecretStoreError> {
            match entry.get_password() {
                Ok(stored) => ApiKey::parse(provider, &stored).map(Some).map_err(|error| {
                    SecretStoreError(Box::new(StoreFailure(format!(
                        "the stored {provider} key is not usable: {error}"
                    ))))
                }),
                Err(keyring_core::Error::NoEntry) => Ok(None),
                Err(error) => Err(failure("read", &error)),
            }
        }

        fn write_key(entry: &Entry, key: &ApiKey) -> Result<(), SecretStoreError> {
            // Windows keeps a password as UTF-16, little-endian.
            let stored: Zeroizing<Vec<u8>> = Zeroizing::new(
                key.expose()
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            );
            write_entry(entry, &stored, |entry| entry.set_password(key.expose()))
        }

        /// A credential addressed by its full name. `service` groups them
        /// for the store; the target is what Credential Manager lists.
        fn named(&self, target: &str, service: &str) -> Result<Entry, SecretStoreError> {
            let modifiers = HashMap::from([("target", target), ("persistence", "Local")]);
            self.store
                .build(service, target, Some(&modifiers))
                .map_err(|error| failure("address", &error))
        }

        /// The UTF-8 text stored under `target`. Stored as bytes rather
        /// than a password, which Windows keeps as UTF-16 and so halves
        /// the room.
        fn read(
            &self,
            target: &str,
            service: &str,
        ) -> Result<Option<Zeroizing<String>>, SecretStoreError> {
            match self.named(target, service)?.get_secret() {
                Ok(bytes) => {
                    let bytes = Zeroizing::new(bytes);
                    std::str::from_utf8(&bytes)
                        .map(|text| Some(Zeroizing::new(text.to_owned())))
                        .map_err(|_| malformed(service))
                }
                Err(keyring_core::Error::NoEntry) => Ok(None),
                Err(error) => Err(failure("read", &error)),
            }
        }

        fn write(&self, target: &str, service: &str, text: &str) -> Result<(), SecretStoreError> {
            if text.len() > MAX_BLOB_BYTES {
                return Err(too_long(text.len()));
            }
            let entry = self.named(target, service)?;
            write_entry(&entry, text.as_bytes(), |entry| {
                entry.set_secret(text.as_bytes())
            })
        }

        fn remove(&self, target: &str, service: &str) -> Result<(), SecretStoreError> {
            delete_entry(&self.named(target, service)?)
        }
    }

    const APP_CREDENTIALS: &str = "app credentials";
    const TOKENS: &str = "tokens";
    const PLAN: &str = "plan session";
    const HOST: &str = "plan host";
    const BANK_KEY: &str = "bank key";

    impl BankKeys for CredentialManager {
        fn bank_key(
            &self,
            owner: ProfileId,
            bank: BankCode,
        ) -> Result<Option<BankKey>, SecretStoreError> {
            self.read(&bank_target(owner, bank), BANK_KEY)?
                .map(|stored| BankKey::parse(&stored).map_err(|_| malformed(BANK_KEY)))
                .transpose()
        }

        fn set_bank_key(
            &self,
            owner: ProfileId,
            bank: BankCode,
            key: &BankKey,
        ) -> Result<(), SecretStoreError> {
            self.write(&bank_target(owner, bank), BANK_KEY, key.expose())
        }

        fn delete_bank_key(
            &self,
            owner: ProfileId,
            bank: BankCode,
        ) -> Result<(), SecretStoreError> {
            self.remove(&bank_target(owner, bank), BANK_KEY)
        }
    }

    impl ConnectionSecrets for CredentialManager {
        fn app_credentials(
            &self,
            owner: ProfileId,
            network: Network,
        ) -> Result<Option<AppCredentials>, SecretStoreError> {
            self.read(&app_credentials_target(owner, network), APP_CREDENTIALS)?
                .map(|stored| {
                    AppCredentials::decode(network, &stored)
                        .ok_or_else(|| malformed(APP_CREDENTIALS))
                })
                .transpose()
        }

        fn set_app_credentials(
            &self,
            owner: ProfileId,
            network: Network,
            credentials: &AppCredentials,
        ) -> Result<(), SecretStoreError> {
            self.write(
                &app_credentials_target(owner, network),
                APP_CREDENTIALS,
                &credentials.encode(),
            )
        }

        fn delete_app_credentials(
            &self,
            owner: ProfileId,
            network: Network,
        ) -> Result<(), SecretStoreError> {
            self.remove(&app_credentials_target(owner, network), APP_CREDENTIALS)
        }

        fn tokens(
            &self,
            owner: ProfileId,
            account: NetworkAccountId,
        ) -> Result<Option<TokenSet>, SecretStoreError> {
            self.read(&tokens_target(owner, account), TOKENS)?
                .map(|stored| TokenSet::decode(&stored).ok_or_else(|| malformed(TOKENS)))
                .transpose()
        }

        fn set_tokens(
            &self,
            owner: ProfileId,
            account: NetworkAccountId,
            tokens: &TokenSet,
        ) -> Result<(), SecretStoreError> {
            let encoded = tokens
                .encode()
                .map_err(|error| SecretStoreError(Box::new(error)))?;
            self.write(&tokens_target(owner, account), TOKENS, &encoded)
        }

        fn delete_tokens(
            &self,
            owner: ProfileId,
            account: NetworkAccountId,
        ) -> Result<(), SecretStoreError> {
            self.remove(&tokens_target(owner, account), TOKENS)
        }

        fn plan_session(
            &self,
            owner: ProfileId,
            provider: Provider,
        ) -> Result<Option<PlanSession>, SecretStoreError> {
            read_plan_session(self, &plan_target(owner, provider))
        }

        fn set_plan_session(
            &self,
            owner: ProfileId,
            provider: Provider,
            session: &PlanSession,
        ) -> Result<(), SecretStoreError> {
            write_plan_session(self, &plan_target(owner, provider), session)
        }

        fn delete_plan_session(
            &self,
            owner: ProfileId,
            provider: Provider,
        ) -> Result<(), SecretStoreError> {
            split::remove(self, &plan_target(owner, provider))
        }

        fn plan_host_id(&self, provider: Provider) -> Result<Option<String>, SecretStoreError> {
            Ok(self
                .read(&host_target(provider), HOST)?
                .map(|id| id.as_str().to_owned()))
        }

        fn set_plan_host_id(
            &self,
            provider: Provider,
            host_id: &str,
        ) -> Result<(), SecretStoreError> {
            self.write(&host_target(provider), HOST, host_id)
        }
    }

    impl split::Blobs for CredentialManager {
        fn read_blob(&self, target: &str) -> Result<Option<Zeroizing<String>>, SecretStoreError> {
            self.read(target, PLAN)
        }

        fn write_blob(&self, target: &str, text: &str) -> Result<(), SecretStoreError> {
            self.write(target, PLAN, text)
        }

        fn remove_blob(&self, target: &str) -> Result<(), SecretStoreError> {
            self.remove(target, PLAN)
        }
    }

    impl SecretStore for CredentialManager {
        fn get(
            &self,
            owner: ProfileId,
            provider: Provider,
        ) -> Result<Option<ApiKey>, SecretStoreError> {
            Self::read_key(&self.entry(owner, provider)?, provider)
        }

        fn set(
            &self,
            owner: ProfileId,
            provider: Provider,
            key: &ApiKey,
        ) -> Result<(), SecretStoreError> {
            Self::write_key(&self.entry(owner, provider)?, key)
        }

        fn delete(&self, owner: ProfileId, provider: Provider) -> Result<(), SecretStoreError> {
            delete_entry(&self.entry(owner, provider)?)
        }

        fn project_key(
            &self,
            owner: ProfileId,
            project: ProjectId,
            provider: Provider,
        ) -> Result<Option<ApiKey>, SecretStoreError> {
            Self::read_key(&self.project_entry(owner, project, provider)?, provider)
        }

        fn set_project_key(
            &self,
            owner: ProfileId,
            project: ProjectId,
            provider: Provider,
            key: &ApiKey,
        ) -> Result<(), SecretStoreError> {
            Self::write_key(&self.project_entry(owner, project, provider)?, key)
        }

        fn delete_project_key(
            &self,
            owner: ProfileId,
            project: ProjectId,
            provider: Provider,
        ) -> Result<(), SecretStoreError> {
            delete_entry(&self.project_entry(owner, project, provider)?)
        }
    }

    /// The credential's bytes as stored, without decoding them, so a
    /// malformed one never stops it being replaced or deleted.
    fn stored_bytes(entry: &Entry) -> Result<Option<Zeroizing<Vec<u8>>>, SecretStoreError> {
        match entry.get_secret() {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(error) => Err(failure("read", &error)),
        }
    }

    /// Writes `stored` through `set` and reads it back (`kept`). The write
    /// is made again only while reads still show what was there before it:
    /// a different value means another of Bardo's processes wrote after
    /// it, and the later write wins.
    fn write_entry(
        entry: &Entry,
        stored: &[u8],
        set: impl Fn(&Entry) -> keyring_core::Result<()>,
    ) -> Result<(), SecretStoreError> {
        let before = stored_bytes(entry)?;
        let written = kept(
            || set(entry).map_err(|error| failure("write", &error)),
            || {
                let now = stored_bytes(entry)?;
                Ok(now.as_deref().map(Vec::as_slice) == Some(stored) || now != before)
            },
            settle,
        )?;
        if written {
            Ok(())
        } else {
            Err(not_kept("write"))
        }
    }

    /// Deletes the credential, one already gone included, and reads it back
    /// (`kept`): made again while reads still show it as it was.
    fn delete_entry(entry: &Entry) -> Result<(), SecretStoreError> {
        let before = stored_bytes(entry)?;
        let removed = kept(
            || match entry.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                Err(error) => Err(failure("delete", &error)),
            },
            || {
                let now = stored_bytes(entry)?;
                Ok(now.is_none() || now != before)
            },
            settle,
        )?;
        if removed {
            Ok(())
        } else {
            Err(not_kept("delete"))
        }
    }

    fn settle() {
        std::thread::sleep(SETTLE_PAUSE);
    }

    /// Keeps only errors that cannot carry the secret; the rest become a
    /// fixed description.
    fn failure(action: &str, error: &keyring_core::Error) -> SecretStoreError {
        use keyring_core::Error;
        let cause = match error {
            Error::PlatformFailure(_)
            | Error::NoStorageAccess(_)
            | Error::NoEntry
            | Error::TooLong(..)
            | Error::Invalid(..)
            | Error::NoDefaultStore
            | Error::NotSupportedByStore(_) => error.to_string(),
            Error::BadEncoding(_) | Error::BadDataFormat(..) => {
                "the stored secret is malformed".to_owned()
            }
            _ => "unexpected credential store error".to_owned(),
        };
        SecretStoreError(Box::new(StoreFailure(format!(
            "could not {action} the credential: {cause}"
        ))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(provider: Provider, text: &str) -> ApiKey {
        ApiKey::parse(provider, text).unwrap()
    }

    /// The contract every secret store keeps. Run against each adapter.
    fn contract(store: &dyn SecretStore) {
        let owner = ProfileId::new();
        let other = ProfileId::new();
        let claude = key(Provider::Claude, "sk-ant-test-0001");

        assert_eq!(store.get(owner, Provider::Claude).unwrap(), None);

        store.set(owner, Provider::Claude, &claude).unwrap();
        assert_eq!(
            store.get(owner, Provider::Claude).unwrap(),
            Some(claude.clone())
        );
        assert_eq!(store.get(owner, Provider::Gemini).unwrap(), None);
        assert_eq!(store.get(other, Provider::Claude).unwrap(), None);

        let replacement = key(Provider::Claude, "sk-ant-test-0002");
        store.set(owner, Provider::Claude, &replacement).unwrap();
        assert_eq!(
            store.get(owner, Provider::Claude).unwrap(),
            Some(replacement)
        );

        store.delete(owner, Provider::Claude).unwrap();
        assert_eq!(store.get(owner, Provider::Claude).unwrap(), None);
        store.delete(owner, Provider::Claude).unwrap();

        // A project's own key is apart from the profile's and from every
        // other project's (#343).
        let (project, elsewhere) = (ProjectId::new(), ProjectId::new());
        let own = key(Provider::Claude, "sk-ant-test-0003");
        store.set(owner, Provider::Claude, &claude).unwrap();
        assert_eq!(
            store.project_key(owner, project, Provider::Claude).unwrap(),
            None
        );
        store
            .set_project_key(owner, project, Provider::Claude, &own)
            .unwrap();
        assert_eq!(
            store.project_key(owner, project, Provider::Claude).unwrap(),
            Some(own.clone())
        );
        assert_eq!(store.get(owner, Provider::Claude).unwrap(), Some(claude));
        assert_eq!(
            store
                .project_key(owner, elsewhere, Provider::Claude)
                .unwrap(),
            None
        );
        assert_eq!(
            store.project_key(other, project, Provider::Claude).unwrap(),
            None
        );
        assert_eq!(
            store.project_key(owner, project, Provider::Gemini).unwrap(),
            None
        );
        store
            .delete_project_key(owner, project, Provider::Claude)
            .unwrap();
        assert_eq!(
            store.project_key(owner, project, Provider::Claude).unwrap(),
            None
        );
        store
            .delete_project_key(owner, project, Provider::Claude)
            .unwrap();
        store.delete(owner, Provider::Claude).unwrap();
    }

    #[test]
    fn memory_store_keeps_the_contract() {
        contract(&MemorySecretStore::default());
    }

    // Fake values, split so secret scanners do not take them for real ones.
    const GOOGLE_ID: &str = concat!("1234567890-abc123def456", ".apps.googleusercontent.com");

    fn credentials(secret: &str) -> AppCredentials {
        AppCredentials::parse(Network::YouTube, GOOGLE_ID, secret).unwrap()
    }

    fn tokens(access: &str, refresh: Option<&str>) -> TokenSet {
        TokenSet::granted(
            &bardo_domain::TokenGrant {
                access_token: bardo_domain::SecretText::new(access),
                refresh_token: refresh.map(bardo_domain::SecretText::new),
                expires_in: std::time::Duration::from_secs(3599),
                scopes: Vec::new(),
            },
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        )
    }

    /// The contract every store keeps for connections. Run against each
    /// adapter.
    fn connection_contract(store: &dyn ConnectionSecrets) {
        let owner = ProfileId::new();
        let other = ProfileId::new();
        let account = NetworkAccountId::new();

        assert_eq!(
            store.app_credentials(owner, Network::YouTube).unwrap(),
            None
        );
        store
            .set_app_credentials(
                owner,
                Network::YouTube,
                &credentials(concat!("GOCSPX", "-secret-0001")),
            )
            .unwrap();
        assert_eq!(
            store.app_credentials(owner, Network::YouTube).unwrap(),
            Some(credentials(concat!("GOCSPX", "-secret-0001")))
        );
        assert_eq!(
            store.app_credentials(other, Network::YouTube).unwrap(),
            None
        );
        store
            .set_app_credentials(
                owner,
                Network::YouTube,
                &credentials(concat!("GOCSPX", "-secret-0002")),
            )
            .unwrap();
        assert_eq!(
            store.app_credentials(owner, Network::YouTube).unwrap(),
            Some(credentials(concat!("GOCSPX", "-secret-0002")))
        );

        assert_eq!(store.tokens(owner, account).unwrap(), None);
        let first = tokens("ya29.access-0001", Some("1//refresh-0001"));
        store.set_tokens(owner, account, &first).unwrap();
        assert_eq!(store.tokens(owner, account).unwrap(), Some(first));
        assert_eq!(store.tokens(other, account).unwrap(), None);
        assert_eq!(store.tokens(owner, NetworkAccountId::new()).unwrap(), None);

        // The largest set that fits is kept whole; one byte more is refused
        // and the earlier tokens stay.
        let room = TokenSet::MAX_STORED_BYTES - "bardo-tokens-1\n1800003599\n\n".len();
        let largest = tokens(&"a".repeat(room), None);
        store.set_tokens(owner, account, &largest).unwrap();
        assert_eq!(store.tokens(owner, account).unwrap(), Some(largest.clone()));
        assert!(
            store
                .set_tokens(owner, account, &tokens(&"a".repeat(room + 1), None))
                .is_err()
        );
        assert_eq!(store.tokens(owner, account).unwrap(), Some(largest));

        store.delete_tokens(owner, account).unwrap();
        store.delete_tokens(owner, account).unwrap();
        assert_eq!(store.tokens(owner, account).unwrap(), None);
        store
            .delete_app_credentials(owner, Network::YouTube)
            .unwrap();
        store
            .delete_app_credentials(owner, Network::YouTube)
            .unwrap();
        assert_eq!(
            store.app_credentials(owner, Network::YouTube).unwrap(),
            None
        );

        let plan = Provider::HiggsfieldPlan;
        assert_eq!(store.plan_session(owner, plan).unwrap(), None);
        let session = PlanSession::new(
            "client-0001",
            tokens("plan-access-0001", Some("plan-refresh-0001")),
        )
        .unwrap();
        store.set_plan_session(owner, plan, &session).unwrap();
        assert_eq!(
            store.plan_session(owner, plan).unwrap(),
            Some(session.clone())
        );
        assert_eq!(store.plan_session(other, plan).unwrap(), None);
        // A sign-in longer than one credential is kept over several, and
        // replaced as a whole.
        let long =
            PlanSession::new("client-0001", tokens(&"a".repeat(6_000), Some("r-1"))).unwrap();
        store.set_plan_session(owner, plan, &long).unwrap();
        assert_eq!(store.plan_session(owner, plan).unwrap(), Some(long));
        let longer =
            PlanSession::new("client-0001", tokens(&"b".repeat(9_000), Some("r-2"))).unwrap();
        store.set_plan_session(owner, plan, &longer).unwrap();
        assert_eq!(store.plan_session(owner, plan).unwrap(), Some(longer));
        let too_large = PlanSession::new(
            "client-0001",
            tokens(&"a".repeat(PlanSession::MAX_STORED_BYTES), None),
        )
        .unwrap();
        assert!(store.set_plan_session(owner, plan, &too_large).is_err());
        store.set_plan_session(owner, plan, &session).unwrap();
        assert_eq!(store.plan_session(owner, plan).unwrap(), Some(session));
        store.delete_plan_session(owner, plan).unwrap();
        store.delete_plan_session(owner, plan).unwrap();
        assert_eq!(store.plan_session(owner, plan).unwrap(), None);

        // The host id is the computer's, kept across sign-outs.
        let chatgpt = Provider::ChatGptPlan;
        let earlier = store.plan_host_id(chatgpt).unwrap();
        store.set_plan_host_id(chatgpt, "bardo-host-0001").unwrap();
        assert_eq!(
            store.plan_host_id(chatgpt).unwrap().as_deref(),
            Some("bardo-host-0001")
        );
        if let Some(earlier) = earlier {
            store.set_plan_host_id(chatgpt, &earlier).unwrap();
        }
    }

    #[test]
    fn a_long_secret_leaves_no_parts_behind() {
        let store = MemorySecretStore::default();
        let owner = ProfileId::new();
        let plan = Provider::ChatGptPlan;
        let long = |fill: &str| {
            PlanSession::new("client-0001", tokens(&fill.repeat(6_000), Some("r"))).unwrap()
        };
        store.set_plan_session(owner, plan, &long("a")).unwrap();
        store.set_plan_session(owner, plan, &long("b")).unwrap();
        // The head and the three parts of the second, nothing of the first.
        assert_eq!(store.blobs().len(), 4);
        store.delete_plan_session(owner, plan).unwrap();
        assert!(store.blobs().is_empty());
    }

    #[test]
    fn memory_store_keeps_the_connection_contract() {
        connection_contract(&MemorySecretStore::default());
    }

    #[test]
    fn connection_credentials_are_named_per_profile() {
        let owner = ProfileId::new();
        let account = NetworkAccountId::new();
        assert_eq!(
            app_credentials_target(owner, Network::YouTube),
            format!("Bardo/{owner}/app/youtube")
        );
        assert_eq!(
            tokens_target(owner, account),
            format!("Bardo/{owner}/tokens/{account}")
        );
        assert_eq!(
            plan_target(owner, Provider::HiggsfieldPlan),
            format!("Bardo/{owner}/plan/higgsfield-plan")
        );
    }

    #[test]
    fn credential_names_are_per_profile_and_provider() {
        let owner = ProfileId::new();
        assert_eq!(
            credential_target(owner, Provider::YouTubeData),
            format!("Bardo/{owner}/youtube-data")
        );
        let project = ProjectId::new();
        assert_eq!(
            project_credential_target(owner, project, Provider::Claude),
            format!("Bardo/{owner}/project/{project}/claude")
        );
    }

    // Credential Manager can show the earlier state to a read right after a
    // change, or lose the change (#200). A fake credential plays both.

    #[derive(Default)]
    struct Settling {
        stored: Option<&'static str>,
        /// Changes dropped as if never made.
        lose: u32,
        /// Reads after a change that still show the earlier state.
        lag: u32,
        lagging: u32,
        applies: u32,
        reads: u32,
        pauses: u32,
    }

    impl Settling {
        fn apply(&mut self, value: Option<&'static str>) -> Result<(), &'static str> {
            self.applies += 1;
            if self.lose > 0 {
                self.lose -= 1;
            } else {
                self.stored = value;
            }
            self.lagging = self.lag;
            Ok(())
        }

        fn shows(&mut self, value: Option<&'static str>) -> Result<bool, &'static str> {
            self.reads += 1;
            if self.lagging > 0 {
                self.lagging -= 1;
                return Ok(false);
            }
            Ok(self.stored == value)
        }

        fn change(&mut self, value: Option<&'static str>) -> Result<bool, &'static str> {
            let this = std::cell::RefCell::new(self);
            kept(
                || this.borrow_mut().apply(value),
                || this.borrow_mut().shows(value),
                || this.borrow_mut().pauses += 1,
            )
        }
    }

    #[test]
    fn a_change_read_back_at_once_is_made_once() {
        let mut credential = Settling::default();
        assert_eq!(credential.change(Some("one")), Ok(true));
        assert_eq!(credential.stored, Some("one"));
        assert_eq!((credential.applies, credential.reads), (1, 1));
        assert_eq!(credential.change(None), Ok(true));
        assert_eq!(credential.stored, None);
    }

    #[test]
    fn a_change_that_shows_late_is_waited_for_not_made_again() {
        let mut credential = Settling {
            lag: 3,
            ..Settling::default()
        };
        assert_eq!(credential.change(Some("one")), Ok(true));
        assert_eq!(credential.applies, 1);
        assert_eq!((credential.reads, credential.pauses), (4, 3));
    }

    #[test]
    fn a_lost_change_is_made_again() {
        let mut credential = Settling {
            stored: Some("one"),
            lose: 1,
            ..Settling::default()
        };
        // A delete that did not take.
        assert_eq!(credential.change(None), Ok(true));
        assert_eq!(credential.stored, None);
        assert_eq!(credential.applies, 2);
        assert_eq!(credential.reads, SETTLE_READS + 1);
        // The change is made again at once after the last read.
        assert_eq!(credential.pauses, SETTLE_READS - 1);
    }

    #[test]
    fn a_change_that_never_shows_is_not_kept() {
        let mut credential = Settling {
            lose: u32::MAX,
            ..Settling::default()
        };
        assert_eq!(credential.change(Some("one")), Ok(false));
        assert_eq!(credential.applies, CHANGE_ATTEMPTS);
        assert_eq!(credential.stored, None);
        assert_eq!(
            not_kept("write").to_string(),
            "secret store failed: could not write the credential: \
             Credential Manager did not keep the change"
        );
    }

    #[test]
    fn a_failing_change_or_read_is_not_tried_again() {
        let mut applies = 0;
        assert_eq!(
            kept(
                || {
                    applies += 1;
                    Err("access denied")
                },
                || Ok(true),
                || {},
            ),
            Err("access denied")
        );
        assert_eq!(applies, 1);
        let mut reads = 0;
        assert_eq!(
            kept(
                || Ok(()),
                || {
                    reads += 1;
                    Err::<bool, _>("read failed")
                },
                || {},
            ),
            Err("read failed")
        );
        assert_eq!(reads, 1);
    }

    /// Writes real credentials for a throwaway profile and removes them.
    #[cfg(windows)]
    #[test]
    fn credential_manager_keeps_the_contract() {
        contract(&CredentialManager::new().unwrap());
    }

    /// Writes real credentials for a throwaway profile and removes them.
    #[cfg(windows)]
    #[test]
    fn credential_manager_keeps_the_connection_contract() {
        connection_contract(&CredentialManager::new().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn credential_manager_round_trips_a_compound_key() {
        let store = CredentialManager::new().unwrap();
        let owner = ProfileId::new();
        let higgsfield = key(Provider::Higgsfield, "key-id-0001:secret-0001");
        store.set(owner, Provider::Higgsfield, &higgsfield).unwrap();
        let read = store.get(owner, Provider::Higgsfield);
        store.delete(owner, Provider::Higgsfield).unwrap();
        assert_eq!(read.unwrap(), Some(higgsfield));
    }
}
