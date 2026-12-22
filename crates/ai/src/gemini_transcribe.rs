//! Speech to text with Gemini Transcribe (#569, ADR-0061,
//! `docs/spec/openai-and-google.md`), on `Provider::Gemini`'s key.
//!
//! `gemini-transcribe-1` writes down a recording word by word in verbatim
//! mode, each word with the time it is heard, through the Interactions API
//! (`POST /v1beta/interactions`; read on 2026-12-13). Google takes up to
//! 100 MB in one request, base64 included, and up to 8 hours of audio: a
//! recording of up to `MAX_INLINE_AUDIO_BYTES` goes inline, and a larger one
//! (fifteen minutes of a capture's WAV is about 80 MB) is uploaded first
//! through the Files API, which is free, waited for until Google has it,
//! referred to by its address and deleted once heard.
//!
//! The transcription is billed by the minute of audio heard (US$ 0.0019 a
//! minute in, 0.0013 out, read on 2026-12-13), so it is a paid call sent
//! once (ADR-0030): it goes again only after an answer in Google's words
//! that started nothing, and a request that was sent and got no readable
//! answer is a lost answer. The call runs without `background`: Google
//! answers a transcription in one go, and the queue's job waits for it as
//! it waits for ElevenLabs'.
//!
//! The answer carries the whole text, and the words in the text block's
//! annotations as `word_info` entries with `start_offset` and `end_offset`
//! in seconds (`"0.100s"`).
//!
//! Asked who speaks (#706), the request adds `diarization_mode` and each
//! `word_info` names a `speaker` (`"spk:0"`). Google then hears at most 15
//! minutes at once when words are timed, and tells at most 8 people apart
//! (read on 2026-12-22). It tells no other sounds.

use std::time::Duration;

use bardo_domain::{
    ApiKey, HeardWord, Provider, ProviderFailure, ProviderFailureKind, SpeechTranscriber,
    Transcript, TranscriptionExtras, TranscriptionOffer, TranscriptionRequest,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::google_clips::{
    API_HOST, API_URL, BLOCKED_CODES, FileState, UPLOAD_URL, google_failure, is_resource_name,
    is_safety, output_blocks, own_words, parse_file, region_limited, with_key,
};
use crate::http::{HttpRequest, HttpResponse, Method, Transport, UreqTransport};
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// Where interactions are created.
pub const INTERACTIONS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
/// The model that listens (read on 2026-12-13): words with their times
/// only in verbatim mode.
pub const MODEL: &str = "gemini-transcribe-1";
/// The largest recording sent inline: Google takes 100 MB in one request,
/// and base64 makes a file a third bigger. Larger ones are uploaded. Tied
/// to `GeminiTranscription::MAX_BODY_BYTES`: should Google echo the
/// recording in the answer's input step, 20 MiB comes back as about 27 MiB
/// of base64, still under the answer's 32 MiB.
pub const MAX_INLINE_AUDIO_BYTES: usize = 20 * 1024 * 1024;
/// The largest recording uploaded: the Files API takes 2 GB a file, and
/// the longest capture (fifteen minutes of 44.1 kHz mono WAV, about
/// 80 MiB) is far below this. The upload holds a copy of it in memory.
pub const MAX_AUDIO_BYTES: usize = 512 * 1024 * 1024;

/// The longest recording heard at once with speakers: Google's limit is 15
/// minutes, and a part stops short of it.
pub const LONGEST_WITH_SPEAKERS: Duration = Duration::from_secs(14 * 60 + 30);

/// How many times it asks whether Google has an uploaded recording, and
/// how long it waits in between: audio takes seconds.
const FILE_CHECKS: u32 = 45;
const FILE_CHECK_DELAY: Duration = Duration::from_secs(2);

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// The media type Google takes for a recording, from its file name; `None`
/// for a format Gemini Transcribe does not read.
pub fn audio_type(file_name: &str) -> Option<&'static str> {
    let (_, extension) = file_name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    Some(match extension.as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mp3",
        "aif" | "aiff" => "audio/aiff",
        "aac" => "audio/aac",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/m4a",
        "opus" => "audio/opus",
        "webm" => "audio/webm",
        _ => return None,
    })
}

/// Where the recording is for the request: inline, or the address of its
/// upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSource<'a> {
    Inline(&'a [u8]),
    Uploaded(&'a str),
}

/// The request body: the recording, verbatim, timed word by word, in the
/// language spoken when it is known (Google detects it otherwise), with
/// who says each word when asked.
pub fn transcription_body(
    source: AudioSource<'_>,
    mime: &str,
    language: Option<&str>,
    speakers: bool,
) -> Value {
    let audio = match source {
        AudioSource::Inline(bytes) => json!({
            "type": "audio",
            "data": base64::engine::general_purpose::STANDARD.encode(bytes),
            "mime_type": mime,
        }),
        AudioSource::Uploaded(uri) => json!({
            "type": "audio",
            "uri": uri,
            "mime_type": mime,
        }),
    };
    let mut config = json!({
        "mode": {
            "type": "verbatim",
            "timestamp_granularities": ["word"],
        },
    });
    if speakers {
        config["mode"]["diarization_mode"] = json!("speaker");
    }
    if let Some(language) = language.map(str::trim).filter(|code| !code.is_empty()) {
        config["language_codes"] = json!([language]);
    }
    json!({
        "model": MODEL,
        "input": [audio],
        "generation_config": { "transcription_config": config },
    })
}

/// Google's transcription guide sends no `Api-Revision` header, unlike its
/// music guide, so none is sent here: the answer is read as the guide
/// shows it.
pub fn transcription_request(
    key: &ApiKey,
    source: AudioSource<'_>,
    mime: &str,
    language: Option<&str>,
    speakers: bool,
) -> HttpRequest {
    with_key(
        HttpRequest::post_json(
            INTERACTIONS_URL,
            transcription_body(source, mime, language, speakers).to_string(),
        ),
        key,
    )
}

/// The first call of a resumable upload: what the recording is. Google
/// answers with the address to send its bytes to.
pub fn upload_start_request(key: &ApiKey, bytes: usize, mime: &str) -> HttpRequest {
    let body = json!({ "file": { "display_name": "bardo-recording" } }).to_string();
    with_key(HttpRequest::post_json(UPLOAD_URL, body), key)
        .header("x-goog-upload-protocol", "resumable")
        .header("x-goog-upload-command", "start")
        .header("x-goog-upload-header-content-length", bytes.to_string())
        .header("x-goog-upload-header-content-type", mime.to_owned())
}

/// The second call: the recording itself, to the address the first gave.
/// The address carries the upload's session, so the key does not go with
/// it.
pub fn upload_bytes_request(url: &str, audio: &[u8]) -> HttpRequest {
    HttpRequest {
        method: Method::Post,
        url: url.to_owned(),
        headers: Vec::new(),
        body: Some(audio.to_vec()),
    }
    .header("x-goog-upload-offset", "0")
    .header("x-goog-upload-command", "upload, finalize")
}

/// A time as Google writes it: seconds with an `s` (`"1.250s"`).
fn offset(value: &Value) -> Option<Duration> {
    let text = value.as_str()?.trim();
    let seconds: f64 = text.strip_suffix('s')?.parse().ok()?;
    (seconds >= 0.0)
        .then(|| Duration::try_from_secs_f64(seconds).ok())
        .flatten()
}

/// A transcription Google did and billed whose transcript cannot be used:
/// a lost answer, so it is never sent again by itself (ADR-0030) and Costs
/// estimates what it used.
fn unusable(detail: &str) -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::AnswerLost,
        format!("Google heard the recording and billed it, but {detail}"),
    )
}

/// What a finished transcription that did not complete means. A block for
/// safety or recitation is declined, and a refusal for where the user is
/// is not allowed, so the queue does not send (and pay for) it again; any
/// other failure is Google's. Work stopped part-way may be billed.
fn ended(body: &Value) -> ProviderFailure {
    let error = &body["error"];
    let message = error["message"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let said = |text: Option<&str>| match text {
        Some(text) => format!("Gemini Transcribe could not hear the recording: {text}"),
        None => "Gemini Transcribe could not hear the recording".to_owned(),
    };
    let blocked = error["code"]
        .as_str()
        .is_some_and(|code| BLOCKED_CODES.contains(&code));
    match body["status"].as_str() {
        Some("failed") => {
            let kind = match message {
                _ if blocked => ProviderFailureKind::Declined,
                Some(text) if is_safety(text) => ProviderFailureKind::Declined,
                Some(text) if region_limited(text) => ProviderFailureKind::NotAllowed,
                _ => ProviderFailureKind::ProviderDown,
            };
            ProviderFailure::new(kind, said(message))
        }
        Some(other) => ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!(
                "Gemini Transcribe stopped before the transcript was done ({other}), so it may \
                 be billed"
            ),
        ),
        None => unexpected("the answer has no status"),
    }
}

/// Reads a finished transcription: its words in order, each with when it
/// is heard. A recording with no speech has no words; text without word
/// times is a failure, since nothing can be checked against it.
pub fn parse_transcription(response: &HttpResponse) -> Result<Transcript, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable transcript: {error}")))?;
    if body["status"]
        .as_str()
        .is_some_and(|status| status != "completed")
    {
        return Err(ended(&body));
    }
    let texts: Vec<&Value> = output_blocks(&body)
        .filter(|block| block["type"].as_str() == Some("text"))
        .collect();
    if texts.is_empty() {
        return Err(unusable("the answer has no transcript"));
    }
    let mut words = Vec::new();
    let mut speakers = Vec::new();
    let mut said = false;
    for block in texts {
        said |= block["text"]
            .as_str()
            .is_some_and(|text| !text.trim().is_empty());
        let infos = block["annotations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["type"].as_str() == Some("word_info"));
        for entry in infos {
            let Some(text) = entry["text"].as_str().map(str::trim) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            let start = offset(&entry["start_offset"])
                .ok_or_else(|| unusable("a word's time is not a time"))?;
            let end = offset(&entry["end_offset"])
                .ok_or_else(|| unusable("a word's time is not a time"))?;
            words.push(HeardWord {
                text: text.to_owned(),
                start,
                end: end.max(start),
            });
            speakers.push(
                entry["speaker"]
                    .as_str()
                    .filter(|label| !label.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    if said && words.is_empty() {
        return Err(unusable("the transcript has no word times"));
    }
    if speakers.iter().all(Option::is_none) {
        speakers.clear();
    }
    Ok(Transcript {
        words,
        speakers,
        sounds: Vec::new(),
        model: body["model"]
            .as_str()
            .filter(|model| model.starts_with(MODEL))
            .unwrap_or(MODEL)
            .to_owned(),
    })
}

/// A refused transcription: Google's usual errors, except that a refusal
/// for where the user is says so, and is not sent again.
fn refused(response: &HttpResponse) -> ProviderFailure {
    let failure = google_failure(response);
    if matches!(response.status, 400 | 403) && region_limited(&failure.detail) {
        return ProviderFailure::new(
            ProviderFailureKind::NotAllowed,
            format!(
                "Google does not transcribe for this account's region ({})",
                failure.detail
            ),
        );
    }
    failure
}

/// Transcribes recordings with Gemini Transcribe over HTTPS.
pub struct GeminiTranscription<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl GeminiTranscription {
    /// Uploading fifteen minutes of WAV over a slow connection takes a
    /// while; the transcription itself is quick.
    pub const TIMEOUT: Duration = Duration::from_secs(30 * 60);
    /// The words of the longest capture, with headroom.
    pub const MAX_BODY_BYTES: u64 = 32 * 1024 * 1024;

    pub fn new() -> Self {
        Self::with_transport(
            UreqTransport::for_paid_calls(Self::TIMEOUT).with_max_body(Self::MAX_BODY_BYTES),
        )
    }
}

impl Default for GeminiTranscription {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GeminiTranscription<T> {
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

    /// A free call (upload, status, delete), sent again after a busy
    /// answer.
    fn send_free(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        self.backoff
            .send(&self.transport, request, &self.sleep)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))
    }

    /// Uploads `audio` and waits until Google has it: its file name (to
    /// delete it) and address (to hear it).
    fn upload(
        &self,
        key: &ApiKey,
        audio: &[u8],
        mime: &str,
    ) -> Result<(String, String), ProviderFailure> {
        let start = self.send_free(&upload_start_request(key, audio.len(), mime))?;
        if !(200..=299).contains(&start.status) {
            return Err(google_failure(&start));
        }
        // Its bytes go only to Google's own API host.
        let url = start
            .header("x-goog-upload-url")
            .filter(|url| url.starts_with(API_HOST))
            .ok_or_else(|| unexpected("Google gave no address to upload the recording to"))?
            .to_owned();
        let uploaded = self.send_free(&upload_bytes_request(&url, audio))?;
        if !(200..=299).contains(&uploaded.status) {
            return Err(google_failure(&uploaded));
        }
        let mut file = parse_file(&uploaded)?;
        for _ in 0..FILE_CHECKS {
            match file.state {
                FileState::Active => return Ok((file.name, file.uri)),
                FileState::Failed(why) => {
                    self.forget(key, &file.name);
                    return Err(unexpected(format!(
                        "Google could not take the recording: {why}"
                    )));
                }
                FileState::Processing => {}
            }
            (self.sleep)(FILE_CHECK_DELAY);
            let asked = self.send_free(&with_key(
                HttpRequest::get(format!("{API_URL}/{}", file.name)),
                key,
            ))?;
            if !(200..=299).contains(&asked.status) {
                self.forget(key, &file.name);
                return Err(google_failure(&asked));
            }
            file = match parse_file(&asked) {
                Ok(file) => file,
                Err(failure) => {
                    self.forget(key, &file.name);
                    return Err(failure);
                }
            };
        }
        match file.state {
            FileState::Active => Ok((file.name, file.uri)),
            // Uploaded again on the queue's next try: uploads are free.
            _ => {
                self.forget(key, &file.name);
                Err(ProviderFailure::new(
                    ProviderFailureKind::ProviderDown,
                    "Google is still processing the recording",
                ))
            }
        }
    }

    /// Deletes an upload once it is no longer needed. Google deletes it by
    /// itself after 48 hours, so a delete that fails changes nothing.
    fn forget(&self, key: &ApiKey, name: &str) {
        if !is_resource_name(name) {
            return;
        }
        let request = with_key(HttpRequest::delete(format!("{API_URL}/{name}")), key);
        let _ = self.send_free(&request);
    }

    /// The paid call: sent once, again only after an answer in Google's
    /// words that started nothing.
    fn hear(&self, request: &HttpRequest) -> Result<Transcript, ProviderFailure> {
        let response = self
            .backoff
            .send_paid(&self.transport, request, own_words, &self.sleep)?;
        if !(200..=299).contains(&response.status) {
            return Err(refused(&response));
        }
        parse_transcription(&response)
    }
}

impl<T: Transport> SpeechTranscriber for GeminiTranscription<T> {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn offer(&self) -> TranscriptionOffer {
        TranscriptionOffer {
            extras: TranscriptionExtras {
                speakers: true,
                sounds: false,
            },
            longest: LONGEST_WITH_SPEAKERS,
        }
    }

    fn transcribe(
        &self,
        key: &ApiKey,
        request: &TranscriptionRequest<'_>,
    ) -> Result<Transcript, ProviderFailure> {
        let mime = audio_type(request.file_name).ok_or_else(|| {
            ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!(
                    "Gemini Transcribe does not read {} (WAV, MP3, AIFF, AAC, OGG, FLAC, M4A, \
                     Opus or WebM)",
                    request.file_name
                ),
            )
        })?;
        if request.audio.is_empty() {
            return Err(unexpected("the recording is empty"));
        }
        if request.audio.len() <= MAX_INLINE_AUDIO_BYTES {
            return self.hear(&transcription_request(
                key,
                AudioSource::Inline(request.audio),
                mime,
                request.language,
                request.extras.speakers,
            ));
        }
        if request.audio.len() > MAX_AUDIO_BYTES {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "the recording is too large to send to Google",
            ));
        }
        let (name, uri) = self.upload(key, request.audio, mime)?;
        let heard = self.hear(&transcription_request(
            key,
            AudioSource::Uploaded(&uri),
            mime,
            request.language,
            request.extras.speakers,
        ));
        self.forget(key, &name);
        heard
    }
}
