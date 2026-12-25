//! The footage map (#477): long footage a video holds, read as text. The
//! reading is the one of `crate::readings`, by the file's fingerprint; here
//! is which file a footage asset has now, and what its map shows.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bardo_domain::{
    ChannelId, FootageFile, FootageMoment, FootageRepository, JobId, MediaAsset, MediaAssetId,
    MediaAssetRepository, ProjectFiles, RepositoryError, SourceRange, VideoProjectId,
    footage_moments,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::MediaError;

use crate::control_videos::ControlPlayer;
use crate::costs::BudgetConsent;
use crate::readings::{ReadFile, ReadingError, ReadingPayload, ReadingStatus, SourceTranscript};
use crate::source_videos::SourceVideoError;
use crate::{Bardo, Text};

/// Why footage could not be looked at.
#[derive(Debug, thiserror::Error)]
pub enum FootageError {
    #[error("the footage's file is not where it was, or cannot be opened")]
    FileMissing,
    #[error("the video tools were not found")]
    NoFfmpeg,
    /// What ffmpeg said of it.
    #[error("the footage's file is not a video that can be read")]
    Unreadable,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl FootageError {
    /// What the screen says.
    pub fn message(&self) -> Text {
        match self {
            Self::FileMissing => Text::FootageFileMissing,
            Self::NoFfmpeg => Text::EditorFfmpegMissing,
            Self::Unreadable => Text::FootageUnreadable,
            Self::Repository(_) => Text::ReadingNotSaved,
        }
    }
}

/// Looks at which file footage has: a map goes by it, so a file replaced by
/// another is mapped again. It holds no UI state, and reads from the disk:
/// call it off the UI thread.
#[derive(Clone)]
pub struct FootageLook {
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) footage: Arc<dyn FootageRepository>,
}

impl FootageLook {
    /// Keeps which file `asset` has now, if it has a map.
    pub fn run(&self, asset: &MediaAsset) -> Result<(), FootageError> {
        if !asset.is_mapped() {
            return Ok(());
        }
        let path = self.files.path(asset.project, &asset.file);
        let fingerprint = bardo_media::fingerprint(&path)
            .map_err(|_| FootageError::FileMissing)?
            .code;
        let known = self.footage.footage_file(asset.id)?;
        if known.is_some_and(|known| known.fingerprint == fingerprint) {
            return Ok(());
        }
        let info = self.media.probe(&path).map_err(|error| match error {
            MediaError::NotFound { .. } => FootageError::NoFfmpeg,
            MediaError::Io(_) | MediaError::Spawn { .. } => FootageError::FileMissing,
            _ => FootageError::Unreadable,
        })?;
        // Removed meanwhile, it is not kept, and nobody asks for it again.
        self.footage.save_footage_file(&FootageFile {
            asset: asset.id,
            owner: asset.owner,
            fingerprint,
            silent: info.audio.is_none(),
        })?;
        Ok(())
    }

    /// The same for an asset just brought in: its map looks again when it
    /// is opened, so a failure stops nothing.
    pub(crate) fn note(&self, asset: &MediaAsset) {
        if let Err(error) = self.run(asset) {
            tracing::warn!(%error, "could not look at footage just imported");
        }
    }
}

/// What reading footage is to find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootageReading {
    /// What is said, which is paid for, and the changes of shot.
    SpeechAndShots,
    /// The changes of shot alone: nothing is sent.
    Shots,
}

/// What the map of a footage file shows.
#[derive(Debug, Clone, PartialEq)]
pub struct FootageMap {
    pub transcript: SourceTranscript,
    /// From the file's start to its end, with no gap.
    pub moments: Vec<FootageMoment>,
}

impl Bardo {
    /// Footage `asset` of `project`, with its file as last looked at.
    pub(crate) fn footage_read(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<Option<(MediaAsset, ReadFile)>, ReadingError> {
        let asset = self.mapped_footage(project, asset)?;
        let Some(file) = self.footage.footage_file(asset.id)? else {
            return Ok(None);
        };
        let read = ReadFile {
            fingerprint: file.fingerprint,
            range: SourceRange {
                start: std::time::Duration::ZERO,
                end: asset.duration,
            },
            silent: file.silent,
            payer: self.payer_of(project)?,
        };
        Ok(Some((asset, read)))
    }

    fn mapped_footage(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<MediaAsset, ReadingError> {
        self.media_assets
            .media_assets(project)?
            .into_iter()
            .find(|found| found.id == asset && found.owner == self.profile.id && found.is_mapped())
            .ok_or(ReadingError::Source(SourceVideoError::NotFound))
    }

    fn channel_of(&self, project: VideoProjectId) -> Result<Option<ChannelId>, RepositoryError> {
        Ok(self
            .themes
            .project(project)?
            .and_then(|project| project.channel))
    }

    /// Where an asset's file is.
    pub fn media_path(&self, asset: &MediaAsset) -> PathBuf {
        self.files.path(asset.project, &asset.file)
    }

    /// What looks at which file footage has, to run off the UI thread.
    pub fn footage_look(&self) -> FootageLook {
        FootageLook {
            media: Arc::clone(&self.media),
            files: Arc::clone(&self.files),
            footage: Arc::clone(&self.footage),
        }
    }

    /// Looks, once, at the footage brought in before it had a map, or by a
    /// package: what is read of its file stays while the video has it. Off
    /// the UI thread, one file at a time.
    pub fn look_at_footage(&self) -> impl FnOnce() + Send + 'static {
        let look = self.footage_look();
        let owner = self.profile.id;
        move || {
            let waiting = match look.footage.unseen_footage(owner) {
                Ok(waiting) => waiting,
                Err(error) => {
                    tracing::warn!(%error, "the footage to look at could not be listed");
                    return;
                }
            };
            for asset in waiting {
                // Its folder may be away: it is looked at again next time.
                if let Err(error) = look.run(&asset) {
                    tracing::debug!(%error, "could not look at footage");
                }
            }
        }
    }

    /// How the reading of footage `asset` stands, with what the rest would
    /// cost; `None` until its file is looked at ([`Self::footage_look`]).
    pub fn footage_status(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<Option<ReadingStatus>, ReadingError> {
        self.footage_read(project, asset)?
            .map(|(_, file)| Ok(self.file_reading_status(&file)?))
            .transpose()
    }

    /// Starts reading what is missing of footage `asset`. Past the
    /// provider's budget it needs `consent`; only shots cost nothing, and
    /// send nothing.
    pub fn read_footage(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
        what: FootageReading,
        consent: BudgetConsent,
    ) -> Result<JobId, ReadingError> {
        let (asset, file) = self
            .footage_read(project, asset)?
            .ok_or(ReadingError::FileMissing)?;
        let on_disk = self.files.exists(project, &asset.file);
        let channel = self.channel_of(project)?;
        let shots_only = what == FootageReading::Shots;
        self.start_reading(&file, on_disk, shots_only, consent, |provider| {
            ReadingPayload::of_footage(&asset, &file, channel, provider, shots_only)
        })
    }

    /// Stops the readings of footage that is being removed.
    pub(crate) fn stop_footage_reading(&self, asset: &MediaAsset) -> Result<(), RepositoryError> {
        if let Some(file) = self.footage.footage_file(asset.id)? {
            self.stop_readings(&file.fingerprint, |payload| payload.is_of_footage(asset));
        }
        Ok(())
    }

    /// The map of footage `asset`, as far as it is read: one moment while
    /// nothing is.
    pub fn footage_map(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<FootageMap, ReadingError> {
        let Some((_, file)) = self.footage_read(project, asset)? else {
            return Ok(FootageMap {
                transcript: SourceTranscript::default(),
                moments: Vec::new(),
            });
        };
        let transcript = self
            .readings
            .reading(self.profile.id, &file.fingerprint)?
            .map(|reading| SourceTranscript::of(&reading, file.range))
            .unwrap_or_default();
        Ok(FootageMap {
            moments: footage_moments(&transcript.text, file.range),
            transcript,
        })
    }

    /// A player of footage `asset`, waiting at its start.
    pub fn footage_player(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<ControlPlayer, ReadingError> {
        let asset = self.mapped_footage(project, asset)?;
        let path = self.files.path(project, &asset.file);
        if !Path::is_file(&path) {
            return Err(ReadingError::FileMissing);
        }
        let size = asset
            .picture
            .map_or((16, 9), |picture| (picture.width, picture.height));
        Ok(ControlPlayer::waiting(
            Arc::clone(&self.media),
            Arc::clone(&self.audio),
            path,
            asset.duration,
            size,
            std::time::Duration::ZERO,
        ))
    }
}

#[cfg(test)]
mod tests;
