//! A media bank for tests: answers searches from a table, counts what it
//! was asked, and gives files it was handed.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bardo_domain::{
    BankCode, BankError, BankKey, BankResult, CandidateFiles, Downloaded, FileFormat, FoundKind,
    LicenceReading, MediaBank, SearchQuery, Stop, read_licence,
};
use bardo_media::ffmpeg::{MediaInfo, VideoStream};
use sha2::{Digest, Sha256};

use crate::scenes::tests::Harness;

/// A bank whose answers the test sets.
pub(crate) struct FakeBank {
    pub(crate) code: BankCode,
    /// Each term's results; a term not listed finds nothing.
    pub(crate) results: Mutex<HashMap<String, Vec<BankResult>>>,
    /// When set, every search fails with it.
    pub(crate) failing: Mutex<Option<BankError>>,
    /// Every search: its term and the key it came with.
    pub(crate) searched: Mutex<Vec<(String, Option<String>)>>,
    /// Ids asked for by a page re-check.
    pub(crate) looked_up: Mutex<Vec<String>>,
    /// When set, every thumbnail fails with it.
    pub(crate) thumbnail_failing: Mutex<Option<BankError>>,
    pub(crate) thumbnails: AtomicUsize,
    /// What a download writes, by the file's address.
    pub(crate) files: Mutex<HashMap<String, Vec<u8>>>,
    /// When set, every download fails with it.
    pub(crate) download_failing: Mutex<Option<BankError>>,
    pub(crate) downloads: AtomicUsize,
}

impl FakeBank {
    pub(crate) fn new(code: BankCode) -> Self {
        Self {
            code,
            results: Mutex::default(),
            failing: Mutex::default(),
            searched: Mutex::default(),
            looked_up: Mutex::default(),
            thumbnail_failing: Mutex::default(),
            thumbnails: AtomicUsize::new(0),
            files: Mutex::default(),
            download_failing: Mutex::default(),
            downloads: AtomicUsize::new(0),
        }
    }

    /// `term` finds `results`.
    pub(crate) fn answer(&self, term: &str, results: Vec<BankResult>) {
        self.results.lock().unwrap().insert(term.into(), results);
    }

    /// Downloading `result`'s file writes `bytes`.
    pub(crate) fn give(&self, result: &BankResult, bytes: &[u8]) {
        self.files
            .lock()
            .unwrap()
            .insert(result.file.clone(), bytes.to_vec());
    }

    pub(crate) fn searches(&self) -> Vec<String> {
        self.searched
            .lock()
            .unwrap()
            .iter()
            .map(|(term, _)| term.clone())
            .collect()
    }
}

/// A result of `bank` numbered `n` under `licence`, on the bank's own
/// hosts.
pub(crate) fn result(bank: BankCode, n: u32, licence: &str) -> BankResult {
    let host = bank.hosts().last().copied().unwrap_or("example.org");
    let page_host = bank.hosts().first().copied().unwrap_or("example.org");
    BankResult {
        bank,
        id: format!("{n}"),
        kind: FoundKind::Picture,
        page: format!("https://{page_host}/page/{n}"),
        file: format!("https://{host}/file/{n}.jpg"),
        thumbnail: format!("https://{host}/thumb/{n}.jpg"),
        preview: Some(format!("https://{host}/preview/{n}.jpg")),
        title: format!("<b>Moon</b> {n}"),
        author: "@someone #space".into(),
        author_page: None,
        width: Some(800),
        height: Some(600),
        seconds: None,
        stated: vec![read_licence(licence)],
        raw_licence: licence.into(),
        origins: Vec::new(),
        restrictions: Vec::new(),
    }
}

/// A JPEG's first bytes, which is all the fetcher's sniffing reads.
pub(crate) const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0];

impl MediaBank for FakeBank {
    fn code(&self) -> BankCode {
        self.code
    }

    fn search(
        &self,
        query: &SearchQuery,
        key: Option<&BankKey>,
    ) -> Result<Vec<BankResult>, BankError> {
        self.searched
            .lock()
            .unwrap()
            .push((query.term.clone(), key.map(|key| key.expose().to_owned())));
        if let Some(error) = self.failing.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self
            .results
            .lock()
            .unwrap()
            .get(&query.term)
            .cloned()
            .unwrap_or_default())
    }

    fn look_up(
        &self,
        id: &str,
        kind: bardo_domain::FoundKind,
        _key: Option<&BankKey>,
    ) -> Result<Option<BankResult>, BankError> {
        self.looked_up.lock().unwrap().push(id.to_owned());
        if let Some(error) = self.failing.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self
            .results
            .lock()
            .unwrap()
            .values()
            .flatten()
            .find(|result| result.id == id && result.kind == kind)
            .cloned())
    }

    fn thumbnail(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        if let Some(error) = self.thumbnail_failing.lock().unwrap().clone() {
            return Err(error);
        }
        self.thumbnails.fetch_add(1, Ordering::SeqCst);
        Ok(format!("thumbnail of {}", files.file).into_bytes())
    }

    fn preview(&self, files: &CandidateFiles) -> Result<Vec<u8>, BankError> {
        Ok(format!("preview of {}", files.file).into_bytes())
    }

    fn download(
        &self,
        files: &CandidateFiles,
        _key: Option<&BankKey>,
        to: &mut dyn std::io::Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.download_failing.lock().unwrap().clone() {
            return Err(error);
        }
        if stop.asked() {
            return Err(BankError::Stopped);
        }
        let bytes = self
            .files
            .lock()
            .unwrap()
            .get(&files.file)
            .cloned()
            .ok_or(BankError::Gone)?;
        let format = FileFormat::sniff(&bytes)
            .ok_or(BankError::Refused(bardo_domain::FetchRefusal::Format))?;
        to.write_all(&bytes)
            .map_err(|error| BankError::Write(error.to_string()))?;
        progress(bytes.len() as u64);
        Ok(Downloaded {
            size: bytes.len() as u64,
            checksum: hex(&Sha256::digest(&bytes)),
            format,
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A reading Bardo refuses, for results that are left out.
pub(crate) fn refused() -> LicenceReading {
    read_licence("cc-by-nc-4.0")
}

/// What a picture of this size probes as.
pub(crate) fn picture(width: u32, height: u32) -> MediaInfo {
    MediaInfo {
        duration: Duration::ZERO,
        video: Some(VideoStream {
            codec: "mjpeg".into(),
            width,
            height,
            frame_rate: (25, 1),
        }),
        audio: None,
    }
}

/// The bytes a download of result `n` writes, probed as `info`.
pub(crate) fn file_of(
    h: &Harness,
    bank: &FakeBank,
    result: &BankResult,
    info: MediaInfo,
) -> Vec<u8> {
    let mut bytes = JPEG.to_vec();
    bytes.extend_from_slice(result.file.as_bytes());
    h.media
        .probes
        .lock()
        .unwrap()
        .insert(String::from_utf8_lossy(&bytes).into_owned(), info);
    bank.give(result, &bytes);
    bytes
}
