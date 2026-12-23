//! Files Bardo downloads from its own releases and checks before it uses
//! them: an update's installer (#144) and the cutout model (#300). A file
//! takes its name in its store only once it is whole and its SHA-256 is
//! the one expected; anything else leaves nothing behind.

use std::io::{Read, Write};

use bardo_domain::{
    DownloadError, InstallerStore, JobFailure, JobFailureKind, Progress, ReleaseFeed,
};
use sha2::{Digest as _, Sha256};

use crate::jobs::JobContext;

/// A file to download.
pub(crate) struct Wanted<'a> {
    /// The name it is kept under.
    pub(crate) name: &'a str,
    pub(crate) url: &'a str,
    pub(crate) size: u64,
    pub(crate) sha256: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fetched {
    /// The file is in the store, whole and checked.
    Kept,
    /// The job was told to stop: nothing was kept.
    Stopped,
}

/// Downloads `wanted` into `store` for the job of `cx`, showing the
/// progress `progress` makes of the bytes that arrived.
pub(crate) fn fetch(
    feed: &dyn ReleaseFeed,
    store: &dyn InstallerStore,
    wanted: &Wanted<'_>,
    cx: &JobContext,
    progress: &dyn Fn(u64) -> Progress,
) -> Result<Fetched, JobFailure> {
    let attempt = cx.id().to_string();
    let files = |error: std::io::Error| JobFailure::new(JobFailureKind::Files, error.to_string());
    let downloaded = {
        let mut file = store.begin(wanted.name, &attempt).map_err(files)?;
        let mut hashing = Hashing {
            inner: &mut *file,
            hasher: Sha256::new(),
        };
        let written = feed.download(wanted.url, &mut hashing, wanted.size, &mut |done| {
            cx.report_progress(progress(done));
            !cx.should_stop()
        });
        written.map(|written| (written, hex(&hashing.hasher.finalize())))
    };
    // Only this attempt's file: one cut short that ends late never
    // touches what a newer download writes.
    let discard = || {
        if let Err(error) = store.abandon(wanted.name, &attempt) {
            tracing::warn!("could not delete a partial download: {error}");
        }
    };
    let (written, digest) = match downloaded {
        Ok(done) => done,
        Err(DownloadError::Stopped) => {
            discard();
            return Ok(Fetched::Stopped);
        }
        Err(error) => {
            discard();
            return Err(download_failure(error));
        }
    };
    if written != wanted.size {
        discard();
        return Err(JobFailure::new(
            JobFailureKind::ProviderUnavailable,
            format!("{written} of {} bytes arrived", wanted.size),
        ));
    }
    if digest != wanted.sha256 {
        discard();
        return Err(JobFailure::new(
            JobFailureKind::Checksum,
            format!("expected SHA-256 {}, the file has {digest}", wanted.sha256),
        ));
    }
    if let Err(error) = store.finish(wanted.name, &attempt) {
        discard();
        return Err(files(error));
    }
    Ok(Fetched::Kept)
}

pub(crate) fn sha256_of(reader: &mut dyn Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Hashes what it writes.
struct Hashing<'a> {
    inner: &'a mut dyn Write,
    hasher: Sha256,
}

impl Write for Hashing<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) fn download_failure(error: DownloadError) -> JobFailure {
    match error {
        DownloadError::Unreachable(detail) => {
            JobFailure::new(JobFailureKind::ProviderUnavailable, detail)
        }
        DownloadError::Write(detail) => JobFailure::new(JobFailureKind::Files, detail),
        error => JobFailure::new(JobFailureKind::UnexpectedAnswer, error.to_string()),
    }
}
