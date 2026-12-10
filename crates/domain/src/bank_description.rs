//! Custom media banks described by a file (#443, docs/spec/dossier.md
//! *Bank description format (version 1)*, ADR-0056 point 2).
//!
//! A **bank description** says how to search a media bank that has no
//! built-in adapter: one `https` search request as a template, where its
//! key goes (never the key itself), JSON Pointers into the answer, a map
//! from the bank's licence values to Bardo's licence codes, and every host
//! its addresses use. It is a YAML file (`.yaml`, `.yml`) or a JSON file
//! (`.json`) with the same layout, read into one typed
//! [`BankDescription`] and validated the same way; Bardo writes YAML
//! ([`BankDescription::to_yaml`]).
//!
//! The reading is strict, so a file means one thing: unknown and
//! duplicate keys are refused, and so are YAML's anchors, aliases, tags
//! and several documents in one file, and a file over
//! [`DESCRIPTION_MAX_BYTES`]. Addresses are `https`; every host is listed,
//! and no listed host is an IP address, `localhost` or a local name, a
//! wildcard or a social network's. A licence value maps to a code Bardo
//! offers; a mapping to a code that does not exist, to a refused one or to
//! a bank's own licence (Pexels, Pixabay, NASA's) is refused.
//!
//! What a description maps is its own claim: a result's licence keeps the
//! raw value with the description's name and version ([`claim_json`],
//! [`read_claim`]), shown before publishing.

use std::cell::RefCell;
use std::fmt;
use std::time::SystemTime;

use saphyr_parser::{Event, Parser, ScalarStyle};
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

use crate::{
    BankCode, FoundKind, LicenceCode, LicenceMapping, LicenceReading, ProfileId, RepositoryError,
    clean_credit, host_of, is_https, is_ip_literal, is_network_host, read_licence,
};

uuid_id!(
    /// Identifies one custom media bank of a profile. It travels with the
    /// description in the settings file, so a key saved for it on one
    /// computer finds it on another.
    CustomBankId
);

impl PartialOrd for CustomBankId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CustomBankId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_uuid().cmp(&other.as_uuid())
    }
}

/// The largest description file Bardo reads, in bytes.
pub const DESCRIPTION_MAX_BYTES: usize = 64 * 1024;

/// The format version this build reads and writes.
pub const DESCRIPTION_FORMAT: u32 = 1;

/// The longest name a description may give its bank, in characters.
pub const DESCRIPTION_NAME_MAX: usize = 60;

/// The most hosts a description may list.
pub const DESCRIPTION_HOSTS_MAX: usize = 20;

/// The most requests a minute a description may ask for, and the default.
pub const REQUESTS_PER_MINUTE_MAX: u32 = 600;
pub const REQUESTS_PER_MINUTE_DEFAULT: u32 = 30;

/// The longest a description may keep answers, in hours (a week).
pub const CACHE_HOURS_MAX: u32 = 168;

/// The placeholders a search template may hold. `{query}` is required.
pub const PLACEHOLDERS: [&str; 4] = ["{query}", "{page}", "{per_page}", "{kind}"];

/// What a query parameter's name says when it holds a secret: such a
/// parameter may not have a literal value in the template.
const SECRET_WORDS: [&str; 7] = [
    "key",
    "token",
    "secret",
    "sig",
    "auth",
    "pass",
    "credential",
];

/// Headers a key may not be sent in: they would change where or how the
/// request goes, or carry what is not the bank's.
const FORBIDDEN_HEADERS: [&str; 9] = [
    "host",
    "cookie",
    "connection",
    "content-length",
    "transfer-encoding",
    "te",
    "upgrade",
    "user-agent",
    "forwarded",
];

/// Names that are never a public host.
const LOCAL_SUFFIXES: [&str; 6] = [
    "localhost",
    "local",
    "internal",
    "localdomain",
    "home.arpa",
    "lan",
];

/// What a description file is written in, told by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptionSyntax {
    Yaml,
    Json,
}

impl DescriptionSyntax {
    /// From a file's name: `.yaml`, `.yml` or `.json`, in any case.
    pub fn of_file(name: &str) -> Option<DescriptionSyntax> {
        let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match extension.as_str() {
            "yaml" | "yml" => Some(DescriptionSyntax::Yaml),
            "json" => Some(DescriptionSyntax::Json),
            _ => None,
        }
    }
}

/// A YAML feature beyond plain data, which a description may not use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YamlFeature {
    Anchor,
    Alias,
    Tag,
    /// More than one document in the file.
    Documents,
}

/// Why a host may not be listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostRefusal {
    /// Not a host name (letters, digits, hyphens and dots, with a dot).
    Malformed,
    IpLiteral,
    /// `localhost` or a name that is never public (`.local`, `.internal`…).
    Local,
    Wildcard,
    /// A host of a network Bardo publishes to, or of its media.
    Network,
}

/// Why a description cannot be added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DescriptionError {
    #[error("the file is larger than 64 KB")]
    TooLarge,
    #[error("the file is not UTF-8 text")]
    NotText,
    #[error("the file is not a .yaml, .yml or .json file")]
    Extension,
    #[error("the file cannot be read as written (line {line:?})")]
    Syntax { line: Option<usize> },
    #[error("the file uses a YAML feature descriptions do not: {0:?}")]
    Feature(YamlFeature),
    #[error("`{at}` is written twice")]
    Duplicate { at: String },
    #[error("`{at}` is not part of the format")]
    Unknown { at: String },
    #[error("`{at}` is missing")]
    Missing { at: String },
    #[error("`{at}` does not hold what it should")]
    Wrong { at: String },
    #[error("format {found} is not one this version of Bardo reads")]
    Format { found: String },
    #[error("`{at}` is not an https address")]
    NotHttps { at: String },
    #[error("the search address has `{found}`, which is not a placeholder")]
    Placeholder { found: String },
    #[error("the search address has no `{{query}}`")]
    NoQuery,
    #[error("the search address needs `{{kind}}` and a value for each kind")]
    Kind,
    #[error("{host} is used but not listed in `hosts`")]
    HostNotListed { host: String },
    #[error("{host} may not be listed: {why:?}")]
    HostRefused { host: String, why: HostRefusal },
    #[error("a key may not be sent in the {name} header")]
    KeyHeader { name: String },
    #[error("the search address holds a value for {parameter}: keys are typed in Settings")]
    LiteralKey { parameter: String },
    #[error("{value} maps to {code}, which is not a licence code")]
    LicenceUnknown { value: String, code: String },
    #[error("{value} maps to {code}, which Bardo never offers for a custom bank")]
    LicenceRefused { value: String, code: String },
    #[error("{name} is a built-in bank's name")]
    BuiltInName { name: String },
}

/// Where a bank wants its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPlace {
    Header,
    Query,
}

/// Where a bank's key goes, as its description says. The key itself is
/// typed in Settings and kept in Windows Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySpot {
    pub place: KeyPlace,
    /// The header's or the query parameter's name.
    pub name: String,
    /// Written before the key (`Key `, `Bearer `), for a header.
    pub prefix: String,
}

/// The search request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTemplate {
    /// An `https` address with placeholders.
    pub url: String,
    /// The bank's word for each kind `{kind}` is filled with.
    pub kind_values: Vec<(FoundKind, String)>,
    pub key: Option<KeySpot>,
}

/// JSON Pointers into one result of the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultFields {
    pub id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_page: Option<String>,
    pub page: String,
    pub thumbnail: String,
    pub file: String,
    pub width: Option<String>,
    pub height: Option<String>,
    pub seconds: Option<String>,
    pub licence: String,
}

/// A custom media bank's description, read and validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankDescription {
    pub name: String,
    /// Raised by its writer when it changes.
    pub version: u32,
    pub home: String,
    pub kinds: Vec<FoundKind>,
    pub search: SearchTemplate,
    /// The JSON Pointer to the list of results.
    pub results: String,
    pub fields: ResultFields,
    /// The bank's licence values (trimmed, as written) and the codes they
    /// map to; matched after folding case.
    pub licences: Vec<(String, LicenceCode)>,
    /// In lowercase.
    pub hosts: Vec<String>,
    pub requests_per_minute: u32,
    /// How long answers are kept; 0 keeps none.
    pub cache_hours: u32,
}

impl BankDescription {
    /// Reads and validates a description file's bytes.
    pub fn read(bytes: &[u8], syntax: DescriptionSyntax) -> Result<Self, DescriptionError> {
        if bytes.len() > DESCRIPTION_MAX_BYTES {
            return Err(DescriptionError::TooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| DescriptionError::NotText)?;
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let tree = match syntax {
            DescriptionSyntax::Yaml => yaml_tree(text)?,
            DescriptionSyntax::Json => json_tree(text)?,
        };
        let description = typed(&tree)?;
        description.validate()?;
        Ok(description)
    }

    /// The code a result's licence `value` maps to, matched after
    /// trimming and folding case; unknown when the description does not
    /// map it.
    pub fn licence_of(&self, value: &str) -> LicenceReading {
        let value = fold(value);
        self.licences
            .iter()
            .find(|(held, _)| fold(held) == value)
            .map_or(LicenceReading::Unknown, |(_, code)| {
                LicenceReading::Known(*code)
            })
    }

    /// Whether a fetch of `address` may go to its host.
    /// Only the default port, and no user info, is fetched from.
    pub fn allows(&self, address: &str) -> bool {
        self.allows_authority(address)
            && host_of(address).is_some_and(|host| self.hosts.contains(&host))
    }

    /// No user info and only the default port in `address`.
    fn allows_authority(&self, address: &str) -> bool {
        let authority = address
            .split_once("://")
            .map(|(_, rest)| rest.split(['/', '?', '#', '\\']).next().unwrap_or_default())
            .unwrap_or_default();
        !authority.contains('@')
            && authority
                .rsplit_once(':')
                .is_none_or(|(_, port)| port == "443")
    }

    /// Whether a result's page (or its author's) may be linked: on a
    /// listed host or on the bank's home's host, never fetched.
    pub fn allows_page(&self, address: &str) -> bool {
        self.allows(address)
            || (host_of(address).is_some_and(|host| Some(host) == host_of(&self.home))
                && self.allows_authority(address))
    }

    /// The search request's host.
    pub fn search_host(&self) -> String {
        host_of(&self.search.url.replace(['{', '}'], "")).unwrap_or_default()
    }

    /// The bank's word for `kind`, if the template asks for one.
    pub fn kind_value(&self, kind: FoundKind) -> Option<&str> {
        self.search
            .kind_values
            .iter()
            .find(|(held, _)| *held == kind)
            .map(|(_, value)| value.as_str())
    }

    /// Whether the bank asks for a key.
    pub fn needs_key(&self) -> bool {
        self.search.key.is_some()
    }

    fn validate(&self) -> Result<(), DescriptionError> {
        let name = self.name.trim();
        if name.is_empty()
            || name.chars().count() > DESCRIPTION_NAME_MAX
            || clean_credit(name) != name
        {
            return Err(wrong("name"));
        }
        if let Some(built_in) = BankCode::ALL.into_iter().find(|bank| {
            bank.name().eq_ignore_ascii_case(name) || bank.code().eq_ignore_ascii_case(name)
        }) {
            return Err(DescriptionError::BuiltInName {
                name: built_in.name().to_owned(),
            });
        }
        if self.version == 0 {
            return Err(wrong("version"));
        }
        if !is_https(&self.home) || self.home.contains(char::is_whitespace) {
            return Err(DescriptionError::NotHttps { at: "home".into() });
        }
        if let Some(host) = host_of(&self.home)
            && let Some(why) = host_refusal(&host)
        {
            return Err(DescriptionError::HostRefused { host, why });
        }
        if self.hosts.is_empty() || self.hosts.len() > DESCRIPTION_HOSTS_MAX {
            return Err(wrong("hosts"));
        }
        for host in &self.hosts {
            if let Some(why) = host_refusal(host) {
                return Err(DescriptionError::HostRefused {
                    host: host.clone(),
                    why,
                });
            }
        }
        self.validate_search()?;
        for (at, pointer) in self.pointers() {
            if !is_pointer(pointer) {
                return Err(wrong(at));
            }
        }
        if self.licences.is_empty() {
            return Err(DescriptionError::Missing {
                at: "licences".into(),
            });
        }
        if !(1..=REQUESTS_PER_MINUTE_MAX).contains(&self.requests_per_minute) {
            return Err(wrong("requests_per_minute"));
        }
        if self.cache_hours > CACHE_HOURS_MAX {
            return Err(wrong("cache_hours"));
        }
        Ok(())
    }

    fn validate_search(&self) -> Result<(), DescriptionError> {
        let url = &self.search.url;
        let found = placeholders(url)?;
        if !found.contains(&"{query}") {
            return Err(DescriptionError::NoQuery);
        }
        // Read with its placeholders filled, so only the bank's own
        // address is judged.
        let filled = url.replace(['{', '}'], "");
        if !is_https(url) || url.contains(char::is_whitespace) || url.contains('#') {
            return Err(DescriptionError::NotHttps {
                at: "search.url".into(),
            });
        }
        let authority = filled["https://".len()..]
            .split(['/', '?'])
            .next()
            .unwrap_or_default();
        let raw_host = url["https://".len()..]
            .split(['/', '?'])
            .next()
            .unwrap_or_default();
        if authority.contains(['@', ':', '\\']) || raw_host.contains('{') {
            return Err(wrong("search.url"));
        }
        let host = self.search_host();
        if !self.hosts.contains(&host) {
            return Err(DescriptionError::HostNotListed { host });
        }
        // Two kinds are told apart only by the bank's word for each.
        let asks_kind = found.contains(&"{kind}");
        if (self.kinds.len() > 1 && !asks_kind)
            || (asks_kind
                && self
                    .kinds
                    .iter()
                    .any(|kind| self.kind_value(*kind).is_none()))
        {
            return Err(DescriptionError::Kind);
        }
        if self
            .search
            .kind_values
            .iter()
            .any(|(kind, value)| !self.kinds.contains(kind) || value.trim().is_empty())
        {
            return Err(wrong("search.kind_values"));
        }
        let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
        let parameters: Vec<(String, &str)> = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (percent_decoded(name).to_ascii_lowercase(), value)
            })
            .collect();
        for (name, value) in &parameters {
            let secret = SECRET_WORDS.iter().any(|word| name.contains(word));
            if secret && !value.is_empty() && !PLACEHOLDERS.contains(value) {
                return Err(DescriptionError::LiteralKey {
                    parameter: name.clone(),
                });
            }
        }
        if let Some(key) = &self.search.key {
            let name = key.name.trim();
            if name.is_empty() || !name.bytes().all(token_byte) || name.len() > 64 {
                return Err(wrong("search.key.name"));
            }
            if !key
                .prefix
                .bytes()
                .all(|byte| byte == b' ' || byte.is_ascii_graphic())
                || key.prefix.len() > 40
            {
                return Err(wrong("search.key.prefix"));
            }
            let lower = name.to_ascii_lowercase();
            match key.place {
                KeyPlace::Header => {
                    if FORBIDDEN_HEADERS.contains(&lower.as_str())
                        || lower.starts_with("proxy-")
                        || lower.starts_with("sec-")
                    {
                        return Err(DescriptionError::KeyHeader {
                            name: name.to_owned(),
                        });
                    }
                }
                KeyPlace::Query => {
                    if !key.prefix.is_empty() {
                        return Err(wrong("search.key.prefix"));
                    }
                    if parameters.iter().any(|(held, _)| *held == lower) {
                        return Err(DescriptionError::LiteralKey { parameter: lower });
                    }
                }
            }
        }
        Ok(())
    }

    fn pointers(&self) -> Vec<(&'static str, &str)> {
        let fields = &self.fields;
        let mut pointers = vec![
            ("results", self.results.as_str()),
            ("fields.id", fields.id.as_str()),
            ("fields.page", fields.page.as_str()),
            ("fields.thumbnail", fields.thumbnail.as_str()),
            ("fields.file", fields.file.as_str()),
            ("fields.licence", fields.licence.as_str()),
        ];
        for (at, pointer) in [
            ("fields.title", &fields.title),
            ("fields.author", &fields.author),
            ("fields.author_page", &fields.author_page),
            ("fields.width", &fields.width),
            ("fields.height", &fields.height),
            ("fields.seconds", &fields.seconds),
        ] {
            if let Some(pointer) = pointer {
                pointers.push((at, pointer.as_str()));
            }
        }
        pointers
    }

    /// The description as Bardo writes it: YAML in the format's layout,
    /// every text quoted.
    pub fn to_yaml(&self) -> String {
        let mut out = String::new();
        let line = |out: &mut String, indent: usize, key: &str, value: &str| {
            out.push_str(&" ".repeat(indent));
            out.push_str(key);
            out.push_str(": ");
            out.push_str(value);
            out.push('\n');
        };
        line(&mut out, 0, "format", &DESCRIPTION_FORMAT.to_string());
        line(&mut out, 0, "name", &quoted(&self.name));
        line(&mut out, 0, "version", &self.version.to_string());
        line(&mut out, 0, "home", &quoted(&self.home));
        let kinds: Vec<&str> = self.kinds.iter().map(|kind| kind.code()).collect();
        line(&mut out, 0, "kinds", &format!("[{}]", kinds.join(", ")));
        out.push('\n');
        out.push_str("search:\n");
        line(&mut out, 2, "url", &quoted(&self.search.url));
        if !self.search.kind_values.is_empty() {
            out.push_str("  kind_values:\n");
            for (kind, value) in &self.search.kind_values {
                line(&mut out, 4, kind.code(), &quoted(value));
            }
        }
        if let Some(key) = &self.search.key {
            out.push_str("  key:\n");
            let place = match key.place {
                KeyPlace::Header => "header",
                KeyPlace::Query => "query",
            };
            line(&mut out, 4, "in", place);
            line(&mut out, 4, "name", &quoted(&key.name));
            if !key.prefix.is_empty() {
                line(&mut out, 4, "prefix", &quoted(&key.prefix));
            }
        }
        out.push('\n');
        line(&mut out, 0, "results", &quoted(&self.results));
        out.push_str("fields:\n");
        let fields = &self.fields;
        let all = [
            ("id", Some(&fields.id)),
            ("title", fields.title.as_ref()),
            ("author", fields.author.as_ref()),
            ("author_page", fields.author_page.as_ref()),
            ("page", Some(&fields.page)),
            ("thumbnail", Some(&fields.thumbnail)),
            ("file", Some(&fields.file)),
            ("width", fields.width.as_ref()),
            ("height", fields.height.as_ref()),
            ("seconds", fields.seconds.as_ref()),
            ("licence", Some(&fields.licence)),
        ];
        for (key, pointer) in all {
            if let Some(pointer) = pointer {
                line(&mut out, 2, key, &quoted(pointer));
            }
        }
        out.push('\n');
        out.push_str("licences:\n");
        for (value, code) in &self.licences {
            line(&mut out, 2, &quoted(value), &quoted(&code.code()));
        }
        out.push('\n');
        out.push_str("hosts:\n");
        for host in &self.hosts {
            out.push_str("  - ");
            out.push_str(&quoted(host));
            out.push('\n');
        }
        line(
            &mut out,
            0,
            "requests_per_minute",
            &self.requests_per_minute.to_string(),
        );
        line(&mut out, 0, "cache_hours", &self.cache_hours.to_string());
        out
    }
}

/// `text` in YAML double quotes, escaped.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Trimmed and in lowercase, as licence values are matched.
fn fold(text: &str) -> String {
    text.trim().to_lowercase()
}

fn wrong(at: &str) -> DescriptionError {
    DescriptionError::Wrong { at: at.to_owned() }
}

fn token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

/// Why `host` may not be listed, if it may not.
pub fn host_refusal(host: &str) -> Option<HostRefusal> {
    if host.contains('*') {
        return Some(HostRefusal::Wildcard);
    }
    // A name whose last label is a number (`127.0.0.0x1`, `0x7f.1`) is
    // read as an IPv4 address by browsers and by `getaddrinfo`.
    let last = host.rsplit('.').next().unwrap_or_default();
    let numeric = !last.is_empty()
        && (last.bytes().all(|b| b.is_ascii_digit())
            || last
                .strip_prefix("0x")
                .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit())));
    if is_ip_literal(host) || numeric {
        return Some(HostRefusal::IpLiteral);
    }
    let well_formed = !host.is_empty()
        && host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        });
    if host == "localhost"
        || LOCAL_SUFFIXES
            .iter()
            .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
    {
        return Some(HostRefusal::Local);
    }
    if !well_formed {
        return Some(HostRefusal::Malformed);
    }
    if is_network_host(host) {
        return Some(HostRefusal::Network);
    }
    None
}

/// `text` with each `%XX` read as the byte it stands for, as a server
/// reads a parameter's name.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(if byte == b'+' { b' ' } else { byte });
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `pointer` is a JSON Pointer: empty, or `/` parts with `~`
/// written only as `~0` or `~1`.
fn is_pointer(pointer: &str) -> bool {
    if pointer.is_empty() {
        return true;
    }
    if !pointer.starts_with('/') || pointer.len() > 200 {
        return false;
    }
    let bytes = pointer.as_bytes();
    bytes
        .iter()
        .enumerate()
        .all(|(at, byte)| *byte != b'~' || matches!(bytes.get(at + 1), Some(b'0' | b'1')))
}

/// The placeholders written in `template`, refusing any other `{…}` and an
/// unmatched brace.
pub fn placeholders(template: &str) -> Result<Vec<&'static str>, DescriptionError> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find(['{', '}']) {
        if rest[open..].starts_with('}') {
            return Err(DescriptionError::Placeholder { found: "}".into() });
        }
        let Some(close) = rest[open..].find('}') else {
            return Err(DescriptionError::Placeholder { found: "{".into() });
        };
        let written = &rest[open..open + close + 1];
        let Some(known) = PLACEHOLDERS.iter().find(|known| **known == written) else {
            return Err(DescriptionError::Placeholder {
                found: written.chars().take(40).collect(),
            });
        };
        if !found.contains(known) {
            found.push(*known);
        }
        rest = &rest[open + close + 1..];
    }
    Ok(found)
}

// ---------------------------------------------------------------------
// A profile's custom banks

/// A custom bank as a profile keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomBank {
    pub id: CustomBankId,
    pub owner: ProfileId,
    pub description: BankDescription,
    /// Its *Test search* found results since this description was added:
    /// only then may it be switched on.
    pub tested: bool,
    pub added_at: SystemTime,
}

impl CustomBank {
    pub fn code(&self) -> BankCode {
        BankCode::Custom(self.id)
    }
}

/// Where a profile's custom banks are kept.
pub trait CustomBankRepository: Send + Sync {
    /// `owner`'s custom banks, by name. A stored description this build
    /// no longer reads is left out.
    fn custom_banks(&self, owner: ProfileId) -> Result<Vec<CustomBank>, RepositoryError>;

    /// Adds `bank`, or replaces the one with its id.
    fn save_custom_bank(&self, bank: &CustomBank) -> Result<(), RepositoryError>;

    /// Removes custom bank `id` and its switch. Removing one that is not
    /// there succeeds.
    fn remove_custom_bank(&self, owner: ProfileId, id: CustomBankId)
    -> Result<(), RepositoryError>;

    /// Marks custom bank `id` tested, if its description is still
    /// `description` (a test that ran while it was replaced says nothing
    /// of the new one). Whether it was marked.
    fn mark_custom_bank_tested(
        &self,
        owner: ProfileId,
        id: CustomBankId,
        description: &BankDescription,
    ) -> Result<bool, RepositoryError>;
}

// ---------------------------------------------------------------------
// The licence claim a custom bank's result carries

/// A custom bank's raw licence metadata for a result: its description's
/// name and version, and the licence field's value as it came.
pub fn claim_json(description: &BankDescription, value: &serde_json::Value) -> String {
    serde_json::json!({
        "description": description.name,
        "version": description.version,
        "value": value,
    })
    .to_string()
}

/// The description's name and how it mapped the licence, read from a
/// custom bank's raw licence metadata ([`claim_json`]); `None` for
/// anything else.
pub fn read_claim(raw: &str) -> Option<(String, LicenceMapping)> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let object = value.as_object()?;
    let name = clean_credit(object.get("description")?.as_str()?);
    let version = object.get("version")?.as_u64()?;
    let raw_value = match object.get("value")? {
        serde_json::Value::String(text) => text.trim().to_owned(),
        serde_json::Value::Array(values) => values
            .iter()
            .filter_map(|value| value.as_str().map(str::trim))
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    };
    if name.is_empty() {
        return None;
    }
    Some((
        name.clone(),
        LicenceMapping {
            description: name,
            version: version.to_string(),
            raw_value: raw_value.chars().take(200).collect(),
        },
    ))
}

// ---------------------------------------------------------------------
// Reading: a plain tree first, then the typed description

/// A plain data tree, as both syntaxes read it.
#[derive(Debug, Clone, PartialEq)]
enum Node {
    Null,
    /// The scalar's text; `plain` when it was not quoted (a YAML plain
    /// scalar, or a JSON number or boolean), so it may be a number.
    Scalar {
        text: String,
        plain: bool,
    },
    Seq(Vec<Node>),
    Map(Vec<(String, Node)>),
}

/// How deep a description's tree may go.
const MAX_DEPTH: usize = 16;

enum Frame {
    Seq(Vec<Node>),
    Map {
        entries: Vec<(String, Node)>,
        key: Option<String>,
    },
}

/// Where the frames on `stack` are, plus `key`, for an error.
fn path_of(stack: &[Frame], key: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    for frame in stack {
        match frame {
            Frame::Seq(items) => parts.push(items.len().to_string()),
            Frame::Map { key: Some(key), .. } => parts.push(key.clone()),
            Frame::Map { key: None, .. } => {}
        }
    }
    if let Some(key) = key {
        parts.push(key.to_owned());
    }
    parts.join(".")
}

/// Puts a finished node where it belongs: into the frame on top, or as
/// the root.
fn place(stack: &mut [Frame], root: &mut Option<Node>, node: Node) -> Result<(), DescriptionError> {
    let Some((top, below)) = stack.split_last_mut() else {
        *root = Some(node);
        return Ok(());
    };
    match top {
        Frame::Seq(items) => items.push(node),
        Frame::Map { entries, key } => match key.take() {
            Some(name) => entries.push((name, node)),
            None => {
                let Node::Scalar { text, .. } = node else {
                    return Err(DescriptionError::Wrong {
                        at: path_of(below, None),
                    });
                };
                if entries.iter().any(|(held, _)| *held == text) {
                    return Err(DescriptionError::Duplicate {
                        at: path_of(below, Some(&text)),
                    });
                }
                *key = Some(text);
            }
        },
    }
    Ok(())
}

/// Whether a plain YAML scalar is null (the core schema's spellings).
fn yaml_null(text: &str) -> bool {
    matches!(text, "" | "~" | "null" | "Null" | "NULL")
}

fn yaml_tree(text: &str) -> Result<Node, DescriptionError> {
    let mut stack: Vec<Frame> = Vec::new();
    let mut root: Option<Node> = None;
    let mut documents = 0;
    for event in Parser::new_from_str(text) {
        let (event, span) = event.map_err(|error| DescriptionError::Syntax {
            line: Some(error.marker().line()),
        })?;
        let feature = |anchor: usize, tagged: bool| {
            if anchor != 0 {
                Err(DescriptionError::Feature(YamlFeature::Anchor))
            } else if tagged {
                Err(DescriptionError::Feature(YamlFeature::Tag))
            } else {
                Ok(())
            }
        };
        match event {
            Event::DocumentStart(_) => {
                documents += 1;
                if documents > 1 {
                    return Err(DescriptionError::Feature(YamlFeature::Documents));
                }
            }
            Event::Alias(_) => return Err(DescriptionError::Feature(YamlFeature::Alias)),
            Event::Scalar(value, style, anchor, tag) => {
                feature(anchor, tag.is_some())?;
                let plain = style == ScalarStyle::Plain;
                let node = if plain && yaml_null(&value) {
                    Node::Null
                } else {
                    Node::Scalar {
                        text: value.into_owned(),
                        plain,
                    }
                };
                place(&mut stack, &mut root, node)?;
            }
            Event::SequenceStart(anchor, ref tag) | Event::MappingStart(anchor, ref tag) => {
                feature(anchor, tag.is_some())?;
                if let Some(Frame::Map { key: None, .. }) = stack.last() {
                    // A key that is a list or a map.
                    return Err(DescriptionError::Wrong {
                        at: path_of(&stack, None),
                    });
                }
                if stack.len() >= MAX_DEPTH {
                    return Err(DescriptionError::Syntax {
                        line: Some(span.start.line()),
                    });
                }
                stack.push(if matches!(event, Event::SequenceStart(..)) {
                    Frame::Seq(Vec::new())
                } else {
                    Frame::Map {
                        entries: Vec::new(),
                        key: None,
                    }
                });
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let node = match stack.pop() {
                    Some(Frame::Seq(items)) => Node::Seq(items),
                    Some(Frame::Map { entries, .. }) => Node::Map(entries),
                    None => return Err(DescriptionError::Syntax { line: None }),
                };
                place(&mut stack, &mut root, node)?;
            }
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => {}
        }
    }
    Ok(root.unwrap_or(Node::Null))
}

/// Reads JSON into a [`Node`], refusing a key written twice in one object
/// (which `serde_json`'s own value would quietly keep the last of).
struct JsonSeed<'a> {
    duplicate: &'a RefCell<Option<String>>,
    path: String,
    depth: usize,
}

impl<'de> DeserializeSeed<'de> for JsonSeed<'_> {
    type Value = Node;

    fn deserialize<D: de::Deserializer<'de>>(self, deserializer: D) -> Result<Node, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for JsonSeed<'_> {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Node, E> {
        Ok(Node::Scalar {
            text: value.to_string(),
            plain: true,
        })
    }

    fn visit_i64<E>(self, value: i64) -> Result<Node, E> {
        Ok(Node::Scalar {
            text: value.to_string(),
            plain: true,
        })
    }

    fn visit_u64<E>(self, value: u64) -> Result<Node, E> {
        Ok(Node::Scalar {
            text: value.to_string(),
            plain: true,
        })
    }

    fn visit_f64<E>(self, value: f64) -> Result<Node, E> {
        // `1.0` stays `1.0`, so a number with a point is never a whole one.
        Ok(Node::Scalar {
            text: format!("{value:?}"),
            plain: true,
        })
    }

    fn visit_str<E>(self, value: &str) -> Result<Node, E> {
        Ok(Node::Scalar {
            text: value.to_owned(),
            plain: false,
        })
    }

    fn visit_unit<E>(self) -> Result<Node, E> {
        Ok(Node::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
        if self.depth >= MAX_DEPTH {
            return Err(de::Error::custom("too deep"));
        }
        let mut items = Vec::new();
        loop {
            let seed = JsonSeed {
                duplicate: self.duplicate,
                path: format!("{}.{}", self.path, items.len()),
                depth: self.depth + 1,
            };
            match seq.next_element_seed(seed)? {
                Some(item) => items.push(item),
                None => break,
            }
        }
        Ok(Node::Seq(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        if self.depth >= MAX_DEPTH {
            return Err(de::Error::custom("too deep"));
        }
        let mut entries: Vec<(String, Node)> = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            let path = if self.path.is_empty() {
                key.clone()
            } else {
                format!("{}.{key}", self.path)
            };
            if entries.iter().any(|(held, _)| *held == key) {
                *self.duplicate.borrow_mut() = Some(path);
                return Err(de::Error::custom("duplicate key"));
            }
            let value = map.next_value_seed(JsonSeed {
                duplicate: self.duplicate,
                path,
                depth: self.depth + 1,
            })?;
            entries.push((key, value));
        }
        Ok(Node::Map(entries))
    }
}

fn json_tree(text: &str) -> Result<Node, DescriptionError> {
    let duplicate = RefCell::new(None);
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let seed = JsonSeed {
        duplicate: &duplicate,
        path: String::new(),
        depth: 0,
    };
    let read = seed
        .deserialize(&mut deserializer)
        .and_then(|node| deserializer.end().map(|()| node));
    match read {
        Ok(node) => Ok(node),
        Err(error) => Err(match duplicate.into_inner() {
            Some(at) => DescriptionError::Duplicate { at },
            None => DescriptionError::Syntax {
                line: Some(error.line()).filter(|line| *line > 0),
            },
        }),
    }
}

/// A map's entries being read: every key taken is marked, and one left
/// over is unknown.
struct Entries<'a> {
    at: String,
    entries: &'a [(String, Node)],
    taken: Vec<bool>,
}

impl<'a> Entries<'a> {
    fn of(node: &'a Node, at: &str) -> Result<Self, DescriptionError> {
        match node {
            Node::Map(entries) => Ok(Self {
                at: at.to_owned(),
                entries,
                taken: vec![false; entries.len()],
            }),
            Node::Null => Err(DescriptionError::Missing { at: at.to_owned() }),
            _ => Err(wrong(at)),
        }
    }

    fn path(&self, key: &str) -> String {
        if self.at.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.at)
        }
    }

    /// The value at `key`, `None` when missing or null.
    fn take(&mut self, key: &str) -> Option<&'a Node> {
        let at = self.entries.iter().position(|(held, _)| held == key)?;
        self.taken[at] = true;
        Some(&self.entries[at].1).filter(|node| **node != Node::Null)
    }

    fn need(&mut self, key: &str) -> Result<&'a Node, DescriptionError> {
        self.take(key)
            .ok_or_else(|| DescriptionError::Missing { at: self.path(key) })
    }

    fn text(&mut self, key: &str) -> Result<String, DescriptionError> {
        let node = self.need(key)?;
        text_of(node, &self.path(key))
    }

    fn some_text(&mut self, key: &str) -> Result<Option<String>, DescriptionError> {
        match self.take(key) {
            Some(node) => text_of(node, &self.path(key)).map(Some),
            None => Ok(None),
        }
    }

    fn number(&mut self, key: &str) -> Result<Option<u32>, DescriptionError> {
        let Some(node) = self.take(key) else {
            return Ok(None);
        };
        match node {
            Node::Scalar { text, plain: true } if text.bytes().all(|b| b.is_ascii_digit()) => text
                .parse::<u32>()
                .map(Some)
                .map_err(|_| wrong(&self.path(key))),
            _ => Err(wrong(&self.path(key))),
        }
    }

    /// Fails on the first key no `take` asked for.
    fn done(self) -> Result<(), DescriptionError> {
        match self.taken.iter().position(|taken| !taken) {
            Some(at) => Err(DescriptionError::Unknown {
                at: self.path(&self.entries[at].0),
            }),
            None => Ok(()),
        }
    }
}

fn text_of(node: &Node, at: &str) -> Result<String, DescriptionError> {
    match node {
        Node::Scalar { text, .. } if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        Node::Scalar { .. } | Node::Null => Err(DescriptionError::Missing { at: at.to_owned() }),
        _ => Err(wrong(at)),
    }
}

fn kind_of(text: &str, at: &str) -> Result<FoundKind, DescriptionError> {
    FoundKind::from_code(text).ok_or_else(|| wrong(at))
}

/// The typed description from a tree, without the rules across fields.
fn typed(tree: &Node) -> Result<BankDescription, DescriptionError> {
    let mut top = Entries::of(tree, "")?;
    // The format first: a later format is said as such, not as a list of
    // keys this build does not know.
    let format = top.need("format")?;
    match format {
        Node::Scalar { text, plain: true } if text == "1" => {}
        // `"1"`: the right format written as text.
        Node::Scalar { text, .. } if text == "1" => return Err(wrong("format")),
        Node::Scalar { text, .. } => {
            return Err(DescriptionError::Format {
                found: text.chars().take(20).collect(),
            });
        }
        _ => return Err(wrong("format")),
    }
    let name = top.text("name")?;
    let version = top.number("version")?.ok_or(DescriptionError::Missing {
        at: "version".into(),
    })?;
    let home = top.text("home")?;
    let kinds = match top.need("kinds")? {
        Node::Seq(items) if !items.is_empty() => {
            let mut kinds = Vec::new();
            for (at, item) in items.iter().enumerate() {
                let path = format!("kinds.{at}");
                let kind = kind_of(&text_of(item, &path)?, &path)?;
                if kinds.contains(&kind) {
                    return Err(DescriptionError::Duplicate { at: path });
                }
                kinds.push(kind);
            }
            kinds
        }
        _ => return Err(wrong("kinds")),
    };
    let search = {
        let mut search = Entries::of(top.need("search")?, "search")?;
        let url = search.text("url")?;
        let mut kind_values = Vec::new();
        if let Some(node) = search.take("kind_values") {
            let mut values = Entries::of(node, "search.kind_values")?;
            for kind in FoundKind::ALL {
                if let Some(value) = values.some_text(kind.code())? {
                    kind_values.push((kind, value));
                }
            }
            values.done()?;
        }
        let key = match search.take("key") {
            Some(node) => {
                let mut key = Entries::of(node, "search.key")?;
                let place = match key.text("in")?.as_str() {
                    "header" => KeyPlace::Header,
                    "query" => KeyPlace::Query,
                    _ => return Err(wrong("search.key.in")),
                };
                let name = key.text("name")?;
                // Its spaces are kept: `Key ` and `Bearer ` end with one.
                let prefix = match key.take("prefix") {
                    Some(Node::Scalar { text, .. }) => text.clone(),
                    Some(_) => return Err(wrong("search.key.prefix")),
                    None => String::new(),
                };
                key.done()?;
                Some(KeySpot {
                    place,
                    name,
                    prefix,
                })
            }
            None => None,
        };
        search.done()?;
        SearchTemplate {
            url,
            kind_values,
            key,
        }
    };
    let results = match top.need("results")? {
        Node::Scalar { text, .. } => text.trim().to_owned(),
        _ => return Err(wrong("results")),
    };
    let fields = {
        let mut fields = Entries::of(top.need("fields")?, "fields")?;
        let typed = ResultFields {
            id: fields.text("id")?,
            title: fields.some_text("title")?,
            author: fields.some_text("author")?,
            author_page: fields.some_text("author_page")?,
            page: fields.text("page")?,
            thumbnail: fields.text("thumbnail")?,
            file: fields.text("file")?,
            width: fields.some_text("width")?,
            height: fields.some_text("height")?,
            seconds: fields.some_text("seconds")?,
            licence: fields.text("licence")?,
        };
        fields.done()?;
        typed
    };
    let licences = {
        let mut licences: Vec<(String, LicenceCode)> = Vec::new();
        let Node::Map(entries) = top.need("licences")? else {
            return Err(wrong("licences"));
        };
        for (value, code) in entries {
            let at = format!("licences.{value}");
            let value = value.trim().to_owned();
            if value.is_empty() || value.chars().count() > 200 {
                return Err(wrong("licences"));
            }
            if licences.iter().any(|(held, _)| fold(held) == fold(&value)) {
                return Err(DescriptionError::Duplicate { at });
            }
            let code = text_of(code, &at)?;
            let known = match read_licence(&code) {
                LicenceReading::Known(known) if !bank_own(known) => known,
                LicenceReading::Known(_) | LicenceReading::Refused(_) => {
                    return Err(DescriptionError::LicenceRefused { value, code });
                }
                LicenceReading::Unknown => {
                    return Err(DescriptionError::LicenceUnknown { value, code });
                }
            };
            licences.push((value, known));
        }
        licences
    };
    let hosts = match top.need("hosts")? {
        Node::Seq(items) => {
            let mut hosts: Vec<String> = Vec::new();
            for (at, item) in items.iter().enumerate() {
                let host = text_of(item, &format!("hosts.{at}"))?
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if hosts.contains(&host) {
                    return Err(DescriptionError::Duplicate {
                        at: format!("hosts.{at}"),
                    });
                }
                hosts.push(host);
            }
            hosts
        }
        _ => return Err(wrong("hosts")),
    };
    let requests_per_minute = top
        .number("requests_per_minute")?
        .unwrap_or(REQUESTS_PER_MINUTE_DEFAULT);
    let cache_hours = top.number("cache_hours")?.unwrap_or(0);
    top.done()?;
    Ok(BankDescription {
        name,
        version,
        home,
        kinds,
        search,
        results,
        fields,
        licences,
        hosts,
        requests_per_minute,
        cache_hours,
    })
}

/// A licence that belongs to one bank (with that bank's own conditions),
/// which a custom bank may not claim.
fn bank_own(code: LicenceCode) -> bool {
    matches!(
        code,
        LicenceCode::Pexels | LicenceCode::Pixabay | LicenceCode::UsGov
    )
}

#[cfg(test)]
pub(crate) mod tests;
