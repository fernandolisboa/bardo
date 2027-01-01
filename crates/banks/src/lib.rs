//! Media bank adapters (#440, docs/spec/dossier.md *Media banks*,
//! ADR-0056 points 1, 3 and 4): Wikimedia Commons, Openverse, the NASA
//! Image and Video Library, Pexels and Pixabay, each behind the domain's
//! [`MediaBank`] port and each kept to its own documentation and terms (its
//! limits, its caching rule, a User-Agent that names Bardo, a download only
//! after the user approved the result). Every request goes through the one
//! [`Fetcher`]; no other crate knows a bank's protocol.
//!
//! Beside them, [`OEmbed`] asks a pasted link's network who made the video
//! (#705), over the same wire and with rules of its own.

mod commons;
mod described;
mod elevation;
mod fetcher;
mod nasa;
mod oembed;
mod openverse;
mod pace;
mod pexels;
mod pixabay;
mod read;

use std::path::PathBuf;
use std::sync::Arc;

pub use bardo_domain::MediaBank;
use bardo_domain::{
    BankCode, BankError, BankResult, CandidateFiles, FoundKind, PREVIEW_SIDE, THUMBNAIL_SIDE,
};
pub use commons::Commons;
pub use described::Described;
pub use elevation::{ElevationTile, ElevationTiles, TerrainTiles};
pub use fetcher::{
    Fetcher, KeyHeader, Wire, WireAnswer, WireError, is_public, redacted, reencode, user_agent,
};
pub use nasa::Nasa;
pub use oembed::OEmbed;
pub use openverse::Openverse;
pub use pexels::Pexels;
pub use pixabay::Pixabay;

/// Every built-in bank over `fetcher`. `cache` is where Pixabay keeps its
/// search answers for 24 hours, as its terms ask.
pub fn built_in(fetcher: &Fetcher, cache: Option<PathBuf>) -> Vec<Arc<dyn MediaBank>> {
    vec![
        Arc::new(Commons::new(fetcher.clone())),
        Arc::new(Openverse::new(fetcher.clone())),
        Arc::new(Nasa::new(fetcher.clone())),
        Arc::new(Pexels::new(fetcher.clone())),
        Arc::new(Pixabay::new(fetcher.clone(), cache)),
    ]
}

/// A candidate's thumbnail through the fetcher, encoded again.
pub(crate) fn thumbnail(
    fetcher: &Fetcher,
    bank: BankCode,
    files: &CandidateFiles,
) -> Result<Vec<u8>, BankError> {
    fetcher.picture(
        bank,
        &files.thumbnail,
        bardo_domain::fetch_limits::THUMBNAIL,
        THUMBNAIL_SIDE,
    )
}

/// A candidate's preview through the fetcher, encoded again: its preview
/// picture, or for a picture without one its file when small enough, or
/// its thumbnail.
pub(crate) fn preview(
    fetcher: &Fetcher,
    bank: BankCode,
    files: &CandidateFiles,
) -> Result<Vec<u8>, BankError> {
    let address = files
        .preview
        .as_deref()
        .or((files.kind == FoundKind::Picture).then_some(files.file.as_str()))
        .unwrap_or(&files.thumbnail);
    match fetcher.picture(
        bank,
        address,
        bardo_domain::fetch_limits::PREVIEW,
        PREVIEW_SIDE,
    ) {
        Err(BankError::Refused(bardo_domain::FetchRefusal::TooLarge)) => fetcher.picture(
            bank,
            &files.thumbnail,
            bardo_domain::fetch_limits::THUMBNAIL,
            PREVIEW_SIDE,
        ),
        other => other,
    }
}

/// A result id a look-up refuses to send: one not in the form its bank
/// gives (a package may carry any text).
pub(crate) fn odd_id() -> BankError {
    BankError::Answer("result id".into())
}

/// Whether `id` is made of ASCII digits only.
pub(crate) fn digits(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// What a look-up answers: the result, or `None` when the bank says it is
/// gone (a 404 or 410, or an answer naming nothing).
pub(crate) fn looked_up(
    answer: Result<Vec<BankResult>, BankError>,
) -> Result<Option<BankResult>, BankError> {
    match answer {
        Ok(results) => Ok(results.into_iter().next()),
        Err(BankError::Gone) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod fixtures {
    /// A recorded answer from `fixtures/`.
    pub(crate) fn read(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"))
    }
}
