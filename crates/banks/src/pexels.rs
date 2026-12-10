//! Pexels (checked 2026-12-09):
//!
//! - Search: `GET https://api.pexels.com/v1/search` for photos and
//!   `GET https://api.pexels.com/v1/videos/search` for videos, with
//!   `query`, `page` and `per_page`; the key goes in the `Authorization`
//!   header, to `api.pexels.com` only.
//! - Look-up: `GET https://api.pexels.com/v1/photos/{id}` and
//!   `GET https://api.pexels.com/v1/videos/videos/{id}` answer one result
//!   as a search lists it, or a 404 once it is gone.
//! - Etiquette: 200 requests an hour and 20,000 a month by default; a 429
//!   stops the bank. Where its results appear the app shows a link to
//!   Pexels, and every photographer is credited with a link to the photo's
//!   page on Pexels.
//! - Licence: the Pexels licence for every result.
//! - Files: a photo's original; for footage, the largest MP4 rendition at
//!   most 1920 pixels wide (Full HD), or the smallest one when none is.

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FoundKind, LicenceCode,
    LicenceReading, MediaBank, SearchQuery, Stop,
};
use serde_json::Value;

use crate::fetcher::{Fetcher, KeyHeader};
use crate::pace::Pace;
use crate::read::{encoded, number, seconds, some_text, text};

const API: &str = "https://api.pexels.com/v1";
const API_HOST: &str = "api.pexels.com";

pub struct Pexels {
    fetcher: Fetcher,
    pace: Pace,
}

impl Pexels {
    pub fn new(fetcher: Fetcher) -> Self {
        Self {
            fetcher,
            pace: Pace::per_minute(60),
        }
    }

    fn address(query: &SearchQuery, kind: FoundKind) -> String {
        let path = match kind {
            FoundKind::Picture => "search",
            FoundKind::Footage => "videos/search",
        };
        format!(
            "{API}/{path}?query={}&page={}&per_page={}",
            encoded(&query.term),
            query.page.max(1),
            query.per_page.clamp(1, bardo_domain::RESULTS_PER_TERM),
        )
    }

    fn key(key: Option<&BankKey>) -> Result<KeyHeader, BankError> {
        let key = key.ok_or(BankError::NoKey)?;
        Ok(KeyHeader {
            host: API_HOST.into(),
            name: "authorization".into(),
            value: key.expose().to_owned(),
        })
    }
}

fn licence() -> (Vec<LicenceReading>, String) {
    (
        vec![LicenceReading::Known(LicenceCode::Pexels)],
        r#"{"license":"Pexels License","url":"https://www.pexels.com/license/"}"#.to_owned(),
    )
}

pub(crate) fn photos(answer: &Value) -> Result<Vec<BankResult>, BankError> {
    let list = answer
        .get("photos")
        .and_then(Value::as_array)
        .ok_or_else(|| BankError::Answer("photos".into()))?;
    let mut results = Vec::new();
    for photo in list {
        let src = photo.get("src").cloned().unwrap_or(Value::Null);
        let (Some(id), Some(page), Some(file), Some(thumbnail)) = (
            some_text(photo, "id"),
            some_text(photo, "url"),
            some_text(&src, "original"),
            some_text(&src, "medium"),
        ) else {
            continue;
        };
        let (stated, raw_licence) = licence();
        results.push(BankResult {
            bank: BankCode::Pexels,
            id,
            kind: FoundKind::Picture,
            page,
            file,
            thumbnail,
            preview: some_text(&src, "large2x"),
            title: text(photo, "alt"),
            author: text(photo, "photographer"),
            author_page: some_text(photo, "photographer_url"),
            width: number(photo, "width"),
            height: number(photo, "height"),
            seconds: None,
            stated,
            raw_licence,
            origins: Vec::new(),
            restrictions: Vec::new(),
        });
    }
    Ok(results)
}

/// The rendition Bardo downloads: the widest MP4 at most Full HD, or the
/// narrowest when every one is wider.
fn rendition(files: &[Value]) -> Option<&Value> {
    let mp4: Vec<&Value> = files
        .iter()
        .filter(|file| text(file, "file_type") == "video/mp4" && some_text(file, "link").is_some())
        .collect();
    let width = |file: &Value| number(file, "width").unwrap_or(0);
    mp4.iter()
        .copied()
        .filter(|file| width(file) <= 1920)
        .max_by_key(|file| width(file))
        .or_else(|| mp4.iter().copied().min_by_key(|file| width(file)))
}

pub(crate) fn videos(answer: &Value) -> Result<Vec<BankResult>, BankError> {
    let list = answer
        .get("videos")
        .and_then(Value::as_array)
        .ok_or_else(|| BankError::Answer("videos".into()))?;
    let mut results = Vec::new();
    for video in list {
        let files = video
            .get("video_files")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let Some(chosen) = rendition(files) else {
            continue;
        };
        let thumbnail = video
            .get("video_pictures")
            .and_then(Value::as_array)
            .and_then(|pictures| pictures.first())
            .and_then(|picture| some_text(picture, "picture"))
            .or_else(|| some_text(video, "image"));
        let (Some(id), Some(page), Some(thumbnail)) =
            (some_text(video, "id"), some_text(video, "url"), thumbnail)
        else {
            continue;
        };
        let user = video.get("user").cloned().unwrap_or(Value::Null);
        let (stated, raw_licence) = licence();
        results.push(BankResult {
            bank: BankCode::Pexels,
            id,
            kind: FoundKind::Footage,
            title: page
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .map(|slug| {
                    slug.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-')
                        .replace('-', " ")
                })
                .unwrap_or_default(),
            page,
            file: text(chosen, "link"),
            thumbnail,
            preview: some_text(video, "image"),
            author: text(&user, "name"),
            author_page: some_text(&user, "url"),
            width: number(chosen, "width"),
            height: number(chosen, "height"),
            seconds: seconds(video, "duration"),
            stated,
            raw_licence,
            origins: Vec::new(),
            restrictions: Vec::new(),
        });
    }
    Ok(results)
}

impl MediaBank for Pexels {
    fn code(&self) -> BankCode {
        BankCode::Pexels
    }

    fn search(
        &self,
        query: &SearchQuery,
        key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        let key = Self::key(key)?;
        let mut found = Vec::new();
        for kind in &query.kinds {
            self.pace.wait()?;
            let answer =
                self.fetcher
                    .json(BankCode::Pexels, &Self::address(query, *kind), Some(&key));
            self.pace.note(&answer);
            let answer = answer?;
            found.extend(match kind {
                FoundKind::Picture => photos(&answer)?,
                FoundKind::Footage => videos(&answer)?,
            });
        }
        Ok(found)
    }

    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        let key = Self::key(key)?;
        if !crate::digits(id) {
            return Err(crate::odd_id());
        }
        let (path, list) = match kind {
            FoundKind::Picture => ("photos", "photos"),
            FoundKind::Footage => ("videos/videos", "videos"),
        };
        self.pace.wait()?;
        let answer = self.fetcher.json(
            BankCode::Pexels,
            &format!("{API}/{path}/{}", encoded(id)),
            Some(&key),
        );
        self.pace.note(&answer);
        crate::looked_up(answer.and_then(|one| {
            let wrapped = serde_json::json!({ list: [one] });
            match kind {
                FoundKind::Picture => photos(&wrapped),
                FoundKind::Footage => videos(&wrapped),
            }
            .map(|found| found.into_iter().filter(|result| result.id == id).collect())
        }))
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, BankCode::Pexels, files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, BankCode::Pexels, files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        // Files are on Pexels's file hosts, which take no key.
        self.fetcher.download(
            BankCode::Pexels,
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

    use bardo_domain::sift;

    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};
    use crate::fixtures;

    #[test]
    fn photos_and_videos_are_read() {
        let answer: Value = serde_json::from_str(&fixtures::read("pexels-photos.json")).unwrap();
        let found = photos(&answer).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].author, "Lukas Rodriguez");
        assert!(found[0].file.ends_with("pexels-photo-3573351.png"));
        assert_eq!(
            found[0].stated,
            vec![LicenceReading::Known(LicenceCode::Pexels)]
        );
        let sifted = sift(found, false, &[], None);
        // The second photographer's page is on Instagram.
        assert_eq!(sifted.left_out.networks, 1);
        assert_eq!(sifted.kept.len(), 1);

        let answer: Value = serde_json::from_str(&fixtures::read("pexels-videos.json")).unwrap();
        let found = videos(&answer).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].file.ends_with("hd_1920_1014_24fps.mp4"));
        assert_eq!(found[0].seconds, Some(32.0));
        assert_eq!(found[0].title, "video of forest");
        assert!(found[0].thumbnail.contains("/pictures/preview-0.jpg"));
        assert_eq!(sift(found, false, &[], None).kept.len(), 1);
    }

    #[test]
    fn the_key_goes_in_the_header_to_the_api_only() {
        let wire = Arc::new(TableWire::default());
        let pexels = Pexels::new(Fetcher::new(Arc::clone(&wire) as _));
        let query = SearchQuery::first("forest", BankCode::Pexels);
        assert_eq!(pexels.search(&query, None).unwrap_err(), BankError::NoKey);
        let key = BankKey::parse("pexels-secret-key").unwrap();
        wire.answer(
            &Pexels::address(&query, FoundKind::Picture),
            Canned::ok(fixtures::read("pexels-photos.json")),
        );
        wire.answer(
            &Pexels::address(&query, FoundKind::Footage),
            Canned::status(401),
        );
        assert_eq!(
            pexels.search(&query, Some(&key)).unwrap_err(),
            BankError::KeyRefused
        );
        let sent = wire.sent();
        assert_eq!(
            sent[0].0,
            "https://api.pexels.com/v1/search?query=forest&page=1&per_page=20"
        );
        assert_eq!(
            sent[1].0,
            "https://api.pexels.com/v1/videos/search?query=forest&page=1&per_page=20"
        );
        assert!(sent.iter().all(|(_, headers)| {
            headers
                .iter()
                .any(|(name, value)| name == "authorization" && value == "pexels-secret-key")
        }));
        assert!(
            sent.iter()
                .all(|(url, _)| !url.contains("pexels-secret-key"))
        );
    }

    #[test]
    fn a_photo_or_video_is_looked_up_by_its_id_with_the_key() {
        let wire = Arc::new(TableWire::default());
        let bank = Pexels::new(Fetcher::new(Arc::clone(&wire) as _));
        let key = BankKey::parse("pexels-secret").unwrap();
        let photos: Value = serde_json::from_str(&fixtures::read("pexels-photos.json")).unwrap();
        wire.answer(
            "https://api.pexels.com/v1/photos/3573351",
            Canned::ok(photos["photos"][0].to_string()),
        );
        let found = bank
            .look_up("3573351", FoundKind::Picture, Some(&key))
            .unwrap()
            .unwrap();
        assert_eq!(found.id, "3573351");
        assert_eq!(
            found.stated,
            vec![LicenceReading::Known(LicenceCode::Pexels)]
        );
        let videos: Value = serde_json::from_str(&fixtures::read("pexels-videos.json")).unwrap();
        let video_id = videos["videos"][0]["id"].to_string();
        wire.answer(
            &format!("https://api.pexels.com/v1/videos/videos/{video_id}"),
            Canned::ok(videos["videos"][0].to_string()),
        );
        let found = bank
            .look_up(&video_id, FoundKind::Footage, Some(&key))
            .unwrap()
            .unwrap();
        assert_eq!(found.kind, FoundKind::Footage);
        wire.answer("https://api.pexels.com/v1/photos/1", Canned::status(404));
        assert_eq!(
            bank.look_up("1", FoundKind::Picture, Some(&key)).unwrap(),
            None
        );
        assert_eq!(
            bank.look_up("1", FoundKind::Picture, None).unwrap_err(),
            BankError::NoKey
        );
        assert!(
            wire.sent()
                .iter()
                .all(|(_, headers)| headers.iter().any(|(name, _)| name == "authorization"))
        );
    }
}
