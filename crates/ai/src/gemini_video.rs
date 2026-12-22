//! Video analysis with Gemini (`docs/spec/learned-styles.md`, ADR-0052):
//! the one provider Bardo uses that reads a video's pictures and sound
//! together.
//!
//! A file is **staged** through the Files API with the resumable upload
//! protocol, a chunk per request, so an upload shows progress and stops
//! between two chunks. The **analysis** waits until Google has processed
//! the file, then asks `models.generateContent` for an answer in a JSON
//! schema, with the excerpt as offsets on the video part. The file is
//! **removed** by a call of its own; Google removes it by itself after 48
//! hours in any case.
//!
//! Checked against the Gemini API documentation on 2026-12-22: the model
//! is `gemini-helium`, a second of video is about 100 tokens at the
//! default resolution (66 for its frame at one frame a second, 32 for its
//! sound, and metadata), and `maxOutputTokens` bounds thinking and answer
//! together.
//!
//! A public **YouTube video** (#386) is read by Gemini from its address,
//! given as the video part's `fileUri` with the excerpt's offsets: the
//! YouTube URL feature, in preview and free of charge when checked on
//! 2026-12-03, for public videos only (not private or unlisted ones). An
//! end offset past the video's end is cut there by Gemini. Bardo sends
//! nothing to YouTube: the one request is `models.generateContent`, and
//! the address in it is always rebuilt from the video's id. It is
//! estimated at the token rate all the same, so the estimate stays a
//! ceiling when the feature starts to be billed.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::time::Duration;

use bardo_domain::{
    AnalysisAnswer, AnalysisRequest, AnalysisSource, ApiKey, Metered, Provider, ProviderFailure,
    ProviderFailureKind, StagedSource, Staging, Stop, VideoAnalyst, VideoFile,
};
use serde_json::{Value, json};

use crate::http::{
    GIVEN_UP_UNSENT, HttpRequest, HttpResponse, Method, Transport, TransportError, UreqTransport,
};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

const API_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const UPLOAD_URL: &str = "https://generativelanguage.googleapis.com/upload/v1beta/files";
pub const MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// The analysis model.
pub const ANALYSIS_MODEL: &str = "gemini-helium";
/// The size of one chunk of an upload, unless the API asks for another
/// granularity.
pub const CHUNK_BYTES: u64 = 8 * 1024 * 1024;
/// How long Google keeps a file that was never removed.
pub const KEEPS_FOR: Duration = Duration::from_secs(48 * 60 * 60);
/// What a second of video is counted as when an analysis is estimated:
/// 66 tokens for its frame, 32 for its sound, and room for the metadata
/// Google adds, so the estimate stays a ceiling.
pub const VIDEO_TOKENS_PER_SECOND: u64 = 110;
/// Characters per token for the instructions and the schema, counted
/// short so the estimate stays a ceiling.
const CHARS_PER_TOKEN: u64 = 3;
/// Tokens of the request around the instructions and the video.
const REQUEST_TOKENS: u64 = 64;
/// What every upload is called at the provider: never the file's name or
/// anything the user typed.
const DISPLAY_NAME: &str = "bardo-analysis";
/// How often the file's state is asked while Google processes it.
const POLL: Duration = Duration::from_secs(2);
/// How long a file may take to be processed.
const PROCESSING_LIMIT: Duration = Duration::from_secs(15 * 60);
/// How many times an upload asks where it is and goes on after a chunk
/// got no usable answer.
const UPLOAD_RECOVERIES: u32 = 3;

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

fn declined(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Declined, detail)
}

fn given_up() -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unreachable, GIVEN_UP_UNSENT)
}

/// A call that costs nothing and got no answer: safe to make again.
fn unreachable(error: TransportError) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unreachable, error.0)
}

/// Whether an error body is the Gemini API's own.
fn own_words(body: &Value) -> bool {
    body["error"]["status"].is_string()
}

/// The address of a staged file, when its name is one the Files API
/// gives (`files/` and an id of letters, digits and hyphens). A name read
/// back from a checkpoint is checked before it becomes part of an address.
fn file_url(name: &str) -> Result<String, ProviderFailure> {
    let id = name.strip_prefix("files/").unwrap_or_default();
    let plain = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !plain {
        return Err(unexpected("not a name the Files API gives"));
    }
    Ok(format!("{API_URL}/files/{id}"))
}

/// The request that opens a resumable upload of `bytes` bytes of `mime`.
pub fn start_request(key: &ApiKey, bytes: u64, mime: &str) -> HttpRequest {
    HttpRequest::post_json(
        UPLOAD_URL,
        json!({ "file": { "display_name": DISPLAY_NAME } }).to_string(),
    )
    .header("x-goog-api-key", key.expose())
    .header("x-goog-upload-protocol", "resumable")
    .header("x-goog-upload-command", "start")
    .header("x-goog-upload-header-content-length", bytes.to_string())
    .header("x-goog-upload-header-content-type", mime)
}

/// The request that sends one chunk at `offset`; the last one finalizes
/// the upload.
pub fn chunk_request(upload_url: &str, chunk: Vec<u8>, offset: u64, last: bool) -> HttpRequest {
    HttpRequest {
        method: Method::Post,
        url: upload_url.to_owned(),
        headers: Vec::new(),
        body: Some(chunk),
    }
    .header("x-goog-upload-offset", offset.to_string())
    .header(
        "x-goog-upload-command",
        if last { "upload, finalize" } else { "upload" },
    )
}

/// The request that asks an upload how many bytes it holds.
fn query_request(upload_url: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Post,
        url: upload_url.to_owned(),
        headers: Vec::new(),
        body: None,
    }
    .header("x-goog-upload-command", "query")
}

/// The request that gives an upload up.
fn cancel_request(upload_url: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Post,
        url: upload_url.to_owned(),
        headers: Vec::new(),
        body: None,
    }
    .header("x-goog-upload-command", "cancel")
}

/// The video part's `fileData`: a staged file by its address at the
/// Files API, or a YouTube video by the address rebuilt from its id.
fn file_data(source: &AnalysisSource) -> Result<Value, ProviderFailure> {
    Ok(match source {
        AnalysisSource::Staged(staged) => {
            json!({ "mimeType": staged.mime, "fileUri": file_url(&staged.name)? })
        }
        AnalysisSource::Address(video) => json!({ "fileUri": video.address() }),
        // Gemini reads a staged file or an address, never one on the
        // computer: refused before anything is sent.
        AnalysisSource::Local(_) => return Err(unexpected("Gemini reads no local file")),
    })
}

/// The request that analyses `request`'s source: its staged file or its
/// YouTube video.
pub fn analysis_request(
    key: &ApiKey,
    request: &AnalysisRequest,
) -> Result<HttpRequest, ProviderFailure> {
    let schema: Value = serde_json::from_str(&request.schema)
        .map_err(|error| unexpected(format!("the answer's schema is not JSON: {error}")))?;
    let excerpt = request.excerpt;
    let body = json!({
        "systemInstruction": { "parts": [{ "text": request.instructions }] },
        "contents": [{
            "role": "user",
            "parts": [
                {
                    "fileData": file_data(&request.source)?,
                    // One frame a second, all of them read, so the tokens
                    // follow the excerpt's length. Only this mode takes
                    // offsets, and Helium's own default is another, so it
                    // is said rather than left to Google's fallback.
                    "mediaProcessing": "STATIC",
                    "videoMetadata": {
                        "startOffset": format!("{}s", excerpt.start.as_secs()),
                        "endOffset": format!("{}s", excerpt.start.as_secs() + excerpt.seconds()),
                    },
                },
                { "text": "Analyse this video as instructed." },
            ],
        }],
        // Every video is read once: nothing to keep in the prompt cache,
        // whose writes Google bills above plain input from 2027-01-12.
        "cacheControl": { "mode": "OFF" },
        "generationConfig": {
            "responseMimeType": "application/json",
            "responseJsonSchema": schema,
            "maxOutputTokens": request.answer_tokens,
            "thinkingConfig": { "thinkingLevel": "low" },
        },
    });
    Ok(HttpRequest::post_json(
        format!("{MODELS_URL}/{ANALYSIS_MODEL}:generateContent"),
        body.to_string(),
    )
    .header("x-goog-api-key", key.expose()))
}

/// The tokens an answer counted: thinking is billed as output.
fn usage(usage: &Value) -> Metered {
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    Metered {
        input_tokens: count("promptTokenCount"),
        output_tokens: count("candidatesTokenCount") + count("thoughtsTokenCount"),
        ..Metered::default()
    }
}

/// Reads a successful answer: the text the model wrote, the model and
/// the tokens counted. A blocked request, an answer cut at its limit or
/// one with no text is a failure that says what it used.
pub fn parse_analysis(response: &HttpResponse) -> Result<AnalysisAnswer, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable response: {error}")))?;
    let model = body["modelVersion"]
        .as_str()
        .unwrap_or(ANALYSIS_MODEL)
        .to_owned();
    let usage = usage(&body["usageMetadata"]);
    let failed = |failure: ProviderFailure| {
        if usage == Metered::default() {
            failure
        } else {
            failure.billed(model.clone(), usage)
        }
    };
    if let Some(reason) = body["promptFeedback"]["blockReason"].as_str() {
        return Err(failed(declined(format!(
            "Gemini blocked the video ({reason})"
        ))));
    }
    let candidate = &body["candidates"][0];
    let text: String = candidate["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| !part["thought"].as_bool().unwrap_or(false))
        .filter_map(|part| part["text"].as_str())
        .collect();
    match candidate["finishReason"].as_str().unwrap_or_default() {
        "" | "STOP" | "FINISH_REASON_UNSPECIFIED" => {}
        "MAX_TOKENS" => {
            return Err(failed(unexpected(
                "the analysis was cut at its token limit",
            )));
        }
        reason => {
            return Err(failed(declined(format!(
                "Gemini wrote no analysis ({reason})"
            ))));
        }
    }
    if text.trim().is_empty() {
        return Err(failed(unexpected("the answer has no analysis")));
    }
    Ok(AnalysisAnswer { text, model, usage })
}

/// Analyses videos with Gemini over HTTPS.
pub struct GeminiVideoAnalyst<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
    chunk_bytes: u64,
}

impl GeminiVideoAnalyst {
    /// Bounds each request: a chunk of the upload on a slow line, or an
    /// analysis of an hour of video.
    pub const TIMEOUT: Duration = Duration::from_secs(600);

    pub fn new() -> Self {
        Self::with_transport(UreqTransport::for_paid_calls(Self::TIMEOUT))
    }
}

impl Default for GeminiVideoAnalyst {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GeminiVideoAnalyst<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
            chunk_bytes: CHUNK_BYTES,
        }
    }

    /// Replaces how the adapter waits (tests record the waits instead).
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    /// Uploads in chunks of this size (tests stage a few bytes).
    pub fn with_chunk_bytes(mut self, bytes: u64) -> Self {
        self.chunk_bytes = bytes.max(1);
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Sends a call that costs nothing to repeat.
    fn send_free(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        self.backoff
            .send(&self.transport, request, &self.sleep)
            .map_err(unreachable)
    }

    /// Where an upload is after a chunk got no usable answer: the bytes
    /// it holds, or the answer of an upload that finished meanwhile.
    fn resume_at(&self, upload_url: &str) -> Result<Result<u64, HttpResponse>, ProviderFailure> {
        let response = self.send_free(&query_request(upload_url))?;
        if !(200..=299).contains(&response.status) {
            return Err(failure(Provider::Gemini, &response));
        }
        match response.header("x-goog-upload-status") {
            Some("final") => Ok(Err(response)),
            Some("active") => response
                .header("x-goog-upload-size-received")
                .and_then(|size| size.trim().parse::<u64>().ok())
                .map(Ok)
                .ok_or_else(|| unexpected("the upload does not say how much it holds")),
            other => Err(unexpected(format!(
                "the upload cannot go on ({})",
                other.unwrap_or("no status")
            ))),
        }
    }

    /// Waits until Google has processed the staged file.
    fn wait_until_read(
        &self,
        key: &ApiKey,
        staged: &StagedSource,
        stop: &Stop,
    ) -> Result<(), ProviderFailure> {
        let request =
            HttpRequest::get(file_url(&staged.name)?).header("x-goog-api-key", key.expose());
        let mut waited = Duration::ZERO;
        loop {
            if stop.asked() {
                return Err(given_up());
            }
            let response = self.send_free(&request)?;
            if !(200..=299).contains(&response.status) {
                return Err(failure(Provider::Gemini, &response));
            }
            let body: Value = serde_json::from_str(&response.body)
                .map_err(|error| unexpected(format!("unreadable file state: {error}")))?;
            match body["state"].as_str().unwrap_or_default() {
                "ACTIVE" => return Ok(()),
                "PROCESSING" | "STATE_UNSPECIFIED" | "" => {}
                state => {
                    let why = body["error"]["message"].as_str().unwrap_or(state);
                    return Err(unexpected(format!(
                        "Gemini could not read the video ({why})"
                    )));
                }
            }
            if waited >= PROCESSING_LIMIT {
                return Err(ProviderFailure::new(
                    ProviderFailureKind::ProviderDown,
                    "Gemini is still processing the video",
                ));
            }
            (self.sleep)(POLL);
            waited += POLL;
        }
    }
}

/// Reads up to `length` bytes of `file` at `offset`.
fn read_chunk(file: &mut File, offset: u64, length: u64) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut chunk = Vec::with_capacity(length as usize);
    file.take(length).read_to_end(&mut chunk)?;
    Ok(chunk)
}

impl<T: Transport> VideoAnalyst for GeminiVideoAnalyst<T> {
    fn model(&self) -> &str {
        ANALYSIS_MODEL
    }

    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn stage_until(
        &self,
        key: &ApiKey,
        file: &VideoFile,
        stop: &Stop,
        progress: &dyn Fn(Staging),
    ) -> Result<StagedSource, ProviderFailure> {
        let files = |error: std::io::Error| unexpected(format!("the file cannot be read: {error}"));
        let mut source = File::open(&file.path).map_err(files)?;
        let total = source.metadata().map_err(files)?.len();
        if total == 0 {
            return Err(unexpected("the file is empty"));
        }
        if stop.asked() {
            return Err(given_up());
        }
        let started = self.send_free(&start_request(key, total, &file.mime))?;
        if !(200..=299).contains(&started.status) {
            return Err(failure(Provider::Gemini, &started));
        }
        let upload_url = started
            .header("x-goog-upload-url")
            .map(str::to_owned)
            .filter(|url| url.starts_with("https://"))
            .ok_or_else(|| unexpected("the upload has no address"))?;
        // Every chunk but the last is a multiple of what the API asks.
        let granularity = started
            .header("x-goog-upload-chunk-granularity")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|granularity| *granularity > 0);
        let chunk_bytes = match granularity {
            Some(granularity) => self.chunk_bytes.div_ceil(granularity) * granularity,
            None => self.chunk_bytes,
        };

        let mut offset = 0u64;
        let mut recoveries = 0u32;
        progress(Staging { sent: 0, total });
        let finalized = loop {
            if stop.asked() {
                // Best effort: an upload never finalized is dropped by
                // Google by itself.
                let _ = self.transport.send(&cancel_request(&upload_url));
                return Err(given_up());
            }
            let chunk = read_chunk(&mut source, offset, chunk_bytes).map_err(files)?;
            let sent = chunk.len() as u64;
            let last = offset + sent >= total;
            if sent == 0 && !last {
                return Err(unexpected("the file got shorter while it was read"));
            }
            let answer = self
                .transport
                .send(&chunk_request(&upload_url, chunk, offset, last));
            let lost = match &answer {
                Ok(response) => Backoff::is_retryable(response),
                Err(_) => true,
            };
            if lost {
                // The chunk may have arrived in whole, in part or not at
                // all: the upload says where it is.
                if recoveries >= UPLOAD_RECOVERIES {
                    return Err(match answer {
                        Ok(response) => failure(Provider::Gemini, &response),
                        Err(error) => unreachable(error),
                    });
                }
                recoveries += 1;
                (self.sleep)(self.backoff.first_delay);
                match self.resume_at(&upload_url)? {
                    Ok(held) => {
                        offset = held.min(total);
                        progress(Staging {
                            sent: offset,
                            total,
                        });
                        continue;
                    }
                    Err(finished) => break finished,
                }
            }
            let response = answer.expect("an answer");
            if !(200..=299).contains(&response.status) {
                return Err(failure(Provider::Gemini, &response));
            }
            offset += sent;
            progress(Staging {
                sent: offset,
                total,
            });
            if last {
                break response;
            }
        };
        let body: Value = serde_json::from_str(&finalized.body)
            .map_err(|error| unexpected(format!("unreadable upload answer: {error}")))?;
        let name = body["file"]["name"]
            .as_str()
            .ok_or_else(|| unexpected("the uploaded file has no name"))?;
        file_url(name)?;
        Ok(StagedSource {
            name: name.to_owned(),
            mime: file.mime.clone(),
        })
    }

    fn analyse_until(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        stop: &Stop,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        let call = analysis_request(key, request)?;
        // A staged file is read by Google before it can be analysed; a
        // YouTube video is read by Gemini within the analysis itself.
        if let AnalysisSource::Staged(staged) = &request.source {
            self.wait_until_read(key, staged, stop)?;
        }
        if stop.asked() {
            return Err(given_up());
        }
        // Billed once read, answered or not: never sent again after an
        // answer that may have been written (ADR-0030).
        let response = self
            .backoff
            .send_paid(&self.transport, &call, own_words, &self.sleep)?;
        if !(200..=299).contains(&response.status) {
            return Err(failure(Provider::Gemini, &response));
        }
        parse_analysis(&response)
    }

    fn remove(&self, key: &ApiKey, staged: &StagedSource) -> Result<(), ProviderFailure> {
        let request =
            HttpRequest::delete(file_url(&staged.name)?).header("x-goog-api-key", key.expose());
        let response = self.send_free(&request)?;
        match response.status {
            200..=299 | 404 => Ok(()),
            _ => Err(failure(Provider::Gemini, &response)),
        }
    }

    fn ceiling(&self, request: &AnalysisRequest) -> Metered {
        let text = (request.instructions.chars().count() + request.schema.chars().count()) as u64;
        Metered {
            input_tokens: request.excerpt.seconds() * VIDEO_TOKENS_PER_SECOND
                + text.div_ceil(CHARS_PER_TOKEN)
                + REQUEST_TOKENS,
            output_tokens: request.answer_tokens,
            ..Metered::default()
        }
    }

    fn keeps_for(&self) -> Duration {
        KEEPS_FOR
    }
}
