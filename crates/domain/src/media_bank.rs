//! Media banks and a dossier's media pool (#440, docs/spec/dossier.md
//! *Media banks*, *The fetcher*, *Searching*, *Choosing*, *Credit text
//! from banks*, *Media from research pages, and from networks*; ADR-0056
//! points 1, 3 and 4).
//!
//! A **media bank** is a searchable collection of pictures and footage
//! with a licence per result. Every bank sits behind the [`MediaBank`]
//! port; its adapter (in `bardo-banks`) speaks the bank's protocol through
//! one fetcher. What a search brings back is sifted here ([`sift`]): a
//! result under a licence Bardo refuses or does not know, one pointing at
//! a social network, one whose files sit on a host its bank does not use,
//! and one the pool already holds are left out, and counted.
//!
//! What is kept becomes a [`MediaCandidate`] of the video's **media
//! pool**, *waiting* until the user approves or rejects it. Approving one
//! downloads its file (the media download job) into a found asset with
//! its licence record (#439); a rejected one stays rejected across
//! searches.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime};

use zeroize::Zeroize;

use crate::{
    BankDescription, CandidateReview, CustomBankId, LicenceCode, LicenceReading, MediaAssetId,
    ProfileId, RepositoryError, Stop, VideoProjectId, Warning, pick_licence,
};

uuid_id!(
    /// Identifies one candidate of a media pool.
    CandidateId
);

/// The most results a search takes per term and bank.
pub const RESULTS_PER_TERM: u32 = 20;

/// The most characters of a credit field (an author, a title) Bardo keeps.
pub const CREDIT_FIELD_MAX: usize = 120;

/// How long a thumbnail stays in the cache on the computer.
pub const THUMBNAIL_CACHE_DAYS: u64 = 7;

/// The long side of a thumbnail as Bardo encodes it again, in pixels.
pub const THUMBNAIL_SIDE: u32 = 512;

/// The long side of a preview as Bardo encodes it again, in pixels.
pub const PREVIEW_SIDE: u32 = 1280;

/// The most bytes a fetch may bring, by what it is.
pub mod fetch_limits {
    /// A downloaded picture.
    pub const PICTURE: u64 = 50 * 1024 * 1024;
    /// Downloaded footage.
    pub const FOOTAGE: u64 = 2 * 1024 * 1024 * 1024;
    /// A search response (or any answer read as JSON).
    pub const SEARCH: u64 = 1024 * 1024;
    /// A thumbnail or a preview's picture, before Bardo encodes it again.
    pub const THUMBNAIL: u64 = 2 * 1024 * 1024;
    /// A preview's picture, before Bardo encodes it again.
    pub const PREVIEW: u64 = 8 * 1024 * 1024;
}

/// A built-in media bank, with its own adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BankCode {
    Commons,
    Openverse,
    Nasa,
    Pexels,
    Pixabay,
    /// A bank a profile described in a file (#443): what it is lives in
    /// its [`crate::BankDescription`], which the app looks up by its id.
    Custom(CustomBankId),
}

/// The prefix of a custom bank's code: `custom-` and its id.
pub const CUSTOM_BANK_PREFIX: &str = "custom-";

/// Whether a bank needs a key the user saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyNeed {
    None,
    Required,
}

impl BankCode {
    /// In the order Settings › Media banks lists them.
    pub const ALL: [BankCode; 5] = [
        BankCode::Commons,
        BankCode::Openverse,
        BankCode::Nasa,
        BankCode::Pexels,
        BankCode::Pixabay,
    ];

    /// Stable identifier for storage, licence records and credential
    /// names. Never change one. A custom bank's is `custom-` and its id.
    pub fn code(self) -> Cow<'static, str> {
        match self {
            BankCode::Commons => "wikimedia-commons".into(),
            BankCode::Openverse => "openverse".into(),
            BankCode::Nasa => "nasa".into(),
            BankCode::Pexels => "pexels".into(),
            BankCode::Pixabay => "pixabay".into(),
            BankCode::Custom(id) => format!("{CUSTOM_BANK_PREFIX}{id}").into(),
        }
    }

    /// The custom bank's id, for a custom bank.
    pub fn custom(self) -> Option<CustomBankId> {
        match self {
            BankCode::Custom(id) => Some(id),
            _ => None,
        }
    }

    /// A built-in bank's own name, the same in every language. A custom
    /// bank's name is its description's: this says only *Custom bank*,
    /// for where the description is gone.
    pub fn name(self) -> &'static str {
        match self {
            BankCode::Custom(_) => "Custom bank",
            BankCode::Commons => "Wikimedia Commons",
            BankCode::Openverse => "Openverse",
            BankCode::Nasa => "NASA Image and Video Library",
            BankCode::Pexels => "Pexels",
            BankCode::Pixabay => "Pixabay",
        }
    }

    /// What it offers.
    pub fn kinds(self) -> &'static [FoundKind] {
        match self {
            BankCode::Openverse => &[FoundKind::Picture],
            _ => &[FoundKind::Picture, FoundKind::Footage],
        }
    }

    /// Whether a built-in bank needs a key; a custom bank's description
    /// says whether it does, so this says none.
    pub fn key(self) -> KeyNeed {
        match self {
            BankCode::Pexels | BankCode::Pixabay => KeyNeed::Required,
            BankCode::Commons | BankCode::Openverse | BankCode::Nasa | BankCode::Custom(_) => {
                KeyNeed::None
            }
        }
    }

    /// A built-in bank's home page, shown where its results appear (a
    /// custom bank's is in its description).
    pub fn home(self) -> &'static str {
        match self {
            BankCode::Custom(_) => "",
            BankCode::Commons => "https://commons.wikimedia.org/",
            BankCode::Openverse => "https://openverse.org/",
            BankCode::Nasa => "https://images.nasa.gov/",
            BankCode::Pexels => "https://www.pexels.com/",
            BankCode::Pixabay => "https://pixabay.com/",
        }
    }

    /// Where the user gets a key, for a bank that needs one.
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            BankCode::Pexels => Some("https://www.pexels.com/api/"),
            BankCode::Pixabay => Some("https://pixabay.com/api/docs/"),
            _ => None,
        }
    }

    /// The licences its results may come under, as Settings lists them.
    pub fn licences(self) -> &'static str {
        match self {
            BankCode::Commons | BankCode::Openverse => "public domain, CC0, CC BY, CC BY-SA",
            BankCode::Nasa => "US federal government work",
            BankCode::Pexels => "Pexels licence",
            BankCode::Pixabay => "Pixabay content licence",
            BankCode::Custom(_) => "",
        }
    }

    /// The hosts its files, thumbnails and previews are fetched from, and
    /// its search host: a result with an address to fetch on any other
    /// host is left out, and a redirect to one is refused. A host matches
    /// itself and nothing else.
    pub fn hosts(self) -> &'static [&'static str] {
        match self {
            BankCode::Commons => &[
                "commons.wikimedia.org",
                "upload.wikimedia.org",
                "thumb.wikimedia.org",
            ],
            // Openverse indexes other collections; only Flickr's and
            // Commons's file hosts are allowed, and the thumbnails Openverse
            // serves itself.
            BankCode::Openverse => &[
                "api.openverse.org",
                "live.staticflickr.com",
                "upload.wikimedia.org",
            ],
            BankCode::Nasa => &["images-api.nasa.gov", "images-assets.nasa.gov"],
            BankCode::Pexels => &[
                "api.pexels.com",
                "images.pexels.com",
                "videos.pexels.com",
                // The file host Pexels names for some footage.
                "player.vimeo.com",
                "vod-progressive.akamaized.net",
            ],
            BankCode::Pixabay => &["pixabay.com", "cdn.pixabay.com"],
            // A custom bank's hosts are its description's.
            BankCode::Custom(_) => &[],
        }
    }

    /// Whether a fetch of `address` may go to its host.
    pub fn allows(self, address: &str) -> bool {
        host_of(address).is_some_and(|host| self.hosts().contains(&host.as_str()))
    }
}

impl fmt::Display for BankCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown media bank: {0}")]
pub struct UnknownBank(pub String);

impl FromStr for BankCode {
    type Err = UnknownBank;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Some(id) = s.strip_prefix(CUSTOM_BANK_PREFIX) {
            return uuid::Uuid::parse_str(id)
                .ok()
                .filter(|uuid| uuid.hyphenated().to_string() == id)
                .map(|uuid| BankCode::Custom(CustomBankId::from(uuid)))
                .ok_or_else(|| UnknownBank(s.to_owned()));
        }
        BankCode::ALL
            .into_iter()
            .find(|bank| bank.code() == s)
            .ok_or_else(|| UnknownBank(s.to_owned()))
    }
}

/// What a result is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FoundKind {
    Picture,
    Footage,
}

impl FoundKind {
    pub const ALL: [FoundKind; 2] = [FoundKind::Picture, FoundKind::Footage];

    pub fn code(self) -> &'static str {
        match self {
            FoundKind::Picture => "picture",
            FoundKind::Footage => "footage",
        }
    }

    pub fn from_code(code: &str) -> Option<FoundKind> {
        FoundKind::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// The most bytes its file may have.
    pub fn size_limit(self) -> u64 {
        match self {
            FoundKind::Picture => fetch_limits::PICTURE,
            FoundKind::Footage => fetch_limits::FOOTAGE,
        }
    }
}

/// The shape a search asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Landscape,
    Portrait,
}

/// One search of one bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    pub term: String,
    pub kinds: Vec<FoundKind>,
    /// From 1.
    pub page: u32,
    /// At most [`RESULTS_PER_TERM`].
    pub per_page: u32,
    pub orientation: Option<Orientation>,
}

impl SearchQuery {
    /// The first page of `term`, of every kind the bank offers.
    pub fn first(term: &str, bank: BankCode) -> Self {
        Self {
            term: term.trim().to_owned(),
            kinds: bank.kinds().to_vec(),
            page: 1,
            per_page: RESULTS_PER_TERM,
            orientation: None,
        }
    }
}

/// One result as a bank's adapter read it, before Bardo sifts it.
#[derive(Debug, Clone, PartialEq)]
pub struct BankResult {
    pub bank: BankCode,
    /// The result's id in the bank.
    pub id: String,
    pub kind: FoundKind,
    /// The result's page, opened in the browser.
    pub page: String,
    /// Where its file is fetched from (for NASA, its list of files).
    pub file: String,
    pub thumbnail: String,
    /// A larger picture to preview it, if the bank has one.
    pub preview: Option<String>,
    /// As the bank gave them: cleaned by [`sift`].
    pub title: String,
    pub author: String,
    pub author_page: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Footage's length.
    pub seconds: Option<f64>,
    /// Every licence the result states, as Bardo reads it.
    pub stated: Vec<LicenceReading>,
    /// The bank's licence metadata, as it came.
    pub raw_licence: String,
    /// Addresses the bank names as where the file came from.
    pub origins: Vec<String>,
    /// Restrictions the bank states (Commons's personality rights or
    /// trademark notices), as its own words.
    pub restrictions: Vec<String>,
}

/// Where a candidate's files are, for the adapter to fetch them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateFiles {
    pub kind: FoundKind,
    pub file: String,
    pub thumbnail: String,
    pub preview: Option<String>,
}

/// A file format a found file may have, read from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Jpeg,
    Png,
    Webp,
    /// MP4 and MOV (ISO base media).
    Mp4,
    /// WebM and Matroska.
    Webm,
    Ogg,
}

impl FileFormat {
    pub fn kind(self) -> FoundKind {
        match self {
            FileFormat::Jpeg | FileFormat::Png | FileFormat::Webp => FoundKind::Picture,
            FileFormat::Mp4 | FileFormat::Webm | FileFormat::Ogg => FoundKind::Footage,
        }
    }

    /// The extension a downloaded file is named with.
    pub fn extension(self) -> &'static str {
        match self {
            FileFormat::Jpeg => "jpg",
            FileFormat::Png => "png",
            FileFormat::Webp => "webp",
            FileFormat::Mp4 => "mp4",
            FileFormat::Webm => "webm",
            FileFormat::Ogg => "ogv",
        }
    }

    /// The one demuxer ffmpeg reads it with.
    pub fn demuxer(self) -> &'static str {
        match self {
            FileFormat::Jpeg => "jpeg_pipe",
            FileFormat::Png => "png_pipe",
            FileFormat::Webp => "webp_pipe",
            FileFormat::Mp4 => "mov",
            FileFormat::Webm => "matroska",
            FileFormat::Ogg => "ogg",
        }
    }

    /// The format of a file from its first bytes (at least 12 of them):
    /// JPEG, PNG and WebP pictures, and MP4, MOV, WebM and Ogg footage.
    /// Anything else (SVG, PDF, TIFF, GIF, HTML…) is none.
    pub fn sniff(head: &[u8]) -> Option<FileFormat> {
        if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(FileFormat::Jpeg);
        }
        if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(FileFormat::Png);
        }
        if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
            return Some(FileFormat::Webp);
        }
        if head.len() >= 12 && &head[4..8] == b"ftyp" {
            return Some(FileFormat::Mp4);
        }
        // QuickTime files from before `ftyp`: the first atom is one of
        // these.
        if head.len() >= 8 && matches!(&head[4..8], b"moov" | b"mdat" | b"wide" | b"free") {
            return Some(FileFormat::Mp4);
        }
        if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            return Some(FileFormat::Webm);
        }
        if head.starts_with(b"OggS") {
            return Some(FileFormat::Ogg);
        }
        None
    }
}

/// What a finished download wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub size: u64,
    /// SHA-256 in lowercase hex.
    pub checksum: String,
    pub format: FileFormat,
}

/// Why the fetcher refused a request or an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchRefusal {
    /// Not an `https` address.
    NotHttps,
    /// An IP address in place of a name.
    IpLiteral,
    /// The name resolves to a loopback, private, link-local or otherwise
    /// non-public address.
    NotPublic,
    /// A host the bank does not use.
    Host,
    /// A redirect to a host the bank does not use, or too many of them.
    Redirect,
    /// Larger than the limit for what it is.
    TooLarge,
    /// Not one of the formats Bardo reads (read from the bytes).
    Format,
}

/// Why a bank could not answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BankError {
    /// The bank needs a key and none is saved.
    #[error("the bank needs a key")]
    NoKey,
    /// The bank refused the key.
    #[error("the bank refused the key")]
    KeyRefused,
    /// The bank's limit of requests is reached.
    #[error("the bank's limit of requests is reached")]
    Limit { wait: Option<Duration> },
    #[error("the bank could not be reached: {0}")]
    Unreachable(String),
    #[error("the fetcher refused it: {0:?}")]
    Refused(FetchRefusal),
    /// An answer the adapter cannot read, or an error status.
    #[error("the bank's answer cannot be read: {0}")]
    Answer(String),
    /// The result is gone from the bank.
    #[error("the bank no longer has it")]
    Gone,
    #[error("stopped")]
    Stopped,
    /// Writing the file on the computer failed.
    #[error("the file could not be written: {0}")]
    Write(String),
}

/// A media bank's key (Pexels, Pixabay), kept in Windows Credential
/// Manager like every key. `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct BankKey(String);

/// Why typed text is not a usable bank key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BankKeyError {
    #[error("the key is empty")]
    Required,
    #[error("the key is too short")]
    TooShort,
    #[error("the key is too long")]
    TooLong,
    #[error("the key has characters keys never have")]
    Characters,
}

impl BankKey {
    pub const MIN: usize = 8;
    pub const MAX: usize = 200;

    /// Takes typed text as a key, spaces around it trimmed.
    pub fn parse(text: &str) -> Result<Self, BankKeyError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(BankKeyError::Required);
        }
        if !text.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(BankKeyError::Characters);
        }
        if text.len() < Self::MIN {
            return Err(BankKeyError::TooShort);
        }
        if text.len() > Self::MAX {
            return Err(BankKeyError::TooLong);
        }
        Ok(Self(text.to_owned()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for BankKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for BankKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BankKey(…)")
    }
}

/// A media bank, behind its adapter. Every request goes through the
/// fetcher, so the adapter's own rules (limits, caching, User-Agent) and
/// the fetcher's (addresses, sizes, formats) hold for every call.
pub trait MediaBank: Send + Sync {
    fn code(&self) -> BankCode;

    /// The results of `query`, as the bank gives them: unsifted.
    fn search(
        &self,
        query: &SearchQuery,
        key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError>;

    /// Result `id` of `kind` as the bank gives it now, or `None` when the
    /// bank no longer offers it. Free: the re-check of a found asset's page
    /// before publishing asks it (#442).
    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError>;

    /// A candidate's thumbnail, encoded again as a JPEG of
    /// [`THUMBNAIL_SIDE`] pixels on its long side.
    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError>;

    /// A larger picture of a candidate to preview it (footage's still),
    /// encoded again as a JPEG of at most [`PREVIEW_SIDE`] pixels.
    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError>;

    /// Downloads a candidate's file into `to`, reporting bytes written,
    /// until `stop` says so.
    fn download(
        &self,
        files: &CandidateFiles,
        key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError>;
}

/// Keys of the media banks that need one, in Windows Credential Manager.
pub trait BankKeys: Send + Sync {
    fn bank_key(
        &self,
        owner: ProfileId,
        bank: BankCode,
    ) -> Result<Option<BankKey>, crate::SecretStoreError>;

    fn set_bank_key(
        &self,
        owner: ProfileId,
        bank: BankCode,
        key: &BankKey,
    ) -> Result<(), crate::SecretStoreError>;

    /// Removing a key that is not there succeeds.
    fn delete_bank_key(
        &self,
        owner: ProfileId,
        bank: BankCode,
    ) -> Result<(), crate::SecretStoreError>;
}

// ---------------------------------------------------------------------
// Addresses and hosts

/// The host of an `http` or `https` address, in lowercase, without its
/// port, user or trailing dot. `None` for anything else.
pub fn host_of(address: &str) -> Option<String> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .or_else(|| {
            let lower = address.get(..8)?.to_ascii_lowercase();
            if lower == "https://" {
                address.get(8..)
            } else if lower.starts_with("http://") {
                address.get(7..)
            } else {
                None
            }
        })?;
    let authority = rest.split(['/', '?', '#', '\\']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        // An IPv6 literal.
        inner.split(']').next()?
    } else {
        host_port.split(':').next()?
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Whether `address` is an `https` address.
pub fn is_https(address: &str) -> bool {
    address
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        && host_of(address).is_some()
}

/// Whether `host` is an IP address written out (v4 or v6).
pub fn is_ip_literal(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
        || host.contains(':')
        // A dotted number Windows also reads as an address (`127.1`).
        || host.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The hosts of the networks Bardo publishes to and of their media: a
/// bank may name none of them, and a result pointing at one is dropped
/// (ADR-0056 point 4). A host matches itself and its subdomains.
pub const NETWORK_HOSTS: [&str; 22] = [
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "ytimg.com",
    "googlevideo.com",
    "ggpht.com",
    "tiktok.com",
    "tiktokcdn.com",
    "tiktokcdn-us.com",
    "tiktokv.com",
    "instagram.com",
    "cdninstagram.com",
    "facebook.com",
    "fb.com",
    "fb.watch",
    "fbcdn.net",
    "threads.net",
    "x.com",
    "twitter.com",
    "twimg.com",
    "t.co",
    "kick.com",
];

/// Whether `host` is a network's, or one of its subdomains.
pub fn is_network_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    NETWORK_HOSTS
        .iter()
        .any(|network| host == *network || host.ends_with(&format!(".{network}")))
}

/// Whether `address` points at a network's host.
pub fn on_a_network(address: &str) -> bool {
    host_of(address).is_some_and(|host| is_network_host(&host))
}

/// Every `http` or `https` address written in `text` (a bank's HTML
/// credit field included), as written.
pub fn addresses_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("http").map(|at| at + from) {
        let rest = &text[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')'))
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if host_of(candidate).is_some() {
            found.push(candidate.to_owned());
        }
        from = at + 4;
    }
    found
}

// ---------------------------------------------------------------------
// Credit text

/// A credit field from a bank (an author, a title), which the bank's users
/// wrote (Commons's author is HTML): markup stripped, entities read, plain
/// text kept on one line, what a network would read as markup, a mention
/// or a tag (`<`, `>`, `@`, `#`) taken out, and cut at
/// [`CREDIT_FIELD_MAX`] characters.
/// Whether a network reads `c` as markup, a mention or a tag: the ASCII
/// signs and their fullwidth and small forms, which X's parser also takes.
pub(crate) fn post_sign(c: char) -> bool {
    matches!(
        c,
        '<' | '>'
            | '@'
            | '#'
            | '\u{FF20}'
            | '\u{FF03}'
            | '\u{FE6B}'
            | '\u{FE5F}'
            | '\u{FF1C}'
            | '\u{FF1E}'
            | '\u{FE64}'
            | '\u{FE65}'
    )
}

pub fn clean_credit(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                plain.push(' ');
            }
            _ if in_tag => {}
            _ => plain.push(c),
        }
    }
    let decoded = decode_entities(&plain);
    let mut out = String::new();
    let mut space = false;
    for c in decoded.chars() {
        if post_sign(c) || crate::media_review::invisible(c) || c.is_control() && !c.is_whitespace()
        {
            continue;
        }
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        // A tag between a word and its punctuation left a space.
        if space && !matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | ')') {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    let cut: String = out.chars().take(CREDIT_FIELD_MAX).collect();
    cut.trim_end().to_owned()
}

/// `text` as one line of data for a prompt, at most `max` characters:
/// markup tags and invisible characters out, spaces joined. A `<` that
/// opens no tag (*< 5 km*) stays, for whoever writes the prompt to escape.
pub fn data_line(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let tag = c == '<' && after.starts_with(|c: char| c.is_alphabetic() || "/!?".contains(c));
        if let Some(end) = tag.then(|| after.find('>')).flatten() {
            out.push(' ');
            rest = &after[end + 1..];
            continue;
        }
        if c.is_whitespace() {
            out.push(' ');
        } else if !crate::media_review::invisible(c) && !c.is_control() {
            out.push(c);
        }
        rest = after;
    }
    let line = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = line.chars().take(max).collect();
    cut.trim_end().to_owned()
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail[1..]
            .find(';')
            .map(|end| end + 1)
            .filter(|end| *end <= 10);
        let decoded = end.and_then(|end| {
            let name = &tail[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, used)) => {
                out.push(c);
                rest = &tail[used..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------
// The pool

/// Where a candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CandidateState {
    /// Found, waiting for the user.
    Waiting,
    /// The user approved it: its file is downloaded (or on its way).
    Approved,
    /// The user rejected it: it stays rejected across searches.
    Rejected,
}

impl CandidateState {
    pub fn code(self) -> &'static str {
        match self {
            CandidateState::Waiting => "waiting",
            CandidateState::Approved => "approved",
            CandidateState::Rejected => "rejected",
        }
    }

    pub fn from_code(code: &str) -> Option<CandidateState> {
        [
            CandidateState::Waiting,
            CandidateState::Approved,
            CandidateState::Rejected,
        ]
        .into_iter()
        .find(|state| state.code() == code)
    }
}

/// One picture or stretch of footage a bank offered for a dossier.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaCandidate {
    pub id: CandidateId,
    pub project: VideoProjectId,
    pub bank: BankCode,
    pub result_id: String,
    pub kind: FoundKind,
    pub page: String,
    pub file: String,
    pub thumbnail: String,
    pub preview: Option<String>,
    /// Cleaned credit text.
    pub title: String,
    pub author: String,
    pub author_page: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub seconds: Option<f64>,
    /// The licence it would be used under: the offered one that asks
    /// least when it was found.
    pub licence: LicenceCode,
    /// Every licence it stated that Bardo knows, `licence` first.
    pub stated: Vec<LicenceCode>,
    pub raw_licence: String,
    /// Restrictions its bank states.
    pub restrictions: Vec<String>,
    /// The media term it was found with.
    pub term: String,
    pub state: CandidateState,
    pub found_at: SystemTime,
    /// The found asset its download made.
    pub asset: Option<MediaAssetId>,
    /// What the media review wrote about it (#441); `None` until read.
    pub review: Option<CandidateReview>,
}

impl MediaCandidate {
    pub fn files(&self) -> CandidateFiles {
        CandidateFiles {
            kind: self.kind,
            file: self.file.clone(),
            thumbnail: self.thumbnail.clone(),
            preview: self.preview.clone(),
        }
    }

    /// Whether it is shown in the pool: its licence is offered with the
    /// user's ShareAlike choice as it is now.
    pub fn shown(&self, allow_share_alike: bool) -> bool {
        self.licence.offered(allow_share_alike)
    }

    /// Whether the user may approve it now, and why not.
    pub fn approvable(&self, allow_share_alike: bool) -> Result<(), PoolError> {
        if self.state == CandidateState::Approved {
            return Err(PoolError::AlreadyApproved);
        }
        if !self.licence.offered(allow_share_alike) {
            return Err(PoolError::NotOffered);
        }
        self.review_allows()
    }

    /// Whether the media review lets its licence be used: a Pixabay
    /// picture only once reviewed and not warned of a logo or trademark,
    /// which its licence forbids using commercially.
    fn review_allows(&self) -> Result<(), PoolError> {
        if !self.licence.needs_review_to_approve() {
            return Ok(());
        }
        if self.review.is_none() {
            return Err(PoolError::NeedsReview);
        }
        if self.warned(Warning::Logo) {
            return Err(PoolError::WarnedOfLogo);
        }
        Ok(())
    }

    /// Whether it is warned of `warning`. An unreviewed candidate counts
    /// as warned of everything the review gives, so a rule that depends on
    /// a warning holds only once it is read; a restriction is its bank's
    /// word, reviewed or not.
    pub fn warned(&self, warning: Warning) -> bool {
        if warning == Warning::Restriction {
            return !self.restrictions.is_empty();
        }
        self.review
            .as_ref()
            .is_none_or(|review| review.warnings.contains(&warning))
    }

    /// The warnings it carries, in [`Warning::ALL`]'s order: the review's,
    /// then its bank's restriction. An unreviewed candidate shows only
    /// its bank's.
    pub fn warnings(&self) -> Vec<Warning> {
        Warning::ALL
            .into_iter()
            .filter(|warning| match warning {
                Warning::Restriction => !self.restrictions.is_empty(),
                _ => self
                    .review
                    .as_ref()
                    .is_some_and(|review| review.warnings.contains(warning)),
            })
            .collect()
    }

    /// Whether the pool hides it unless the user shows hidden ones: still
    /// waiting, and reviewed and warned of a watermark.
    pub fn hidden_for_watermark(&self) -> bool {
        self.state == CandidateState::Waiting
            && self
                .review
                .as_ref()
                .is_some_and(|review| review.warnings.contains(&Warning::Watermark))
    }

    /// Whether the media review is still to read it: waiting, unread, and
    /// shown under the user's ShareAlike choice.
    pub fn reviewable(&self, allow_share_alike: bool) -> bool {
        self.state == CandidateState::Waiting
            && self.review.is_none()
            && self.shown(allow_share_alike)
    }

    /// Approves it: its file is to be downloaded.
    pub fn approve(&mut self, allow_share_alike: bool) -> Result<(), PoolError> {
        self.approvable(allow_share_alike)?;
        self.state = CandidateState::Approved;
        Ok(())
    }

    /// Whether its file may be downloaded now: approved, not downloaded,
    /// and still approvable. A candidate that came in a package is checked
    /// here again, as any stored row.
    pub fn downloadable(&self, allow_share_alike: bool) -> Result<(), PoolError> {
        if self.asset.is_some() {
            return Err(PoolError::Downloaded);
        }
        if self.state != CandidateState::Approved {
            return Err(PoolError::NotApproved);
        }
        if !self.licence.offered(allow_share_alike) {
            return Err(PoolError::NotOffered);
        }
        self.review_allows()
    }

    /// The same candidate with its title, author and restrictions cleaned
    /// as a bank's credit text is: a stored row may hold anything.
    pub fn cleaned(mut self) -> Self {
        self.title = clean_credit(&self.title);
        self.author = clean_credit(&self.author);
        self.restrictions = self
            .restrictions
            .iter()
            .map(|restriction| clean_credit(restriction))
            .filter(|restriction| !restriction.is_empty())
            .collect();
        self
    }

    /// Rejects it. One whose file is in the project is refused.
    pub fn reject(&mut self) -> Result<(), PoolError> {
        if self.asset.is_some() {
            return Err(PoolError::Downloaded);
        }
        self.state = CandidateState::Rejected;
        Ok(())
    }

    /// Whether `result` is this candidate: the same page or the same file.
    pub fn is(&self, result: &BankResult) -> bool {
        same_address(&self.page, &result.page) || same_address(&self.file, &result.file)
    }
}

fn same_address(a: &str, b: &str) -> bool {
    let key = |address: &str| {
        address
            .split('#')
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_ascii_lowercase()
    };
    !a.is_empty() && key(a) == key(b)
}

/// Why the pool refused a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PoolError {
    #[error("the candidate is not in the pool")]
    NotFound,
    #[error("the candidate is approved already")]
    AlreadyApproved,
    /// Its licence is not offered (a ShareAlike one with *Allow
    /// ShareAlike licences* off).
    #[error("its licence is not offered")]
    NotOffered,
    /// A Pixabay picture waits for the media review.
    #[error("it waits for the media review")]
    NeedsReview,
    /// A Pixabay picture the review warned of a logo or trademark.
    #[error("it shows a logo or trademark")]
    WarnedOfLogo,
    /// Its file is in the project already.
    #[error("its file is in the project")]
    Downloaded,
    /// Its file is downloaded only once it is approved.
    #[error("it is not approved")]
    NotApproved,
}

/// What sifting a search's results left out, counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeftOutCount {
    /// Refused or unknown licences, and ShareAlike ones while not allowed.
    pub licence: usize,
    /// An address or a stated origin on a social network.
    pub networks: usize,
    /// A file, thumbnail or preview on a host its bank does not use, or
    /// not `https`.
    pub hosts: usize,
    /// Already in the pool, in any state, or twice in the search.
    pub known: usize,
}

impl LeftOutCount {
    pub fn add(&mut self, other: LeftOutCount) {
        self.licence += other.licence;
        self.networks += other.networks;
        self.hosts += other.hosts;
        self.known += other.known;
    }

    /// Everything the search left out, whatever the reason.
    pub fn total(&self) -> usize {
        self.licence + self.networks + self.hosts + self.known
    }
}

/// What a search keeps, and what it left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sifted {
    /// Each with the licence it is offered under and every known licence
    /// it stated, that one first.
    pub kept: Vec<(BankResult, LicenceCode, Vec<LicenceCode>)>,
    pub left_out: LeftOutCount,
}

/// Sifts a bank's `results`: a result is dropped, and counted, when any of
/// its addresses (page, file, thumbnail, preview, author's page) or a
/// stated origin is on a social network; when an address Bardo fetches is
/// not `https` on one of its bank's hosts, or its page is not a web
/// address; when no licence it states is offered (`allow_share_alike`
/// deciding ShareAlike); or when `pool` (or an earlier result) holds the
/// same page or file. What is kept has its credit text cleaned.
///
/// A custom bank's results are held to `custom`, its description: a result
/// of a custom bank searched without it is left out.
pub fn sift(
    results: Vec<BankResult>,
    allow_share_alike: bool,
    pool: &[MediaCandidate],
    custom: Option<&BankDescription>,
) -> Sifted {
    let allows = |bank: BankCode, address: &str| match bank {
        BankCode::Custom(_) => custom.is_some_and(|description| description.allows(address)),
        _ => bank.allows(address),
    };
    let mut sifted = Sifted::default();
    for mut result in results {
        let addresses = [
            Some(result.page.as_str()),
            Some(result.file.as_str()),
            Some(result.thumbnail.as_str()),
            result.preview.as_deref(),
            result.author_page.as_deref(),
        ];
        if addresses.into_iter().flatten().any(on_a_network)
            || result.origins.iter().any(|origin| on_a_network(origin))
        {
            sifted.left_out.networks += 1;
            continue;
        }
        let fetched = [
            Some(result.file.as_str()),
            Some(result.thumbnail.as_str()),
            result.preview.as_deref(),
        ];
        if fetched
            .into_iter()
            .flatten()
            .any(|address| !is_https(address) || !allows(result.bank, address))
            || host_of(&result.page).is_none()
            // A custom bank's pages, which credits link to, are held to
            // its description's hosts or its home's host.
            || (result.bank.custom().is_some()
                && [Some(result.page.as_str()), result.author_page.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|address| {
                        !is_https(address) || !custom.is_some_and(|d| d.allows_page(address))
                    }))
        {
            sifted.left_out.hosts += 1;
            continue;
        }
        let Ok(licence) = pick_licence(&result.stated, allow_share_alike) else {
            sifted.left_out.licence += 1;
            continue;
        };
        if pool.iter().any(|candidate| candidate.is(&result))
            || sifted.kept.iter().any(|(kept, _, _)| {
                same_address(&kept.page, &result.page) || same_address(&kept.file, &result.file)
            })
        {
            sifted.left_out.known += 1;
            continue;
        }
        let mut stated = vec![licence];
        for reading in &result.stated {
            if let LicenceReading::Known(code) = reading
                && !stated.contains(code)
            {
                stated.push(*code);
            }
        }
        result.title = clean_credit(&result.title);
        result.author = clean_credit(&result.author);
        if result
            .author_page
            .as_deref()
            .is_some_and(|page| host_of(page).is_none())
        {
            result.author_page = None;
        }
        sifted.kept.push((result, licence, stated));
    }
    sifted
}

/// The candidate a kept result becomes, waiting.
pub fn candidate_of(
    project: VideoProjectId,
    term: &str,
    kept: &(BankResult, LicenceCode, Vec<LicenceCode>),
    now: SystemTime,
) -> MediaCandidate {
    let (result, licence, stated) = kept;
    MediaCandidate {
        id: CandidateId::new(),
        project,
        bank: result.bank,
        result_id: result.id.clone(),
        kind: result.kind,
        page: result.page.clone(),
        file: result.file.clone(),
        thumbnail: result.thumbnail.clone(),
        preview: result.preview.clone(),
        title: result.title.clone(),
        author: result.author.clone(),
        author_page: result.author_page.clone(),
        width: result.width,
        height: result.height,
        seconds: result.seconds,
        licence: *licence,
        stated: stated.clone(),
        raw_licence: result.raw_licence.clone(),
        restrictions: result
            .restrictions
            .iter()
            .map(|restriction| clean_credit(restriction))
            .filter(|restriction| !restriction.is_empty())
            .collect(),
        term: term.to_owned(),
        state: CandidateState::Waiting,
        found_at: now,
        asset: None,
        review: None,
    }
}

/// A version's copy of `pool` (ADR-0023, docs/spec/dossier.md *What
/// travels*): every candidate under a new id, in the version, with its
/// found asset's copy when the version has one (`ids`).
pub fn copied_pool(
    pool: &[MediaCandidate],
    version: VideoProjectId,
    ids: &std::collections::HashMap<MediaAssetId, MediaAssetId>,
) -> Vec<MediaCandidate> {
    pool.iter()
        .map(|candidate| MediaCandidate {
            id: CandidateId::new(),
            project: version,
            asset: candidate.asset.and_then(|asset| ids.get(&asset).copied()),
            ..candidate.clone()
        })
        .collect()
}

/// The credit line a found asset's licence record keeps: title, author and
/// the licence's short name, in English, as the bank gave them (cleaned).
pub fn found_credit_line(candidate: &MediaCandidate) -> String {
    let licence = candidate
        .licence
        .short_name()
        .unwrap_or_else(|| licence_name(candidate.licence).to_owned());
    let title = if candidate.title.is_empty() {
        "Untitled"
    } else {
        &candidate.title
    };
    let author = if candidate.author.is_empty() {
        candidate.bank.name()
    } else {
        &candidate.author
    };
    format!(
        "{title} by {author} ({licence}, via {})",
        candidate.bank.name()
    )
}

fn licence_name(code: LicenceCode) -> &'static str {
    match code {
        LicenceCode::PublicDomain => "public domain",
        LicenceCode::Cc0 => "CC0",
        LicenceCode::UsGov => "US government work",
        LicenceCode::Pexels => "Pexels licence",
        LicenceCode::Pixabay => "Pixabay licence",
        LicenceCode::CcBy(_) | LicenceCode::CcBySa(_) => "Creative Commons",
    }
}

/// What the last search of a pool found and left out, and which banks
/// could not answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SearchTally {
    /// New candidates.
    pub added: usize,
    pub left_out: LeftOutCount,
    /// Each bank that failed, once, with why.
    pub failed: Vec<(BankCode, BankFailure)>,
    pub finished_at: Option<SystemTime>,
}

/// Why a bank did not answer a search, as the Media tab says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BankFailure {
    NoKey,
    KeyRefused,
    Limit,
    Unreachable,
    Answer,
}

impl BankFailure {
    pub const ALL: [BankFailure; 5] = [
        BankFailure::NoKey,
        BankFailure::KeyRefused,
        BankFailure::Limit,
        BankFailure::Unreachable,
        BankFailure::Answer,
    ];

    pub fn of(error: &BankError) -> Option<BankFailure> {
        Some(match error {
            BankError::NoKey => BankFailure::NoKey,
            BankError::KeyRefused => BankFailure::KeyRefused,
            BankError::Limit { .. } => BankFailure::Limit,
            BankError::Unreachable(_) => BankFailure::Unreachable,
            BankError::Refused(_) | BankError::Answer(_) | BankError::Gone => BankFailure::Answer,
            BankError::Stopped | BankError::Write(_) => return None,
        })
    }

    pub fn code(self) -> &'static str {
        match self {
            BankFailure::NoKey => "no-key",
            BankFailure::KeyRefused => "key-refused",
            BankFailure::Limit => "limit",
            BankFailure::Unreachable => "unreachable",
            BankFailure::Answer => "answer",
        }
    }

    pub fn from_code(code: &str) -> Option<BankFailure> {
        Self::ALL.into_iter().find(|failure| failure.code() == code)
    }
}

/// Candidates' thumbnails, encoded again by Bardo and kept on this
/// computer for [`THUMBNAIL_CACHE_DAYS`]: never in a project, a package or
/// a backup.
pub trait PoolThumbnails: Send + Sync {
    /// Keeps `jpeg` as `candidate`'s thumbnail, in place of any before.
    fn keep(&self, candidate: CandidateId, jpeg: &[u8]) -> Result<(), RepositoryError>;

    /// Where `candidate`'s thumbnail is, while the cache still keeps it.
    fn thumbnail(&self, candidate: CandidateId) -> Option<std::path::PathBuf>;

    /// `candidate`'s thumbnail as a JPEG, while the cache still keeps it:
    /// what the media review sends (#441).
    fn bytes(&self, candidate: CandidateId) -> Option<Vec<u8>>;

    /// Removes the thumbnails kept longer than the cache keeps them.
    fn sweep(&self);
}

/// A video's media pool and its banks' switches, stored.
pub trait MediaPoolRepository: Send + Sync {
    /// The candidates of `project`, oldest first.
    fn candidates(&self, project: VideoProjectId) -> Result<Vec<MediaCandidate>, RepositoryError>;

    /// Adds new candidates.
    fn add_candidates(&self, candidates: &[MediaCandidate]) -> Result<(), RepositoryError>;

    /// Saves a candidate's state and asset.
    fn update_candidate(&self, candidate: &MediaCandidate) -> Result<(), RepositoryError>;

    /// Keeps the media review of `candidate`, unless it holds one already
    /// (a review is written once). Returns whether it was kept.
    fn save_review(
        &self,
        project: VideoProjectId,
        candidate: CandidateId,
        review: &CandidateReview,
    ) -> Result<bool, RepositoryError>;

    /// Changes a reviewed candidate's look line.
    fn set_look_line(
        &self,
        project: VideoProjectId,
        candidate: CandidateId,
        look: &str,
    ) -> Result<(), RepositoryError>;

    /// The last search's tally of `project`.
    fn search_tally(&self, project: VideoProjectId) -> Result<SearchTally, RepositoryError>;

    fn save_search_tally(
        &self,
        project: VideoProjectId,
        tally: &SearchTally,
    ) -> Result<(), RepositoryError>;

    /// The banks `owner` switched on or off; a bank not listed has its
    /// default.
    fn bank_switches(&self, owner: ProfileId) -> Result<Vec<(BankCode, bool)>, RepositoryError>;

    fn set_bank_switch(
        &self,
        owner: ProfileId,
        bank: BankCode,
        on: bool,
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A NASA picture waiting in the pool, not reviewed.
    pub(crate) fn waiting() -> MediaCandidate {
        let sifted = sift(vec![result(BankCode::Nasa, 1)], true, &[], None);
        candidate_of(
            VideoProjectId::new(),
            "t",
            &sifted.kept[0],
            SystemTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn a_line_of_data_holds_no_tag_and_nothing_hidden() {
        assert_eq!(
            data_line(
                " It <b>weighs</b>\n\u{202e}722\u{200b} kg </entries>now ",
                99
            ),
            "It weighs 722 kg now"
        );
        assert_eq!(
            data_line("Less than < 5 km, a <3 b", 99),
            "Less than < 5 km, a <3 b"
        );
        assert_eq!(data_line("<unclosed and long", 99), "<unclosed and long");
        assert_eq!(data_line("ação já", 4), "ação");
    }
    use crate::{CcVersion, read_licence};

    fn result(bank: BankCode, n: u32) -> BankResult {
        let (file, thumb) = match bank {
            BankCode::Commons => (
                format!("https://upload.wikimedia.org/wikipedia/commons/a/ab/F{n}.jpg"),
                format!(
                    "https://thumb.wikimedia.org/wikipedia/commons/thumb/a/ab/F{n}.jpg/500px-F{n}.jpg"
                ),
            ),
            BankCode::Pexels => (
                format!("https://images.pexels.com/photos/{n}/a.jpeg"),
                format!("https://images.pexels.com/photos/{n}/a.jpeg?w=500"),
            ),
            _ => (
                format!("https://images-assets.nasa.gov/image/{n}/{n}~orig.jpg"),
                format!("https://images-assets.nasa.gov/image/{n}/{n}~thumb.jpg"),
            ),
        };
        BankResult {
            bank,
            id: n.to_string(),
            kind: FoundKind::Picture,
            page: format!("https://example.org/page/{n}"),
            file,
            thumbnail: thumb,
            preview: None,
            title: format!("Title {n}"),
            author: "Someone".into(),
            author_page: None,
            width: Some(800),
            height: Some(600),
            seconds: None,
            stated: vec![LicenceReading::Known(LicenceCode::CcBy(CcVersion::V4_0))],
            raw_licence: "cc-by-4.0".into(),
            origins: Vec::new(),
            restrictions: Vec::new(),
        }
    }

    #[test]
    fn hosts_are_read_from_addresses() {
        assert_eq!(
            host_of("https://Upload.Wikimedia.org/x").as_deref(),
            Some("upload.wikimedia.org")
        );
        assert_eq!(
            host_of("https://user:pw@host.example:443/a").as_deref(),
            Some("host.example")
        );
        assert_eq!(host_of("http://[::1]:80/").as_deref(), Some("::1"));
        assert_eq!(host_of("HTTPS://x.example./").as_deref(), Some("x.example"));
        assert_eq!(host_of("ftp://x.example/"), None);
        assert_eq!(host_of("file:///c:/x"), None);
        assert_eq!(host_of("https:///nohost"), None);
        assert!(is_https("https://a.example/"));
        assert!(!is_https("http://a.example/"));
        assert!(is_ip_literal("10.0.0.1"));
        assert!(is_ip_literal("::1"));
        assert!(is_ip_literal("127.1"));
        assert!(is_ip_literal("2130706433"));
        assert!(!is_ip_literal("images.pexels.com"));
    }

    #[test]
    fn network_hosts_and_their_subdomains_are_networks() {
        for address in [
            "https://www.youtube.com/watch?v=x",
            "https://youtu.be/x",
            "https://i.ytimg.com/vi/x/0.jpg",
            "https://www.tiktok.com/@a/video/1",
            "https://p16-sign.tiktokcdn-us.com/x",
            "https://scontent.cdninstagram.com/x",
            "https://www.facebook.com/x",
            "https://scontent.xx.fbcdn.net/x",
            "https://x.com/a/status/1",
            "https://pbs.twimg.com/media/x.jpg",
            "https://twitter.com/a",
            "https://kick.com/a",
            "https://files.kick.com/x",
            "https://www.threads.net/@a",
        ] {
            assert!(on_a_network(address), "{address}");
        }
        for address in [
            "https://www.flickr.com/photos/a/1",
            "https://vimeo.com/1",
            "https://notyoutube.com/x",
            "https://example.com/youtube.com",
            "https://x.company.com/",
        ] {
            assert!(!on_a_network(address), "{address}");
        }
    }

    #[test]
    fn addresses_are_found_in_html() {
        let html = r#"<a href="https://www.flickr.com/photos/1">Flickr</a> and (https://www.youtube.com/watch?v=x)"#;
        assert_eq!(
            addresses_in(html),
            vec![
                "https://www.flickr.com/photos/1".to_owned(),
                "https://www.youtube.com/watch?v=x".to_owned()
            ]
        );
    }

    #[test]
    fn credit_text_holds_no_markup_mention_or_tag() {
        assert_eq!(
            clean_credit(
                r#"<a href="//commons.wikimedia.org/wiki/User:X" title="User:X">Michel &amp; <b>Co</b></a>"#
            ),
            "Michel & Co"
        );
        assert_eq!(
            clean_credit("@someone #tag <script>x</script>"),
            "someone tag x"
        );
        assert_eq!(clean_credit("&lt;b&gt;bold&lt;/b&gt;"), "bbold/b");
        assert_eq!(clean_credit("a\n\n  b\t c"), "a b c");
        assert_eq!(
            clean_credit("<b>sky</b>, clouds<br>sea."),
            "sky, clouds sea."
        );
        assert_eq!(clean_credit("caf&#233; &#x41;"), "café A");
        assert_eq!(clean_credit("R&D &unknown; x"), "R&D &unknown; x");
        let long = "é".repeat(300);
        assert_eq!(clean_credit(&long).chars().count(), CREDIT_FIELD_MAX);
        for c in ['<', '>', '@', '#'] {
            assert!(!clean_credit(&format!("a{c}b &#{}; c", c as u32)).contains(c));
        }
    }

    #[test]
    fn formats_are_read_from_bytes() {
        assert_eq!(
            FileFormat::sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Some(FileFormat::Jpeg)
        );
        assert_eq!(
            FileFormat::sniff(b"\x89PNG\r\n\x1a\n\0\0\0\0"),
            Some(FileFormat::Png)
        );
        assert_eq!(
            FileFormat::sniff(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(FileFormat::Webp)
        );
        assert_eq!(
            FileFormat::sniff(b"\0\0\0\x18ftypmp42"),
            Some(FileFormat::Mp4)
        );
        assert_eq!(
            FileFormat::sniff(b"\x1A\x45\xDF\xA3\x01\0\0\0"),
            Some(FileFormat::Webm)
        );
        assert_eq!(FileFormat::sniff(b"OggS\0\x02\0\0"), Some(FileFormat::Ogg));
        for refused in [
            &b"<?xml version=\"1.0\"?><svg"[..],
            b"<svg xmlns=",
            b"%PDF-1.7\n",
            b"II*\0\x08\0\0\0",
            b"MM\0*\0\0\0\x08",
            b"GIF89a\0\0\0\0\0\0",
            b"<!DOCTYPE html>",
            b"#EXTM3U\n",
            b"",
        ] {
            assert_eq!(FileFormat::sniff(refused), None, "{refused:?}");
        }
        assert_eq!(FileFormat::Mp4.kind(), FoundKind::Footage);
        assert_eq!(FileFormat::Webp.kind(), FoundKind::Picture);
    }

    #[test]
    fn a_result_on_a_network_or_off_its_banks_hosts_is_left_out() {
        let mut network = result(BankCode::Commons, 1);
        network.origins = vec!["https://www.youtube.com/watch?v=abc".into()];
        let mut author = result(BankCode::Commons, 2);
        author.author_page = Some("https://x.com/someone".into());
        let mut host = result(BankCode::Commons, 3);
        host.file = "https://evil.example/F3.jpg".into();
        let mut http = result(BankCode::Commons, 4);
        http.thumbnail = "http://upload.wikimedia.org/x.jpg".into();
        let mut ip = result(BankCode::Pexels, 5);
        ip.preview = Some("https://127.0.0.1/x.jpg".into());
        let kept = result(BankCode::Commons, 6);
        let sifted = sift(
            vec![network, author, host, http, ip, kept],
            false,
            &[],
            None,
        );
        assert_eq!(sifted.left_out.networks, 2);
        assert_eq!(sifted.left_out.hosts, 3);
        assert_eq!(sifted.kept.len(), 1);
        assert_eq!(sifted.kept[0].0.id, "6");
    }

    #[test]
    fn refused_unknown_and_unallowed_sharealike_licences_are_left_out() {
        let mut nc = result(BankCode::Commons, 1);
        nc.stated = vec![read_licence("cc-by-nc-4.0")];
        let mut unknown = result(BankCode::Commons, 2);
        unknown.stated = vec![LicenceReading::Unknown];
        let mut none = result(BankCode::Commons, 3);
        none.stated = Vec::new();
        let mut sa = result(BankCode::Commons, 4);
        sa.stated = vec![LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V3_0))];
        let mut dual = result(BankCode::Commons, 5);
        dual.stated = vec![
            LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V3_0)),
            LicenceReading::Known(LicenceCode::CcBy(CcVersion::V3_0)),
        ];
        let results = vec![nc, unknown, none, sa.clone(), dual];
        let off = sift(results.clone(), false, &[], None);
        assert_eq!(off.left_out.licence, 4);
        assert_eq!(off.kept.len(), 1);
        assert_eq!(off.kept[0].1, LicenceCode::CcBy(CcVersion::V3_0));
        assert_eq!(
            off.kept[0].2,
            vec![
                LicenceCode::CcBy(CcVersion::V3_0),
                LicenceCode::CcBySa(CcVersion::V3_0)
            ]
        );
        let on = sift(results, true, &[], None);
        assert_eq!(on.left_out.licence, 3);
        assert_eq!(on.kept.len(), 2);
    }

    #[test]
    fn what_the_pool_holds_in_any_state_is_not_added_again() {
        let project = VideoProjectId::new();
        let first = sift(
            vec![result(BankCode::Commons, 1), result(BankCode::Commons, 2)],
            false,
            &[],
            None,
        );
        let mut pool: Vec<MediaCandidate> = first
            .kept
            .iter()
            .map(|kept| candidate_of(project, "moon", kept, SystemTime::UNIX_EPOCH))
            .collect();
        pool[0].reject().unwrap();
        // The same page under another file address, and the same file.
        let mut same_page = result(BankCode::Commons, 9);
        same_page.page = "https://example.org/page/1/".into();
        let mut twice = result(BankCode::Commons, 3);
        twice.file = result(BankCode::Commons, 2).file;
        let again = sift(
            vec![
                same_page,
                twice,
                result(BankCode::Commons, 4),
                result(BankCode::Commons, 4),
            ],
            false,
            &pool,
            None,
        );
        assert_eq!(again.left_out.known, 3);
        assert_eq!(again.kept.len(), 1);
        assert_eq!(pool[0].state, CandidateState::Rejected);
    }

    #[test]
    fn kept_credit_text_is_cleaned() {
        let mut dirty = result(BankCode::Commons, 1);
        dirty.author = r#"<a href="https://commons.wikimedia.org/wiki/User:A">@A #b</a>"#.into();
        dirty.title = "<i>Moon</i> &amp; Sun".into();
        let sifted = sift(vec![dirty], false, &[], None);
        let candidate = candidate_of(
            VideoProjectId::new(),
            "moon",
            &sifted.kept[0],
            SystemTime::UNIX_EPOCH,
        );
        assert_eq!(candidate.author, "A b");
        assert_eq!(candidate.title, "Moon & Sun");
        assert_eq!(
            found_credit_line(&candidate),
            "Moon & Sun by A b (CC BY 4.0, via Wikimedia Commons)"
        );
    }

    #[test]
    fn approving_follows_the_licence() {
        let project = VideoProjectId::new();
        let sifted = sift(vec![result(BankCode::Commons, 1)], true, &[], None);
        let mut candidate = candidate_of(project, "t", &sifted.kept[0], SystemTime::UNIX_EPOCH);
        candidate.licence = LicenceCode::CcBySa(CcVersion::V4_0);
        assert_eq!(candidate.approve(false), Err(PoolError::NotOffered));
        assert!(!candidate.shown(false));
        assert!(candidate.shown(true));
        candidate.licence = LicenceCode::Pixabay;
        assert_eq!(candidate.approve(true), Err(PoolError::NeedsReview));
        candidate.licence = LicenceCode::Pexels;
        assert_eq!(candidate.approve(false), Ok(()));
        assert_eq!(candidate.approve(false), Err(PoolError::AlreadyApproved));
        candidate.asset = Some(MediaAssetId::new());
        assert_eq!(candidate.reject(), Err(PoolError::Downloaded));
        candidate.asset = None;
        assert_eq!(candidate.reject(), Ok(()));
        assert_eq!(candidate.downloadable(false), Err(PoolError::NotApproved));
        assert_eq!(candidate.approve(false), Ok(()));
        assert_eq!(candidate.downloadable(false), Ok(()));
        // A stored row approved under a licence that is not offered, or
        // one that waits for the review, is never downloaded.
        candidate.licence = LicenceCode::Pixabay;
        assert_eq!(candidate.downloadable(true), Err(PoolError::NeedsReview));
        candidate.licence = LicenceCode::CcBySa(CcVersion::V4_0);
        assert_eq!(candidate.downloadable(false), Err(PoolError::NotOffered));
        candidate.title = "<b>Moon</b> @someone #tag".into();
        assert!(!candidate.cleaned().title.contains(['<', '@', '#']));
    }

    pub(crate) fn reviewed(warnings: &[Warning], fit: u8) -> CandidateReview {
        CandidateReview {
            summary: "A rocket".into(),
            look: "1960s colour photo".into(),
            fit,
            reason: "Shows the launch".into(),
            illustrates: Vec::new(),
            warnings: warnings.to_vec(),
            reviewed_at: SystemTime::UNIX_EPOCH,
            model: "claude-haiku-5-5".into(),
        }
    }

    #[test]
    fn a_pixabay_picture_is_approved_only_once_reviewed_and_not_warned_of_a_logo() {
        let project = VideoProjectId::new();
        let sifted = sift(vec![result(BankCode::Commons, 1)], true, &[], None);
        let mut candidate = candidate_of(project, "t", &sifted.kept[0], SystemTime::UNIX_EPOCH);
        candidate.licence = LicenceCode::Pixabay;
        assert_eq!(candidate.approvable(false), Err(PoolError::NeedsReview));
        candidate.review = Some(reviewed(&[Warning::Logo], 90));
        assert_eq!(candidate.approvable(false), Err(PoolError::WarnedOfLogo));
        candidate.review = Some(reviewed(&[Warning::Text, Warning::Person], 90));
        assert_eq!(candidate.approve(false), Ok(()));
        assert_eq!(candidate.downloadable(false), Ok(()));
        // A stored row approved and warned of a logo is never downloaded.
        candidate.review = Some(reviewed(&[Warning::Logo], 90));
        assert_eq!(candidate.downloadable(false), Err(PoolError::WarnedOfLogo));
        // Other licences need no review.
        candidate.licence = LicenceCode::Pexels;
        assert_eq!(candidate.downloadable(false), Ok(()));
    }

    #[test]
    fn an_unreviewed_candidate_counts_as_warned_and_shows_only_its_banks_restriction() {
        let project = VideoProjectId::new();
        let sifted = sift(vec![result(BankCode::Commons, 1)], true, &[], None);
        let mut candidate = candidate_of(project, "t", &sifted.kept[0], SystemTime::UNIX_EPOCH);
        for warning in Warning::OF_THE_REVIEW {
            assert!(candidate.warned(warning), "{warning}");
        }
        assert!(!candidate.warned(Warning::Restriction));
        assert!(candidate.warnings().is_empty());
        assert!(!candidate.hidden_for_watermark());
        candidate.restrictions = vec!["Personality rights".into()];
        assert!(candidate.warned(Warning::Restriction));
        assert_eq!(candidate.warnings(), vec![Warning::Restriction]);
        candidate.review = Some(reviewed(&[Warning::Minor, Warning::Watermark], 40));
        assert!(candidate.warned(Warning::Minor));
        assert!(!candidate.warned(Warning::Person));
        assert_eq!(
            candidate.warnings(),
            vec![Warning::Watermark, Warning::Minor, Warning::Restriction]
        );
    }

    #[test]
    fn only_a_waiting_candidate_reviewed_with_a_watermark_is_hidden() {
        let project = VideoProjectId::new();
        let sifted = sift(vec![result(BankCode::Commons, 1)], true, &[], None);
        let mut candidate = candidate_of(project, "t", &sifted.kept[0], SystemTime::UNIX_EPOCH);
        assert!(candidate.reviewable(false));
        candidate.review = Some(reviewed(&[Warning::Watermark], 70));
        assert!(!candidate.reviewable(false), "read once");
        assert!(candidate.hidden_for_watermark());
        candidate.state = CandidateState::Approved;
        assert!(!candidate.hidden_for_watermark(), "the user chose it");
        candidate.state = CandidateState::Rejected;
        candidate.review = None;
        assert!(!candidate.reviewable(false));
        candidate.state = CandidateState::Waiting;
        candidate.licence = LicenceCode::CcBySa(CcVersion::V4_0);
        assert!(!candidate.reviewable(false), "not shown, not paid for");
        assert!(candidate.reviewable(true));
    }

    #[test]
    fn bank_hosts_hold_no_network_ip_or_wildcard() {
        for bank in BankCode::ALL {
            assert_eq!(bank.code().parse::<BankCode>(), Ok(bank));
            for host in bank.hosts() {
                assert!(!is_network_host(host), "{host}");
                assert!(!is_ip_literal(host), "{host}");
                assert!(!host.contains('*'), "{host}");
            }
            assert!(is_https(bank.home()));
        }
        assert!(BankCode::Commons.allows("https://upload.wikimedia.org/a.jpg"));
        assert!(!BankCode::Commons.allows("https://upload.wikimedia.org.evil.example/a.jpg"));
    }

    #[test]
    fn bank_keys_are_checked_and_never_shown() {
        assert_eq!(BankKey::parse(" "), Err(BankKeyError::Required));
        assert_eq!(BankKey::parse("short"), Err(BankKeyError::TooShort));
        assert_eq!(
            BankKey::parse("has space inside"),
            Err(BankKeyError::Characters)
        );
        let key = BankKey::parse(" 12345678-abcdef ").unwrap();
        assert_eq!(key.expose(), "12345678-abcdef");
        assert_eq!(format!("{key:?}"), "BankKey(…)");
    }

    #[test]
    fn a_custom_banks_code_names_its_id_and_reads_back() {
        let id = CustomBankId::new();
        let bank = BankCode::Custom(id);
        assert_eq!(bank.code(), format!("custom-{id}"));
        assert_eq!(bank.code().parse::<BankCode>(), Ok(bank));
        assert_eq!(bank.custom(), Some(id));
        assert!(bank.hosts().is_empty());
        assert!(!bank.allows("https://anything.example.org/a.jpg"));
        for odd in ["custom-", "custom-nope", "custom-{id}x"] {
            assert!(
                odd.replace("{id}", &id.to_string())
                    .parse::<BankCode>()
                    .is_err()
            );
        }
        // Only the hyphenated lowercase form a code is written in.
        let upper = format!("custom-{}", id.to_string().to_uppercase());
        assert!(upper.parse::<BankCode>().is_err());
    }

    #[test]
    fn a_custom_banks_results_are_held_to_its_description() {
        let description = crate::BankDescription::read(
            crate::bank_description::tests::EXAMPLE.as_bytes(),
            crate::DescriptionSyntax::Yaml,
        )
        .unwrap();
        let bank = BankCode::Custom(CustomBankId::new());
        let on_its_hosts = BankResult {
            page: "https://archive.example.org/items/1".into(),
            file: "https://files.archive.example.org/1.jpg".into(),
            thumbnail: "https://files.archive.example.org/1-small.jpg".into(),
            author_page: None,
            ..result(bank, 1)
        };
        let elsewhere = BankResult {
            file: "https://cdn.other.example/2.jpg".into(),
            ..on_its_hosts.clone()
        };
        // Its page, which credits link to, is held to its hosts or home.
        let page_elsewhere = BankResult {
            id: "3".into(),
            page: "https://pages.other.example/3".into(),
            ..on_its_hosts.clone()
        };
        let sifted = sift(
            vec![on_its_hosts.clone(), elsewhere, page_elsewhere],
            false,
            &[],
            Some(&description),
        );
        assert_eq!(sifted.kept.len(), 1);
        assert_eq!(sifted.left_out.hosts, 2);
        // Without its description, nothing of it is kept.
        let blind = sift(vec![on_its_hosts], false, &[], None);
        assert!(blind.kept.is_empty());
    }
}
