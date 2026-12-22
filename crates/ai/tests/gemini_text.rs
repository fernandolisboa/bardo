//! Gemini text generation against recorded responses (see
//! `fixtures/gemini-text/README.md`). No test calls Google.

mod common;

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bardo_ai::GeminiTextGenerator;
use bardo_ai::gemini_text::{MAIN_MODELS, MODEL, MODELS_URL, QUICK_MODEL, main_model};
use bardo_ai::http::{
    HttpRequest, HttpResponse, Method, StreamedResponse, Transport, TransportError,
};
use bardo_ai::idle::Watched;
use bardo_domain::{
    ApiKey, BilledUse, ImageFormat, Metered, Provider, ProviderFailureKind, Stop, TextEffort,
    TextFormat, TextGenerator, TextImage, TextModel, TextRequest, TokenUsage,
};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "AIzaSyTestKeyForBardo0000000000000000";
const SCHEMA: &str = r#"{"type":"object","properties":{"themes":{"type":"array","items":{"type":"string"}}},"required":["themes"],"additionalProperties":false}"#;
const ANSWERED_BY: &str = "gemini-4-neon";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn request(format: TextFormat) -> TextRequest {
    TextRequest {
        model: TextModel::Main,
        effort: TextEffort::Everyday,
        answer_tokens: None,
        instructions: "You plan videos for a faceless channel.".into(),
        prompt: "Propose three themes about space history.".into(),
        images: Vec::new(),
        format,
    }
}

fn json_request() -> TextRequest {
    request(TextFormat::Json {
        schema: SCHEMA.into(),
    })
}

fn generator(answers: &[&str]) -> GeminiTextGenerator<Scripted> {
    let answers = answers
        .iter()
        .map(|name| fixture("gemini-text", name))
        .collect();
    scripted(answers)
}

fn scripted(answers: Vec<HttpResponse>) -> GeminiTextGenerator<Scripted> {
    let (sleeper, _) = recording_sleeper();
    GeminiTextGenerator::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

fn billed(input: u64, cached: u64, output: u64) -> Option<Box<BilledUse>> {
    Some(Box::new(BilledUse {
        model: ANSWERED_BY.into(),
        usage: Metered::from(TokenUsage {
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
        }),
    }))
}

// The request.

#[test]
fn sends_a_streamed_content_request_with_a_json_schema() {
    let gemini = generator(&["stream-themes"]);
    gemini.generate(&key(), &json_request()).unwrap();

    let sent = gemini.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(
        sent.url,
        format!("{MODELS_URL}/gemini-4-neon:streamGenerateContent?alt=sse")
    );
    assert_eq!(sent.header("x-goog-api-key"), Some(KEY));
    assert!(!sent.url.contains(KEY), "the key stays out of the address");
    assert_eq!(sent.header("content-type"), Some("application/json"));
    assert_eq!(
        sent.body["systemInstruction"],
        json!({"parts": [{"text": "You plan videos for a faceless channel."}]})
    );
    assert_eq!(
        sent.body["contents"],
        json!([{"role": "user", "parts": [
            {"text": "Propose three themes about space history."}
        ]}])
    );
    assert_eq!(
        sent.body["generationConfig"],
        json!({
            "maxOutputTokens": 16_000,
            "thinkingConfig": {"thinkingLevel": "medium"},
            "responseMimeType": "application/json",
            "responseJsonSchema": serde_json::from_str::<serde_json::Value>(SCHEMA).unwrap(),
        })
    );
    // No writes to the prompt cache, which would be billed.
    assert_eq!(sent.body["cacheControl"], json!({"mode": "OFF"}));
}

#[test]
fn the_schema_is_sent_in_the_order_it_was_written() {
    let gemini = generator(&["stream-themes"]);
    let schema = r#"{"type":"object","properties":{"zeta":{"type":"string"},"alpha":{"type":"string"}},"required":["zeta","alpha"],"additionalProperties":false}"#;
    gemini
        .generate(
            &key(),
            &request(TextFormat::Json {
                schema: schema.into(),
            }),
        )
        .unwrap();
    let raw = String::from_utf8(gemini.transport().sent()[0].raw_body.clone()).unwrap();
    assert!(
        raw.find("zeta").unwrap() < raw.find("alpha").unwrap(),
        "{raw}"
    );
}

#[test]
fn prose_asks_for_plain_text() {
    let gemini = generator(&["stream-prose"]);
    gemini
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap();
    let config = &gemini.transport().sent()[0].body["generationConfig"];
    assert_eq!(config["responseMimeType"], "text/plain");
    assert!(config.get("responseJsonSchema").is_none());
}

#[test]
fn no_instructions_send_no_system_instruction() {
    let gemini = generator(&["stream-prose"]);
    let mut request = request(TextFormat::Prose);
    request.instructions = "  ".into();
    gemini.generate(&key(), &request).unwrap();
    assert!(
        gemini.transport().sent()[0]
            .body
            .get("systemInstruction")
            .is_none(),
        "Gemini refuses an empty text part"
    );
}

fn limit_sent(model: TextModel, effort: TextEffort, answer_tokens: Option<u64>) -> (String, u64) {
    let gemini = generator(&["stream-themes"]);
    let mut request = json_request();
    request.model = model;
    request.effort = effort;
    request.answer_tokens = answer_tokens;
    gemini.generate(&key(), &request).unwrap();
    let config = &gemini.transport().sent()[0].body["generationConfig"];
    (
        config["thinkingConfig"]["thinkingLevel"]
            .as_str()
            .unwrap()
            .to_owned(),
        config["maxOutputTokens"].as_u64().unwrap(),
    )
}

#[test]
fn effort_is_the_thinking_level_and_sizes_the_room() {
    let main = TextModel::Main;
    assert_eq!(
        limit_sent(main, TextEffort::Everyday, None),
        ("medium".into(), 16_000)
    );
    assert_eq!(
        limit_sent(main, TextEffort::Careful, None),
        ("high".into(), 32_000)
    );
    assert_eq!(
        limit_sent(main, TextEffort::Lowest, None),
        ("low".into(), 3_000),
        "Gemini 4 takes no `minimal`"
    );
    assert_eq!(
        limit_sent(TextModel::Quick, TextEffort::Lowest, None),
        ("minimal".into(), 3_000),
        "the quick model thinks next to nothing"
    );
}

#[test]
fn an_answer_of_a_known_size_gets_four_times_its_room_up_to_what_the_model_writes() {
    let main = TextModel::Main;
    assert_eq!(
        limit_sent(main, TextEffort::Everyday, Some(10_000)).1,
        40_000
    );
    assert_eq!(
        limit_sent(main, TextEffort::Careful, Some(1_000)).1,
        32_000,
        "never less than usual"
    );
    assert_eq!(
        limit_sent(main, TextEffort::Everyday, Some(1_000_000)).1,
        65_536
    );
}

#[test]
fn pictures_go_inline_before_the_task_after_their_labels() {
    let gemini = generator(&["stream-pictures"]);
    let mut request = json_request();
    request.images = vec![
        TextImage {
            bytes: vec![1, 2, 3],
            format: ImageFormat::Png,
            label: Some("Thumbnail 1".into()),
        },
        TextImage {
            bytes: vec![4, 5],
            format: ImageFormat::Jpeg,
            label: Some(String::new()),
        },
    ];
    let text = gemini.generate(&key(), &request).unwrap();
    assert!(text.text.contains("second frame"));
    assert_eq!(
        gemini.transport().sent()[0].body["contents"][0]["parts"],
        json!([
            {"text": "Thumbnail 1"},
            {"inlineData": {"mimeType": "image/png", "data": "AQID"}},
            {"inlineData": {"mimeType": "image/jpeg", "data": "BAU="}},
            {"text": "Propose three themes about space history."},
        ])
    );
}

#[test]
fn an_invalid_schema_fails_before_calling() {
    let gemini = generator(&[]);
    let failure = gemini
        .generate(
            &key(),
            &request(TextFormat::Json {
                schema: "{not json".into(),
            }),
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(gemini.transport().sent().is_empty());
}

// Models.

#[test]
fn the_quick_model_answers_quick_requests() {
    let gemini = generator(&["stream-quick"]);
    let mut request = request(TextFormat::Prose);
    request.model = TextModel::Quick;
    request.effort = TextEffort::Lowest;
    let text = gemini.generate(&key(), &request).unwrap();
    assert!(
        gemini.transport().sent()[0]
            .url
            .contains(&format!("/{QUICK_MODEL}:"))
    );
    assert_eq!(text.model, "gemini-3.5-flash-lite");
}

#[test]
fn the_chosen_main_model_writes_main_tasks() {
    let (sleeper, _) = recording_sleeper();
    let gemini = GeminiTextGenerator::with_transport(Scripted::new(vec![fixture(
        "gemini-text",
        "stream-themes",
    )]))
    .with_sleeper(sleeper)
    .with_main_model("gemini-4-carbon");
    gemini.generate(&key(), &json_request()).unwrap();
    assert!(
        gemini.transport().sent()[0]
            .url
            .contains("/gemini-4-carbon:")
    );
}

#[test]
fn a_saved_model_is_read_as_offered_or_as_its_replacement() {
    assert_eq!(MODEL, "gemini-4-neon");
    assert_eq!(MAIN_MODELS[0], MODEL, "the default first");
    assert_eq!(main_model("gemini-4-carbon"), Some("gemini-4-carbon"));
    assert_eq!(
        main_model("gemini-4-argon"),
        Some("gemini-4-carbon"),
        "retired 2026-12-15"
    );
    assert_eq!(
        main_model("gemini-9-unknown"),
        None,
        "never replaced by another by itself"
    );
}

// What came back.

#[test]
fn reads_the_text_model_and_usage_with_cached_and_thinking_tokens() {
    let gemini = generator(&["stream-prose"]);
    let text = gemini
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap();
    assert_eq!(
        text.text,
        "The first satellite beeped over a world that looked up."
    );
    assert_eq!(text.model, ANSWERED_BY);
    assert_eq!(
        text.usage,
        TokenUsage {
            input_tokens: 1_840,
            cached_input_tokens: 1_024,
            output_tokens: 612,
        },
        "thinking tokens are inside the output, as billed"
    );
    let metered = Metered::from(text.usage);
    assert_eq!(metered.input_tokens, 816);
    assert_eq!(metered.cache_read_tokens, 1_024);
    assert_eq!(metered.output_tokens, 612);
}

#[test]
fn a_json_answer_is_read_whole() {
    let gemini = generator(&["stream-themes"]);
    let text = gemini.generate(&key(), &json_request()).unwrap();
    let themes: serde_json::Value = serde_json::from_str(&text.text).unwrap();
    assert_eq!(themes["themes"].as_array().unwrap().len(), 3);
    assert_eq!(text.usage.output_tokens, 348);
}

#[test]
fn an_answer_handed_over_whole_is_still_read() {
    let gemini = generator(&["generate-whole"]);
    let text = gemini.generate(&key(), &json_request()).unwrap();
    assert!(text.text.contains("golden record"));
    assert_eq!(text.usage.input_tokens, 1_200);
}

// Answers that are not the text.

#[test]
fn a_blocked_prompt_is_declined_and_billed_once() {
    let gemini = generator(&["stream-blocked-prompt", "stream-themes"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(
        failure.detail.contains("PROHIBITED_CONTENT"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, billed(1_840, 0, 0));
    assert_eq!(gemini.transport().sent().len(), 1, "never sent again");
}

#[test]
fn a_safety_stop_is_declined_and_billed() {
    let gemini = generator(&["stream-safety"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(failure.detail.contains("SAFETY"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(1_840, 0, 123));
}

#[test]
fn an_answer_cut_at_the_limit_is_unexpected_and_says_what_it_billed() {
    let gemini = generator(&["stream-max-tokens"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(failure.detail.contains("token limit"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(1_840, 0, 16_000));
}

#[test]
fn other_ends_say_why_and_what_they_billed() {
    let gemini = generator(&["stream-malformed"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("MALFORMED_RESPONSE") && failure.detail.contains("parsed"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, billed(1_840, 0, 500));
}

#[test]
fn an_answer_with_no_text_is_unexpected_and_billed() {
    let gemini = generator(&["stream-empty"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert_eq!(failure.billed, billed(1_840, 0, 90));
}

#[test]
fn a_connection_that_drops_after_gemini_began_is_a_lost_answer_sent_once() {
    let gemini = generator(&["stream-dropped-midway", "stream-themes"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(
        failure.detail.contains("stopped midway"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, None, "only the end's count is whole");
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn an_error_after_the_answer_began_is_a_lost_answer_sent_once() {
    let gemini = generator(&["stream-error-midway", "stream-themes"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(failure.detail.contains("INTERNAL"), "{}", failure.detail);
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn a_success_that_is_not_an_answer_is_a_lost_answer() {
    let gemini = scripted(vec![HttpResponse::new(200, "{\"models\":[]}")]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

#[test]
fn a_stream_that_ends_before_a_finish_reason_is_a_lost_answer() {
    let raw = fixture("gemini-text", "stream-prose").body;
    let first = raw.lines().find(|line| line.starts_with("data:")).unwrap();
    let gemini = scripted(vec![HttpResponse::new(200, format!("{first}\n\n"))]);
    let failure = gemini
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(gemini.transport().sent().len(), 1);
}

// Failures, and what is sent again.

#[test]
fn an_overload_in_place_of_the_answer_is_sent_again_after_a_wait() {
    let (sleeper, waits) = recording_sleeper();
    let gemini = GeminiTextGenerator::with_transport(Scripted::new(vec![
        fixture("gemini-text", "stream-overloaded-at-start"),
        fixture("gemini-text", "stream-themes"),
    ]))
    .with_sleeper(sleeper);
    gemini.generate(&key(), &json_request()).unwrap();
    assert_eq!(gemini.transport().sent().len(), 2);
    assert_eq!(waits.lock().unwrap().len(), 1);
}

#[test]
fn a_lasting_overload_in_place_of_the_answer_is_provider_down() {
    let gemini = generator(&["stream-overloaded-at-start"; 4]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert_eq!(gemini.transport().sent().len(), 4);
}

#[test]
fn rate_limits_wait_as_long_as_gemini_asks_and_then_are_a_limit() {
    let (sleeper, waits) = recording_sleeper();
    let gemini = GeminiTextGenerator::with_transport(Scripted::new(vec![
        fixture(
            "gemini-text",
            "text-rate-limited"
        );
        4
    ]))
    .with_sleeper(sleeper);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert!(failure.detail.contains("quota"), "{}", failure.detail);
    assert_eq!(*waits.lock().unwrap(), [Duration::from_secs(7); 3]);
}

#[test]
fn an_overload_status_is_sent_again_and_then_answered() {
    let gemini = generator(&["text-overloaded", "stream-themes"]);
    gemini.generate(&key(), &json_request()).unwrap();
    assert_eq!(gemini.transport().sent().len(), 2);
}

#[test]
fn a_daily_quota_credit_used_up_or_a_long_wait_is_a_limit_never_waited_on() {
    for name in [
        "text-daily-quota",
        "text-minute-and-day",
        "text-prepay-depleted",
        "text-long-wait",
    ] {
        let (sleeper, waits) = recording_sleeper();
        let gemini =
            GeminiTextGenerator::with_transport(Scripted::new(vec![fixture("gemini-text", name)]))
                .with_sleeper(sleeper);
        let failure = gemini.generate(&key(), &json_request()).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached, "{name}");
        assert_eq!(gemini.transport().sent().len(), 1, "{name}");
        assert!(waits.lock().unwrap().is_empty(), "{name}");
        // Only the used-up prepaid credit is the key's credit (#578): the
        // Google route's switch to the plan is for it alone.
        let credit =
            (name == "text-prepay-depleted").then_some(bardo_domain::LimitReason::CreditsUsedUp);
        assert_eq!(failure.limit, credit, "{name}");
    }
}

#[test]
fn a_rejected_key_fails_with_google_s_message() {
    let failure = generator(&["text-rejected"])
        .generate(&key(), &json_request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Rejected);
    assert!(
        failure.detail.contains("API key not valid"),
        "{}",
        failure.detail
    );
}

#[test]
fn a_country_a_model_or_a_key_without_permission_is_not_allowed() {
    for name in ["text-location", "text-model-not-found", "text-permission"] {
        let failure = generator(&[name])
            .generate(&key(), &json_request())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{name}");
    }
}

#[test]
fn a_prompt_too_long_says_so() {
    let failure = generator(&["text-too-long"])
        .generate(&key(), &json_request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("input token count"),
        "{}",
        failure.detail
    );
}

#[test]
fn gemini_failing_on_its_side_is_told_once_and_left_to_the_queue() {
    let gemini = generator(&["text-internal", "stream-themes"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn a_gateway_that_gave_up_on_gemini_is_a_lost_answer_sent_once() {
    let gemini = generator(&["text-bad-gateway", "stream-themes"]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn a_request_that_never_left_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let gemini = GeminiTextGenerator::with_transport(Scripted::offline()).with_sleeper(sleeper);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn a_request_that_was_sent_and_got_no_answer_is_a_lost_answer() {
    let (sleeper, _) = recording_sleeper();
    let gemini =
        GeminiTextGenerator::with_transport(Scripted::losing_the_answer()).with_sleeper(sleeper);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

// Stop (ADR-0034).

fn stop_on(flag: &Arc<AtomicBool>) -> Stop {
    let flag = Arc::clone(flag);
    Stop::when(move || flag.load(Ordering::SeqCst))
}

#[test]
fn nothing_is_sent_once_the_stop_asked() {
    let gemini = generator(&["stream-themes"]);
    let failure = gemini
        .generate_until(&key(), &json_request(), &Stop::when(|| true))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert_eq!(failure.billed, None);
    assert!(gemini.transport().sent().is_empty());
}

#[test]
fn a_wait_before_sending_again_is_given_up() {
    let asked = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&asked);
    // The stop asks during the wait.
    let sleeper: bardo_ai::retry::Sleeper = Arc::new(move |_| flag.store(true, Ordering::SeqCst));
    let gemini = GeminiTextGenerator::with_transport(Scripted::new(vec![
        fixture("gemini-text", "text-rate-limited"),
        fixture("gemini-text", "stream-themes"),
    ]))
    .with_sleeper(sleeper);
    let failure = gemini
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn an_answer_that_arrived_whole_is_an_answer_though_the_stop_asked() {
    let asked = Arc::new(AtomicBool::new(false));
    struct AsksOnSend(Scripted, Arc<AtomicBool>);
    impl Transport for AsksOnSend {
        fn send(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
            let answer = self.0.send(request);
            self.1.store(true, Ordering::SeqCst);
            answer
        }
    }
    let gemini = GeminiTextGenerator::with_transport(AsksOnSend(
        Scripted::new(vec![fixture("gemini-text", "stream-themes")]),
        Arc::clone(&asked),
    ));
    let text = gemini
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap();
    assert!(text.text.contains("golden record"), "paid for, so returned");
}

/// An answer that begins and then goes on for as long as the test holds
/// it: `begun` arrives at once, and each read after it waits for the feed.
struct Held {
    begun: Vec<u8>,
    feed: Mutex<Option<Receiver<Vec<u8>>>>,
    waiting: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

struct HeldReader {
    begun: Option<Vec<u8>>,
    feed: Receiver<Vec<u8>>,
    waiting: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

impl Read for HeldReader {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let piece = match self.begun.take() {
            Some(begun) => begun,
            None => {
                self.waiting.store(true, Ordering::SeqCst);
                match self.feed.recv() {
                    Ok(piece) => piece,
                    Err(_) => return Ok(0),
                }
            }
        };
        buffer[..piece.len()].copy_from_slice(&piece);
        Ok(piece.len())
    }
}

impl Drop for HeldReader {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

impl Transport for Held {
    fn send(&self, _: &HttpRequest) -> Result<HttpResponse, TransportError> {
        unreachable!("the adapter streams every request")
    }

    fn send_streamed(&self, _: &HttpRequest) -> Result<StreamedResponse, TransportError> {
        let feed = self.feed.lock().unwrap().take().expect("one request");
        Ok(StreamedResponse {
            status: 200,
            headers: Vec::new(),
            body: Box::new(HeldReader {
                begun: Some(self.begun.clone()),
                feed,
                waiting: Arc::clone(&self.waiting),
                dropped: Arc::clone(&self.dropped),
            }),
        })
    }
}

const BEGUN: &str = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"themes\\\":[\"}],\
    \"role\":\"model\"},\"index\":0}],\"usageMetadata\":{\"promptTokenCount\":1200},\
    \"modelVersion\":\"gemini-4-neon\"}\r\n\r\n";

#[test]
fn an_answer_given_up_midway_is_a_lost_answer_and_its_stream_is_dropped() {
    let (feed, held): (Sender<Vec<u8>>, _) = channel();
    let transport = Held {
        begun: BEGUN.as_bytes().to_vec(),
        feed: Mutex::new(Some(held)),
        waiting: Arc::default(),
        dropped: Arc::default(),
    };
    let dropped = Arc::clone(&transport.dropped);
    let asked = Arc::clone(&transport.waiting);
    let gemini =
        GeminiTextGenerator::with_transport(Watched::new(transport, Duration::from_secs(600)));

    let started = Instant::now();
    let failure = gemini
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "within seconds"
    );
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(failure.detail.contains("given up"), "{}", failure.detail);
    assert_eq!(failure.billed, None);
    feed.send(b"\r\n".to_vec()).unwrap();
    let waited = Instant::now();
    while !dropped.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(60), "never dropped");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// Ends written inline, for the cases no fixture holds.

#[test]
fn a_rate_limit_in_place_of_the_answer_waits_and_a_lasting_one_is_a_limit() {
    let limited = HttpResponse::new(
        200,
        "data: {\"error\":{\"code\":429,\"message\":\"Resource has been exhausted (e.g. check quota).\",\
         \"status\":\"RESOURCE_EXHAUSTED\"}}\r\n\r\n",
    );
    let gemini = scripted(vec![limited; 4]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(failure.billed, None);
    assert_eq!(gemini.transport().sent().len(), 4);
}

#[test]
fn a_continuation_end_is_an_answer_cut_at_the_limit() {
    let gemini = scripted(vec![HttpResponse::new(
        200,
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"themes\"}]},\
         \"finishReason\":\"CONTINUATION\"}],\"usageMetadata\":{\"promptTokenCount\":1840,\
         \"candidatesTokenCount\":40},\"modelVersion\":\"gemini-4-neon\"}\r\n\r\n",
    )]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(failure.detail.contains("token limit"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(1_840, 0, 40));
}

#[test]
fn a_daily_quota_in_place_of_the_answer_is_a_limit_never_waited_on() {
    let gemini = scripted(vec![HttpResponse::new(
        200,
        "data: {\"error\":{\"code\":429,\"message\":\"You exceeded your current quota.\",\
         \"status\":\"RESOURCE_EXHAUSTED\",\"details\":[{\"@type\":\"type.googleapis.com/google.rpc.QuotaFailure\",\
         \"violations\":[{\"quotaId\":\"GenerateRequestsPerDayPerProjectPerModel-PaidTier\"}]}]}}\r\n\r\n",
    )]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(gemini.transport().sent().len(), 1);
}

#[test]
fn a_wait_asked_in_place_of_the_answer_is_the_wait_taken() {
    let (sleeper, waits) = recording_sleeper();
    let limited = HttpResponse::new(
        200,
        "data: {\"error\":{\"code\":429,\"message\":\"Resource has been exhausted.\",\
         \"status\":\"RESOURCE_EXHAUSTED\",\"details\":[{\"@type\":\"type.googleapis.com/google.rpc.RetryInfo\",\
         \"retryDelay\":\"3s\"}]}}\r\n\r\n",
    );
    let gemini = GeminiTextGenerator::with_transport(Scripted::new(vec![
        limited,
        fixture("gemini-text", "stream-themes"),
    ]))
    .with_sleeper(sleeper);
    gemini.generate(&key(), &json_request()).unwrap();
    assert_eq!(*waits.lock().unwrap(), [Duration::from_secs(3)]);
}

#[test]
fn an_error_after_the_answer_ended_takes_nothing_from_it() {
    let raw = fixture("gemini-text", "stream-themes").body;
    let gemini = scripted(vec![HttpResponse::new(
        200,
        format!(
            "{raw}data: {{\"error\":{{\"code\":500,\"message\":\"late\",\"status\":\"INTERNAL\"}}}}\r\n\r\n"
        ),
    )]);
    let text = gemini.generate(&key(), &json_request()).unwrap();
    assert!(text.text.contains("golden record"));
}

#[test]
fn an_unspecified_end_is_unexpected() {
    let gemini = scripted(vec![HttpResponse::new(
        200,
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{}\"}]},\
         \"finishReason\":\"FINISH_REASON_UNSPECIFIED\"}],\"usageMetadata\":{\"promptTokenCount\":1840,\
         \"candidatesTokenCount\":2},\"modelVersion\":\"gemini-4-neon\"}\r\n\r\n",
    )]);
    let failure = gemini.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("FINISH_REASON_UNSPECIFIED"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, billed(1_840, 0, 2));
}
