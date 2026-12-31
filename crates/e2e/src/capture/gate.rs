//! The secret gate: nothing the capture run made leaves its machine before
//! every file was searched for the keys it was given and for the shapes of
//! keys it was not.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use regex::Regex;
use regex::bytes::Regex as BytesRegex;
use serde::Deserialize;

/// What a run was told in secret, in every way it could be written down.
pub struct Secrets {
    forms: Vec<Vec<u8>>,
    /// All of `forms` in one search; none when there is no secret.
    any_form: Option<BytesRegex>,
    shapes: Vec<(String, BytesRegex, Regex)>,
}

/// Something the capture run replaces before the gate looks.
pub struct Placeholder {
    pub pattern: Regex,
    pub placeholder: String,
}

/// The one hit that stops everything: a key the run was given got out.
pub const OWN_KEY: &str = "one of the run's keys";

/// Shapes of keys of the providers the audit counted.
const SHAPES: [(&str, &str); 6] = [
    ("Anthropic API key", r"\bsk-ant-[A-Za-z0-9_-]{16,}"),
    ("Google API key", r"\bAIza[A-Za-z0-9_-]{30,}"),
    ("ElevenLabs API key", r"\bsk_[a-f0-9]{40,}"),
    (
        "GitHub token",
        r"\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{30,}",
    ),
    (
        "authorization header",
        r"(?i)\b(?:bearer|key)\s+[A-Za-z0-9._:-]{24,}",
    ),
    (
        "signed link",
        r"(?i)[?&](?:X-Amz-Signature|X-Goog-Signature|Signature|sig)=[A-Za-z0-9%._~+/-]{16,}",
    ),
];

#[derive(Deserialize)]
struct Shapes {
    secret_shape: Vec<ShapeRow>,
    placeholder: Vec<PlaceholderRow>,
}

#[derive(Deserialize)]
struct ShapeRow {
    name: String,
    pattern: String,
}

#[derive(Deserialize)]
struct PlaceholderRow {
    pattern: String,
    placeholder: String,
}

fn shapes(root: &Path) -> anyhow::Result<Shapes> {
    let file = root.join("e2e/qa/providers-after-audit.toml");
    toml::from_str(&std::fs::read_to_string(&file)?)
        .with_context(|| format!("reading {}", file.display()))
}

pub fn placeholders(root: &Path) -> anyhow::Result<Vec<Placeholder>> {
    let mut all: Vec<Placeholder> = shapes(root)?
        .placeholder
        .into_iter()
        .map(|row| {
            Ok(Placeholder {
                pattern: Regex::new(&row.pattern)?,
                placeholder: row.placeholder,
            })
        })
        .collect::<anyhow::Result<_>>()?;
    for (pattern, placeholder) in [
        (
            r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+\.[A-Za-z]{2,}\b",
            "person@qa.example",
        ),
        (r"([?&])key=[^&\s\x22\\]+", "${1}key=qa_placeholder"),
    ] {
        all.push(Placeholder {
            pattern: Regex::new(pattern)?,
            placeholder: placeholder.replace("${1}", "?"),
        });
    }
    Ok(all)
}

impl Secrets {
    pub fn new(root: &Path, secrets: &[String]) -> anyhow::Result<Self> {
        let mut forms: Vec<Vec<u8>> = Vec::new();
        for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
            forms.extend(written(secret));
        }
        // A piece too short would be found by chance in any video.
        forms.retain(|form| form.len() >= 8);
        forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
        forms.dedup();
        let mut all: Vec<(String, String)> = SHAPES
            .iter()
            .map(|(name, pattern)| ((*name).to_owned(), (*pattern).to_owned()))
            .collect();
        all.extend(
            shapes(root)?
                .secret_shape
                .into_iter()
                .map(|row| (row.name, row.pattern)),
        );
        let shapes = all
            .into_iter()
            .map(|(name, pattern)| {
                // Byte by byte: a file need not be text.
                let bytes = BytesRegex::new(&format!("(?-u:{pattern})"))
                    .or_else(|_| BytesRegex::new(&pattern))?;
                Ok((name, bytes, Regex::new(&pattern)?))
            })
            .collect::<anyhow::Result<_>>()?;
        let bytes = |form: &Vec<u8>| -> String {
            form.iter().map(|byte| format!("\\x{byte:02x}")).collect()
        };
        let any_form = (!forms.is_empty())
            .then(|| {
                let all: Vec<String> = forms.iter().map(bytes).collect();
                BytesRegex::new(&format!("(?-u:{})", all.join("|")))
            })
            .transpose()?;
        Ok(Self {
            forms,
            any_form,
            shapes,
        })
    }

    /// What `bytes` holds that must not leave: names only, never the value.
    pub fn found_in(&self, bytes: &[u8]) -> Vec<String> {
        let mut found = Vec::new();
        if self
            .any_form
            .as_ref()
            .is_some_and(|any| any.is_match(bytes))
        {
            found.push(OWN_KEY.to_owned());
        }
        for (name, shape, _) in &self.shapes {
            if shape.is_match(bytes) {
                found.push(format!("the shape of: {name}"));
            }
        }
        found
    }

    /// `text` with every key and shape of one blanked.
    pub fn blank(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for form in &self.forms {
            if let Ok(form) = std::str::from_utf8(form) {
                text = text.replace(form, "qa_placeholder");
            }
        }
        for (_, _, shape) in &self.shapes {
            text = shape.replace_all(&text, "qa_placeholder").into_owned();
        }
        text
    }

    /// Searches every file under `folder`, and its name.
    pub fn search(&self, folder: &Path) -> anyhow::Result<Vec<(PathBuf, String)>> {
        let mut hits = Vec::new();
        for file in files(folder)? {
            let name = file.strip_prefix(folder).unwrap_or(&file).to_path_buf();
            let mut found = self.found_in(name.to_string_lossy().as_bytes());
            let bytes =
                std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            found.extend(self.found_in(&bytes));
            // Sealed inside a zip, a key would go unseen.
            if bytes.starts_with(b"PK\x03\x04") {
                found.push("a zip file, which cannot be searched".into());
            }
            found.extend(
                pdf_or_gzip(&bytes).map(|kind| format!("a {kind} file, which cannot be searched")),
            );
            hits.extend(found.into_iter().map(|what| (name.clone(), what)));
        }
        Ok(hits)
    }
}

fn pdf_or_gzip(bytes: &[u8]) -> Option<&'static str> {
    [(&b"\x1f\x8b\x08"[..], "gzip"), (b"%PDF", "PDF")]
        .into_iter()
        .find(|(start, _)| bytes.starts_with(start))
        .map(|(_, kind)| kind)
}

pub fn files(folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in
            std::fs::read_dir(&folder).with_context(|| format!("reading {}", folder.display()))?
        {
            let entry = entry?;
            // A link would be uploaded as what it points to.
            let kind = entry.file_type()?;
            anyhow::ensure!(!kind.is_symlink(), "{} is a link", entry.path().display());
            if kind.is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Every way `secret` may be written: as it is, in a URL, in JSON, in
/// base64 at each of its three places among other bytes, in the two bytes
/// a character Windows writes. A key of two parts is looked for whole and
/// by each part.
fn written(secret: &str) -> Vec<Vec<u8>> {
    let mut parts = vec![secret];
    if let Some((id, own)) = secret.split_once(':') {
        parts.extend([id, own]);
    }
    let mut forms = Vec::new();
    for part in parts {
        forms.push(part.as_bytes().to_vec());
        let percent = |keep: &str| -> String {
            part.bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || keep.as_bytes().contains(&b) {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect()
        };
        for encoded in [percent("-_.~"), percent("")] {
            forms.push(encoded.to_ascii_lowercase().into_bytes());
            forms.push(encoded.into_bytes());
        }
        if let Ok(json) = serde_json::to_string(part) {
            forms.push(json.trim_matches('"').as_bytes().to_vec());
        }
        forms.push(part.encode_utf16().flat_map(u16::to_le_bytes).collect());
        for shift in 0..3 {
            let mut bytes = vec![0u8; shift];
            bytes.extend(part.as_bytes());
            // Only the characters no neighbour changes.
            let start = (shift * 8).div_ceil(6);
            let end = bytes.len() * 8 / 6;
            for engine in [&STANDARD_NO_PAD, &URL_SAFE_NO_PAD] {
                let encoded = engine.encode(&bytes);
                if end > start {
                    forms.push(encoded.as_bytes()[start..end].to_vec());
                }
            }
        }
    }
    forms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    const KEY: &str = "qa+test/key-0001=abcdefghij";
    const PAIR: &str = "3f9e2c1a-7b4d:hf_secret_test_0001";

    fn secrets() -> Secrets {
        Secrets::new(root(), &[KEY.into(), PAIR.into()]).unwrap()
    }

    #[test]
    fn a_key_is_found_however_it_is_written() {
        let secrets = secrets();
        assert!(secrets.found_in(b"nothing to see").is_empty());
        let wide: Vec<u8> = KEY.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut hidden: Vec<Vec<u8>> = vec![
            format!("x{KEY}x").into_bytes(),
            b"?key=qa%2Btest%2Fkey-0001%3Dabcdefghij&alt=sse".to_vec(),
            b"?key=qa%2btest%2fkey-0001%3dabcdefghij".to_vec(),
            [b"\x00\x01".as_slice(), &wide].concat(),
            b"\xff\xfehf_secret_test_0001".to_vec(),
            b"3f9e2c1a-7b4d".to_vec(),
        ];
        for before in ["", "a", "ab"] {
            for held in [KEY, PAIR] {
                let plain = format!("{before}{held}after");
                hidden.push(STANDARD_NO_PAD.encode(&plain).into_bytes());
                hidden.push(URL_SAFE_NO_PAD.encode(&plain).into_bytes());
            }
        }
        for bytes in hidden {
            assert_eq!(
                secrets.found_in(&bytes),
                ["one of the run's keys"],
                "{}",
                String::from_utf8_lossy(&bytes)
            );
        }
    }

    #[test]
    fn the_shape_of_a_key_is_enough() {
        let secrets = Secrets::new(root(), &[]).unwrap();
        // Put together here: a scanner of this repository would take a
        // whole one for a leak.
        let tail = "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R";
        for shape in [
            format!("{}{tail}", "sk-ant-api03-"),
            format!("{}{tail}", "sk-proj-"),
            format!("{}{tail}", "AIzaSy"),
            format!("{}{}", "sk_", "0123456789abcdef".repeat(3)),
            format!("{}{tail}", "ghp_"),
            format!("Bearer {tail}"),
            format!("https://x.example/a?X-Amz-Signature={tail}"),
        ] {
            assert!(!secrets.found_in(shape.as_bytes()).is_empty(), "{shape}");
            let blanked = secrets.blank(&shape);
            assert!(secrets.found_in(blanked.as_bytes()).is_empty(), "{blanked}");
        }
    }

    #[test]
    fn every_file_and_its_name_is_searched() {
        let folder = tempfile::tempdir().unwrap();
        let deep = folder.path().join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("clean.txt"), "all is well").unwrap();
        assert!(secrets().search(folder.path()).unwrap().is_empty());
        std::fs::write(deep.join("hf_secret_test_0001.txt"), "").unwrap();
        std::fs::write(deep.join("state.zip"), b"PK\x03\x04....").unwrap();
        let hits = secrets().search(folder.path()).unwrap();
        assert_eq!(hits.len(), 2, "{hits:?}");
    }
}
