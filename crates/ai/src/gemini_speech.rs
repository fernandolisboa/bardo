//! Narration with Gemini's voices (#575, ADR-0061,
//! `docs/spec/openai-and-google.md`), on `Provider::Gemini`'s key.
//!
//! `gemini-3.8-flash-tts` reads a text with one of Google's thirty named
//! voices through the Interactions API (`POST /v1beta/interactions`; read
//! on 2026-12-14): the text goes in as a `user_input` step whose text block
//! carries the delivery as a `speech_metadata` annotation (`style`), the
//! voice by name in `generation_config.speech_config`, and the answer is a
//! whole WAV file (RIFF, 24 kHz mono 16-bit) in the `model_output` step's
//! audio block. Google sends **no timings**: the app composes this reader
//! with the media crate and the transcriber into the narration's
//! synthesizer (`crates/app`).
//!
//! The model takes 8,192 tokens in and gives at most 16,384 audio tokens
//! out, 25 a second of speech: about eleven minutes. A part is held to
//! `MAX_SPEECH_CHARS`, a few minutes of speech even read slowly.
//!
//! A reading is billed by its tokens (US$ 1 per million text tokens in and
//! US$ 18 per million audio tokens out from 2027-01-01, half that until
//! then; read on 2026-12-14), so it is a paid call sent once (ADR-0030):
//! it goes again only after an answer in Google's words that started
//! nothing.
//!
//! The thirty voices are Google's, the same for every account: the list is
//! written here, as Google's speech guide gives it, with no call. Voices
//! designed or replicated at Google are not offered (spec, *Not in scope*).

use std::time::Duration;

use bardo_domain::{
    ApiKey, GenerationPresets, Metered, Provider, ProviderFailure, ProviderFailureKind, ReadSpeech,
    SpeechRequest, Voice, VoiceCategory, VoiceLibrary, VoiceReader, VoiceRef,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::google_clips::{
    BLOCKED_CODES, google_failure, is_safety, output_blocks, own_words, region_limited, with_key,
};
use crate::http::{HttpRequest, HttpResponse, Transport, UreqTransport};
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// Where interactions are created.
pub const INTERACTIONS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
/// The model that reads (read on 2026-12-14).
pub const MODEL: &str = "gemini-3.8-flash-tts";
/// Audio tokens a second of speech, as the model's page gives it.
pub const AUDIO_TOKENS_PER_SECOND: u64 = 25;
/// The longest text one request reads, in characters: about three minutes
/// at a narrator's pace and five read slowly, far under the 16,384 audio
/// tokens (about eleven minutes) the model gives at most, and the
/// transcription of a part stays small enough to go inline.
pub const MAX_SPEECH_CHARS: usize = 3_000;
/// Five minutes of 24 kHz 16-bit mono WAV is about 14 MB, a third more as
/// base64; this leaves room.
pub const MAX_ANSWER_BYTES: u64 = 48 * 1024 * 1024;

/// Google's named voices, with the one word its speech guide describes
/// each with (read on 2026-12-14).
pub const VOICES: [(&str, &str); 30] = [
    ("Zephyr", "Bright"),
    ("Puck", "Upbeat"),
    ("Charon", "Informative"),
    ("Kore", "Firm"),
    ("Fenrir", "Excitable"),
    ("Leda", "Youthful"),
    ("Orus", "Firm"),
    ("Aoede", "Breezy"),
    ("Callirrhoe", "Easy-going"),
    ("Autonoe", "Bright"),
    ("Enceladus", "Breathy"),
    ("Iapetus", "Clear"),
    ("Umbriel", "Easy-going"),
    ("Algieba", "Smooth"),
    ("Despina", "Smooth"),
    ("Erinome", "Clear"),
    ("Algenib", "Gravelly"),
    ("Rasalgethi", "Informative"),
    ("Laomedeia", "Upbeat"),
    ("Achernar", "Soft"),
    ("Alnilam", "Firm"),
    ("Schedar", "Even"),
    ("Gacrux", "Mature"),
    ("Pulcherrima", "Forward"),
    ("Achird", "Friendly"),
    ("Zubenelgenubi", "Casual"),
    ("Vindemiatrix", "Gentle"),
    ("Sadachbia", "Lively"),
    ("Sadaltager", "Knowledgeable"),
    ("Sulafat", "Warm"),
];

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// Google's named voices, for the voice picker. No call: they are the
/// same for every account, and none has a free stock preview.
#[derive(Debug, Clone, Copy, Default)]
pub struct GeminiVoices;

impl GeminiVoices {
    pub fn new() -> Self {
        Self
    }
}

impl VoiceLibrary for GeminiVoices {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn voices(&self, _key: &ApiKey) -> Result<Vec<Voice>, ProviderFailure> {
        VOICES
            .iter()
            .map(|(name, trait_)| {
                let reference =
                    VoiceRef::gemini(name, name).map_err(|error| unexpected(error.to_string()))?;
                Ok(Voice {
                    reference,
                    category: VoiceCategory::Default,
                    description: String::new(),
                    labels: vec![(*trait_).to_owned()],
                    preview_url: None,
                })
            })
            .collect()
    }
}

/// The delivery a persona's presets ask for, in words the model reads as
/// its style (ElevenLabs takes them as numbers; Google has no such
/// settings). Similarity has no counterpart: a named voice is the voice.
pub fn style_line(presets: GenerationPresets) -> String {
    let mut parts: Vec<&str> = Vec::new();
    parts.push(match presets.speed {
        0..=84 => "slowly",
        85..=94 => "a little slowly",
        95..=105 => "at a natural pace",
        106..=112 => "a little briskly",
        _ => "briskly",
    });
    match presets.stability {
        0..=30 => parts.push("with a lively, varied delivery"),
        70.. => parts.push("with a steady, even delivery"),
        _ => {}
    }
    match presets.style {
        0..=29 => {}
        30..=59 => parts.push("expressively"),
        _ => parts.push("very expressively"),
    }
    format!("Narrate {}.", parts.join(", "))
}

/// The request body: the text with its delivery, the voice by name, audio
/// out (a whole WAV file, unary).
pub fn speech_body(request: &SpeechRequest) -> Value {
    json!({
        "model": MODEL,
        "input": [{
            "type": "user_input",
            "content": [{
                "type": "text",
                "text": request.text,
                "annotations": [{
                    "type": "speech_metadata",
                    "style": style_line(request.presets),
                }],
            }],
        }],
        "response_format": { "type": "audio" },
        "generation_config": {
            "speech_config": [{ "voice": request.voice.id() }],
        },
    })
}

pub fn speech_request(key: &ApiKey, request: &SpeechRequest) -> HttpRequest {
    with_key(
        HttpRequest::post_json(INTERACTIONS_URL, speech_body(request).to_string()),
        key,
    )
}

/// What the answer says the reading used: text tokens in, audio tokens
/// out; `None` when it says nothing.
fn usage(body: &Value) -> Option<Metered> {
    let usage = &body["usage"];
    let input = usage["total_input_tokens"].as_u64();
    let output = usage["total_output_tokens"].as_u64();
    (input.is_some() || output.is_some()).then(|| Metered {
        input_tokens: input.unwrap_or(0),
        output_tokens: output.unwrap_or(0),
        ..Metered::default()
    })
}

/// Whether `bytes` are a WAV file.
fn is_wav(bytes: &[u8]) -> bool {
    bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE"
}

/// A refused reading: text Google's policies block is declined, so the
/// queue does not send it again; a refusal for where the user is is not
/// allowed; the rest as any Google refusal.
pub fn speech_failure(response: &HttpResponse) -> ProviderFailure {
    let failure = google_failure(response);
    if response.status == 400 && is_safety(&failure.detail) {
        return ProviderFailure::new(
            ProviderFailureKind::Declined,
            format!("Gemini declined to read the text: {}", failure.detail),
        );
    }
    if matches!(response.status, 400 | 403) && region_limited(&failure.detail) {
        return ProviderFailure::new(
            ProviderFailureKind::NotAllowed,
            format!(
                "Google does not read text aloud for this account's region ({})",
                failure.detail
            ),
        );
    }
    failure
}

/// What an interaction that did not complete means.
fn ended(body: &Value) -> ProviderFailure {
    let error = &body["error"];
    let message = error["message"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let blocked = error["code"]
        .as_str()
        .is_some_and(|code| BLOCKED_CODES.contains(&code));
    let failure = match body["status"].as_str() {
        Some("failed") => {
            let kind = match message {
                _ if blocked => ProviderFailureKind::Declined,
                Some(text) if is_safety(text) => ProviderFailureKind::Declined,
                _ => ProviderFailureKind::ProviderDown,
            };
            ProviderFailure::new(
                kind,
                match message {
                    Some(text) => format!("Gemini could not read the text: {text}"),
                    None => "Gemini could not read the text".to_owned(),
                },
            )
        }
        // Stopped part-way: the audio made so far may be billed.
        Some(other) => ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!("Gemini stopped before the reading was done ({other}), so it may be billed"),
        ),
        None => unexpected("the answer has no status"),
    };
    match usage(body).filter(|used| *used != Metered::default()) {
        Some(used) => failure.billed(model_of(body), used),
        None => failure,
    }
}

fn model_of(body: &Value) -> String {
    body["model"]
        .as_str()
        .filter(|model| model.starts_with(MODEL))
        .unwrap_or(MODEL)
        .to_owned()
}

/// Reads a finished reading: the WAV file and what it used. A completed
/// answer whose audio cannot be used is billed all the same, at what its
/// usage says.
pub fn parse_speech(response: &HttpResponse) -> Result<ReadSpeech, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable reading: {error}")))?;
    if body["status"]
        .as_str()
        .is_some_and(|status| status != "completed")
    {
        return Err(ended(&body));
    }
    let model = model_of(&body);
    let used = usage(&body).unwrap_or_default();
    let billed = |failure: ProviderFailure| {
        if used == Metered::default() {
            failure
        } else {
            failure.billed(model.clone(), used)
        }
    };
    let Some(audio) = output_blocks(&body).find(|block| block["type"].as_str() == Some("audio"))
    else {
        let said: Vec<&str> = output_blocks(&body)
            .filter(|block| block["type"].as_str() == Some("text"))
            .filter_map(|block| block["text"].as_str())
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .collect();
        return Err(billed(ProviderFailure::new(
            ProviderFailureKind::Declined,
            if said.is_empty() {
                "Gemini read nothing aloud".to_owned()
            } else {
                format!("Gemini read nothing aloud: {}", said.join(" "))
            },
        )));
    };
    let data = audio["data"]
        .as_str()
        .filter(|data| !data.is_empty())
        .ok_or_else(|| billed(unexpected("the reading came without its audio")))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| billed(unexpected(format!("unreadable audio: {error}"))))?;
    if !is_wav(&bytes) {
        return Err(billed(unexpected("the reading is not a WAV file")));
    }
    Ok(ReadSpeech {
        audio: bytes,
        model,
        usage: used,
    })
}

/// Reads text aloud with Gemini's voices over HTTPS.
pub struct GeminiSpeech<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl GeminiSpeech {
    /// A few minutes of speech take the model well under a minute; this
    /// leaves room for a slow day.
    pub const TIMEOUT: Duration = Duration::from_secs(600);

    pub fn new() -> Self {
        Self::with_transport(
            UreqTransport::for_paid_calls(Self::TIMEOUT).with_max_body(MAX_ANSWER_BYTES),
        )
    }
}

impl Default for GeminiSpeech {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GeminiSpeech<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Replaces how the adapter waits between retries (tests record the
    /// waits instead).
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
}

impl<T: Transport> VoiceReader for GeminiSpeech<T> {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn max_chars(&self) -> usize {
        MAX_SPEECH_CHARS
    }

    fn read(&self, key: &ApiKey, request: &SpeechRequest) -> Result<ReadSpeech, ProviderFailure> {
        if request.voice.provider() != Provider::Gemini {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("{} is not one of Gemini's voices", request.voice),
            ));
        }
        let text = request.text.trim();
        if text.is_empty() {
            return Err(unexpected("there is no text to read"));
        }
        if text.chars().count() > MAX_SPEECH_CHARS {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("Gemini reads at most {MAX_SPEECH_CHARS} characters at once"),
            ));
        }
        let response = self.backoff.send_paid(
            &self.transport,
            &speech_request(key, request),
            own_words,
            &self.sleep,
        )?;
        if !(200..=299).contains(&response.status) {
            return Err(speech_failure(&response));
        }
        parse_speech(&response)
    }
}
