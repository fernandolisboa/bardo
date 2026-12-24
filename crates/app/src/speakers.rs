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
//! The narration job makes the two paid calls one at a time, each under
//! its own in-flight note (ADR-0030): it keeps a part's reading before it
//! is heard, so a transcription that fails and runs again never pays for
//! the reading twice. A reading whose heard words do not follow its text
//! closely enough fails with what both calls used recorded as billed, and
//! is not read again by itself (the failure is not transient).

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    Alignment, ApiKey, BilledUse, Metered, Provider, ProviderFailure, ProviderFailureKind, Speech,
    SpeechRequest, SpeechSynthesizer, SpeechTranscriber, Transcript, TranscriptionExtras,
    TranscriptionRequest, VoiceReader, align_heard,
};
use bardo_media::MediaEngine;

/// One synthesizer per provider that holds voices, ElevenLabs first, and
/// what reads a voice sample with each: the same, but a Google voice's
/// sample is not heard back, since a sample needs no timings.
#[derive(Clone)]
pub(crate) struct Speakers {
    narrators: Vec<Arc<dyn SpeechSynthesizer>>,
    heard: Option<Arc<GoogleNarration>>,
    samplers: Vec<Arc<dyn SpeechSynthesizer>>,
}

/// Who reads a narration: one call that reads and times (ElevenLabs), or
/// a reading heard back by a second call (Google).
pub(crate) enum Speaker<'a> {
    Whole(&'a Arc<dyn SpeechSynthesizer>),
    Heard(&'a GoogleNarration),
}

impl Speaker<'_> {
    pub(crate) fn max_chars(&self) -> usize {
        match self {
            Speaker::Whole(speaker) => speaker.max_chars(),
            Speaker::Heard(speaker) => speaker.reader.max_chars(),
        }
    }
}

impl Speakers {
    /// `heard`, Google's narration with its transcriber, reads Google's
    /// voices; `narrators` the other providers'.
    pub(crate) fn new(
        narrators: Vec<Arc<dyn SpeechSynthesizer>>,
        heard: Option<Arc<GoogleNarration>>,
        samplers: Vec<Arc<dyn SpeechSynthesizer>>,
    ) -> Self {
        Self {
            narrators,
            heard,
            samplers,
        }
    }

    /// Who reads narration with `provider`'s voices, if anyone.
    pub(crate) fn of(&self, provider: Provider) -> Option<Speaker<'_>> {
        if let Some(heard) = self
            .heard
            .as_ref()
            .filter(|heard| heard.reader.provider() == provider)
        {
            return Some(Speaker::Heard(heard));
        }
        self.narrators
            .iter()
            .find(|speaker| speaker.provider() == provider)
            .map(Speaker::Whole)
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

    /// Gemini reads `request` with its voice: the part's MP3 and what the
    /// reading billed. An answer that says nothing of its usage is billed
    /// as what it must have used: its audio at 25 tokens a second, and the
    /// text at four characters a token.
    pub(crate) fn read(
        &self,
        key: &ApiKey,
        request: &SpeechRequest,
    ) -> Result<(Vec<u8>, BilledUse), ProviderFailure> {
        let read = self.reader.read(key, request)?;
        let mut voiced = BilledUse {
            model: read.model.clone(),
            usage: read.usage,
        };
        let audio = self.encode(&read.audio).map_err(|error| {
            also(
                unexpected(format!(
                    "Gemini read the text, but its audio could not be encoded ({error})"
                )),
                &unbilled_reading(&voiced, request, None),
            )
        })?;
        let length = audio_length(&audio).map_err(|error| {
            also(
                unexpected(format!("the encoded narration is not readable ({error})")),
                &unbilled_reading(&voiced, request, None),
            )
        })?;
        voiced = unbilled_reading(&voiced, request, Some(length));
        Ok((audio, voiced))
    }

    /// Gemini Transcribe hears a part's MP3 and its words time `text`:
    /// the alignment, what hearing billed and the words themselves, which
    /// the narration's review compares with the text (#795).
    pub(crate) fn hear(
        &self,
        key: &ApiKey,
        text: &str,
        audio: &[u8],
    ) -> Result<(Alignment, BilledUse, Transcript), ProviderFailure> {
        let Some(transcriber) = &self.transcriber else {
            return Err(unexpected(
                "Bardo hears Google's narration with no transcriber",
            ));
        };
        let length = audio_length(audio)
            .map_err(|error| unexpected(format!("the narration is not readable ({error})")))?;
        let transcript = transcriber.transcribe(
            key,
            &TranscriptionRequest {
                audio,
                file_name: HEARD_FILE,
                language: None,
                extras: TranscriptionExtras::default(),
            },
        )?;
        let listened = heard(&transcript.model, length);
        let alignment = align_heard(text, &transcript.words).map_err(|coverage| {
            unexpected(format!(
                "Gemini read the text, but the words heard follow only {}% of it (at least {}% \
                 is needed to time the captions)",
                coverage / 10,
                bardo_domain::MIN_SCRIPT_COVERAGE / 10
            ))
            .billed(listened.model.clone(), listened.usage)
        })?;
        Ok((alignment, listened, transcript))
    }
}

/// How long an MP3 plays.
fn audio_length(audio: &[u8]) -> Result<Duration, String> {
    bardo_media::mp3::frames(audio)
        .map(|frames| frames.duration())
        .map_err(|error| error.to_string())
}

/// `voiced` as billed: what the answer said, or, when it said nothing,
/// what the reading must have used (its text in, and its audio out when
/// its length is known).
fn unbilled_reading(
    voiced: &BilledUse,
    request: &SpeechRequest,
    length: Option<Duration>,
) -> BilledUse {
    if voiced.usage != Metered::default() {
        return voiced.clone();
    }
    let characters = request.text.chars().count()
        + bardo_ai::gemini_speech::style_line(request.presets)
            .chars()
            .count();
    let seconds = length.map_or(0, |length| length.as_millis().div_ceil(1000) as u64);
    BilledUse {
        model: voiced.model.clone(),
        usage: Metered {
            input_tokens: characters.div_ceil(4) as u64,
            output_tokens: seconds * bardo_ai::gemini_speech::AUDIO_TOKENS_PER_SECOND,
            ..Metered::default()
        },
    }
}

impl SpeechSynthesizer for GoogleNarration {
    fn provider(&self) -> Provider {
        self.reader.provider()
    }

    fn max_chars(&self) -> usize {
        self.reader.max_chars()
    }

    /// Both steps in one, for a voice sample (read only, without a
    /// transcriber) and for a caller that holds no note between them.
    fn synthesize(&self, key: &ApiKey, request: &SpeechRequest) -> Result<Speech, ProviderFailure> {
        let (audio, voiced) = self.read(key, request)?;
        if self.transcriber.is_none() {
            return Ok(Speech {
                audio,
                alignment: Alignment::default(),
                model: voiced.model.clone(),
                billed: vec![voiced],
            });
        }
        let (alignment, listened, _) =
            self.hear(key, &request.text, &audio).map_err(|failure| {
                // A transcription that may have been made is billed too.
                let lost =
                    failure.kind == ProviderFailureKind::AnswerLost && failure.billed.is_none();
                let failure = also(failure, &voiced);
                if lost {
                    let length = audio_length(&audio).unwrap_or_default();
                    let estimate = heard(bardo_ai::gemini_transcribe::MODEL, length);
                    failure.billed_too(estimate.model, estimate.usage)
                } else {
                    failure
                }
            })?;
        Ok(Speech {
            audio,
            alignment,
            model: voiced.model.clone(),
            billed: vec![voiced, listened],
        })
    }
}
