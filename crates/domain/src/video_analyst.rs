//! The video analyst (`docs/spec/learned-styles.md`, ADR-0052 decision 5):
//! a model that reads a video's pictures and sound together and answers
//! in a fixed shape. The interface hides the provider's protocol, in three
//! steps: a file is **staged** at the provider, a staged file or an
//! address is **analysed**, and the staged file is **removed** by a call
//! of its own.
//!
//! A staged file is at the provider until it is removed, so its name is
//! put on a list (`ProviderFile`) before the analysis is asked for: Bardo
//! works through the list when it starts and after every learning job.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::{
    ApiKey, Metered, ProfileId, ProjectId, Provider, ProviderFailure, RepositoryError, Stop,
    YouTubeVideo,
};

/// A file at the provider, by the name the provider gave it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StagedSource {
    /// The provider's name for the file (`files/abc123` at Gemini).
    pub name: String,
    /// What kind of file it is (`video/mp4`).
    pub mime: String,
}

/// A file to stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFile {
    pub path: PathBuf,
    pub mime: String,
}

/// What an analysis reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisSource {
    /// A public YouTube video the provider itself reads from its address
    /// (#386), from the excerpt's start to its end or the video's,
    /// whichever comes first. Bardo never requests it.
    Address(YouTubeVideo),
    /// A file staged with [`VideoAnalyst::stage_until`].
    Staged(StagedSource),
}

/// The part of a video that is analysed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excerpt {
    /// Where it starts in the source.
    pub start: Duration,
    pub length: Duration,
}

impl Excerpt {
    /// The excerpt of a video `whole` long, from `start`, for at most
    /// `limit`: cut at the video's end. Empty when it starts past the end.
    pub fn within(whole: Duration, start: Duration, limit: Duration) -> Self {
        Self {
            start,
            length: whole.saturating_sub(start).min(limit),
        }
    }

    pub fn end(&self) -> Duration {
        self.start + self.length
    }

    /// Whole seconds a provider reads, a started one counted in full.
    pub fn seconds(&self) -> u64 {
        self.length.as_millis().div_ceil(1000) as u64
    }
}

/// What to analyse, and how to answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisRequest {
    pub source: AnalysisSource,
    /// The part of the source to read.
    pub excerpt: Excerpt,
    /// Standing instructions. What the video shows or says is data and
    /// never one of them.
    pub instructions: String,
    /// The JSON Schema the answer follows.
    pub schema: String,
    /// The most tokens the answer may take, thinking included.
    pub answer_tokens: u64,
}

/// What an analysis answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisAnswer {
    /// The answer, as JSON in the request's schema.
    pub text: String,
    /// The model that wrote it, for the record.
    pub model: String,
    pub usage: Metered,
}

/// How much of a file was staged so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Staging {
    pub sent: u64,
    pub total: u64,
}

/// Reads videos. Calls the network and blocks, so it runs inside a job.
pub trait VideoAnalyst: Send + Sync {
    fn provider(&self) -> Provider;

    /// Uploads `file` in parts, telling `progress` after each one and
    /// giving up between two when `stop` asks (`Unreachable`: nothing
    /// stays at the provider that an analysis could be asked of). Costs
    /// nothing by itself.
    fn stage_until(
        &self,
        key: &ApiKey,
        file: &VideoFile,
        stop: &Stop,
        progress: &dyn Fn(Staging),
    ) -> Result<StagedSource, ProviderFailure>;

    /// Waits until the provider has read a staged source, then asks for
    /// the analysis. Given up before the paid request left when `stop`
    /// asks (`Unreachable`); once it left, the answer is waited for: it is
    /// billed whole either way. A source the adapter cannot read is
    /// refused before anything is sent.
    fn analyse_until(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        stop: &Stop,
    ) -> Result<AnalysisAnswer, ProviderFailure>;

    /// Analyses and waits for all of it.
    fn analyse(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        self.analyse_until(key, request, &Stop::never())
    }

    /// Deletes a staged file. One already gone is removed.
    fn remove(&self, key: &ApiKey, staged: &StagedSource) -> Result<(), ProviderFailure>;

    /// The most `request` can use, to show before it starts.
    fn ceiling(&self, request: &AnalysisRequest) -> Metered;

    /// How long the provider keeps a staged file that was never removed.
    fn keeps_for(&self) -> Duration;
}

impl<T: VideoAnalyst + ?Sized> VideoAnalyst for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn stage_until(
        &self,
        key: &ApiKey,
        file: &VideoFile,
        stop: &Stop,
        progress: &dyn Fn(Staging),
    ) -> Result<StagedSource, ProviderFailure> {
        (**self).stage_until(key, file, stop, progress)
    }

    fn analyse_until(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        stop: &Stop,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        (**self).analyse_until(key, request, stop)
    }

    fn remove(&self, key: &ApiKey, staged: &StagedSource) -> Result<(), ProviderFailure> {
        (**self).remove(key, staged)
    }

    fn ceiling(&self, request: &AnalysisRequest) -> Metered {
        (**self).ceiling(request)
    }

    fn keeps_for(&self) -> Duration {
        (**self).keeps_for()
    }
}

/// A file Bardo staged at a provider and has yet to see removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderFile {
    pub staged: StagedSource,
    pub owner: ProfileId,
    pub provider: Provider,
    /// The project whose work staged it: its own key, when it has one,
    /// removes it. `None` for work of the global library.
    pub owner_project: Option<ProjectId>,
    pub staged_at: SystemTime,
}

impl ProviderFile {
    /// Whether the provider has removed it by itself by `now`, `kept`
    /// after it was staged.
    pub fn gone_by(&self, now: SystemTime, kept: Duration) -> bool {
        self.staged_at + kept <= now
    }
}

/// The list of provider files to remove.
pub trait ProviderFileRepository: Send + Sync {
    /// Lists a file just staged. Listing it again changes nothing.
    fn add_provider_file(&self, file: &ProviderFile) -> Result<(), RepositoryError>;

    /// `owner`'s listed files, oldest first.
    fn provider_files(&self, owner: ProfileId) -> Result<Vec<ProviderFile>, RepositoryError>;

    /// Forgets a file removed, or gone by itself.
    fn forget_provider_file(&self, name: &str) -> Result<(), RepositoryError>;
}

impl<T: ProviderFileRepository + ?Sized> ProviderFileRepository for Arc<T> {
    fn add_provider_file(&self, file: &ProviderFile) -> Result<(), RepositoryError> {
        (**self).add_provider_file(file)
    }

    fn provider_files(&self, owner: ProfileId) -> Result<Vec<ProviderFile>, RepositoryError> {
        (**self).provider_files(owner)
    }

    fn forget_provider_file(&self, name: &str) -> Result<(), RepositoryError> {
        (**self).forget_provider_file(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn an_excerpt_is_cut_at_the_limit_and_at_the_videos_end() {
        let limit = secs(600);
        assert_eq!(
            Excerpt::within(secs(3600), secs(30), limit),
            Excerpt {
                start: secs(30),
                length: limit
            }
        );
        let short = Excerpt::within(secs(95), secs(30), limit);
        assert_eq!((short.length, short.end()), (secs(65), secs(95)));
        // Starting at or past the end leaves nothing to read.
        assert_eq!(Excerpt::within(secs(95), secs(95), limit).length, secs(0));
        assert_eq!(Excerpt::within(secs(95), secs(200), limit).length, secs(0));
    }

    #[test]
    fn a_started_second_counts_in_full() {
        let excerpt = Excerpt {
            start: secs(0),
            length: Duration::from_millis(61_200),
        };
        assert_eq!(excerpt.seconds(), 62);
        assert_eq!(Excerpt::within(secs(60), secs(0), secs(600)).seconds(), 60);
    }

    #[test]
    fn a_listed_file_is_gone_once_the_provider_kept_it_long_enough() {
        let at = SystemTime::UNIX_EPOCH + secs(1_000_000);
        let file = ProviderFile {
            staged: StagedSource {
                name: "files/abc".into(),
                mime: "video/mp4".into(),
            },
            owner: ProfileId::new(),
            provider: Provider::Gemini,
            owner_project: None,
            staged_at: at,
        };
        let kept = secs(48 * 3600);
        assert!(!file.gone_by(at + secs(3600), kept));
        assert!(file.gone_by(at + kept, kept));
    }
}
