//! The NASA Image and Video Library (checked 2026-12-09):
//!
//! - Search: `GET https://images-api.nasa.gov/search` with `q`,
//!   `media_type=image,video`, `page` and `page_size`; no key. A picture's
//!   original is its `canonical` link; footage's files are listed by
//!   `GET /asset/{nasa_id}`, which answers with `http` addresses on
//!   `images-assets.nasa.gov`: Bardo asks for them over `https`.
//! - Etiquette: no documented limit; Bardo keeps to one request a second.
//! - Licences: NASA's own work is a US federal government work, used under
//!   NASA's media guidelines (no insignia as branding, no implied
//!   endorsement, no astronaut's likeness to promote). A result credited
//!   to anyone else (JPL and Caltech, ESA, a university, a photographer
//!   or agency) is unknown.

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FetchRefusal, FoundKind,
    LicenceCode, LicenceReading, MediaBank, SearchQuery, Stop,
};
use serde_json::Value;

use crate::fetcher::Fetcher;
use crate::pace::Pace;
use crate::read::{encoded, some_text, text};

const API: &str = "https://images-api.nasa.gov";
const ASSETS_HTTP: &str = "http://images-assets.nasa.gov/";
const ASSETS: &str = "https://images-assets.nasa.gov/";

/// Who, credited with NASA, makes a result someone else's.
const NOT_NASA: [&str; 16] = [
    "jpl",
    "caltech",
    "esa",
    "jaxa",
    "csa",
    "stsci",
    "aura",
    "swri",
    "jhuapl",
    "apl",
    "msss",
    "university",
    "univ.",
    "institute",
    "getty",
    "reuters",
];

pub struct Nasa {
    fetcher: Fetcher,
    pace: Pace,
}

impl Nasa {
    pub fn new(fetcher: Fetcher) -> Self {
        Self {
            fetcher,
            pace: Pace::per_minute(60),
        }
    }

    fn address(query: &SearchQuery) -> String {
        let media: Vec<&str> = query
            .kinds
            .iter()
            .map(|kind| match kind {
                FoundKind::Picture => "image",
                FoundKind::Footage => "video",
            })
            .collect();
        format!(
            "{API}/search?q={}&media_type={}&page={}&page_size={}",
            encoded(&query.term),
            media.join(","),
            query.page.max(1),
            query.per_page.clamp(1, bardo_domain::RESULTS_PER_TERM),
        )
    }

    /// The files footage's asset list names, best first: the original,
    /// then smaller renditions.
    fn footage_files(&self, list: &str) -> Result<Vec<String>, BankError> {
        self.pace.wait()?;
        let answer = self.fetcher.json(BankCode::Nasa, list, None);
        self.pace.note(&answer);
        let answer = answer?;
        let items = answer
            .get("collection")
            .and_then(|collection| collection.get("items"))
            .and_then(Value::as_array)
            .ok_or_else(|| BankError::Answer("asset items".into()))?;
        let hrefs: Vec<String> = items
            .iter()
            .filter_map(|item| some_text(item, "href"))
            .map(|href| match href.strip_prefix(ASSETS_HTTP) {
                Some(rest) => format!("{ASSETS}{rest}"),
                None => href,
            })
            .collect();
        let mut files = Vec::new();
        for rendition in [
            "~orig.mp4",
            "~large.mp4",
            "~medium.mp4",
            "~small.mp4",
            "~mobile.mp4",
        ] {
            files.extend(
                hrefs
                    .iter()
                    .filter(|href| href.ends_with(rendition))
                    .cloned(),
            );
        }
        if files.is_empty() {
            return Err(BankError::Gone);
        }
        Ok(files)
    }
}

/// Whether `credit` names NASA alone (`NASA`, `NASA/Bill Ingalls`, `NASA
/// or National Aeronautics and Space Administration`).
fn nasa_only(credit: &str) -> bool {
    let lower = credit.to_ascii_lowercase();
    lower.starts_with("nasa")
        && !lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
            .any(|word| NOT_NASA.contains(&word))
}

pub(crate) fn results(answer: &Value) -> Result<Vec<BankResult>, BankError> {
    let items = answer
        .get("collection")
        .and_then(|collection| collection.get("items"))
        .and_then(Value::as_array)
        .ok_or_else(|| BankError::Answer("items".into()))?;
    let mut results = Vec::new();
    for item in items {
        let Some(data) = item
            .get("data")
            .and_then(Value::as_array)
            .and_then(|data| data.first())
        else {
            continue;
        };
        let kind = match text(data, "media_type").as_str() {
            "image" => FoundKind::Picture,
            "video" => FoundKind::Footage,
            _ => continue,
        };
        let Some(id) = some_text(data, "nasa_id") else {
            continue;
        };
        let links: Vec<(String, String)> = item
            .get("links")
            .and_then(Value::as_array)
            .map(|links| {
                links
                    .iter()
                    .filter_map(|link| Some((text(link, "rel"), some_text(link, "href")?)))
                    .collect()
            })
            .unwrap_or_default();
        let link = |rel: &str, suffix: &str| {
            links
                .iter()
                .find(|(held, href)| held == rel && href.ends_with(suffix))
                .map(|(_, href)| href.clone())
        };
        let Some(thumbnail) = link("preview", "") else {
            continue;
        };
        let file = match kind {
            FoundKind::Picture => match link("canonical", "") {
                Some(file) => file,
                None => continue,
            },
            FoundKind::Footage => format!("{API}/asset/{}", encoded(&id)),
        };
        let preview = link("alternate", "~large.jpg").or_else(|| link("alternate", "~medium.jpg"));
        let photographer = text(data, "photographer");
        let secondary = text(data, "secondary_creator");
        let credits: Vec<&str> = [photographer.as_str(), secondary.as_str()]
            .into_iter()
            .filter(|credit| !credit.is_empty())
            .collect();
        let description = text(data, "description");
        let credited_elsewhere = description
            .to_ascii_lowercase()
            .split("credit:")
            .skip(1)
            .map(|credit| {
                let credit = credit.split(['\n', ';']).next().unwrap_or_default();
                credit
                    .split(". ")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            })
            .any(|credit| !nasa_only(&credit));
        let stated = if credits.iter().all(|credit| nasa_only(credit)) && !credited_elsewhere {
            vec![LicenceReading::Known(LicenceCode::UsGov)]
        } else {
            vec![LicenceReading::Unknown]
        };
        let raw_licence = serde_json::json!({
            "center": text(data, "center"),
            "photographer": photographer,
            "secondary_creator": secondary,
        })
        .to_string();
        let author = credits
            .first()
            .map(|credit| (*credit).to_owned())
            .unwrap_or_else(|| match text(data, "center") {
                center if center.is_empty() => "NASA".to_owned(),
                center => format!("NASA {center}"),
            });
        results.push(BankResult {
            bank: BankCode::Nasa,
            page: format!("https://images.nasa.gov/details/{}", encoded(&id)),
            id,
            kind,
            file,
            thumbnail,
            preview,
            title: text(data, "title"),
            author,
            author_page: None,
            width: None,
            height: None,
            seconds: None,
            stated,
            raw_licence,
            origins: Vec::new(),
            restrictions: Vec::new(),
        });
    }
    Ok(results)
}

impl MediaBank for Nasa {
    fn code(&self) -> BankCode {
        BankCode::Nasa
    }

    fn search(
        &self,
        query: &SearchQuery,
        _key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        if query.kinds.is_empty() {
            return Ok(Vec::new());
        }
        self.pace.wait()?;
        let answer = self
            .fetcher
            .json(BankCode::Nasa, &Self::address(query), None);
        self.pace.note(&answer);
        results(&answer?)
    }

    fn look_up(
        &self,
        id: &str,
        kind: FoundKind,
        _key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        // NASA ids are letters, digits, dashes, underscores and dots.
        let fits = !id.is_empty()
            && id.len() <= 100
            && !id.starts_with('.')
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
        if !fits {
            return Err(crate::odd_id());
        }
        self.pace.wait()?;
        let answer = self.fetcher.json(
            BankCode::Nasa,
            &format!("{API}/search?nasa_id={}", encoded(id)),
            None,
        );
        self.pace.note(&answer);
        let found = answer.and_then(|answer| results(&answer)).map(|results| {
            results
                .into_iter()
                .filter(|result| result.id == id && result.kind == kind)
                .collect()
        });
        crate::looked_up(found)
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::thumbnail(&self.fetcher, BankCode::Nasa, files)
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        crate::preview(&self.fetcher, BankCode::Nasa, files)
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        match files.kind {
            FoundKind::Picture => {
                self.pace.wait()?;
                self.fetcher.download(
                    BankCode::Nasa,
                    &files.file,
                    None,
                    files.kind,
                    to,
                    stop,
                    progress,
                )
            }
            FoundKind::Footage => {
                // The first rendition within the size limit. The next one is
                // tried only when the refusal came before anything was
                // written (a stated length too large): a body cut off while
                // streaming has filled `to`, which another body must not
                // follow.
                let mut last = BankError::Gone;
                let mut counted = Counted { to, written: 0 };
                for file in self.footage_files(&files.file)? {
                    self.pace.wait()?;
                    match self.fetcher.download(
                        BankCode::Nasa,
                        &file,
                        None,
                        files.kind,
                        &mut counted,
                        stop,
                        progress,
                    ) {
                        Err(BankError::Refused(FetchRefusal::TooLarge)) if counted.written == 0 => {
                            last = BankError::Refused(FetchRefusal::TooLarge);
                        }
                        other => return other,
                    }
                }
                Err(last)
            }
        }
    }
}

/// A writer that counts what went through it.
struct Counted<'a> {
    to: &'a mut dyn std::io::Write,
    written: u64,
}

impl std::io::Write for Counted<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.to.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.to.flush()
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
    fn nasa_work_is_a_government_work_and_anyone_elses_is_unknown() {
        let answer: Value = serde_json::from_str(&fixtures::read("nasa-search.json")).unwrap();
        let found = results(&answer).unwrap();
        assert_eq!(found.len(), 6);
        let jpl = found.iter().find(|r| r.id == "PIA09879").unwrap();
        assert_eq!(jpl.stated, vec![LicenceReading::Unknown]);
        let ksc = found
            .iter()
            .find(|r| r.id == "KSC-20200827-PH-JBS01_0035")
            .unwrap();
        assert_eq!(ksc.stated, vec![LicenceReading::Known(LicenceCode::UsGov)]);
        assert_eq!(ksc.author, "NASA/Ben Smegelsky");
        assert!(ksc.file.ends_with("~orig.jpg"));
        assert!(ksc.thumbnail.ends_with("~thumb.jpg"));
        assert!(ksc.preview.as_deref().unwrap().ends_with("~large.jpg"));
        assert_eq!(
            ksc.page,
            "https://images.nasa.gov/details/KSC-20200827-PH-JBS01_0035"
        );
        let sifted = sift(found, false, &[], None);
        assert_eq!(sifted.left_out.licence, 1);
        assert_eq!(sifted.kept.len(), 5);
    }

    #[test]
    fn credits_are_read_for_nasa_alone() {
        for credit in [
            "NASA",
            "NASA/Bill Ingalls",
            "NASA or National Aeronautics and Space Administration",
        ] {
            assert!(nasa_only(credit), "{credit}");
        }
        for credit in [
            "NASA/JPL-Caltech",
            "NASA/JPL/Space Science Institute",
            "NASA, ESA",
            "NASA/Johns Hopkins APL",
            "Getty Images",
            "ESA",
        ] {
            assert!(!nasa_only(credit), "{credit}");
        }
        let answer = serde_json::json!({"collection": {"items": [{
            "data": [{"nasa_id": "x1", "media_type": "image", "title": "X",
                      "description": "A view. Image credit: NASA/JPL-Caltech/MSSS"}],
            "links": [{"rel": "preview", "href": "https://images-assets.nasa.gov/image/x1/x1~thumb.jpg"},
                      {"rel": "canonical", "href": "https://images-assets.nasa.gov/image/x1/x1~orig.jpg"}]
        }]}});
        assert_eq!(
            results(&answer).unwrap()[0].stated,
            vec![LicenceReading::Unknown]
        );
    }

    #[test]
    fn footage_is_downloaded_from_its_asset_list_over_https() {
        let wire = Arc::new(TableWire::default());
        let nasa = Nasa::new(Fetcher::new(Arc::clone(&wire) as _));
        let answer: Value = serde_json::from_str(&fixtures::read("nasa-video.json")).unwrap();
        let found = results(&answer).unwrap();
        let footage = &found[0];
        assert_eq!(footage.kind, FoundKind::Footage);
        assert_eq!(
            footage.stated,
            vec![LicenceReading::Known(LicenceCode::UsGov)]
        );
        assert_eq!(
            footage.file,
            "https://images-api.nasa.gov/asset/ksc_021706_lighthouse"
        );
        wire.answer(
            &footage.file,
            Canned::ok(fixtures::read("nasa-asset-video.json")),
        );
        let orig = "https://images-assets.nasa.gov/video/ksc_021706_lighthouse/ksc_021706_lighthouse~orig.mp4";
        wire.answer(
            orig,
            Canned::ok(&b"\0\0\0\x18ftypmp42\0\0\0\0isommp42"[..])
                .with("content-length", "99999999999"),
        );
        let large = "https://images-assets.nasa.gov/video/ksc_021706_lighthouse/ksc_021706_lighthouse~small.mp4";
        wire.answer(
            large,
            Canned::ok(&b"\0\0\0\x18ftypmp42\0\0\0\0isommp42"[..]),
        );
        let files = CandidateFiles {
            kind: FoundKind::Footage,
            file: footage.file.clone(),
            thumbnail: footage.thumbnail.clone(),
            preview: None,
        };
        let mut out = Vec::new();
        let downloaded = nasa
            .download(&files, None, &mut out, &Stop::never(), &mut |_| {})
            .unwrap();
        assert_eq!(downloaded.format, bardo_domain::FileFormat::Mp4);
        let sent: Vec<String> = wire.sent().into_iter().map(|(url, _)| url).collect();
        assert!(sent.iter().all(|url| url.starts_with("https://")));
        assert!(
            sent.contains(&orig.to_owned()),
            "the original is tried first"
        );
        assert_eq!(sent.last().unwrap(), large);
    }

    #[test]
    fn a_result_is_looked_up_by_its_nasa_id() {
        let wire = Arc::new(TableWire::default());
        let bank = Nasa::new(Fetcher::new(Arc::clone(&wire) as _));
        wire.answer(
            "https://images-api.nasa.gov/search?nasa_id=PIA09879",
            Canned::ok(fixtures::read("nasa-search.json")),
        );
        let found = bank
            .look_up("PIA09879", FoundKind::Picture, None)
            .unwrap()
            .unwrap();
        assert_eq!(found.id, "PIA09879");
        // Asked as footage, the picture is not it.
        assert_eq!(
            bank.look_up("PIA09879", FoundKind::Footage, None).unwrap(),
            None
        );
        wire.answer(
            "https://images-api.nasa.gov/search?nasa_id=nope-not-there",
            Canned::ok(fixtures::read("nasa-none.json")),
        );
        assert_eq!(
            bank.look_up("nope-not-there", FoundKind::Picture, None)
                .unwrap(),
            None
        );
    }
}
