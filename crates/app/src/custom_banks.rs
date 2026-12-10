//! Custom media banks described by a file (#443, docs/spec/dossier.md
//! *Bank description format (version 1)*, ADR-0056 point 2).
//!
//! *Add a bank from a file* reads a YAML or JSON description, validates
//! it and keeps it switched off and untested; its *Test search* must find
//! results before it can be switched on, and a new version of it (the same
//! name) is tested again. Its key, when its description asks for one, is
//! kept like a built-in bank's. The [`BankBook`] gives every job and screen
//! the bank behind a code: a built-in one, or the adapter its description
//! makes, kept while the description stays the same so its pace holds
//! across searches.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use bardo_domain::{
    BankCode, BankDescription, CustomBank, CustomBankId, CustomBankRepository,
    DESCRIPTION_MAX_BYTES, DescriptionError, DescriptionSyntax, MediaBank, ProfileId,
    RepositoryError,
};

use crate::{BankSettingError, Bardo, Text};

/// Makes the adapter of a custom bank from its description.
pub type CustomBankMaker =
    Arc<dyn Fn(CustomBankId, BankDescription) -> Arc<dyn MediaBank> + Send + Sync>;

/// Every media bank a profile may search: the built-in ones, and its
/// custom ones as their descriptions say.
#[derive(Clone)]
pub(crate) struct BankBook {
    owner: ProfileId,
    built_in: Vec<Arc<dyn MediaBank>>,
    custom: Arc<dyn CustomBankRepository>,
    make: CustomBankMaker,
    state: Arc<Mutex<BookState>>,
}

#[derive(Default)]
struct BookState {
    /// The custom banks as last read, for names on screen; `None` once
    /// they changed.
    listed: Option<Vec<CustomBank>>,
    /// Each custom bank's adapter and the description it was made from.
    made: HashMap<CustomBankId, (BankDescription, Arc<dyn MediaBank>)>,
}

impl BankBook {
    pub(crate) fn new(
        owner: ProfileId,
        built_in: Vec<Arc<dyn MediaBank>>,
        custom: Arc<dyn CustomBankRepository>,
        make: CustomBankMaker,
    ) -> Self {
        Self {
            owner,
            built_in,
            custom,
            make,
            state: Arc::default(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, BookState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The built-in banks.
    pub(crate) fn built_in(&self) -> &[Arc<dyn MediaBank>] {
        &self.built_in
    }

    /// The profile's custom banks, read now (a job's view: another process
    /// may have added one).
    pub(crate) fn read(&self) -> Result<Vec<CustomBank>, RepositoryError> {
        let banks = self.custom.custom_banks(self.owner)?;
        self.state().listed = Some(banks.clone());
        Ok(banks)
    }

    /// The custom banks as last read, for what a screen shows.
    pub(crate) fn listed(&self) -> Vec<CustomBank> {
        if let Some(listed) = self.state().listed.clone() {
            return listed;
        }
        self.read().unwrap_or_default()
    }

    /// Forgets the custom banks as read: they changed.
    pub(crate) fn changed(&self) {
        self.state().listed = None;
    }

    /// Custom bank `id` as stored now.
    pub(crate) fn custom_bank(&self, id: CustomBankId) -> Option<CustomBank> {
        self.read().ok()?.into_iter().find(|bank| bank.id == id)
    }

    /// The description of `bank`, for a custom bank.
    pub(crate) fn description(&self, bank: BankCode) -> Option<BankDescription> {
        Some(self.custom_bank(bank.custom()?)?.description)
    }

    /// The adapter behind `bank`, if this profile has it.
    pub(crate) fn bank(&self, bank: BankCode) -> Option<Arc<dyn MediaBank>> {
        let Some(id) = bank.custom() else {
            return self
                .built_in
                .iter()
                .find(|held| held.code() == bank)
                .cloned();
        };
        Some(self.described(id)?.0)
    }

    /// Custom bank `id` and the adapter made from the description it
    /// holds, read once so the two always agree.
    pub(crate) fn described(&self, id: CustomBankId) -> Option<(Arc<dyn MediaBank>, CustomBank)> {
        let bank = self.custom_bank(id)?;
        let mut state = self.state();
        if let Some((made_from, adapter)) = state.made.get(&id)
            && *made_from == bank.description
        {
            return Some((Arc::clone(adapter), bank));
        }
        let adapter = (self.make)(id, bank.description.clone());
        state
            .made
            .insert(id, (bank.description.clone(), Arc::clone(&adapter)));
        Some((adapter, bank))
    }

    /// Whether `bank` is searched with a key.
    pub(crate) fn needs_key(&self, bank: BankCode) -> bool {
        match bank {
            BankCode::Custom(_) => self
                .description(bank)
                .is_some_and(|description| description.needs_key()),
            _ => bank.key() == bardo_domain::KeyNeed::Required,
        }
    }

    /// `bank`'s name: a built-in one's own, or its description's.
    pub(crate) fn name(&self, bank: BankCode) -> String {
        match bank.custom() {
            Some(id) => self
                .listed()
                .into_iter()
                .find(|held| held.id == id)
                .map_or_else(|| bank.name().to_owned(), |held| held.description.name),
            None => bank.name().to_owned(),
        }
    }

    /// `bank`'s home page.
    pub(crate) fn home(&self, bank: BankCode) -> Option<String> {
        match bank.custom() {
            Some(id) => self
                .listed()
                .into_iter()
                .find(|held| held.id == id)
                .map(|held| held.description.home),
            None => Some(bank.home().to_owned()),
        }
    }
}

/// A custom bank as Settings › Media banks shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomBankSetting {
    pub id: CustomBankId,
    pub description: BankDescription,
    /// Its *Test search* found results since this description was added.
    pub tested: bool,
    pub on: bool,
    pub key_saved: bool,
}

impl CustomBankSetting {
    pub fn code(&self) -> BankCode {
        BankCode::Custom(self.id)
    }
}

/// What adding a description did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomBankAdded {
    /// A new bank, switched off until its test search finds results.
    New(CustomBankId),
    /// A new description of a bank of the same name, switched off and to
    /// be tested again; its key is kept.
    Replaced(CustomBankId),
}

impl CustomBankAdded {
    pub fn id(self) -> CustomBankId {
        match self {
            CustomBankAdded::New(id) | CustomBankAdded::Replaced(id) => id,
        }
    }
}

/// Why a description was not added.
#[derive(Debug, thiserror::Error)]
pub enum CustomBankError {
    #[error("the file could not be read: {0}")]
    File(String),
    #[error(transparent)]
    Description(#[from] DescriptionError),
    #[error(transparent)]
    Setting(#[from] BankSettingError),
}

impl From<RepositoryError> for CustomBankError {
    fn from(error: RepositoryError) -> Self {
        CustomBankError::Setting(BankSettingError::Repository(error))
    }
}

impl Bardo {
    /// What a custom bank's description read a licence as (#443), as the
    /// publish and upload reviews show it.
    pub fn licence_claim(&self, claim: &crate::LicenceClaim) -> String {
        self.text_with(
            Text::CreditsClaim,
            &[
                ("title", &claim.title),
                ("bank", &claim.description),
                ("version", &claim.version),
                ("value", &claim.value),
                ("licence", &self.licence_label(claim.licence)),
            ],
        )
    }

    /// A licence's exact name: `CC BY 4.0`, or the interface language's
    /// name of one that has no short name.
    pub fn licence_label(&self, licence: bardo_domain::LicenceCode) -> String {
        licence
            .short_name()
            .unwrap_or_else(|| self.text(Text::LicenceName(licence)).into_owned())
    }

    /// The profile's custom banks, by name, each with its switch and key.
    pub fn custom_banks(&self) -> Result<Vec<CustomBankSetting>, RepositoryError> {
        let switches = self.media_pool.bank_switches(self.profile.id)?;
        Ok(self
            .banks
            .read()?
            .into_iter()
            .map(|bank| {
                let code = bank.code();
                let key_saved = bank.description.needs_key()
                    && self
                        .bank_keys
                        .bank_key(self.profile.id, code)
                        .is_ok_and(|key| key.is_some());
                let switched = switches.iter().any(|(held, on)| *held == code && *on);
                let on = switched && bank.tested && (!bank.description.needs_key() || key_saved);
                CustomBankSetting {
                    id: bank.id,
                    description: bank.description,
                    tested: bank.tested,
                    on,
                    key_saved,
                }
            })
            .collect())
    }

    /// `bank`'s name, a custom bank's from its description.
    pub fn bank_name(&self, bank: BankCode) -> String {
        self.banks.name(bank)
    }

    /// `bank`'s home page, a custom bank's from its description.
    pub fn bank_home(&self, bank: BankCode) -> Option<String> {
        self.banks.home(bank)
    }

    /// Adds the description in the file at `path` (`.yaml`, `.yml` or
    /// `.json`, at most 64 KB), switched off until its test search finds
    /// results.
    pub fn add_custom_bank_file(&self, path: &Path) -> Result<CustomBankAdded, CustomBankError> {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let syntax = DescriptionSyntax::of_file(&name).ok_or(DescriptionError::Extension)?;
        let file =
            std::fs::File::open(path).map_err(|error| CustomBankError::File(error.to_string()))?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, DESCRIPTION_MAX_BYTES as u64 + 1),
            &mut bytes,
        )
        .map_err(|error| CustomBankError::File(error.to_string()))?;
        let description = BankDescription::read(&bytes, syntax)?;
        self.add_custom_bank(description, None)
    }

    /// Adds `description`, or replaces the profile's bank of id `id` or,
    /// with no such bank, of the same name (in any case). Either way it is
    /// switched off and to be tested. A replacement keeps the bank's key
    /// only while the key goes to the same search host the same way: a
    /// description that would send it elsewhere drops it.
    pub(crate) fn add_custom_bank(
        &self,
        description: BankDescription,
        id: Option<CustomBankId>,
    ) -> Result<CustomBankAdded, CustomBankError> {
        let held = self.banks.read()?;
        let same = id
            .and_then(|id| held.iter().find(|bank| bank.id == id))
            .or_else(|| {
                held.iter().find(|bank| {
                    bank.description
                        .name
                        .eq_ignore_ascii_case(&description.name)
                })
            });
        let added = match same {
            Some(bank) => CustomBankAdded::Replaced(bank.id),
            None => CustomBankAdded::New(id.unwrap_or_default()),
        };
        // A renamed bank whose new name another bank has.
        if held.iter().any(|bank| {
            bank.id != added.id()
                && bank
                    .description
                    .name
                    .eq_ignore_ascii_case(&description.name)
        }) {
            return Err(CustomBankError::Setting(BankSettingError::NameTaken));
        }
        let code = BankCode::Custom(added.id());
        // Off first: a replacement that fails to save is never left on.
        self.media_pool
            .set_bank_switch(self.profile.id, code, false)?;
        if let Some(old) = same
            && (old.description.search_host() != description.search_host()
                || old.description.search.key != description.search.key)
        {
            self.bank_keys
                .delete_bank_key(self.profile.id, code)
                .map_err(|error| CustomBankError::Setting(error.into()))?;
        }
        self.custom_bank_repository()
            .save_custom_bank(&CustomBank {
                id: added.id(),
                owner: self.profile.id,
                description,
                tested: false,
                added_at: SystemTime::now(),
            })?;
        self.banks.changed();
        Ok(added)
    }

    /// Removes custom bank `id`, its switch and its key.
    pub fn remove_custom_bank(&self, id: CustomBankId) -> Result<(), BankSettingError> {
        self.custom_bank_repository()
            .remove_custom_bank(self.profile.id, id)?;
        self.bank_keys
            .delete_bank_key(self.profile.id, BankCode::Custom(id))?;
        self.banks.changed();
        Ok(())
    }

    /// Notes that custom bank `id`'s *Test search* found results with
    /// `description`: from now on it can be switched on. A test of a
    /// description since replaced notes nothing. Whether it was noted.
    pub fn custom_bank_tested(
        &self,
        id: CustomBankId,
        description: &BankDescription,
    ) -> Result<bool, RepositoryError> {
        let marked = self.custom_bank_repository().mark_custom_bank_tested(
            self.profile.id,
            id,
            description,
        )?;
        self.banks.changed();
        Ok(marked)
    }

    pub(crate) fn custom_bank_repository(&self) -> &Arc<dyn CustomBankRepository> {
        &self.banks.custom
    }
}

/// The text a description's refusal shows, with what it names.
pub fn description_problem(bardo: &Bardo, error: &CustomBankError) -> String {
    let (text, values): (Text, Vec<(&str, String)>) = match error {
        CustomBankError::File(_) => (Text::CustomBankFileUnread, Vec::new()),
        CustomBankError::Setting(error) => (error.message(), Vec::new()),
        CustomBankError::Description(error) => match error {
            DescriptionError::TooLarge => (Text::DescriptionTooLarge, Vec::new()),
            DescriptionError::NotText => (Text::DescriptionNotText, Vec::new()),
            DescriptionError::Extension => (Text::DescriptionExtension, Vec::new()),
            DescriptionError::Syntax { line } => match line {
                Some(line) => (Text::DescriptionSyntaxAt, vec![("line", line.to_string())]),
                None => (Text::DescriptionSyntax, Vec::new()),
            },
            DescriptionError::Feature(_) => (Text::DescriptionFeature, Vec::new()),
            DescriptionError::Duplicate { at } => {
                (Text::DescriptionDuplicate, vec![("at", at.clone())])
            }
            DescriptionError::Unknown { at } => {
                (Text::DescriptionUnknown, vec![("at", at.clone())])
            }
            DescriptionError::Missing { at } => {
                (Text::DescriptionMissing, vec![("at", at.clone())])
            }
            DescriptionError::Wrong { at } => (Text::DescriptionWrong, vec![("at", at.clone())]),
            DescriptionError::Format { found } => {
                (Text::DescriptionFormat, vec![("found", found.clone())])
            }
            DescriptionError::NotHttps { at } => {
                (Text::DescriptionNotHttps, vec![("at", at.clone())])
            }
            DescriptionError::Placeholder { found } => {
                (Text::DescriptionPlaceholder, vec![("found", found.clone())])
            }
            DescriptionError::NoQuery => (Text::DescriptionNoQuery, Vec::new()),
            DescriptionError::Kind => (Text::DescriptionKind, Vec::new()),
            DescriptionError::HostNotListed { host } => {
                (Text::DescriptionHostNotListed, vec![("host", host.clone())])
            }
            DescriptionError::HostRefused {
                host,
                why: bardo_domain::HostRefusal::Malformed,
            } => (Text::DescriptionHostMalformed, vec![("host", host.clone())]),
            DescriptionError::HostRefused { host, .. } => {
                (Text::DescriptionHostRefused, vec![("host", host.clone())])
            }
            DescriptionError::KeyHeader { name } => {
                (Text::DescriptionKeyHeader, vec![("name", name.clone())])
            }
            DescriptionError::LiteralKey { parameter } => (
                Text::DescriptionLiteralKey,
                vec![("name", parameter.clone())],
            ),
            DescriptionError::LicenceUnknown { value, code } => (
                Text::DescriptionLicenceUnknown,
                vec![("value", value.clone()), ("code", code.clone())],
            ),
            DescriptionError::LicenceRefused { value, code } => (
                Text::DescriptionLicenceRefused,
                vec![("value", value.clone()), ("code", code.clone())],
            ),
            DescriptionError::BuiltInName { name } => {
                (Text::DescriptionBuiltInName, vec![("name", name.clone())])
            }
        },
    };
    let values: Vec<(&str, &str)> = values
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    bardo.text_with(text, &values)
}

#[cfg(test)]
pub(crate) mod testing {
    //! Custom banks for tests: each made as a fake bank the test can reach.

    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use bardo_domain::{BankCode, CustomBankId};

    use super::CustomBankMaker;
    use crate::media_pool::testing::FakeBank;

    /// The fake banks made so far, by id.
    pub(crate) type Made = Arc<Mutex<HashMap<CustomBankId, Arc<FakeBank>>>>;

    /// A maker whose banks are fakes kept in `made`: one per id, the same
    /// one however often it is made.
    pub(crate) fn fakes(made: &Made) -> CustomBankMaker {
        let made = Arc::clone(made);
        Arc::new(move |id, _| {
            let mut made = made.lock().unwrap();
            Arc::clone(
                made.entry(id)
                    .or_insert_with(|| Arc::new(FakeBank::new(BankCode::Custom(id)))),
            ) as _
        })
    }

    /// A maker for a test that has no custom bank.
    pub(crate) fn none() -> CustomBankMaker {
        fakes(&Made::default())
    }
}

#[cfg(test)]
mod tests;
