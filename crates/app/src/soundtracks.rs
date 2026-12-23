//! Soundtracks (#714, `docs/spec/highlights.md`, *Sound*): the music that
//! goes under highlights, one for as many of them as the user likes. A file
//! of theirs, or an instrumental one composed from a line they write, paid
//! for once whatever the number of videos.
//!
//! A soundtrack is the profile's and is kept with the records. The making
//! of a video copies the one chosen into it (`crate::highlight_videos`),
//! under the voice and lowered while someone speaks as any music of a cut
//! is; from then on the video does not need it.
//!
//! Lyria may sing whatever it is asked: one that may have to be heard
//! before it goes under anything (ADR-0061).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ApiKey, AssetSource, ComposedFrom, CostPurpose, Job, JobFailure, JobFailureKind, JobId,
    JobKind, JobState, MAX_SOUNDTRACK_BYTES, MediaAsset, MediaAssetId, MediaAssetRepository,
    MediaKind, MusicGenerator, MusicRequest, MusicTrack, MusicTrackRepository, ProfileId,
    ProjectFiles, ProjectId, Provider, RepositoryError, SecretStore, Soundtrack, SoundtrackId,
    SoundtrackKept, SoundtrackRepository, SourceVideoId, VideoProjectId, frame_time, music_length,
    soundtrack_name,
};
use bardo_media::ffmpeg::MediaError;
use bardo_media::{MediaEngine, Playback, PlaybackError, mp3};
use serde::{Deserialize, Serialize};

use crate::costs::{BudgetConsent, CostBook, PaidCall, SpendEstimate};
use crate::highlights::HighlightError;
use crate::jobs::work::Work;
use crate::jobs::{JobContext, JobHandler};
use crate::music_tracks::{MusicOffer, MusicUnavailable, music_call, music_usage};
use crate::proxies::remove_media;
use crate::{Bardo, KeyState, Text};

/// The longest line a soundtrack is composed from, in characters.
pub const SOUNDTRACK_PROMPT_LIMIT: usize = 600;

#[derive(Debug, thiserror::Error)]
pub enum SoundtrackError {
    #[error("no such soundtrack")]
    NotFound,
    /// The file is gone or cannot be read.
    #[error("the file cannot be read")]
    Unreadable,
    #[error("not a sound file Bardo can play")]
    Unsupported,
    #[error("the file is larger than a soundtrack may be")]
    TooLarge,
    #[error("ffmpeg is not installed")]
    NoFfmpeg,
    /// Nothing says what to compose.
    #[error("nothing says what music to make")]
    NoPrompt,
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// The provider does not compose for Bardo, or not one this long.
    #[error("{0} does not compose this")]
    NotOffered(Provider),
    #[error("a soundtrack is being composed")]
    Busy,
    /// It would reach the provider's budget: the screen asks before starting
    /// it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    /// A video still to be made takes its copy of it.
    #[error("a video still to be made needs it")]
    Awaited,
    #[error(transparent)]
    Playback(#[from] PlaybackError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl SoundtrackError {
    /// What the screen says.
    pub fn message(&self) -> Text {
        match self {
            SoundtrackError::NotFound => Text::SoundtrackNotFound,
            SoundtrackError::Unreadable => Text::MediaImportUnreadable,
            SoundtrackError::Unsupported => Text::SoundtrackUnsupported,
            SoundtrackError::TooLarge => Text::SoundtrackTooLarge,
            SoundtrackError::NoFfmpeg => Text::EditorFfmpegMissing,
            SoundtrackError::NoPrompt => Text::SoundtrackNoPrompt,
            SoundtrackError::MissingKey(Provider::Gemini) => Text::MusicTrackMissingGeminiKey,
            SoundtrackError::MissingKey(_) => Text::MusicTrackMissingKey,
            SoundtrackError::NotOffered(_) => Text::MusicTrackNotOffered,
            SoundtrackError::Busy => Text::SoundtrackBusy,
            SoundtrackError::OverBudget(_) => Text::BudgetReachedTitle,
            SoundtrackError::Awaited => Text::SoundtrackAwaited,
            SoundtrackError::Playback(_) => Text::MusicTrackCannotPlay,
            SoundtrackError::Repository(_) => Text::SoundtrackNotSaved,
        }
    }
}

impl From<SoundtrackKept> for SoundtrackError {
    fn from(kept: SoundtrackKept) -> Self {
        match kept {
            SoundtrackKept::Awaited => SoundtrackError::Awaited,
            SoundtrackKept::Repository(error) => SoundtrackError::Repository(error),
        }
    }
}

/// Takes a file of the user's as a soundtrack. It holds no UI state: the
/// screen runs it off the UI thread for the file chosen.
#[derive(Clone)]
pub struct SoundtrackImport {
    owner: ProfileId,
    media: Arc<dyn MediaEngine>,
    soundtracks: Arc<dyn SoundtrackRepository>,
}

impl SoundtrackImport {
    pub fn run(&self, path: &Path) -> Result<Soundtrack, SoundtrackError> {
        let size = std::fs::metadata(path)
            .map_err(|_| SoundtrackError::Unreadable)?
            .len();
        if size > MAX_SOUNDTRACK_BYTES {
            return Err(SoundtrackError::TooLarge);
        }
        let info = self.media.probe(path).map_err(|error| match error {
            MediaError::NotFound { .. } => SoundtrackError::NoFfmpeg,
            MediaError::Io(_) | MediaError::Spawn { .. } => SoundtrackError::Unreadable,
            _ => SoundtrackError::Unsupported,
        })?;
        if info.audio.is_none() || info.video.is_some() || info.duration < frame_time(1) {
            return Err(SoundtrackError::Unsupported);
        }
        let audio = std::fs::read(path).map_err(|_| SoundtrackError::Unreadable)?;
        let called = |part: Option<&std::ffi::OsStr>| {
            part.map(|part| part.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let soundtrack = Soundtrack {
            id: SoundtrackId::new(),
            owner: self.owner,
            name: soundtrack_name(&called(path.file_stem())).ok_or(SoundtrackError::Unsupported)?,
            extension: called(path.extension()).to_lowercase(),
            duration: info.duration,
            composed: None,
            heard_at: None,
            added_at: crate::publications::whole_millis(SystemTime::now()),
        };
        self.soundtracks.add_soundtrack(&soundtrack, &audio)?;
        Ok(soundtrack)
    }
}

/// What a job composes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SoundtrackPayload {
    soundtrack: String,
    name: String,
    prompt: String,
    length_ms: u64,
    provider: String,
    /// The project whose key and budget pay for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_project: Option<String>,
}

impl SoundtrackPayload {
    fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::Soundtrack)
            .then(|| serde_json::from_str(job.payload()).ok())
            .flatten()
    }

    fn length(&self) -> Duration {
        Duration::from_millis(self.length_ms)
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// Composes soundtracks.
pub(crate) struct SoundtrackHandler {
    pub(crate) owner: ProfileId,
    pub(crate) soundtracks: Arc<dyn SoundtrackRepository>,
    pub(crate) music: Vec<Arc<dyn MusicGenerator>>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for SoundtrackHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: SoundtrackPayload = serde_json::from_str(payload).map_err(unexpected)?;
        let id: SoundtrackId = uuid::Uuid::parse_str(&payload.soundtrack)
            .map_err(unexpected)?
            .into();
        // Kept right before Bardo closed.
        if self
            .soundtracks
            .soundtrack(id)
            .map_err(unexpected)?
            .is_some()
            || cx.should_stop()
        {
            return Ok(());
        }
        let provider: Provider = payload.provider.parse().map_err(unexpected)?;
        let music = self
            .music
            .iter()
            .find(|music| music.provider() == provider)
            .ok_or_else(|| unexpected(format!("{} composes no music", provider.code())))?;
        let key = self.key(provider)?;
        let request = MusicRequest {
            prompt: payload.prompt.clone(),
            length: payload.length(),
        };
        let call = music_call(provider, request.length);
        let composed = {
            let _paying = self.costs.paying(cx.id(), &call, None, None)?;
            music.compose(&key, &request).map_err(|failure| {
                self.costs
                    .record_failed(&failure, &call, Some(cx.id()), None, None);
                JobFailure::new(
                    failure.kind.into(),
                    format!("{}: {}", provider.code(), failure.detail),
                )
            })?
        };
        // Kept in one step with its sound, before anything else can stop
        // it: a run after this one finds it.
        let kept = mp3::frames(&composed.audio)
            .map_err(|error| {
                JobFailure::new(
                    JobFailureKind::UnexpectedAnswer,
                    format!("{}: the audio is not usable ({error})", provider.code()),
                )
            })
            .and_then(|frames| {
                let soundtrack = Soundtrack {
                    id,
                    owner: self.owner,
                    name: payload.name.clone(),
                    extension: "mp3".into(),
                    duration: frames.duration(),
                    composed: Some(ComposedFrom {
                        provider,
                        model: composed.model.clone(),
                        prompt: payload.prompt.clone(),
                        length: request.length,
                        structure: composed.structure.clone(),
                    }),
                    heard_at: None,
                    added_at: crate::publications::whole_millis(SystemTime::now()),
                };
                self.soundtracks
                    .add_soundtrack(&soundtrack, &composed.audio)
                    .map_err(unexpected)
            });
        self.costs.record(
            PaidCall {
                provider,
                model: &composed.model,
                purpose: CostPurpose::Music,
                usage: music_usage(provider, request.length),
                job: Some(cx.id()),
                reported: None,
            },
            None,
            None,
        );
        kept
    }
}

impl SoundtrackHandler {
    fn key(&self, provider: Provider) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, provider)
            .map_err(|error| unexpected(format!("could not read the key: {error}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {} key is saved", provider.code()),
                )
            })
    }
}

/// Copies soundtracks into videos.
#[derive(Clone)]
pub(crate) struct SoundtrackCopier {
    pub(crate) soundtracks: Arc<dyn SoundtrackRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) assets: Arc<dyn MediaAssetRepository>,
    pub(crate) tracks: Arc<dyn MusicTrackRepository>,
}

impl SoundtrackCopier {
    /// The video's own copy of the soundtrack `id`, among its media; `None`
    /// when it is gone. One that was composed is a composed track of the
    /// video too, chosen and heard, and says so wherever those do.
    pub(crate) fn copy(
        &self,
        id: SoundtrackId,
        project: VideoProjectId,
    ) -> Result<Option<MediaAsset>, RepositoryError> {
        let Some(soundtrack) = self.soundtracks.soundtrack(id)? else {
            return Ok(None);
        };
        let Some(audio) = self.soundtracks.soundtrack_audio(id)? else {
            return Ok(None);
        };
        let now = SystemTime::now();
        let asset = MediaAssetId::new();
        let name = format!("{}.{}", soundtrack.name, soundtrack.extension);
        let asset = MediaAsset {
            id: asset,
            project,
            owner: soundtrack.owner,
            kind: MediaKind::Audio,
            source: if soundtrack.composed.is_some() {
                AssetSource::Generated
            } else {
                AssetSource::Imported
            },
            file: MediaAsset::file_name(asset, &name),
            name,
            duration: soundtrack.duration,
            picture: None,
            imported_at: now,
        };
        self.files
            .write(project, &asset.file, &audio)
            .map_err(|error| RepositoryError(Box::new(error)))?;
        let kept = match soundtrack.composed {
            Some(composed) => {
                let track = MusicTrack {
                    asset: asset.id,
                    project,
                    owner: soundtrack.owner,
                    provider: composed.provider,
                    model: composed.model,
                    prompt: composed.prompt,
                    length: composed.length,
                    job: None,
                    generated_at: soundtrack.added_at,
                    chosen_at: None,
                    structure: composed.structure,
                    heard_at: soundtrack.heard_at,
                };
                self.tracks
                    .add_music_track(&track, &asset)
                    .and_then(|()| self.tracks.choose_music_track(asset.id, now))
            }
            None => self.assets.save_media_asset(&asset),
        };
        if let Err(error) = kept {
            let _ = self.files.remove(project, &asset.file);
            return Err(error);
        }
        Ok(Some(asset))
    }
}

/// A file written to be played, removed once nothing plays it.
struct PlayedFile(PathBuf);

impl Drop for PlayedFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A soundtrack loaded for playback. It lives with the view that plays it.
pub struct SoundtrackPlayer {
    id: SoundtrackId,
    duration: Duration,
    playback: Box<dyn Playback>,
    // After the playback: it is let go of first.
    _file: PlayedFile,
}

impl SoundtrackPlayer {
    pub fn soundtrack(&self) -> SoundtrackId {
        self.id
    }

    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// Plays when paused, pauses when playing.
    pub fn toggle(&mut self) -> Result<(), SoundtrackError> {
        if self.playback.is_playing() {
            self.playback.pause();
            Ok(())
        } else {
            Ok(self.playback.play()?)
        }
    }

    /// Where playback is, never past the end.
    pub fn position(&self) -> Duration {
        self.playback.position().min(self.duration)
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }
}

impl Bardo {
    /// The profile's soundtracks, the newest first.
    pub fn soundtracks(&self) -> Result<Vec<Soundtrack>, RepositoryError> {
        self.soundtracks.soundtracks(self.profile.id)
    }

    fn own_soundtrack(&self, id: SoundtrackId) -> Result<Soundtrack, SoundtrackError> {
        self.soundtracks
            .soundtrack(id)?
            .filter(|soundtrack| soundtrack.owner == self.profile.id)
            .ok_or(SoundtrackError::NotFound)
    }

    pub fn soundtrack_import(&self) -> SoundtrackImport {
        SoundtrackImport {
            owner: self.profile.id,
            media: Arc::clone(&self.media),
            soundtracks: Arc::clone(&self.soundtracks),
        }
    }

    pub(crate) fn soundtrack_copier(&self) -> SoundtrackCopier {
        SoundtrackCopier {
            soundtracks: Arc::clone(&self.soundtracks),
            files: Arc::clone(&self.files),
            assets: Arc::clone(&self.media_assets),
            tracks: Arc::clone(&self.music_tracks),
        }
    }

    /// How long a soundtrack for every kept highlight of `source` is: as
    /// the longest of them, within what a provider composes. A shorter one
    /// stops it, and a longer one plays it again.
    pub fn batch_soundtrack_length(
        &self,
        source: SourceVideoId,
    ) -> Result<Duration, HighlightError> {
        let longest = self
            .to_make(source)?
            .iter()
            .map(|highlight| highlight.stretch.length())
            .max()
            .unwrap_or_default();
        Ok(music_length(longest))
    }

    /// The same for one highlight's video.
    pub fn highlight_soundtrack_length(
        &self,
        video: VideoProjectId,
    ) -> Result<Duration, RepositoryError> {
        Ok(music_length(
            self.highlight_videos
                .highlight_video(video)?
                .map(|video| video.stretch.length())
                .unwrap_or_default(),
        ))
    }

    /// Who composes a soundtrack of `length` for work of `project`, each
    /// with its price, the default first.
    pub fn soundtrack_offers(
        &self,
        project: Option<ProjectId>,
        length: Duration,
    ) -> Result<Vec<MusicOffer>, RepositoryError> {
        self.music
            .iter()
            .map(|music| {
                let (provider, longest) = (music.provider(), music.longest());
                let unavailable = if length > longest {
                    Some(MusicUnavailable::TooLong { longest })
                } else {
                    (self.key_state_for(project, provider) == KeyState::NotSet)
                        .then_some(MusicUnavailable::NeedsKey(provider))
                };
                Ok(MusicOffer {
                    provider,
                    estimate: Some(self.estimate_for(project, &[music_call(provider, length)])?),
                    unavailable,
                })
            })
            .collect()
    }

    /// The latest job composing a soundtrack.
    pub fn soundtrack_job(&self) -> Option<Job> {
        self.jobs()
            .into_iter()
            .rev()
            .find(|job| job.kind() == JobKind::Soundtrack)
    }

    /// Composes an instrumental soundtrack of `length` from `prompt`, paid
    /// by `project` when it has a key of its own. Past the provider's budget
    /// it needs `consent`.
    pub fn compose_soundtrack(
        &self,
        project: Option<ProjectId>,
        prompt: &str,
        provider: Provider,
        length: Duration,
        consent: BudgetConsent,
    ) -> Result<(JobId, SoundtrackId), SoundtrackError> {
        let prompt: String = prompt
            .trim()
            .chars()
            .take(SOUNDTRACK_PROMPT_LIMIT)
            .collect();
        let name = soundtrack_name(&prompt).ok_or(SoundtrackError::NoPrompt)?;
        if self.work_busy(&Work::Soundtrack) {
            return Err(SoundtrackError::Busy);
        }
        let offer = self
            .soundtrack_offers(project, length)?
            .into_iter()
            .find(|offer| offer.provider == provider)
            .ok_or(SoundtrackError::NotOffered(provider))?;
        match offer.unavailable {
            Some(MusicUnavailable::TooLong { .. }) => {
                return Err(SoundtrackError::NotOffered(provider));
            }
            Some(MusicUnavailable::NeedsKey(provider)) => {
                return Err(SoundtrackError::MissingKey(provider));
            }
            None => {}
        }
        if let Err(estimate) =
            self.check_budget_for(project, &[music_call(provider, length)], consent)?
        {
            return Err(SoundtrackError::OverBudget(estimate));
        }
        let id = SoundtrackId::new();
        let payload = SoundtrackPayload {
            soundtrack: id.to_string(),
            name,
            prompt,
            length_ms: length.as_millis() as u64,
            provider: provider.code().to_owned(),
            owner_project: project.map(|project| project.to_string()),
        };
        let payload = serde_json::to_string(&payload).expect("a soundtrack's payload is JSON");
        let job = self
            .jobs
            .enqueue(Job::new(self.profile.id, JobKind::Soundtrack, payload))?;
        Ok((job, id))
    }

    /// The paid call a failed or cancelled composing makes when it runs
    /// again.
    pub(crate) fn soundtrack_calls_left(
        &self,
        job: &Job,
    ) -> Option<Vec<crate::costs::PlannedCall>> {
        let payload = SoundtrackPayload::of(job)?;
        let provider = payload.provider.parse().ok()?;
        Some(vec![music_call(provider, payload.length())])
    }

    /// The soundtrack `job` composed, once it is there.
    pub fn soundtrack_of(&self, job: &Job) -> Option<SoundtrackId> {
        let payload = SoundtrackPayload::of(job).filter(|_| job.state() == JobState::Done)?;
        let id = uuid::Uuid::parse_str(&payload.soundtrack).ok()?.into();
        self.own_soundtrack(id).ok().map(|soundtrack| soundtrack.id)
    }

    /// Loads a soundtrack for playback, paused at the start. From then on
    /// it counts as heard.
    pub fn play_soundtrack(&self, id: SoundtrackId) -> Result<SoundtrackPlayer, SoundtrackError> {
        let soundtrack = self.own_soundtrack(id)?;
        let audio = self
            .soundtracks
            .soundtrack_audio(id)?
            .ok_or(SoundtrackError::NotFound)?;
        // A name of its own each time: one still being let go of is not
        // written over.
        let file = PlayedFile(std::env::temp_dir().join(format!(
            "bardo-soundtrack-{}.{}",
            SoundtrackId::new(),
            soundtrack.extension
        )));
        std::fs::write(&file.0, audio).map_err(|error| RepositoryError(Box::new(error)))?;
        let playback = self.audio.open(&file.0)?;
        self.soundtracks.hear_soundtrack(id, SystemTime::now())?;
        Ok(SoundtrackPlayer {
            id,
            duration: soundtrack.duration,
            playback,
            _file: file,
        })
    }

    /// Removes a soundtrack. The videos that have it keep their copies.
    pub fn delete_soundtrack(&self, id: SoundtrackId) -> Result<(), SoundtrackError> {
        Ok(self.soundtracks.delete_soundtrack(self.profile.id, id)?)
    }

    /// The soundtrack `id` when it can go under a highlight.
    pub(crate) fn usable_soundtrack(&self, id: SoundtrackId) -> Result<Soundtrack, HighlightError> {
        let soundtrack = self
            .soundtracks
            .soundtrack(id)?
            .filter(|soundtrack| soundtrack.owner == self.profile.id)
            .ok_or(HighlightError::SoundtrackGone)?;
        if soundtrack.must_be_heard() {
            return Err(HighlightError::SoundtrackNotHeard);
        }
        Ok(soundtrack)
    }

    /// Lays the soundtrack `id` under a highlight's cut in place of the one
    /// it has, or takes that one out. Music the user placed stays.
    pub fn set_highlight_soundtrack(
        &self,
        video: VideoProjectId,
        id: Option<SoundtrackId>,
    ) -> Result<(), HighlightError> {
        let before = self
            .highlight_videos
            .highlight_video(video)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(HighlightError::NotFound)?;
        let id = id.map(|id| self.usable_soundtrack(id)).transpose()?;
        if self.highlight_pieces.highlight_piece(video)?.is_none() {
            // The making takes its copy, unless it is past that: a job at
            // work now reads what is asked before it cuts.
            return Ok(self.highlight_videos.save_highlight_soundtrack(
                video,
                id.map(|soundtrack| soundtrack.id),
                None,
            )?);
        }
        let asset = match &id {
            Some(soundtrack) => Some(
                self.soundtrack_copier()
                    .copy(soundtrack.id, video)?
                    .ok_or(HighlightError::SoundtrackGone)?,
            ),
            None => None,
        };
        // The cut the user edited takes it now; a first cut is made with it.
        let edited = self.timelines.saved_timeline(video)?.is_some();
        let view = self
            .editor_view(video)
            .map_err(|_| HighlightError::NotFound)?;
        let laid = match (&view.timeline, view.basis) {
            (Some(cut), Some(basis)) if edited => {
                match cut.lay_soundtrack(before.soundtrack_file.as_deref(), asset.as_ref()) {
                    Ok(laid) => Some((laid, basis)),
                    Err(_) => {
                        // Nothing changed, so its copy is of no use.
                        if let Some(asset) = &asset {
                            self.media_rights.remove_media_asset(video, asset.id)?;
                            remove_media(self.files.as_ref(), video, &asset.file);
                        }
                        return Err(HighlightError::NoRoomForSoundtrack);
                    }
                }
            }
            _ => None,
        };
        self.highlight_videos.save_highlight_soundtrack(
            video,
            id.map(|soundtrack| soundtrack.id),
            asset.as_ref().map(|asset| asset.file.as_str()),
        )?;
        if let Some((laid, basis)) = laid {
            self.save_cut(video, &laid, basis)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
