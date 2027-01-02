//! Narration use cases (PRD stories 31-32): the persona's voice reads a
//! video project's script; the audio goes into the project folder with the
//! timing of every word, and the user plays it back with the current word
//! highlighted. A recording the user made instead is imported in
//! `narration_import`; playback and staleness are the same for both.
//!
//! The reader is the project's own persona when it picked one, else the
//! channel's default; a persona whose voice is flagged (an imported voice
//! not seen in the user's account) cannot read it. Generating calls
//! ElevenLabs, so it runs as a job.
//! Long scripts are read in parts, one request each; every finished part
//! is saved in the project folder before the next starts, so a cancelled,
//! failed or interrupted job resumes without paying for parts again. When
//! all parts are in, they are joined into one MP3 and the word timings are
//! mapped onto the script's words.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    Alignment, ApiKey, BilledUse, Capture, CaptureRepository, CharTiming, CostPurpose,
    GenerationPresets, HeardNarration, HeardPart, Job, JobFailure, JobFailureKind, JobId, JobKind,
    Narration, NarrationId, NarrationModel, NarrationRepository, NarrationSource, PaidPictures,
    Persona, ProfileId, Progress, ProjectFiles, Provider, ProviderFailure, RepositoryError,
    ReviewKind, Script, ScriptText, SecretStore, SpeechRequest, SpeechSynthesizer,
    TranscriptionProvider, VideoProject, VideoProjectId, VoiceFlag, VoiceRef, WordTimings,
    split_for_speech,
};
use bardo_media::{Playback, PlaybackError, mp3};
use serde::{Deserialize, Serialize};

use crate::captures::CapturePayload;
use crate::content_review::{NarrationCheck, keep_heard, kept_words, words_from};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, JobHandler};
use crate::narration_import::ImportPayload;
use crate::speakers::Speaker;
use crate::{Bardo, KeyState, Text};

#[derive(Debug, thiserror::Error)]
pub enum NarrationError {
    #[error("video project not found")]
    ProjectNotFound,
    /// Narration reads the script: generate one first.
    #[error("the project has no script yet")]
    NoScript,
    /// Neither the project nor its channel has a persona to read it.
    #[error("no persona reads this project")]
    NoPersona,
    /// The persona's voice is flagged: fix it on the personas screen.
    #[error("the persona's voice is flagged ({0:?})")]
    VoiceFlagged(VoiceFlag),
    /// Generation calls this provider, and no key is saved for it.
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// A narration of the project is being generated or imported.
    #[error("a narration is already being made for this project")]
    Busy,
    /// The project's scenes are being planned, drawn or animated on the
    /// current narration: a new one waits for them.
    #[error("scenes, images or clips are being made for this project")]
    ScenesBusy,
    /// The scenes hold images or clips the new narration puts out of
    /// date; the screen asks before starting it with
    /// `PicturesConsent::Confirmed`.
    #[error("a new narration puts {} images and {} clips out of date", .0.pictures.images, .0.pictures.clips)]
    WouldOutdatePictures(PicturesAtStake),
    /// The narration would reach the provider's budget; the screen asks
    /// before starting it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    /// The narration's own review is at work (#795).
    #[error("the narration is being checked")]
    BeingChecked,
    /// The narration's review hears it with this provider, and no key is
    /// saved for it.
    #[error("no {} key saved to hear the narration", .0.code())]
    MissingTranscriptionKey(TranscriptionProvider),
    /// Playback needs a narration.
    #[error("the project has no narration yet")]
    NoNarration,
    /// The chosen recording cannot be read (gone, or not allowed).
    #[error("the recording cannot be read")]
    RecordingUnreadable,
    /// The chosen recording is neither MP3 nor uncompressed WAV.
    #[error("the recording is not MP3 or WAV")]
    RecordingUnsupported,
    /// The chosen recording holds no sound.
    #[error("the recording has no audio")]
    RecordingEmpty,
    /// The chosen recording is over `MAX_RECORDING_BYTES`.
    #[error("the recording is too large")]
    RecordingTooLarge,
    /// The narration's audio file is gone from the project folder.
    #[error("the narration's audio file is missing")]
    AudioMissing,
    #[error(transparent)]
    Playback(#[from] PlaybackError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl NarrationError {
    /// What the projects screen says.
    pub fn message(&self) -> Text {
        match self {
            NarrationError::ProjectNotFound => Text::ProjectNotFound,
            NarrationError::NoScript => Text::NarrationNoScript,
            NarrationError::NoPersona => Text::NarrationNoPersona,
            NarrationError::VoiceFlagged(flag) => Text::NarrationVoiceFlagged(*flag),
            NarrationError::MissingKey(Provider::Gemini) => Text::NarrationMissingGeminiKey,
            NarrationError::MissingKey(_) => Text::NarrationMissingKey,
            NarrationError::Busy => Text::NarrationBusy,
            NarrationError::ScenesBusy => Text::NarrationScenesBusy,
            NarrationError::BeingChecked => Text::NarrationCheckBusy,
            NarrationError::MissingTranscriptionKey(TranscriptionProvider::ElevenLabs) => {
                Text::NarrationCheckMissingElevenLabs
            }
            NarrationError::MissingTranscriptionKey(TranscriptionProvider::Google) => {
                Text::NarrationCheckMissingGoogle
            }
            NarrationError::WouldOutdatePictures(_) => Text::NarrationOutdatesPictures,
            NarrationError::OverBudget(_) => Text::BudgetReachedTitle,
            NarrationError::NoNarration => Text::NarrationMissing,
            NarrationError::RecordingUnreadable => Text::RecordingUnreadable,
            NarrationError::RecordingUnsupported => Text::RecordingUnsupported,
            NarrationError::RecordingEmpty => Text::RecordingEmpty,
            NarrationError::RecordingTooLarge => Text::RecordingTooLarge,
            NarrationError::AudioMissing => Text::NarrationAudioMissing,
            NarrationError::Playback(_) => Text::NarrationCannotPlay,
            NarrationError::Repository(_) => Text::NarrationNotLoaded,
        }
    }
}

/// Whether the user agreed to a new narration over scenes that hold
/// images or clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PicturesConsent {
    /// Start only when no picture goes out of date; else return what is
    /// at stake so the screen can ask.
    Ask,
    /// The user saw what goes out of date, as given here, and chose to
    /// go on. When something else is at stake by now, they are asked
    /// again.
    Confirmed(PicturesAtStake),
}

/// What a new narration does to the pictures the project's scenes hold.
/// They are timed on the current narration, so all of them go out of date
/// with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PicturesAtStake {
    pub pictures: PaidPictures,
    /// Whether the new narration reads the text the scenes were planned
    /// on: then the scenes can be fitted to it and keep every picture.
    /// Else they are planned again, and the pictures go.
    pub can_fit: bool,
}

/// Whether `job` makes the narration of `project`: generating it, or
/// importing a recording or a capture.
fn makes_narration_of(job: &Job, project: &str) -> bool {
    match job.kind() {
        JobKind::Narration => {
            NarrationPayload::parse(job.payload()).is_ok_and(|p| p.project == project)
        }
        JobKind::NarrationImport => {
            ImportPayload::parse(job.payload()).is_ok_and(|p| p.project == project)
        }
        JobKind::Capture => {
            CapturePayload::parse(job.payload()).is_ok_and(|p| p.project == project)
        }
        _ => false,
    }
}

/// A video project's narration panel.
#[derive(Debug, Clone, PartialEq)]
pub struct NarrationView {
    pub project: VideoProject,
    /// The text the next narration reads; `None` until a script exists.
    pub script: Option<ScriptText>,
    /// The current narration, if one was generated.
    pub narration: Option<Narration>,
    /// Whether the script changed since the narration read it.
    pub stale: bool,
    /// The project's latest narration job: generating, importing or
    /// capturing.
    pub job: Option<Job>,
    /// The capture whose speech the narration is, if it is one.
    pub capture: Option<Capture>,
    /// Who reads the next narration: the project's own persona, else the
    /// channel's default. A flagged one cannot read it yet.
    pub persona: Option<Persona>,
    /// What reading the current script would cost; `None` without one.
    pub estimate: Option<SpendEstimate>,
    /// For an ad: what its script states that no claim of its brief
    /// backs, or that the script was not checked as it reads now. Shown
    /// beside the estimate; it holds nothing back.
    pub claims: Option<crate::NarrationClaims>,
    /// For a video whose dossier has a confirmed entry: how many
    /// statements of its script the dossier check flags, or that the
    /// script was not checked as it reads now (#438). Shown beside the
    /// estimate; it holds nothing back.
    pub dossier: Option<crate::NarrationDossier>,
    /// How long the video runs as its script stands (#853); `None` without
    /// a script. Shown above the estimate when it is well outside what the
    /// video aims at; it holds nothing back.
    pub length: Option<crate::ScriptLength>,
    /// No check reads what the script states, for want of a confirmed
    /// entry in the dossier (#853). Said above the estimate; it holds
    /// nothing back.
    pub states_unread: bool,
    /// The capture's takes' analyses, in order; empty without a capture.
    pub analyses: Vec<crate::TakeAnalysisView>,
    /// The capture's takes' control videos, in order; empty without a
    /// capture.
    pub controls: Vec<crate::ControlVideoView>,
    /// The capture's performed clips work; `None` without a capture.
    pub performed: Option<crate::PerformedView>,
    /// What the video's style in use says about delivery (#383): its
    /// Narration section while that is switched on. Text to read beside
    /// the narrator; nothing of it is applied to a narrator or sent to
    /// the voice.
    pub delivery_notes: Option<String>,
    /// The review of the narration against its script (#795); `None`
    /// without a narration.
    pub check: Option<NarrationCheck>,
    /// Whether the estimates of making the narration again hold the review
    /// that follows it by itself.
    pub check_follows: bool,
}

/// Characters a narrator reads a second, read slowly: a Google voice's
/// audio is sized from it before it is read, so an estimate is never
/// under what the reading bills.
const SLOW_CHARS_PER_SECOND: u64 = 10;

/// The paid calls that read `text` aloud with `provider`'s voices (#575):
/// ElevenLabs bills the characters `model` reads; a Google voice bills its
/// text and audio tokens, then Gemini Transcribe the audio it hears.
pub(crate) fn narration_calls(
    provider: Provider,
    model: NarrationModel,
    characters: usize,
) -> Vec<PlannedCall> {
    match provider {
        Provider::Gemini => {
            let seconds = slow_reading(characters).as_secs();
            let style = bardo_ai::gemini_speech::style_line(GenerationPresets::default());
            let mut voice = PlannedCall::new(provider, CostPurpose::Narration, 1)
                .with_model(bardo_ai::gemini_speech::MODEL)
                .with_output_tokens(seconds * bardo_ai::gemini_speech::AUDIO_TOKENS_PER_SECOND);
            voice.prompt_chars = Some(characters + style.chars().count());
            vec![
                voice,
                PlannedCall::new(provider, CostPurpose::Narration, 1)
                    .with_model(bardo_ai::gemini_transcribe::MODEL)
                    .with_audio_seconds(seconds),
            ]
        }
        _ => {
            vec![
                PlannedCall::new(provider, CostPurpose::Narration, 1)
                    .with_model(model.code())
                    .with_characters(characters),
            ]
        }
    }
}

/// How long `characters` read aloud take, read slowly.
pub(crate) fn slow_reading(characters: usize) -> Duration {
    Duration::from_secs((characters as u64).div_ceil(SLOW_CHARS_PER_SECOND))
}

/// The name a voice provider goes by on screen and in messages.
pub fn voice_provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "Google",
        _ => "ElevenLabs",
    }
}

impl NarrationView {
    /// Characters the next narration sends to the provider, which is what
    /// it bills.
    pub fn characters(&self) -> usize {
        self.script
            .as_ref()
            .map_or(0, |text| text.as_str().chars().count())
    }
}

/// The narration job's payload: what to read, with which voice and
/// presets, and the narration's id (its files are named after it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct NarrationPayload {
    project: String,
    narration: String,
    voice_provider: String,
    voice_id: String,
    voice_name: String,
    /// The model an ElevenLabs voice is read with (#732). A job queued
    /// before there was a choice has none, and reads with Multilingual v2.
    #[serde(default)]
    model: String,
    stability: u8,
    similarity: u8,
    style: u8,
    speed: u8,
    text: String,
}

impl NarrationPayload {
    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a narration payload serializes")
    }

    fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload)
            .map_err(|e| JobFailure::unexpected(format!("invalid narration payload: {e}")))
    }

    fn project(&self) -> Result<VideoProjectId, JobFailure> {
        uuid::Uuid::parse_str(&self.project)
            .map(VideoProjectId::from)
            .map_err(unexpected)
    }

    fn narration(&self) -> Result<NarrationId, JobFailure> {
        uuid::Uuid::parse_str(&self.narration)
            .map(NarrationId::from)
            .map_err(unexpected)
    }

    fn voice(&self) -> Result<VoiceRef, JobFailure> {
        let provider: Provider = self.voice_provider.parse().map_err(unexpected)?;
        VoiceRef::new(provider, &self.voice_id, &self.voice_name).map_err(unexpected)
    }

    fn presets(&self) -> GenerationPresets {
        GenerationPresets {
            stability: self.stability,
            similarity: self.similarity,
            style: self.style,
            speed: self.speed,
        }
    }
}

/// What a narration job reads, from its payload.
struct Reading {
    project: VideoProjectId,
    id: NarrationId,
    text: ScriptText,
    voice: VoiceRef,
    model: NarrationModel,
    presets: GenerationPresets,
}

impl Reading {
    fn from_payload(payload: &NarrationPayload) -> Result<Self, JobFailure> {
        Ok(Self {
            project: payload.project()?,
            id: payload.narration()?,
            text: ScriptText::new(&payload.text).map_err(|e| unexpected(format!("{e:?}")))?,
            voice: payload.voice()?,
            model: NarrationModel::from_code(&payload.model),
            presets: payload.presets(),
        })
    }
}

/// One finished part, saved next to its audio until the parts are joined.
#[derive(Debug, Serialize, Deserialize)]
struct PartRecord {
    model: String,
    /// Characters of the text the part read: what ElevenLabs bills.
    billed_characters: u64,
    /// Character timings: text, start and end in microseconds.
    chars: Vec<(String, u64, u64)>,
    /// What was heard in the part, for a voice that is heard back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heard: Option<HeardRecord>,
}

/// The words heard in a part, in its own time, and who heard them.
#[derive(Debug, Serialize, Deserialize)]
struct HeardRecord {
    model: String,
    words: Vec<(String, u64, u64)>,
}

impl PartRecord {
    fn new(
        model: String,
        billed_characters: u64,
        alignment: &Alignment,
        heard: Option<HeardRecord>,
    ) -> Self {
        let micros = |d: Duration| u64::try_from(d.as_micros()).unwrap_or(u64::MAX);
        Self {
            model,
            billed_characters,
            chars: alignment
                .chars
                .iter()
                .map(|c| (c.text.clone(), micros(c.start), micros(c.end)))
                .collect(),
            heard,
        }
    }

    fn alignment(&self) -> Alignment {
        Alignment {
            chars: self
                .chars
                .iter()
                .map(|(text, start, end)| CharTiming {
                    text: text.clone(),
                    start: Duration::from_micros(*start),
                    end: Duration::from_micros(*end),
                })
                .collect(),
        }
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// The narration's audio file in the project folder.
pub(crate) fn audio_file(narration: NarrationId) -> String {
    format!("narration-{narration}.mp3")
}

/// The audio of part `index` of what is read into `file`, and its record.
fn part_audio(file: &str, index: usize) -> String {
    format!("{}.part{:03}.mp3", stem(file), index + 1)
}

fn part_record(file: &str, index: usize) -> String {
    format!("{}.part{:03}.json", stem(file), index + 1)
}

fn stem(file: &str) -> &str {
    file.strip_suffix(".mp3").unwrap_or(file)
}

/// A text to read aloud into a file of a video.
pub(crate) struct ToRead<'a> {
    pub project: VideoProjectId,
    /// The file it is read into; its parts are named after it.
    pub file: &'a str,
    pub text: &'a str,
    pub voice: &'a VoiceRef,
    pub model: NarrationModel,
    pub presets: GenerationPresets,
}

/// A text read aloud, in its file.
pub(crate) struct ReadAloud {
    pub duration: Duration,
    /// Its words, timed in the file.
    pub words: WordTimings,
    /// The model that read it.
    pub model: String,
    pub billed_characters: u64,
    /// What was heard in it, for a voice that is heard back.
    pub heard: Option<HeardNarration>,
}

/// Reads texts aloud: the narration of a video (#31), and what a narrator
/// says around a highlight (#715). Each part is kept as soon as it is paid
/// for, so what runs again reads only the rest.
pub(crate) struct Reader<'a> {
    pub owner: ProfileId,
    pub files: &'a dyn ProjectFiles,
    pub speech: &'a crate::speakers::Speakers,
    pub secrets: &'a dyn SecretStore,
    pub costs: &'a CostBook,
}

/// Runs narration jobs.
pub(crate) struct NarrationHandler {
    pub(crate) owner: ProfileId,
    pub(crate) narrations: Arc<dyn NarrationRepository>,
    pub(crate) captures: Arc<dyn CaptureRepository>,
    pub(crate) staging: Arc<dyn bardo_domain::StagingRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) speech: crate::speakers::Speakers,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for NarrationHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        self.narrate(payload, cx.id(), Some(cx))
    }
}

impl NarrationHandler {
    /// Reads the text `job` asks for and saves the narration. Without a
    /// context (tests replaying a job) nothing reports progress or stops it.
    pub(crate) fn narrate(
        &self,
        payload: &str,
        job: JobId,
        cx: Option<&mut JobContext>,
    ) -> Result<(), JobFailure> {
        let reading = Reading::from_payload(&NarrationPayload::parse(payload)?)?;
        let (project, id) = (reading.project, reading.id);
        // An earlier attempt may have saved the narration and stopped
        // before the queue recorded it as done, or before it forgot the
        // capture it replaced.
        if let Some(saved) = self
            .narrations
            .narration(project)
            .map_err(unexpected)?
            .filter(|saved| saved.job == Some(job))
        {
            return crate::captures::forget_capture(
                &*self.captures,
                &*self.staging,
                &*self.files,
                project,
                saved.id,
            )
            .map_err(unexpected);
        }
        let file = audio_file(id);
        let reader = Reader {
            owner: self.owner,
            files: &*self.files,
            speech: &self.speech,
            secrets: &*self.secrets,
            costs: &self.costs,
        };
        let to_read = ToRead {
            project,
            file: &file,
            text: reading.text.as_str(),
            voice: &reading.voice,
            model: reading.model,
            presets: reading.presets,
        };
        let Some(read) = reader.read(&to_read, job, cx)? else {
            return Ok(());
        };
        let narration = Narration {
            id,
            project,
            owner: self.owner,
            source: NarrationSource::Generated {
                voice: reading.voice,
                presets: reading.presets,
                model: read.model,
                billed_characters: read.billed_characters,
            },
            text: reading.text,
            audio_file: file,
            duration: read.duration,
            words: read.words,
            generated_at: bardo_domain::now(),
            job: Some(job),
        };
        // Its review compares these with the script, and pays for nothing.
        // Without them it hears the narration again, so losing them fails
        // nothing.
        if let Some(heard) = &read.heard
            && let Err(failure) = keep_heard(&*self.files, project, &narration.audio_file, heard)
        {
            tracing::warn!(detail = %failure.detail, "could not keep what was heard");
        }
        let previous = self.narrations.narration(project).map_err(unexpected)?;
        self.narrations
            .save_narration(&narration)
            .map_err(unexpected)?;
        crate::captures::forget_capture(
            &*self.captures,
            &*self.staging,
            &*self.files,
            project,
            narration.id,
        )
        .map_err(unexpected)?;
        // Leftovers only cost disk space: a file that will not go (open in
        // a player) stays rather than failing a finished narration.
        reader.clear_parts(project, &narration.audio_file);
        if let Some(previous) = previous.filter(|p| p.audio_file != narration.audio_file) {
            crate::proxies::remove_media(self.files.as_ref(), project, &previous.audio_file);
        }
        Ok(())
    }
}

/// How many of the calls that read a one-part text into `file` are paid for
/// already, by what an earlier attempt left there.
pub(crate) fn calls_made(
    files: &dyn ProjectFiles,
    project: VideoProjectId,
    file: &str,
    provider: Provider,
) -> usize {
    if !files.exists(project, &part_audio(file, 0)) {
        0
    } else if files.exists(project, &part_record(file, 0)) {
        usize::MAX
    } else {
        // Read, and not heard yet: only a Google voice is.
        usize::from(provider == Provider::Gemini)
    }
}

impl Reader<'_> {
    fn key(&self, provider: Provider) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, provider)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {provider} key is saved"),
                )
            })
    }

    /// The part saved by an earlier attempt, if it was saved whole (its
    /// record is written after its audio).
    fn saved_part(&self, asked: &ToRead<'_>, index: usize) -> bool {
        self.files
            .exists(asked.project, &part_record(asked.file, index))
            && self
                .files
                .exists(asked.project, &part_audio(asked.file, index))
    }

    /// Reads `asked` into its file, for `job`; `None` when it was told to
    /// stop on the way. The parts stay until [`Reader::clear_parts`], once
    /// what was read is saved.
    pub(crate) fn read(
        &self,
        asked: &ToRead<'_>,
        job: JobId,
        mut cx: Option<&mut JobContext>,
    ) -> Result<Option<ReadAloud>, JobFailure> {
        let (project, text) = (asked.project, asked.text);
        let provider = asked.voice.provider();
        let speaker = self.speech.of(provider).ok_or_else(|| {
            JobFailure::new(
                JobFailureKind::NotAllowed,
                format!(
                    "Bardo reads with no {} voices",
                    voice_provider_name(provider)
                ),
            )
        })?;
        let parts = split_for_speech(text, speaker.max_chars());
        let piece = |index: usize| parts.get(index).map(|range| text[range.clone()].to_owned());

        let mut key = None;
        for index in 0..parts.len() {
            if self.saved_part(asked, index) {
                continue;
            }
            if cx.as_ref().is_some_and(|cx| cx.should_stop()) {
                return Ok(None);
            }
            let key = match &key {
                Some(key) => key,
                None => key.insert(self.key(provider)?),
            };
            let request = SpeechRequest {
                voice: asked.voice.clone(),
                model: asked.model,
                presets: asked.presets,
                text: piece(index).unwrap_or_default(),
                previous_text: index.checked_sub(1).and_then(piece),
                next_text: piece(index + 1),
            };
            let calls = narration_calls(provider, asked.model, request.text.chars().count());
            let fail = |call: &PlannedCall, failure: ProviderFailure| {
                // A reading that was lost or cannot be used may still have
                // been billed, by its characters or tokens.
                self.costs
                    .record_failed_for_project(&failure, call, Some(job), project);
                JobFailure::new(
                    failure.kind.into(),
                    format!("{}: {}", voice_provider_name(provider), failure.detail),
                )
            };
            let record_use = |billed: &BilledUse| {
                self.costs.record_for_project(
                    PaidCall {
                        provider,
                        model: &billed.model,
                        purpose: CostPurpose::Narration,
                        usage: billed.usage,
                        job: Some(job),
                        reported: None,
                    },
                    project,
                )
            };
            let (model, read, alignment, audio, heard) = match &speaker {
                Speaker::Whole(speaker) => {
                    let speech = {
                        let _paying = self.costs.paying_for_project(job, &calls[0], project)?;
                        speaker
                            .synthesize(key, &request)
                            .map_err(|failure| fail(&calls[0], failure))
                    }?;
                    speech.billed.iter().for_each(record_use);
                    // What ElevenLabs billed in characters.
                    let read = match speech
                        .billed
                        .iter()
                        .map(|b| b.usage.characters)
                        .sum::<u64>()
                    {
                        0 => request.text.chars().count() as u64,
                        billed => billed,
                    };
                    (
                        speech.model,
                        read,
                        speech.alignment,
                        Some(speech.audio),
                        None,
                    )
                }
                Speaker::Heard(speaker) => {
                    // Two paid calls, each under its own note. The reading
                    // is kept before it is heard, so an attempt that runs
                    // again after the hearing failed only hears it again.
                    let audio_file = part_audio(asked.file, index);
                    let audio = if self.files.exists(project, &audio_file) {
                        self.files.read(project, &audio_file).map_err(unexpected)?
                    } else {
                        let (audio, voiced) = {
                            let _paying = self.costs.paying_for_project(job, &calls[0], project)?;
                            speaker
                                .read(key, &request)
                                .map_err(|failure| fail(&calls[0], failure))
                        }?;
                        record_use(&voiced);
                        self.files
                            .write(project, &audio_file, &audio)
                            .map_err(unexpected)?;
                        audio
                    };
                    let (alignment, listened, transcript) = {
                        let _paying = self.costs.paying_for_project(job, &calls[1], project)?;
                        speaker
                            .hear(key, &request.text, &audio)
                            .map_err(|failure| fail(&calls[1], failure))
                    }?;
                    record_use(&listened);
                    let model = bardo_ai::gemini_speech::MODEL.to_owned();
                    // Google bills tokens; the part's characters stand for them.
                    let read = request.text.chars().count() as u64;
                    let heard = HeardRecord {
                        model: listened.model,
                        words: kept_words(&transcript.words),
                    };
                    (model, read, alignment, None, Some(heard))
                }
            };
            let record = PartRecord::new(model, read, &alignment, heard);
            let record = serde_json::to_vec(&record).map_err(unexpected)?;
            if let Some(audio) = audio {
                self.files
                    .write(project, &part_audio(asked.file, index), &audio)
                    .map_err(unexpected)?;
            }
            self.files
                .write(project, &part_record(asked.file, index), &record)
                .map_err(unexpected)?;
            // Joining is quick; the parts are most of the work.
            if let Some(cx) = cx.as_mut() {
                let permille = (index + 1) * 950 / parts.len();
                cx.save_checkpoint(
                    format!("{} of {} parts", index + 1, parts.len()),
                    Progress::from_permille(permille as u16),
                )
                .map_err(unexpected)?;
            }
        }
        self.join(asked, parts.len()).map(Some)
    }

    /// Removes the parts read into `file`. Leftovers only cost disk space:
    /// one that will not go (open in a player) stays.
    pub(crate) fn clear_parts(&self, project: VideoProjectId, file: &str) {
        for index in 0.. {
            let (audio, record) = (part_audio(file, index), part_record(file, index));
            if !self.files.exists(project, &audio) && !self.files.exists(project, &record) {
                break;
            }
            let _ = self.files.remove(project, &audio);
            let _ = self.files.remove(project, &record);
        }
    }

    /// Joins the saved parts into the file and maps their timings onto the
    /// text's words.
    fn join(&self, asked: &ToRead<'_>, parts: usize) -> Result<ReadAloud, JobFailure> {
        let project = asked.project;
        let mut audio = Vec::with_capacity(parts);
        let mut records = Vec::with_capacity(parts);
        for index in 0..parts {
            audio.push(
                self.files
                    .read(project, &part_audio(asked.file, index))
                    .map_err(unexpected)?,
            );
            let record = self
                .files
                .read(project, &part_record(asked.file, index))
                .map_err(unexpected)?;
            records.push(serde_json::from_slice::<PartRecord>(&record).map_err(unexpected)?);
        }
        let slices: Vec<&[u8]> = audio.iter().map(Vec::as_slice).collect();
        let joined = mp3::join(&slices).map_err(|error| {
            JobFailure::new(
                JobFailureKind::UnexpectedAnswer,
                format!(
                    "{}: the audio is not usable ({error})",
                    voice_provider_name(asked.voice.provider())
                ),
            )
        })?;
        let mut alignment = Alignment::default();
        for (record, start) in records.iter().zip(&joined.starts) {
            alignment.append(&record.alignment(), *start);
        }
        let words = WordTimings::from_alignment(asked.text, &alignment);
        self.files
            .write(project, asked.file, &joined.bytes)
            .map_err(unexpected)?;
        // Each part ends where the next starts. One read before its words
        // were kept leaves the whole to be heard again.
        let ends = joined
            .starts
            .iter()
            .skip(1)
            .copied()
            .chain([joined.duration]);
        let heard: Option<Vec<HeardPart>> = records
            .iter()
            .zip(joined.starts.iter().copied().zip(ends))
            .map(|(record, (start, end))| {
                record.heard.as_ref().map(|heard| HeardPart {
                    end,
                    words: words_from(&heard.words, start),
                    model: heard.model.clone(),
                })
            })
            .collect();
        Ok(ReadAloud {
            heard: heard.map(|parts| HeardNarration { parts }),
            duration: joined.duration,
            words,
            model: records
                .first()
                .map(|record| record.model.clone())
                .unwrap_or_default(),
            billed_characters: records.iter().map(|r| r.billed_characters).sum(),
        })
    }
}

/// How much of what comes before is heard first.
const LEAD_IN: Duration = Duration::from_secs(1);

/// How far from its end the last place to go is: a file has nothing to
/// decode at the end itself.
const LAST_MOMENT: Duration = Duration::from_millis(100);

/// A narration loaded for playback, with the word being spoken. Lives with
/// the view that plays it; not shared between threads.
pub struct NarrationPlayer {
    narration: Narration,
    playback: Box<dyn Playback>,
}

impl NarrationPlayer {
    /// The narration being played.
    pub fn narration(&self) -> &Narration {
        &self.narration
    }

    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// Plays when paused, pauses when playing.
    pub fn toggle(&mut self) -> Result<(), NarrationError> {
        if self.playback.is_playing() {
            self.playback.pause();
            Ok(())
        } else {
            Ok(self.playback.play()?)
        }
    }

    pub fn pause(&mut self) {
        self.playback.pause();
    }

    /// Where playback is, never past the end.
    pub fn position(&self) -> Duration {
        self.playback.position().min(self.narration.duration)
    }

    pub fn duration(&self) -> Duration {
        self.narration.duration
    }

    /// The index of the word being spoken (in `Narration::words`), which
    /// the screen highlights.
    pub fn current_word(&self) -> Option<usize> {
        self.narration.words.word_at(self.position())
    }

    /// Moves playback to `at`, or to the last moment when it is past it.
    pub fn seek(&mut self, at: Duration) -> Result<(), NarrationError> {
        let last = self.narration.duration.saturating_sub(LAST_MOMENT);
        Ok(self.playback.seek(at.min(last))?)
    }

    /// Moves playback to where word `index` starts.
    pub fn seek_to_word(&mut self, index: usize) -> Result<(), NarrationError> {
        let Some(word) = self.narration.words.as_slice().get(index) else {
            return Ok(());
        };
        let start = word.start;
        self.seek(start)
    }

    /// Plays from `at`, or a moment before, so that what is there is heard
    /// coming.
    pub fn play_at(&mut self, at: Duration) -> Result<(), NarrationError> {
        self.seek(at.saturating_sub(LEAD_IN))?;
        Ok(self.playback.play()?)
    }
}

impl Bardo {
    pub(crate) fn narration_project(
        &self,
        id: VideoProjectId,
    ) -> Result<VideoProject, NarrationError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(NarrationError::ProjectNotFound)
    }

    /// The project's latest job that makes its narration: generating it or
    /// importing a recording.
    pub(crate) fn latest_narration_job(&self, project: VideoProjectId) -> Option<Job> {
        let project = project.to_string();
        self.jobs()
            .into_iter()
            .rev()
            .find(|job| makes_narration_of(job, &project))
    }

    /// Whether a narration of the project is being generated or imported;
    /// one at a time. Any such job counts, not only the latest: an older
    /// one run again from the Jobs panel makes a narration too.
    pub(crate) fn narration_busy(&self, project: VideoProjectId) -> bool {
        let project = project.to_string();
        self.jobs()
            .iter()
            .any(|job| job.state().is_active() && makes_narration_of(job, &project))
    }

    /// What the screen must ask before a new narration reading `text`:
    /// the pictures at stake, unless the user agreed to exactly those.
    /// What they agreed to is checked again, since more may have been made
    /// or the script may have changed since they were asked.
    pub(crate) fn pictures_to_ask(
        &self,
        project: VideoProjectId,
        text: &str,
        pictures: PicturesConsent,
    ) -> Result<Option<PicturesAtStake>, RepositoryError> {
        let stake = self.pictures_at_stake(project, text)?;
        Ok(match pictures {
            PicturesConsent::Confirmed(seen) if Some(seen) == stake => None,
            _ => stake,
        })
    }

    /// The pictures a new narration reading `text` would put out of date:
    /// those of scenes that are on the current narration, or that can
    /// still be fitted to it. `None` when nothing is at stake: no picture
    /// yet, scenes a narration already left behind for good, or a
    /// version's carried scenes, which are placed on whatever narration
    /// the version gets.
    pub(crate) fn pictures_at_stake(
        &self,
        project: VideoProjectId,
        text: &str,
    ) -> Result<Option<PicturesAtStake>, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(None);
        };
        let pictures = plan.paid_pictures();
        if pictures.is_empty() {
            return Ok(None);
        }
        let Some(narration) = self.narrations.narration(project)? else {
            return Ok(None);
        };
        if self
            .localizations
            .localization(project)?
            .is_some_and(|localization| localization.carries(&plan))
        {
            return Ok(None);
        }
        let usable = !plan.is_stale(Some(&narration)) || plan.reads(narration.text.as_str());
        Ok(usable.then(|| PicturesAtStake {
            pictures,
            can_fit: plan.reads(text),
        }))
    }

    /// What stops a new narration of the project for now: one being made,
    /// a take being performed, or scenes being planned, drawn or animated
    /// on the current one (their work would be out of date at once).
    pub(crate) fn narration_held(&self, project: VideoProjectId) -> Option<NarrationError> {
        if self.narration_busy(project) || self.takes_busy(project) {
            Some(NarrationError::Busy)
        } else if self.scenes_busy(project) || self.clips_busy(project) {
            Some(NarrationError::ScenesBusy)
        } else {
            None
        }
    }

    /// The persona that reads the project's narration: its own, else the
    /// channel's default.
    pub(crate) fn narrator(
        &self,
        project: &VideoProject,
    ) -> Result<Option<Persona>, RepositoryError> {
        let channel_default = self
            .video_details(project)?
            .and_then(|details| details.default_persona());
        let Some(id) = project.narrator(channel_default) else {
            return Ok(None);
        };
        Ok(self
            .personas
            .get(id)?
            .filter(|persona| persona.owner == self.profile.id))
    }

    /// The calls that read `characters` of `project`'s script with
    /// `persona`'s voice, ElevenLabs' without one, and the review that
    /// follows by itself.
    pub(crate) fn narration_calls_by(
        &self,
        project: &VideoProject,
        persona: Option<&Persona>,
        characters: usize,
    ) -> Result<Vec<PlannedCall>, RepositoryError> {
        let provider = persona.map_or(Provider::ElevenLabs, |persona| {
            persona.details.voice().provider()
        });
        let mut calls = narration_calls(provider, self.profile.narration_model, characters);
        calls.extend(self.narration_review_ahead(
            project,
            Some(provider),
            slow_reading(characters),
        )?);
        Ok(calls)
    }

    /// The project's narration panel.
    pub fn narration(&self, project: VideoProjectId) -> Result<NarrationView, NarrationError> {
        let project = self.narration_project(project)?;
        let script: Option<Script> = self.scripts.script(project.id)?;
        let narration = self.narrations.narration(project.id)?;
        let stale = match (&narration, &script) {
            (Some(narration), Some(script)) => narration.is_stale(script),
            _ => false,
        };
        let persona = self.narrator(&project)?;
        let estimate = match &script {
            Some(script) => Some(self.estimate(&self.narration_calls_by(
                &project,
                persona.as_ref(),
                script.text().as_str().chars().count(),
            )?)?),
            None => None,
        };
        let capture = self.capture_of(narration.as_ref(), project.id)?;
        let (analyses, controls, performed) = match &capture {
            Some(capture) => {
                let controls = self.control_views(capture)?;
                // The narration panel stays usable without it.
                let performed = self
                    .performed_view(capture, &controls)
                    .inspect_err(|error| {
                        tracing::warn!(%error, "the performed clips could not be read");
                    })
                    .ok();
                (self.analysis_views(capture)?, controls, performed)
            }
            None => (Vec::new(), Vec::new(), None),
        };
        Ok(NarrationView {
            check: match &narration {
                Some(narration) => Some(self.narration_check(&project, narration)?),
                None => None,
            },
            check_follows: self.follows(&project, ReviewKind::Narration)?,
            analyses,
            controls,
            performed,
            capture,
            estimate,
            claims: self.narration_claims(&project, script.as_ref())?,
            dossier: self.narration_dossier(&project, script.as_ref())?,
            length: match &script {
                Some(script) => Some(self.length_ahead(&project, script, narration.as_ref())?),
                None => None,
            },
            states_unread: script.is_some() && self.states_unread(&project)?,
            script: script.map(|script| script.text().clone()),
            narration,
            stale,
            job: self.latest_narration_job(project.id),
            persona,
            delivery_notes: self.style_section(&project, bardo_domain::StyleSection::Narration)?,
            project,
        })
    }

    /// Starts a job in which the project's persona reads its current
    /// script. The new narration replaces the current
    /// one once it is complete, which puts the scenes' images and clips
    /// out of date: when there are any, it needs `pictures`. Past the
    /// voice provider's budget it needs `consent`.
    pub fn generate_narration(
        &self,
        project: VideoProjectId,
        pictures: PicturesConsent,
        consent: BudgetConsent,
    ) -> Result<JobId, NarrationError> {
        let project = self.narration_project(project)?;
        let script = self
            .scripts
            .script(project.id)?
            .ok_or(NarrationError::NoScript)?;
        let persona = self.narrator(&project)?.ok_or(NarrationError::NoPersona)?;
        if let Some(flag) = persona.voice_flag {
            return Err(NarrationError::VoiceFlagged(flag));
        }
        if let Some(held) = self.narration_held(project.id) {
            return Err(held);
        }
        let provider = persona.details.voice().provider();
        if self.work_key_state(provider) == KeyState::NotSet {
            return Err(NarrationError::MissingKey(provider));
        }
        if let Some(stake) = self.pictures_to_ask(project.id, script.text().as_str(), pictures)? {
            return Err(NarrationError::WouldOutdatePictures(stake));
        }
        if let Err(estimate) = self.check_video_budget(
            project.id,
            &self.narration_calls_by(
                &project,
                Some(&persona),
                script.text().as_str().chars().count(),
            )?,
            consent,
        )? {
            return Err(NarrationError::OverBudget(estimate.at_its_most()));
        }
        let voice = persona.details.voice();
        let presets = persona.details.presets();
        let payload = NarrationPayload {
            project: project.id.to_string(),
            narration: NarrationId::new().to_string(),
            voice_provider: voice.provider().code().to_owned(),
            voice_id: voice.id().to_owned(),
            voice_name: voice.name().to_owned(),
            model: self.profile.narration_model.code().to_owned(),
            stability: presets.stability,
            similarity: presets.similarity,
            style: presets.style,
            speed: presets.speed,
            text: script.text().as_str().to_owned(),
        };
        let job = Job::new(self.profile.id, JobKind::Narration, payload.to_json());
        self.note_due_review(&project, ReviewKind::Narration, job.id(), consent)?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// Loads the project's narration for playback, paused at the start.
    pub fn play_narration(
        &self,
        project: VideoProjectId,
    ) -> Result<NarrationPlayer, NarrationError> {
        let project = self.narration_project(project)?;
        let narration = self
            .narrations
            .narration(project.id)?
            .ok_or(NarrationError::NoNarration)?;
        if !self.files.exists(project.id, &narration.audio_file) {
            return Err(NarrationError::AudioMissing);
        }
        let playback = self
            .audio
            .open(&self.files.path(project.id, &narration.audio_file))?;
        Ok(NarrationPlayer {
            narration,
            playback,
        })
    }
}

/// Plays nothing; a test moves the position by hand.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use bardo_media::{AudioOutput, PcmStream, Playback, PlaybackError, StreamPlayback};

    /// The last stream played, as the test sees it.
    #[derive(Debug)]
    pub(crate) struct FakeStreamState {
        pub(crate) position: Duration,
        pub(crate) playing: bool,
        pub(crate) buffered: bool,
        pub(crate) ended: bool,
        /// How many streams were played.
        pub(crate) streams: u32,
    }

    impl Default for FakeStreamState {
        fn default() -> Self {
            Self {
                position: Duration::ZERO,
                playing: false,
                buffered: true,
                ended: false,
                streams: 0,
            }
        }
    }

    struct FakeStream(Arc<Mutex<FakeStreamState>>);

    impl StreamPlayback for FakeStream {
        fn play(&mut self) {
            self.0.lock().unwrap().playing = true;
        }

        fn pause(&mut self) {
            self.0.lock().unwrap().playing = false;
        }

        fn is_paused(&self) -> bool {
            !self.0.lock().unwrap().playing
        }

        fn is_buffered(&self) -> bool {
            self.0.lock().unwrap().buffered
        }

        fn position(&self) -> Duration {
            self.0.lock().unwrap().position
        }

        fn has_ended(&self) -> bool {
            self.0.lock().unwrap().ended
        }
    }

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.0.lock().unwrap().playing = false;
        }
    }

    #[derive(Debug, Default)]
    pub(crate) struct FakePlaybackState {
        pub(crate) position: Duration,
        pub(crate) playing: bool,
    }

    /// Opens every path; remembers which, and shares the state of the last
    /// playback with the test.
    #[derive(Default)]
    pub(crate) struct FakeAudioOutput {
        pub(crate) opened: Mutex<Vec<PathBuf>>,
        pub(crate) state: Arc<Mutex<FakePlaybackState>>,
        pub(crate) failure: Mutex<Option<PlaybackError>>,
        pub(crate) stream: Arc<Mutex<FakeStreamState>>,
    }

    impl FakeAudioOutput {
        pub(crate) fn set_position(&self, position: Duration) {
            self.state.lock().unwrap().position = position;
        }
    }

    struct FakePlayback(Arc<Mutex<FakePlaybackState>>);

    impl Playback for FakePlayback {
        fn play(&mut self) -> Result<(), PlaybackError> {
            self.0.lock().unwrap().playing = true;
            Ok(())
        }

        fn pause(&mut self) {
            self.0.lock().unwrap().playing = false;
        }

        fn is_playing(&self) -> bool {
            self.0.lock().unwrap().playing
        }

        fn seek(&mut self, position: Duration) -> Result<(), PlaybackError> {
            self.0.lock().unwrap().position = position;
            Ok(())
        }

        fn position(&self) -> Duration {
            self.0.lock().unwrap().position
        }
    }

    impl AudioOutput for FakeAudioOutput {
        fn open(&self, path: &Path) -> Result<Box<dyn Playback>, PlaybackError> {
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            self.opened.lock().unwrap().push(path.to_owned());
            *self.state.lock().unwrap() = FakePlaybackState::default();
            Ok(Box::new(FakePlayback(Arc::clone(&self.state))))
        }

        fn stream(&self, _stream: PcmStream) -> Result<Box<dyn StreamPlayback>, PlaybackError> {
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let mut state = self.stream.lock().unwrap();
            let streams = state.streams + 1;
            let buffered = state.buffered;
            *state = FakeStreamState {
                streams,
                buffered,
                ..FakeStreamState::default()
            };
            Ok(Box::new(FakeStream(Arc::clone(&self.stream))))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Instant;
    use std::time::SystemTime;

    use bardo_domain::{
        ChannelDraft, ContentLanguage, Country, JobState, ProviderFailure, ProviderFailureKind,
        spoken_words,
    };
    use bardo_storage::{Database, LocalProjectFiles, MemoryProjectFiles, MemorySecretStore};

    use super::testing::FakeAudioOutput;
    use super::*;
    use crate::captures::testing::{FakeTranscriber, FakeVoiceChanger, FakeVoiceIsolator};
    use crate::narration_import::testing::FakeAligner;
    use crate::testing::{
        FakeDecisionEngine, FakeKeyChecker, FakeMarketData, FakeSpeech, FakeTextGenerator,
        PART_AUDIO,
    };
    use crate::{JobSettings, Providers, Repositories};

    const CLAUDE_KEY: &str = "sk-ant-api03-test-key-0001";
    pub(crate) const ELEVENLABS_KEY: &str = "sk_test_elevenlabs_key_0001";
    const PATIENCE: Duration = Duration::from_secs(10);
    pub(crate) const SCRIPT: &str = "Era uma vez, em 1969, uma sonda. Ela partiu — e nunca voltou.";

    pub(crate) struct Harness {
        pub(crate) db: Arc<Database>,
        pub(crate) files: Arc<dyn ProjectFiles>,
        pub(crate) speech: Arc<FakeSpeech>,
        pub(crate) aligner: Arc<FakeAligner>,
        pub(crate) text: Arc<FakeTextGenerator>,
        pub(crate) audio: Arc<FakeAudioOutput>,
        pub(crate) secrets: Arc<MemorySecretStore>,
        pub(crate) media: Arc<crate::editor::testing::FakeMedia>,
        pub(crate) transcriber: Arc<FakeTranscriber>,
        /// Gemini Transcribe's stand-in (#574).
        pub(crate) google_transcriber: Arc<FakeTranscriber>,
        /// Gemini's voices' stand-in (#575).
        pub(crate) reader: Arc<crate::testing::FakeReader>,
        pub(crate) voice_changer: Arc<FakeVoiceChanger>,
        pub(crate) voice_isolator: Arc<FakeVoiceIsolator>,
        pub(crate) dubber: Arc<crate::highlight_voices::testing::FakeDubber>,
        pub(crate) vision: Arc<crate::take_analysis::testing::FakeVision>,
        pub(crate) takes: Arc<crate::testing::FakeTakes>,
        pub(crate) modelark: Arc<crate::testing::FakeModelArk>,
        pub(crate) kling: Arc<crate::testing::FakeKling>,
    }

    impl Harness {
        pub(crate) fn new() -> Self {
            Self::with_files(Arc::new(MemoryProjectFiles::default()))
        }

        pub(crate) fn with_files(files: Arc<dyn ProjectFiles>) -> Self {
            Self {
                db: Arc::new(Database::open_in_memory().unwrap()),
                files,
                speech: Arc::default(),
                aligner: Arc::default(),
                text: Arc::default(),
                audio: Arc::default(),
                secrets: Arc::default(),
                media: Arc::default(),
                transcriber: Arc::default(),
                google_transcriber: Arc::new(FakeTranscriber::google()),
                reader: Arc::default(),
                voice_changer: Arc::default(),
                voice_isolator: Arc::default(),
                dubber: Arc::default(),
                vision: Arc::default(),
                takes: Arc::default(),
                modelark: Arc::default(),
                kling: Arc::default(),
            }
        }

        pub(crate) fn start(&self) -> Bardo {
            self.text.answers.lock().unwrap().push(SCRIPT.to_owned());
            let providers = Providers {
                key_checker: Arc::new(FakeKeyChecker::default()),
                market_data: Arc::new(FakeMarketData::default()),
                video_stats: Arc::new(crate::testing::FakeVideoStats::default()),
                text: Arc::clone(&self.text) as _,
                researcher: Arc::new(crate::product_sheets::testing::FakeResearcher::default()),
                others: Default::default(),
                analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::default()),
                openai_analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::openai()),
                decisions: vec![Arc::new(FakeDecisionEngine::default())],
                voices: crate::testing::FakeVoiceLibrary::both(),
                reader: Arc::clone(&self.reader) as _,
                speech: Arc::clone(&self.speech) as _,
                previews: Arc::new(crate::testing::NoPreviews),
                aligner: Arc::clone(&self.aligner) as _,
                transcribers: vec![
                    Arc::clone(&self.transcriber) as _,
                    Arc::clone(&self.google_transcriber) as _,
                ],
                voice_changer: Arc::clone(&self.voice_changer) as _,
                voice_isolator: Arc::clone(&self.voice_isolator) as _,
                dubber: Arc::clone(&self.dubber) as _,
                vision: Arc::clone(&self.vision) as _,
                cutter: Arc::new(crate::product_cutouts::testing::FakeCutter::default()),
                images: Arc::new(crate::testing::FakeImages::default()),
                music: crate::testing::FakeMusic::both(),
                clips: vec![Arc::new(crate::testing::FakeClips::default())],
                takes: vec![
                    Arc::clone(&self.takes) as _,
                    Arc::clone(&self.modelark) as _,
                    Arc::clone(&self.kling) as _,
                ],
                audio: Arc::clone(&self.audio) as _,
                media: Arc::clone(&self.media) as _,
                sign_ins: Vec::new(),
                plans: Vec::new(),
                claude_code: Arc::new(crate::claude_plan::testing::FakeClaudeCode::default()),
                antigravity: Arc::new(crate::google_plan::testing::FakeAntigravity::default()),
                consent: Arc::new(crate::connections::testing::NoConsent),
                filming: crate::custom_scenes::testing::room(&Arc::default()),
                blender: crate::BlenderRoom::none(),
                elevation: crate::three_d::testing::no_tiles(),
                uploaders: Vec::new(),
                analytics: Vec::new(),
                post_insights: Vec::new(),
                releases: Arc::new(crate::updates::testing::FakeReleases::default()),
                credit_lookup: Arc::new(crate::source_videos::testing::FakeLookup::default()),
                banks: Vec::new(),
                custom_banks: crate::custom_banks::testing::none(),
            };
            let mut app = Bardo::start_with(
                Repositories::shared_with_files(
                    Arc::clone(&self.db),
                    Arc::clone(&self.secrets) as _,
                    Arc::clone(&self.files),
                ),
                providers,
                Some("en-US"),
                JobSettings {
                    retry: bardo_domain::RetryPolicy {
                        max_attempts: 2,
                        first_delay: Duration::from_millis(20),
                        max_delay: Duration::from_millis(20),
                    },
                    ..JobSettings::default()
                },
            )
            .unwrap();
            app.save_provider_key(Provider::Claude, CLAUDE_KEY).unwrap();
            app.save_provider_key(Provider::ElevenLabs, ELEVENLABS_KEY)
                .unwrap();
            app
        }

        /// The fake reads `max_chars` characters per request.
        fn parts_of(&self, max_chars: usize) {
            *self.speech.max_chars.lock().unwrap() = max_chars;
        }
    }

    pub(crate) fn wait_done(app: &Bardo, id: JobId) -> Job {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(job) = app
                .jobs()
                .into_iter()
                .find(|j| j.id() == id && !j.state().is_active())
            {
                return job;
            }
            assert!(Instant::now() < deadline, "job {id} never finished");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A channel whose default persona is the documentary narrator, and a
    /// project with a generated script.
    pub(crate) fn project(app: &Bardo) -> VideoProject {
        let project = project_without_persona(app, "Space Archives");
        let persona = documentary_narrator(app);
        let channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                default_persona: Some(persona.id),
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();
        project
    }

    pub(crate) fn documentary_narrator(app: &Bardo) -> Persona {
        app.personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap()
    }

    pub(crate) fn project_without_persona(app: &Bardo, channel: &str) -> VideoProject {
        let channel = app
            .create_channel(ChannelDraft {
                name: channel.into(),
                niche: "space history".into(),
                language: ContentLanguage::Portuguese,
                country: Country::Brazil,
                ..ChannelDraft::default()
            })
            .unwrap();
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            channel.id,
            bardo_domain::Niche::new("space history").unwrap(),
            bardo_domain::ThemeIdea::new("The probe that never came home", "").unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let project = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &project).unwrap();
        let job = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        assert_eq!(wait_done(app, job).state(), JobState::Done);
        project
    }

    pub(crate) fn narrate(app: &Bardo, project: &VideoProject) -> Narration {
        let id = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(app, id);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        app.narration(project.id).unwrap().narration.unwrap()
    }

    /// How long a fake part plays, in whole milliseconds as stored.
    fn part_duration() -> Duration {
        stored(mp3::frames(PART_AUDIO).unwrap().duration())
    }

    fn stored(duration: Duration) -> Duration {
        Duration::from_millis(duration.as_millis() as u64)
    }

    use bardo_domain::Metered;

    const GEMINI_KEY: &str = "AIzaSyBardoTestKey00000000000000000000";

    /// The channel's narrator reads with Gemini's Kore, and the Gemini key
    /// is saved.
    pub(crate) fn with_google_voice(app: &mut Bardo) {
        let persona = documentary_narrator(app);
        app.update_persona(
            persona.id,
            bardo_domain::PersonaDraft {
                voice: Some(VoiceRef::gemini("Kore", "Kore").unwrap()),
                ..bardo_domain::PersonaDraft::from(&persona.details)
            },
            true,
        )
        .unwrap();
        app.save_provider_key(Provider::Gemini, GEMINI_KEY).unwrap();
    }

    fn narration_costs(h: &Harness, project: VideoProjectId) -> Vec<(String, Metered)> {
        use bardo_domain::CostRepository;
        let mut costs: Vec<(String, Metered)> =
            h.db.project_costs(project)
                .unwrap()
                .into_iter()
                .filter(|record| record.purpose == CostPurpose::Narration)
                .map(|record| {
                    assert_eq!(record.provider, Provider::Gemini);
                    (record.model, record.usage)
                })
                .collect();
        costs.sort_by(|a, b| a.0.cmp(&b.0));
        costs
    }

    #[test]
    fn a_google_voice_reads_and_the_transcriber_times_its_words() {
        let h = Harness::new();
        h.google_transcriber
            .hears(SCRIPT, Duration::from_millis(100));
        let mut app = h.start();
        let project = project(&app);
        with_google_voice(&mut app);
        let view = app.narration(project.id).unwrap();
        let estimate = view.estimate.unwrap();
        assert_eq!(estimate.providers.len(), 1);
        assert_eq!(estimate.providers[0].provider, Provider::Gemini);
        assert!(estimate.unpriced.is_empty(), "{:?}", estimate.unpriced);

        let narration = narrate(&app, &project);

        assert!(h.speech.requests().is_empty(), "ElevenLabs is not asked");
        let read = h.reader.requests.lock().unwrap().clone();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].voice.id(), "Kore");
        assert_eq!(h.media.encoded.lock().unwrap().len(), 1);
        assert_eq!(h.google_transcriber.requests.lock().unwrap().len(), 1);
        assert!(h.transcriber.requests.lock().unwrap().is_empty());

        assert_eq!(narration.source.provider(), Provider::Gemini);
        let words = narration.words.as_slice();
        assert_eq!(
            words.len(),
            SCRIPT.split_whitespace().filter(|w| *w != "—").count()
        );
        assert_eq!(words[0].start, Duration::ZERO);
        assert_eq!(words[1].start, Duration::from_millis(100));
        assert!(narration.audio_file.ends_with(".mp3"));

        // Both calls are in Costs, each at its own model.
        assert_eq!(
            narration_costs(&h, project.id),
            [
                (
                    bardo_ai::gemini_speech::MODEL.to_owned(),
                    crate::testing::READ_USAGE
                ),
                (
                    bardo_ai::gemini_transcribe::MODEL.to_owned(),
                    Metered::audio_seconds(
                        mp3::frames(PART_AUDIO)
                            .unwrap()
                            .duration()
                            .as_millis()
                            .div_ceil(1000) as u64
                    )
                ),
            ]
        );
    }

    #[test]
    fn a_google_reading_whose_words_do_not_match_fails_with_both_calls_billed() {
        let h = Harness::new();
        h.google_transcriber.hears(
            "something else entirely was said here instead",
            Duration::from_millis(100),
        );
        let mut app = h.start();
        let project = project(&app);
        with_google_voice(&mut app);
        let id = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();

        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::UnexpectedAnswer);
        assert!(failure.detail.starts_with("Google: "), "{}", failure.detail);
        // Not read again by itself.
        assert_eq!(h.reader.requests.lock().unwrap().len(), 1);
        assert_eq!(app.narration(project.id).unwrap().narration, None);
        assert_eq!(
            narration_costs(&h, project.id),
            [
                (
                    bardo_ai::gemini_speech::MODEL.to_owned(),
                    crate::testing::READ_USAGE
                ),
                (
                    bardo_ai::gemini_transcribe::MODEL.to_owned(),
                    Metered::audio_seconds(
                        mp3::frames(PART_AUDIO)
                            .unwrap()
                            .duration()
                            .as_millis()
                            .div_ceil(1000) as u64
                    )
                ),
            ]
        );
    }

    #[test]
    fn a_google_reading_whose_hearing_fails_is_heard_again_without_reading_again() {
        let h = Harness::new();
        h.google_transcriber
            .hears(SCRIPT, Duration::from_millis(100));
        *h.google_transcriber.failure.lock().unwrap() = Some(ProviderFailure::new(
            bardo_domain::ProviderFailureKind::Unexpected,
            "Gemini Transcribe answered nothing usable",
        ));
        let mut app = h.start();
        let project = project(&app);
        with_google_voice(&mut app);
        let id = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(h.reader.requests.lock().unwrap().len(), 1);

        // The same job runs again once Gemini Transcribe answers.
        *h.google_transcriber.failure.lock().unwrap() = None;
        let handler = NarrationHandler {
            owner: app.profile().id,
            narrations: Arc::clone(&h.db) as _,
            captures: Arc::clone(&h.db) as _,
            staging: Arc::clone(&h.db) as _,
            files: Arc::clone(&h.files),
            speech: crate::speakers::Speakers::new(
                vec![Arc::clone(&h.speech) as _],
                Some(Arc::new(crate::speakers::GoogleNarration {
                    reader: Arc::clone(&h.reader) as _,
                    media: Arc::clone(&h.media) as _,
                    transcriber: Some(Arc::clone(&h.google_transcriber) as _),
                })),
                vec![Arc::clone(&h.speech) as _],
            ),
            secrets: Arc::clone(&h.secrets) as _,
            costs: crate::costs::CostBook {
                owner: app.profile().id,
                costs: Arc::clone(&h.db) as _,
                themes: Arc::clone(&h.db) as _,
                in_flight: std::sync::Arc::default(),
                spent: std::sync::Arc::default(),
                route: Default::default(),
            },
        };
        handler.narrate(job.payload(), job.id(), None).unwrap();

        assert_eq!(h.reader.requests.lock().unwrap().len(), 1, "read once");
        assert_eq!(h.google_transcriber.requests.lock().unwrap().len(), 2);
        assert!(app.narration(project.id).unwrap().narration.is_some());
        let readings = narration_costs(&h, project.id)
            .into_iter()
            .filter(|(model, _)| model == bardo_ai::gemini_speech::MODEL)
            .count();
        assert_eq!(readings, 1, "the reading is in Costs once");
    }

    #[test]
    fn a_google_voice_needs_the_gemini_key() {
        let h = Harness::new();
        let mut app = h.start();
        let project = project(&app);
        with_google_voice(&mut app);
        app.remove_provider_key(Provider::Gemini).unwrap();
        assert!(matches!(
            app.generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask),
            Err(NarrationError::MissingKey(Provider::Gemini))
        ));
        assert!(h.reader.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn the_channel_persona_reads_the_script_into_the_project_folder() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let persona = documentary_narrator(&app);
        let before = app.narration(project.id).unwrap();
        assert_eq!(before.narration, None);
        assert_eq!(before.persona.as_ref(), Some(&persona));
        assert_eq!(before.characters(), SCRIPT.chars().count());

        let narration = narrate(&app, &project);

        let requests = h.speech.requests();
        assert_eq!(requests.len(), 1, "a short script is one request");
        assert_eq!(requests[0].text, SCRIPT);
        assert_eq!(&requests[0].voice, persona.details.voice());
        assert_eq!(requests[0].presets, persona.details.presets());
        assert_eq!(requests[0].previous_text, None);

        assert_eq!(narration.text.as_str(), SCRIPT);
        assert_eq!(
            narration.source,
            NarrationSource::Generated {
                voice: persona.details.voice().clone(),
                presets: persona.details.presets(),
                model: "eleven_multilingual_v2".into(),
                billed_characters: SCRIPT.chars().count() as u64,
            }
        );
        assert_eq!(narration.source.provider(), Provider::ElevenLabs);
        assert_eq!(narration.audio_file, audio_file(narration.id));
        assert_eq!(narration.duration, part_duration());
        let job = app.narration(project.id).unwrap().job.unwrap();
        assert_eq!(narration.job, Some(job.id()));
        assert_eq!(job.kind(), JobKind::Narration);

        let audio = h.files.read(project.id, &narration.audio_file).unwrap();
        assert_eq!(
            mp3::frames(&audio).unwrap().duration(),
            mp3::frames(PART_AUDIO).unwrap().duration()
        );
        assert_eq!(narration.words.len(), spoken_words(SCRIPT).len());
        let words: Vec<_> = narration.words().map(|(word, _)| word).collect();
        assert_eq!(words[4], "1969,");
        assert_eq!(words[8], "partiu —");
    }

    #[test]
    fn long_scripts_are_read_in_parts_and_joined_in_time() {
        let h = Harness::new();
        h.parts_of(36);
        let app = h.start();
        let project = project(&app);

        let narration = narrate(&app, &project);

        let requests = h.speech.requests();
        let texts: Vec<_> = requests.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Era uma vez, em 1969, uma sonda.",
                "Ela partiu — e nunca voltou."
            ]
        );
        assert_eq!(requests[0].next_text.as_deref(), Some(texts[1]));
        assert_eq!(requests[1].previous_text.as_deref(), Some(texts[0]));
        assert_eq!(
            narration.duration,
            stored(mp3::frames(PART_AUDIO).unwrap().duration() * 2)
        );

        // "Ela" opens the second part, which starts when the first ends.
        let (word, timing) = narration.words().nth(7).unwrap();
        assert_eq!(word, "Ela");
        assert_eq!(timing.start, part_duration());
        let (_, last) = narration.words().last().unwrap();
        assert!(last.end <= part_duration() + Duration::from_secs(1));
        assert_eq!(
            h.files
                .as_ref()
                .read(project.id, &narration.audio_file)
                .map(|audio| mp3::frames(&audio).unwrap().frames.len())
                .unwrap(),
            mp3::frames(PART_AUDIO).unwrap().frames.len() * 2
        );
        for index in 0..2 {
            assert!(
                !h.files
                    .exists(project.id, &part_audio(&narration.audio_file, index))
            );
            assert!(
                !h.files
                    .exists(project.id, &part_record(&narration.audio_file, index))
            );
        }
    }

    #[test]
    fn a_failed_part_resumes_without_reading_earlier_parts_again() {
        let h = Harness::new();
        h.parts_of(36);
        *h.speech.fail_at.lock().unwrap() = Some(1);
        let app = h.start();
        let project = project(&app);

        narrate(&app, &project);

        let texts: Vec<_> = h.speech.requests().into_iter().map(|r| r.text).collect();
        assert_eq!(
            texts,
            [
                "Era uma vez, em 1969, uma sonda.",
                "Ela partiu — e nunca voltou.",
                "Ela partiu — e nunca voltou.",
            ],
            "the first part is paid once"
        );
    }

    #[test]
    fn eleven_v4_reads_every_part_and_is_named_in_the_narration_and_its_costs() {
        use bardo_domain::CostRepository;
        let h = Harness::new();
        h.parts_of(36);
        let mut app = h.start();
        let project = project(&app);
        app.set_narration_model(NarrationModel::V4).unwrap();
        let narration = narrate(&app, &project);
        assert_eq!(narration.source.model(), "eleven_v4");
        let requests = h.speech.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|r| r.model == NarrationModel::V4));
        let costs: Vec<_> =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .filter(|record| record.purpose == CostPurpose::Narration)
                .collect();
        assert_eq!(costs.len(), 2);
        for cost in costs {
            assert_eq!(cost.model, "eleven_v4");
            assert_ne!(cost.cost, bardo_domain::Cost::Unpriced);
        }
    }

    #[test]
    fn a_queued_narration_keeps_the_model_it_was_queued_with() {
        let h = Harness::new();
        h.parts_of(36);
        *h.speech.delay.lock().unwrap() = Duration::from_millis(100);
        let mut app = h.start();
        let project = project(&app);
        app.set_narration_model(NarrationModel::V4).unwrap();
        let job = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        app.set_narration_model(NarrationModel::MultilingualV2)
            .unwrap();
        assert_eq!(wait_done(&app, job).state(), JobState::Done);
        let requests = h.speech.requests();
        assert_eq!(requests.len(), 2);
        assert!(
            requests.iter().all(|r| r.model == NarrationModel::V4),
            "one model per narration"
        );
    }

    #[test]
    fn a_job_queued_before_there_was_a_choice_reads_with_multilingual_v2() {
        let payload = serde_json::json!({
            "project": VideoProjectId::new().to_string(),
            "narration": NarrationId::new().to_string(),
            "voice_provider": "elevenlabs",
            "voice_id": "FrS6cKLB1wg4WYgPa9GW",
            "voice_name": "Wyatt",
            "stability": 50,
            "similarity": 75,
            "style": 0,
            "speed": 100,
            "text": SCRIPT,
        });
        let payload = NarrationPayload::parse(&payload.to_string()).unwrap();
        let reading = Reading::from_payload(&payload).unwrap();
        assert_eq!(reading.model, NarrationModel::MultilingualV2);
    }

    #[test]
    fn a_resumed_job_does_not_read_twice() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let saved = narrate(&app, &project);
        let job = app
            .jobs()
            .into_iter()
            .find(|job| Some(job.id()) == saved.job)
            .unwrap();

        // Replays the job as if the app had stopped right after saving.
        let handler = NarrationHandler {
            owner: app.profile().id,
            narrations: Arc::clone(&h.db) as _,
            captures: Arc::clone(&h.db) as _,
            staging: Arc::clone(&h.db) as _,
            files: Arc::clone(&h.files),
            speech: crate::speakers::Speakers::new(
                vec![Arc::clone(&h.speech) as _],
                None,
                vec![Arc::clone(&h.speech) as _],
            ),
            secrets: Arc::clone(&h.secrets) as _,
            costs: crate::costs::CostBook {
                owner: app.profile().id,
                costs: Arc::clone(&h.db) as _,
                themes: Arc::clone(&h.db) as _,
                in_flight: std::sync::Arc::default(),
                spent: std::sync::Arc::default(),
                route: Default::default(),
            },
        };
        handler.narrate(job.payload(), job.id(), None).unwrap();

        assert_eq!(h.speech.requests().len(), 1, "ElevenLabs is asked once");
        assert_eq!(app.narration(project.id).unwrap().narration, Some(saved));
    }

    #[test]
    fn playback_highlights_the_word_being_spoken() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let narration = narrate(&app, &project);

        let mut player = app.play_narration(project.id).unwrap();
        assert_eq!(
            h.audio.opened.lock().unwrap().as_slice(),
            [h.files.path(project.id, &narration.audio_file)]
        );
        assert!(!player.is_playing(), "opens paused");
        assert_eq!(player.duration(), narration.duration);
        assert_eq!(player.current_word(), Some(0));

        player.toggle().unwrap();
        assert!(player.is_playing());
        for (index, (_, timing)) in narration.words().enumerate() {
            h.audio.set_position(timing.start);
            assert_eq!(player.current_word(), Some(index));
        }
        h.audio.set_position(Duration::from_secs(60));
        assert_eq!(player.position(), narration.duration, "never past the end");

        player.seek_to_word(3).unwrap();
        assert_eq!(player.current_word(), Some(3));
        assert_eq!(player.position(), narration.words.as_slice()[3].start);
        player.toggle().unwrap();
        assert!(!player.is_playing());
    }

    #[test]
    fn changing_the_script_makes_the_narration_stale_until_read_again() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let first = narrate(&app, &project);
        assert!(!app.narration(project.id).unwrap().stale);

        app.edit_script(project.id, "Era uma vez uma sonda perdida.")
            .unwrap();
        let view = app.narration(project.id).unwrap();
        assert!(view.stale);
        assert_eq!(view.narration.as_ref(), Some(&first), "kept until replaced");

        let second = narrate(&app, &project);
        assert!(!app.narration(project.id).unwrap().stale);
        assert_eq!(second.text.as_str(), "Era uma vez uma sonda perdida.");
        assert!(h.files.exists(project.id, &second.audio_file));
        assert!(
            !h.files.exists(project.id, &first.audio_file),
            "the replaced audio is removed"
        );
    }

    #[test]
    fn the_videos_own_persona_reads_instead_of_the_channels() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let storyteller = app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Dramatic Storyteller (en-US)")
            .unwrap();
        app.set_project_persona(project.id, Some(storyteller.id))
            .unwrap();
        assert_eq!(
            app.narration(project.id).unwrap().persona.as_ref(),
            Some(&storyteller)
        );

        let narration = narrate(&app, &project);
        let requests = h.speech.requests();
        assert_eq!(&requests[0].voice, storyteller.details.voice());
        assert_eq!(requests[0].presets, storyteller.details.presets());
        assert!(
            matches!(&narration.source, NarrationSource::Generated { voice, .. } if voice.name() == "Florence")
        );

        // Back to the channel's default.
        app.set_project_persona(project.id, None).unwrap();
        assert_eq!(
            app.narration(project.id).unwrap().persona,
            Some(documentary_narrator(&app))
        );
    }

    #[test]
    fn a_persona_with_a_flagged_voice_cannot_narrate_until_fixed() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let mut narrator = documentary_narrator(&app);
        for flag in [VoiceFlag::Unchecked, VoiceFlag::Unavailable] {
            narrator.voice_flag = Some(flag);
            app.personas.save(&narrator).unwrap();
            let error = app
                .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
                .unwrap_err();
            assert!(
                matches!(error, NarrationError::VoiceFlagged(f) if f == flag),
                "{error:?}"
            );
            assert_eq!(error.message(), Text::NarrationVoiceFlagged(flag));
            assert_eq!(
                app.narration(project.id)
                    .unwrap()
                    .persona
                    .unwrap()
                    .voice_flag,
                Some(flag),
                "the panel can say why"
            );
        }
        assert!(h.speech.requests().is_empty(), "nothing was sent");

        narrator.voice_flag = None;
        app.personas.save(&narrator).unwrap();
        narrate(&app, &project);
    }

    #[test]
    fn generating_needs_a_script_a_persona_a_key_and_one_job_at_a_time() {
        let h = Harness::new();
        let mut app = h.start();
        let bare = project_without_persona(&app, "No Narrator");
        assert!(matches!(
            app.generate_narration(bare.id, crate::PicturesConsent::Ask, BudgetConsent::Ask),
            Err(NarrationError::NoPersona)
        ));
        assert_eq!(
            NarrationError::NoPersona.message(),
            Text::NarrationNoPersona
        );
        assert!(matches!(
            app.generate_narration(
                VideoProjectId::new(),
                crate::PicturesConsent::Ask,
                BudgetConsent::Ask
            ),
            Err(NarrationError::ProjectNotFound)
        ));

        let project = project(&app);
        app.remove_provider_key(Provider::ElevenLabs).unwrap();
        let error = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap_err();
        assert!(matches!(
            error,
            NarrationError::MissingKey(Provider::ElevenLabs)
        ));
        assert_eq!(error.message(), Text::NarrationMissingKey);
        app.save_provider_key(Provider::ElevenLabs, ELEVENLABS_KEY)
            .unwrap();

        h.speech.gate.hold();
        let id = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        let busy = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap_err();
        assert!(matches!(busy, NarrationError::Busy));
        assert_eq!(busy.message(), Text::NarrationBusy);
        h.speech.gate.let_go();
        wait_done(&app, id);
        assert!(
            app.generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
                .is_ok()
        );
    }

    #[test]
    fn a_project_without_a_script_cannot_be_narrated() {
        let h = Harness::new();
        let app = h.start();
        let channel = app
            .create_channel(ChannelDraft {
                name: "Empty".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            channel.id,
            bardo_domain::Niche::new("space").unwrap(),
            bardo_domain::ThemeIdea::new("Idea", "").unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let project = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &project).unwrap();

        assert_eq!(app.narration(project.id).unwrap().script, None);
        assert!(matches!(
            app.generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask),
            Err(NarrationError::NoScript)
        ));
        assert!(matches!(
            app.play_narration(project.id),
            Err(NarrationError::NoNarration)
        ));
    }

    #[test]
    fn a_provider_failure_saves_nothing() {
        let h = Harness::new();
        *h.speech.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "Invalid API key",
        ));
        let app = h.start();
        let project = project(&app);
        let id = app
            .generate_narration(project.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();

        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::KeyRejected);
        assert_eq!(failure.detail, "ElevenLabs: Invalid API key");
        assert_eq!(app.narration(project.id).unwrap().narration, None);
    }

    #[test]
    fn missing_audio_or_output_is_reported() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        let narration = narrate(&app, &project);

        *h.audio.failure.lock().unwrap() = Some(PlaybackError::NoOutput("no device".into()));
        let error = app.play_narration(project.id).err().unwrap();
        assert!(matches!(error, NarrationError::Playback(_)));
        assert_eq!(error.message(), Text::NarrationCannotPlay);

        h.files.remove(project.id, &narration.audio_file).unwrap();
        let error = app.play_narration(project.id).err().unwrap();
        assert!(matches!(error, NarrationError::AudioMissing));
        assert_eq!(error.message(), Text::NarrationAudioMissing);
    }

    #[test]
    fn the_audio_lands_in_the_projects_folder_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let h = Harness::with_files(Arc::new(LocalProjectFiles::new(dir.path())));
        let app = h.start();
        let project = project(&app);

        let narration = narrate(&app, &project);

        let path = dir
            .path()
            .join(project.id.to_string())
            .join(format!("narration-{}.mp3", narration.id));
        assert_eq!(app.play_narration(project.id).map(|_| ()).ok(), Some(()));
        assert_eq!(
            h.audio.opened.lock().unwrap().as_slice(),
            std::slice::from_ref(&path)
        );
        let files: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(
            files,
            [path.file_name().unwrap()],
            "only the narration stays"
        );
    }
}
