//! Reading a source video, or footage a video holds (#706,
//! `docs/spec/highlights.md`, *Reading a source*; #477): one job that hears the source's range in parts and looks for
//! its shot changes, and the transcript it leaves.
//!
//! Only the range's sound leaves the computer, as a small mono file per
//! part, cut at a pause. Each part is kept as soon as it is answered, by
//! the file's fingerprint, and what is missing is always worked out from
//! what is kept: a reading that stopped, a longer range and a file added
//! twice all pay only for sound nobody has heard yet. An answer that never
//! came is counted and never asked for again by itself (ADR-0030).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ChannelId, CostPurpose, FootageRepository, Job, JobFailure, JobFailureKind, JobId, JobKind,
    MediaAsset, MediaAssetId, MediaAssetRepository, Metered, Person, ProfileId, Progress,
    ProjectFiles, ProjectId, Provider, ReadStretches, ReadText, Reading, ReadingPart,
    ReadingRepository, ReadingShots, ReadingState, RepositoryError, SecretStore, SourceRange,
    SourceVideo, SourceVideoId, SourceVideoRepository, Speaker, SpeechTranscriber,
    TranscriptionExtras, TranscriptionOffer, TranscriptionProvider, TranscriptionRequest,
    VideoProjectId,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::{MediaError, Monitor};
use serde::{Deserialize, Serialize};

use crate::captures::{billed_seconds, planned, provider_failure, transcription_model};
use crate::control_videos::ControlPlayer;
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::work::Work;
use crate::jobs::{JobContext, JobHandler};
use crate::source_videos::SourceVideoError;
use crate::style_learning::COPY_FOLDER_PREFIX;
use crate::{Bardo, KeyState, Text};

/// The stretch shot changes are looked for in at a time: what a reading
/// that stops may look through again.
const SHOTS_AT_A_TIME: Duration = Duration::from_secs(10 * 60);
/// How far before the longest part's end a pause is looked for.
pub(crate) const PAUSE_WINDOW: Duration = Duration::from_secs(2 * 60);
/// The share of the job that is hearing, out of 1000; finding shots is the
/// rest.
pub(crate) const HEARING_SHARE: f64 = 700.0;

/// Why a source video is not read, or its transcript not changed.
#[derive(Debug, thiserror::Error)]
pub enum ReadingError {
    #[error(transparent)]
    Source(#[from] SourceVideoError),
    #[error("no key saved for the transcription")]
    MissingKey(TranscriptionProvider),
    #[error("the video file is not where it was")]
    FileMissing,
    /// A reading of the file is queued, running or still stopping.
    #[error("the file is being read")]
    Busy,
    #[error("nothing left to read")]
    NothingToRead,
    #[error("no such speaker")]
    NoSpeaker,
    /// The reading would reach the provider's budget: the screen asks
    /// before starting it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    #[error("not started: {0}")]
    NotStarted(RepositoryError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl ReadingError {
    /// What the screen says.
    pub fn message(&self) -> Text {
        match self {
            Self::Source(error) => error.message(),
            Self::MissingKey(provider) => missing_key(*provider),
            Self::FileMissing => Text::ReadingFileMissing,
            Self::Busy => Text::ReadingBusy,
            Self::NothingToRead => Text::ReadingNothing,
            Self::NoSpeaker => Text::ReadingNoSpeaker,
            // The ask stands in its place.
            Self::OverBudget(_) | Self::NotStarted(_) => Text::ReadingNotStarted,
            Self::Repository(_) => Text::ReadingNotSaved,
        }
    }
}

/// Which key a transcription waits for.
pub(crate) fn missing_key(provider: TranscriptionProvider) -> Text {
    match provider {
        TranscriptionProvider::ElevenLabs => Text::ReadingMissingElevenLabs,
        TranscriptionProvider::Google => Text::ReadingMissingGoogle,
    }
}

/// How a source is doing, as its row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceReadingState {
    NotRead,
    Reading(Progress),
    /// Told to stop, with a request still on its way.
    Stopping,
    Partly,
    Read,
}

impl From<ReadingState> for SourceReadingState {
    fn from(state: ReadingState) -> Self {
        match state {
            ReadingState::NotRead => Self::NotRead,
            ReadingState::Partly => Self::Partly,
            ReadingState::Read => Self::Read,
        }
    }
}

/// What reading the rest of a source takes, before anything is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadingPlan {
    pub estimate: SpendEstimate,
    /// How much sound is sent; zero when only shots are still missing.
    pub sound: Duration,
    pub provider: Provider,
    /// What the provider tells beside the words.
    pub tells: TranscriptionExtras,
    /// Some of the range is read already.
    pub extends: bool,
    /// The file has no sound: only its shots are to be found.
    pub silent: bool,
    /// The provider's key is not saved.
    pub missing_key: Option<TranscriptionProvider>,
}

/// How the reading of a source stands.
#[derive(Debug, Clone)]
pub struct ReadingStatus {
    pub range: SourceRange,
    pub state: SourceReadingState,
    /// What of the file is read: a transcript shown is out of date once
    /// this moves.
    pub read: ReadStretches,
    /// The file's reading at work, or the last one while it is failed or
    /// was stopped and something is still missing.
    pub job: Option<Job>,
    /// What the rest takes; `None` once all of the range is read, and
    /// while a reading is at work.
    pub plan: Option<ReadingPlan>,
}

/// What a provider that heard some of a transcript could not tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Untold {
    pub provider: Provider,
    pub speakers: bool,
    pub sounds: bool,
}

/// The transcript of a source's range, as far as it is read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceTranscript {
    pub text: ReadText,
    pub people: Vec<Person>,
    pub untold: Vec<Untold>,
    /// Some of the range was heard, though it may hold no words.
    pub heard: bool,
}

impl SourceTranscript {
    pub(crate) fn of(reading: &Reading, range: SourceRange) -> Self {
        let mut untold: Vec<Untold> = Vec::new();
        let mut heard = false;
        for part in &reading.parts {
            if part.range.end <= range.start || part.range.start >= range.end {
                continue;
            }
            heard = true;
            let (speakers, sounds) = (!part.told.speakers, !part.told.sounds);
            if !speakers && !sounds {
                continue;
            }
            match untold
                .iter_mut()
                .find(|held| held.provider == part.provider)
            {
                Some(held) => {
                    held.speakers |= speakers;
                    held.sounds |= sounds;
                }
                None => untold.push(Untold {
                    provider: part.provider,
                    speakers,
                    sounds,
                }),
            }
        }
        Self {
            text: reading.text(range),
            people: reading.people(range),
            untold,
            heard,
        }
    }

    /// The name the user gave the person `number`.
    pub fn name(&self, number: u32) -> Option<&str> {
        self.people
            .iter()
            .find(|person| person.number == number)
            .and_then(|person| person.name.as_deref())
    }

    /// The people heard, whoever speaks the longest first.
    pub fn by_talk(&self) -> Vec<&Person> {
        let mut people: Vec<&Person> = self.people.iter().collect();
        people.sort_by_key(|person| std::cmp::Reverse(person.talk));
        people
    }
}

/// What a reading job works on. `channel` and `owner_project` give the job
/// its place in Jobs and Costs, and the key it uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReadingPayload {
    /// The source video it is of; footage has `footage` and `project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    /// The footage it is of, by its asset (#477).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    footage: Option<String>,
    /// The video that holds the footage, which the cost goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    /// Only the shot changes are looked for: nothing is sent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    shots_only: bool,
    fingerprint: String,
    start_ms: u64,
    end_ms: u64,
    /// The transcription provider the estimate was for.
    transcription: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<String>,
    /// The video the words are for, which their cost goes to: a highlight
    /// marked where nothing was read (#709).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    video: Option<String>,
}

impl ReadingPayload {
    fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::SourceReading)
            .then(|| serde_json::from_str(job.payload()).ok())
            .flatten()
    }

    /// What hearing `range` of `source` takes, for `video` when it is for
    /// one alone.
    pub(crate) fn new(
        source: &SourceVideo,
        range: SourceRange,
        provider: TranscriptionProvider,
        video: Option<VideoProjectId>,
    ) -> Self {
        Self {
            source: Some(source.id.to_string()),
            footage: None,
            project: None,
            shots_only: false,
            fingerprint: source.file.fingerprint.clone(),
            start_ms: millis(range.start),
            end_ms: millis(range.end),
            transcription: provider.code().to_owned(),
            owner_project: source.owner_project.map(|project| project.to_string()),
            channel: source.channel.map(|channel| channel.to_string()),
            video: video.map(|video| video.to_string()),
        }
    }

    /// What reading `range` of `footage` takes, its words too unless
    /// `shots_only`.
    pub(crate) fn of_footage(
        footage: &MediaAsset,
        file: &ReadFile,
        channel: Option<ChannelId>,
        provider: TranscriptionProvider,
        shots_only: bool,
    ) -> Self {
        Self {
            source: None,
            footage: Some(footage.id.to_string()),
            project: Some(footage.project.to_string()),
            shots_only,
            fingerprint: file.fingerprint.clone(),
            start_ms: millis(file.range.start),
            end_ms: millis(file.range.end),
            transcription: provider.code().to_owned(),
            owner_project: file.payer.map(|project| project.to_string()),
            channel: channel.map(|channel| channel.to_string()),
            video: None,
        }
    }

    pub(crate) fn is_of_footage(&self, footage: &MediaAsset) -> bool {
        self.footage.as_deref() == Some(footage.id.to_string().as_str())
    }

    pub(crate) fn range(&self) -> SourceRange {
        SourceRange {
            start: Duration::from_millis(self.start_ms),
            end: Duration::from_millis(self.end_ms),
        }
    }

    fn provider(&self) -> TranscriptionProvider {
        TranscriptionProvider::from_code(&self.transcription)
    }
}

fn millis(at: Duration) -> u64 {
    u64::try_from(at.as_millis()).unwrap_or(u64::MAX)
}

/// A file as its reading sees it, whichever holds it: a source video, or
/// footage of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadFile {
    pub(crate) fingerprint: String,
    /// What of it is read.
    pub(crate) range: SourceRange,
    /// It has no sound.
    pub(crate) silent: bool,
    /// The project whose keys and budget pay.
    pub(crate) payer: Option<ProjectId>,
}

impl From<&SourceVideo> for ReadFile {
    fn from(source: &SourceVideo) -> Self {
        Self {
            fingerprint: source.file.fingerprint.clone(),
            range: source.stretch(),
            silent: source.file.is_silent(),
            payer: source.owner_project,
        }
    }
}

/// The paid calls of hearing `missing`, as one: the price is by the second
/// of sound.
pub(crate) fn hearing_calls(
    missing: &[SourceRange],
    provider: TranscriptionProvider,
) -> Vec<PlannedCall> {
    let sound: Duration = missing.iter().map(SourceRange::length).sum();
    if sound.is_zero() {
        return Vec::new();
    }
    vec![hearing_call(sound, provider)]
}

fn hearing_call(sound: Duration, provider: TranscriptionProvider) -> PlannedCall {
    planned(
        provider.provider(),
        CostPurpose::SourceReading,
        transcription_model(provider),
        sound,
    )
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// How a reading ended short of its end.
pub(crate) enum Unfinished {
    /// It was told to stop, or nothing uses the file any more.
    Stopped,
    Failed(JobFailure),
}

impl From<JobFailure> for Unfinished {
    fn from(failure: JobFailure) -> Self {
        Self::Failed(failure)
    }
}

/// Runs reading jobs.
pub(crate) struct ReadingHandler {
    pub(crate) owner: ProfileId,
    pub(crate) sources: Arc<dyn SourceVideoRepository>,
    pub(crate) footage: Arc<dyn FootageRepository>,
    pub(crate) assets: Arc<dyn MediaAssetRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) readings: Arc<dyn ReadingRepository>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) transcribers: Vec<Arc<dyn SpeechTranscriber>>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for ReadingHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: ReadingPayload = serde_json::from_str(payload).map_err(unexpected)?;
        match self.read(&payload, cx) {
            Ok(()) | Err(Unfinished::Stopped) => Ok(()),
            Err(Unfinished::Failed(failure)) => Err(failure),
        }
    }
}

/// A stretch being worked on: what of the job is behind it, and its cancel.
pub(crate) struct StretchMonitor<'a> {
    pub(crate) cx: &'a JobContext,
    /// Out of 1000.
    pub(crate) from: f64,
    pub(crate) share: f64,
}

impl Monitor for StretchMonitor<'_> {
    fn should_stop(&self) -> bool {
        self.cx.should_stop()
    }

    fn progress(&self, fraction: f32) {
        let at = self.from + self.share * f64::from(fraction.clamp(0.0, 1.0));
        self.cx.report_progress(Progress::from_permille(at as u16));
    }
}

/// How much of `range` is not in `missing`, from 0 to 1.
fn covered(range: SourceRange, missing: &[SourceRange]) -> f64 {
    let missing: Duration = missing.iter().map(SourceRange::length).sum();
    1.0 - missing.as_secs_f64() / range.length().as_secs_f64().max(f64::EPSILON)
}

/// What is read of a file, given what is kept of it.
fn known(silent: bool, read: ReadStretches) -> ReadStretches {
    if silent { read.of_silence() } else { read }
}

/// The share of the job that is hearing, out of 1000.
fn hearing_share(payload: &ReadingPayload) -> f64 {
    if payload.shots_only {
        0.0
    } else {
        HEARING_SHARE
    }
}

/// How far the job is once `held` is kept, out of 1000.
fn done_permille(payload: &ReadingPayload, held: &ReadStretches) -> f64 {
    let (range, hearing) = (payload.range(), hearing_share(payload));
    hearing * covered(range, &held.missing_words(range))
        + (1000.0 - hearing) * covered(range, &held.missing_shots(range))
}

/// `length` of `range`'s share of `total`.
fn share_of(range: SourceRange, length: Duration, total: f64) -> f64 {
    total * length.as_secs_f64() / range.length().as_secs_f64().max(f64::EPSILON)
}

/// Where the file of a reading is now, and whether it has no sound.
struct HeldFile {
    path: Option<PathBuf>,
    silent: bool,
}

impl ReadingHandler {
    fn read(&self, payload: &ReadingPayload, cx: &mut JobContext) -> Result<(), Unfinished> {
        let (path, folder) = if payload.shots_only {
            self.open(payload)?
        } else {
            self.hear_missing(payload, cx)?
        };
        loop {
            let held = known(self.file(payload)?.silent, self.held(payload)?.stretches());
            let Some(gap) = held.missing_shots(payload.range()).first().copied() else {
                break;
            };
            self.look(payload, &path, folder.path(), &held, gap, cx)?;
        }
        tracing::info!(footage = payload.footage.is_some(), "read a video file");
        Ok(())
    }

    /// The file `payload` is of, as it was chosen, and the folder of the
    /// job's own files.
    fn open(&self, payload: &ReadingPayload) -> Result<(PathBuf, tempfile::TempDir), Unfinished> {
        let path = self.file(payload)?.path.ok_or_else(file_away)?;
        // The words belong to the file that was chosen: another one in its
        // place would be read as it.
        match bardo_media::fingerprint(&path) {
            Ok(known) if known.code == payload.fingerprint => {}
            Ok(_) => {
                return Err(JobFailure::new(
                    JobFailureKind::Files,
                    "the video file changed since it was added",
                )
                .into());
            }
            Err(_) => return Err(file_away().into()),
        }
        let folder = tempfile::Builder::new()
            .prefix(COPY_FOLDER_PREFIX)
            .tempdir()
            .map_err(|error| {
                JobFailure::new(
                    JobFailureKind::Files,
                    format!("could not write a temporary file: {error}"),
                )
            })?;
        Ok((path, folder))
    }

    /// Hears what nobody read yet of `payload`'s range, each part kept as it
    /// is answered: the first [`HEARING_SHARE`] of the job. Gives the file
    /// and the folder of the job's own files.
    pub(crate) fn hear_missing(
        &self,
        payload: &ReadingPayload,
        cx: &mut JobContext,
    ) -> Result<(PathBuf, tempfile::TempDir), Unfinished> {
        let channel = payload
            .channel
            .as_deref()
            .map(uuid::Uuid::parse_str)
            .transpose()
            .map_err(unexpected)?
            .map(ChannelId::from);
        let (path, folder) = self.open(payload)?;
        loop {
            let silent = self.file(payload)?.silent;
            let held = self.held(payload)?;
            let Some(gap) = known(silent, held.stretches())
                .missing_words(payload.range())
                .first()
                .copied()
            else {
                break;
            };
            self.hear(payload, channel, &path, folder.path(), &held, gap, cx)?;
        }
        Ok((path, folder))
    }

    /// The file the job is for, unless what holds it is gone or has another
    /// file by now.
    fn file(&self, payload: &ReadingPayload) -> Result<HeldFile, Unfinished> {
        let id = |text: &str| uuid::Uuid::parse_str(text).map_err(unexpected);
        let held = match (&payload.source, &payload.footage, &payload.project) {
            (Some(source), _, _) => self
                .sources
                .source_video(id(source)?.into())
                .map_err(unexpected)?
                .filter(|source| {
                    source.owner == self.owner && source.file.fingerprint == payload.fingerprint
                })
                .map(|source| HeldFile {
                    silent: source.file.is_silent(),
                    path: source.file.path,
                }),
            (None, Some(footage), Some(project)) => {
                let footage = MediaAssetId::from(id(footage)?);
                let project = VideoProjectId::from(id(project)?);
                let seen = self
                    .footage
                    .footage_file(footage)
                    .map_err(unexpected)?
                    .filter(|file| {
                        file.owner == self.owner && file.fingerprint == payload.fingerprint
                    });
                let asset = self
                    .assets
                    .media_assets(project)
                    .map_err(unexpected)?
                    .into_iter()
                    .find(|asset| asset.id == footage);
                seen.zip(asset).map(|(seen, asset)| HeldFile {
                    path: Some(self.files.path(project, &asset.file)),
                    silent: seen.silent,
                })
            }
            _ => return Err(unexpected("a reading of nothing").into()),
        };
        held.ok_or(Unfinished::Stopped)
    }

    fn held(&self, payload: &ReadingPayload) -> Result<Reading, JobFailure> {
        Ok(self
            .readings
            .reading(self.owner, &payload.fingerprint)
            .map_err(unexpected)?
            .unwrap_or_default())
    }

    /// Hears the start of `gap`: all of it, or as much as one request
    /// takes, up to a pause.
    #[allow(clippy::too_many_arguments)]
    fn hear(
        &self,
        payload: &ReadingPayload,
        channel: Option<ChannelId>,
        path: &Path,
        folder: &Path,
        held: &Reading,
        gap: SourceRange,
        cx: &mut JobContext,
    ) -> Result<(), Unfinished> {
        let range = payload.range();
        let video = payload
            .video
            .as_deref()
            .or(payload.project.as_deref())
            .map(uuid::Uuid::parse_str)
            .transpose()
            .map_err(unexpected)?
            .map(VideoProjectId::from);
        let provider = payload.provider();
        let transcriber = self
            .transcribers
            .iter()
            .find(|transcriber| transcriber.provider() == provider.provider())
            .ok_or_else(|| unexpected(format!("no {} transcriber", provider.code())))?;
        let key = self
            .secrets
            .get(self.owner, provider.provider())
            .map_err(|error| unexpected(format!("could not read the key: {error}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {} key is saved", provider.code()),
                )
            })?;
        let TranscriptionOffer { extras, longest } = transcriber.offer();
        let mut part = gap;
        if gap.length() > longest {
            let mark = gap.start + longest;
            let window = PAUSE_WINDOW.min(longest / 4);
            let pause = self
                .media
                .pause_before(path, mark, window)
                .map_err(|error| media_failed(&error, path))?;
            part.end = pause.clamp(mark - window, mark);
        }
        let sound = folder.join("sound.mp3");
        let from = done_permille(payload, &held.stretches());
        let share = share_of(range, part.length(), HEARING_SHARE);
        self.media
            .sound_part(
                path,
                part.start,
                part.length(),
                &sound,
                // Most of a part's time is the provider's.
                &StretchMonitor {
                    cx,
                    from,
                    share: share * 0.4,
                },
            )
            .map_err(|error| media_failed(&error, path))?;
        let audio = std::fs::read(&sound).map_err(|error| {
            JobFailure::new(
                JobFailureKind::Files,
                format!("could not read a temporary file: {error}"),
            )
        })?;
        let _ = std::fs::remove_file(&sound);
        if cx.should_stop() {
            return Err(Unfinished::Stopped);
        }
        let call = hearing_call(part.length(), provider);
        let paying = self.costs.paying(cx.id(), &call, channel, video)?;
        let answer = transcriber.transcribe(
            &key,
            &TranscriptionRequest {
                audio: &audio,
                file_name: "sound.mp3",
                language: None,
                extras,
            },
        );
        drop(paying);
        let transcript = answer.map_err(|failure| {
            self.costs
                .record_failed(&failure, &call, Some(cx.id()), channel, video);
            let billed = failure.billed.is_some();
            let mut failure = provider_failure(provider.provider(), failure);
            // Paid for already: only the user asks again.
            if billed && failure.kind.is_transient() {
                failure.kind = JobFailureKind::RequestFailed;
            }
            failure
        })?;
        self.costs.record(
            PaidCall {
                provider: provider.provider(),
                model: &transcript.model,
                purpose: CostPurpose::SourceReading,
                usage: Metered::audio_seconds(billed_seconds(part.length())),
                job: Some(cx.id()),
                reported: None,
            },
            channel,
            video,
        );
        // Kept even when the job was cancelled meanwhile: it is paid for.
        let heard = ReadingPart::heard(
            part,
            provider.provider(),
            extras,
            transcript,
            held.next_speaker(),
        );
        let used = self
            .readings
            .save_reading_part(self.owner, &payload.fingerprint, &heard)
            .map_err(unexpected)?;
        if !used || cx.should_stop() {
            return Err(Unfinished::Stopped);
        }
        cx.report_progress(Progress::from_permille((from + share) as u16));
        Ok(())
    }

    /// Finds the shot changes at the start of `gap`.
    fn look(
        &self,
        payload: &ReadingPayload,
        path: &Path,
        folder: &Path,
        held: &ReadStretches,
        gap: SourceRange,
        cx: &mut JobContext,
    ) -> Result<(), Unfinished> {
        let range = payload.range();
        let stretch = SourceRange {
            start: gap.start,
            end: gap.end.min(gap.start + SHOTS_AT_A_TIME),
        };
        let changes = self
            .media
            .shot_changes(
                path,
                stretch.start,
                stretch.length(),
                &folder.join("shots.txt"),
                &StretchMonitor {
                    cx,
                    from: done_permille(payload, held),
                    share: share_of(range, stretch.length(), 1000.0 - hearing_share(payload)),
                },
            )
            .map_err(|error| media_failed(&error, path))?;
        let used = self
            .readings
            .save_reading_shots(
                self.owner,
                &payload.fingerprint,
                &ReadingShots {
                    range: stretch,
                    changes,
                },
            )
            .map_err(unexpected)?;
        if !used || cx.should_stop() {
            return Err(Unfinished::Stopped);
        }
        Ok(())
    }
}

/// The state of a reading at work: a job that ended and still runs was
/// told to stop, and waits for its last request.
fn working_state(job: &Job) -> SourceReadingState {
    if job.state().is_active() {
        SourceReadingState::Reading(job.progress())
    } else {
        SourceReadingState::Stopping
    }
}

/// The name in the interface's language of a sound a provider heard, for
/// the common ones; `None` for one shown as it was told.
pub fn sound_name(told: &str) -> Option<Text> {
    let told = told.to_lowercase();
    [
        (
            ["laugh", "chuckl", "giggl"].as_slice(),
            Text::ReadingLaughter,
        ),
        (&["applau", "clapping"], Text::ReadingApplause),
        (&["music"], Text::ReadingMusic),
        (&["cheer"], Text::ReadingCheering),
        (&["cough"], Text::ReadingCough),
        (&["sigh"], Text::ReadingSigh),
    ]
    .into_iter()
    // Alone, or with how it is said ("soft music" loses nothing much;
    // "laughs and coughs" would).
    .find(|(stems, _)| {
        told.split_whitespace().count() <= 2
            && told
                .split_whitespace()
                .any(|word| stems.iter().any(|stem| word.starts_with(stem)))
    })
    .map(|(_, name)| name)
}

/// Why a reading failed, for its own screen.
pub fn reading_failure(kind: JobFailureKind) -> Text {
    match kind {
        // The shared text tells when YouTube's quotas renew.
        JobFailureKind::LimitReached => Text::ReadingLimit,
        kind => Text::JobFailureKindName(kind),
    }
}

fn file_away() -> JobFailure {
    JobFailure::new(
        JobFailureKind::Files,
        "the video file is not where it was, or cannot be opened",
    )
}

/// A failure of the media tools. Their words name the file, and where the
/// user's files are stays out of what is kept and logged.
pub(crate) fn media_failed(error: &MediaError, path: &Path) -> Unfinished {
    match error {
        MediaError::Cancelled => Unfinished::Stopped,
        error => JobFailure::new(
            JobFailureKind::Media,
            error
                .to_string()
                .replace(&*path.to_string_lossy(), "the video file"),
        )
        .into(),
    }
}

impl Bardo {
    /// The file's jobs, the newest first.
    fn readings_of(&self, fingerprint: &str) -> impl Iterator<Item = Job> {
        let work = Work::Reading(fingerprint.to_owned());
        self.jobs()
            .into_iter()
            .rev()
            .filter(move |job| Work::of(job).as_ref() == Some(&work))
    }

    /// How each source in `sources` is doing.
    pub(crate) fn reading_states(
        &self,
        sources: &[SourceVideo],
    ) -> Result<Vec<SourceReadingState>, RepositoryError> {
        if sources.is_empty() {
            return Ok(Vec::new());
        }
        let read = self.readings.read_stretches(self.profile.id)?;
        let working: Vec<(Work, SourceReadingState)> = self
            .jobs()
            .iter()
            .filter(|job| self.at_work(job))
            .filter_map(|job| Some((Work::of(job)?, working_state(job))))
            .collect();
        Ok(sources
            .iter()
            .map(|source| {
                let fingerprint = &source.file.fingerprint;
                let work = Work::Reading(fingerprint.clone());
                match working.iter().find(|(held, _)| *held == work) {
                    Some((_, state)) => *state,
                    None => {
                        let held = read.get(fingerprint).cloned().unwrap_or_default();
                        known(source.file.is_silent(), held)
                            .state(source.stretch())
                            .into()
                    }
                }
            })
            .collect())
    }

    pub(crate) fn read_so_far(&self, file: &ReadFile) -> Result<ReadStretches, RepositoryError> {
        let read = self
            .readings
            .read_stretches(self.profile.id)?
            .remove(&file.fingerprint)
            .unwrap_or_default();
        Ok(known(file.silent, read))
    }

    /// What `provider` tells beside the words.
    fn transcription_tells(&self, provider: TranscriptionProvider) -> TranscriptionExtras {
        self.transcribers
            .iter()
            .find(|transcriber| transcriber.provider() == provider.provider())
            .map(|transcriber| transcriber.offer().extras)
            .unwrap_or_default()
    }

    /// How the reading of a source stands, with what the rest would cost.
    pub fn reading_status(&self, id: SourceVideoId) -> Result<ReadingStatus, ReadingError> {
        Ok(self.file_reading_status(&(&self.own_source(id)?).into())?)
    }

    /// How the reading of `file` stands, with what the rest would cost.
    pub(crate) fn file_reading_status(
        &self,
        file: &ReadFile,
    ) -> Result<ReadingStatus, RepositoryError> {
        let range = file.range;
        let fingerprint = &file.fingerprint;
        let read = self.read_so_far(file)?;
        let state = read.state(range);
        // A highlight being made may be hearing it (#709).
        let working = self.readings_of(fingerprint).find(|job| self.at_work(job));
        if let Some(job) = working {
            return Ok(ReadingStatus {
                range,
                state: working_state(&job),
                read,
                job: Some(job),
                plan: None,
            });
        }
        let latest = self
            .readings_of(fingerprint)
            .find(|job| job.kind() == JobKind::SourceReading);
        if state == ReadingState::Read {
            return Ok(ReadingStatus {
                range,
                state: state.into(),
                read,
                job: None,
                plan: None,
            });
        }
        let missing = read.missing_words(range);
        let provider = self.ai_choice().transcription;
        let sound: Duration = missing.iter().map(SourceRange::length).sum();
        let missing_key = (!sound.is_zero()
            && self.key_state_for(file.payer, provider.provider()) == KeyState::NotSet)
            .then_some(provider);
        Ok(ReadingStatus {
            range,
            state: state.into(),
            read,
            job: latest,
            plan: Some(ReadingPlan {
                estimate: self.estimate_for(file.payer, &hearing_calls(&missing, provider))?,
                sound,
                provider: provider.provider(),
                tells: self.transcription_tells(provider),
                extends: state == ReadingState::Partly && !file.silent,
                silent: file.silent,
                missing_key,
            }),
        })
    }

    /// Starts reading what is missing of the source's range. Past the
    /// provider's budget it needs `consent`. Nothing is sent when only the
    /// shots are missing.
    pub fn read_source(
        &self,
        id: SourceVideoId,
        consent: BudgetConsent,
    ) -> Result<JobId, ReadingError> {
        let source = self.own_source(id)?;
        let on_disk = source.file.path.as_deref().is_some_and(Path::is_file);
        self.start_reading(&(&source).into(), on_disk, false, consent, |provider| {
            ReadingPayload::new(&source, source.stretch(), provider, None)
        })
    }

    /// Starts reading what is missing of `file`, or only its shots.
    pub(crate) fn start_reading(
        &self,
        file: &ReadFile,
        on_disk: bool,
        shots_only: bool,
        consent: BudgetConsent,
        payload: impl FnOnce(TranscriptionProvider) -> ReadingPayload,
    ) -> Result<JobId, ReadingError> {
        if self.work_busy(&Work::Reading(file.fingerprint.clone())) {
            return Err(ReadingError::Busy);
        }
        let read = self.read_so_far(file)?;
        let missing = if shots_only {
            Vec::new()
        } else {
            read.missing_words(file.range)
        };
        if missing.is_empty() && read.missing_shots(file.range).is_empty() {
            return Err(ReadingError::NothingToRead);
        }
        if !on_disk {
            return Err(ReadingError::FileMissing);
        }
        let provider = self.ai_choice().transcription;
        let calls = hearing_calls(&missing, provider);
        if !calls.is_empty()
            && self.key_state_for(file.payer, provider.provider()) == KeyState::NotSet
        {
            return Err(ReadingError::MissingKey(provider));
        }
        if let Err(estimate) = self.check_budget_for(file.payer, &calls, consent)? {
            return Err(ReadingError::OverBudget(estimate));
        }
        let payload = serde_json::to_string(&payload(provider))
            .expect("a reading's payload always becomes JSON");
        self.jobs
            .enqueue(Job::new(self.profile.id, JobKind::SourceReading, payload))
            .map_err(ReadingError::NotStarted)
    }

    /// The paid calls a failed or cancelled reading still has to make when
    /// it runs again.
    pub(crate) fn reading_calls_left(&self, job: &Job) -> Option<Vec<PlannedCall>> {
        self.words_left(&ReadingPayload::of(job)?)
    }

    /// The paid calls the words of `payload` still take.
    pub(crate) fn words_left(&self, payload: &ReadingPayload) -> Option<Vec<PlannedCall>> {
        if payload.shots_only {
            return Some(Vec::new());
        }
        let id = |text: &Option<String>| uuid::Uuid::parse_str(text.as_deref()?).ok();
        let file = match id(&payload.source) {
            Some(source) => ReadFile::from(&self.own_source(source.into()).ok()?),
            None => {
                let (project, footage) = (id(&payload.project)?, id(&payload.footage)?);
                self.footage_read(project.into(), footage.into()).ok()??.1
            }
        };
        if file.fingerprint != payload.fingerprint {
            return None;
        }
        let read = self.read_so_far(&file).ok()?;
        Some(hearing_calls(
            &read.missing_words(payload.range()),
            payload.provider(),
        ))
    }

    /// Stops the readings of the file `fingerprint` whose payload is `its`:
    /// what they were for is gone, or has another file.
    pub(crate) fn stop_readings(&self, fingerprint: &str, its: impl Fn(&ReadingPayload) -> bool) {
        for job in self.readings_of(fingerprint) {
            if job.state().is_active()
                && ReadingPayload::of(&job).is_some_and(|payload| its(&payload))
                && let Err(error) = self.jobs.cancel(job.id())
            {
                tracing::warn!(%error, "could not stop the reading of a file that is gone");
            }
        }
    }

    /// Stops the readings of `source`'s file it asked for: the source is
    /// gone, or has another file.
    pub(crate) fn stop_reading(&self, source: SourceVideoId, fingerprint: &str) {
        let source = source.to_string();
        self.stop_readings(fingerprint, |payload| {
            payload.source.as_ref() == Some(&source)
        });
    }

    /// What is read of the source's range.
    pub fn source_transcript(&self, id: SourceVideoId) -> Result<SourceTranscript, ReadingError> {
        let source = self.own_source(id)?;
        Ok(self
            .readings
            .reading(self.profile.id, &source.file.fingerprint)?
            .map(|reading| SourceTranscript::of(&reading, source.stretch()))
            .unwrap_or_default())
    }

    /// Changes who a speaker of the source's file is, and keeps it.
    fn change_speakers(
        &self,
        id: SourceVideoId,
        numbers: &[u32],
        change: impl FnOnce(&mut Reading) -> Vec<Speaker>,
    ) -> Result<(), ReadingError> {
        let source = self.own_source(id)?;
        let fingerprint = &source.file.fingerprint;
        let mut reading = self
            .readings
            .reading(self.profile.id, fingerprint)?
            .unwrap_or_default();
        let known = |number: &u32| {
            reading
                .parts
                .iter()
                .any(|part| part.speakers().contains(number))
        };
        if !numbers.iter().all(known) {
            return Err(ReadingError::NoSpeaker);
        }
        let changed = change(&mut reading);
        if !changed.is_empty() {
            self.readings
                .save_speakers(self.profile.id, fingerprint, &changed)?;
        }
        Ok(())
    }

    /// Names the person `number` is in the source's transcript; an empty
    /// name takes it away.
    pub fn name_speaker(
        &self,
        source: SourceVideoId,
        number: u32,
        name: &str,
    ) -> Result<(), ReadingError> {
        self.change_speakers(source, &[number], |reading| {
            vec![reading.name_speaker(number, name)]
        })
    }

    /// Says that the persons `number` and `other` are one: `other`'s name
    /// stays, or `number`'s when it has none.
    pub fn join_speakers(
        &self,
        source: SourceVideoId,
        number: u32,
        other: u32,
    ) -> Result<(), ReadingError> {
        self.change_speakers(source, &[number, other], |reading| {
            reading.join_speakers(number, other)
        })
    }

    /// Takes back that `number` is another person.
    pub fn separate_speaker(&self, source: SourceVideoId, number: u32) -> Result<(), ReadingError> {
        self.change_speakers(source, &[number], |reading| {
            vec![reading.separate_speaker(number)]
        })
    }

    /// A player of the source's file, waiting at the start of its range.
    pub fn source_player(&self, id: SourceVideoId) -> Result<ControlPlayer, ReadingError> {
        let source = self.own_source(id)?;
        let path = source
            .file
            .path
            .clone()
            .filter(|path| path.is_file())
            .ok_or(ReadingError::FileMissing)?;
        let facts = &source.file.facts;
        Ok(ControlPlayer::waiting(
            Arc::clone(&self.media),
            Arc::clone(&self.audio),
            path,
            facts.length,
            (facts.width, facts.height),
            source.stretch().start,
        ))
    }
}

#[cfg(test)]
pub(crate) mod tests;
