//! Openverse (checked 2026-12-09):
//!
//! - Search: `GET https://api.openverse.org/v1/images/` with `q`, `page`,
//!   `page_size` (anonymous clients get at most 20), `license_type=
//!   commercial,modification` and `mature=false`. Pictures only.
//! - Etiquette: anonymous requests are limited (on 2026-12-09 the headers
//!   said 100 a minute and 1,000 a day), so a search spends its terms
//!   carefully and the bank stops on its first 429 for as long as the
//!   answer says. Registered clients (a client-credentials token, two
//!   requests) get more; Bardo searches anonymously for now.
//! - Openverse indexes other collections: a result is kept only when its
//!   file sits on Flickr's or Commons's file host; thumbnails come from
//!   Openverse itself.
//! - Look-up: `GET https://api.openverse.org/v1/images/{id}/` answers one
//!   result as a search lists it, or a 404 once it is gone.
//! - Licences: `license` with `license_version` (`by` 2.0 is
//!   `cc-by-2.0`, `pdm` is the public domain mark, `cc0`); NonCommercial
//!   and NoDerivatives are refused, anything else is unknown.

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FoundKind, LicenceCode,
    LicenceReading, MediaBank, SearchQuery, Stop, read_licence,
};
use serde_json::Value;

use crate::fetcher::Fetcher;
use crate::pace::Pace;
use crate::read::{encoded, number, some_text, text};

const API: &str = "https://api.openverse.org/v1/images/";

pub struct Openverse {
    fetcher: Fetcher,
    pace: Pace,
}

impl Openverse {
    pub fn new(fetcher: Fetcher) -> Self {
        Self {
            fetcher,
            pace: Pace::per_minute(60),
        }
    }

    fn address(query: &SearchQuery) -> String {
        format!(
            "{API}?q={}&page={}&page_size={}&license_type=commercial,modification&mature=false",
            encoded(&query.term),
            query.page.max(1),
            query.per_page.clamp(1, bardo_domain::RESULTS_PER_TERM),
        )
    }
}

fn licence(name: &str, version: &str) -> LicenceReading {
    match name {
        "cc0" => LicenceReading::Known(LicenceCode::Cc0),
        "pdm" => LicenceReading::Known(LicenceCode::PublicDomain),
        _ if !name.is_empty() && !version.is_empty() => {
            read_licence(&format!("cc-{name}-{version}"))
        }
        _ => LicenceReading::Unknown,
    }
}

pub(crate) fn results(answer: &Value) -> Result<Vec<BankResult>, BankError> {
    let list = answer
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| BankError::Answer("results".into()))?;
    let mut results = Vec::new();
    for item in list {
        let (Some(id), Some(page), Some(file), Some(thumbnail)) = (
            some_text(item, "id"),
            some_text(item, "foreign_landing_url"),
            some_text(item, "url"),
            some_text(item, "thumbnail"),
        ) else {
            continue;
        };
        let name = text(item, "license").to_ascii_lowercase();
        let version = text(item, "license_version");
        let raw_licence = serde_json::json!({
            "license": name,
            "license_version": version,
            "license_url": text(item, "license_url"),
            "provider": text(item, "provider"),
            "source": text(item, "source"),
        })
        .to_string();
        results.push(BankResult {
            bank: BankCode::Openverse,
            id,
            kind: FoundKind::Picture,
            page,
            file: file.clone(),
            thumbnail,
            preview: Some(file),
            title: text(item, "title"),
            author: text(item, "creator"),
            author_page: some_text(item, "creator_url"),
            width: number(item, "width"),
            height: number(item, "height"),
            seconds: None,
            stated: vec![licence(&name, &version)],
            raw_licence,
            origins: Vec::new(),
            restrictions: Vec::new(),
        });
    }
    Ok(results)
}

impl MediaBank for Openverse {
    fn code(&self) -> BankCode {
        BankCode::Openverse
    }

    fn search(
        &self,
        query: &SearchQuery,
        _key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        if !query.kinds.contains(&FoundKind::Picture) {
            return Ok(Vec::new());
        }
        self.pace.wait()?;
        let answer = self
            .fetcher
            .json(BankCode::Openverse, &Self::address(query), None);
        self.pace.note(&answer);
        results(&answer?)
    }

    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        _key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        if kind != FoundKind::Picture {
            return Ok(None);
        }
        // Openverse's ids are UUIDs.
        if id.len() != 36
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        {
            return Err(crate::odd_id());
        }
        self.pace.wait()?;
        let answer =
            self.fetcher
                .json(BankCode::Openverse, &format!("{API}{}/", encoded(id)), None);
        self.pace.note(&answer);
        crate::looked_up(
            answer
                .and_then(|one| results(&serde_json::json!({ "results": [one] })))
                .map(|found| found.into_iter().filter(|result| result.id == id).collect()),
        )
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, BankCode::Openverse, files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, BankCode::Openverse, files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        self.fetcher.download(
            BankCode::Openverse,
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

    use bardo_domain::{CcVersion, Refusal, sift};

    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};
    use crate::fixtures;

    #[test]
    fn results_are_read_with_their_licences() {
        let answer: Value = serde_json::from_str(&fixtures::read("openverse-images.json")).unwrap();
        let found = results(&answer).unwrap();
        assert_eq!(found.len(), 6);
        assert_eq!(
            found[0].stated,
            vec![LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V2_0))]
        );
        assert_eq!(
            found[1].stated,
            vec![LicenceReading::Known(LicenceCode::PublicDomain)]
        );
        assert_eq!(
            found[2].stated,
            vec![LicenceReading::Known(LicenceCode::CcBy(CcVersion::V2_0))]
        );
        assert_eq!(
            found[4].stated,
            vec![LicenceReading::Refused(Refusal::NonCommercial)]
        );
        assert_eq!(found[5].stated, vec![LicenceReading::Unknown]);
        assert!(
            found
                .iter()
                .all(|r| r.thumbnail.starts_with("https://api.openverse.org/"))
        );

        let sifted = sift(found, false, &[], None);
        // BY-SA (off), NC and sampling+ out; PDM, BY and PDM kept.
        assert_eq!(sifted.left_out.licence, 3);
        assert_eq!(sifted.kept.len(), 3);
    }

    #[test]
    fn a_file_on_a_host_openverse_does_not_vouch_for_is_left_out() {
        let answer: Value = serde_json::from_str(&fixtures::read("openverse-images.json")).unwrap();
        let mut found = results(&answer).unwrap();
        found[1].file = "https://example-museum.org/a.jpg".into();
        found[1].preview = Some(found[1].file.clone());
        let sifted = sift(found, false, &[], None);
        assert_eq!(sifted.left_out.hosts, 1);
        assert_eq!(sifted.kept.len(), 2);
    }

    #[test]
    fn searches_anonymously_and_stops_on_its_limit() {
        let wire = Arc::new(TableWire::default());
        let bank = Openverse::new(Fetcher::new(Arc::clone(&wire) as _));
        let query = SearchQuery::first("apollo 11", BankCode::Openverse);
        assert_eq!(
            Openverse::address(&query),
            "https://api.openverse.org/v1/images/?q=apollo+11&page=1&page_size=20&license_type=commercial,modification&mature=false"
        );
        wire.answer(
            &Openverse::address(&query),
            Canned::status(429).with("retry-after", "292"),
        );
        assert_eq!(
            bank.search(&query, None).unwrap_err(),
            BankError::Limit {
                wait: Some(std::time::Duration::from_secs(292))
            }
        );
        let footage = SearchQuery {
            kinds: vec![FoundKind::Footage],
            ..query
        };
        assert!(bank.search(&footage, None).unwrap().is_empty());
        assert_eq!(wire.sent().len(), 1);
    }

    #[test]
    fn a_result_is_looked_up_by_its_id_and_a_gone_one_is_none() {
        let wire = Arc::new(TableWire::default());
        let bank = Openverse::new(Fetcher::new(Arc::clone(&wire) as _));
        let id = "79725d88-81f9-41e8-8f6c-b7dc0bbfcbea";
        wire.answer(
            &format!("https://api.openverse.org/v1/images/{id}/"),
            Canned::ok(fixtures::read("openverse-image.json")),
        );
        let found = bank.look_up(id, FoundKind::Picture, None).unwrap().unwrap();
        assert_eq!(found.id, id);
        assert_eq!(
            found.page,
            "https://www.flickr.com/photos/54060879@N02/6803749855"
        );
        assert_eq!(
            found.stated,
            vec![LicenceReading::Known(LicenceCode::CcBy(CcVersion::V2_0))]
        );
        wire.answer(
            "https://api.openverse.org/v1/images/00000000-0000-0000-0000-000000000000/",
            Canned::status(404),
        );
        assert_eq!(
            bank.look_up(
                "00000000-0000-0000-0000-000000000000",
                FoundKind::Picture,
                None
            )
            .unwrap(),
            None
        );
        // Openverse lists pictures only.
        assert_eq!(bank.look_up(id, FoundKind::Footage, None).unwrap(), None);
        // An id that is not one of Openverse's is refused before anything is sent.
        assert!(
            bank.look_up("../audio/x", FoundKind::Picture, None)
                .is_err()
        );
        assert_eq!(wire.sent().len(), 2);
    }
}
