//! Wikimedia Commons (checked 2026-12-09):
//!
//! - Search: `action=query` on `commons.wikimedia.org/w/api.php` with a
//!   `generator=search` in the File namespace (`filetype:bitmap` for
//!   pictures, `filetype:video` for footage) and `prop=imageinfo` with the
//!   file's address, size, type, length and extended metadata.
//! - Etiquette: a User-Agent naming Bardo with a contact (Wikimedia's
//!   User-Agent policy); an identified client is allowed 200 requests a
//!   minute (an unidentified one 10), and Bardo keeps under that; a 429 or
//!   503 with `Retry-After` stops the bank for that long. Thumbnails only
//!   at the standard widths (500 for the grid, 1280 for a preview).
//! - Look-up: the same `action=query` with `pageids` (a result's id is
//!   its page id); a deleted file answers as a missing page.
//! - Licences: the machine-readable `License` of the file's metadata, read
//!   exactly (`pd`, `cc0`, `cc-by-4.0`, `cc-by-sa-3.0`…); a ported licence
//!   (`cc-by-sa-3.0-de`) or any other value is unknown. Restrictions
//!   (`personality`, `trademarked`) are kept, and the `Credit` field's
//!   addresses are where the file came from.

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FoundKind, LicenceCode,
    LicenceReading, MediaBank, SearchQuery, Stop, addresses_in, read_licence,
};
use serde_json::Value;

use crate::fetcher::Fetcher;
use crate::pace::Pace;
use crate::read::{encoded, number, seconds, some_text, text};

const API: &str = "https://commons.wikimedia.org/w/api.php";

/// The standard thumbnail widths Bardo asks for.
const GRID_WIDTH: u32 = 500;
const PREVIEW_WIDTH: u32 = 1280;

pub struct Commons {
    fetcher: Fetcher,
    pace: Pace,
}

impl Commons {
    pub fn new(fetcher: Fetcher) -> Self {
        Self {
            fetcher,
            pace: Pace::per_minute(120),
        }
    }

    fn address(query: &SearchQuery, kind: FoundKind) -> String {
        let filter = match kind {
            FoundKind::Picture => "filetype:bitmap",
            FoundKind::Footage => "filetype:video",
        };
        let per_page = query.per_page.clamp(1, bardo_domain::RESULTS_PER_TERM);
        format!(
            "{API}?action=query&format=json&formatversion=2&generator=search\
             &gsrsearch={}&gsrnamespace=6&gsrlimit={per_page}&gsroffset={}\
             &prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiurlwidth={GRID_WIDTH}\
             &iiextmetadatalanguage=en&iiextmetadatafilter=\
             License%7CLicenseShortName%7CLicenseUrl%7CUsageTerms%7CAttributionRequired%7C\
             Copyrighted%7CArtist%7CCredit%7CObjectName%7CRestrictions",
            encoded(&format!("{} {filter}", query.term)),
            (query.page.max(1) - 1) * per_page,
        )
    }
}

impl Commons {
    /// The same file information a search gives, for one page id.
    fn by_page_id(id: &str) -> String {
        format!(
            "{API}?action=query&format=json&formatversion=2&pageids={}\
             &prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiurlwidth={GRID_WIDTH}\
             &iiextmetadatalanguage=en&iiextmetadatafilter=\
             License%7CLicenseShortName%7CLicenseUrl%7CUsageTerms%7CAttributionRequired%7C\
             Copyrighted%7CArtist%7CCredit%7CObjectName%7CRestrictions",
            encoded(id),
        )
    }
}

/// What `License` reads as: Commons's `pd` is the public domain; the rest
/// are read as Bardo's codes, exactly.
fn licence(value: &str) -> LicenceReading {
    let value = value.trim().to_ascii_lowercase();
    if value == "pd" {
        return LicenceReading::Known(LicenceCode::PublicDomain);
    }
    read_licence(&value)
}

fn meta(info: &Value, field: &str) -> String {
    info.get("extmetadata")
        .and_then(|meta| meta.get(field))
        .map(|entry| text(entry, "value"))
        .unwrap_or_default()
}

/// The results of one answer, in the search's order.
pub(crate) fn results(answer: &Value) -> Result<Vec<BankResult>, BankError> {
    if let Some(error) = answer.get("error") {
        return Err(BankError::Answer(text(error, "code")));
    }
    let Some(pages) = answer.get("query").and_then(|query| query.get("pages")) else {
        // No match: Commons leaves `query` out.
        return Ok(Vec::new());
    };
    let mut pages: Vec<&Value> = pages
        .as_array()
        .ok_or_else(|| BankError::Answer("pages".into()))?
        .iter()
        .collect();
    pages.sort_by_key(|page| {
        page.get("index")
            .and_then(Value::as_u64)
            .unwrap_or(u64::MAX)
    });
    let mut results = Vec::new();
    for page in pages {
        let Some(info) = page
            .get("imageinfo")
            .and_then(Value::as_array)
            .and_then(|infos| infos.first())
        else {
            continue;
        };
        let kind = match text(info, "mime").as_str() {
            "image/jpeg" | "image/png" | "image/webp" => FoundKind::Picture,
            "video/webm" | "video/ogg" | "video/mp4" => FoundKind::Footage,
            // TIFF, GIF, SVG, PDF…: formats Bardo does not read.
            _ => continue,
        };
        let (Some(file), Some(page_address), Some(thumbnail)) = (
            some_text(info, "url"),
            some_text(info, "descriptionurl"),
            some_text(info, "thumburl"),
        ) else {
            continue;
        };
        let licence_value = meta(info, "License");
        let raw_licence = serde_json::json!({
            "License": licence_value,
            "LicenseShortName": meta(info, "LicenseShortName"),
            "LicenseUrl": meta(info, "LicenseUrl"),
            "UsageTerms": meta(info, "UsageTerms"),
            "AttributionRequired": meta(info, "AttributionRequired"),
            "Copyrighted": meta(info, "Copyrighted"),
        })
        .to_string();
        let artist = meta(info, "Artist");
        let title = Some(meta(info, "ObjectName"))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| {
                let name = text(page, "title");
                let name = name.strip_prefix("File:").unwrap_or(&name);
                name.rsplit_once('.')
                    .map_or(name, |(stem, _)| stem)
                    .to_owned()
            });
        let preview = thumbnail.contains(&format!("/{GRID_WIDTH}px-")).then(|| {
            thumbnail.replacen(
                &format!("/{GRID_WIDTH}px-"),
                &format!("/{PREVIEW_WIDTH}px-"),
                1,
            )
        });
        results.push(BankResult {
            bank: BankCode::Commons,
            id: page
                .get("pageid")
                .map(|id| id.to_string())
                .unwrap_or_else(|| text(page, "title")),
            kind,
            page: page_address,
            file,
            thumbnail,
            preview,
            title,
            author: artist.clone(),
            author_page: addresses_in(&artist)
                .into_iter()
                .find(|address| address.starts_with("https://")),
            width: number(info, "width"),
            height: number(info, "height"),
            seconds: seconds(info, "duration"),
            stated: if licence_value.is_empty() {
                vec![LicenceReading::Unknown]
            } else {
                vec![licence(&licence_value)]
            },
            raw_licence,
            origins: addresses_in(&meta(info, "Credit")),
            restrictions: meta(info, "Restrictions")
                .split('|')
                .map(str::trim)
                .filter(|restriction| !restriction.is_empty())
                .map(str::to_owned)
                .collect(),
        });
    }
    Ok(results)
}

impl MediaBank for Commons {
    fn code(&self) -> BankCode {
        BankCode::Commons
    }

    fn search(
        &self,
        query: &SearchQuery,
        _key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        let mut found = Vec::new();
        for kind in &query.kinds {
            self.pace.wait()?;
            let answer = self
                .fetcher
                .json(BankCode::Commons, &Self::address(query, *kind), None);
            self.pace.note(&answer);
            found.extend(results(&answer?)?);
        }
        Ok(found)
    }

    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        _key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        // A result's id is its page id; a deleted file's page answers as
        // missing, with no imageinfo, which reads as no result.
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(None);
        }
        self.pace.wait()?;
        let answer = self
            .fetcher
            .json(BankCode::Commons, &Self::by_page_id(id), None);
        self.pace.note(&answer);
        let found = answer.and_then(|answer| results(&answer)).map(|results| {
            results
                .into_iter()
                .filter(|result| result.kind == kind)
                .collect()
        });
        crate::looked_up(found)
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, BankCode::Commons, files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, BankCode::Commons, files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        self.pace.wait()?;
        self.fetcher.download(
            BankCode::Commons,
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

    use bardo_domain::{CcVersion, sift};

    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};
    use crate::fixtures;

    #[test]
    fn pictures_are_read_with_their_licences_restrictions_and_origins() {
        let answer: Value = serde_json::from_str(&fixtures::read("commons-pictures.json")).unwrap();
        let found = results(&answer).unwrap();
        assert_eq!(found.len(), 6);
        // In the search's order.
        assert_eq!(found[0].title, "Leuchtturm in Westerheversand crop");
        assert_eq!(
            found[0].stated,
            vec![LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V4_0))]
        );
        assert!(found[0].thumbnail.contains("/500px-"));
        assert!(found[0].preview.as_deref().unwrap().contains("/1280px-"));
        assert!(found[0].file.starts_with("https://upload.wikimedia.org/"));
        assert!(
            found[0]
                .page
                .starts_with("https://commons.wikimedia.org/wiki/File:")
        );
        // Ported licences are unknown.
        let ported = found
            .iter()
            .find(|r| r.title.starts_with("Osmussaar"))
            .unwrap();
        assert_eq!(ported.stated, vec![LicenceReading::Unknown]);
        assert!(ported.raw_licence.contains("cc-by-sa-3.0-ee"));
        let storm = found
            .iter()
            .find(|r| r.title.starts_with("Port and"))
            .unwrap();
        assert_eq!(
            storm.origins,
            vec!["https://www.youtube.com/watch?v=abc123".to_owned()]
        );
        let reyes = found
            .iter()
            .find(|r| r.title.starts_with("Point Reyes"))
            .unwrap();
        assert_eq!(
            reyes.restrictions,
            vec!["personality".to_owned(), "trademarked".to_owned()]
        );

        let sifted = sift(found.clone(), false, &[]);
        // ShareAlike (4), ported (1) left out for their licence; the storm
        // (CC BY 2.0) came from YouTube.
        assert_eq!(sifted.left_out.licence, 5);
        assert_eq!(sifted.left_out.networks, 1);
        assert!(sifted.kept.is_empty());
        let with_sa = sift(found, true, &[]);
        assert_eq!(with_sa.kept.len(), 4);
        assert!(with_sa.kept.iter().all(|(r, _, _)| !r.author.contains('<')));
    }

    #[test]
    fn footage_is_read_with_its_length() {
        let answer: Value = serde_json::from_str(&fixtures::read("commons-footage.json")).unwrap();
        let found = results(&answer).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|r| r.kind == FoundKind::Footage));
        assert!(found.iter().all(|r| r.seconds.is_some_and(|s| s > 0.0)));
        assert!(
            found
                .iter()
                .any(|r| r.stated == vec![LicenceReading::Known(LicenceCode::Cc0)])
        );
    }

    #[test]
    fn a_missing_field_or_an_odd_format_skips_the_result() {
        let answer = serde_json::json!({"query": {"pages": [
            {"index": 1, "pageid": 1, "title": "File:A.tif", "imageinfo": [{"mime": "image/tiff",
              "url": "https://upload.wikimedia.org/a.tif", "descriptionurl": "https://commons.wikimedia.org/wiki/File:A.tif",
              "thumburl": "https://thumb.wikimedia.org/a/500px-a.tif.jpg"}]},
            {"index": 2, "pageid": 2, "title": "File:B.jpg", "imageinfo": [{"mime": "image/jpeg",
              "descriptionurl": "https://commons.wikimedia.org/wiki/File:B.jpg"}]},
            {"index": 3, "pageid": 3, "title": "File:C.jpg", "imageinfo": [{"mime": "image/jpeg",
              "url": "https://upload.wikimedia.org/c.jpg", "descriptionurl": "https://commons.wikimedia.org/wiki/File:C.jpg",
              "thumburl": "https://thumb.wikimedia.org/c/500px-c.jpg"}]}
        ]}});
        let found = results(&answer).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "C");
        assert_eq!(found[0].stated, vec![LicenceReading::Unknown]);
        assert!(
            results(&serde_json::json!({"batchcomplete": true}))
                .unwrap()
                .is_empty()
        );
        assert!(results(&serde_json::json!({"error": {"code": "badvalue"}})).is_err());
    }

    #[test]
    fn a_search_asks_each_kind_and_a_limit_stops_the_bank() {
        let wire = Arc::new(TableWire::default());
        let commons = Commons::new(Fetcher::new(Arc::clone(&wire) as _));
        let query = SearchQuery::first("lighthouse", BankCode::Commons);
        wire.answer(
            &Commons::address(&query, FoundKind::Picture),
            Canned::ok(fixtures::read("commons-pictures.json")),
        );
        wire.answer(
            &Commons::address(&query, FoundKind::Footage),
            Canned::ok(fixtures::read("commons-footage.json")),
        );
        assert_eq!(commons.search(&query, None).unwrap().len(), 9);
        let sent = wire.sent();
        assert!(sent[0].0.contains("gsrsearch=lighthouse+filetype%3Abitmap"));
        assert!(sent[0].0.contains("gsrlimit=20"));
        assert!(sent[1].0.contains("filetype%3Avideo"));

        let other = SearchQuery::first("storm", BankCode::Commons);
        wire.answer(
            &Commons::address(&other, FoundKind::Picture),
            Canned::status(429).with("retry-after", "120"),
        );
        assert!(matches!(
            commons.search(&other, None),
            Err(BankError::Limit { .. })
        ));
        // Limited: the next search fails without a request.
        let before = wire.sent().len();
        assert!(matches!(
            commons.search(&query, None),
            Err(BankError::Limit { .. })
        ));
        assert_eq!(wire.sent().len(), before);
    }

    #[test]
    fn a_file_is_looked_up_by_its_page_id_and_a_deleted_one_is_none() {
        let wire = Arc::new(TableWire::default());
        let bank = Commons::new(Fetcher::new(Arc::clone(&wire) as _));
        wire.answer(
            &Commons::by_page_id("46794124"),
            Canned::ok(fixtures::read("commons-pictures.json")),
        );
        let found = bank
            .look_up("46794124", FoundKind::Picture, None)
            .unwrap()
            .unwrap();
        assert_eq!(found.id, "46794124");
        wire.answer(
            &Commons::by_page_id("1"),
            Canned::ok(fixtures::read("commons-missing.json")),
        );
        assert_eq!(bank.look_up("1", FoundKind::Picture, None).unwrap(), None);
        // A title is not a page id: nothing is asked.
        assert_eq!(
            bank.look_up("File:A.jpg", FoundKind::Picture, None)
                .unwrap(),
            None
        );
        assert_eq!(wire.sent().len(), 2);
    }
}
