//! Text generation with OpenAI's Responses API (#565, ADR-0061,
//! `docs/spec/openai-and-google.md`).
//!
//! The same rules as the Claude adapter (`claude.rs`), on OpenAI's protocol:
//! one request per generation, read as OpenAI streams it; the limit is on
//! silence, not on the whole answer; a request that left is never sent
//! again by itself (ADR-0030), so one whose answer never arrives, stops
//! midway or cannot be read is a lost answer; a request whose job was
//! cancelled is given up as soon as the adapter is told (ADR-0034).
//!
//! JSON output uses structured outputs with a strict schema
//! (`text.format`): the port already asks for every property required and
//! no others, which is what strict mode accepts. The response is not kept
//! by OpenAI (`store: false`): Bardo never refers to it again. Nor is the
//! prompt written to OpenAI's prompt cache: implicit caching bills the
//! tokens it writes above plain input, and Bardo's requests are seldom
//! sent twice within its lifetime (the same finding as for Claude's,
//! 2026-11-12), so requests ask for explicit caching and place no
//! breakpoint, which OpenAI documents as no caching at all.
//!
//! OpenAI is not yet a provider the user saves a key for: the key comes as
//! a parameter, and its card, rates and route arrive with the slice that
//! lets the user choose OpenAI (#570).

use std::io::BufReader;
use std::time::Duration;

use bardo_domain::{
    ApiKey, GeneratedText, ProviderFailure, ProviderFailureKind, Stop, TextEffort, TextFormat,
    TextGenerator, TextModel, TextRequest,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::claude::{buffered, comes_whole, pause};
use crate::http::{
    GIVEN_UP_UNSENT, HttpRequest, HttpResponse, StreamedResponse, Transport, UreqTransport,
};
use crate::idle::Watched;
use crate::openai_stream::{self, StreamEnd, StreamedAnswer};
use crate::retry::{Backoff, PaidAnswer, Sleeper, lost_upstream, thread_sleeper, unanswered};

/// What the answers of this adapter are recorded under.
const REPORTED_AS: bardo_domain::Provider = bardo_domain::Provider::OpenAi;

pub const RESPONSES_URL: &str = "https://api.openai.com/v1/responses";

/// The main models the user chooses among, the default first (read on
/// 2026-12-13): `gpt-6.2-sol` (US$ 2 / 10 per million tokens) and the
/// stronger `gpt-6.3-astra` (8 / 40).
pub const MAIN_MODELS: [&str; 2] = ["gpt-6.2-sol", "gpt-6.3-astra"];
/// The main model until the user chooses another.
pub const MODEL: &str = MAIN_MODELS[0];
/// The quick model, for short answers that read and point (#421).
pub const QUICK_MODEL: &str = "gpt-6-luna";

/// Models OpenAI no longer serves, each with the main model that takes its
/// place, as OpenAI's deprecations page names it (read on 2026-12-13; all
/// shut down on 2026-12-11). Only replacements Bardo offers are listed.
pub const RETIRED: [(&str, &str); 8] = [
    ("gpt-5", "gpt-6.2-sol"),
    ("gpt-5-2025-08-07", "gpt-6.2-sol"),
    ("gpt-5-pro", "gpt-6.2-sol"),
    ("gpt-5-pro-2025-10-06", "gpt-6.2-sol"),
    ("o3", "gpt-6.2-sol"),
    ("o3-2025-04-16", "gpt-6.2-sol"),
    ("o3-pro", "gpt-6.2-sol"),
    ("o3-pro-2025-06-10", "gpt-6.2-sol"),
];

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

/// Room for reasoning plus the answer; generous so an answer is never cut.
pub const MAX_TOKENS: u32 = 16_000;
/// Enough reasoning for creative work without paying for deep reasoning.
pub const EFFORT: &str = "medium";
/// For the requests a whole video is built on: more reasoning first.
pub const CAREFUL_EFFORT: &str = "high";
/// Room for that reasoning on top of the answer.
pub const CAREFUL_MAX_TOKENS: u32 = 32_000;
/// The least reasoning every offered model takes (`gpt-6.2-sol` and
/// `gpt-6.3-astra` have no `none`).
pub const LOWEST_EFFORT: &str = "low";
/// Room for a short answer and the little reasoning before it. Reasoning
/// is billed as output, so this keeps the most a call can cost small.
pub const LOWEST_MAX_TOKENS: u32 = 3_000;
/// The most every offered model writes in one answer, reasoning included.
pub const MAX_OUTPUT_TOKENS: u32 = 128_000;

/// The reasoning effort and the usual token limit for `effort`.
pub fn effort_settings(effort: TextEffort) -> (&'static str, u32) {
    match effort {
        TextEffort::Everyday => (EFFORT, MAX_TOKENS),
        TextEffort::Careful => (CAREFUL_EFFORT, CAREFUL_MAX_TOKENS),
        TextEffort::Lowest => (LOWEST_EFFORT, LOWEST_MAX_TOKENS),
    }
}

/// The token limit of a request, as on Claude: the usual one, or four
/// times a known answer's size, never less than the usual limit nor more
/// than the model writes. Room that is not used is not billed.
pub fn max_output_tokens(effort: TextEffort, answer_tokens: Option<u64>) -> u32 {
    let (_, usual) = effort_settings(effort);
    let Some(answer) = answer_tokens else {
        return usual;
    };
    u32::try_from(answer.saturating_mul(4))
        .unwrap_or(MAX_OUTPUT_TOKENS)
        .clamp(usual, MAX_OUTPUT_TOKENS)
}

/// The name a JSON answer's format goes by: OpenAI asks for one.
const FORMAT_NAME: &str = "answer";

/// The Responses API request for `request`, to `model`.
pub fn response_request(
    key: &ApiKey,
    request: &TextRequest,
    model: &str,
) -> Result<HttpRequest, ProviderFailure> {
    let mut body = response_body(request, model)?;
    body["max_output_tokens"] = json!(max_output_tokens(request.effort, request.answer_tokens));
    body["prompt_cache_options"] = json!({ "mode": "explicit" });
    Ok(HttpRequest::post_json(RESPONSES_URL, body.to_string())
        .header("authorization", format!("Bearer {}", key.expose())))
}

/// What every Responses request for `request` carries, on the key and on
/// the ChatGPT plan (#572): the model, the instructions, the pictures and
/// the task, streamed, not kept by OpenAI, the reasoning effort and the
/// answer's format. The key's request adds the answer's room and the
/// cache rule, which the plan refuses or does not name.
pub(crate) fn response_body(request: &TextRequest, model: &str) -> Result<Value, ProviderFailure> {
    let (effort, _) = effort_settings(request.effort);
    let format = match &request.format {
        TextFormat::Prose => json!({ "type": "text" }),
        TextFormat::Json { schema } => {
            let schema: Value = serde_json::from_str(schema)
                .map_err(|error| unexpected(format!("invalid output schema: {error}")))?;
            json!({
                "type": "json_schema",
                "name": FORMAT_NAME,
                "strict": true,
                "schema": schema,
            })
        }
    };
    // Pictures first, each after its label when it has one, then the task
    // about them.
    let mut content: Vec<Value> = Vec::new();
    for image in &request.images {
        if let Some(label) = image.label.as_ref().filter(|label| !label.is_empty()) {
            content.push(json!({ "type": "input_text", "text": label }));
        }
        content.push(json!({
            "type": "input_image",
            "image_url": format!(
                "data:{};base64,{}",
                image.format.mime(),
                base64::engine::general_purpose::STANDARD.encode(&image.bytes)
            ),
        }));
    }
    content.push(json!({ "type": "input_text", "text": request.prompt }));
    Ok(json!({
        "model": model,
        "instructions": request.instructions,
        "input": [{ "role": "user", "content": content }],
        "stream": true,
        "store": false,
        "reasoning": { "effort": effort },
        "text": { "format": format },
    }))
}

/// Whether an error body is OpenAI's own: `{"error": {"message": ...}}`.
pub(crate) fn own_words(body: &Value) -> bool {
    body["error"].is_object() && body["error"]["message"].is_string()
}

/// The `code` of an error body, or its `type` when it has none.
pub(crate) fn error_code(body: &Value) -> String {
    let error = &body["error"];
    error["code"]
        .as_str()
        .or(error["type"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// The codes of a 429 that more waiting does not lift: credit, spend or
/// usage used up (OpenAI's error codes, read on 2026-12-13). OpenAI says
/// sending them again restores nothing.
pub(crate) const USED_UP: [&str; 6] = [
    "insufficient_quota",
    "credit_balance_exhausted",
    "organization_spend_limit_exceeded",
    "project_spend_limit_exceeded",
    "api_key_spend_limit_exceeded",
    "organization_usage_limit_exceeded",
];

/// The codes that say OpenAI started nothing and to come back shortly.
const COME_BACK: [&str; 3] = ["rate_limit_exceeded", "slow_down", "server_is_overloaded"];

/// The codes of a request OpenAI's safety rules declined.
const DECLINED: [&str; 4] = [
    "invalid_prompt",
    "bio_policy",
    "misalignment_policy_violation",
    "image_content_policy_violation",
];

/// The longest provider message kept in a failure.
const MAX_DETAIL_CHARS: usize = 500;

pub(crate) fn detail(message: &str, otherwise: impl FnOnce() -> String) -> String {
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

/// The failure an error status means, in OpenAI's words.
pub(crate) fn refused(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let code = error_code(&body);
    let message = detail(
        body["error"]["message"].as_str().unwrap_or_default(),
        || format!("HTTP {}", response.status),
    );
    let kind = match response.status {
        401 => ProviderFailureKind::Rejected,
        // A country OpenAI does not serve, a model the key may not use.
        403 | 404 => ProviderFailureKind::NotAllowed,
        429 => ProviderFailureKind::LimitReached,
        500..=599 => ProviderFailureKind::ProviderDown,
        _ if DECLINED.contains(&code.as_str()) => ProviderFailureKind::Declined,
        _ => ProviderFailureKind::Unexpected,
    };
    let failure = ProviderFailure::new(kind, message);
    match limit_of(&code) {
        Some(reason) if kind == ProviderFailureKind::LimitReached => failure.limited(reason),
        _ => failure,
    }
}

/// Which limit a 429's code names (#572): credit, spend or usage used up,
/// which the OpenAI route may move to the ChatGPT plan, or a rate limit,
/// which passes by itself.
pub(crate) fn limit_of(code: &str) -> Option<bardo_domain::LimitReason> {
    if USED_UP.contains(&code) {
        Some(bardo_domain::LimitReason::CreditsUsedUp)
    } else if code == "rate_limit_exceeded" || code == "slow_down" {
        Some(bardo_domain::LimitReason::RateLimit)
    } else {
        None
    }
}

/// A request OpenAI said it started nothing of (a rate limit, an
/// overload) by an error that opens the stream, by its code.
fn stream_error_kind(code: &str) -> ProviderFailureKind {
    match code {
        "server_is_overloaded" | "server_error" => ProviderFailureKind::ProviderDown,
        code if COME_BACK.contains(&code) || USED_UP.contains(&code) => {
            ProviderFailureKind::LimitReached
        }
        code if DECLINED.contains(&code) => ProviderFailureKind::Declined,
        _ => ProviderFailureKind::Unexpected,
    }
}

/// Whether an `error` event that opens a stream asks to come back shortly.
fn comes_back_shortly(answer: &StreamedAnswer) -> bool {
    !answer.started()
        && matches!(&answer.end, StreamEnd::Failed { code, .. } if COME_BACK.contains(&code.as_str()))
}

pub(crate) fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// A stream that stopped after OpenAI began to answer: a lost answer, with
/// no count of what it used (the stream counts only at its end).
fn stopped_midway(detail: &str) -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::AnswerLost,
        format!("the answer stopped midway, and OpenAI bills what it wrote of it ({detail})"),
    )
}

/// A request given up before it was sent: nothing is billed for it.
fn not_sent() -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unreachable, GIVEN_UP_UNSENT)
}

fn not_sent_again() -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::Unreachable,
        "OpenAI was busy and started nothing, and the wait to send the request again was given up",
    )
}

/// An answer given up after its request left: a lost answer.
fn given_up(answer: &StreamedAnswer) -> ProviderFailure {
    if answer.started() {
        stopped_midway("given up while OpenAI was writing it")
    } else {
        ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "OpenAI took the request and its answer was given up before it began, so it may have written and billed part of one",
        )
    }
}

/// A successful answer that came whole instead of streamed: a response
/// object, or an error in its place. One that cannot be read is a lost
/// answer: OpenAI wrote it.
fn parse_whole(response: &HttpResponse) -> Result<StreamedAnswer, ProviderFailure> {
    let body: Value = serde_json::from_str(response.body.trim_start_matches('\u{feff}'))
        .map_err(|_| crate::retry::unreadable(response.status))?;
    if own_words(&body) && body["object"] != "response" {
        return Ok(StreamedAnswer::unstarted(StreamEnd::Failed {
            code: error_code(&body),
            message: body["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        }));
    }
    let mut answer = StreamedAnswer::unstarted(StreamEnd::Complete);
    answer.read_response(&body);
    if answer.status.is_none() {
        return Err(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "OpenAI took the request and what came back is not an answer, so it may have written and billed one",
        ));
    }
    Ok(answer)
}

/// How a request was answered.
pub(crate) enum Answered {
    /// OpenAI took the request; the answer as far as it got.
    Answer(Box<StreamedAnswer>),
    /// An error status, with its body.
    Refused(HttpResponse),
}

/// What an answer means: its text when it is whole and complete. Every
/// other end says what it used when OpenAI counted it, since OpenAI bills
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
    match answer.status.as_deref() {
        Some("completed") => {}
        Some("incomplete") => {
            return Err(failed(match answer.incomplete_reason.as_deref() {
                Some("max_output_tokens") => unexpected("the answer was cut at the token limit"),
                Some("content_filter") => ProviderFailure::new(
                    ProviderFailureKind::Declined,
                    "OpenAI's moderation stopped the answer",
                ),
                reason => unexpected(format!(
                    "the answer stopped before its end ({})",
                    reason.unwrap_or("no reason given")
                )),
            }));
        }
        Some("failed") => {
            let (code, message) = answer.error.clone().unwrap_or_default();
            let message = detail(&message, || code.clone());
            return Err(failed(match code.as_str() {
                code if DECLINED.contains(&code) => ProviderFailure::new(
                    ProviderFailureKind::Declined,
                    format!("OpenAI declined the request: {message}"),
                ),
                "rate_limit_exceeded" => {
                    ProviderFailure::new(ProviderFailureKind::LimitReached, message)
                }
                // OpenAI failed while it worked on the answer: what it
                // wrote may be billed, so it is not sent again by itself.
                "server_error" | "" => ProviderFailure::new(
                    ProviderFailureKind::AnswerLost,
                    format!(
                        "OpenAI failed while it wrote the answer, so it may have billed part of one ({message})"
                    ),
                ),
                _ => unexpected(message),
            }));
        }
        // An end that carried no response: whatever OpenAI wrote did not
        // arrive, and it may be billed.
        None => {
            return Err(failed(ProviderFailure::new(
                ProviderFailureKind::AnswerLost,
                "OpenAI took the request and what came back is not an answer, so it may have written and billed one",
            )));
        }
        Some(other) => {
            return Err(failed(unexpected(format!("the answer ended as {other}"))));
        }
    }
    // A refusal declines the request, whatever text came before it.
    if !answer.refusal.trim().is_empty() {
        return Err(failed(ProviderFailure::new(
            ProviderFailureKind::Declined,
            format!(
                "OpenAI declined the request: {}",
                detail(&answer.refusal, String::new)
            ),
        )));
    }
    if answer.text.trim().is_empty() {
        return Err(failed(unexpected("the answer has no text")));
    }
    Ok(GeneratedText {
        text: answer.text,
        model,
        usage,
        provider: REPORTED_AS,
    })
}

/// Whether the answer arrived to its end, whatever it then says.
fn arrived_whole(answer: &StreamedAnswer) -> Result<(), ProviderFailure> {
    match &answer.end {
        StreamEnd::Complete => Ok(()),
        // Nothing was generated: the same as the error's HTTP status.
        StreamEnd::Failed { code, message } if !answer.started() => {
            let kind = stream_error_kind(code);
            let failure = ProviderFailure::new(kind, detail(message, || code.clone()));
            Err(match limit_of(code) {
                Some(reason) if kind == ProviderFailureKind::LimitReached => {
                    failure.limited(reason)
                }
                _ => failure,
            })
        }
        StreamEnd::Failed { code, message } => Err(stopped_midway(&format!("{code}: {message}"))),
        StreamEnd::Broken(detail) if !answer.started() => Err(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!(
                "OpenAI took the request and no answer arrived, so it may have written and billed one ({detail})"
            ),
        )),
        StreamEnd::Broken(detail) => Err(stopped_midway(detail)),
    }
}

/// Generates text with OpenAI over HTTPS.
pub struct OpenAiTextGenerator<T = Watched<UreqTransport>> {
    transport: T,
    main: &'static str,
    backoff: Backoff,
    sleep: Sleeper,
}

impl OpenAiTextGenerator {
    /// How long connecting may take.
    pub const CONNECT: Duration = Duration::from_secs(30);
    /// How long a request may take to be sent, and OpenAI to start
    /// answering it (as for Claude: a path that holds the answer back
    /// until it is whole makes the wait as long as the answer).
    pub const FIRST_ANSWER: Duration = Duration::from_secs(600);
    /// How long a started answer may say nothing. A reasoning model may
    /// think for minutes between events; giving up on a live answer costs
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

impl Default for OpenAiTextGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> OpenAiTextGenerator<T> {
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

    /// Sends the paid request: see [`send_paid`].
    fn send(&self, http: &HttpRequest, stop: &Stop) -> Result<Answered, ProviderFailure> {
        send_paid(&self.transport, &self.backoff, &self.sleep, http, stop)
    }
}

/// Sends the paid request and reads its answer as it arrives. It goes
/// again, after a wait, only when OpenAI says nothing was started: a
/// rate limit or an overload, by the status or by an error that opens
/// the stream, never a limit that waiting does not lift, and never
/// when the answer's `x-should-retry` header says not to. An error
/// status that is not OpenAI speaking is a lost answer. Once `stop`
/// asks, nothing more is sent, and an answer on its way is given up.
pub(crate) fn send_paid<T: Transport>(
    transport: &T,
    backoff: &Backoff,
    sleep: &Sleeper,
    http: &HttpRequest,
    stop: &Stop,
) -> Result<Answered, ProviderFailure> {
    send_paid_by(transport, backoff, sleep, http, stop, &KEY_RULES)
}

/// How a route reads OpenAI's refusals while sending (#572): which error
/// bodies are OpenAI's own words, and which codes waiting does not lift.
pub(crate) struct PaidRules {
    pub(crate) own_words: crate::retry::OwnWords,
    /// A 429 or an opening error with one of these codes is not sent
    /// again, whatever its headers say.
    pub(crate) never_wait: &'static [&'static str],
}

/// The API key's rules.
const KEY_RULES: PaidRules = PaidRules {
    own_words,
    never_wait: &USED_UP,
};

/// [`send_paid`] under `rules`.
pub(crate) fn send_paid_by<T: Transport>(
    transport: &T,
    backoff: &Backoff,
    sleep: &Sleeper,
    http: &HttpRequest,
    stop: &Stop,
    rules: &PaidRules,
) -> Result<Answered, ProviderFailure> {
    let mut retry = 0;
    loop {
        if stop.asked() {
            return Err(not_sent());
        }
        let StreamedResponse {
            status,
            headers,
            body,
        } = transport
            .send_streamed_until(http, stop)
            .map_err(unanswered)?;
        let mut body = BufReader::new(body);
        let asked = HttpResponse {
            status,
            headers: headers.clone(),
            body: String::new(),
        };
        let may_resend = asked.header("x-should-retry") != Some("false");
        let (answered, wait) = if (200..=299).contains(&status) {
            let answer = match comes_whole(&mut body) {
                Ok(true) => match parse_whole(&buffered(status, headers, body)) {
                    Ok(answer) => answer,
                    Err(_) if stop.asked() => {
                        StreamedAnswer::unstarted(StreamEnd::Broken("given up".to_owned()))
                    }
                    Err(failure) => return Err(failure),
                },
                Ok(false) => openai_stream::read(body),
                Err(error) => StreamedAnswer::unstarted(StreamEnd::Broken(error.to_string())),
            };
            if stop.asked() && matches!(answer.end, StreamEnd::Broken(_)) {
                return Err(given_up(&answer));
            }
            let wait = (comes_back_shortly(&answer) && may_resend).then(|| {
                let mut busy = asked;
                busy.status = 503;
                backoff.delay(retry, &busy)
            });
            (Answered::Answer(Box::new(answer)), wait)
        } else {
            let response = buffered(status, headers, body);
            let used_up = serde_json::from_str::<Value>(&response.body)
                .is_ok_and(|body| rules.never_wait.contains(&error_code(&body).as_str()));
            let wait = match PaidAnswer::of(status, response.body.as_bytes(), rules.own_words) {
                PaidAnswer::Lost => return Err(lost_upstream(status)),
                _ if status >= 500 && !may_resend => {
                    return Err(ProviderFailure::new(
                        ProviderFailureKind::AnswerLost,
                        format!(
                            "OpenAI failed and asks not to be sent the request again, so it may have written and billed part of an answer (HTTP {status})"
                        ),
                    ));
                }
                PaidAnswer::StartedNothing if may_resend && !used_up => {
                    Some(backoff.delay(retry, &response))
                }
                PaidAnswer::StartedNothing | PaidAnswer::Told => None,
            };
            (Answered::Refused(response), wait)
        };
        match wait {
            Some(wait) if retry < backoff.retries => {
                if !pause(sleep, wait, stop) {
                    return Err(not_sent_again());
                }
                retry += 1;
            }
            _ => return Ok(answered),
        }
    }
}

impl<T: Transport> TextGenerator for OpenAiTextGenerator<T> {
    fn generate_until(
        &self,
        key: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let model = self.model_id(request.model);
        let http = response_request(key, request, model)?;
        match self.send(&http, stop)? {
            Answered::Answer(answer) => read_answer(*answer, model),
            Answered::Refused(response) => Err(refused(&response)),
        }
    }
}
