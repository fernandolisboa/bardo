//! Pixabay (checked 2026-12-09):
//!
//! - Search: `GET https://pixabay.com/api/` for pictures (`image_type=
//!   photo`) and `GET https://pixabay.com/api/videos/` for footage, with
//!   `key`, `q` (at most 100 characters), `page`, `per_page` (3 to 200) and
//!   `safesearch=true`. The key goes in the query, to `pixabay.com` only,
//!   and never into an error or a log.
//! - Etiquette: 100 requests a minute; answers are cached for 24 hours, as
//!   the terms ask (on disk, keyed by the address without the key); the app
//!   shows where results come from; returned addresses may be shown
//!   temporarily but not hotlinked, so a file is downloaded, and since
//!   they expire after 24 hours a download asks for the result again by its
//!   id first. Without approved full access the largest picture the plain
//!   key offers is the 1280-pixel one.
//! - Look-up: the same address with `id` in place of `q`; an id it no
//!   longer has answers with no hits.
//! - Licence: the Pixabay content licence. A Pixabay picture is approved
//!   only once the media review read it and found no logo or brand (#441).

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FoundKind, LicenceCode,
    LicenceReading, MediaBank, SearchQuery, Stop,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::fetcher::Fetcher;
use crate::pace::Pace;
use crate::read::{encoded, number, seconds, some_text, text};

const API: &str = "https://pixabay.com/api/";
const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Pixabay {
    fetcher: Fetcher,
    pace: Pace,
    cache: Option<PathBuf>,
}

impl Pixabay {
    pub fn new(fetcher: Fetcher, cache: Option<PathBuf>) -> Self {
        Self {
            fetcher,
            pace: Pace::per_minute(90),
            cache,
        }
    }

    /// The address without the key: what the cache is keyed by.
    fn address(query: &SearchQuery, kind: FoundKind) -> String {
        let term: String = query.term.chars().take(100).collect();
        let (path, kind) = match kind {
            FoundKind::Picture => ("", "&image_type=photo"),
            FoundKind::Footage => ("videos/", ""),
        };
        format!(
            "{API}{path}?q={}&page={}&per_page={}&safesearch=true{kind}",
            encoded(&term),
            query.page.max(1),
            query.per_page.clamp(3, bardo_domain::RESULTS_PER_TERM),
        )
    }

    fn by_id(id: &str, kind: FoundKind) -> String {
        let path = match kind {
            FoundKind::Picture => "",
            FoundKind::Footage => "videos/",
        };
        format!("{API}{path}?id={}", encoded(id))
    }

    fn cached(&self, address: &str) -> Option<PathBuf> {
        let name: String = Sha256::digest(address.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.cache
            .as_ref()
            .map(|dir| dir.join(format!("pixabay-{name}.json")))
    }

    /// The answer to `address`, from the cache when it is under a day old.
    fn get(&self, address: &str, key: &BankKey) -> Result<Value, BankError> {
        let cached = self.cached(address);
        if let Some(path) = &cached
            && let Ok(meta) = std::fs::metadata(path)
            && meta
                .modified()
                .ok()
                .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                .is_some_and(|age| age < CACHE_FOR)
            && let Ok(bytes) = std::fs::read(path)
            && let Ok(answer) = serde_json::from_slice(&bytes)
        {
            return Ok(answer);
        }
        self.pace.wait()?;
        let keyed = format!("{address}&key={}", encoded(key.expose()));
        let answer = self.fetcher.json(BankCode::Pixabay, &keyed, None);
        self.pace.note(&answer);
        let answer = answer.map_err(|error| match error {
            // Pixabay answers a wrong key with a 400.
            BankError::Answer(status) if status == "status 400" => BankError::KeyRefused,
            other => other,
        })?;
        if let Some(path) = cached {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(error) = std::fs::write(&path, answer.to_string()) {
                tracing::debug!("could not cache a Pixabay answer: {error}");
            }
        }
        Ok(answer)
    }
}

fn licence() -> (Vec<LicenceReading>, String) {
    (
        vec![LicenceReading::Known(LicenceCode::Pixabay)],
        r#"{"license":"Pixabay Content License","url":"https://pixabay.com/service/license-summary/"}"#
            .to_owned(),
    )
}

fn author_page(hit: &Value) -> Option<String> {
    let user = text(hit, "user");
    let id = text(hit, "user_id");
    (!user.is_empty() && !id.is_empty())
        .then(|| format!("https://pixabay.com/users/{}-{id}/", encoded(&user)))
}

pub(crate) fn results(answer: &Value, kind: FoundKind) -> Result<Vec<BankResult>, BankError> {
    let hits = answer
        .get("hits")
        .and_then(Value::as_array)
        .ok_or_else(|| BankError::Answer("hits".into()))?;
    let mut results = Vec::new();
    for hit in hits {
        let (Some(id), Some(page)) = (some_text(hit, "id"), some_text(hit, "pageURL")) else {
            continue;
        };
        let (file, thumbnail, preview, width, height) = match kind {
            FoundKind::Picture => {
                let file = some_text(hit, "imageURL").or_else(|| some_text(hit, "largeImageURL"));
                let (Some(file), Some(thumbnail)) = (file, some_text(hit, "webformatURL")) else {
                    continue;
                };
                let preview = some_text(hit, "largeImageURL");
                (
                    file,
                    thumbnail,
                    preview,
                    number(hit, "imageWidth"),
                    number(hit, "imageHeight"),
                )
            }
            FoundKind::Footage => {
                let videos = hit.get("videos").cloned().unwrap_or(Value::Null);
                let rendition = ["large", "medium", "small", "tiny"]
                    .into_iter()
                    .filter_map(|size| videos.get(size))
                    .find(|rendition| some_text(rendition, "url").is_some());
                let Some(rendition) = rendition else {
                    continue;
                };
                let thumbnail = ["medium", "small", "large", "tiny"]
                    .into_iter()
                    .filter_map(|size| videos.get(size))
                    .find_map(|rendition| some_text(rendition, "thumbnail"));
                let Some(thumbnail) = thumbnail else {
                    continue;
                };
                (
                    text(rendition, "url"),
                    thumbnail.clone(),
                    Some(thumbnail),
                    number(rendition, "width"),
                    number(rendition, "height"),
                )
            }
        };
        let (stated, raw_licence) = licence();
        results.push(BankResult {
            bank: BankCode::Pixabay,
            id,
            kind,
            page,
            file,
            thumbnail,
            preview,
            title: text(hit, "tags"),
            author: text(hit, "user"),
            author_page: author_page(hit),
            width,
            height,
            seconds: seconds(hit, "duration"),
            stated,
            raw_licence,
            origins: Vec::new(),
            restrictions: Vec::new(),
        });
    }
    Ok(results)
}

impl MediaBank for Pixabay {
    fn code(&self) -> BankCode {
        BankCode::Pixabay
    }

    fn search(
        &self,
        query: &SearchQuery,
        key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        let key = key.ok_or(BankError::NoKey)?;
        let mut found = Vec::new();
        for kind in &query.kinds {
            let answer = self.get(&Self::address(query, *kind), key)?;
            for mut result in results(&answer, *kind)? {
                with_id(&mut result);
                found.push(result);
            }
        }
        Ok(found)
    }

    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        let key = key.ok_or(BankError::NoKey)?;
        if !crate::digits(id) {
            return Err(crate::odd_id());
        }
        // The cache keeps answers a day, as the terms ask; a page re-check
        // reads the same answer a download would.
        let found = self.get(&Self::by_id(id, kind), key).and_then(|answer| {
            results(&answer, kind).map(|results| {
                results
                    .into_iter()
                    .filter(|result| result.id == id)
                    .map(|mut result| {
                        with_id(&mut result);
                        result
                    })
                    .collect()
            })
        });
        crate::looked_up(found)
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, BankCode::Pixabay, files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, BankCode::Pixabay, files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        let key = key.ok_or(BankError::NoKey)?;
        // The addresses a search gave expire after a day: ask for the
        // result again by its id, then take the same rendition.
        let file = fresh_file(self, files, key)?;
        self.fetcher.download(
            BankCode::Pixabay,
            &file,
            None,
            files.kind,
            to,
            stop,
            progress,
        )
    }
}

/// The candidate's file address as Pixabay gives it now. `files.file`
/// carries the result's id after a `#` (see [`with_id`]).
fn fresh_file(bank: &Pixabay, files: &CandidateFiles, key: &BankKey) -> Result<String, BankError> {
    let Some((_, id)) = files.file.rsplit_once("#id=") else {
        return Ok(files.file.clone());
    };
    // Never from the cache: the point is a fresh address.
    bank.pace.wait()?;
    let keyed = format!(
        "{}&key={}",
        Pixabay::by_id(id, files.kind),
        encoded(key.expose())
    );
    let answer = bank.fetcher.json(BankCode::Pixabay, &keyed, None);
    bank.pace.note(&answer);
    let answer = answer.map_err(|error| match error {
        BankError::Answer(status) if status == "status 400" => BankError::KeyRefused,
        other => other,
    })?;
    let found = results(&answer, files.kind)?;
    let fresh = found.into_iter().next().ok_or(BankError::Gone)?;
    Ok(fresh.file)
}

/// The file address a candidate keeps: the search's, with the result's id
/// after `#id=` so a download can ask for a fresh one.
pub(crate) fn with_id(result: &mut BankResult) {
    result.file = format!("{}#id={}", result.file, result.id);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::sift;

    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};
    use crate::fixtures;

    #[test]
    fn hits_are_read_and_their_text_cleaned_when_kept() {
        let answer: Value = serde_json::from_str(&fixtures::read("pixabay-images.json")).unwrap();
        let found = results(&answer, FoundKind::Picture).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found[0].file.ends_with("_1280.jpg"));
        assert!(found[0].thumbnail.ends_with("_640.jpg"));
        assert_eq!(
            found[0].author_page.as_deref(),
            Some("https://pixabay.com/users/Josch13-48777/")
        );
        assert_eq!(
            found[0].stated,
            vec![LicenceReading::Known(LicenceCode::Pixabay)]
        );
        let sifted = sift(found, false, &[], None);
        assert_eq!(sifted.kept.len(), 2);
        assert_eq!(sifted.kept[1].0.title, "sky, clouds, blue");

        let answer: Value = serde_json::from_str(&fixtures::read("pixabay-videos.json")).unwrap();
        let found = results(&answer, FoundKind::Footage).unwrap();
        assert!(found[0].file.ends_with("_large.mp4"));
        assert!(found[0].thumbnail.ends_with("_medium.jpg"));
        assert_eq!(found[0].seconds, Some(12.0));
    }

    #[test]
    fn answers_are_cached_for_a_day_and_the_key_stays_out_of_errors() {
        let dir = tempfile::tempdir().unwrap();
        let wire = Arc::new(TableWire::default());
        let bank = Pixabay::new(
            Fetcher::new(Arc::clone(&wire) as _),
            Some(dir.path().into()),
        );
        let key = BankKey::parse("pixabay-secret").unwrap();
        let query = SearchQuery {
            kinds: vec![FoundKind::Picture],
            ..SearchQuery::first("flower", BankCode::Pixabay)
        };
        let keyed = format!(
            "{}&key=pixabay-secret",
            Pixabay::address(&query, FoundKind::Picture)
        );
        assert_eq!(
            keyed,
            "https://pixabay.com/api/?q=flower&page=1&per_page=20&safesearch=true&image_type=photo&key=pixabay-secret"
        );
        wire.answer(&keyed, Canned::ok(fixtures::read("pixabay-images.json")));
        assert_eq!(bank.search(&query, Some(&key)).unwrap().len(), 2);
        assert_eq!(bank.search(&query, Some(&key)).unwrap().len(), 2);
        assert_eq!(
            wire.sent().len(),
            1,
            "the second answer came from the cache"
        );
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let cached = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(!cached.contains("pixabay-secret"));
        }

        let other = SearchQuery {
            term: "x".into(),
            ..query
        };
        let keyed = format!(
            "{}&key=pixabay-secret",
            Pixabay::address(&other, FoundKind::Picture)
        );
        wire.answer(&keyed, Canned::status(400));
        assert_eq!(
            bank.search(&other, Some(&key)).unwrap_err(),
            BankError::KeyRefused
        );
        wire.answer(&keyed, Canned::status(500));
        let error = bank.search(&other, Some(&key)).unwrap_err();
        assert!(!format!("{error:?} {error}").contains("pixabay-secret"));
        assert_eq!(bank.search(&other, None).unwrap_err(), BankError::NoKey);
    }

    #[test]
    fn a_download_asks_for_a_fresh_address_first() {
        let wire = Arc::new(TableWire::default());
        let bank = Pixabay::new(Fetcher::new(Arc::clone(&wire) as _), None);
        let key = BankKey::parse("pixabay-secret").unwrap();
        let answer: Value = serde_json::from_str(&fixtures::read("pixabay-images.json")).unwrap();
        let mut result = results(&answer, FoundKind::Picture).unwrap().remove(0);
        with_id(&mut result);
        assert!(result.file.ends_with("#id=195893"));
        let fresh = serde_json::json!({"hits": [{"id": 195893, "pageURL": "https://pixabay.com/x/",
            "webformatURL": "https://pixabay.com/get/new_640.jpg", "largeImageURL": "https://pixabay.com/get/new_1280.jpg"}]});
        wire.answer(
            "https://pixabay.com/api/?id=195893&key=pixabay-secret",
            Canned::ok(fresh.to_string()),
        );
        wire.answer(
            "https://pixabay.com/get/new_1280.jpg",
            Canned::ok(
                &[
                    0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
                ][..],
            ),
        );
        let files = CandidateFiles {
            kind: FoundKind::Picture,
            file: result.file.clone(),
            thumbnail: result.thumbnail.clone(),
            preview: None,
        };
        let downloaded = bank
            .download(
                &files,
                Some(&key),
                &mut Vec::new(),
                &Stop::never(),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(downloaded.size, 16);
        assert_eq!(
            wire.sent().last().unwrap().0,
            "https://pixabay.com/get/new_1280.jpg"
        );
    }

    #[test]
    fn a_result_is_looked_up_by_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let wire = Arc::new(TableWire::default());
        let bank = Pixabay::new(
            Fetcher::new(Arc::clone(&wire) as _),
            Some(dir.path().into()),
        );
        let key = BankKey::parse("pixabay-secret").unwrap();
        let mut answer: Value =
            serde_json::from_str(&fixtures::read("pixabay-images.json")).unwrap();
        answer["hits"].as_array_mut().unwrap().truncate(1);
        wire.answer(
            "https://pixabay.com/api/?id=195893&key=pixabay-secret",
            Canned::ok(answer.to_string()),
        );
        let found = bank
            .look_up("195893", FoundKind::Picture, Some(&key))
            .unwrap()
            .unwrap();
        assert_eq!(found.id, "195893");
        assert!(found.file.ends_with("#id=195893"));
        wire.answer(
            "https://pixabay.com/api/?id=1&key=pixabay-secret",
            Canned::ok(r#"{"total":0,"totalHits":0,"hits":[]}"#),
        );
        assert_eq!(
            bank.look_up("1", FoundKind::Picture, Some(&key)).unwrap(),
            None
        );
        assert_eq!(
            bank.look_up("1", FoundKind::Picture, None).unwrap_err(),
            BankError::NoKey
        );
    }
}
