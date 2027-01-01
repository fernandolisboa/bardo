//! Live exchanges made into cassettes: what tells an account, a request or
//! a signed link apart is replaced by a stand-in of the same shape, media
//! by the repository's own, and each answer's shape is held against the
//! one written from the provider's page (the contract check).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Context as _;
use bardo_replay::{
    Answer, Came, Cassette, Cassettes, Exchange, Library, Media, Origin, PlayedBy, Step, fits,
};
use serde_json::Value;

use super::gate::{Placeholder, Secrets};
use super::run::Take;

/// The only headers an adapter reads; the others may name an account.
const HEADERS: [&str; 12] = [
    "content-type",
    "content-length",
    "location",
    "retry-after",
    "x-should-retry",
    "character-cost",
    "x-goog-upload-url",
    "x-goog-upload-chunk-granularity",
    "x-goog-upload-size-received",
    "x-goog-upload-status",
    "x-ratelimit-remaining",
    "x-ratelimit-reset",
];

/// Whose ids are everyone's: a video's, a picture's in a bank.
const PUBLIC: [&str; 10] = [
    "www.googleapis.com",
    "api.github.com",
    "commons.wikimedia.org",
    "images-api.nasa.gov",
    "api.openverse.org",
    "www.youtube.com",
    "www.tiktok.com",
    "vimeo.com",
    "publish.x.com",
    "storage.googleapis.com",
];

/// Where the answers go, from the repository's root.
const FOLDER: &str = "e2e/qa/cassettes/captured";

/// How the stand-in of what names an account starts.
const ACCOUNT: &str = "qa-account-";

/// `text` with `word` replaced where it stands alone: an account's or a
/// voice's name may be a piece of an ordinary word.
fn replace_word(text: &str, word: &str, instead: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(word) {
        let end = at + word.len();
        let joined = text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
            || text[end..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
        if !joined {
            out.push_str(&text[from..at]);
            out.push_str(instead);
            from = end;
        }
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
#[test]
fn a_name_is_replaced_where_it_stands_alone() {
    let text = r#"{"name":"Mint"} Mint's Minted."#;
    let clean = replace_word(text, "Mint", "qa-account-1");
    assert_eq!(clean, r#"{"name":"qa-account-1"} qa-account-1's Minted."#);
}

pub struct Scrubber<'a> {
    secrets: &'a Secrets,
    placeholders: &'a [Placeholder],
    /// Each value replaced so far and its stand-in, everywhere the same.
    swaps: BTreeMap<String, String>,
}

impl<'a> Scrubber<'a> {
    pub fn new(secrets: &'a Secrets, placeholders: &'a [Placeholder]) -> Self {
        Self {
            secrets,
            placeholders,
            swaps: BTreeMap::new(),
        }
    }

    /// `text` without anything the gate would stop.
    pub fn clean(&self, text: &str) -> String {
        let mut text = text.to_owned();
        // The longest first: a file's address holds its name.
        let mut swaps: Vec<_> = self.swaps.iter().collect();
        swaps.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
        for (value, instead) in swaps {
            text = if instead.starts_with(ACCOUNT) {
                replace_word(&text, value, instead)
            } else {
                text.replace(value.as_str(), instead)
            };
        }
        for one in self.placeholders {
            // What a swap already put in place keeps its shape.
            text = one
                .pattern
                .replace_all(&text, |found: &regex::Captures<'_>| {
                    let found = &found[0];
                    if self.swaps.values().any(|instead| instead.contains(found)) {
                        found.to_owned()
                    } else {
                        one.placeholder.clone()
                    }
                })
                .into_owned();
        }
        self.secrets.blank(&text)
    }

    pub fn learn_all(&mut self, exchanges: &[Exchange]) {
        for exchange in exchanges {
            if let Came::Answer { answer, .. } = &exchange.came {
                self.learn(&exchange.host, answer);
            }
        }
    }

    /// Learns what to replace from an answer of `host`.
    fn learn(&mut self, host: &str, answer: &Answer) {
        if PUBLIC.contains(&host) {
            return;
        }
        for (name, value) in &answer.headers {
            if name == "x-goog-upload-url" || name == "location" {
                self.learn_link(host, value);
            }
        }
        for value in values(&answer.body) {
            self.learn_value(host, "", &value);
        }
    }

    fn learn_value(&mut self, host: &str, name: &str, value: &Value) {
        match value {
            Value::Object(fields) => {
                let own_voice = fields.contains_key("voice_id")
                    && fields.get("category").and_then(Value::as_str) != Some("premade");
                for (field, value) in fields {
                    match value.as_str() {
                        Some(text)
                            if (own_voice && ["name", "description"].contains(&field.as_str()))
                                || is_account(field) =>
                        {
                            self.swap_whole(text);
                        }
                        _ => self.learn_value(host, field, value),
                    }
                }
            }
            Value::Array(all) => all
                .iter()
                .for_each(|value| self.learn_value(host, name, value)),
            Value::String(text) if text.starts_with("https://") => self.learn_link(host, text),
            Value::String(text) if names_something(name) && is_opaque(text) => {
                let instead = alike(text);
                self.swaps.entry(text.clone()).or_insert(instead);
            }
            Value::Number(number) if names_something(name) => {
                let text = number.to_string();
                if text.len() >= 8 {
                    let instead = alike(&text);
                    self.swaps.entry(text).or_insert(instead);
                }
            }
            _ => {}
        }
    }

    fn swap_whole(&mut self, text: &str) {
        // A word this short is in every answer: only the account's own.
        if text.chars().count() >= 4 {
            let next = format!("{ACCOUNT}{}", self.swaps.len() + 1);
            self.swaps.entry(text.to_owned()).or_insert(next);
        }
    }

    /// A link to a provider's store goes to a made-up host; one to its API
    /// keeps its host, with its file's name replaced and no query.
    fn learn_link(&mut self, host: &str, link: &str) {
        let Some((there, path, query)) = split(link) else {
            return;
        };
        if there == host {
            for piece in path.split('/').filter(|piece| is_opaque(piece)) {
                self.swaps
                    .entry(piece.to_owned())
                    .or_insert_with(|| alike(piece));
            }
            for (_, value) in form(&query) {
                if is_opaque(&value) {
                    let instead = alike(&value);
                    self.swaps.entry(value).or_insert(instead);
                }
            }
            return;
        }
        if PUBLIC.contains(&there.as_str()) && query.is_empty() {
            return;
        }
        if !self.swaps.contains_key(link) {
            let kind = path
                .rsplit_once('.')
                .map(|(_, kind)| kind)
                .filter(|kind| kind.len() <= 4 && kind.chars().all(|c| c.is_ascii_alphanumeric()));
            let next = format!(
                "https://media.captured.example/{:016x}{}",
                print(link.as_bytes()),
                kind.map(|kind| format!(".{kind}")).unwrap_or_default()
            );
            self.swaps.insert(link.to_owned(), next);
        }
    }

    /// Whether an answer gave this address, or a piece of it.
    fn holds_a_name(&self, host: &str, path: &str) -> bool {
        let whole = format!("https://{host}{path}");
        self.swaps
            .keys()
            .any(|name| path.contains(name.as_str()) || name.starts_with(&whole))
    }

    /// Where an exchange went, as its cassette says it.
    fn place(&self, exchange: &Exchange) -> (String, String) {
        let bare = format!("https://{}{}", exchange.host, exchange.path);
        let stored = self
            .swaps
            .iter()
            .find(|(link, _)| {
                split(link)
                    .is_some_and(|(host, path, _)| host == exchange.host && path == exchange.path)
                    && !link.is_empty()
            })
            .map(|(_, instead)| instead.clone())
            .and_then(|instead| split(&instead));
        match stored {
            Some((host, path, _)) => (host, path),
            None => {
                let (host, path, _) = split(&self.clean(&bare)).unwrap_or((
                    exchange.host.clone(),
                    exchange.path.clone(),
                    String::new(),
                ));
                (host, path)
            }
        }
    }
}

fn names_something(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["id", "name", "uri", "handle", "reference"].contains(&name.as_str())
        || name.ends_with("_id")
        || name.ends_with("_ids")
        || name.ends_with("responseid")
}

fn is_account(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "email",
        "owner",
        "user_name",
        "username",
        "first_name",
        "workspace_name",
        "account_name",
        "organization",
        "organization_name",
        "public_owner_id",
        "user_id",
        "xi_api_key",
    ]
    .contains(&name.as_str())
}

/// A made-up name: letters and digits, and nothing a person would write.
fn is_opaque(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_/.:".contains(c);
    text.len() >= 8
        && text.chars().all(plain)
        && text.chars().any(|c| c.is_ascii_digit())
        // A model's name is short words with a version.
        && text
            .split(['-', '_', '/', '.', ':'])
            .any(|piece| piece.len() >= 8 && piece.chars().any(|c| c.is_ascii_digit())
                || piece.len() >= 12)
}

/// Another text of the same shape: a digit for a digit, a letter for a
/// letter (hexadecimal stays so), the same one for the same text. A prefix
/// that names a kind (`files/`, `req_`) stays.
fn alike(text: &str) -> String {
    let mut state = print(text.as_bytes()) | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u32
    };
    let kept = text
        .rfind(['/', '_', ':'])
        .filter(|at| text[..*at].chars().all(|c| !c.is_ascii_digit()) && text.len() - at > 6)
        .map_or(0, |at| at + 1);
    let hex = text[kept..]
        .chars()
        .all(|c| c.is_ascii_hexdigit() || c == '-');
    let letters: u32 = if hex { 6 } else { 26 };
    let mut out = text[..kept].to_owned();
    for c in text[kept..].chars() {
        out.push(match c {
            '0'..='9' => (b'1' + (next() % 9) as u8) as char,
            'a'..='z' => (b'a' + (next() % letters) as u8) as char,
            'A'..='Z' => (b'A' + (next() % letters) as u8) as char,
            other => other,
        });
    }
    out
}

fn print(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Host, path and query of a link.
fn split(link: &str) -> Option<(String, String, String)> {
    let rest = link.split_once("://")?.1;
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let path = if path.is_empty() { "/" } else { path };
    Some((host.to_ascii_lowercase(), path.into(), query.into()))
}

fn form(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// The JSON values of an answer: its body, or each event of a stream.
fn values(body: &[u8]) -> Vec<Value> {
    if let Ok(value) = serde_json::from_slice(body) {
        return vec![value];
    }
    std::str::from_utf8(body)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .filter_map(|data| serde_json::from_str(data.trim()).ok())
        .collect()
}

/// A field that differs from what the provider's page led to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub cassette: String,
    pub step: usize,
    pub what: String,
}

pub struct Recorded {
    pub cassettes: Cassettes,
    /// Each answer's file, from the repository's root.
    pub files: Vec<(String, Vec<u8>)>,
    pub findings: Vec<Finding>,
}

/// The cassettes `takes` recorded among `exchanges`.
pub fn record(
    exchanges: &[Exchange],
    takes: &[Take],
    library: &Library,
    root: &Path,
    scrubber: &mut Scrubber<'_>,
    day: &str,
) -> anyhow::Result<Recorded> {
    let mut recorded = Recorded {
        cassettes: Cassettes::default(),
        files: Vec::new(),
        findings: Vec::new(),
    };
    scrubber.learn_all(exchanges);
    for take in takes {
        let own = &exchanges[take.from.min(exchanges.len())..take.to.min(exchanges.len())];
        let is_apart = |one: &&Exchange| {
            take.apart
                .as_ref()
                .is_some_and(|(piece, _)| one.path.contains(piece.as_str()))
        };
        let main: Vec<&Exchange> = own.iter().filter(|one| !is_apart(one)).collect();
        write_down(
            &take.cassette,
            &main,
            library,
            root,
            scrubber,
            day,
            &mut recorded,
        )?;
        if let Some((_, other)) = &take.apart
            && !other.is_empty()
        {
            let apart: Vec<&Exchange> = own.iter().filter(is_apart).collect();
            write_down(other, &apart, library, root, scrubber, day, &mut recorded)?;
        }
    }
    Ok(recorded)
}

fn write_down(
    id: &str,
    exchanges: &[&Exchange],
    library: &Library,
    root: &Path,
    scrubber: &Scrubber<'_>,
    day: &str,
    recorded: &mut Recorded,
) -> anyhow::Result<()> {
    let written = library
        .get(id)
        .with_context(|| format!("{id} is not a cassette of e2e/qa/cassettes"))?;
    let kept = worth_keeping(exchanges);
    if kept.is_empty() {
        return Ok(());
    }
    let mut steps = Vec::new();
    let mut from = 0;
    for (at, (exchange, answer)) in kept.iter().enumerate() {
        let (host, mut path) = scrubber.place(exchange);
        // The written step it stands for gives the fields that decide its
        // answer: the next of the same address, or the last one.
        let same = |step: &&Step| goes_to(step, exchange);
        let model = written.step[from.min(written.step.len())..]
            .iter()
            .enumerate()
            .find(|(_, step)| same(step))
            .map(|(index, step)| (from + index, step))
            .or_else(|| {
                let index = written.step.iter().rposition(|step| same(&step))?;
                Some((index, &written.step[index]))
            });
        if let Some((index, _)) = model {
            from = index + 1;
        }
        let model = model.map(|(_, step)| step);
        // The provider's own word for the address, not a made-up name.
        if !scrubber.holds_a_name(&exchange.host, &exchange.path)
            && model.is_some_and(|step| step.path.as_ref() == Some(&exchange.path))
        {
            path.clone_from(&exchange.path);
        }
        let name = format!("{FOLDER}/{id}/{}.http", at + 1);
        let (bytes, media) = answer_file(answer, model, scrubber);
        if let Some(step) = model
            && let Some(before) = before(root, step)
        {
            for what in differs(&before, answer) {
                recorded.findings.push(Finding {
                    cassette: id.to_owned(),
                    step: at + 1,
                    what,
                });
            }
        }
        let keep = |pattern: &Option<String>, live: String| match pattern {
            Some(pattern) if pattern.contains('{') && fits(pattern, &live, true) => pattern.clone(),
            _ => live,
        };
        steps.push(Step {
            method: Some(exchange.method.clone()),
            host: Some(model.map_or(host.clone(), |step| keep(&step.host, host.clone()))),
            path: Some(model.map_or(path.clone(), |step| keep(&step.path, path.clone()))),
            answer: Some(name.clone()),
            many: model.is_some_and(|step| step.many),
            media,
            query: model.map(|step| step.query.clone()).unwrap_or_default(),
            headers: model.map(|step| step.headers.clone()).unwrap_or_default(),
            body: model.map(|step| step.body.clone()).unwrap_or_default(),
            ..Step::default()
        });
        recorded.files.push((name, bytes));
    }
    recorded.cassettes.cassette.retain(|one| one.id != id);
    recorded.cassettes.cassette.push(Cassette {
        id: id.to_owned(),
        call: written.call.clone(),
        auth: written.auth.clone(),
        player: PlayedBy::Transport,
        origin: Origin::Captured,
        captured_on: Some(day.to_owned()),
        capture: true,
        why_not_captured: None,
        plays: written.plays,
        step: steps,
    });
    Ok(())
}

/// Requests no recording was planned for, as cassettes to be finished by
/// hand: Bardo's own calls in the videos it makes.
pub fn drafts(
    step: &str,
    exchanges: &[Exchange],
    takes: &[Take],
    scrubber: &mut Scrubber<'_>,
    day: &str,
) -> Recorded {
    let mut recorded = Recorded {
        cassettes: Cassettes::default(),
        files: Vec::new(),
        findings: Vec::new(),
    };
    scrubber.learn_all(exchanges);
    let own = |at: usize| !takes.iter().any(|take| (take.from..take.to).contains(&at));
    for (at, exchange) in exchanges.iter().enumerate().filter(|(at, _)| own(*at)) {
        let Came::Answer { answer, cut: false } = &exchange.came else {
            continue;
        };
        // A recording holds words, not files: what was made is evidence.
        if !exchange.paid || std::str::from_utf8(&answer.body).is_err() {
            continue;
        }
        let id = format!("{step}-{}", at + 1);
        let name = format!("{FOLDER}/drafts/{id}.http");
        let (bytes, media) = answer_file(answer, None, scrubber);
        let (host, path) = scrubber.place(exchange);
        recorded.files.push((name.clone(), bytes));
        recorded.cassettes.cassette.push(Cassette {
            id,
            call: format!("DRAFT: {step}, request {}", at + 1),
            auth: None,
            player: PlayedBy::Transport,
            origin: Origin::Captured,
            captured_on: Some(day.to_owned()),
            capture: true,
            why_not_captured: None,
            plays: Some(1),
            step: vec![Step {
                method: Some(exchange.method.clone()),
                host: Some(host),
                path: Some(path),
                answer: Some(name),
                media,
                ..Step::default()
            }],
        });
    }
    recorded
}

fn goes_to(step: &Step, exchange: &Exchange) -> bool {
    let path = |pattern: &str| fits(pattern, &exchange.path, true);
    // A written download names a made-up host and file.
    let stored = |host: &str| host.ends_with(".example") || host.contains('{');
    step.method.as_deref() == Some(exchange.method.as_str())
        && step.host.as_deref().is_some_and(|host| {
            if fits(host, &exchange.host, true) {
                step.path
                    .as_deref()
                    .is_some_and(|written| path(written) || same_words(written, &exchange.path))
            } else {
                stored(host) && !super::is_api(&exchange.host)
            }
        })
}

/// Whether two paths differ only in made-up names.
fn same_words(written: &str, live: &str) -> bool {
    let mut written = written.split('/');
    let mut live = live.split('/');
    loop {
        match (written.next(), live.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) => {
                let named = |piece: &str| {
                    piece.contains('{')
                        || piece.len() >= 8 && piece.chars().any(|c| c.is_ascii_digit())
                };
                if a != b && !(named(a) && named(b)) {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// The answered exchanges a recording needs: of a status asked again and
/// again, the first of each state it said.
fn worth_keeping<'a>(exchanges: &[&'a Exchange]) -> Vec<(&'a Exchange, &'a Answer)> {
    let mut kept: Vec<(&Exchange, &Answer)> = Vec::new();
    for exchange in exchanges {
        let Came::Answer { answer, .. } = &exchange.came else {
            continue;
        };
        // A refusal that was asked again is no part of the call.
        if [429, 503, 529].contains(&answer.status) {
            continue;
        }
        if exchange.method == "GET"
            && let Some((before, said)) = kept.last()
            && before.method == "GET"
            && before.host == exchange.host
            && before.path == exchange.path
            && before.query == exchange.query
            && state(&said.body) == state(&answer.body)
            && state(&answer.body).is_some()
        {
            // The last of them has what the next request needs.
            kept.pop();
        }
        kept.push((exchange, answer));
    }
    kept
}

fn state(body: &[u8]) -> Option<String> {
    fn find(value: &Value) -> Option<String> {
        match value {
            Value::Object(fields) => ["status", "state", "task_status"]
                .iter()
                .find_map(|name| fields.get(*name)?.as_str().map(str::to_owned))
                .or_else(|| fields.values().find_map(find)),
            Value::Array(all) => all.iter().find_map(find),
            _ => None,
        }
    }
    find(&serde_json::from_slice(body).ok()?)
}

/// The recorded response, and the media it plays instead of what came.
fn answer_file(
    answer: &Answer,
    written: Option<&Step>,
    scrubber: &Scrubber<'_>,
) -> (Vec<u8>, Option<Media>) {
    let kind = answer
        .headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .map_or("", |(_, kind)| kind.as_str());
    let mut media = written.and_then(|step| step.media.clone());
    let body = match std::str::from_utf8(&answer.body) {
        Ok(text) if !is_media(kind) => {
            let text = match serde_json::from_str::<Value>(text) {
                Ok(mut value) => {
                    shorten(&mut value);
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                }
                Err(_) => shorten_stream(text),
            };
            scrubber.clean(&text)
        }
        _ => {
            media.get_or_insert_with(|| Media {
                file: format!("e2e/qa/cassettes/media/{}", stand_in(kind)),
                at: None,
            });
            "media".to_owned()
        }
    };
    let mut out = format!("HTTP/1.1 {}\n", answer.status);
    for (name, value) in &answer.headers {
        if HEADERS.contains(&name.as_str()) {
            out.push_str(&format!("{name}: {}\n", scrubber.clean(value)));
        }
    }
    out.push('\n');
    out.push_str(&body);
    (out.into_bytes(), media)
}

fn is_media(kind: &str) -> bool {
    ["video/", "audio/", "image/", "application/octet-stream"]
        .iter()
        .any(|start| kind.starts_with(start))
}

fn stand_in(kind: &str) -> &'static str {
    if kind.starts_with("audio/") {
        "speech-4s.mp3"
    } else if kind.starts_with("image/") {
        "picture-wide.png"
    } else {
        "clip-8s-wide.mp4"
    }
}

/// More than any text a provider writes in one piece without a space.
const LONGEST: usize = 2_000;

fn shorten(value: &mut Value) {
    match value {
        Value::String(text) if text.len() > LONGEST && !text.contains([' ', '\n']) => {
            // "QA stand-in" in base64: still decodes.
            *text = "UUEgc3RhbmQtaW4=".into();
        }
        Value::Array(all) => all.iter_mut().for_each(shorten),
        Value::Object(fields) => fields.values_mut().for_each(shorten),
        _ => {}
    }
}

fn shorten_stream(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line
            .strip_prefix("data:")
            .and_then(|data| serde_json::from_str::<Value>(data.trim()).ok())
        {
            Some(mut value) if line.len() > LONGEST => {
                shorten(&mut value);
                out.push_str(&format!("data: {value}\n"));
            }
            _ => out.push_str(line),
        }
    }
    out
}

/// What the cassette in the repository answers there.
fn before(root: &Path, step: &Step) -> Option<Vec<u8>> {
    let raw = std::fs::read(root.join(step.answer.as_deref()?)).ok()?;
    if step.answer.as_deref()?.ends_with(".json") {
        return Some(raw);
    }
    let text = String::from_utf8(raw).ok()?.replace("\r\n", "\n");
    text.split_once("\n\n").map(|(_, body)| body.into())
}

type Shape = BTreeMap<String, BTreeSet<&'static str>>;

fn shape(body: &[u8]) -> Shape {
    fn walk(at: &str, value: &Value, shape: &mut Shape) {
        let kind = match value {
            Value::Null => "nothing",
            Value::Bool(_) => "yes or no",
            Value::Number(_) => "a number",
            Value::String(_) => "a text",
            Value::Array(_) => "a list",
            Value::Object(_) => "an object",
        };
        shape.entry(at.to_owned()).or_default().insert(kind);
        match value {
            Value::Array(all) => all
                .iter()
                .for_each(|one| walk(&format!("{at}[]"), one, shape)),
            Value::Object(fields) => {
                for (name, one) in fields {
                    // Names made of data (a voice's id, a page's number)
                    // are no field.
                    let name = if is_opaque(name) || name.chars().all(|c| c.is_ascii_digit()) {
                        "*"
                    } else {
                        name
                    };
                    walk(&format!("{at}.{name}"), one, shape);
                }
            }
            _ => {}
        }
    }
    let mut shape = Shape::new();
    for value in values(body) {
        // Each kind of event of a stream has a shape of its own.
        let event = value.get("type").and_then(Value::as_str).unwrap_or("");
        walk(event, &value, &mut shape);
    }
    shape
}

/// The fields of the written answer the live one lacks or has as another
/// type. It names fields, never what they hold.
fn differs(written: &[u8], live: &Answer) -> Vec<String> {
    let (written, live) = (shape(written), shape(&live.body));
    if written.is_empty() {
        return Vec::new();
    }
    if live.is_empty() {
        return vec!["the answer is no longer JSON".into()];
    }
    let mut found = Vec::new();
    for (at, kinds) in &written {
        let parent = at.trim_end_matches("[]").rsplit_once('.').map(|(up, _)| up);
        match live.get(at) {
            None => {
                // Said once, at the highest field that is gone. What is in
                // a list that came empty is not known to be gone.
                if parent.is_none_or(|parent| live.contains_key(parent)) && !at.ends_with("[]") {
                    let name = if at.is_empty() { "the body" } else { at };
                    found.push(format!("`{name}` is gone"));
                }
            }
            Some(now) if now.is_disjoint(kinds) && !now.contains("nothing") => {
                let say =
                    |kinds: &BTreeSet<&str>| kinds.iter().copied().collect::<Vec<_>>().join(" or ");
                found.push(format!(
                    "`{at}` is {} and was written as {}",
                    say(now),
                    say(kinds)
                ));
            }
            Some(_) => {}
        }
    }
    found
}

/// Puts the captured cassettes of `from` in place of the written ones, in
/// the repository at `root`. Which were replaced.
pub fn merge(from: &Path, root: &Path) -> anyhow::Result<Vec<String>> {
    let captured = Cassettes::read(&from.join("captured.toml"))?;
    let mut merged = Vec::new();
    let folder = root.join("e2e/qa/cassettes");
    for entry in std::fs::read_dir(&folder)? {
        let file = entry?.path();
        if file.extension().is_none_or(|kind| kind != "toml") {
            continue;
        }
        let text = std::fs::read_to_string(&file)?.replace("\r\n", "\n");
        let mut blocks = text.split("[[cassette]]\n");
        let mut out = blocks.next().unwrap_or_default().to_owned();
        let mut changed = false;
        for block in blocks {
            let new = captured.cassette.iter().find(|one| {
                block
                    .lines()
                    .any(|line| line == format!("id = \"{}\"", one.id))
            });
            match new {
                Some(new) => {
                    let one = Cassettes {
                        cassette: vec![new.clone()],
                    };
                    out.push_str(toml::to_string(&one)?.trim_end());
                    out.push_str("\n\n");
                    merged.push(new.id.clone());
                    changed = true;
                }
                None => {
                    out.push_str("[[cassette]]\n");
                    out.push_str(block);
                }
            }
        }
        if changed {
            std::fs::write(&file, format!("{}\n", out.trim_end()))?;
        }
    }
    for one in &captured.cassette {
        for step in &one.step {
            let answer = step.answer.as_deref().context("a captured answer")?;
            anyhow::ensure!(
                answer.starts_with(FOLDER) && !answer.contains(".."),
                "{answer} is no captured answer"
            );
            let to = root.join(answer);
            std::fs::create_dir_all(to.parent().context("a folder")?)?;
            std::fs::copy(from.join(answer), to)?;
        }
    }
    merged.sort();
    Ok(merged)
}
