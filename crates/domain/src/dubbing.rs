//! Dubbing (#718): speech said again in another language, each person in a
//! voice like their own, as long as it was. The provider takes minutes, so
//! a dub is ordered, looked at until it is there, and then fetched.

use std::sync::Arc;
use std::time::Duration;

use crate::{ApiKey, ContentLanguage, DubbedLine, ProviderFailure};

/// Speech to dub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DubRequest<'a> {
    /// The audio file's bytes.
    pub audio: &'a [u8],
    /// The file's name, which tells the provider its format.
    pub file_name: &'a str,
    pub language: ContentLanguage,
    /// What the order is found again by when its answer is lost.
    pub reference: &'a str,
}

/// A dub the provider took on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DubHandle {
    pub project: String,
    /// The dub into the one language asked for, once the provider has one.
    pub language: Option<String>,
}

/// How a dub is getting on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DubStanding {
    Working,
    Done,
    /// The provider could not take the speech, and gave the money back:
    /// asked again, it is another order.
    Refused(String),
    /// The speech was taken and paid for, and the dub came to nothing: it
    /// can be made again for nothing where `again` is set.
    Failed {
        detail: String,
        again: bool,
    },
}

/// A dub as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeDub {
    /// The audio file's bytes.
    pub audio: Vec<u8>,
    /// What it says and when.
    pub lines: Vec<DubbedLine>,
    /// The model that made it, as the provider names it.
    pub model: String,
}

/// Dubs speech. Calls the network and blocks, so it runs inside a job.
pub trait Dubber: Send + Sync {
    /// Orders a dub: what is paid for, once.
    fn order(&self, key: &ApiKey, request: &DubRequest<'_>) -> Result<DubHandle, ProviderFailure>;

    /// The order made under `reference`, for one whose answer was lost;
    /// `None` when the provider has none.
    fn find(&self, key: &ApiKey, reference: &str) -> Result<Option<DubHandle>, ProviderFailure>;

    fn look(&self, key: &ApiKey, dub: &DubHandle) -> Result<DubStanding, ProviderFailure>;

    /// Has a dub that failed made again, for nothing.
    fn again(
        &self,
        key: &ApiKey,
        dub: &DubHandle,
        language: ContentLanguage,
    ) -> Result<DubHandle, ProviderFailure>;

    fn fetch(&self, key: &ApiKey, dub: &DubHandle) -> Result<MadeDub, ProviderFailure>;

    /// Removes the dub and what was sent for it from the provider.
    fn forget(&self, key: &ApiKey, dub: &DubHandle) -> Result<(), ProviderFailure>;

    /// How long to wait before looking again, having looked `looks` times.
    fn wait(&self, looks: u32) -> Duration;
}

impl<T: Dubber + ?Sized> Dubber for Arc<T> {
    fn order(&self, key: &ApiKey, request: &DubRequest<'_>) -> Result<DubHandle, ProviderFailure> {
        (**self).order(key, request)
    }

    fn find(&self, key: &ApiKey, reference: &str) -> Result<Option<DubHandle>, ProviderFailure> {
        (**self).find(key, reference)
    }

    fn look(&self, key: &ApiKey, dub: &DubHandle) -> Result<DubStanding, ProviderFailure> {
        (**self).look(key, dub)
    }

    fn again(
        &self,
        key: &ApiKey,
        dub: &DubHandle,
        language: ContentLanguage,
    ) -> Result<DubHandle, ProviderFailure> {
        (**self).again(key, dub, language)
    }

    fn fetch(&self, key: &ApiKey, dub: &DubHandle) -> Result<MadeDub, ProviderFailure> {
        (**self).fetch(key, dub)
    }

    fn forget(&self, key: &ApiKey, dub: &DubHandle) -> Result<(), ProviderFailure> {
        (**self).forget(key, dub)
    }

    fn wait(&self, looks: u32) -> Duration {
        (**self).wait(looks)
    }
}
