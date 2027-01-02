//! Moving settings between copies of Bardo (issue #162, ADR-0014): the
//! user ticks what goes into a password-protected settings file
//! (`settings_file`), and ticks again what to bring in when opening one.
//!
//! What can travel: provider API keys, network app credentials, the
//! preferences, budgets and changed prices, personas, and channels with
//! their network accounts. A network account's sign-in can travel too,
//! unticked by default: networks that rotate refresh tokens (X) sign the
//! other copy out once one of them refreshes.
//!
//! Bringing settings in adds what is new and replaces, by name, what is
//! already here: a persona or channel of the same name keeps its place
//! (its projects, the channels that use it) and takes the file's details.
//! Nothing else here changes.
//!
//! The contents are JSON. Every part is optional and read on its own: a
//! newer Bardo's file may carry parts or values this one does not know,
//! which are listed as not readable instead of failing the whole file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bardo_domain::{
    Accent, Alternative, ApiKey, AppCredentials, AudienceSegment, BankCode, BankKey, BatchOptions,
    Budget, CaptionHighlight, CarriedSheet, ChannelDraft, ChatPlacement, Claim, ClaimId, ClaimKind,
    ClaimRecord, ClaimSource, ClaimState, ClipFit, ClipModelRef, ConnectedIdentity,
    ConnectionStatus, DecisionEngineId, Density, ExcerptLimit, ExcerptLimits, GuideRendererId,
    InterfaceSize, Meter, MetricsSyncOnStart, Money, MotionDefault, Network, NetworkAccount,
    NetworkAccountDraft, NetworkConnection, Objection, Persona, Product, ProductBrief,
    ProductDraft, ProductKind, ProductOwnership, ProductSheet, ProductionMode, Provider, Rate,
    Resolution, RestrictedCategory, RunAheadChoices, ScenesView, Score, SheetSource, SheetText,
    SidebarMode, StartScreen, StretchLimit, StyleChoice, ThumbnailLook, TokenSet, Transition,
    UiLanguage, UiStyle, UiThemePreference, VideoFormat, VoiceFlag, WordList, listed_words,
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::settings_file::{
    self, OpenedSettings, SettingsFileError, SettingsFileInfo, SettingsPassword,
};
use crate::{Bardo, KeyState, Text, persona_package};

/// One thing a settings file can carry. Personas, channels and sign-ins
/// are numbered in the list they come from: this copy's on export, the
/// file's on import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsItem {
    Key(Provider),
    /// A media bank's key (#440).
    BankKey(BankCode),
    AppCredentials(Network),
    Preferences,
    /// Budgets and changed prices.
    Costs,
    Persona(usize),
    /// A product's brief; its images and logo stay in backups.
    Product(usize),
    Channel(usize),
    /// The network account's sign-in, in the channel numbered alike. It
    /// travels only with its channel.
    SignIn {
        channel: usize,
        network: Network,
    },
}

/// The parts of a settings file, in the order the screens list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsGroup {
    Keys,
    AppCredentials,
    Preferences,
    Personas,
    Products,
    Channels,
    SignIns,
}

impl SettingsGroup {
    pub const ALL: [SettingsGroup; 7] = [
        SettingsGroup::Keys,
        SettingsGroup::AppCredentials,
        SettingsGroup::Preferences,
        SettingsGroup::Personas,
        SettingsGroup::Products,
        SettingsGroup::Channels,
        SettingsGroup::SignIns,
    ];
}

impl SettingsItem {
    pub fn group(self) -> SettingsGroup {
        match self {
            SettingsItem::Key(_) | SettingsItem::BankKey(_) => SettingsGroup::Keys,
            SettingsItem::AppCredentials(_) => SettingsGroup::AppCredentials,
            SettingsItem::Preferences | SettingsItem::Costs => SettingsGroup::Preferences,
            SettingsItem::Persona(_) => SettingsGroup::Personas,
            SettingsItem::Product(_) => SettingsGroup::Products,
            SettingsItem::Channel(_) => SettingsGroup::Channels,
            SettingsItem::SignIn { .. } => SettingsGroup::SignIns,
        }
    }

    /// Ticked unless the user says otherwise: everything but sign-ins.
    fn ticked_by_default(self) -> bool {
        !matches!(self, SettingsItem::SignIn { .. })
    }

    /// The item it travels with, if any.
    pub fn needs(self) -> Option<SettingsItem> {
        match self {
            SettingsItem::SignIn { channel, .. } => Some(SettingsItem::Channel(channel)),
            _ => None,
        }
    }
}

/// What bringing an item in does here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemEffect {
    Adds,
    /// The same key, persona, channel or sign-in is here: the file's
    /// replaces it.
    Replaces,
}

/// Why an item cannot be brought in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemProblem {
    /// Written by a newer Bardo, with values this one does not know, or
    /// edited by hand.
    NotReadable,
    /// The channel uses a video model this copy does not offer.
    ModelNotOffered,
}

/// One line of the export or import list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsChoice {
    pub item: SettingsItem,
    /// What the line names: a provider, a network, a persona, a channel
    /// (and its network, for a sign-in).
    pub label: String,
    /// Ticked when the list opens.
    pub ticked: bool,
    /// Import only.
    pub effect: Option<ItemEffect>,
    pub problem: Option<ItemProblem>,
}

/// Why an export or import did not happen.
#[derive(Debug, thiserror::Error)]
pub enum SettingsTransferError {
    #[error(transparent)]
    File(#[from] SettingsFileError),
    #[error(transparent)]
    Password(#[from] settings_file::PasswordError),
    #[error("nothing is ticked")]
    NothingChosen,
    #[error("could not read the file: {0}")]
    Read(std::io::Error),
    #[error("could not write the file: {0}")]
    Write(std::io::Error),
}

impl SettingsTransferError {
    pub fn message(&self) -> Text {
        match self {
            SettingsTransferError::File(SettingsFileError::NotASettingsFile) => {
                Text::SettingsFileNotOne
            }
            SettingsTransferError::File(SettingsFileError::NewerVersion(_)) => {
                Text::SettingsFileNewer
            }
            SettingsTransferError::File(SettingsFileError::WrongPasswordOrDamaged) => {
                Text::SettingsFileWrongPassword
            }
            SettingsTransferError::File(SettingsFileError::NoRandomness)
            | SettingsTransferError::Write(_) => Text::SettingsFileNotSaved,
            SettingsTransferError::Password(settings_file::PasswordError::TooShort) => {
                Text::SettingsFilePasswordShort
            }
            SettingsTransferError::Password(settings_file::PasswordError::DoNotMatch) => {
                Text::SettingsFilePasswordsDiffer
            }
            SettingsTransferError::NothingChosen => Text::SettingsFileNothingTicked,
            SettingsTransferError::Read(_) => Text::SettingsFileUnreadable,
        }
    }
}

/// The settings picked for a file, ready to seal and write off the UI
/// thread: deriving the key takes about half a second.
pub struct SettingsExport {
    contents: Zeroizing<Vec<u8>>,
    password: SettingsPassword,
    to: PathBuf,
}

impl SettingsExport {
    pub fn run(self) -> Result<PathBuf, SettingsTransferError> {
        let bytes = settings_file::seal(&self.contents, &self.password, bardo_domain::now())?;
        write_file(&self.to, &bytes).map_err(SettingsTransferError::Write)?;
        tracing::info!("exported a settings file");
        Ok(self.to)
    }
}

/// A settings file to open, off the UI thread.
pub struct SettingsOpen {
    from: PathBuf,
    password: SettingsPassword,
}

impl SettingsOpen {
    pub fn run(self) -> Result<OpenedFile, SettingsTransferError> {
        let bytes = read_file(&self.from)?;
        open_bytes(&bytes, &self.password, self.from)
    }
}

/// What a settings file says before its password: refuses what is not one.
pub fn inspect_settings_file(path: &Path) -> Result<SettingsFileInfo, SettingsTransferError> {
    Ok(settings_file::inspect(&read_file(path)?)?)
}

/// An opened settings file, held until the user picks what to bring in.
pub struct OpenedFile {
    pub path: PathBuf,
    pub info: SettingsFileInfo,
    contents: Contents,
}

impl std::fmt::Debug for OpenedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenedFile")
            .field("path", &self.path)
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

/// What bringing settings in did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportOutcome {
    pub brought: Vec<SettingsChoice>,
    /// What could not be brought in, with why.
    pub failed: Vec<(SettingsChoice, Text)>,
}

/// Bringing settings in from a file, offered over the screens on the first
/// start of a new copy, or for the file chosen in the installer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsOffer {
    /// The file the installer was given: Bardo asks its password next.
    pub file: Option<PathBuf>,
}

/// The file name the save dialog offers, e.g.
/// `bardo-settings-20261017-153000.bardo-settings` (UTC).
pub fn settings_file_name(now: SystemTime) -> String {
    let at = jiff::Timestamp::try_from(now)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .strftime("%Y%m%d-%H%M%S");
    format!("bardo-settings-{at}.{}", settings_file::EXTENSION)
}

fn read_file(path: &Path) -> Result<Vec<u8>, SettingsTransferError> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(SettingsTransferError::Read)?
        // One byte past the limit tells "too large" from "at the limit".
        .take(settings_file::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(SettingsTransferError::Read)?;
    Ok(bytes)
}

/// Writes beside the target first, so a failed write never leaves half a
/// file where the user chose.
fn write_file(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = to
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let part = to.with_file_name(format!("{name}.part"));
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, to).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

fn open_bytes(
    bytes: &[u8],
    password: &SettingsPassword,
    path: PathBuf,
) -> Result<OpenedFile, SettingsTransferError> {
    let OpenedSettings { info, contents } = settings_file::open(bytes, password)?;
    // Sealed by Bardo, so it is its JSON; anything else is damage.
    let contents: Contents =
        serde_json::from_slice(&contents).map_err(|_| SettingsFileError::WrongPasswordOrDamaged)?;
    Ok(OpenedFile {
        path,
        info,
        contents,
    })
}

// The contents, as the file keeps them. Every part may be missing, and
// unknown fields are skipped, so files from other versions read.

#[derive(Serialize, Deserialize, Default)]
struct Contents {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys: Vec<KeyEntry>,
    /// The media banks' keys (#440).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bank_keys: Vec<BankKeyEntry>,
    /// The descriptions of the custom banks whose keys are in the file
    /// (#443), so a key ticked without the preferences finds its bank.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keyed_banks: Vec<CustomBankEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    app_credentials: Vec<AppEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preferences: Option<PreferencesEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    costs: Option<CostsEntry>,
    /// Each a persona package (`persona_package`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    personas: Vec<serde_json::Value>,
    /// The briefs only: pictures stay in backups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    products: Vec<ProductEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    channels: Vec<ChannelEntry>,
    /// Parts a newer Bardo wrote.
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct KeyEntry {
    provider: String,
    key: String,
}

impl Drop for KeyEntry {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
struct BankKeyEntry {
    bank: String,
    key: String,
}

impl Drop for BankKeyEntry {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
struct AppEntry {
    network: String,
    client_id: String,
    client_secret: String,
}

impl Drop for AppEntry {
    fn drop(&mut self) {
        self.client_id.zeroize();
        self.client_secret.zeroize();
    }
}

#[derive(Serialize, Deserialize)]
struct HighlightSetEntry {
    name: String,
    options: serde_json::Value,
}

#[derive(Serialize, Deserialize, Default)]
struct PreferencesEntry {
    /// The options for highlights saved under a name (#711): each name with
    /// them as they are stored.
    #[serde(default)]
    highlight_sets: Vec<HighlightSetEntry>,
    /// The lists of words the user changed (#713), each by its code.
    #[serde(default)]
    word_lists: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    theme: Option<String>,
    /// The interface style. A file written before styles carries a
    /// `layout` instead, which is not read: it never changes the style.
    #[serde(default)]
    style: Option<String>,
    /// How a video's scenes are shown.
    #[serde(default)]
    scenes_view: Option<String>,
    /// The Appearance choices (#404), each by its stored code.
    #[serde(default)]
    accent: Option<String>,
    #[serde(default)]
    density: Option<String>,
    /// The interface size (#408), by its stored code.
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    sidebar: Option<String>,
    #[serde(default)]
    start_screen: Option<String>,
    #[serde(default)]
    metrics_sync: Option<String>,
    #[serde(default)]
    cut_suggestion_floor: Option<u8>,
    #[serde(default)]
    screen_tours: Option<bool>,
    #[serde(default)]
    auto_backup: Option<bool>,
    #[serde(default)]
    update_check: Option<bool>,
    #[serde(default)]
    video_summary: Option<bool>,
    #[serde(default)]
    decision_engine: Option<String>,
    #[serde(default)]
    chat_placement: Option<String>,
    /// The analysis limit, in minutes (#384).
    #[serde(default)]
    analysis_limit: Option<u32>,
    #[serde(default)]
    help_model: Option<String>,
    /// The default research depth of a dossier (#436).
    #[serde(default)]
    research_depth: Option<String>,
    /// *Allow ShareAlike licences* (#439). Missing from older files: the
    /// current setting stays.
    #[serde(default)]
    allow_share_alike: Option<bool>,
    /// The reuse share above which Bardo shows its notice, in percent
    /// (#444). Missing from older files: the current setting stays.
    #[serde(default)]
    reuse_threshold: Option<i64>,
    /// The variety notice's threshold, in percent, and how many videos it
    /// looks back on (#476). Missing from older files: the current
    /// settings stay.
    #[serde(default)]
    variety_threshold: Option<i64>,
    #[serde(default)]
    variety_look_back: Option<i64>,
    /// The pacing check's limits, in seconds (#475). Missing from older
    /// files: the current settings stay.
    #[serde(default)]
    still_limit_short: Option<i64>,
    #[serde(default)]
    still_limit_long: Option<i64>,
    /// What excerpts for commentary are compared with (#479). Missing from
    /// older files: the current limits stay.
    #[serde(default)]
    excerpt_limits: Option<ExcerptLimitsEntry>,
    /// The motion guide renderers (#624): each on or off and the default.
    /// Missing from older files: the current settings stay.
    #[serde(default)]
    guide_renderers: Option<GuideRenderersEntry>,
    /// Which indexes a dossier's research looks up for leads (#672), by
    /// code. Missing from older files: the current switches stay.
    #[serde(default)]
    index_leads: Option<BTreeMap<String, bool>>,
    /// Which media banks are switched on (#440), by code. Missing from
    /// older files: the current switches stay.
    #[serde(default)]
    bank_switches: Option<BTreeMap<String, bool>>,
    /// Which model reads a dossier's candidates in the media review
    /// (#441). Missing from older files: the current setting stays; a
    /// value this copy does not know reads as the quick model.
    #[serde(default)]
    media_review_model: Option<String>,
    /// Which model reads the scenes' pictures in their AI check (#791).
    /// Missing from older files, or not known here: the current setting
    /// stays.
    #[serde(default)]
    picture_review_model: Option<String>,
    /// Who writes text, with which main model, and who researches on the
    /// web (#570), by code. Missing from older files: the current choice
    /// stays. Brought after the keys; a provider whose key is not here
    /// keeps the current choice.
    #[serde(default)]
    text_provider: Option<String>,
    #[serde(default)]
    text_model: Option<String>,
    #[serde(default)]
    research_provider: Option<String>,
    /// Who transcribes (#574). Missing from older files: the current
    /// choice stays; Google without the Gemini key here keeps it too.
    #[serde(default)]
    transcription_provider: Option<String>,
    /// The model ElevenLabs' voices read narration with (#732). Missing
    /// from older files: the current choice stays.
    #[serde(default)]
    narration_model: Option<String>,
    /// Who analyses reference videos' files (#588). Missing from older
    /// files: the current choice stays; OpenAI without its key here keeps
    /// it too.
    #[serde(default)]
    video_analysis_provider: Option<String>,
    /// The default picture model (#573). Missing from older files, or
    /// none chosen: the current choice stays. A model this copy does not
    /// offer, or whose provider's key is not here, keeps it too.
    #[serde(default)]
    picture_model: Option<ClipEntry>,
    /// Whether each video can have its own models (#607). Missing from
    /// older files: the current choice stays.
    #[serde(default)]
    models_per_video: Option<bool>,
    /// Who does the AI checks (#787), as the profile keeps it. Missing
    /// from older files: the current choice stays. A model this copy does
    /// not offer, or whose provider's key is not here, keeps it too.
    #[serde(default)]
    checker: Option<String>,
    /// Who writes the pages of custom scenes (#741), empty for each video's
    /// text model. Missing from older files: the current choice stays, as
    /// it does for a model this copy does not offer or has no key for.
    #[serde(default)]
    scene_writing: Option<String>,
    /// The custom media banks' descriptions (#443), as Bardo writes them.
    /// They come in switched off and untested. Missing from older files:
    /// the current ones stay.
    #[serde(default)]
    custom_banks: Option<Vec<CustomBankEntry>>,
}

/// A custom bank in the settings file: its id, so a key ticked with it
/// finds it, and its description in YAML.
#[derive(Serialize, Deserialize)]
struct CustomBankEntry {
    id: String,
    description: String,
}

impl CustomBankEntry {
    fn read(&self) -> Option<(bardo_domain::CustomBankId, bardo_domain::BankDescription)> {
        let id = match format!("{}{}", bardo_domain::CUSTOM_BANK_PREFIX, self.id).parse() {
            Ok(BankCode::Custom(id)) => id,
            _ => return None,
        };
        let description = bardo_domain::BankDescription::read(
            self.description.as_bytes(),
            bardo_domain::DescriptionSyntax::Yaml,
        )
        .ok()?;
        Some((id, description))
    }
}

#[derive(Serialize, Deserialize, Default)]
struct CostsEntry {
    #[serde(default)]
    budgets: Vec<BudgetEntry>,
    #[serde(default)]
    rates: Vec<RateEntry>,
}

#[derive(Serialize, Deserialize)]
struct BudgetEntry {
    provider: String,
    monthly_micros: u64,
}

#[derive(Serialize, Deserialize)]
struct RateEntry {
    provider: String,
    model: String,
    meter: String,
    price_micros: u64,
}

#[derive(Serialize, Deserialize)]
struct ProductEntry {
    name: String,
    /// Missing or unknown: the entry is listed as one this copy cannot
    /// read, and the rest of the file still comes in.
    #[serde(default)]
    kind: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    audience: String,
    #[serde(default)]
    facts: Vec<String>,
    #[serde(default)]
    offer: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    call_to_action: String,
    #[serde(default)]
    ownership: String,
    #[serde(default)]
    must_say: String,
    #[serde(default)]
    never_say: String,
    #[serde(default)]
    archived: bool,
    /// The product's sheet (#314), read apart from the brief: one this
    /// copy cannot read is listed and left out, and the brief still comes
    /// in. Missing in files made before #314 and for a product without a
    /// sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sheet: Option<serde_json::Value>,
}

/// A product's sheet as the file keeps it (#314). Times are milliseconds
/// since the Unix epoch, as the database keeps them.
#[derive(Serialize, Deserialize)]
struct SheetEntry {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    category: String,
    /// A restricted category's code; missing for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    restricted: Option<String>,
    #[serde(default)]
    restricted_chosen: bool,
    #[serde(default)]
    looks: String,
    #[serde(default)]
    segments: Vec<SegmentEntry>,
    #[serde(default)]
    objections: Vec<ObjectionEntry>,
    #[serde(default)]
    alternatives: Vec<AlternativeEntry>,
    #[serde(default)]
    claims: Vec<ClaimEntry>,
    #[serde(default)]
    pages: Vec<PageEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    researched_at_ms: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct SegmentEntry {
    name: String,
    #[serde(default)]
    wants: String,
    #[serde(default)]
    holds_back: String,
}

#[derive(Serialize, Deserialize)]
struct ObjectionEntry {
    objection: String,
    #[serde(default)]
    answer: String,
}

#[derive(Serialize, Deserialize)]
struct AlternativeEntry {
    name: String,
    #[serde(default)]
    differs: String,
}

#[derive(Serialize, Deserialize)]
struct ClaimEntry {
    text: String,
    kind: String,
    source: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    title: String,
    state: String,
    #[serde(default)]
    flagged: bool,
    /// The user's own word on whether it is sensitive, when they gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sensitive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confirmed_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edited_at_ms: Option<u64>,
    #[serde(default)]
    created_at_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct PageEntry {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    read_at_ms: u64,
}

/// The most claims a file's sheet may hold, rejected ones included, and
/// the most pages: past them the sheet is not read.
const MAX_CARRIED_CLAIMS: usize = 4 * ProductSheet::MAX_CLAIMS;
const MAX_CARRIED_PAGES: usize = 4 * ProductSheet::MAX_SOURCES;

fn millis(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

/// The last millisecond of the year 9999: no time a sheet holds is later.
const LAST_MILLIS: u64 = 253_402_300_799_999;

/// The time `millis` after the epoch, or `None` past the year 9999 or
/// what this system's clock can hold: a damaged or edited file never
/// panics, on any system alike.
fn at_millis(millis: u64) -> Option<SystemTime> {
    if millis > LAST_MILLIS {
        return None;
    }
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(millis))
}

/// An optional time as the file keeps it: `Some(None)` for none, `None`
/// for one this system's clock cannot hold.
fn optional_at(millis: Option<u64>) -> Option<Option<SystemTime>> {
    match millis {
        None => Some(None),
        Some(millis) => at_millis(millis).map(Some),
    }
}

impl SheetEntry {
    fn of(sheet: &ProductSheet) -> Self {
        let text = sheet.text();
        Self {
            summary: text.summary.clone(),
            category: text.category.clone(),
            restricted: text.restricted.map(|category| category.code().to_owned()),
            restricted_chosen: sheet.restricted_chosen(),
            looks: text.looks.clone(),
            segments: text
                .segments
                .iter()
                .map(|segment| SegmentEntry {
                    name: segment.name.clone(),
                    wants: segment.wants.clone(),
                    holds_back: segment.holds_back.clone(),
                })
                .collect(),
            objections: text
                .objections
                .iter()
                .map(|objection| ObjectionEntry {
                    objection: objection.objection.clone(),
                    answer: objection.answer.clone(),
                })
                .collect(),
            alternatives: text
                .alternatives
                .iter()
                .map(|alternative| AlternativeEntry {
                    name: alternative.name.clone(),
                    differs: alternative.differs.clone(),
                })
                .collect(),
            claims: sheet
                .claims()
                .iter()
                .map(|claim| {
                    let record = claim.record();
                    ClaimEntry {
                        text: record.text,
                        kind: record.kind.code().to_owned(),
                        source: record.source.code().to_owned(),
                        url: record.source.url().unwrap_or_default().to_owned(),
                        title: record.source.title().to_owned(),
                        state: record.state.code().to_owned(),
                        flagged: record.flagged,
                        sensitive: record.sensitive_choice,
                        confirmed_at_ms: record.confirmed_at.map(millis),
                        edited_at_ms: record.edited_at.map(millis),
                        created_at_ms: millis(record.created_at),
                    }
                })
                .collect(),
            pages: sheet
                .sources()
                .iter()
                .map(|page| PageEntry {
                    url: page.url.clone(),
                    title: page.title.clone(),
                    read_at_ms: millis(page.read_at),
                })
                .collect(),
            researched_at_ms: sheet.researched_at.map(millis),
        }
    }

    /// The sheet as this copy takes it in, or `None` when any part of it
    /// is one this copy cannot read: a code it does not know, a claim
    /// that cannot be one, text past the sheet's limits.
    fn read(value: &serde_json::Value) -> Option<CarriedSheet> {
        let entry: SheetEntry = serde_json::from_value(value.clone()).ok()?;
        // Rejected claims take no place on a sheet, so only this bounds
        // what a file can write.
        if entry.claims.len() > MAX_CARRIED_CLAIMS || entry.pages.len() > MAX_CARRIED_PAGES {
            return None;
        }
        let restricted = match entry.restricted.as_deref() {
            None => None,
            Some(code) => Some(RestrictedCategory::from_code(code)?),
        };
        let text = SheetText {
            summary: entry.summary,
            category: entry.category,
            restricted,
            segments: entry
                .segments
                .into_iter()
                .map(|segment| AudienceSegment {
                    name: segment.name,
                    wants: segment.wants,
                    holds_back: segment.holds_back,
                })
                .collect(),
            objections: entry
                .objections
                .into_iter()
                .map(|objection| Objection {
                    objection: objection.objection,
                    answer: objection.answer,
                })
                .collect(),
            alternatives: entry
                .alternatives
                .into_iter()
                .map(|alternative| Alternative {
                    name: alternative.name,
                    differs: alternative.differs,
                })
                .collect(),
            looks: entry.looks,
        }
        .validate()
        .ok()?;
        let claims = entry
            .claims
            .into_iter()
            .map(|claim| {
                Claim::carried(ClaimRecord {
                    id: ClaimId::new(),
                    text: claim.text,
                    kind: ClaimKind::from_code(&claim.kind)?,
                    source: ClaimSource::from_parts(&claim.source, &claim.url, &claim.title)?,
                    state: ClaimState::from_code(&claim.state)?,
                    flagged: claim.flagged,
                    sensitive_choice: claim.sensitive,
                    confirmed_at: optional_at(claim.confirmed_at_ms)?,
                    edited_at: optional_at(claim.edited_at_ms)?,
                    created_at: at_millis(claim.created_at_ms)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let sources = entry
            .pages
            .into_iter()
            .map(|page| {
                Some(SheetSource {
                    url: page.url,
                    title: page.title,
                    read_at: at_millis(page.read_at_ms)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let researched_at = optional_at(entry.researched_at_ms)?;
        Some(CarriedSheet {
            text,
            restricted_chosen: entry.restricted_chosen,
            claims,
            sources,
            researched_at,
        })
    }
}

impl ProductEntry {
    fn of(product: &Product, sheet: Option<&ProductSheet>) -> Self {
        let brief = &product.brief;
        Self {
            name: brief.name().to_owned(),
            kind: brief.kind().code().to_owned(),
            description: brief.description().to_owned(),
            audience: brief.audience().to_owned(),
            facts: brief.facts().to_vec(),
            offer: brief.offer().to_owned(),
            link: brief.link().to_owned(),
            call_to_action: brief.call_to_action().to_owned(),
            ownership: brief.ownership().code().to_owned(),
            must_say: brief.must_say().to_owned(),
            never_say: brief.never_say().to_owned(),
            archived: product.archived,
            sheet: sheet
                .map(SheetEntry::of)
                .and_then(|entry| serde_json::to_value(entry).ok()),
        }
    }

    /// Whether the file carries a sheet this copy cannot read.
    fn sheet_unreadable(&self) -> bool {
        self.sheet
            .as_ref()
            .is_some_and(|value| SheetEntry::read(value).is_none())
    }

    /// The brief, if this version reads it.
    fn brief(&self) -> Option<ProductBrief> {
        let draft = ProductDraft {
            name: self.name.clone(),
            kind: ProductKind::from_code(&self.kind)?,
            description: self.description.clone(),
            audience: self.audience.clone(),
            // A fact never holds a line break, so one per line reads back.
            facts: self.facts.join("\n"),
            offer: self.offer.clone(),
            link: self.link.clone(),
            call_to_action: self.call_to_action.clone(),
            ownership: ProductOwnership::from_code(&self.ownership)?,
            must_say: self.must_say.clone(),
            never_say: self.never_say.clone(),
        };
        ProductBrief::validate(draft).ok()
    }
}

#[derive(Serialize, Deserialize)]
struct ChannelEntry {
    name: String,
    /// The project it belongs to, by name. Missing from files made before
    /// projects: a project of the channel's own name.
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    niche: String,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    aesthetic_notes: String,
    language: String,
    country: String,
    /// By name: the persona of that name here, if there is one.
    #[serde(default)]
    default_persona: Option<String>,
    /// The default narrator's package when it is the project's own
    /// (`persona_package`, without its look); missing for a global one.
    #[serde(default)]
    narrator: Option<serde_json::Value>,
    #[serde(default)]
    clip_model: Option<ClipEntry>,
    /// The channel's own picture model (#573). Missing from older files:
    /// the default picture model.
    #[serde(default)]
    picture_model: Option<ClipEntry>,
    /// Who writes the channel's videos (#607), by a text provider's code.
    /// Missing from older files: Settings' text model.
    #[serde(default)]
    text_model: Option<ClipEntry>,
    /// Who checks what is written for the channel (#787), as the channel
    /// keeps it. Missing, or a model this copy does not offer: Settings'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checker: Option<String>,
    /// The AI reviews that run by themselves on the channel's videos
    /// (#790), by their codes. Missing: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    reviews: String,
    /// Missing from files made before performed takes: the default one.
    #[serde(default)]
    take_model: Option<ClipEntry>,
    #[serde(default)]
    caption_style: Option<String>,
    /// Missing from files made before transitions: the default one.
    #[serde(default)]
    transition: Option<TransitionEntry>,
    /// Missing from files made before formats: long, as those channels
    /// made.
    #[serde(default)]
    format: Option<String>,
    /// Missing from files made before motion on stills: none, as those
    /// channels had.
    #[serde(default)]
    motion: Option<MotionEntry>,
    /// Missing from files made before production modes: every scene
    /// animated with the channel's clip model, as those channels made.
    #[serde(default)]
    production: Option<String>,
    /// Missing from files made before visual styles: the look comes from
    /// the aesthetic notes, as those channels' did. A style this version
    /// does not know is read the same way.
    #[serde(default)]
    style: Option<String>,
    /// Missing from files made before stretched clips: the default, as a
    /// channel from before them got. A fit this version does not know is
    /// read the same way.
    #[serde(default)]
    clip_fit: Option<String>,
    /// How far a stretched clip goes, in percent. Missing from files made
    /// before stretched clips: the default. One out of range is brought
    /// into it.
    #[serde(default)]
    clip_stretch_percent: Option<u32>,
    /// Whether scene clips start as drafts (#604). Missing from files made
    /// before drafts: off, as before them.
    #[serde(default)]
    clip_drafts: Option<bool>,
    /// Missing from files made before the word highlight: off, as those
    /// channels' captions were.
    #[serde(default)]
    caption_highlight: Option<String>,
    /// Missing from files made before thumbnails: the default look.
    #[serde(default)]
    thumbnail_look: Option<String>,
    /// The channel's own research depth (#436). Missing, or one this
    /// version does not know: the profile's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    research_depth: Option<String>,
    /// The channel's default finish (#445). Missing from files made
    /// before finishes, or one this version does not know: *None*, as
    /// those channels' cuts were.
    #[serde(default)]
    finish: Option<String>,
    /// How the channel's composed scenes look (#472), as the channel keeps
    /// it (JSON). Missing from files made before graphics, or graphics
    /// this version cannot read: a new channel takes its starting
    /// graphics and one already here keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    graphics: Option<String>,
    /// Whether the scene planner may propose composed scenes (#504).
    /// Missing from files made before the switch: off for a new channel,
    /// as those channels' plans had none; one already here keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    propose_composed: Option<bool>,
    /// Whether it may propose custom scenes (#741). Missing from files
    /// made before them: off for a new channel, as for every channel; one
    /// already here keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    propose_custom: Option<bool>,
    /// Whether it may propose relief maps (#735), likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    propose_maps: Option<bool>,
    #[serde(default)]
    accounts: Vec<AccountEntry>,
    /// The default learned style (#383), by name: the style of that name
    /// here, the channel's project's own or else a global one, if there
    /// is one. Missing from files made before the style in use, and for a
    /// channel without a default: the channel here keeps what it has.
    #[serde(default)]
    default_style: Option<StyleEntry>,
    /// The options its last highlights were made with (#711), as they are
    /// stored.
    #[serde(default)]
    highlight_options: Option<serde_json::Value>,
    /// What its last run ahead was asked for (#506), as it is stored. The
    /// tick on the risks is never in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_ahead: Option<serde_json::Value>,
}

/// A channel's default style: the style's name and the codes of the
/// sections switched on, joined by commas.
#[derive(Serialize, Deserialize)]
struct StyleEntry {
    name: String,
    #[serde(default)]
    sections: String,
}

/// The limits of excerpts for commentary in a settings file (#479); one
/// that is missing is no limit.
#[derive(Serialize, Deserialize)]
struct ExcerptLimitsEntry {
    length: Option<i64>,
    share: Option<i64>,
    commentary: Option<i64>,
}

impl ExcerptLimitsEntry {
    fn of(limits: &ExcerptLimits) -> Self {
        let value = |limit| limits.get(limit).map(i64::from);
        Self {
            length: value(ExcerptLimit::Length),
            share: value(ExcerptLimit::Share),
            commentary: value(ExcerptLimit::Commentary),
        }
    }

    fn get(&self, limit: ExcerptLimit) -> Option<i64> {
        match limit {
            ExcerptLimit::Length => self.length,
            ExcerptLimit::Share => self.share,
            ExcerptLimit::Commentary => self.commentary,
        }
    }
}

/// The motion guide renderers in a settings file (#624).
#[derive(Serialize, Deserialize)]
struct GuideRenderersEntry {
    rust: bool,
    cpp: bool,
    /// `rust`, `cpp` or `ask`.
    default: String,
}

#[derive(Serialize, Deserialize)]
struct ClipEntry {
    provider: String,
    model: String,
}

impl ClipEntry {
    /// The entry as a picture model (#573), when it reads as one.
    fn picture_model(&self) -> Option<bardo_domain::ImageModelRef> {
        bardo_domain::ImageModelRef::new(self.provider.parse().ok()?, &self.model).ok()
    }

    /// The entry as a text model (#607), when it reads as one: a provider
    /// this copy does not know is never read as another.
    fn text_model(&self) -> Option<bardo_domain::TextModelRef> {
        let provider = bardo_domain::TextProvider::ALL
            .into_iter()
            .find(|provider| provider.code() == self.provider)?;
        bardo_domain::TextModelRef::new(provider, &self.model).ok()
    }
}

#[derive(Serialize, Deserialize)]
struct TransitionEntry {
    kind: String,
    frames: u32,
}

#[derive(Serialize, Deserialize)]
struct MotionEntry {
    pattern: String,
    strength: String,
    /// Missing from files made before depth (#480): off, as those channels'
    /// stills moved.
    #[serde(default)]
    depth: bool,
}

#[derive(Serialize, Deserialize)]
struct AccountEntry {
    network: String,
    handle: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    description_footer: String,
    visibility: String,
    #[serde(default)]
    aspect: Option<String>,
    /// The short side, in pixels.
    #[serde(default)]
    resolution: Option<u32>,
    #[serde(default)]
    codec: Option<String>,
    /// As typed in the account's form; blank keeps the network's.
    #[serde(default)]
    bitrate: String,
    #[serde(default)]
    max_duration: String,
    #[serde(default)]
    loudness: String,
    /// Only when the user ticked the account's sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sign_in: Option<SignInEntry>,
}

#[derive(Serialize, Deserialize)]
struct SignInEntry {
    identity_id: String,
    identity_name: String,
    #[serde(default)]
    scopes: Vec<String>,
    status: String,
    connected_at: u64,
    #[serde(default)]
    refreshed_at: Option<u64>,
    /// As the secret store keeps them (`TokenSet::encode`).
    tokens: String,
}

impl Drop for SignInEntry {
    fn drop(&mut self) {
        self.tokens.zeroize();
    }
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The time `seconds` after the epoch; the epoch itself past what this
/// system's clock can hold, so a damaged file never panics.
fn at_seconds(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(seconds))
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

impl ChannelEntry {
    /// The channel's checker, when this copy offers it: a channel comes in
    /// without one it does not (#787).
    fn checker(&self) -> Option<bardo_domain::Checker> {
        self.checker
            .as_deref()?
            .parse()
            .ok()
            .and_then(|checker| crate::text_choice::offered_checker(&checker))
    }

    fn draft(&self, persona: Option<bardo_domain::PersonaId>) -> Option<ChannelDraft> {
        Some(ChannelDraft {
            name: self.name.clone(),
            niche: self.niche.clone(),
            themes: self.themes.clone(),
            aesthetic_notes: self.aesthetic_notes.clone(),
            language: self.language.parse().ok()?,
            country: self.country.parse().ok()?,
            default_persona: persona,
            clip_model: match &self.clip_model {
                Some(clip) => {
                    Some(ClipModelRef::new(clip.provider.parse().ok()?, &clip.model).ok()?)
                }
                None => None,
            },
            take_model: match &self.take_model {
                Some(take) => {
                    Some(ClipModelRef::new(take.provider.parse().ok()?, &take.model).ok()?)
                }
                None => None,
            },
            picture_model: match &self.picture_model {
                Some(picture) => Some(picture.picture_model()?),
                None => None,
            },
            text_model: match &self.text_model {
                Some(text) => Some(text.text_model()?),
                None => None,
            },
            checker: self.checker(),
            reviews: bardo_domain::ReviewSwitches::from_codes(&self.reviews),
            caption_style: match &self.caption_style {
                Some(style) => style.parse().ok()?,
                None => Default::default(),
            },
            caption_highlight: match &self.caption_highlight {
                Some(highlight) => highlight.parse().ok()?,
                None => CaptionHighlight::Off,
            },
            thumbnail_look: match &self.thumbnail_look {
                Some(look) => look.parse().ok()?,
                None => ThumbnailLook::default(),
            },
            transition: match &self.transition {
                Some(entry) => Transition::new(entry.kind.parse().ok()?, entry.frames),
                None => Transition::default(),
            },
            format: match &self.format {
                Some(format) => format.parse().ok()?,
                None => VideoFormat::Long,
            },
            motion: match &self.motion {
                Some(entry) => {
                    MotionDefault::new(entry.pattern.parse().ok()?, entry.strength.parse().ok()?)
                        .with_depth(entry.depth)
                }
                None => MotionDefault::still(),
            },
            production: match &self.production {
                Some(mode) => mode.parse().ok()?,
                None => ProductionMode::ChannelModel,
            },
            style: self
                .style
                .as_deref()
                .map_or_else(StyleChoice::default, StyleChoice::from_code),
            clip_fit: self
                .clip_fit
                .as_deref()
                .map_or_else(ClipFit::default, ClipFit::from_code),
            stretch_limit: self
                .clip_stretch_percent
                .map_or_else(StretchLimit::default, StretchLimit::new),
            clip_drafts: self.clip_drafts.unwrap_or(false),
            research_depth: self
                .research_depth
                .as_deref()
                .and_then(bardo_domain::ResearchDepth::from_code),
            finish: self
                .finish
                .as_deref()
                .and_then(bardo_domain::Finish::from_code)
                .unwrap_or_default(),
            graphics: self
                .graphics
                .as_deref()
                .and_then(bardo_domain::Graphics::from_json),
            propose_composed: self.propose_composed,
            propose_custom: self.propose_custom,
            propose_maps: self.propose_maps,
        })
    }

    fn account(&self, network: Network) -> Option<&AccountEntry> {
        self.accounts
            .iter()
            .find(|account| account.network.parse::<Network>().ok() == Some(network))
    }

    fn networks(&self) -> Vec<Network> {
        self.accounts
            .iter()
            .filter_map(|account| account.network.parse().ok())
            .collect()
    }
}

impl AccountEntry {
    fn of(account: &NetworkAccount) -> Self {
        let details = &account.details;
        let metadata = details.metadata();
        let overrides = details.overrides();
        AccountEntry {
            network: account.network.code().to_owned(),
            handle: details.handle().to_owned(),
            language: metadata
                .language()
                .map(|language| language.code().to_owned()),
            tags: metadata.tags().to_vec(),
            description_footer: metadata.description_footer().to_owned(),
            visibility: metadata.visibility().code().to_owned(),
            aspect: overrides.aspect.map(|aspect| aspect.code().to_owned()),
            resolution: overrides
                .resolution
                .map(|resolution| resolution.short_side()),
            codec: overrides.codec.map(|codec| codec.code().to_owned()),
            bitrate: overrides.bitrate.map(|v| v.to_string()).unwrap_or_default(),
            max_duration: overrides
                .max_duration
                .map(|v| v.to_string())
                .unwrap_or_default(),
            loudness: overrides
                .loudness
                .map(|v| v.to_string())
                .unwrap_or_default(),
            sign_in: None,
        }
    }

    fn draft(&self) -> Option<NetworkAccountDraft> {
        Some(NetworkAccountDraft {
            handle: self.handle.clone(),
            language: match &self.language {
                Some(code) => Some(code.parse().ok()?),
                None => None,
            },
            tags: self.tags.clone(),
            description_footer: self.description_footer.clone(),
            visibility: self.visibility.parse().ok()?,
            aspect: match &self.aspect {
                Some(code) => Some(code.parse().ok()?),
                None => None,
            },
            resolution: match self.resolution {
                Some(pixels) => Some(Resolution::from_short_side(pixels)?),
                None => None,
            },
            codec: match &self.codec {
                Some(code) => Some(code.parse().ok()?),
                None => None,
            },
            bitrate: self.bitrate.clone(),
            max_duration: self.max_duration.clone(),
            loudness: self.loudness.clone(),
        })
    }
}

impl SignInEntry {
    fn of(connection: &NetworkConnection, tokens: &TokenSet) -> Option<Self> {
        Some(SignInEntry {
            identity_id: connection.identity.id.clone(),
            identity_name: connection.identity.name.clone(),
            scopes: connection.scopes.clone(),
            status: connection.status.code().to_owned(),
            connected_at: seconds(connection.connected_at),
            refreshed_at: connection.refreshed_at.map(seconds),
            tokens: tokens.encode().ok()?.to_string(),
        })
    }

    fn read(&self, account: &NetworkAccount) -> Option<(NetworkConnection, TokenSet)> {
        let tokens = TokenSet::decode(&self.tokens)?;
        let connection = NetworkConnection {
            account: account.id,
            owner: account.owner,
            status: ConnectionStatus::from_code(&self.status)?,
            identity: ConnectedIdentity {
                id: self.identity_id.clone(),
                name: self.identity_name.clone(),
            },
            scopes: self.scopes.clone(),
            expires_at: tokens.expires_at(),
            connected_at: at_seconds(self.connected_at),
            refreshed_at: self.refreshed_at.map(at_seconds),
        };
        Some((connection, tokens))
    }
}

impl Bardo {
    /// Bringing settings in, while offered.
    pub fn settings_offer(&self) -> Option<&SettingsOffer> {
        self.settings_offer.as_ref()
    }

    /// Offers bringing in the settings file the installer was given.
    pub fn offer_settings_file(&mut self, file: PathBuf) {
        self.settings_offer = Some(SettingsOffer { file: Some(file) });
    }

    /// Ends the offer: the user took it up or put it off.
    pub fn take_settings_offer(&mut self) -> Option<SettingsOffer> {
        self.settings_offer.take()
    }

    /// What this copy can put in a settings file, ticked as the export
    /// list opens: everything saved but the sign-ins.
    pub fn settings_to_export(&self) -> Vec<SettingsChoice> {
        let mut choices = Vec::new();
        let mut push = |item: SettingsItem, label: String| {
            choices.push(SettingsChoice {
                item,
                label,
                ticked: item.ticked_by_default(),
                effect: None,
                problem: None,
            });
        };
        for status in self.provider_keys() {
            if matches!(status.state, KeyState::Saved { .. }) {
                push(
                    SettingsItem::Key(status.provider),
                    self.text(Text::ProviderName(status.provider)).into_owned(),
                );
            }
        }
        for setting in self.media_banks().unwrap_or_default() {
            if setting.key_saved {
                push(
                    SettingsItem::BankKey(setting.bank),
                    setting.bank.name().to_owned(),
                );
            }
        }
        for setting in self.custom_banks().unwrap_or_default() {
            if setting.key_saved {
                push(
                    SettingsItem::BankKey(setting.code()),
                    setting.description.name.clone(),
                );
            }
        }
        for status in self.app_credentials() {
            if matches!(status.state, KeyState::Saved { .. }) {
                push(
                    SettingsItem::AppCredentials(status.network),
                    self.text(Text::NetworkName(status.network)).into_owned(),
                );
            }
        }
        push(
            SettingsItem::Preferences,
            self.text(Text::SettingsFilePreferences).into_owned(),
        );
        push(
            SettingsItem::Costs,
            self.text(Text::SettingsFileCosts).into_owned(),
        );
        for (index, persona) in self.narrators(None).unwrap_or_default().iter().enumerate() {
            push(
                SettingsItem::Persona(index),
                persona.details.name().to_owned(),
            );
        }
        for (index, product) in self
            .library_products(None)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            push(
                SettingsItem::Product(index),
                product.brief.name().to_owned(),
            );
        }
        let channels = self.all_channels().unwrap_or_default();
        for (index, channel) in channels.iter().enumerate() {
            push(
                SettingsItem::Channel(index),
                channel.details.name().to_owned(),
            );
        }
        for (index, channel) in channels.iter().enumerate() {
            for account in self.network_accounts.list(channel.id).unwrap_or_default() {
                if self.saved_sign_in(&account).is_some() {
                    push(
                        SettingsItem::SignIn {
                            channel: index,
                            network: account.network,
                        },
                        self.sign_in_label(
                            channel.details.name(),
                            account.network,
                            account.details.handle(),
                        ),
                    );
                }
            }
        }
        choices
    }

    fn sign_in_label(&self, channel: &str, network: Network, handle: &str) -> String {
        self.text_with(
            Text::SettingsFileSignInLabel,
            &[
                ("handle", handle),
                ("network", &self.text(Text::NetworkName(network))),
                ("channel", channel),
            ],
        )
    }

    /// The ticked settings, ready to seal under `password` into `to`. A
    /// sign-in goes only with its channel.
    pub fn export_settings(
        &self,
        ticked: &[SettingsItem],
        password: SettingsPassword,
        to: PathBuf,
    ) -> Result<SettingsExport, SettingsTransferError> {
        if ticked.is_empty() {
            return Err(SettingsTransferError::NothingChosen);
        }
        let contents = self.contents(ticked);
        let json =
            Zeroizing::new(serde_json::to_vec(&contents).expect("settings contents serialize"));
        Ok(SettingsExport {
            contents: json,
            password,
            to,
        })
    }

    fn contents(&self, ticked: &[SettingsItem]) -> Contents {
        let has = |item: SettingsItem| ticked.contains(&item);
        let mut contents = Contents::default();
        for provider in Provider::with_keys() {
            if has(SettingsItem::Key(provider))
                && let Some(key) = self.saved_provider_key(provider)
            {
                contents.keys.push(KeyEntry {
                    provider: provider.code().to_owned(),
                    key: key.expose().to_owned(),
                });
            }
        }
        let custom = self.custom_banks().unwrap_or_default();
        for bank in BankCode::ALL
            .into_iter()
            .chain(custom.iter().map(|setting| setting.code()))
        {
            if has(SettingsItem::BankKey(bank))
                && let Ok(Some(key)) = self.bank_keys.bank_key(self.profile.id, bank)
            {
                contents.bank_keys.push(BankKeyEntry {
                    bank: bank.code().into_owned(),
                    key: key.expose().to_owned(),
                });
                if let Some(setting) = custom.iter().find(|setting| setting.code() == bank) {
                    contents.keyed_banks.push(CustomBankEntry {
                        id: setting.id.to_string(),
                        description: setting.description.to_yaml(),
                    });
                }
            }
        }
        for network in Network::sign_in_networks() {
            if has(SettingsItem::AppCredentials(network))
                && let Some(credentials) = self.saved_app_credentials(network)
            {
                contents.app_credentials.push(AppEntry {
                    network: network.code().to_owned(),
                    client_id: credentials.client_id().to_owned(),
                    client_secret: credentials.client_secret().to_owned(),
                });
            }
        }
        if has(SettingsItem::Preferences) {
            let profile = &self.profile;
            contents.preferences = Some(PreferencesEntry {
                language: Some(profile.ui_language.tag().to_owned()),
                theme: Some(profile.ui_theme.code()),
                style: Some(profile.ui_style.code().to_owned()),
                scenes_view: Some(profile.scenes_view.code().to_owned()),
                accent: Some(profile.ui_accent.code().to_owned()),
                density: Some(profile.ui_density.code().to_owned()),
                size: Some(profile.ui_size.code().to_owned()),
                sidebar: Some(profile.ui_sidebar.code().to_owned()),
                start_screen: Some(profile.start_screen.code().to_owned()),
                metrics_sync: Some(profile.metrics_sync.code().to_owned()),
                cut_suggestion_floor: Some(profile.cut_suggestion_floor.value()),
                highlight_sets: self
                    .option_sets()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|set| {
                        Some(HighlightSetEntry {
                            name: set.name.clone(),
                            options: serde_json::from_str(&set.batch.to_json()).ok()?,
                        })
                    })
                    .collect(),
                word_lists: WordList::all()
                    .filter(|list| self.word_list_is_changed(*list).unwrap_or_default())
                    .filter_map(|list| Some((list.code(), self.word_list(list).ok()?)))
                    .collect(),
                screen_tours: Some(profile.offer_screen_tours),
                auto_backup: Some(profile.auto_backup),
                update_check: Some(profile.update_check),
                video_summary: Some(profile.video_summary),
                decision_engine: Some(profile.decision_engine.code().to_owned()),
                chat_placement: Some(profile.chat_placement.code().to_owned()),
                analysis_limit: Some(profile.analysis_limit.minutes()),
                help_model: Some(profile.help_model.code().to_owned()),
                research_depth: Some(profile.research_depth.code().to_owned()),
                allow_share_alike: Some(profile.allow_share_alike),
                reuse_threshold: Some(profile.reuse_threshold.percent().into()),
                variety_threshold: Some(profile.variety_threshold.percent().into()),
                variety_look_back: i64::try_from(profile.variety_look_back.videos()).ok(),
                still_limit_short: Some(profile.still_limits.short.seconds().into()),
                still_limit_long: Some(profile.still_limits.long.seconds().into()),
                excerpt_limits: Some(ExcerptLimitsEntry::of(&profile.excerpt_limits)),
                guide_renderers: Some(GuideRenderersEntry {
                    rust: profile.guide_renderers.is_on(GuideRendererId::Rust),
                    cpp: profile.guide_renderers.is_on(GuideRendererId::Cpp),
                    default: profile.guide_renderers.default_renderer().code().to_owned(),
                }),
                index_leads: Some(
                    bardo_domain::IndexKind::ALL
                        .into_iter()
                        .map(|index| (index.code().to_owned(), profile.index_leads.is_on(index)))
                        .collect(),
                ),
                media_review_model: Some(profile.media_review_model.code().to_owned()),
                picture_review_model: Some(profile.picture_review_model.code().to_owned()),
                text_provider: Some(profile.text_provider.code().to_owned()),
                text_model: Some(profile.text_model.clone()),
                research_provider: Some(profile.research_provider.code().to_owned()),
                transcription_provider: Some(profile.transcription_provider.code().to_owned()),
                narration_model: Some(profile.narration_model.code().to_owned()),
                video_analysis_provider: Some(profile.video_analysis_provider.code().to_owned()),
                models_per_video: Some(profile.models_per_video),
                checker: Some(profile.checker.to_string()),
                scene_writing: Some(
                    (profile.scene_writing.as_ref()).map_or_else(String::new, ToString::to_string),
                ),
                picture_model: profile.picture_model.as_ref().map(|model| ClipEntry {
                    provider: model.provider().code().to_owned(),
                    model: model.model().to_owned(),
                }),
                bank_switches: self.media_banks().ok().map(|banks| {
                    banks
                        .into_iter()
                        .map(|setting| (setting.bank.code().into_owned(), setting.on))
                        .collect()
                }),
                custom_banks: self.custom_banks().ok().map(|banks| {
                    banks
                        .into_iter()
                        .map(|setting| CustomBankEntry {
                            id: setting.id.to_string(),
                            description: setting.description.to_yaml(),
                        })
                        .collect()
                }),
            });
        }
        if has(SettingsItem::Costs) {
            let costs = &self.cost_book.costs;
            let owner = self.profile.id;
            contents.costs = Some(CostsEntry {
                budgets: costs
                    .budgets(owner)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|budget| BudgetEntry {
                        provider: budget.provider.code().to_owned(),
                        monthly_micros: budget.monthly.micros(),
                    })
                    .collect(),
                rates: costs
                    .rate_changes(owner)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|rate| RateEntry {
                        provider: rate.provider.code().to_owned(),
                        model: rate.model,
                        meter: rate.meter.code().to_owned(),
                        price_micros: rate.price.micros(),
                    })
                    .collect(),
            });
        }
        let personas = self.narrators(None).unwrap_or_default();
        for (index, persona) in personas.iter().enumerate() {
            if has(SettingsItem::Persona(index)) {
                // Without its look: the settings file stays small, and a
                // look travels in the persona's own package.
                let package = persona_package::encode(&persona.details, None);
                if let Ok(value) = serde_json::from_str(&package) {
                    contents.personas.push(value);
                }
            }
        }
        for (index, product) in self
            .library_products(None)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if has(SettingsItem::Product(index)) {
                let sheet = self
                    .products
                    .sheet(product.id)
                    .inspect_err(|error| {
                        tracing::warn!(%error, "a product's sheet could not be read for the settings file");
                    })
                    .ok()
                    .flatten();
                contents
                    .products
                    .push(ProductEntry::of(product, sheet.as_ref()));
            }
        }
        let projects = self.projects().unwrap_or_default();
        let every_persona = self.all_personas().unwrap_or_default();
        for (index, channel) in self.all_channels().unwrap_or_default().iter().enumerate() {
            if !has(SettingsItem::Channel(index)) {
                continue;
            }
            let details = &channel.details;
            let narrator = details
                .default_persona()
                .and_then(|id| every_persona.iter().find(|persona| persona.id == id));
            let accounts = self
                .network_accounts
                .list(channel.id)
                .unwrap_or_default()
                .iter()
                .map(|account| {
                    let mut entry = AccountEntry::of(account);
                    if has(SettingsItem::SignIn {
                        channel: index,
                        network: account.network,
                    }) {
                        entry.sign_in = self
                            .saved_sign_in(account)
                            .and_then(|(connection, tokens)| SignInEntry::of(&connection, &tokens));
                    }
                    entry
                })
                .collect();
            contents.channels.push(ChannelEntry {
                name: details.name().to_owned(),
                project: projects
                    .iter()
                    .find(|project| project.id == channel.project)
                    .map(|project| project.name().to_owned()),
                niche: details.niche().to_owned(),
                themes: details.themes().to_vec(),
                aesthetic_notes: details.aesthetic_notes().to_owned(),
                language: details.language().code().to_owned(),
                country: details.country().code().to_owned(),
                default_persona: narrator.map(|persona| persona.details.name().to_owned()),
                // A narrator of the channel's project travels with it.
                narrator: narrator
                    .filter(|persona| !persona.is_global())
                    .and_then(|persona| {
                        serde_json::from_str(&persona_package::encode(&persona.details, None)).ok()
                    }),
                clip_model: details.clip_model().map(|model| ClipEntry {
                    provider: model.provider().code().to_owned(),
                    model: model.model().to_owned(),
                }),
                take_model: details.take_model().map(|model| ClipEntry {
                    provider: model.provider().code().to_owned(),
                    model: model.model().to_owned(),
                }),
                picture_model: details.picture_model().map(|model| ClipEntry {
                    provider: model.provider().code().to_owned(),
                    model: model.model().to_owned(),
                }),
                text_model: details.text_model().map(|model| ClipEntry {
                    provider: model.provider().code().to_owned(),
                    model: model.model().to_owned(),
                }),
                checker: details.checker().map(ToString::to_string),
                reviews: details.reviews().codes(),
                caption_style: Some(details.caption_style().code().to_owned()),
                caption_highlight: Some(details.caption_highlight().code().to_owned()),
                thumbnail_look: Some(details.thumbnail_look().code().to_owned()),
                transition: Some(TransitionEntry {
                    kind: details.transition().kind.code().to_owned(),
                    frames: details.transition().frames(),
                }),
                format: Some(details.format().code().to_owned()),
                motion: Some(MotionEntry {
                    pattern: details.motion().pattern.code().to_owned(),
                    strength: details.motion().strength.code().to_owned(),
                    depth: details.motion().depth,
                }),
                production: Some(details.production().code().to_owned()),
                style: Some(details.style().code().to_owned()),
                clip_fit: Some(details.clip_fit().code().to_owned()),
                clip_stretch_percent: Some(details.stretch_limit().percent().into()),
                clip_drafts: Some(details.clip_drafts()),
                research_depth: details
                    .research_depth()
                    .map(|depth| depth.code().to_owned()),
                finish: Some(details.finish().code().to_owned()),
                graphics: Some(details.graphics().to_json()),
                propose_composed: Some(details.propose_composed()),
                propose_custom: Some(details.propose_custom()),
                propose_maps: Some(details.propose_maps()),
                accounts,
                default_style: self.default_style_entry(channel.id),
                highlight_options: self
                    .highlight_makings
                    .last_options(self.profile.id, Some(channel.id))
                    .ok()
                    .flatten()
                    .and_then(|batch| serde_json::from_str(&batch.to_json()).ok()),
                run_ahead: self
                    .runs_ahead
                    .last_run_choices(self.profile.id, Some(channel.id))
                    .ok()
                    .flatten()
                    .and_then(|choices| serde_json::from_str(&choices.to_json()).ok()),
            });
        }
        contents
    }

    /// Opens a settings file with its password. Run it off the UI thread.
    pub fn open_settings_file(&self, from: PathBuf, password: SettingsPassword) -> SettingsOpen {
        SettingsOpen { from, password }
    }

    /// What an opened file can bring in, and what each item does here.
    pub fn settings_to_import(&self, file: &OpenedFile) -> Vec<SettingsChoice> {
        let contents = &file.contents;
        let mut choices = Vec::new();
        let mut push = |item: SettingsItem,
                        label: String,
                        effect: ItemEffect,
                        problem: Option<ItemProblem>| {
            choices.push(SettingsChoice {
                item,
                label,
                ticked: problem.is_none() && item.ticked_by_default(),
                effect: Some(effect),
                problem,
            });
        };
        let replaces = |here: bool| {
            if here {
                ItemEffect::Replaces
            } else {
                ItemEffect::Adds
            }
        };
        for entry in &contents.keys {
            match entry.provider.parse::<Provider>() {
                Ok(provider) if provider.has_key() => push(
                    SettingsItem::Key(provider),
                    self.text(Text::ProviderName(provider)).into_owned(),
                    replaces(self.provider_key(provider).state != KeyState::NotSet),
                    ApiKey::parse(provider, &entry.key)
                        .err()
                        .map(|_| ItemProblem::NotReadable),
                ),
                _ => {}
            }
        }
        for entry in &contents.bank_keys {
            let Ok(bank) = entry.bank.parse::<BankCode>() else {
                continue;
            };
            // A custom bank's key is offered with its description, here
            // or in the file.
            let named = match bank.custom() {
                Some(id) => self
                    .custom_bank_described(contents, id)
                    .filter(|description| description.needs_key())
                    .map(|description| description.name),
                None => {
                    (bank.key() == bardo_domain::KeyNeed::Required).then(|| bank.name().to_owned())
                }
            };
            if let Some(name) = named {
                let here = self
                    .bank_keys
                    .bank_key(self.profile.id, bank)
                    .is_ok_and(|key| key.is_some());
                push(
                    SettingsItem::BankKey(bank),
                    name,
                    replaces(here),
                    BankKey::parse(&entry.key)
                        .err()
                        .map(|_| ItemProblem::NotReadable),
                );
            }
        }
        for entry in &contents.app_credentials {
            match entry.network.parse::<Network>() {
                Ok(network) if network.signs_in() => {
                    let saved = self.app_credentials().iter().any(|status| {
                        status.network == network && status.state != KeyState::NotSet
                    });
                    push(
                        SettingsItem::AppCredentials(network),
                        self.text(Text::NetworkName(network)).into_owned(),
                        replaces(saved),
                        AppCredentials::parse(network, &entry.client_id, &entry.client_secret)
                            .err()
                            .map(|_| ItemProblem::NotReadable),
                    );
                }
                _ => {}
            }
        }
        if contents.preferences.is_some() {
            push(
                SettingsItem::Preferences,
                self.text(Text::SettingsFilePreferences).into_owned(),
                ItemEffect::Replaces,
                None,
            );
        }
        if contents.costs.is_some() {
            push(
                SettingsItem::Costs,
                self.text(Text::SettingsFileCosts).into_owned(),
                ItemEffect::Replaces,
                None,
            );
        }
        let personas = self.narrators(None).unwrap_or_default();
        for (index, value) in contents.personas.iter().enumerate() {
            let decoded =
                persona_package::decode(&value.to_string()).map(|package| package.details);
            let label = match &decoded {
                Ok(details) => details.name().to_owned(),
                Err(_) => value["persona"]["name"].as_str().unwrap_or("?").to_owned(),
            };
            let here = personas
                .iter()
                .any(|persona| persona.details.same_name(&label));
            push(
                SettingsItem::Persona(index),
                label,
                replaces(here),
                decoded.err().map(|_| ItemProblem::NotReadable),
            );
        }
        let products = self.library_products(None).unwrap_or_default();
        for (index, entry) in contents.products.iter().enumerate() {
            let here = products
                .iter()
                .any(|product| product.brief.same_name(&entry.name));
            push(
                SettingsItem::Product(index),
                entry.name.clone(),
                replaces(here),
                entry.brief().is_none().then_some(ItemProblem::NotReadable),
            );
        }
        let channels = self.all_channels().unwrap_or_default();
        for (index, entry) in contents.channels.iter().enumerate() {
            let here = channels
                .iter()
                .any(|channel| channel.details.same_name(&entry.name));
            let problem = match entry.draft(None) {
                None => Some(ItemProblem::NotReadable),
                Some(ChannelDraft {
                    text_model: Some(model),
                    ..
                }) if !self.offers_text_model(&self.text_model_now(&model)) => {
                    Some(ItemProblem::ModelNotOffered)
                }
                Some(draft) => match (draft.clip_model, draft.take_model, draft.picture_model) {
                    // A model retired since the file was made imports as
                    // the one that took its place.
                    (Some(model), _, _)
                        if !self.offers_clip_model(&self.clip_model_now(&model)) =>
                    {
                        Some(ItemProblem::ModelNotOffered)
                    }
                    (_, Some(model), _) if !self.offers_take_model(&model) => {
                        Some(ItemProblem::ModelNotOffered)
                    }
                    // A picture model retired since imports as the one in
                    // its place (#573).
                    (_, _, Some(model)) if self.picture_model_now(&model).is_none() => {
                        Some(ItemProblem::ModelNotOffered)
                    }
                    _ => entry
                        .accounts
                        .iter()
                        .any(|account| {
                            account.network.parse::<Network>().is_err() || account.draft().is_none()
                        })
                        .then_some(ItemProblem::NotReadable),
                },
            };
            push(
                SettingsItem::Channel(index),
                entry.name.clone(),
                replaces(here),
                problem,
            );
        }
        for (index, entry) in contents.channels.iter().enumerate() {
            let here = channels
                .iter()
                .find(|channel| channel.details.same_name(&entry.name));
            for account in &entry.accounts {
                let Some(sign_in) = &account.sign_in else {
                    continue;
                };
                let Ok(network) = account.network.parse::<Network>() else {
                    continue;
                };
                let connected = here.is_some_and(|channel| {
                    self.network_accounts
                        .list(channel.id)
                        .unwrap_or_default()
                        .iter()
                        .any(|existing| {
                            existing.network == network && self.saved_sign_in(existing).is_some()
                        })
                });
                let readable = TokenSet::decode(&sign_in.tokens).is_some()
                    && ConnectionStatus::from_code(&sign_in.status).is_some()
                    && network.signs_in();
                push(
                    SettingsItem::SignIn {
                        channel: index,
                        network,
                    },
                    self.sign_in_label(&entry.name, network, &account.handle),
                    replaces(connected),
                    (!readable).then_some(ItemProblem::NotReadable),
                );
            }
        }
        choices
    }

    /// The parts of the file this Bardo does not know, by their names in
    /// the file: a newer Bardo wrote them.
    pub fn settings_not_read(&self, file: &OpenedFile) -> Vec<String> {
        let mut parts: Vec<String> = file.contents.unknown.keys().cloned().collect();
        // A product's sheet this copy cannot read (#314): the brief comes
        // in without it.
        for entry in &file.contents.products {
            if entry.brief().is_some() && entry.sheet_unreadable() {
                parts.push(self.text_with(
                    Text::SettingsFileSheetNotRead,
                    &[("product", entry.name.as_str())],
                ));
            }
        }
        parts
    }

    /// Brings who does the AI work in (#570). A provider this copy cannot
    /// pick (no key here, or not offered) keeps the current choice, as a
    /// value this copy does not know does.
    fn bring_ai_choice(&mut self, entry: &PreferencesEntry) {
        if let Some(code) = entry.text_provider.as_deref() {
            let provider = bardo_domain::TextProvider::from_code(code);
            if provider.code() == code && self.set_text_provider(provider).is_ok() {
                // An empty model is the provider's default.
                let model = match entry.text_model.as_deref() {
                    Some("") => crate::text_choice::main_models(provider).first().copied(),
                    model => model,
                };
                if let Some(model) =
                    model.filter(|_| provider != bardo_domain::TextProvider::Claude)
                {
                    let _ = self.set_text_model(model);
                }
            }
        }
        if let Some(code) = entry.research_provider.as_deref() {
            let provider = bardo_domain::ResearchProvider::from_code(code);
            if provider.code() == code {
                let _ = self.set_research_provider(provider);
            }
        }
        if let Some(code) = entry.transcription_provider.as_deref() {
            let provider = bardo_domain::TranscriptionProvider::from_code(code);
            if provider.code() == code {
                let _ = self.set_transcription_provider(provider);
            }
        }
        if let Some(code) = entry.narration_model.as_deref() {
            let model = bardo_domain::NarrationModel::from_code(code);
            if model.code() == code {
                let _ = self.set_narration_model(model);
            }
        }
        if let Some(code) = entry.video_analysis_provider.as_deref() {
            let provider = bardo_domain::VideoAnalysisProvider::from_code(code);
            if provider.code() == code {
                let _ = self.set_video_analysis_provider(provider);
            }
        }
        if let Some(model) = entry
            .picture_model
            .as_ref()
            .and_then(ClipEntry::picture_model)
            && let Some(now) = self.picture_model_now(&model)
        {
            let _ = self.set_picture_model(&now);
        }
        if let Some(on) = entry.models_per_video {
            let _ = self.set_models_per_video(on);
        }
        if let Some(checker) = entry
            .checker
            .as_deref()
            .and_then(|checker| checker.parse().ok())
            .and_then(|checker| crate::text_choice::offered_checker(&checker))
        {
            let _ = self.set_checker(checker);
        }
        match entry.scene_writing.as_deref() {
            Some("") => {
                let _ = self.set_scene_writing(None);
            }
            Some(model) => {
                if let Some(model) =
                    (model.parse().ok()).and_then(|m| crate::text_choice::offered(&m))
                {
                    let _ = self.set_scene_writing(Some(model));
                }
            }
            None => {}
        }
    }

    /// Brings the ticked items in. Each goes on its own: one that fails
    /// is listed and the others still come in.
    pub fn import_settings(&mut self, file: &OpenedFile, ticked: &[SettingsItem]) -> ImportOutcome {
        let choices = self.settings_to_import(file);
        let chosen = |item: SettingsItem| {
            ticked.contains(&item) && item.needs().is_none_or(|needed| ticked.contains(&needed))
        };
        let mut outcome = ImportOutcome::default();
        let mut record = |choice: &SettingsChoice, result: Result<(), Text>| match result {
            Ok(()) => outcome.brought.push(choice.clone()),
            Err(text) => outcome.failed.push((choice.clone(), text)),
        };
        let contents = &file.contents;
        // Preferences first: the language decides how the rest is named.
        for choice in &choices {
            if !chosen(choice.item) || choice.problem.is_some() {
                continue;
            }
            let result = match choice.item {
                SettingsItem::Preferences => contents
                    .preferences
                    .as_ref()
                    .map_or(Ok(()), |entry| self.bring_preferences(entry)),
                SettingsItem::Costs => contents
                    .costs
                    .as_ref()
                    .map_or(Ok(()), |entry| self.bring_costs(entry)),
                SettingsItem::Key(provider) => self.bring_key(contents, provider),
                SettingsItem::BankKey(bank) => self.bring_bank_key(contents, bank),
                SettingsItem::AppCredentials(network) => {
                    self.bring_app_credentials(contents, network)
                }
                SettingsItem::Persona(index) => self.bring_persona(&contents.personas[index]),
                SettingsItem::Product(index) => self.bring_product(&contents.products[index]),
                _ => continue,
            };
            record(choice, result);
        }
        // Who does the work after the keys it needs (#570).
        if chosen(SettingsItem::Preferences)
            && let Some(entry) = contents.preferences.as_ref()
        {
            self.bring_ai_choice(entry);
        }
        // Channels after personas, which their default persona names. A
        // project made for one of them takes the file's other channels of it,
        // also when its name here is another (an archived one holds it).
        let mut made_projects = BTreeMap::new();
        for choice in &choices {
            let SettingsItem::Channel(index) = choice.item else {
                continue;
            };
            if !chosen(choice.item) || choice.problem.is_some() {
                continue;
            }
            let entry = &contents.channels[index];
            let signed_in: Vec<Network> = choices
                .iter()
                .filter_map(|other| match other.item {
                    SettingsItem::SignIn { channel, network }
                        if channel == index && other.problem.is_none() && chosen(other.item) =>
                    {
                        Some(network)
                    }
                    _ => None,
                })
                .collect();
            match self.bring_channel(entry, &signed_in, &mut made_projects) {
                Ok(failed_sign_ins) => {
                    record(choice, Ok(()));
                    for other in &choices {
                        if let SettingsItem::SignIn { channel, network } = other.item
                            && channel == index
                            && signed_in.contains(&network)
                        {
                            if failed_sign_ins.contains(&network) {
                                record(other, Err(Text::SettingsFileItemFailed));
                            } else {
                                record(other, Ok(()));
                            }
                        }
                    }
                }
                Err(text) => record(choice, Err(text)),
            }
        }
        tracing::info!(
            brought = outcome.brought.len(),
            failed = outcome.failed.len(),
            "imported a settings file"
        );
        outcome
    }

    fn bring_preferences(&mut self, entry: &PreferencesEntry) -> Result<(), Text> {
        let failed = |_| Text::SettingsFileItemFailed;
        if let Some(language) = entry
            .language
            .as_deref()
            .and_then(|tag| tag.parse::<UiLanguage>().ok())
        {
            self.set_ui_language(language).map_err(failed)?;
        }
        // A theme preference is read strictly: one this copy does not
        // know keeps the current one. The `fixed:<theme>` of a file from
        // before the mode is converted, never compared with what this
        // copy would write.
        if let Some(theme) = entry
            .theme
            .as_deref()
            .and_then(|code| code.parse::<UiThemePreference>().ok())
        {
            self.set_ui_theme(theme).map_err(failed)?;
        }
        // A style or a view this copy does not know keeps the current one.
        if let Some(style) = entry
            .style
            .as_deref()
            .and_then(|code| code.parse::<UiStyle>().ok())
        {
            self.set_ui_style(style).map_err(failed)?;
        }
        if let Some(view) = entry
            .scenes_view
            .as_deref()
            .and_then(|code| code.parse::<ScenesView>().ok())
        {
            self.set_scenes_view(view).map_err(failed)?;
        }
        // The same for each Appearance choice: an accent, a density, a
        // sidebar or a start screen this copy lacks keeps its own.
        if let Some(accent) = entry
            .accent
            .as_deref()
            .and_then(|code| code.parse::<Accent>().ok())
        {
            self.set_ui_accent(accent).map_err(failed)?;
        }
        if let Some(density) = entry
            .density
            .as_deref()
            .and_then(|code| code.parse::<Density>().ok())
        {
            self.set_ui_density(density).map_err(failed)?;
        }
        if let Some(size) = entry
            .size
            .as_deref()
            .and_then(|code| code.parse::<InterfaceSize>().ok())
        {
            self.set_ui_size(size).map_err(failed)?;
        }
        if let Some(sidebar) = entry
            .sidebar
            .as_deref()
            .and_then(|code| code.parse::<SidebarMode>().ok())
        {
            self.set_ui_sidebar(sidebar).map_err(failed)?;
        }
        if let Some(start) = entry
            .start_screen
            .as_deref()
            .and_then(|code| code.parse::<StartScreen>().ok())
        {
            self.set_start_screen(start).map_err(failed)?;
        }
        if let Some(code) = &entry.metrics_sync {
            let sync = MetricsSyncOnStart::from_code_or_default(code);
            if sync.code() == code {
                self.set_metrics_sync_on_start(sync).map_err(failed)?;
            }
        }
        if let Some(floor) = entry.cut_suggestion_floor {
            self.set_cut_suggestion_floor(Score::new(floor))
                .map_err(failed)?;
        }
        // One of the same name takes the file's options.
        for set in &entry.highlight_sets {
            let batch = BatchOptions::from_json(&set.options.to_string());
            match self.save_option_set(&set.name, &batch) {
                // A name this copy does not take leaves the rest to come.
                Ok(_) | Err(crate::HighlightError::OptionsName) => {}
                Err(_) => return Err(Text::SettingsFileItemFailed),
            }
        }
        // A list the file does not have was as it came: this copy's stays.
        for (code, words) in &entry.word_lists {
            if let Some(list) = WordList::from_code(code) {
                self.save_word_list(list, &listed_words(&words.join("\n")))
                    .map_err(|_| Text::SettingsFileItemFailed)?;
            }
        }
        if let Some(on) = entry.screen_tours {
            self.set_offer_screen_tours(on).map_err(failed)?;
        }
        if let Some(on) = entry.auto_backup {
            self.set_auto_backup(on).map_err(failed)?;
        }
        if let Some(on) = entry.update_check {
            self.set_update_check(on).map_err(failed)?;
        }
        if let Some(shown) = entry.video_summary {
            self.set_video_summary_shown(shown).map_err(failed)?;
        }
        // A placement this copy does not know keeps the current one.
        if let Some(placement) = entry
            .chat_placement
            .as_deref()
            .and_then(|code| code.parse::<ChatPlacement>().ok())
        {
            self.set_chat_placement(placement).map_err(failed)?;
        }
        if let Some(minutes) = entry.analysis_limit {
            self.set_analysis_limit(i64::from(minutes))
                .map_err(failed)?;
        }
        // A help model this copy does not know keeps the current one.
        if let Some(model) = entry
            .help_model
            .as_deref()
            .and_then(|code| code.parse::<bardo_domain::HelpModel>().ok())
        {
            self.set_help_model(model).map_err(failed)?;
        }
        // A depth this copy does not know keeps the current one.
        if let Some(depth) = entry
            .research_depth
            .as_deref()
            .and_then(bardo_domain::ResearchDepth::from_code)
        {
            self.set_research_depth(depth).map_err(failed)?;
        }
        if let Some(on) = entry.allow_share_alike {
            self.set_allow_share_alike(on).map_err(failed)?;
        }
        if let Some(percent) = entry.reuse_threshold {
            self.set_reuse_threshold(percent).map_err(failed)?;
        }
        if let Some(percent) = entry.variety_threshold {
            self.set_variety_threshold(percent).map_err(failed)?;
        }
        if let Some(videos) = entry.variety_look_back {
            self.set_variety_look_back(videos).map_err(failed)?;
        }
        if let Some(seconds) = entry.still_limit_short {
            self.set_still_limit(VideoFormat::Short, seconds)
                .map_err(failed)?;
        }
        if let Some(seconds) = entry.still_limit_long {
            self.set_still_limit(VideoFormat::Long, seconds)
                .map_err(failed)?;
        }
        if let Some(limits) = &entry.excerpt_limits {
            for limit in ExcerptLimit::ALL {
                self.set_excerpt_limit(limit, limits.get(limit))
                    .map_err(failed)?;
            }
        }
        if let Some(guides) = &entry.guide_renderers {
            // Saved at once, as the file has them; a default this copy
            // does not know leaves the one here (made to fit what is on).
            let default = bardo_domain::GuideDefault::from_code(&guides.default)
                .unwrap_or(self.guide_renderer_settings().default_renderer());
            self.set_guide_renderers(bardo_domain::GuideRendererSettings::new(
                guides.rust,
                guides.cpp,
                default,
            ))
            .map_err(failed)?;
        }
        if let Some(switches) = &entry.index_leads {
            // An index this copy does not know is skipped; one the file
            // does not name keeps its switch.
            let mut next = self.index_leads();
            for (code, on) in switches {
                if let Some(index) = bardo_domain::IndexKind::from_code(code) {
                    next = next.with(index, *on);
                }
            }
            self.set_index_leads(next).map_err(failed)?;
        }
        if let Some(model) = &entry.media_review_model {
            self.set_media_review_model(bardo_domain::ReviewModel::from_code_or_default(model))
                .map_err(failed)?;
        }
        if let Some(model) = entry
            .picture_review_model
            .as_ref()
            .and_then(|code| code.parse().ok())
        {
            self.set_picture_review_model(model).map_err(failed)?;
        }
        // Custom banks come in switched off and untested, to be tried
        // again before use (#443); one this copy does not read is skipped,
        // and one that cannot be added (its name is another bank's here)
        // fails the preferences once the rest is brought.
        let mut failed_banks = 0;
        for (id, description) in entry
            .custom_banks
            .iter()
            .flatten()
            .filter_map(CustomBankEntry::read)
        {
            if let Err(error) = self.add_custom_bank(description, Some(id)) {
                tracing::info!("a custom bank of the settings file was not added: {error}");
                failed_banks += 1;
            }
        }
        // A bank this copy does not know is skipped; one that needs a key
        // it does not have stays off.
        for (code, on) in entry.bank_switches.iter().flatten() {
            if let Ok(bank) = code.parse::<BankCode>() {
                match self.set_media_bank_on(bank, *on) {
                    Ok(())
                    | Err(
                        crate::BankSettingError::NeedsKey
                        | crate::BankSettingError::NotTested
                        | crate::BankSettingError::NoSuchBank,
                    ) => {}
                    Err(_) => return Err(Text::SettingsFileItemFailed),
                }
            }
        }
        // An engine this copy does not offer keeps the current one.
        if let Some(engine) = entry
            .decision_engine
            .as_deref()
            .and_then(|code| code.parse::<DecisionEngineId>().ok())
            .filter(|engine| self.decision_engines().contains(engine))
        {
            self.set_decision_engine(engine).map_err(failed)?;
        }
        if failed_banks > 0 {
            return Err(Text::SettingsFileItemFailed);
        }
        Ok(())
    }

    fn bring_costs(&self, entry: &CostsEntry) -> Result<(), Text> {
        let costs = &self.cost_book.costs;
        let owner = self.profile.id;
        let mut all = true;
        for budget in &entry.budgets {
            let Ok(provider) = budget.provider.parse::<Provider>() else {
                all = false;
                continue;
            };
            let monthly = Money::from_micros(budget.monthly_micros);
            if !provider.is_paid() || monthly > Money::MAX {
                all = false;
                continue;
            }
            if costs
                .save_budget(owner, &Budget { provider, monthly })
                .is_err()
            {
                return Err(Text::SettingsFileItemFailed);
            }
        }
        for rate in &entry.rates {
            let read = rate
                .provider
                .parse::<Provider>()
                .ok()
                .zip(rate.meter.parse::<Meter>().ok())
                .and_then(|(provider, meter)| Rate::new(provider, &rate.model, meter, "0").ok());
            let price = Money::from_micros(rate.price_micros);
            let Some(read) = read.filter(|_| price <= Money::MAX) else {
                all = false;
                continue;
            };
            if costs.save_rate(owner, &Rate { price, ..read }).is_err() {
                return Err(Text::SettingsFileItemFailed);
            }
        }
        if all {
            Ok(())
        } else {
            Err(Text::SettingsFileSomeNotRead)
        }
    }

    fn bring_key(&mut self, contents: &Contents, provider: Provider) -> Result<(), Text> {
        let entry = contents
            .keys
            .iter()
            .find(|entry| entry.provider.parse::<Provider>().ok() == Some(provider))
            .ok_or(Text::SettingsFileItemFailed)?;
        let key = ApiKey::parse(provider, &entry.key).map_err(|_| Text::SettingsFileItemFailed)?;
        self.keep_provider_key(provider, &key)
            .map_err(|_| Text::SettingsFileItemFailed)
    }

    fn bring_bank_key(&mut self, contents: &Contents, bank: BankCode) -> Result<(), Text> {
        let entry = contents
            .bank_keys
            .iter()
            .find(|entry| entry.bank.parse::<BankCode>().ok() == Some(bank))
            .ok_or(Text::SettingsFileItemFailed)?;
        // A custom bank's key comes with its description, which the file
        // brings in (switched off) when this copy does not have it yet.
        let bank = match bank.custom() {
            Some(id) => BankCode::Custom(
                self.bring_custom_bank(contents, id)
                    .ok_or(Text::SettingsFileItemFailed)?,
            ),
            None => bank,
        };
        self.save_bank_key(bank, &entry.key)
            .map_err(|_| Text::SettingsFileItemFailed)
    }

    /// Custom bank `id`'s description: this copy's, else the file's.
    fn custom_bank_described(
        &self,
        contents: &Contents,
        id: bardo_domain::CustomBankId,
    ) -> Option<bardo_domain::BankDescription> {
        self.banks
            .custom_bank(id)
            .map(|held| held.description)
            .or_else(|| {
                let preferences = contents
                    .preferences
                    .as_ref()
                    .and_then(|preferences| preferences.custom_banks.as_ref());
                contents
                    .keyed_banks
                    .iter()
                    .chain(preferences.into_iter().flatten())
                    .filter_map(CustomBankEntry::read)
                    .find(|(held, _)| *held == id)
                    .map(|(_, description)| description)
            })
    }

    /// The id custom bank `id` of the file has here: its own when this copy
    /// has it, else the one it is added (or matched by name) under.
    fn bring_custom_bank(
        &self,
        contents: &Contents,
        id: bardo_domain::CustomBankId,
    ) -> Option<bardo_domain::CustomBankId> {
        if self.banks.custom_bank(id).is_some() {
            return Some(id);
        }
        let description = self.custom_bank_described(contents, id)?;
        self.add_custom_bank(description, Some(id))
            .ok()
            .map(|added| added.id())
    }

    fn bring_app_credentials(&mut self, contents: &Contents, network: Network) -> Result<(), Text> {
        let entry = contents
            .app_credentials
            .iter()
            .find(|entry| entry.network.parse::<Network>().ok() == Some(network))
            .ok_or(Text::SettingsFileItemFailed)?;
        let credentials = AppCredentials::parse(network, &entry.client_id, &entry.client_secret)
            .map_err(|_| Text::SettingsFileItemFailed)?;
        self.keep_app_credentials(network, &credentials)
            .map_err(|_| Text::SettingsFileItemFailed)
    }

    fn bring_persona(&self, value: &serde_json::Value) -> Result<(), Text> {
        let failed = Text::SettingsFileItemFailed;
        let details = persona_package::decode(&value.to_string())
            .map_err(|_| failed)?
            .details;
        let existing = self
            .narrators(None)
            .map_err(|_| failed)?
            .into_iter()
            .find(|persona| persona.details.same_name(details.name()));
        let voice_flag = VoiceFlag::from_lookup(self.voice_lookup(details.voice()));
        let persona = match existing {
            Some(existing) => Persona {
                details,
                voice_flag,
                ..existing
            },
            None => Persona {
                voice_flag,
                ..Persona::new(self.profile.id, details)
            },
        };
        self.personas.save(&persona).map_err(|_| failed)
    }

    /// The narrator of `project` named as the packaged one, or a new one
    /// made from the package.
    fn project_narrator(
        &self,
        project: bardo_domain::ProjectId,
        package: &serde_json::Value,
    ) -> Result<bardo_domain::PersonaId, Text> {
        let failed = Text::SettingsFileItemFailed;
        let text = package.to_string();
        let details = persona_package::decode(&text)
            .map_err(|_| Text::SettingsFileItemNotRead)?
            .details;
        let here = self
            .narrators(Some(project))
            .map_err(|_| failed)?
            .into_iter()
            .find(|persona| {
                persona.owner_project == Some(project) && persona.details.same_name(details.name())
            });
        match here {
            Some(persona) => Ok(persona.id),
            None => self
                .import_persona_in(Some(project), &text)
                .map(|persona| persona.id)
                .map_err(|_| failed),
        }
    }

    /// A product of the same name here keeps its id, images, logo and
    /// sheet; its brief and whether it is archived come from the file, the
    /// file's sheet is added to the one here the way a run adds (#314),
    /// and the facts the file brought join the sheet as a saved brief's
    /// do. Refused, with nothing changed, while a job fills the sheet of
    /// the product here and the file carries one; a sheet this copy cannot
    /// read is left out.
    fn bring_product(&self, entry: &ProductEntry) -> Result<(), Text> {
        let failed = Text::SettingsFileItemFailed;
        let brief = entry.brief().ok_or(Text::SettingsFileItemNotRead)?;
        let sheet = entry.sheet.as_ref().and_then(SheetEntry::read);
        let existing = self
            .library_products(None)
            .map_err(|_| failed)?
            .into_iter()
            .find(|product| product.brief.same_name(brief.name()));
        if sheet.is_some()
            && let Some(existing) = &existing
            && self.sheet_is_busy(existing.id)
        {
            return Err(Text::SheetBusy);
        }
        // The sheet here is read and the file's taken in before anything
        // is written, so a sheet that cannot be read here changes nothing.
        let now = crate::publications::whole_millis(bardo_domain::now());
        let id = existing.as_ref().map(|product| product.id);
        let held = match (&sheet, id) {
            (Some(_), Some(id)) => self.products.sheet(id).map_err(|_| failed)?,
            _ => None,
        };
        let product = match existing {
            Some(existing) => Product {
                brief,
                archived: entry.archived,
                ..existing
            },
            None => Product {
                archived: entry.archived,
                ..Product::new(self.profile.id, brief)
            },
        };
        let sheet = sheet.map(|carried| {
            let mut held = held.unwrap_or_else(|| ProductSheet::empty(product.id, now));
            held.take_carried(carried, now);
            held
        });
        self.products.save(&product).map_err(|_| failed)?;
        if let Some(sheet) = &sheet {
            self.products.save_sheet(sheet).map_err(|_| failed)?;
        }
        self.take_brief_facts(&product);
        Ok(())
    }

    /// A channel's default style as the file names it; `None` without
    /// one.
    fn default_style_entry(&self, channel: bardo_domain::ChannelId) -> Option<StyleEntry> {
        let used = self.styles.channel_style(channel).ok().flatten()?;
        let style = self.styles.style(used.style).ok().flatten()?;
        Some(StyleEntry {
            name: style.name().to_owned(),
            sections: used.switches.codes(),
        })
    }

    /// Gives `channel` the default style the file names, when a style of
    /// that name is here: its project's own first, else a global one. A
    /// style travels by name only, so with none of that name the channel
    /// keeps the default it has.
    fn bring_default_style(&self, channel: &bardo_domain::Channel, entry: &StyleEntry) {
        let Ok(styles) = self.learned_styles(Some(channel.project)) else {
            return;
        };
        let named = |global: bool| {
            styles
                .iter()
                .find(|style| style.is_global() == global && style.text.same_name(&entry.name))
        };
        let Some(style) = named(false).or_else(|| named(true)) else {
            return;
        };
        let used = bardo_domain::StyleInUse {
            style: style.id,
            switches: bardo_domain::StyleSwitches::from_codes(&entry.sections),
        };
        if let Err(error) = self.set_default_style(channel.id, Some(used)) {
            tracing::warn!("could not set a channel's default style from a settings file: {error}");
        }
    }

    /// Brings the channel and its accounts in, and the sign-ins of
    /// `signed_in`; returns the sign-ins that failed.
    fn bring_channel(
        &self,
        entry: &ChannelEntry,
        signed_in: &[Network],
        made_projects: &mut BTreeMap<String, bardo_domain::ProjectId>,
    ) -> Result<Vec<Network>, Text> {
        let failed = Text::SettingsFileItemFailed;
        entry.draft(None).ok_or(Text::SettingsFileItemNotRead)?;
        let existing = self
            .all_channels()
            .map_err(|_| failed)?
            .into_iter()
            .find(|channel| channel.details.same_name(&entry.name));
        // A channel that is already here keeps its project; a new one
        // joins the project named in the file, made when missing.
        let project = entry.project.as_deref().unwrap_or(&entry.name);
        let owner = match &existing {
            Some(existing) => existing.project,
            None => match made_projects.get(&project.to_lowercase()) {
                Some(made) => *made,
                None => {
                    let owner = self.project_named(project).map_err(|_| failed)?;
                    made_projects.insert(project.to_lowercase(), owner);
                    owner
                }
            },
        };
        let persona = match (&entry.narrator, &entry.default_persona) {
            // The project's own narrator: the one of that name the project
            // has, else a new one from the file.
            (Some(package), _) => Some(self.project_narrator(owner, package)?),
            // A global one, by name.
            (None, Some(name)) => self
                .narrators(None)
                .map_err(|_| failed)?
                .into_iter()
                .find(|persona| persona.details.same_name(name))
                .map(|persona| persona.id),
            (None, None) => None,
        };
        let draft = entry.draft(persona).ok_or(Text::SettingsFileItemNotRead)?;
        let channel = match existing {
            Some(existing) => self.update_channel(existing.id, draft),
            // The project found above, so the file's project is looked up
            // (and made) once.
            None => {
                // A file made before the switch: its channels' plans held
                // no composed scene.
                let draft = ChannelDraft {
                    propose_composed: draft.propose_composed.or(Some(false)),
                    ..draft
                };
                self.create_channel_at(owner, draft)
            }
        }
        .map_err(|_| failed)?;
        if let Some(style) = &entry.default_style {
            self.bring_default_style(&channel, style);
        }
        if let Some(options) = &entry.highlight_options {
            let batch = BatchOptions::from_json(&options.to_string());
            self.highlight_makings
                .save_last_options(self.profile.id, Some(channel.id), &batch)
                .map_err(|_| failed)?;
        }
        if let Some(choices) = &entry.run_ahead {
            let choices = RunAheadChoices::from_json(&choices.to_string());
            self.runs_ahead
                .save_last_run_choices(self.profile.id, Some(channel.id), &choices)
                .map_err(|_| failed)?;
        }
        let mut sign_ins_failed = Vec::new();
        for network in entry.networks() {
            let Some(account_entry) = entry.account(network) else {
                continue;
            };
            let Some(draft) = account_entry.draft() else {
                sign_ins_failed.push(network);
                continue;
            };
            let existing = self
                .network_accounts
                .list(channel.id)
                .unwrap_or_default()
                .into_iter()
                .find(|account| account.network == network);
            let account = match existing {
                Some(existing) => self.update_network_account(existing.id, draft),
                None => self.add_network_account(channel.id, network, draft),
            };
            let Ok(account) = account else {
                sign_ins_failed.push(network);
                continue;
            };
            if !signed_in.contains(&network) {
                continue;
            }
            let kept = account_entry
                .sign_in
                .as_ref()
                .and_then(|sign_in| sign_in.read(&account))
                .is_some_and(|(connection, tokens)| {
                    self.keep_sign_in(&account, connection, &tokens).is_ok()
                });
            if !kept {
                sign_ins_failed.push(network);
            }
        }
        Ok(sign_ins_failed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bardo_domain::{
        ConnectionSecrets as _, ContentLanguage, GenerationPresets, NetworkConnectionRepository,
        PersonaDraft, SecretStore as _, UiTheme, VoiceRef,
    };
    use bardo_domain::{ModeChoice, ProjectColor};

    use super::*;
    use crate::scenes::tests::Harness;
    use crate::settings_file::tests::seal_cheaply;

    const META_ID: &str = "1234567890123456";
    const META_SECRET: &str = concat!("0123456789abcdef", "0123456789abcdef");
    const PASSWORD: &str = "correct horse";

    fn password() -> SettingsPassword {
        SettingsPassword::typed(PASSWORD)
    }

    /// A copy of Bardo set up with one of everything a file carries.
    fn set_up(h: &Harness) -> Bardo {
        let mut app = h.start();
        app.save_app_credentials(Network::InstagramReels, META_ID, META_SECRET)
            .unwrap();
        app.set_ui_language(UiLanguage::PtBr).unwrap();
        app.set_ui_theme(UiThemePreference::fixed(UiTheme::Slate))
            .unwrap();
        app.set_scenes_view(ScenesView::Table).unwrap();
        app.set_auto_backup(false).unwrap();
        app.set_video_summary_shown(false).unwrap();
        app.set_chat_placement(ChatPlacement::Floating).unwrap();
        app.set_analysis_limit(25).unwrap();
        app.set_research_depth(bardo_domain::ResearchDepth::Exhaustive)
            .unwrap();
        app.set_allow_share_alike(true).unwrap();
        app.set_reuse_threshold(55).unwrap();
        app.set_variety_threshold(80).unwrap();
        app.set_variety_look_back(7).unwrap();
        app.set_still_limit(VideoFormat::Short, 4).unwrap();
        app.set_excerpt_limit(ExcerptLimit::Length, Some(30))
            .unwrap();
        app.set_excerpt_limit(ExcerptLimit::Commentary, None)
            .unwrap();
        app.set_still_limit(VideoFormat::Long, 15).unwrap();
        // The motion guide renderers (#624).
        app.set_guide_default(bardo_domain::GuideDefault::Renderer(GuideRendererId::Cpp))
            .unwrap();
        app.set_guide_renderer_on(GuideRendererId::Rust, false)
            .unwrap();
        app.set_media_review_model(bardo_domain::ReviewModel::Main)
            .unwrap();
        app.set_picture_review_model(bardo_domain::ReviewModel::Quick)
            .unwrap();
        // The index leads' switches (#672).
        app.set_index_lead(bardo_domain::IndexKind::Government, false)
            .unwrap();
        // The media banks' switches and keys (#440).
        app.save_bank_key(BankCode::Pexels, "pexels-key-from-a-file-01")
            .unwrap();
        app.set_media_bank_on(BankCode::Nasa, false).unwrap();
        app.set_help_model(bardo_domain::HelpModel::Main).unwrap();
        app.set_budget(Provider::Claude, "25").unwrap();
        let persona = app
            .create_persona(PersonaDraft {
                name: "Narradora".into(),
                voice: Some(VoiceRef::new(Provider::ElevenLabs, "voice01", "Ana").unwrap()),
                tone: "Calma.".into(),
                script_style: "Frases curtas.".into(),
                presets: GenerationPresets::default(),
                realistic_voice: false,
            })
            .unwrap();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Arquivos do Espaço".into(),
                niche: "Espaço".into(),
                themes: vec!["Sondas".into()],
                language: ContentLanguage::Portuguese,
                default_persona: Some(persona.id),
                transition: Transition::new(bardo_domain::TransitionKind::WipeRight, 21),
                caption_highlight: CaptionHighlight::Cyan,
                thumbnail_look: ThumbnailLook::Banner,
                motion: MotionDefault::new(
                    bardo_domain::MotionPattern::Same(bardo_domain::MotionKind::PanLeft),
                    bardo_domain::MotionStrength::Subtle,
                )
                .with_depth(true),
                format: VideoFormat::Short,
                style: StyleChoice::Catalog(bardo_domain::VisualStyle::Anime),
                clip_fit: ClipFit::Cover,
                stretch_limit: StretchLimit::new(25),
                research_depth: Some(bardo_domain::ResearchDepth::Quick),
                finish: bardo_domain::Finish::Aged,
                ..ChannelDraft::default()
            })
            .unwrap();
        let account = app
            .add_network_account(
                channel.id,
                Network::InstagramReels,
                NetworkAccountDraft {
                    handle: "arquivos".into(),
                    tags: vec!["espaço".into()],
                    bitrate: "8".into(),
                    ..NetworkAccountDraft::default()
                },
            )
            .unwrap();
        let tokens = TokenSet::decode("bardo-tokens-1\n4102444800\naccess-token-0001\n").unwrap();
        h.connection_secrets
            .set_tokens(app.profile().id, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*h.db,
            &NetworkConnection {
                account: account.id,
                owner: app.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: "17841400000000000".into(),
                    name: "@arquivos".into(),
                },
                scopes: vec!["instagram_content_publish".into()],
                expires_at: tokens.expires_at(),
                connected_at: at_seconds(1_792_000_000),
                refreshed_at: None,
            },
        )
        .unwrap();
        app
    }

    #[test]
    fn a_channels_graphics_travel_in_the_settings_file() {
        let chosen = bardo_domain::STARTING_GRAPHICS[4].graphics;
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        app.create_channel(ChannelDraft {
            name: "Canal".into(),
            graphics: Some(chosen),
            propose_custom: Some(true),
            propose_maps: Some(true),
            ..ChannelDraft::default()
        })
        .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let channel = other
            .all_channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Canal"))
            .unwrap();
        assert_eq!(channel.details.graphics(), chosen);
        assert!(channel.details.propose_composed(), "on, as in the source");
        assert!(channel.details.propose_custom(), "on, as in the source");
        assert!(channel.details.propose_maps(), "and this one");
    }

    #[test]
    fn a_channels_review_switches_travel_in_the_settings_file() {
        // One this copy does not do yet is kept as it is.
        let on = bardo_domain::ReviewSwitches::default()
            .with(bardo_domain::ReviewKind::Script, true)
            .with(bardo_domain::ReviewKind::Narration, true);
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        app.create_channel(ChannelDraft {
            name: "Canal".into(),
            reviews: on,
            ..ChannelDraft::default()
        })
        .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let channels = other.all_channels().unwrap();
        let brought = |name: &str| {
            channels
                .iter()
                .find(|channel| channel.details.same_name(name))
                .unwrap()
                .details
                .reviews()
        };
        assert_eq!(brought("Canal"), on);
    }

    #[test]
    fn a_channel_from_a_file_made_before_the_switch_proposes_no_composed_scenes() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        app.create_channel(ChannelDraft {
            name: "Canal".into(),
            propose_composed: Some(false),
            ..ChannelDraft::default()
        })
        .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let channel = other
            .all_channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Canal"))
            .unwrap();
        assert!(!channel.details.propose_composed(), "off travels too");
        let old: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        let old = old.draft(None).unwrap();
        assert_eq!((old.propose_composed, old.propose_custom), (None, None));
        assert_eq!(old.propose_maps, None);
    }

    #[test]
    fn a_channel_from_a_file_made_before_graphics_takes_its_starting_graphics() {
        let entry: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(entry.draft(None).unwrap().graphics, None);
        let unreadable: ChannelEntry = serde_json::from_str(
            r#"{"name": "New", "language": "en", "country": "US", "graphics": "{\"format\": 9}"}"#,
        )
        .unwrap();
        assert_eq!(unreadable.draft(None).unwrap().graphics, None);
    }

    #[test]
    fn a_channel_from_a_file_made_before_formats_makes_long_videos() {
        let entry: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(entry.draft(None).unwrap().format, VideoFormat::Long);
    }

    #[test]
    fn a_channel_from_a_file_made_before_styles_or_with_one_unknown_here_follows_its_notes() {
        let before: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(before.draft(None).unwrap().style, StyleChoice::FromNotes);
        let newer: ChannelEntry = serde_json::from_str(
            r#"{"name": "New", "language": "en", "country": "US", "style": "holo-9000"}"#,
        )
        .unwrap();
        assert_eq!(newer.draft(None).unwrap().style, StyleChoice::FromNotes);
        let manga: ChannelEntry = serde_json::from_str(
            r#"{"name": "M", "language": "en", "country": "US", "style": "manga"}"#,
        )
        .unwrap();
        assert_eq!(
            manga.draft(None).unwrap().style,
            StyleChoice::Catalog(bardo_domain::VisualStyle::Manga)
        );
    }

    #[test]
    fn a_channel_from_a_file_made_before_stretched_clips_gets_the_default_fit() {
        let before: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(before.draft(None).unwrap().clip_fit, ClipFit::default());
        assert_eq!(
            before.draft(None).unwrap().stretch_limit,
            StretchLimit::default()
        );
        let newer: ChannelEntry = serde_json::from_str(
            r#"{"name": "New", "language": "en", "country": "US", "clip_fit": "warp"}"#,
        )
        .unwrap();
        assert_eq!(newer.draft(None).unwrap().clip_fit, ClipFit::default());
        let cover: ChannelEntry = serde_json::from_str(
            r#"{"name": "C", "language": "en", "country": "US", "clip_fit": "cover",
                "clip_stretch_percent": 900}"#,
        )
        .unwrap();
        assert_eq!(cover.draft(None).unwrap().clip_fit, ClipFit::Cover);
        assert_eq!(
            cover.draft(None).unwrap().stretch_limit,
            StretchLimit::new(100),
            "brought into range"
        );
    }

    #[test]
    fn a_channel_from_a_file_made_before_thumbnails_gets_the_default_look() {
        let entry: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(
            entry.draft(None).unwrap().thumbnail_look,
            ThumbnailLook::Bold
        );
    }

    #[test]
    fn a_channel_from_a_file_made_before_the_highlight_lights_no_word() {
        let entry: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(
            entry.draft(None).unwrap().caption_highlight,
            CaptionHighlight::Off
        );
    }

    #[test]
    fn a_channel_from_a_file_made_before_motion_keeps_its_stills_still() {
        let entry: ChannelEntry =
            serde_json::from_str(r#"{"name": "Old", "language": "en", "country": "US"}"#).unwrap();
        assert_eq!(entry.draft(None).unwrap().motion, MotionDefault::still());
    }

    #[test]
    fn a_channel_from_a_file_made_before_depth_moves_its_stills_without_it() {
        let entry: ChannelEntry = serde_json::from_str(
            r#"{"name": "Old", "language": "en", "country": "US",
                "motion": {"pattern": "varied", "strength": "medium"}}"#,
        )
        .unwrap();
        let motion = entry.draft(None).unwrap().motion;
        assert_eq!(motion.pattern, bardo_domain::MotionPattern::Varied);
        assert!(!motion.depth);
    }

    fn items(choices: &[SettingsChoice]) -> Vec<SettingsItem> {
        choices.iter().map(|choice| choice.item).collect()
    }

    fn ticked(choices: &[SettingsChoice]) -> Vec<SettingsItem> {
        choices
            .iter()
            .filter(|choice| choice.ticked)
            .map(|choice| choice.item)
            .collect()
    }

    fn export(app: &Bardo, items: &[SettingsItem], dir: &Path) -> PathBuf {
        app.export_settings(
            items,
            SettingsPassword::choose(PASSWORD, PASSWORD).unwrap(),
            dir.join("settings.bardo-settings"),
        )
        .unwrap()
        .run()
        .unwrap()
    }

    fn open(app: &Bardo, path: &Path) -> OpenedFile {
        app.open_settings_file(path.to_owned(), password())
            .run()
            .unwrap()
    }

    /// Exports what `from` ticks into a file and brings into `to` what it
    /// ticks there, as a person who accepts both lists would.
    pub(crate) fn carry(from: &Bardo, to: &mut Bardo) {
        carry_only(from, to, |_| true);
    }

    /// `carry`, exporting only what `wanted` keeps of what is ticked.
    pub(crate) fn carry_only(from: &Bardo, to: &mut Bardo, wanted: impl Fn(&SettingsItem) -> bool) {
        let dir = tempfile::tempdir().unwrap();
        let items: Vec<SettingsItem> = ticked(&from.settings_to_export())
            .into_iter()
            .filter(|item| wanted(item))
            .collect();
        let path = export(from, &items, dir.path());
        let file = open(to, &path);
        let outcome = to.import_settings(&file, &ticked(&to.settings_to_import(&file)));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    }

    fn sign_in_of(app: &Bardo) -> Option<(NetworkConnection, TokenSet)> {
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Arquivos do Espaço"))?;
        let account = app
            .network_accounts
            .list(channel.id)
            .unwrap()
            .into_iter()
            .find(|account| account.network == Network::InstagramReels)?;
        app.saved_sign_in(&account)
    }

    #[test]
    fn a_new_copy_offers_a_settings_file_once() {
        let h = Harness::new();
        let mut first = h.start();
        assert_eq!(first.settings_offer(), Some(&SettingsOffer::default()));
        assert_eq!(first.take_settings_offer(), Some(SettingsOffer::default()));
        assert_eq!(first.settings_offer(), None);

        let mut again = h.start();
        assert_eq!(again.settings_offer(), None, "only on the first start");
        let file = PathBuf::from("bardo.bardo-settings");
        again
            .apply_setup_choices(&bardo_storage::SetupChoices {
                settings_file: Some(file.clone()),
                ..bardo_storage::SetupChoices::default()
            })
            .unwrap();
        assert_eq!(
            again.settings_offer(),
            Some(&SettingsOffer { file: Some(file) }),
            "the installer's file"
        );
    }

    #[test]
    fn the_export_list_ticks_everything_but_sign_ins() {
        let h = Harness::new();
        let app = set_up(&h);
        let choices = app.settings_to_export();
        let all = items(&choices);
        assert!(all.contains(&SettingsItem::Key(Provider::Claude)));
        assert!(all.contains(&SettingsItem::AppCredentials(Network::InstagramReels)));
        assert!(!all.contains(&SettingsItem::AppCredentials(Network::YouTube)));
        let sign_in = SettingsItem::SignIn {
            channel: 0,
            network: Network::InstagramReels,
        };
        assert!(all.contains(&sign_in));
        assert_eq!(sign_in.needs(), Some(SettingsItem::Channel(0)));
        let ticked = ticked(&choices);
        assert!(!ticked.contains(&sign_in));
        assert_eq!(ticked.len(), all.len() - 1);
        let label = &choices.iter().find(|c| c.item == sign_in).unwrap().label;
        assert_eq!(label, "arquivos no Instagram Reels (Arquivos do Espaço)");
    }

    #[test]
    fn a_projects_own_key_and_budget_never_go_into_a_settings_file() {
        const OWN: &str = "sk-ant-api03-project-own-key-0002";
        let dir = tempfile::tempdir().unwrap();
        let h = Harness::new();
        let mut app = set_up(&h);
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Arquivos do Espaço"))
            .unwrap();
        let project = app.project_of_channel(channel.id).unwrap();
        let app_keys = |app: &Bardo| -> Vec<SettingsItem> {
            items(&app.settings_to_export())
                .into_iter()
                .filter(|item| matches!(item, SettingsItem::Key(_)))
                .collect()
        };
        let before = app_keys(&app);
        // A provider the app has no key for, and one it has.
        assert!(!before.contains(&SettingsItem::Key(Provider::BytePlus)));
        app.save_project_byteplus_key(
            project,
            [
                "project-own-ark-0002",
                "project-own-ak-0002",
                "project-own-sk-0002",
                "own-bucket",
                "ap-southeast-1",
            ],
        )
        .unwrap();
        app.save_project_key(project, Provider::Claude, OWN)
            .unwrap();
        app.set_project_budget(project, Provider::Claude, "7")
            .unwrap();

        // Only the app's own keys are offered.
        assert_eq!(app_keys(&app), before);
        let choices = app.settings_to_export();
        let path = export(&app, &items(&choices), dir.path());
        let file = open(&app, &path);
        let written = serde_json::to_string(&file.contents).unwrap();
        for secret in [OWN, "project-own-ark-0002", "project-own-sk-0002"] {
            assert!(!written.contains(secret), "a project's key in the file");
        }
        assert!(!written.contains("7000000"), "no project budget");
    }

    #[test]
    fn what_was_ticked_arrives_in_another_copy() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = set_up(&source);
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        assert_eq!(file.info.bardo_version, env!("CARGO_PKG_VERSION"));
        let preferences = file.contents.preferences.as_ref().unwrap();
        assert_eq!(preferences.decision_engine.as_deref(), Some("jev"));
        let choices = other.settings_to_import(&file);
        let channel = choices
            .iter()
            .find(|choice| choice.item == SettingsItem::Channel(0))
            .unwrap();
        assert_eq!(channel.label, "Arquivos do Espaço");
        assert_eq!(channel.effect, Some(ItemEffect::Adds));
        // The other copy has its own Claude key: the file's replaces it.
        let claude = choices
            .iter()
            .find(|choice| choice.item == SettingsItem::Key(Provider::Claude))
            .unwrap();
        assert_eq!(claude.effect, Some(ItemEffect::Replaces));
        // Not ticked on export, so not in the file.
        assert!(
            !choices
                .iter()
                .any(|choice| matches!(choice.item, SettingsItem::SignIn { .. }))
        );

        let outcome = other.import_settings(&file, &ticked(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(outcome.brought.len(), choices.len());

        let owner = other.profile().id;
        assert_eq!(
            target
                .connection_secrets
                .app_credentials(owner, Network::InstagramReels)
                .unwrap()
                .unwrap()
                .client_secret(),
            META_SECRET
        );
        assert_eq!(
            target
                .secrets
                .get(owner, Provider::Claude)
                .unwrap()
                .unwrap(),
            source
                .secrets
                .get(app.profile().id, Provider::Claude)
                .unwrap()
                .unwrap()
        );
        assert_eq!(other.profile().ui_language, UiLanguage::PtBr);
        assert_eq!(other.ui_theme(), UiThemePreference::fixed(UiTheme::Slate));
        assert_eq!(other.ui_style(), app.ui_style());
        assert_eq!(other.scenes_view(), ScenesView::Table);
        assert!(!other.profile().auto_backup);
        assert!(!other.video_summary_shown());
        assert_eq!(other.chat_placement(), ChatPlacement::Floating);
        assert_eq!(other.analysis_limit().minutes(), 25);
        assert!(other.allow_share_alike());
        assert_eq!(other.reuse_threshold().percent(), 55);
        assert_eq!(other.excerpt_limits(), app.excerpt_limits());
        assert_eq!(other.excerpt_limits().get(ExcerptLimit::Commentary), None);
        assert_eq!(other.variety_threshold().percent(), 80);
        assert_eq!(other.variety_look_back().videos(), 7);
        assert_eq!(other.still_limits(), app.still_limits());
        assert_eq!(other.still_limits().long.seconds(), 15);
        assert_eq!(
            other.guide_renderer_settings(),
            app.guide_renderer_settings()
        );
        assert!(!other.guide_renderer_settings().is_on(GuideRendererId::Rust));
        assert_eq!(
            other.guide_pick(),
            bardo_domain::GuidePick::Use(GuideRendererId::Cpp)
        );
        assert_eq!(other.media_review_model(), bardo_domain::ReviewModel::Main);
        assert_eq!(
            other.picture_review_model(),
            bardo_domain::ReviewModel::Quick
        );
        assert!(other.index_leads().papers && !other.index_leads().government);
        let banks = other.media_banks().unwrap();
        let bank = |code: BankCode| *banks.iter().find(|setting| setting.bank == code).unwrap();
        assert!(!bank(BankCode::Nasa).on);
        assert!(bank(BankCode::Commons).on);
        assert!(bank(BankCode::Pexels).on && bank(BankCode::Pexels).key_saved);
        assert!(!bank(BankCode::Pixabay).on);
        assert_eq!(
            other
                .bank_keys
                .bank_key(other.profile().id, BankCode::Pexels)
                .unwrap()
                .unwrap()
                .expose(),
            "pexels-key-from-a-file-01"
        );
        assert_eq!(
            other.research_depth(),
            bardo_domain::ResearchDepth::Exhaustive
        );
        assert_eq!(other.help_model(), bardo_domain::HelpModel::Main);
        let budgets = other.cost_book.costs.budgets(owner).unwrap();
        assert_eq!(budgets.len(), 1);
        assert_eq!(budgets[0].monthly, Money::from_cents(2500));
        let narrator = other
            .personas()
            .unwrap()
            .into_iter()
            .find(|persona| persona.details.same_name("Narradora"))
            .unwrap();
        assert_eq!(narrator.details.tone(), "Calma.");
        let channel = other
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Arquivos do Espaço"))
            .unwrap();
        assert_eq!(channel.details.default_persona(), Some(narrator.id));
        assert_eq!(channel.details.themes(), ["Sondas"]);
        assert_eq!(
            channel.details.transition(),
            Transition::new(bardo_domain::TransitionKind::WipeRight, 21)
        );
        assert_eq!(channel.details.format(), VideoFormat::Short);
        assert_eq!(
            channel.details.style(),
            StyleChoice::Catalog(bardo_domain::VisualStyle::Anime)
        );
        assert_eq!(channel.details.clip_fit(), ClipFit::Cover);
        assert_eq!(channel.details.stretch_limit(), StretchLimit::new(25));
        assert_eq!(
            channel.details.research_depth(),
            Some(bardo_domain::ResearchDepth::Quick)
        );
        assert_eq!(channel.details.finish(), bardo_domain::Finish::Aged);
        assert_eq!(channel.details.caption_highlight(), CaptionHighlight::Cyan);
        assert_eq!(channel.details.thumbnail_look(), ThumbnailLook::Banner);
        assert_eq!(
            channel.details.motion(),
            MotionDefault::new(
                bardo_domain::MotionPattern::Same(bardo_domain::MotionKind::PanLeft),
                bardo_domain::MotionStrength::Subtle,
            )
            .with_depth(true)
        );
        let accounts = other.network_accounts.list(channel.id).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].details.handle(), "arquivos");
        assert_eq!(accounts[0].details.metadata().tags(), ["espaço"]);
        assert_eq!(
            accounts[0]
                .details
                .overrides()
                .bitrate
                .map(|b| b.to_string()),
            Some("8".to_owned())
        );
        assert!(sign_in_of(&other).is_none(), "sign-ins stay unless ticked");
    }

    #[test]
    fn a_ticked_sign_in_travels_with_its_channel() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = set_up(&source);
        let sign_in = SettingsItem::SignIn {
            channel: 0,
            network: Network::InstagramReels,
        };
        let path = export(&app, &items(&app.settings_to_export()), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let choices = other.settings_to_import(&file);
        let line = choices
            .iter()
            .find(|choice| choice.item == sign_in)
            .unwrap();
        assert!(!line.ticked, "sign-ins are never ticked by default");

        // Without its channel, the sign-in does not come.
        let outcome = other.import_settings(&file, &[sign_in]);
        assert!(outcome.brought.is_empty());
        assert!(sign_in_of(&other).is_none());

        let outcome = other.import_settings(&file, &[SettingsItem::Channel(0), sign_in]);
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        let (connection, tokens) = sign_in_of(&other).unwrap();
        assert_eq!(tokens.access_token(), "access-token-0001");
        assert_eq!(connection.identity.name, "@arquivos");
        assert_eq!(connection.owner, other.profile().id);
        // Only what was ticked came: the channel's persona did not.
        assert!(
            !other
                .personas()
                .unwrap()
                .iter()
                .any(|persona| persona.details.same_name("Narradora"))
        );
    }

    #[test]
    fn bringing_in_again_replaces_by_name_and_adds_nothing_twice() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = set_up(&source);
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let channels = other.channels().unwrap().len();
        let personas = other.personas().unwrap().len();

        let choices = other.settings_to_import(&file);
        assert!(
            choices
                .iter()
                .all(|choice| choice.effect == Some(ItemEffect::Replaces))
        );
        other.import_settings(&file, &all);
        assert_eq!(other.channels().unwrap().len(), channels);
        assert_eq!(other.personas().unwrap().len(), personas);
    }

    #[test]
    fn global_narrators_travel_alone_and_a_channels_project_narrator_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let brand = app
            .create_project(bardo_domain::ProjectDraft {
                name: "Marca".into(),
                ..Default::default()
            })
            .unwrap();
        let global = app.narrators(None).unwrap().remove(0);
        let own = app
            .create_persona_in(
                Some(brand.id),
                bardo_domain::PersonaDraft {
                    name: "Voz da Marca".into(),
                    ..bardo_domain::PersonaDraft::from(&global.details)
                },
            )
            .unwrap();
        app.create_channel(ChannelDraft {
            name: "Canal".into(),
            default_persona: Some(own.id),
            ..ChannelDraft::default()
        })
        .unwrap();
        let offered = app.settings_to_export();
        let labels: Vec<&str> = offered
            .iter()
            .filter(|choice| matches!(choice.item, SettingsItem::Persona(_)))
            .map(|choice| choice.label.as_str())
            .collect();
        assert!(labels.contains(&global.details.name()));
        assert!(
            !labels.contains(&"Voz da Marca"),
            "a project's narrator is no global one"
        );
        let path = export(&app, &ticked(&offered), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        // An archived project of the same name is no match: one new
        // project takes the channel and its narrator together.
        let archived = other
            .create_project(bardo_domain::ProjectDraft {
                name: "Marca".into(),
                ..Default::default()
            })
            .unwrap();
        other.archive_project(archived.id, false).unwrap();
        let projects_before = other.projects().unwrap().len();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        assert_eq!(other.projects().unwrap().len(), projects_before + 1);

        let channel = other
            .all_channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Canal"))
            .unwrap();
        let narrator = other
            .personas
            .get(channel.details.default_persona().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(narrator.details.name(), "Voz da Marca");
        assert_eq!(
            narrator.owner_project,
            Some(channel.project),
            "it arrives as the channel's project's own"
        );
        assert!(
            !other
                .narrators(None)
                .unwrap()
                .iter()
                .any(|persona| persona.details.same_name("Voz da Marca"))
        );

        // Importing again finds it in the project instead of adding another.
        other.import_settings(&file, &all);
        let named = other
            .all_personas()
            .unwrap()
            .into_iter()
            .filter(|persona| persona.details.same_name("Voz da Marca"))
            .count();
        assert_eq!(named, 1);
    }

    #[test]
    fn a_channels_default_style_travels_by_name_and_only_to_a_copy_that_has_one() {
        use bardo_domain::{LearnedStyleDraft, StyleInUse, StyleSection, StyleSwitches};
        let style = |name: &str| {
            let mut draft = LearnedStyleDraft {
                name: name.into(),
                ..LearnedStyleDraft::default()
            };
            *draft.section_mut(StyleSection::Script) = "Open on a question.".into();
            *draft.section_mut(StyleSection::Music) = "Slow piano.".into();
            draft
        };
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let quiet = app
            .create_learned_style(None, style("Quiet explainer"))
            .unwrap();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Canal".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        app.set_default_style(
            channel.id,
            Some(StyleInUse {
                style: quiet.id,
                switches: StyleSwitches::of(&[StyleSection::Music]),
            }),
        )
        .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());

        let arrived = |other: &mut Bardo| {
            let file = open(other, &path);
            let all = ticked(&other.settings_to_import(&file));
            other.import_settings(&file, &all);
            let channel = other
                .all_channels()
                .unwrap()
                .into_iter()
                .find(|channel| channel.details.same_name("Canal"))
                .unwrap();
            other.styles.channel_style(channel.id).unwrap()
        };

        // No style of that name here: the channel arrives without one.
        let bare = Harness::new();
        assert_eq!(arrived(&mut bare.start()), None);

        // One of that name here: the channel points at it, same sections.
        let target = Harness::new();
        let mut other = target.start();
        let here = other
            .create_learned_style(None, style("quiet explainer"))
            .unwrap();
        assert_eq!(
            arrived(&mut other),
            Some(StyleInUse {
                style: here.id,
                switches: StyleSwitches::of(&[StyleSection::Music]),
            })
        );
    }

    #[test]
    fn the_options_for_highlights_travel_the_channels_last_and_the_named_ones() {
        use bardo_domain::{HighlightFrame, MakingGoal};
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Canal".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let mut last = BatchOptions {
            goal: MakingGoal::Edit,
            ..BatchOptions::default()
        };
        last.options.frame = HighlightFrame::Blur;
        app.highlight_makings
            .save_last_options(app.profile.id, Some(channel.id), &last)
            .unwrap();
        let named = BatchOptions {
            goal: MakingGoal::Render,
            ..BatchOptions::default()
        };
        app.save_option_set("Interviews", &named).unwrap();
        // A name that cannot be one here leaves the others to come.
        app.highlight_makings
            .save_option_set(app.profile.id, " ", &named)
            .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        other
            .save_option_set("interviews", &BatchOptions::default())
            .unwrap();
        other
            .save_option_set("Mine", &BatchOptions::default())
            .unwrap();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let sets = other.option_sets().unwrap();
        assert_eq!(sets.len(), 2, "one of the same name is replaced");
        assert!(sets.iter().any(|set| set.batch == named));
        let arrived = other.all_channels().unwrap().remove(0);
        assert_eq!(
            other
                .highlight_makings
                .last_options(other.profile.id, Some(arrived.id))
                .unwrap(),
            Some(last)
        );
    }

    #[test]
    fn what_the_channels_last_run_ahead_was_asked_travels() {
        use bardo_domain::{ResearchDepth, RunAheadChoices};
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Canal".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let choices = RunAheadChoices {
            research: true,
            depth: ResearchDepth::Quick,
            halt_on_flags: false,
            ..RunAheadChoices::default()
        };
        app.runs_ahead
            .save_last_run_choices(app.profile.id, Some(channel.id), &choices)
            .unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        let arrived = other.all_channels().unwrap().remove(0);
        assert_eq!(
            other
                .runs_ahead
                .last_run_choices(other.profile.id, Some(arrived.id))
                .unwrap(),
            Some(choices)
        );
    }

    #[test]
    fn the_lists_of_words_the_user_changed_travel_and_the_others_stay() {
        use bardo_domain::ContentLanguage::{English, Portuguese};
        let dir = tempfile::tempdir().unwrap();
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        let source = Harness::new();
        let app = source.start();
        app.save_word_list(WordList::Masked, &words(&["darn*", "so to speak"]))
            .unwrap();
        // One left with no words is a change too.
        app.save_word_list(WordList::Fillers(English), &[]).unwrap();
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());

        let target = Harness::new();
        let mut other = target.start();
        other
            .save_word_list(WordList::Fillers(Portuguese), &words(&["né"]))
            .unwrap();
        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);
        for (list, expected) in [
            (WordList::Masked, words(&["darn*", "so to speak"])),
            (WordList::Fillers(English), Vec::new()),
            (WordList::Fillers(Portuguese), words(&["né"])),
        ] {
            assert_eq!(other.word_list(list).unwrap(), expected);
        }
    }

    #[test]
    fn a_channel_arrives_in_its_projects_name_and_one_already_here_keeps_its_project() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = set_up(&source);
        let brand = app
            .create_project(bardo_domain::ProjectDraft {
                name: "Marca".into(),
                ..Default::default()
            })
            .unwrap();
        for name in ["Segundo", "Terceiro"] {
            app.create_channel(ChannelDraft {
                name: name.into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        }
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let mine = other
            .create_project(bardo_domain::ProjectDraft {
                name: "Meu".into(),
                ..Default::default()
            })
            .unwrap();
        other
            .create_channel(ChannelDraft {
                name: "Segundo".into(),
                ..ChannelDraft::default()
            })
            .unwrap();

        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);

        let project_of = |name: &str| {
            let channel = other
                .all_channels()
                .unwrap()
                .into_iter()
                .find(|channel| channel.details.same_name(name))
                .unwrap();
            other
                .projects()
                .unwrap()
                .into_iter()
                .find(|project| project.id == channel.project)
                .unwrap()
        };
        assert_eq!(
            project_of("Arquivos do Espaço").name(),
            "Arquivos do Espaço"
        );
        assert_eq!(project_of("Segundo").id, mine.id);
        // A channel new here arrives in its own project's name, not its own.
        let terceiro = project_of("Terceiro");
        assert_eq!(terceiro.name(), brand.name());
        assert_ne!(terceiro.id, mine.id);
        assert_eq!(other.open_project().unwrap().unwrap().id, mine.id);
    }

    #[test]
    fn channels_of_one_project_stay_together_where_an_archived_one_holds_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = set_up(&source);
        let brand = bardo_domain::ProjectDraft {
            name: "Marca".into(),
            ..Default::default()
        };
        app.create_project(brand.clone()).unwrap();
        for name in ["Segundo", "Terceiro"] {
            app.create_channel(ChannelDraft {
                name: name.into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        }
        let path = export(&app, &ticked(&app.settings_to_export()), dir.path());
        let target = Harness::new();
        let mut other = target.start();
        let archived = other.create_project(brand).unwrap();
        other.archive_project(archived.id, false).unwrap();

        let file = open(&other, &path);
        let all = ticked(&other.settings_to_import(&file));
        other.import_settings(&file, &all);

        let owners: Vec<_> = other
            .all_channels()
            .unwrap()
            .into_iter()
            .filter(|channel| {
                ["Segundo", "Terceiro"]
                    .iter()
                    .any(|name| channel.details.same_name(name))
            })
            .map(|channel| channel.project)
            .collect();
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0], owners[1]);
        assert_ne!(owners[0], archived.id);
    }

    #[test]
    fn a_product_brief_travels_without_its_pictures_and_replaces_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let draft = ProductDraft {
            name: "Caderno".into(),
            kind: ProductKind::Physical,
            description: "Um caderno recarregável.".into(),
            audience: "Estudantes".into(),
            facts: "Folhas recarregáveis\nTamanho A5".into(),
            offer: "20% até sexta".into(),
            link: "example.com/caderno".into(),
            call_to_action: "Garanta o seu".into(),
            ownership: ProductOwnership::Client,
            must_say: "Feito no Brasil".into(),
            never_say: "barato".into(),
        };
        let product = app.create_product(draft.clone()).unwrap();
        app.set_product_archived(product.id, true).unwrap();
        let choices = app.settings_to_export();
        let item = choices
            .iter()
            .find(|choice| choice.label == "Caderno")
            .unwrap();
        assert_eq!(item.item, SettingsItem::Product(0));
        assert_eq!(item.item.group(), SettingsGroup::Products);
        assert!(item.ticked);
        let path = export(&app, &[SettingsItem::Product(0)], dir.path());

        // Here a product of the same name already has a logo.
        let target = Harness::new();
        let mut other = target.start();
        let here = other
            .create_product(ProductDraft {
                name: "caderno".into(),
                description: "Outro.".into(),
                ..ProductDraft::default()
            })
            .unwrap();
        let mut logo = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        logo.extend(256_u32.to_be_bytes());
        logo.extend(128_u32.to_be_bytes());
        logo.extend([8, 6, 0, 0, 0]);
        bardo_domain::ProductRepository::save_logo(
            &*target.db,
            &bardo_domain::ProductLogo {
                product: here.id,
                picture: bardo_domain::ProductPicture::logo(logo).unwrap(),
                confirmed_at: at_seconds(1_792_000_000),
            },
        )
        .unwrap();
        let file = open(&other, &path);
        let choices = other.settings_to_import(&file);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].effect, Some(ItemEffect::Replaces));
        assert_eq!(choices[0].problem, None);
        other.import_settings(&file, &[SettingsItem::Product(0)]);

        let products = other.products().unwrap();
        assert_eq!(products.len(), 1);
        let brought = &products[0];
        assert_eq!(brought.id, here.id);
        assert_eq!(brought.brief, ProductBrief::validate(draft).unwrap());
        assert!(brought.archived);
        assert!(other.product_logo(here.id).unwrap().is_some());
        assert!(other.product_images(here.id).unwrap().is_empty());
    }

    fn ms(millis: u64) -> SystemTime {
        at_millis(millis).unwrap()
    }

    fn caderno() -> ProductDraft {
        ProductDraft {
            name: "Caderno".into(),
            kind: ProductKind::Physical,
            description: "Um caderno recarregável.".into(),
            facts: "Folhas recarregáveis".into(),
            ownership: ProductOwnership::Mine,
            ..ProductDraft::default()
        }
    }

    fn claim_record(text: &str, source: ClaimSource, state: ClaimState) -> ClaimRecord {
        ClaimRecord {
            id: ClaimId::new(),
            text: text.to_owned(),
            kind: ClaimKind::Proof,
            source,
            state,
            flagged: true,
            sensitive_choice: Some(false),
            confirmed_at: (state == ClaimState::Confirmed).then(|| ms(1_800_000_002_000)),
            edited_at: Some(ms(1_800_000_003_000)),
            created_at: ms(1_800_000_001_000),
        }
    }

    fn web() -> ClaimSource {
        ClaimSource::Web {
            url: "https://review.example/caderno".into(),
            title: "Uma resenha".into(),
        }
    }

    /// The source's sheet for `product`: text, a typed claim, a confirmed
    /// and a waiting claim from the web, a rejected one and a page read.
    fn save_full_sheet(h: &Harness, product: bardo_domain::ProductId) -> ProductSheet {
        let restore = |record| Claim::restore(record).unwrap();
        let sheet = ProductSheet::restore(
            product,
            SheetText {
                summary: "Caderno de folhas soltas.".into(),
                category: "Papelaria".into(),
                restricted: Some(RestrictedCategory::Health),
                segments: vec![AudienceSegment {
                    name: "Estudantes".into(),
                    wants: "Organizar".into(),
                    holds_back: "Preço".into(),
                }],
                objections: vec![Objection {
                    objection: "É caro".into(),
                    answer: "Dura anos".into(),
                }],
                alternatives: vec![Alternative {
                    name: "Fichário".into(),
                    differs: "Mais leve".into(),
                }],
                looks: "Capa de couro".into(),
            },
            vec![
                restore(claim_record(
                    "Folhas recarregáveis",
                    ClaimSource::Typed,
                    ClaimState::Confirmed,
                )),
                restore(claim_record("Dura 5 anos", web(), ClaimState::Confirmed)),
                restore(claim_record("Papel 90 g", web(), ClaimState::Found)),
                restore(claim_record(
                    "O melhor do Brasil",
                    web(),
                    ClaimState::Rejected,
                )),
            ],
            vec![SheetSource {
                url: "https://review.example/caderno".into(),
                title: "Uma resenha".into(),
                read_at: ms(1_800_000_004_000),
            }],
            true,
            Some(ms(1_800_000_004_000)),
            ms(1_800_000_005_000),
        );
        bardo_domain::ProductRepository::save_sheet(&*h.db, &sheet).unwrap();
        sheet
    }

    #[test]
    fn a_products_sheet_travels_with_its_brief_and_keeps_each_claims_state() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let product = app.create_product(caderno()).unwrap();
        let sent = save_full_sheet(&source, product.id);
        let path = export(&app, &[SettingsItem::Product(0)], dir.path());

        let target = Harness::new();
        let mut other = target.start();
        let file = open(&other, &path);
        assert!(other.settings_not_read(&file).is_empty());
        let choices = other.settings_to_import(&file);
        assert_eq!(choices[0].effect, Some(ItemEffect::Adds));
        let outcome = other.import_settings(&file, &items(&choices));
        assert_eq!(outcome.brought.len(), 1);

        let brought = &other.products().unwrap()[0];
        let sheet = bardo_domain::ProductRepository::sheet(&*target.db, brought.id)
            .unwrap()
            .unwrap();
        assert_eq!(sheet.text(), sent.text());
        assert!(sheet.restricted_chosen());
        assert_eq!(sheet.sources(), sent.sources());
        assert_eq!(sheet.researched_at, sent.researched_at);
        assert_eq!(sheet.claims().len(), sent.claims().len());
        for (got, was) in sheet.claims().iter().zip(sent.claims()) {
            assert_eq!(
                ClaimRecord {
                    id: was.id,
                    ..got.record()
                },
                was.record()
            );
        }
        // Under their own ids.
        assert!(
            sheet
                .claims()
                .iter()
                .all(|claim| sent.claim(claim.id).is_none())
        );
    }

    #[test]
    fn a_sheet_from_the_file_is_added_to_the_one_here_as_a_run_adds() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let product = app.create_product(caderno()).unwrap();
        save_full_sheet(&source, product.id);
        let path = export(&app, &[SettingsItem::Product(0)], dir.path());

        // Here the same product has a sheet of its own: its summary, and
        // a claim the user rejected that the file holds confirmed.
        let target = Harness::new();
        let mut other = target.start();
        let here = other
            .create_product(ProductDraft {
                name: "caderno".into(),
                ..caderno()
            })
            .unwrap();
        other
            .save_sheet_text(
                here.id,
                SheetText {
                    summary: "O daqui.".into(),
                    ..SheetText::default()
                },
            )
            .unwrap();
        let held = other
            .add_claim(here.id, "Dura 5 anos.", ClaimKind::Proof)
            .unwrap();
        let rejected = held
            .claims()
            .iter()
            .find(|claim| claim.says("Dura 5 anos"))
            .unwrap()
            .id;
        other.reject_claim(here.id, rejected).unwrap();

        let file = open(&other, &path);
        let choices = other.settings_to_import(&file);
        assert_eq!(choices[0].effect, Some(ItemEffect::Replaces));
        other.import_settings(&file, &items(&choices));

        let sheet = bardo_domain::ProductRepository::sheet(&*target.db, here.id)
            .unwrap()
            .unwrap();
        assert_eq!(sheet.text().summary, "O daqui.");
        assert_eq!(sheet.text().category, "Papelaria");
        let states: Vec<_> = sheet
            .claims()
            .iter()
            .map(|claim| (claim.text(), claim.state()))
            .collect();
        assert_eq!(
            states,
            [
                ("Folhas recarregáveis", ClaimState::Confirmed),
                ("Dura 5 anos.", ClaimState::Rejected),
                ("Papel 90 g", ClaimState::Found),
                ("O melhor do Brasil", ClaimState::Rejected),
            ]
        );
        assert_eq!(sheet.sources().len(), 1);
    }

    #[test]
    fn a_product_whose_sheet_is_being_filled_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let source = Harness::new();
        let app = source.start();
        let product = app
            .create_product(ProductDraft {
                description: "Outro texto.".into(),
                ..caderno()
            })
            .unwrap();
        save_full_sheet(&source, product.id);
        let path = export(&app, &[SettingsItem::Product(0)], dir.path());

        let target = Harness::new();
        let mut other = target.start();
        let here = other.create_product(caderno()).unwrap();
        target.text.hold();
        target.answer("not a sheet".to_owned());
        let job = other
            .write_sheet_from_brief(here.id, crate::BudgetConsent::Ask)
            .unwrap();
        let file = open(&other, &path);
        let outcome = other.import_settings(&file, &[SettingsItem::Product(0)]);
        assert!(outcome.brought.is_empty());
        assert_eq!(outcome.failed[0].1, Text::SheetBusy);
        assert_eq!(
            other.products().unwrap()[0].brief.description(),
            "Um caderno recarregável."
        );
        target.text.let_go();
        crate::scenes::tests::wait_done(&other, job);
    }

    #[test]
    fn a_sheet_this_copy_cannot_read_is_listed_and_the_brief_still_comes_in() {
        let sheet = |kind: &str| {
            serde_json::json!({
                "summary": "Resumo",
                "claims": [{"text": "Dura", "kind": kind, "source": "typed",
                            "state": "confirmed", "confirmed_at_ms": 1}],
            })
        };
        let json = serde_json::json!({
            "products": [
                {"name": "Novo", "kind": "service", "description": "x", "ownership": "mine",
                 "sheet": sheet("rumor")},
                {"name": "Ok", "kind": "service", "description": "x", "ownership": "mine",
                 "sheet": sheet("proof")},
                {"name": "Antigo", "kind": "service", "description": "x", "ownership": "mine"},
                // A time past what the clock holds, and more claims than a
                // file's sheet may hold: neither is read, and nothing panics.
                {"name": "Tempo", "kind": "service", "description": "x", "ownership": "mine",
                 "sheet": {"claims": [{"text": "Dura", "kind": "proof", "source": "web",
                                       "state": "found", "created_at_ms": u64::MAX}]}},
                {"name": "Muitas", "kind": "service", "description": "x", "ownership": "mine",
                 "sheet": {"claims": (0..=MAX_CARRIED_CLAIMS).map(|n| serde_json::json!({
                     "text": format!("Afirmação {n}"), "kind": "proof", "source": "web",
                     "state": "rejected"})).collect::<Vec<_>>()}},
            ],
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        assert_eq!(
            app.settings_not_read(&file),
            [
                "the sheet of Novo",
                "the sheet of Tempo",
                "the sheet of Muitas"
            ]
        );
        let choices = app.settings_to_import(&file);
        assert!(choices.iter().all(|choice| choice.problem.is_none()));
        let outcome = app.import_settings(&file, &items(&choices));
        assert_eq!(outcome.brought.len(), 5);
        let sheet_of = |name: &str| {
            let product = app
                .products()
                .unwrap()
                .into_iter()
                .find(|product| product.brief.name() == name)
                .unwrap();
            bardo_domain::ProductRepository::sheet(&*h.db, product.id).unwrap()
        };
        assert!(sheet_of("Novo").is_none());
        assert!(sheet_of("Antigo").is_none());
        assert!(sheet_of("Tempo").is_none());
        assert!(sheet_of("Muitas").is_none());
        // The file is sealed under the user's password, so what it says the
        // user typed and confirmed is taken as theirs.
        let ok = sheet_of("Ok").unwrap();
        assert_eq!(ok.text().summary, "Resumo");
        assert_eq!(ok.claims()[0].state(), ClaimState::Confirmed);
        assert_eq!(*ok.claims()[0].source(), ClaimSource::Typed);
    }

    #[test]
    fn a_product_this_copy_cannot_read_is_listed_not_brought() {
        let json = serde_json::json!({
            "products": [
                {"name": "Novo", "kind": "hologram", "description": "x", "ownership": "mine"},
                {"name": "Sem descrição", "kind": "idea", "ownership": "mine"},
                {"name": "Sem tipo", "description": "x"},
                {"name": "Ok", "kind": "service", "description": "x", "ownership": "client"},
            ],
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let problems: Vec<_> = choices.iter().map(|choice| choice.problem).collect();
        let unreadable = Some(ItemProblem::NotReadable);
        assert_eq!(problems, [unreadable, unreadable, unreadable, None]);
        assert!(choices[..3].iter().all(|choice| !choice.ticked));

        let outcome = app.import_settings(&file, &items(&choices));
        assert_eq!(outcome.brought.len(), 1);
        let products = app.products().unwrap();
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].brief.name(), "Ok");
        assert_eq!(products[0].brief.kind(), ProductKind::Service);
    }

    #[test]
    fn nothing_ticked_writes_no_file() {
        let h = Harness::new();
        let app = h.start();
        let error = app
            .export_settings(&[], password(), PathBuf::from("x"))
            .err()
            .unwrap();
        assert_eq!(error.message(), Text::SettingsFileNothingTicked);
    }

    #[test]
    fn a_wrong_password_says_so_and_brings_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let h = Harness::new();
        let app = set_up(&h);
        let path = export(&app, &[SettingsItem::Preferences], dir.path());
        let error = app
            .open_settings_file(path.clone(), SettingsPassword::typed("wrong horse!"))
            .run()
            .err()
            .unwrap();
        assert_eq!(error.message(), Text::SettingsFileWrongPassword);
        assert_eq!(
            inspect_settings_file(&path).unwrap().bardo_version,
            env!("CARGO_PKG_VERSION")
        );
    }

    #[test]
    fn values_a_newer_bardo_wrote_are_listed_not_brought() {
        let json = serde_json::json!({
            "keys": [{"provider": "claude", "key": "sk-ant-api03-from-a-file-0001"}],
            "channels": [{
                "name": "Do Futuro",
                "language": "tlh",
                "country": "US",
            }],
            "playlists": [],
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let future = choices
            .iter()
            .find(|choice| choice.item == SettingsItem::Channel(0))
            .unwrap();
        assert_eq!(future.problem, Some(ItemProblem::NotReadable));
        assert!(!future.ticked);
        assert_eq!(app.settings_not_read(&file), ["playlists"]);
        let outcome = app.import_settings(&file, &items(&choices));
        assert_eq!(outcome.brought.len(), 1, "the key still comes");
        assert!(
            !app.channels()
                .unwrap()
                .iter()
                .any(|channel| channel.details.same_name("Do Futuro"))
        );
    }

    #[test]
    fn a_channel_whose_text_model_nobody_offers_is_listed_not_brought() {
        let json = serde_json::json!({
            "channels": [{
                "name": "Arquivos do Espaço",
                "language": "pt",
                "country": "BR",
                "text_model": {"provider": "openai", "model": "gpt-9"},
            }],
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let channel = choices
            .iter()
            .find(|choice| choice.item == SettingsItem::Channel(0))
            .unwrap();
        assert_eq!(channel.problem, Some(ItemProblem::ModelNotOffered));
        assert!(!channel.ticked);
    }

    #[test]
    fn a_channels_checker_travels_and_one_nobody_offers_is_left_out() {
        use bardo_domain::Checker;
        let file = |checker: &str| {
            let json = serde_json::json!({
                "channels": [{
                    "name": "Arquivos do Espaço",
                    "language": "pt",
                    "country": "BR",
                    "checker": checker,
                }],
            });
            let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
            open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap()
        };
        let brought = |checker: &str| {
            let h = Harness::new();
            let mut app = h.start();
            let file = file(checker);
            let choices = app.settings_to_import(&file);
            app.import_settings(&file, &items(&choices));
            app.channels()
                .unwrap()
                .into_iter()
                .find(|channel| channel.details.same_name("Arquivos do Espaço"))
                .expect("the channel comes in whatever its checker is")
                .details
                .checker()
                .cloned()
        };
        assert_eq!(brought("writer"), Some(Checker::SameAsWriter));
        let sol =
            bardo_domain::TextModelRef::new(bardo_domain::TextProvider::OpenAi, "gpt-6.2-sol")
                .unwrap();
        assert_eq!(brought("openai:gpt-6.2-sol"), Some(Checker::Model(sol)));
        assert_eq!(brought("openai:gpt-9"), None);
        assert_eq!(brought("nobody knows"), None);
    }

    #[test]
    fn a_channel_from_a_file_made_before_its_model_was_retired_brings_the_replacement() {
        let mut h = Harness::new();
        h.more_clips
            .push(std::sync::Arc::new(bardo_ai::GoogleClips::new()));
        let json = serde_json::json!({
            "channels": [{
                "name": "Arquivos do Espaço",
                "language": "pt",
                "country": "BR",
                "clip_model": {"provider": "gemini", "model": "veo-3.1-fast-generate-preview/1080p"},
            }],
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let channel = choices
            .iter()
            .find(|choice| choice.item == SettingsItem::Channel(0))
            .unwrap();
        assert_eq!(channel.problem, None, "the retired model is not a problem");
        app.import_settings(&file, &items(&choices));
        let saved = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| channel.details.same_name("Arquivos do Espaço"))
            .unwrap();
        assert_eq!(
            saved.details.clip_model().map(ClipModelRef::model),
            Some("gemini-omni-1.2-flash/1080p")
        );
    }

    #[test]
    fn who_does_the_ai_work_travels_with_the_key_it_needs() {
        use bardo_domain::{ResearchProvider, TextProvider};
        let h = Harness::new();
        let mut from = h.start();
        from.save_provider_key(Provider::OpenAi, "sk-proj-test-key-0001")
            .unwrap();
        from.set_text_provider(TextProvider::OpenAi).unwrap();
        from.set_text_model("gpt-6.3-astra").unwrap();
        from.set_research_provider(ResearchProvider::OpenAi)
            .unwrap();
        from.set_transcription_provider(bardo_domain::TranscriptionProvider::Google)
            .unwrap();
        from.set_video_analysis_provider(bardo_domain::VideoAnalysisProvider::OpenAi)
            .unwrap();
        from.set_narration_model(bardo_domain::NarrationModel::V4)
            .unwrap();
        from.set_models_per_video(false).unwrap();
        let google = bardo_domain::Checker::Model(
            bardo_domain::TextModelRef::new(TextProvider::Google, "gemini-4-neon").unwrap(),
        );
        from.set_checker(google.clone()).unwrap();
        from.set_scene_writing(google.model().cloned()).unwrap();

        // The key comes in with the preferences: the choice follows it.
        let other = Harness::new();
        let mut to = other.start();
        carry(&from, &mut to);
        let choice = to.ai_choice();
        assert_eq!(choice.text, TextProvider::OpenAi);
        assert_eq!(choice.main_model(), "gpt-6.3-astra");
        assert_eq!(choice.research, ResearchProvider::OpenAi);
        assert_eq!(
            choice.transcription,
            bardo_domain::TranscriptionProvider::Google
        );
        assert_eq!(
            choice.video_analysis,
            bardo_domain::VideoAnalysisProvider::OpenAi
        );
        assert_eq!(choice.narration, bardo_domain::NarrationModel::V4);
        assert!(!to.models_per_video());
        assert_eq!(choice.checker, google);
        assert_eq!(choice.scene_writing.as_ref(), google.model());

        // Without the key, the choice here stays as it was.
        let third = Harness::new();
        let mut bare = third.start();
        carry_only(&from, &mut bare, |item| {
            !matches!(item, SettingsItem::Key(Provider::OpenAi))
        });
        let choice = bare.ai_choice();
        assert_eq!(choice.text, TextProvider::Claude);
        assert_eq!(choice.research, ResearchProvider::Claude);
        assert_eq!(
            choice.video_analysis,
            bardo_domain::VideoAnalysisProvider::Google
        );
    }

    #[test]
    fn a_decision_engine_this_copy_lacks_keeps_its_own() {
        let json = serde_json::json!({
            "preferences": {"chat_placement": "floating", "decision_engine": "retired"},
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let outcome = app.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(app.chat_placement(), ChatPlacement::Floating);
        assert_eq!(app.decision_engine(), DecisionEngineId::Jev);
    }

    #[test]
    fn a_file_from_before_styles_changes_neither_the_style_nor_the_scenes_view() {
        for layout in ["studio", "workspace"] {
            let json = serde_json::json!({
                "preferences": {"layout": layout, "theme": "fixed:slate"},
            });
            let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
            let h = Harness::new();
            let mut app = h.start();
            app.set_scenes_view(ScenesView::Gallery).unwrap();
            let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
            let choices = app.settings_to_import(&file);
            let outcome = app.import_settings(&file, &items(&choices));
            assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
            assert_eq!(app.ui_theme(), UiThemePreference::fixed(UiTheme::Slate));
            assert_eq!(app.ui_style(), UiStyle::default(), "{layout}");
            assert_eq!(app.scenes_view(), ScenesView::Gallery, "{layout}");
        }
    }

    #[test]
    fn a_style_or_a_scenes_view_this_copy_lacks_keeps_its_own() {
        let json = serde_json::json!({
            "preferences": {"style": "mural", "scenes_view": "script"},
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        app.set_scenes_view(ScenesView::Table).unwrap();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let outcome = app.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(app.ui_style(), UiStyle::default());
        assert_eq!(app.scenes_view(), ScenesView::Table);
    }

    /// Issue #406: a file that names Caderno and the reading view
    /// brings both.
    #[test]
    fn a_file_s_caderno_and_reading_view_are_taken() {
        let json = serde_json::json!({
            "preferences": {"style": "caderno", "scenes_view": "reading"},
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let outcome = app.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(app.ui_style(), UiStyle::Caderno);
        assert_eq!(app.scenes_view(), ScenesView::Reading);
    }

    /// Issue #405: a file that names Palco brings it.
    #[test]
    fn a_file_s_interface_style_is_taken() {
        let json = serde_json::json!({ "preferences": {"style": "palco"} });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let outcome = app.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(app.ui_style(), UiStyle::Palco);
    }

    /// Issue #404: the four Appearance choices and the theme's mode
    /// survive an export and an import into another copy.
    #[test]
    fn the_appearance_choices_survive_an_export_and_an_import() {
        let dir = tempfile::tempdir().unwrap();
        let h = Harness::new();
        let mut app = h.start();
        let theme = UiThemePreference::follow_system(UiTheme::Sand, UiTheme::Slate)
            .with_mode(ModeChoice::Light);
        app.set_ui_theme(theme).unwrap();
        app.set_ui_accent(Accent::Color(ProjectColor::Violet))
            .unwrap();
        app.set_ui_density(Density::Spacious).unwrap();
        app.set_ui_size(InterfaceSize::Largest).unwrap();
        app.set_ui_sidebar(SidebarMode::Collapsed).unwrap();
        app.set_start_screen(StartScreen::LastVideo).unwrap();
        let path = export(&app, &[SettingsItem::Preferences], dir.path());
        let file = open(&app, &path);
        let json = serde_json::to_value(file.contents.preferences.as_ref().unwrap()).unwrap();
        assert_eq!(json["theme"], "light:sand:slate");
        assert_eq!(json["accent"], "violet");
        assert_eq!(json["density"], "spacious");
        assert_eq!(json["size"], "125");
        assert_eq!(json["sidebar"], "collapsed");
        assert_eq!(json["start_screen"], "last-video");

        let other_home = Harness::new();
        let mut other = other_home.start();
        let file = open(&other, &path);
        let choices = other.settings_to_import(&file);
        let outcome = other.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(other.ui_theme(), theme);
        assert_eq!(other.ui_accent(), Accent::Color(ProjectColor::Violet));
        assert_eq!(other.ui_density(), Density::Spacious);
        assert_eq!(other.ui_size(), InterfaceSize::Largest);
        assert_eq!(other.ui_sidebar(), SidebarMode::Collapsed);
        assert_eq!(other.start_screen(), StartScreen::LastVideo);
    }

    /// A file from before this slice has no key for the new choices and a
    /// theme in either older form: the theme comes in intact and the
    /// choices keep what this copy had.
    #[test]
    fn a_file_from_before_the_appearance_choices_imports_with_its_theme_intact() {
        for (stored, expected) in [
            ("fixed:brass", UiThemePreference::fixed(UiTheme::Brass)),
            (
                "system:sand:black-gold",
                UiThemePreference::follow_system(UiTheme::Sand, UiTheme::BlackGold),
            ),
        ] {
            let json = serde_json::json!({"preferences": {"theme": stored}});
            let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
            let h = Harness::new();
            let mut app = h.start();
            app.set_ui_accent(Accent::Project).unwrap();
            app.set_ui_density(Density::Compact).unwrap();
            app.set_ui_size(InterfaceSize::Smaller).unwrap();
            app.set_ui_sidebar(SidebarMode::Whole).unwrap();
            app.set_start_screen(StartScreen::LastVideo).unwrap();
            let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
            let choices = app.settings_to_import(&file);
            let outcome = app.import_settings(&file, &items(&choices));
            assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
            assert_eq!(app.ui_theme(), expected, "{stored}");
            assert_eq!(app.ui_accent(), Accent::Project);
            assert_eq!(app.ui_density(), Density::Compact);
            assert_eq!(app.ui_size(), InterfaceSize::Smaller);
            assert_eq!(app.ui_sidebar(), SidebarMode::Whole);
            assert_eq!(app.start_screen(), StartScreen::LastVideo);
        }
    }

    /// A value a newer Bardo wrote and this copy does not know keeps the
    /// current one, choice by choice.
    #[test]
    fn an_appearance_choice_this_copy_lacks_keeps_its_own() {
        let json = serde_json::json!({
            "preferences": {
                "theme": "dusk:paper:graphite",
                "accent": "magenta",
                "density": "tiny",
                "size": "95",
                "sidebar": "right",
                "start_screen": "costs",
            },
        });
        let bytes = seal_cheaply(json.to_string().as_bytes(), &password());
        let h = Harness::new();
        let mut app = h.start();
        let theme = UiThemePreference::fixed(UiTheme::Sand);
        app.set_ui_theme(theme).unwrap();
        app.set_ui_accent(Accent::Color(ProjectColor::Lime))
            .unwrap();
        app.set_ui_density(Density::Compact).unwrap();
        app.set_ui_size(InterfaceSize::Larger).unwrap();
        app.set_ui_sidebar(SidebarMode::Whole).unwrap();
        app.set_start_screen(StartScreen::LastVideo).unwrap();
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        let choices = app.settings_to_import(&file);
        let outcome = app.import_settings(&file, &items(&choices));
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
        assert_eq!(app.ui_theme(), theme);
        assert_eq!(app.ui_accent(), Accent::Color(ProjectColor::Lime));
        assert_eq!(app.ui_density(), Density::Compact);
        assert_eq!(app.ui_size(), InterfaceSize::Larger);
        assert_eq!(app.ui_sidebar(), SidebarMode::Whole);
        assert_eq!(app.start_screen(), StartScreen::LastVideo);
    }

    #[test]
    fn the_file_writes_the_style_and_the_scenes_view_and_no_layout() {
        let dir = tempfile::tempdir().unwrap();
        let h = Harness::new();
        let mut app = h.start();
        app.set_scenes_view(ScenesView::Table).unwrap();
        let path = export(&app, &[SettingsItem::Preferences], dir.path());
        let file = open(&app, &path);
        let json = serde_json::to_value(file.contents.preferences.as_ref().unwrap()).unwrap();
        assert_eq!(json["style"], app.ui_style().code());
        assert_eq!(json["scenes_view"], "table");
        assert!(json.get("layout").is_none());
    }

    #[test]
    fn a_file_name_says_when_it_was_made() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_257_000);
        assert_eq!(
            settings_file_name(at),
            "bardo-settings-20261017-171000.bardo-settings"
        );
    }

    #[test]
    fn unknown_parts_and_fields_are_kept_apart_not_failed() {
        let json = br#"{
            "keys": [{"provider": "claude", "key": "sk-ant-0123456789", "added_later": 1}],
            "playlists": [{"name": "Lo-fi"}]
        }"#;
        let bytes = seal_cheaply(json, &password());
        let file = open_bytes(&bytes, &password(), PathBuf::from("x")).unwrap();
        assert_eq!(file.contents.keys.len(), 1);
        assert_eq!(
            file.contents.unknown.keys().collect::<Vec<_>>(),
            ["playlists"]
        );
    }

    #[test]
    fn contents_that_are_not_bardos_read_as_damage() {
        let bytes = seal_cheaply(b"not json", &password());
        assert!(matches!(
            open_bytes(&bytes, &password(), PathBuf::from("x")),
            Err(SettingsTransferError::File(
                SettingsFileError::WrongPasswordOrDamaged
            ))
        ));
    }

    #[test]
    fn writing_leaves_no_half_file() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("settings.bardo-settings");
        write_file(&to, b"one").unwrap();
        write_file(&to, b"two").unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"two");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(write_file(&dir.path().join("missing/x"), b"x").is_err());
    }
}
