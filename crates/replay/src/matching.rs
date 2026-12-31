//! Whether a request is the one a step was recorded for.

use serde_json::{Map, Value, json};

use crate::cassette::{Expected, Step};

/// A request on its way out, as either of Bardo's HTTP seams has it.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

/// A request taken apart once, to be held against many steps.
pub(crate) struct Parts {
    pub method: String,
    pub host: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    /// Names in lowercase.
    pub headers: Vec<(String, String)>,
    /// The body as JSON: as sent, or a form's fields as one object.
    pub body: Value,
    pub body_bytes: usize,
}

impl Parts {
    pub(crate) fn of(request: &Request<'_>) -> Self {
        let address = request
            .url
            .split_once("://")
            .map_or(request.url, |(_, rest)| rest);
        let address = address.split('#').next().unwrap_or_default();
        let (address, query) = address.split_once('?').unwrap_or((address, ""));
        let (host, path) = match address.find('/') {
            Some(at) => address.split_at(at),
            None => (address, "/"),
        };
        let headers: Vec<(String, String)> = request
            .headers
            .iter()
            .map(|(name, value)| (name.to_ascii_lowercase(), (*value).to_owned()))
            .collect();
        let kind = headers
            .iter()
            .find(|(name, _)| name == "content-type")
            .map_or("", |(_, value)| value.as_str());
        Self {
            method: request.method.to_ascii_uppercase(),
            host: host.to_ascii_lowercase(),
            path: path.to_owned(),
            query: form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect(),
            body: read_body(kind, request.body),
            body_bytes: request.body.len(),
            headers,
        }
    }

    /// `POST api.example.com/v1/things`.
    pub(crate) fn address(&self) -> String {
        format!("{} {}{}", self.method, self.host, self.path)
    }

    /// Whether it goes where `step` was recorded.
    pub(crate) fn goes_to(&self, step: &Step) -> bool {
        step.method.as_deref() == Some(self.method.as_str())
            && step
                .host
                .as_deref()
                .is_some_and(|host| fits(host, &self.host, true))
            && step
                .path
                .as_deref()
                .is_some_and(|path| fits(path, &self.path, true))
    }

    /// The first field that is not what `step` was recorded for.
    pub(crate) fn differs(&self, step: &Step) -> Option<String> {
        let named = |held: &[(String, String)], name: &str| {
            held.iter()
                .find(|(own, _)| own.eq_ignore_ascii_case(name))
                .map(|(_, value)| Value::String(value.clone()))
        };
        let query = step
            .query
            .iter()
            .map(|(name, want)| ("query", name, want, named(&self.query, name)));
        let headers = step
            .headers
            .iter()
            .map(|(name, want)| ("header", name, want, named(&self.headers, name)));
        let body = step
            .body
            .iter()
            .map(|(name, want)| ("body", name, want, self.body.pointer(name).cloned()));
        query
            .chain(headers)
            .chain(body)
            .find(|(_, _, want, got)| !want.met_by(got.as_ref()))
            .map(|(place, name, want, _)| format!("{place} `{name}` is not {}", want.said()))
    }

    pub(crate) fn is(&self, step: &Step) -> bool {
        self.goes_to(step) && self.differs(step).is_none()
    }
}

impl Expected {
    fn met_by(&self, got: Option<&Value>) -> bool {
        match self {
            Expected::Present(want) => got.is_some_and(|got| !got.is_null()) == want.present,
            Expected::Bool(want) => match got {
                Some(Value::Bool(got)) => got == want,
                Some(Value::String(got)) => *got == want.to_string(),
                _ => false,
            },
            Expected::Number(want) => match got {
                Some(Value::Number(got)) => got.as_f64() == Some(*want as f64),
                Some(Value::String(got)) => *got == want.to_string(),
                _ => false,
            },
            Expected::Text(want) => got
                .and_then(Value::as_str)
                .is_some_and(|got| fits(want, got, false)),
            Expected::Contains(want) => match got {
                Some(Value::String(got)) => got.contains(&want.contains),
                Some(Value::Null) | None => false,
                Some(got) => holds_text(got, &want.contains),
            },
        }
    }

    fn said(&self) -> String {
        match self {
            Expected::Present(want) if want.present => "there".into(),
            Expected::Present(_) => "absent".into(),
            Expected::Bool(want) => want.to_string(),
            Expected::Number(want) => want.to_string(),
            Expected::Text(want) => format!("\"{want}\""),
            Expected::Contains(want) => format!("a text with \"{}\"", want.contains),
        }
    }
}

/// Whether any text inside `value`, or a name of its fields, has `piece`.
fn holds_text(value: &Value, piece: &str) -> bool {
    match value {
        Value::String(text) => text.contains(piece),
        Value::Array(all) => all.iter().any(|one| holds_text(one, piece)),
        Value::Object(fields) => fields
            .iter()
            .any(|(name, one)| name.contains(piece) || holds_text(one, piece)),
        _ => false,
    }
}

/// Whether `text` is `pattern`, whose `{anything}` pieces each stand for
/// at least one character (`within_segment`: none of them a slash, but in
/// a piece written `{anything...}`). `{one|other}` is one of those named.
pub fn fits(pattern: &str, text: &str, within_segment: bool) -> bool {
    let Some(open) = pattern.find('{') else {
        return pattern == text;
    };
    let Some(close) = pattern[open..].find('}').map(|at| open + at) else {
        return pattern == text;
    };
    let Some(rest) = text.strip_prefix(&pattern[..open]) else {
        return false;
    };
    let after = &pattern[close + 1..];
    if pattern[open..close].contains('|') {
        return pattern[open + 1..close].split('|').any(|one| {
            rest.strip_prefix(one)
                .is_some_and(|rest| fits(after, rest, within_segment))
        });
    }
    let within_segment_here = within_segment && !pattern[..close].ends_with("...");
    for (at, c) in rest.char_indices() {
        if within_segment_here && c == '/' {
            return false;
        }
        if fits(after, &rest[at + c.len_utf8()..], within_segment) {
            return true;
        }
    }
    false
}

fn read_body(kind: &str, body: &[u8]) -> Value {
    if kind.starts_with("application/x-www-form-urlencoded") {
        let fields: Map<String, Value> = form_urlencoded::parse(body)
            .map(|(name, value)| (name.into_owned(), Value::String(value.into_owned())))
            .collect();
        return Value::Object(fields);
    }
    if kind.starts_with("multipart/")
        && let Some((_, boundary)) = kind.split_once("boundary=")
    {
        return read_parts(boundary.trim_matches('"'), body);
    }
    // A JSON body, or none (`null`): sound and pictures are not JSON.
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

/// A multipart form as an object: a text field's value, and a file's name
/// and size.
fn read_parts(boundary: &str, body: &[u8]) -> Value {
    let mut fields = Map::new();
    for part in split(body, format!("--{boundary}").as_bytes()) {
        let Some(at) = find(part, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&part[..at]).into_owned();
        let value = &part[at + 4..];
        let value = value.strip_suffix(b"\r\n").unwrap_or(value);
        let quoted = |name: &str| {
            let (_, rest) = head.split_once(&format!("; {name}=\""))?;
            rest.split('"').next().map(str::to_owned)
        };
        let Some(name) = quoted("name") else {
            continue;
        };
        let value = match quoted("filename") {
            Some(file) => json!({ "filename": file, "bytes": value.len() }),
            None => Value::String(String::from_utf8_lossy(value).into_owned()),
        };
        fields.insert(name, value);
    }
    Value::Object(fields)
}

fn find(bytes: &[u8], piece: &[u8]) -> Option<usize> {
    bytes.windows(piece.len()).position(|held| held == piece)
}

fn split<'a>(mut bytes: &'a [u8], by: &[u8]) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    while let Some(at) = find(bytes, by) {
        parts.push(&bytes[..at]);
        bytes = &bytes[at + by.len()..];
    }
    parts.push(bytes);
    parts
}
