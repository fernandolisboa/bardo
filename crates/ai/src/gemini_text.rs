//! Text generation with the Gemini API (#566, ADR-0061,
//! `docs/spec/openai-and-google.md`), on `Provider::Gemini`'s key.
//!
//! The same rules as the Claude and OpenAI adapters (`claude.rs`,
//! `openai.rs`), on Google's protocol: one `streamGenerateContent` request
//! per generation, read as Gemini streams it (`alt=sse`); the limit is on
//! silence, not on the whole answer; a request that left is never sent
//! again by itself (ADR-0030), so one whose answer never arrives, stops
//! midway or cannot be read is a lost answer; a request whose job was
//! cancelled is given up as soon as the adapter is told (ADR-0034).
//!
//! The answer goes through `generateContent`, which Google keeps fully
//! supported beside its newer Interactions API and which serves the
//! Gemini 4 models; the other Gemini adapters (pictures, video analysis)
//! speak it too. JSON output uses `responseJsonSchema`, which takes the
//! port's schema as written. `TextEffort` is the thinking level, whose
//! tokens Gemini bills as output and counts inside `maxOutputTokens`.
//!
//! The main models cache prompts by themselves, and from 2027-01-12 Google
//! bills what they write to the cache at 1.25 times plain input. Bardo's
//! requests seldom share a beginning, so each asks for no writes
//! (`cacheControl`). What is still read from the cache is priced below plain
//! input (`cachedContentTokenCount`, a part of the prompt's count).

use std::io::BufReader;
use std::time::Duration;

use bardo_domain::{
    ApiKey, GeneratedText, Provider, ProviderFailure, ProviderFailureKind, Stop, TextEffort,
    TextFormat, TextGenerator, TextModel, TextRequest,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::claude::{buffered, comes_whole, pause};
use crate::gemini_stream::{self, StreamEnd, StreamedAnswer, asked_wait, error_of, for_the_day};
use crate::http::{
    GIVEN_UP_UNSENT, HttpRequest, HttpResponse, StreamedResponse, Transport, UreqTransport,
};
use crate::idle::Watched;
use crate::key_check::failure;
use crate::retry::{Backoff, PaidAnswer, Sleeper, lost_upstream, thread_sleeper, unanswered};

pub const MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";

/// The main models the user chooses among, the default first (read on
/// 2026-12-22): `gemini-4-neon` (US$ 3 / 15 per million tokens), the faster
/// one, the stronger reasoner `gemini-4-carbon` (4 / 20), and
/// `gemini-helium` (1.50 / 7.50), for everyday work at half the default's
/// price.
pub const MAIN_MODELS: [&str; 3] = ["gemini-4-neon", "gemini-4-carbon", "gemini-helium"];
/// The main model until the user chooses another.
pub const MODEL: &str = MAIN_MODELS[0];
/// The quick model, for short answers that read and point (#421).
pub const QUICK_MODEL: &str = "gemini-3.5-flash-lite";

/// Models Google no longer offers, each with the main model that takes its
/// place, as Google's deprecations page names it (read on 2026-12-13).
/// Only replacements Bardo offers are listed: `gemini-4-argon` stops being
/// selectable on 2026-12-15, and Google routes its requests to
/// `gemini-4-carbon`.
pub const RETIRED: [(&str, &str); 1] = [("gemini-4-argon", "gemini-4-carbon")];

/// The main model a saved choice names, read at the time it is used: an
/// offered model as it is, a retired one as the model that took its place.
/// `None` for a model Bardo does not know, which the caller must not
/// replace with another by itself.
pub fn main_model(saved: &str) -> Option<&'static str> {
    let saved = saved.trim();
    MAIN_MODELS
        .into_iter()
        .find(|model| *model == saved)
        .or_else(|| {
            RETIRED
                .into_iter()
                .find(|(retired, _)| *retired == saved)
                .map(|(_, replacement)| replacement)
        })
}

/// Room for thinking plus the answer; generous so an answer is never cut.
pub const MAX_TOKENS: u32 = 16_000;
/// Enough thinking for creative work without paying for deep thinking.
pub const EFFORT: &str = "medium";
/// For the requests a whole video is built on: more thinking first.
pub const CAREFUL_EFFORT: &str = "high";
/// Room for that thinking on top of the answer.
pub const CAREFUL_MAX_TOKENS: u32 = 32_000;
/// The least thinking asked of the main models. The Gemini 4 ones do not
/// take `minimal`; Helium does, and is asked for the same as they are.
pub const LOWEST_EFFORT: &str = "low";
/// The least thinking the quick model takes, near none.
pub const QUICK_LOWEST_EFFORT: &str = "minimal";
/// Room for a short answer and the little thinking before it. Thinking is
/// billed as output, so this keeps the most a call can cost small.
pub const LOWEST_MAX_TOKENS: u32 = 3_000;
/// The most every offered model writes in one answer, thinking included.
pub const MAX_OUTPUT_TOKENS: u32 = 65_536;

/// The thinking level and the usual token limit for `effort` on `model`.
pub fn effort_settings(effort: TextEffort, model: &str) -> (&'static str, u32) {
    match effort {
        TextEffort::Everyday => (EFFORT, MAX_TOKENS),
        TextEffort::Careful => (CAREFUL_EFFORT, CAREFUL_MAX_TOKENS),
        TextEffort::Lowest if model == QUICK_MODEL => (QUICK_LOWEST_EFFORT, LOWEST_MAX_TOKENS),
        TextEffort::Lowest => (LOWEST_EFFORT, LOWEST_MAX_TOKENS),
    }
}

/// The token limit of a request, as on Claude: the usual one, or four
/// times a known answer's size, never less than the usual limit nor more
/// than the model writes. Room that is not used is not billed.
pub fn max_output_tokens(effort: TextEffort, answer_tokens: Option<u64>) -> u32 {
    let (_, usual) = effort_settings(effort, MODEL);
    let Some(answer) = answer_tokens else {
        return usual;
    };
    u32::try_from(answer.saturating_mul(4))
        .unwrap_or(MAX_OUTPUT_TOKENS)
        .clamp(usual, MAX_OUTPUT_TOKENS)
}

/// The streamed content-generation request for `request`, to `model`.
pub fn content_request(
    key: &ApiKey,
    request: &TextRequest,
    model: &str,
) -> Result<HttpRequest, ProviderFailure> {
    let (level, _) = effort_settings(request.effort, model);
    let mut config = json!({
        "maxOutputTokens": max_output_tokens(request.effort, request.answer_tokens),
        "thinkingConfig": { "thinkingLevel": level },
    });
    match &request.format {
        TextFormat::Prose => config["responseMimeType"] = json!("text/plain"),
        TextFormat::Json { schema } => {
            let schema: Value = serde_json::from_str(schema)
                .map_err(|error| unexpected(format!("invalid output schema: {error}")))?;
            config["responseMimeType"] = json!("application/json");
            config["responseJsonSchema"] = schema;
        }
    }
    // Pictures first, each after its label when it has one, then the task
    // about them.
    let mut parts: Vec<Value> = Vec::new();
    for image in &request.images {
        if let Some(label) = image.label.as_ref().filter(|label| !label.is_empty()) {
            parts.push(json!({ "text": label }));
        }
        parts.push(json!({
            "inlineData": {
                "mimeType": image.format.mime(),
                "data": base64::engine::general_purpose::STANDARD.encode(&image.bytes),
            }
        }));
    }
    parts.push(json!({ "text": request.prompt }));
    let mut body = json!({
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": config,
    });
    // Gemini refuses an empty text part.
    if !request.instructions.trim().is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": request.instructions }] });
    }
    // Only the main models can bill what they write to the prompt cache.
    if MAIN_MODELS.contains(&model) {
        body["cacheControl"] = json!({ "mode": "OFF" });
    }
    Ok(HttpRequest::post_json(
        format!("{MODELS_URL}/{model}:streamGenerateContent?alt=sse"),
        body.to_string(),
    )
    .header("x-goog-api-key", key.expose()))
}

/// Whether an error body is the Gemini API's own: `{"error": {"status":
/// ...}}`.
fn own_words(body: &Value) -> bool {
    body["error"]["status"].is_string()
}

/// The longest provider message kept in a failure.
const MAX_DETAIL_CHARS: usize = 500;

fn detail(message: &str, otherwise: impl FnOnce() -> String) -> String {
    let message = message.trim();
    if message.is_empty() {
        return otherwise();
    }
    let mut kept: String = message.chars().take(MAX_DETAIL_CHARS).collect();
    if kept.len() < message.len() {
        kept.push('…');
    }
    kept
}

/// The failure an error status means, in Google's words.
fn refused(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let message = detail(
        body["error"]["message"].as_str().unwrap_or_default(),
        || format!("HTTP {}", response.status),
    );
    match (response.status, body["error"]["status"].as_str()) {
        // A country Gemini does not serve, or billing a paid model needs.
        (400, Some("FAILED_PRECONDITION")) | (404, _) => {
            ProviderFailure::new(ProviderFailureKind::NotAllowed, message)
        }
        // The prepaid credit is used up: nothing lifts it but more credit.
        // The Google route may move it to the plan when the user said so
        // (#578).
        (402, _) => ProviderFailure::new(ProviderFailureKind::LimitReached, message)
            .limited(bardo_domain::LimitReason::CreditsUsedUp),
        // A bad key, a key that may not call it, a quota, an outage: as on
        // every Gemini endpoint.
        _ => failure(Provider::Gemini, response),
    }
}

/// The failure of an error that took the place of an answer before any of
/// it was written, by its status.
fn stream_error_kind(status: &str) -> ProviderFailureKind {
    match status {
        "UNAVAILABLE" | "INTERNAL" => ProviderFailureKind::ProviderDown,
        "RESOURCE_EXHAUSTED" => ProviderFailureKind::LimitReached,
        "UNAUTHENTICATED" => ProviderFailureKind::Rejected,
        "PERMISSION_DENIED" | "FAILED_PRECONDITION" | "NOT_FOUND" => {
            ProviderFailureKind::NotAllowed
        }
        _ => ProviderFailureKind::Unexpected,
    }
}

/// Whether an error that took the place of an answer asks to come back
/// shortly: Gemini started nothing. With what it asked for the wait.
fn comes_back_shortly(answer: &StreamedAnswer) -> Option<(Option<Duration>, bool)> {
    match &answer.end {
        StreamEnd::Failed {
            status,
            asked_wait,
            for_the_day,
            ..
        } if !answer.started() && (status == "UNAVAILABLE" || status == "RESOURCE_EXHAUSTED") => {
            Some((*asked_wait, *for_the_day))
        }
        _ => None,
    }
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

fn declined(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Declined, detail)
}

/// A stream that stopped after Gemini began to answer: a lost answer, with
/// no count of what it used (only the end's count is whole).
fn stopped_midway(detail: &str) -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::AnswerLost,
        format!("the answer stopped midway, and Gemini bills what it wrote of it ({detail})"),
    )
}

/// A request given up before it was sent: nothing is billed for it.
fn not_sent() -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unreachable, GIVEN_UP_UNSENT)
}

fn not_sent_again() -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::Unreachable,
        "Gemini was busy and started nothing, and the wait to send the request again was given up",
    )
}

/// An answer given up after its request left: a lost answer.
fn given_up(answer: &StreamedAnswer) -> ProviderFailure {
    if answer.started() {
        stopped_midway("given up while Gemini was writing it")
    } else {
        ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "Gemini took the request and its answer was given up before it began, so it may have written and billed part of one",
        )
    }
}

/// A successful answer that came whole instead of streamed: one
/// `GenerateContentResponse`, or an error in its place. One that cannot be
/// read is a lost answer: Gemini wrote it.
fn parse_whole(response: &HttpResponse) -> Result<StreamedAnswer, ProviderFailure> {
    let body: Value = serde_json::from_str(response.body.trim_start_matches('\u{feff}'))
        .map_err(|_| crate::retry::unreadable(response.status))?;
    if let Some(failed) = error_of(&body) {
        return Ok(StreamedAnswer::unstarted(failed));
    }
    let mut answer = StreamedAnswer::unstarted(StreamEnd::Complete);
    answer.read_piece(&body);
    if !answer.ended() {
        return Err(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "Gemini took the request and what came back is not a whole answer, so it may have written and billed one",
        ));
    }
    Ok(answer)
}

/// How a request was answered.
enum Answered {
    /// Gemini took the request; the answer as far as it got.
    Answer(Box<StreamedAnswer>),
    /// An error status, with its body.
    Refused(HttpResponse),
}

/// The finish reasons of an answer Gemini's safety rules or policies
/// stopped (Google's `FinishReason`, read on 2026-12-13).
const DECLINED: [&str; 7] = [
    "SAFETY",
    "RECITATION",
    "LANGUAGE",
    "BLOCKLIST",
    "PROHIBITED_CONTENT",
    "SPII",
    "IMAGE_SAFETY",
];

/// What an answer means: its text when it is whole and complete. Every
/// other end says what it used when Gemini counted it, since Gemini bills
/// an answer as it wrote it, usable or not.
pub fn read_answer(answer: StreamedAnswer, asked: &str) -> Result<GeneratedText, ProviderFailure> {
    arrived_whole(&answer)?;
    let model = answer
        .model
        .clone()
        .filter(|model| !model.is_empty())
        .unwrap_or_else(|| asked.to_owned());
    let usage = answer.usage;
    let counted = answer.counted;
    let failed = |failure: ProviderFailure| {
        if counted {
            failure.billed(model.clone(), usage.into())
        } else {
            failure
        }
    };
    if let Some(reason) = &answer.block_reason {
        return Err(failed(declined(format!(
            "Gemini blocked the request ({reason})"
        ))));
    }
    let said = |reason: &str| match &answer.finish_message {
        Some(message) => format!("{reason}: {}", detail(message, String::new)),
        None => reason.to_owned(),
    };
    match answer.finish_reason.as_deref().unwrap_or_default() {
        "STOP" => {}
        // Cut at the token limit; a continuation would be another paid
        // request.
        "MAX_TOKENS" | "CONTINUATION" => {
            return Err(failed(unexpected("the answer was cut at the token limit")));
        }
        reason if DECLINED.contains(&reason) => {
            return Err(failed(declined(format!(
                "Gemini stopped the answer ({})",
                said(reason)
            ))));
        }
        reason => {
            return Err(failed(unexpected(format!(
                "the answer stopped before its end ({})",
                said(reason)
            ))));
        }
    }
    if answer.text.trim().is_empty() {
        return Err(failed(unexpected("the answer has no text")));
    }
    Ok(GeneratedText {
        text: answer.text,
        model,
        usage,
        provider: bardo_domain::Provider::Gemini,
    })
}

/// Whether the answer arrived to its end, whatever it then says.
fn arrived_whole(answer: &StreamedAnswer) -> Result<(), ProviderFailure> {
    match &answer.end {
        StreamEnd::Complete => Ok(()),
        // Nothing was written: the same as the error's HTTP status.
        StreamEnd::Failed {
            status, message, ..
        } if !answer.started() => Err(ProviderFailure::new(
            stream_error_kind(status),
            detail(message, || status.clone()),
        )),
        StreamEnd::Failed {
            status, message, ..
        } => Err(stopped_midway(&format!("{status}: {message}"))),
        StreamEnd::Broken(detail) if !answer.started() => Err(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!(
                "Gemini took the request and no answer arrived, so it may have written and billed one ({detail})"
            ),
        )),
        StreamEnd::Broken(detail) => Err(stopped_midway(detail)),
    }
}

/// Generates text with Gemini over HTTPS.
pub struct GeminiTextGenerator<T = Watched<UreqTransport>> {
    transport: T,
    main: &'static str,
    backoff: Backoff,
    sleep: Sleeper,
}

impl GeminiTextGenerator {
    /// How long connecting may take.
    pub const CONNECT: Duration = Duration::from_secs(30);
    /// How long a request may take to be sent, and Gemini to start
    /// answering it (as for Claude: a path that holds the answer back
    /// until it is whole makes the wait as long as the answer).
    pub const FIRST_ANSWER: Duration = Duration::from_secs(600);
    /// How long a started answer may say nothing. A model may think for
    /// minutes before its first words; giving up on a live answer costs
    /// the whole of it, which is billed.
    pub const SILENCE: Duration = Duration::from_secs(600);
    /// A bound on the whole answer that none reaches.
    pub const WHOLE_ANSWER: Duration = Duration::from_secs(2 * 60 * 60);

    pub fn new() -> Self {
        Self::with_transport(Watched::new(
            UreqTransport::for_streams(Self::CONNECT, Self::FIRST_ANSWER, Self::WHOLE_ANSWER),
            Self::SILENCE,
        ))
    }
}

impl Default for GeminiTextGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GeminiTextGenerator<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            main: MODEL,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Writes every main-model task with `model`, one of [`MAIN_MODELS`].
    pub fn with_main_model(mut self, model: &'static str) -> Self {
        debug_assert!(MAIN_MODELS.contains(&model), "{model} is not offered");
        self.main = model;
        self
    }

    /// Replaces how the adapter waits between retries.
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The model id a request for `model` is sent to.
    pub fn model_id(&self, model: TextModel) -> &'static str {
        match model {
            TextModel::Main => self.main,
            TextModel::Quick => QUICK_MODEL,
        }
    }

    /// How long to wait before sending again after Gemini started nothing,
    /// or `None` when waiting would not help: a daily quota used up, or a
    /// wait longer than the adapter holds a job for, which the queue's own
    /// retry is for. Without a wait asked, the doubling delay.
    fn wait(
        &self,
        retry: u32,
        asked: Option<Duration>,
        for_the_day: bool,
        response: &HttpResponse,
    ) -> Option<Duration> {
        if for_the_day {
            return None;
        }
        match asked {
            Some(asked) if asked > self.backoff.max_delay => None,
            Some(asked) => Some(asked),
            None => Some(self.backoff.delay(retry, response)),
        }
    }

    /// Sends the paid request and reads its answer as it arrives. It goes
    /// again, after a wait, only when Gemini says nothing was started: a
    /// rate limit or an overload, by the status or by an error in place of
    /// the answer, never a daily quota, credit used up, or a wait longer
    /// than the backoff holds. An error status
    /// that is not Gemini speaking is a lost answer. Once `stop` asks,
    /// nothing more is sent, and an answer on its way is given up.
    fn send(&self, http: &HttpRequest, stop: &Stop) -> Result<Answered, ProviderFailure> {
        let mut retry = 0;
        loop {
            if stop.asked() {
                return Err(not_sent());
            }
            let StreamedResponse {
                status,
                headers,
                body,
            } = self
                .transport
                .send_streamed_until(http, stop)
                .map_err(unanswered)?;
            let mut body = BufReader::new(body);
            let (answered, wait) = if (200..=299).contains(&status) {
                let asked = HttpResponse {
                    status,
                    headers: headers.clone(),
                    body: String::new(),
                };
                let answer = match comes_whole(&mut body) {
                    Ok(true) => match parse_whole(&buffered(status, headers, body)) {
                        Ok(answer) => answer,
                        Err(_) if stop.asked() => {
                            StreamedAnswer::unstarted(StreamEnd::Broken("given up".to_owned()))
                        }
                        Err(failure) => return Err(failure),
                    },
                    Ok(false) => gemini_stream::read(body),
                    Err(error) => StreamedAnswer::unstarted(StreamEnd::Broken(error.to_string())),
                };
                if stop.asked() && matches!(answer.end, StreamEnd::Broken(_)) {
                    return Err(given_up(&answer));
                }
                let wait = comes_back_shortly(&answer)
                    .and_then(|(wait, for_the_day)| self.wait(retry, wait, for_the_day, &asked));
                (Answered::Answer(Box::new(answer)), wait)
            } else {
                let response = buffered(status, headers, body);
                let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
                let error = &body["error"];
                let wait = match PaidAnswer::of(status, response.body.as_bytes(), own_words) {
                    PaidAnswer::Lost => return Err(lost_upstream(status)),
                    PaidAnswer::StartedNothing => {
                        self.wait(retry, asked_wait(error), for_the_day(error), &response)
                    }
                    PaidAnswer::Told => None,
                };
                (Answered::Refused(response), wait)
            };
            match wait {
                Some(wait) if retry < self.backoff.retries => {
                    if !pause(&self.sleep, wait, stop) {
                        return Err(not_sent_again());
                    }
                    retry += 1;
                }
                _ => return Ok(answered),
            }
        }
    }
}

impl<T: Transport> TextGenerator for GeminiTextGenerator<T> {
    fn generate_until(
        &self,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let model = self.model_id(request.model);
        let http = content_request(key, request, model)?;
        match self.send(&http, stop)? {
            Answered::Answer(answer) => read_answer(*answer, model),
            Answered::Refused(response) => Err(refused(&response)),
        }
    }
}
