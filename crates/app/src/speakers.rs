//! Who reads a narration aloud (#575, ADR-0061): the provider of the
//! persona's voice. ElevenLabs reads and times the text in one call;
//! Google's voices read without timings, so narration with them is
//! composed here from three pieces (the adapters crate has neither ffmpeg
//! nor a second adapter to call):
//!
//! 1. Gemini's speech model reads the text with the voice and the
//!    persona's presets as its style line, and answers with WAV;
//! 2. the media crate encodes it into the MP3 narration is kept in;
//! 3. Gemini Transcribe hears that MP3, and the heard words time each
//!    character of the text (`align_heard`).
//!
//! A reading whose heard words do not follow its text closely enough
//! fails with what both calls used recorded as billed, and is not read
//! again by itself (the failure is not transient).

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ApiKey, BilledUse, Metered, Provider, ProviderFailure, ProviderFailureKind, Speech,
    SpeechRequest, SpeechSynthesizer, SpeechTranscriber, TranscriptionRequest, VoiceReader,
    align_heard,
};
use bardo_media::MediaEngine;

/// One synthesizer per provider that holds voices, ElevenLabs first, and
/// what reads a voice sample with each: the same, but a Google voice's
/// sample is not heard back, since a sample needs no timings.
#[derive(Clone)]
pub(crate) struct Speakers {
    narrators: Vec<Arc<dyn SpeechSynthesizer>>,
    samplers: Vec<Arc<dyn SpeechSynthesizer>>,
}

impl Speakers {
    pub(crate) fn new(
        narrators: Vec<Arc<dyn SpeechSynthesizer>>,
        samplers: Vec<Arc<dyn SpeechSynthesizer>>,
    ) -> Self {
        Self {
            narrators,
            samplers,
        }
    }

    /// Who reads narration with `provider`'s voices, if anyone.
    pub(crate) fn of(&self, provider: Provider) -> Option<&Arc<dyn SpeechSynthesizer>> {
        self.narrators
            .iter()
            .find(|speaker| speaker.provider() == provider)
    }

    /// Who reads a voice sample with `provider`'s voices, if anyone.
    pub(crate) fn sampler(&self, provider: Provider) -> Option<&Arc<dyn SpeechSynthesizer>> {
        self.samplers
            .iter()
            .find(|speaker| speaker.provider() == provider)
    }
}

/// The name the transcriber is told the narration's audio has.
const HEARD_FILE: &str = "narration.mp3";

/// Narration with Google's voices: reader, encoder and transcriber
/// composed into the narration port. Without a transcriber it reads a
/// voice sample: the audio, with no timings.
pub(crate) struct GoogleNarration {
    pub(crate) reader: Arc<dyn VoiceReader>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) transcriber: Option<Arc<dyn SpeechTranscriber>>,
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// `failure`, with `use_` billed besides what it already says. A failure
/// that says nothing billed then says this, so Costs does not guess at it
/// as a lost answer of the voice.
fn also(failure: ProviderFailure, use_: &BilledUse) -> ProviderFailure {
    if use_.usage == Metered::default() {
        return failure;
    }
    if failure.billed.is_none() {
        failure.billed(use_.model.clone(), use_.usage)
    } else {
        failure.billed_too(use_.model.clone(), use_.usage)
    }
}

/// What hearing `length` of audio bills: whole seconds, rounded up.
fn heard(model: &str, length: Duration) -> BilledUse {
    BilledUse {
        model: model.to_owned(),
        usage: Metered::audio_seconds(length.as_millis().div_ceil(1000) as u64),
    }
}

impl GoogleNarration {
    /// The WAV encoded as MP3, through files in a private folder.
    fn encode(&self, wav: &[u8]) -> Result<Vec<u8>, String> {
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let source = dir.path().join("speech.wav");
        let destination = dir.path().join("speech.mp3");
        std::fs::write(&source, wav).map_err(|error| error.to_string())?;
        self.media
            .encode_speech(&source, &destination)
            .map_err(|error| error.to_string())?;
        std::fs::read(&destination).map_err(|error| error.to_string())
    }
}

impl SpeechSynthesizer for GoogleNarration {
    fn provider(&self) -> Provider {
        self.reader.provider()
    }

    fn max_chars(&self) -> usize {
        self.reader.max_chars()
    }

    fn synthesize(&self, key: &ApiKey, request: &SpeechRequest) -> Result<Speech, ProviderFailure> {
        let read = self.reader.read(key, request)?;
        let voiced = BilledUse {
            model: read.model.clone(),
            usage: read.usage,
        };
        let audio = self.encode(&read.audio).map_err(|error| {
            also(
                unexpected(format!(
                    "Gemini read the text, but its audio could not be encoded ({error})"
                )),
                &voiced,
            )
        })?;
        let length = bardo_media::mp3::frames(&audio)
            .map(|frames| frames.duration())
            .map_err(|error| {
                also(
                    unexpected(format!("the encoded narration is not readable ({error})")),
                    &voiced,
                )
            })?;
        let heard_as = |model: &str| heard(model, length);
        let Some(transcriber) = &self.transcriber else {
            return Ok(Speech {
                audio,
                alignment: bardo_domain::Alignment::default(),
                model: read.model,
                billed: vec![voiced],
            });
        };
        let transcript = transcriber
            .transcribe(
                key,
                &TranscriptionRequest {
                    audio: &audio,
                    file_name: HEARD_FILE,
                    language: None,
                },
            )
            .map_err(|failure| {
                // A transcription that may have been made is billed too.
                let lost =
                    failure.kind == ProviderFailureKind::AnswerLost && failure.billed.is_none();
                let failure = also(failure, &voiced);
                if lost {
                    let estimate = heard_as(bardo_ai::gemini_transcribe::MODEL);
                    failure.billed_too(estimate.model, estimate.usage)
                } else {
                    failure
                }
            })?;
        let listened = heard_as(&transcript.model);
        let alignment = align_heard(&request.text, &transcript.words).map_err(|coverage| {
            unexpected(format!(
                "Gemini read the text, but the words heard follow only {}% of it (at least {}% \
                 is needed to time the captions)",
                coverage / 10,
                bardo_domain::MIN_SCRIPT_COVERAGE / 10
            ))
            .billed(voiced.model.clone(), voiced.usage)
            .billed_too(listened.model.clone(), listened.usage)
        })?;
        Ok(Speech {
            audio,
            alignment,
            model: read.model,
            billed: vec![voiced, listened],
        })
    }
}
