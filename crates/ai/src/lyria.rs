//! Music with Lyria (#569, ADR-0061, `docs/spec/openai-and-google.md`), on
//! `Provider::Gemini`'s key.
//!
//! `lyria-4` composes a song of about 45 seconds to 5 minutes from a text,
//! through the Interactions API (`POST /v1beta/interactions`; read on
//! 2026-12-22): the answer carries the track as MP3 (48 kHz stereo, base64)
//! and text
//! that describes it: its structure, or its lyrics when it sings. Lyria has
//! no field for the length or for leaving out vocals; both go in the text,
//! as Google's guide does. So the adapter asks for an instrumental track of
//! the request's length and hands back what came, with the text: whether
//! the track fits the narration, and whether its text says it sings, is
//! for the app to judge (the slice that puts Lyria on the music step).
//!
//! The adapter takes requests up to `LONGEST` and refuses longer ones before
//! anything is sent. For a shorter one than Lyria makes it asks for
//! `SHORTEST_SONG`: the app ends a track at the video's end, with a fade.
//!
//! A track is billed per song (US$ 0.10, read on 2026-12-22) once
//! composed, so it is a paid call sent once (ADR-0030): it goes again only
//! after an answer in Google's words that started nothing. Every track
//! carries Google's SynthID watermark.
//!
//! Google's terms for what Lyria makes (the Gemini API Additional Terms,
//! effective 2026-03-23, read on 2026-12-13): Google claims no ownership of
//! generated content, the user is responsible for how it is used, and
//! nothing in the terms or on Lyria's pages restricts music in published or
//! monetized videos. Google says it may make the same or similar content
//! for others.

use std::time::Duration;

use bardo_domain::{
    ApiKey, ComposedMusic, Metered, MusicGenerator, MusicRequest, Provider, ProviderFailure,
    ProviderFailureKind,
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
/// The model that composes (read on 2026-12-22).
pub const MODEL: &str = "lyria-4";
/// The revision of the Interactions API that Google's music guide names.
pub const API_REVISION: &str = "2026-05-20";
/// The longest track asked of Lyria: it makes songs of up to about five
/// minutes, a length it takes from words and does not keep to the second.
pub const LONGEST: Duration = Duration::from_secs(285);
/// The shortest song Lyria makes, asked for when the video is shorter.
pub const SHORTEST_SONG: Duration = Duration::from_secs(45);
/// The shortest request taken, as for any music provider.
pub const SHORTEST: Duration = bardo_domain::MIN_MUSIC_LENGTH;
/// Longest music prompt passed on: a music prompt is a few sentences.
const MAX_PROMPT_CHARS: usize = 2_000;
/// Five minutes of MP3 at 192 kbit/s is about 7 MB, a third more as
/// base64; this leaves room.
pub const MAX_ANSWER_BYTES: u64 = 32 * 1024 * 1024;

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// A length as words Lyria reads: "1 minute 30 seconds".
fn spoken_length(length: Duration) -> String {
    let seconds = length.as_secs_f64().round() as u64;
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let unit = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (minutes, seconds) {
        (0, s) => unit(s, "second", "seconds"),
        (m, 0) => unit(m, "minute", "minutes"),
        (m, s) => format!(
            "{} {}",
            unit(m, "minute", "minutes"),
            unit(s, "second", "seconds")
        ),
    }
}

/// The text Lyria composes from: the user's music prompt, then what the
/// video needs of it.
pub fn music_text(request: &MusicRequest) -> String {
    let prompt: String = request
        .prompt
        .trim()
        .chars()
        .take(MAX_PROMPT_CHARS)
        .collect();
    format!(
        "{prompt}\n\nInstrumental only, no vocals. Make the track {} long.",
        spoken_length(request.length.max(SHORTEST_SONG))
    )
}

pub fn music_request(key: &ApiKey, request: &MusicRequest) -> HttpRequest {
    let body = json!({
        "model": MODEL,
        "input": music_text(request),
    });
    with_key(
        HttpRequest::post_json(INTERACTIONS_URL, body.to_string()),
        key,
    )
    .header("Api-Revision", API_REVISION)
}

/// Whether `bytes` look like an MP3 file: an ID3 tag, or an MPEG audio
/// frame first.
fn is_mp3(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
}

/// Whether an error's code says Google blocked the work.
fn is_blocked(error: &Value) -> bool {
    error["code"]
        .as_str()
        .is_some_and(|code| BLOCKED_CODES.contains(&code))
}

/// A refused composition: a prompt Google's policies block, by its code or
/// its words, is declined, so the queue does not send it again; the rest as
/// any Google refusal.
pub fn music_failure(response: &HttpResponse) -> ProviderFailure {
    let failure = google_failure(response);
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let blocked = is_blocked(&body.get(0).unwrap_or(&body)["error"]);
    if response.status == 400 && (blocked || is_safety(&failure.detail)) {
        return ProviderFailure::new(
            ProviderFailureKind::Declined,
            format!("Lyria declined the music prompt: {}", failure.detail),
        );
    }
    if matches!(response.status, 400 | 403) && region_limited(&failure.detail) {
        return ProviderFailure::new(
            ProviderFailureKind::NotAllowed,
            format!(
                "Google does not compose music for this account's region ({})",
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
    let blocked = is_blocked(error);
    match body["status"].as_str() {
        Some("failed") => {
            let kind = match message {
                _ if blocked => ProviderFailureKind::Declined,
                Some(text) if is_safety(text) => ProviderFailureKind::Declined,
                _ => ProviderFailureKind::ProviderDown,
            };
            ProviderFailure::new(
                kind,
                match message {
                    Some(text) => format!("Lyria could not compose the track: {text}"),
                    None => "Lyria could not compose the track".to_owned(),
                },
            )
        }
        // Whether work stopped this way is billed, Google does not say.
        Some(other) => ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!("Lyria stopped before the track was done ({other}), so it may be billed"),
        ),
        None => unexpected("the answer has no status"),
    }
}

/// Reads a finished composition: the track and the text Lyria wrote about
/// it. An answer with text and no track is Lyria declining.
pub fn parse_music(response: &HttpResponse) -> Result<ComposedMusic, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable answer: {error}")))?;
    if body["status"]
        .as_str()
        .is_some_and(|status| status != "completed")
    {
        return Err(ended(&body));
    }
    let said: Vec<&str> = output_blocks(&body)
        .filter(|block| block["type"].as_str() == Some("text"))
        .filter_map(|block| block["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    let structure = (!said.is_empty()).then(|| said.join("\n\n"));
    let model = body["model"]
        .as_str()
        .filter(|model| model.starts_with("lyria-"))
        .unwrap_or(MODEL)
        .to_owned();
    // A completed interaction is billed as a track, whatever came of it:
    // what cannot be used is recorded at its price, never under the bill.
    let billed = |failure: ProviderFailure| failure.billed(model.clone(), Metered::tracks(1));
    let Some(audio) = output_blocks(&body).find(|block| block["type"].as_str() == Some("audio"))
    else {
        return Err(billed(ProviderFailure::new(
            ProviderFailureKind::Declined,
            match structure {
                Some(text) => format!("Lyria made no track: {text}"),
                None => "Lyria made no track".to_owned(),
            },
        )));
    };
    let data = audio["data"]
        .as_str()
        .filter(|data| !data.is_empty())
        .ok_or_else(|| billed(unexpected("the track came without its audio")))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| billed(unexpected(format!("unreadable track: {error}"))))?;
    if !is_mp3(&bytes) {
        return Err(billed(unexpected("the track is not an MP3 file")));
    }
    Ok(ComposedMusic {
        audio: bytes,
        model,
        structure,
    })
}

/// Composes music with Lyria over HTTPS.
pub struct LyriaMusic<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl LyriaMusic {
    /// Composing a song takes the provider a minute or two.
    pub const TIMEOUT: Duration = Duration::from_secs(600);

    pub fn new() -> Self {
        Self::with_transport(
            UreqTransport::for_paid_calls(Self::TIMEOUT).with_max_body(MAX_ANSWER_BYTES),
        )
    }
}

impl Default for LyriaMusic {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> LyriaMusic<T> {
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

impl<T: Transport> MusicGenerator for LyriaMusic<T> {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn longest(&self) -> Duration {
        LONGEST
    }

    fn compose(
        &self,
        key: &ApiKey,
        request: &MusicRequest,
    ) -> Result<ComposedMusic, ProviderFailure> {
        if request.length < SHORTEST {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!(
                    "Lyria composes tracks of at least {}",
                    spoken_length(SHORTEST)
                ),
            ));
        }
        if request.length > LONGEST {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!(
                    "Lyria composes tracks of up to {}; this one is {}",
                    spoken_length(LONGEST),
                    spoken_length(request.length)
                ),
            ));
        }
        let response = self.backoff.send_paid(
            &self.transport,
            &music_request(key, request),
            own_words,
            &self.sleep,
        )?;
        if !(200..=299).contains(&response.status) {
            return Err(music_failure(&response));
        }
        parse_music(&response)
    }
}
