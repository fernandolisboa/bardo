//! What was asked and which recording answered: the evidence of a run, and
//! the players' only memory. A Bardo closed half-way and opened again, or
//! its background agent beside it, goes on where the log says.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::cassette::{Cassettes, Origin};
use crate::matching::Parts;

/// The log's name, in the folder of the cassettes.
pub const LOG: &str = "requests.jsonl";

/// One request. Keys and tokens are cut to their last four characters, an
/// address inside a value loses its query,
/// long texts to their start.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub at_ms: u64,
    pub outcome: Outcome,
    /// The cassette, which of its plays, and the step, both from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub played: Option<Played>,
    /// Why nothing answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub method: String,
    pub host: String,
    pub path: String,
    pub query: Map<String, Value>,
    pub headers: Map<String, Value>,
    pub body: Value,
    pub body_bytes: usize,
    /// What the body holds that none may: see [`crate::NEVER_SENT`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Answered,
    /// The cassette plays a request that gets no answer.
    Failed,
    /// No cassette expects it: the journey fails.
    Unmatched,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    pub cassette: String,
    pub play: u32,
    pub step: usize,
    pub origin: Origin,
}

impl Entry {
    pub(crate) fn of(parts: &Parts) -> Self {
        let named = |held: &[(String, String)]| {
            held.iter()
                .map(|(name, value)| (name.clone(), Value::String(shown(name, value))))
                .collect()
        };
        Self {
            at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis() as u64),
            outcome: Outcome::Unmatched,
            played: None,
            reason: None,
            method: parts.method.clone(),
            host: parts.host.clone(),
            path: parts.path.clone(),
            query: named(&parts.query),
            headers: named(&parts.headers),
            body: shown_body("", &parts.body),
            body_bytes: parts.body_bytes,
            holds: Vec::new(),
        }
    }

    pub fn address(&self) -> String {
        format!("{} {}{}", self.method, self.host, self.path)
    }
}

/// The most characters of a text the log keeps: of words, a whole prompt;
/// of a file written in letters, its start.
const KEPT: usize = 300;
const KEPT_WORDS: usize = 12_000;

fn shown(name: &str, value: &str) -> String {
    if is_secret(name) {
        let last: Vec<char> = value.chars().rev().take(4).collect();
        return if value.chars().count() < 12 {
            "…".into()
        } else {
            format!("…{}", last.into_iter().rev().collect::<String>())
        };
    }
    let value = &without_queries(value);
    let long = value.chars().count();
    let words = value.chars().take(KEPT).any(char::is_whitespace);
    let kept = if words { KEPT_WORDS } else { KEPT };
    if long <= kept {
        return value.to_owned();
    }
    let start: String = value.chars().take(kept).collect();
    format!("{start}… ({long} characters)")
}

/// `text` with the query of every address in it left out: a signed link
/// carries its key and signature there, whatever its field is called.
fn without_queries(text: &str) -> String {
    let ends = |c: char| c.is_whitespace() || "\"<>\\".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let end = rest[at..].find(ends).map_or(rest.len(), |end| at + end);
        match rest[at..end].find('?') {
            Some(query) => {
                out.push_str(&rest[..at + query]);
                out.push_str("?…");
            }
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "key",
        "auth",
        "token",
        "secret",
        "cookie",
        "signature",
        "credential",
        "password",
        "verifier",
        "assertion",
    ]
    .iter()
    .any(|part| name.contains(part))
        || ["code", "sig", "upload_id"].contains(&name.as_str())
}

fn shown_body(name: &str, value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(shown(name, text)),
        Value::Array(all) => all.iter().map(|one| shown_body(name, one)).collect(),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, one)| (name.clone(), shown_body(name, one)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The log, held by this player alone until it is dropped.
pub(crate) struct Held {
    file: File,
    pub entries: Vec<Entry>,
    /// A process that ended while writing left a line without its end.
    torn: bool,
}

impl Held {
    pub(crate) fn open(folder: &Path) -> std::io::Result<Self> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(folder.join(LOG))?;
        file.lock()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Self {
            entries: read(&text),
            torn: !text.is_empty() && !text.ends_with('\n'),
            file,
        })
    }

    pub(crate) fn write(&mut self, entry: &Entry) -> std::io::Result<()> {
        let mut line = String::new();
        if self.torn {
            line.push('\n');
        }
        line.push_str(&serde_json::to_string(entry)?);
        line.push('\n');
        self.file.write_all(line.as_bytes())?;
        self.file.flush()
    }
}

fn read(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Every request written down in `folder`, in order.
pub fn entries(folder: &Path) -> std::io::Result<Vec<Entry>> {
    match std::fs::read(folder.join(LOG)) {
        Ok(bytes) => Ok(read(&String::from_utf8_lossy(&bytes))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// What a run of the cassettes in a folder came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub requests: usize,
    /// Lines of the log that cannot be read: a process ended while writing
    /// one, and what it asked is not known.
    pub unreadable: usize,
    /// Requests nothing was recorded for, each with why. Any of them
    /// fails the journey.
    pub unmatched: Vec<String>,
    /// Requests whose body held what none may, each with what. Any of them
    /// fails the journey.
    pub private: Vec<String>,
    /// Cassettes left before their last step (a job stopped half-way).
    pub unfinished: Vec<String>,
    pub never_played: Vec<String>,
    /// How many of the cassettes that played are captured, how many
    /// written.
    pub played_by_origin: BTreeMap<&'static str, usize>,
}

/// Reads what happened in `folder`.
pub fn report(folder: &Path) -> anyhow::Result<Report> {
    let cassettes = Cassettes::read(&folder.join(crate::library::PACKED))?;
    let text = match std::fs::read(folder.join(LOG)) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error).context("reading the requests' log"),
    };
    let entries = read(&text);
    let mut reached: BTreeMap<(&str, u32), usize> = BTreeMap::new();
    for played in entries.iter().filter_map(|entry| entry.played.as_ref()) {
        reached.insert((&played.cassette, played.play), played.step);
    }
    let played: BTreeSet<&str> = reached.keys().map(|(id, _)| *id).collect();
    let mut by_origin = BTreeMap::from([("captured", 0), ("written", 0)]);
    let mut unfinished = Vec::new();
    let mut never_played = Vec::new();
    for cassette in &cassettes.cassette {
        if !played.contains(cassette.id.as_str()) {
            never_played.push(cassette.id.clone());
            continue;
        }
        *by_origin.entry(cassette.origin.code()).or_default() += 1;
        if reached
            .iter()
            .any(|((id, _), step)| *id == cassette.id && step + 1 < cassette.step.len())
        {
            unfinished.push(cassette.id.clone());
        }
    }
    Ok(Report {
        requests: entries.len(),
        unreadable: text.lines().count() - entries.len(),
        unmatched: entries
            .iter()
            .filter(|entry| entry.outcome == Outcome::Unmatched)
            .map(|entry| {
                format!(
                    "{}: {}",
                    entry.address(),
                    entry.reason.as_deref().unwrap_or_default()
                )
            })
            .collect(),
        private: entries
            .iter()
            .filter(|entry| !entry.holds.is_empty())
            .map(|entry| format!("{}: {}", entry.address(), entry.holds.join(", ")))
            .collect(),
        unfinished,
        never_played,
        played_by_origin: by_origin,
    })
}
