//! A custom media bank, searched as its description says (#443,
//! docs/spec/dossier.md *Bank description format (version 1)*, ADR-0056
//! point 2).
//!
//! One search request a kind, built from the description's template; the
//! key (typed in Settings) in the header or the query parameter the
//! description names, sent only to the search host. Results are read
//! with the description's JSON Pointers; a result's licence value is
//! mapped by the description, which is the description's claim: the raw
//! value goes with the description's name and version into the result's
//! licence metadata. Every request goes through the one fetcher, held to
//! the description's hosts, at the description's pace; answers are kept on
//! disk for the hours the description asks.
//!
//! A custom bank is never looked up again by a result's id: the format has
//! no such request, so the page re-check before publishing says it was
//! not checked.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BankCode, BankDescription, BankError, BankKey, BankResult, CandidateFiles, CustomBankId,
    Downloaded, FoundKind, KeyPlace, LicenceReading, MediaBank, RESULTS_PER_TERM, SearchQuery,
    Stop, claim_json,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fetcher::{Fetcher, KeyHeader};
use crate::pace::Pace;
use crate::read::encoded;

/// The longest search term sent to a custom bank, in characters.
const TERM_MAX: usize = 100;

pub struct Described {
    id: CustomBankId,
    description: BankDescription,
    fetcher: Fetcher,
    pace: Pace,
    cache: Option<PathBuf>,
}

impl Described {
    /// Custom bank `id` as `description` says, through `fetcher` held to
    /// its hosts. `cache` is where answers are kept, when the description
    /// asks for it.
    pub fn new(
        fetcher: &Fetcher,
        id: CustomBankId,
        description: BankDescription,
        cache: Option<PathBuf>,
    ) -> Self {
        Self {
            id,
            fetcher: fetcher.for_custom(id, &description.hosts),
            pace: Pace::per_minute(description.requests_per_minute),
            description,
            cache,
        }
    }

    fn code(&self) -> BankCode {
        BankCode::Custom(self.id)
    }

    /// The search address for `kind`, without the key: what the cache is
    /// keyed by.
    pub(crate) fn address(&self, query: &SearchQuery, kind: FoundKind) -> String {
        let term: String = query.term.chars().take(TERM_MAX).collect();
        let kind = self.description.kind_value(kind).unwrap_or(kind.code());
        self.description
            .search
            .url
            .replace("{query}", &encoded(&term))
            .replace("{page}", &query.page.max(1).to_string())
            .replace(
                "{per_page}",
                &query.per_page.clamp(1, RESULTS_PER_TERM).to_string(),
            )
            .replace("{kind}", &encoded(kind))
    }

    /// The address with the key in its query, or the header that carries
    /// it, as the description says.
    fn keyed(
        &self,
        address: String,
        key: Option<&BankKey>,
    ) -> Result<(String, Option<KeyHeader>), BankError> {
        let Some(spot) = &self.description.search.key else {
            return Ok((address, None));
        };
        let key = key.ok_or(BankError::NoKey)?;
        Ok(match spot.place {
            KeyPlace::Header => (
                address,
                Some(KeyHeader {
                    host: self.description.search_host(),
                    name: spot.name.to_ascii_lowercase(),
                    value: format!("{}{}", spot.prefix, key.expose()),
                }),
            ),
            KeyPlace::Query => {
                let joiner = if address.contains('?') { '&' } else { '?' };
                (
                    format!(
                        "{address}{joiner}{}={}",
                        encoded(&spot.name),
                        encoded(key.expose())
                    ),
                    None,
                )
            }
        })
    }

    fn cached(&self, address: &str) -> Option<PathBuf> {
        if self.description.cache_hours == 0 {
            return None;
        }
        let name: String = Sha256::digest(format!("{}\n{address}", self.id).as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.cache
            .as_ref()
            .map(|dir| dir.join(format!("custom-{name}.json")))
    }

    /// The answer to `address`: from the cache while it is younger than
    /// the description asks, else from the bank.
    fn get(&self, address: String, key: Option<&BankKey>) -> Result<Value, BankError> {
        let cached = self.cached(&address);
        let keep_for = Duration::from_secs(u64::from(self.description.cache_hours) * 60 * 60);
        if let Some(path) = &cached
            && let Ok(meta) = std::fs::metadata(path)
            && meta
                .modified()
                .ok()
                .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                .is_some_and(|age| age < keep_for)
            && let Ok(bytes) = std::fs::read(path)
            && let Ok(answer) = serde_json::from_slice(&bytes)
        {
            return Ok(answer);
        }
        let (url, header) = self.keyed(address, key)?;
        self.pace.wait()?;
        let answer = self.fetcher.json(self.code(), &url, header.as_ref());
        self.pace.note(&answer);
        let answer = answer?;
        if let Some(path) = cached {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(error) = std::fs::write(&path, answer.to_string()) {
                tracing::debug!("could not keep a custom bank's answer: {error}");
            }
        }
        Ok(answer)
    }

    /// The results of `answer` to a search for `kind`.
    pub(crate) fn results(
        &self,
        answer: &Value,
        kind: FoundKind,
    ) -> Result<Vec<BankResult>, BankError> {
        let list = answer
            .pointer(&self.description.results)
            .and_then(Value::as_array)
            .ok_or_else(|| BankError::Answer("results".into()))?;
        let fields = &self.description.fields;
        let mut results = Vec::new();
        for item in list {
            let at = |pointer: &str| text_at(item, pointer);
            let some =
                |pointer: &Option<String>| pointer.as_deref().and_then(|pointer| at(pointer));
            let (Some(id), Some(page), Some(file), Some(thumbnail)) = (
                at(&fields.id),
                at(&fields.page),
                at(&fields.file),
                at(&fields.thumbnail),
            ) else {
                continue;
            };
            let licence = item
                .pointer(&fields.licence)
                .cloned()
                .unwrap_or(Value::Null);
            let stated = match &licence {
                Value::String(value) => vec![self.description.licence_of(value)],
                Value::Array(values) => values
                    .iter()
                    .map(|value| {
                        value.as_str().map_or(LicenceReading::Unknown, |value| {
                            self.description.licence_of(value)
                        })
                    })
                    .collect(),
                _ => vec![LicenceReading::Unknown],
            };
            let number = |pointer: &Option<String>| {
                some(pointer)
                    .and_then(|text| text.parse::<u32>().ok())
                    .filter(|number| *number > 0)
            };
            results.push(BankResult {
                bank: self.code(),
                id: id.chars().take(200).collect(),
                kind,
                page,
                file,
                thumbnail,
                preview: None,
                title: some(&fields.title).unwrap_or_default(),
                author: some(&fields.author).unwrap_or_default(),
                author_page: some(&fields.author_page),
                width: number(&fields.width),
                height: number(&fields.height),
                seconds: some(&fields.seconds)
                    .and_then(|text| text.parse::<f64>().ok())
                    .filter(|seconds| seconds.is_finite() && *seconds > 0.0),
                stated,
                raw_licence: claim_json(&self.description, &licence),
                origins: Vec::new(),
                restrictions: Vec::new(),
            });
        }
        Ok(results)
    }
}

/// The text at `pointer` in `value`: a string trimmed, or a number.
fn text_at(value: &Value, pointer: &str) -> Option<String> {
    match value.pointer(pointer)? {
        Value::String(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

impl MediaBank for Described {
    fn code(&self) -> BankCode {
        BankCode::Custom(self.id)
    }

    fn search(
        &self,
        query: &SearchQuery,
        key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        let per_page = query.per_page.clamp(1, RESULTS_PER_TERM) as usize;
        let mut found = Vec::new();
        for kind in query
            .kinds
            .iter()
            .filter(|kind| self.description.kinds.contains(kind))
        {
            let answer = self.get(self.address(query, *kind), key)?;
            let mut results = self.results(&answer, *kind)?;
            // A bank whose template takes no page size answers with its own.
            results.truncate(per_page);
            found.extend(results);
        }
        Ok(found)
    }

    fn look_up(
        &self,
        _id: &str,
        _kind: FoundKind,
        _key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        Err(BankError::Answer(
            "a custom bank's description has no look-up".into(),
        ))
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, self.code(), files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, self.code(), files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        // The key is the search's: files are fetched without it.
        self.fetcher.download(
            self.code(),
            &files.file,
            None,
            files.kind,
            to,
            stop,
            progress,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::{CcVersion, DescriptionSyntax, FetchRefusal, LicenceCode, sift};

    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};
    use crate::fixtures;

    /// The spec's example, which keys by header.
    const EXAMPLE: &str = include_str!("../../domain/src/bank_description/example.yaml");

    fn example() -> BankDescription {
        BankDescription::read(EXAMPLE.as_bytes(), DescriptionSyntax::Yaml).unwrap()
    }

    fn bank(wire: &Arc<TableWire>, description: BankDescription) -> Described {
        Described::new(
            &Fetcher::new(Arc::clone(wire) as _),
            CustomBankId::new(),
            description,
            None,
        )
    }

    fn query() -> SearchQuery {
        SearchQuery {
            term: "the moon & stars".into(),
            kinds: vec![FoundKind::Picture],
            page: 1,
            per_page: 20,
            orientation: None,
        }
    }

    #[test]
    fn results_are_read_with_the_descriptions_pointers_and_mapped_licences() {
        let wire = Arc::new(TableWire::default());
        let described = bank(&wire, example());
        let answer: Value = serde_json::from_str(&fixtures::read("custom-archive.json")).unwrap();
        let found = described.results(&answer, FoundKind::Picture).unwrap();
        assert_eq!(found.len(), 4, "the result with no id is skipped");
        assert_eq!(found[0].id, "1001");
        assert_eq!(found[0].author, "A. Photographer");
        assert_eq!(found[0].width, Some(3000));
        assert_eq!(
            found[0].stated,
            vec![LicenceReading::Known(LicenceCode::CcBy(CcVersion::V4_0))]
        );
        assert_eq!(found[1].width, Some(1600));
        assert_eq!(
            found[1].stated,
            vec![
                LicenceReading::Unknown,
                LicenceReading::Known(LicenceCode::PublicDomain)
            ]
        );
        // The raw value goes with the description's name and version.
        let (name, mapping) = bardo_domain::read_claim(&found[0].raw_licence).unwrap();
        assert_eq!(name, "Example Archive");
        assert_eq!(mapping.raw_value, "BY-4.0");
        assert_eq!(mapping.version, "1");

        let description = example();
        let sifted = sift(found, false, &[], Some(&description));
        assert_eq!(sifted.kept.len(), 2);
        assert_eq!(sifted.left_out.hosts, 1);
        assert_eq!(sifted.left_out.licence, 1);
        assert_eq!(sifted.kept[0].0.title, "Lunar module on the Moon");
    }

    #[test]
    fn the_header_key_goes_to_the_search_host_only() {
        let wire = Arc::new(TableWire::default());
        let described = bank(&wire, example());
        assert_eq!(
            described.search(&query(), None).unwrap_err(),
            BankError::NoKey
        );
        let address = described.address(&query(), FoundKind::Picture);
        assert_eq!(
            address,
            "https://api.archive.example.org/search?q=the+moon+%26+stars&page=1&per_page=20&type=image"
        );
        wire.answer(&address, Canned::ok(fixtures::read("custom-archive.json")));
        let key = BankKey::parse("archive-secret-key").unwrap();
        let found = described.search(&query(), Some(&key)).unwrap();
        assert_eq!(found.len(), 4);
        let sent = wire.sent();
        let (url, headers) = sent.last().unwrap();
        assert_eq!(url, &address);
        assert!(headers.contains(&(
            "authorization".to_owned(),
            "Key archive-secret-key".to_owned()
        )));
        // Thumbnails go without it, and only to the listed hosts.
        let files = CandidateFiles {
            kind: FoundKind::Picture,
            file: "https://cdn.elsewhere.example/1003/original.jpg".into(),
            thumbnail: "https://cdn.elsewhere.example/1003/small.jpg".into(),
            preview: None,
        };
        assert_eq!(
            described.thumbnail(&files).unwrap_err(),
            BankError::Refused(FetchRefusal::Host)
        );
        assert!(
            wire.sent()
                .iter()
                .all(|(url, _)| !url.contains("elsewhere"))
        );
    }

    #[test]
    fn a_query_key_is_appended_and_kept_out_of_errors() {
        let text = EXAMPLE
            .replacen("in: header", "in: query", 1)
            .replacen("name: Authorization", "name: api_key", 1)
            .replacen("    prefix: \"Key \"\n", "", 1);
        let description = BankDescription::read(text.as_bytes(), DescriptionSyntax::Yaml).unwrap();
        let wire = Arc::new(TableWire::default());
        let described = bank(&wire, description);
        let key = BankKey::parse("query-secret-key").unwrap();
        let address = described.address(&query(), FoundKind::Picture);
        wire.answer(
            &format!("{address}&api_key=query-secret-key"),
            Canned::status(500),
        );
        let error = described.search(&query(), Some(&key)).unwrap_err();
        assert!(!error.to_string().contains("query-secret-key"));
        let sent = wire.sent();
        assert!(sent[0].0.ends_with("&api_key=query-secret-key"));
        assert!(sent[0].1.iter().all(|(_, value)| !value.contains("secret")));
    }

    #[test]
    fn a_fetcher_for_one_custom_bank_refuses_another() {
        let wire = Arc::new(TableWire::default());
        let fetcher = Fetcher::new(Arc::clone(&wire) as _);
        let one = CustomBankId::new();
        let held = fetcher.for_custom(one, &["files.archive.example.org".to_owned()]);
        let url = "https://files.archive.example.org/a.jpg";
        assert_eq!(
            held.picture(BankCode::Custom(CustomBankId::new()), url, 1024, 64)
                .unwrap_err(),
            BankError::Refused(FetchRefusal::Host)
        );
        assert_eq!(
            fetcher
                .picture(BankCode::Custom(one), url, 1024, 64)
                .unwrap_err(),
            BankError::Refused(FetchRefusal::Host)
        );
        assert!(wire.sent().is_empty());
    }

    #[test]
    fn answers_are_kept_for_the_hours_the_description_asks() {
        let folder = tempfile::tempdir().unwrap();
        let wire = Arc::new(TableWire::default());
        let mut description = example();
        description.search.key = None;
        let described = Described::new(
            &Fetcher::new(Arc::clone(&wire) as _),
            CustomBankId::new(),
            description,
            Some(folder.path().to_owned()),
        );
        let address = described.address(&query(), FoundKind::Picture);
        wire.answer(&address, Canned::ok(fixtures::read("custom-archive.json")));
        described.search(&query(), None).unwrap();
        described.search(&query(), None).unwrap();
        assert_eq!(
            wire.sent().len(),
            1,
            "the second answer came from the cache"
        );
        assert!(described.look_up("1001", FoundKind::Picture, None).is_err());
    }
}
