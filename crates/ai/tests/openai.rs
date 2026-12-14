//! OpenAI text generation against recorded responses (see
//! `fixtures/openai/README.md`). No test calls OpenAI.

mod common;

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bardo_ai::OpenAiTextGenerator;
use bardo_ai::http::{
    HttpRequest, HttpResponse, Method, StreamedResponse, Transport, TransportError,
};
use bardo_ai::idle::Watched;
use bardo_ai::openai::{MAIN_MODELS, MODEL, QUICK_MODEL, RESPONSES_URL, main_model};
use bardo_domain::{
    ApiKey, BilledUse, ImageFormat, Metered, Provider, ProviderFailureKind, Stop, TextEffort,
    TextFormat, TextGenerator, TextImage, TextModel, TextRequest, TokenUsage,
};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "sk-proj-test-key-0001";
const SCHEMA: &str = r#"{"type":"object","properties":{"themes":{"type":"array","items":{"type":"string"}}},"required":["themes"],"additionalProperties":false}"#;
const ANSWERED_BY: &str = "gpt-6.2-sol-2026-11-20";

fn key() -> ApiKey {
    // OpenAI has no key card yet (#570); any provider's key rules hold.
    ApiKey::parse(Provider::Claude, KEY).unwrap()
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

fn generator(answers: &[&str]) -> OpenAiTextGenerator<Scripted> {
    let answers = answers.iter().map(|name| fixture("openai", name)).collect();
    scripted(answers)
}

fn scripted(answers: Vec<HttpResponse>) -> OpenAiTextGenerator<Scripted> {
    let (sleeper, _) = recording_sleeper();
    OpenAiTextGenerator::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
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
fn sends_a_streamed_responses_request_with_a_strict_schema() {
    let openai = generator(&["responses-themes"]);
    openai.generate(&key(), &json_request()).unwrap();

    let sent = openai.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(sent.url, RESPONSES_URL);
    assert_eq!(
        sent.header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert_eq!(sent.header("content-type"), Some("application/json"));
    assert_eq!(sent.body["model"], MODEL);
    assert_eq!(
        sent.body["instructions"],
        "You plan videos for a faceless channel."
    );
    assert_eq!(
        sent.body["input"],
        json!([{"role": "user", "content": [
            {"type": "input_text", "text": "Propose three themes about space history."}
        ]}])
    );
    assert_eq!(sent.body["stream"], true);
    assert_eq!(sent.body["store"], false, "OpenAI keeps nothing of it");
    assert_eq!(
        sent.body["prompt_cache_options"],
        json!({"mode": "explicit"}),
        "no breakpoint: nothing written to the cache at its higher price"
    );
    assert_eq!(sent.body["reasoning"], json!({"effort": "medium"}));
    assert_eq!(sent.body["max_output_tokens"], 16_000);
    assert_eq!(
        sent.body["text"]["format"],
        json!({
            "type": "json_schema",
            "name": "answer",
            "strict": true,
            "schema": serde_json::from_str::<serde_json::Value>(SCHEMA).unwrap(),
        })
    );
}

#[test]
fn the_schema_is_sent_in_the_order_it_was_written() {
    let openai = generator(&["responses-themes"]);
    let schema = r#"{"type":"object","properties":{"zeta":{"type":"string"},"alpha":{"type":"string"}},"required":["zeta","alpha"],"additionalProperties":false}"#;
    openai
        .generate(
            &key(),
            &request(TextFormat::Json {
                schema: schema.into(),
            }),
        )
        .unwrap();
    let raw = String::from_utf8(openai.transport().sent()[0].raw_body.clone()).unwrap();
    assert!(
        raw.find("zeta").unwrap() < raw.find("alpha").unwrap(),
        "{raw}"
    );
}

#[test]
fn prose_asks_for_text() {
    let openai = generator(&["responses-prose"]);
    openai
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap();
    assert_eq!(
        openai.transport().sent()[0].body["text"]["format"],
        json!({"type": "text"})
    );
}

fn limit_sent(effort: TextEffort, answer_tokens: Option<u64>) -> (String, u64) {
    let openai = generator(&["responses-themes"]);
    let mut request = json_request();
    request.effort = effort;
    request.answer_tokens = answer_tokens;
    openai.generate(&key(), &request).unwrap();
    let body = &openai.transport().sent()[0].body;
    (
        body["reasoning"]["effort"].as_str().unwrap().to_owned(),
        body["max_output_tokens"].as_u64().unwrap(),
    )
}

#[test]
fn effort_is_the_reasoning_effort_and_sizes_the_room() {
    assert_eq!(
        limit_sent(TextEffort::Everyday, None),
        ("medium".into(), 16_000)
    );
    assert_eq!(
        limit_sent(TextEffort::Careful, None),
        ("high".into(), 32_000)
    );
    assert_eq!(limit_sent(TextEffort::Lowest, None), ("low".into(), 3_000));
}

#[test]
fn an_answer_of_a_known_size_gets_four_times_its_room_up_to_what_the_model_writes() {
    assert_eq!(limit_sent(TextEffort::Everyday, Some(10_000)).1, 40_000);
    assert_eq!(
        limit_sent(TextEffort::Careful, Some(1_000)).1,
        32_000,
        "never less than usual"
    );
    assert_eq!(limit_sent(TextEffort::Everyday, Some(1_000_000)).1, 128_000);
}

#[test]
fn pictures_go_before_the_task_as_data_urls_after_their_labels() {
    let openai = generator(&["responses-pictures"]);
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
    let text = openai.generate(&key(), &request).unwrap();
    assert!(text.text.contains("second frame"));
    assert_eq!(
        openai.transport().sent()[0].body["input"][0]["content"],
        json!([
            {"type": "input_text", "text": "Thumbnail 1"},
            {"type": "input_image", "image_url": "data:image/png;base64,AQID"},
            {"type": "input_image", "image_url": "data:image/jpeg;base64,BAU="},
            {"type": "input_text", "text": "Propose three themes about space history."},
        ])
    );
}

#[test]
fn an_invalid_schema_fails_before_calling() {
    let openai = generator(&[]);
    let failure = openai
        .generate(
            &key(),
            &request(TextFormat::Json {
                schema: "{not json".into(),
            }),
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(openai.transport().sent().is_empty());
}

// Models.

#[test]
fn the_quick_model_answers_quick_requests() {
    let openai = generator(&["responses-quick"]);
    let mut request = request(TextFormat::Prose);
    request.model = TextModel::Quick;
    request.effort = TextEffort::Lowest;
    let text = openai.generate(&key(), &request).unwrap();
    assert_eq!(openai.transport().sent()[0].body["model"], QUICK_MODEL);
    assert_eq!(text.model, "gpt-6-luna-2026-10-01");
}

#[test]
fn the_chosen_main_model_writes_main_tasks() {
    let (sleeper, _) = recording_sleeper();
    let openai = OpenAiTextGenerator::with_transport(Scripted::new(vec![fixture(
        "openai",
        "responses-themes",
    )]))
    .with_sleeper(sleeper)
    .with_main_model("gpt-6.3-astra");
    openai.generate(&key(), &json_request()).unwrap();
    assert_eq!(openai.transport().sent()[0].body["model"], "gpt-6.3-astra");
}

#[test]
fn a_saved_model_is_read_as_offered_or_as_its_replacement() {
    assert_eq!(MAIN_MODELS[0], "gpt-6.2-sol", "the default first");
    assert_eq!(main_model("gpt-6.3-astra"), Some("gpt-6.3-astra"));
    assert_eq!(
        main_model("gpt-5"),
        Some("gpt-6.2-sol"),
        "shut down 2026-12-11"
    );
    assert_eq!(main_model("o3-pro-2025-06-10"), Some("gpt-6.2-sol"));
    assert_eq!(
        main_model("gpt-7-unknown"),
        None,
        "never replaced by another by itself"
    );
}

// What came back.

#[test]
fn reads_the_text_model_and_usage_with_cached_and_reasoning_tokens() {
    let openai = generator(&["responses-prose"]);
    let text = openai
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap();
    assert_eq!(
        text.text,
        "The cosmonauts the Soviet Union erased: retouched photos, missing names, and the stories behind them."
    );
    assert_eq!(text.model, ANSWERED_BY);
    assert_eq!(
        text.usage,
        TokenUsage {
            input_tokens: 1_840,
            cached_input_tokens: 1_024,
            output_tokens: 612,
        },
        "reasoning tokens are inside the output, as billed"
    );
    // Priced as billed: the cached part at its own rate.
    let metered = Metered::from(text.usage);
    assert_eq!(metered.input_tokens, 816);
    assert_eq!(metered.cache_read_tokens, 1_024);
    assert_eq!(metered.output_tokens, 612);
}

#[test]
fn a_json_answer_is_read_whole() {
    let openai = generator(&["responses-themes"]);
    let text = openai.generate(&key(), &json_request()).unwrap();
    let themes: serde_json::Value = serde_json::from_str(&text.text).unwrap();
    assert_eq!(themes["themes"].as_array().unwrap().len(), 3);
    assert_eq!(text.usage.output_tokens, 388);
}

#[test]
fn an_answer_handed_over_whole_is_still_read() {
    let openai = generator(&["responses-themes-not-streamed"]);
    let text = openai.generate(&key(), &json_request()).unwrap();
    assert!(text.text.contains("golden record"));
    assert_eq!(text.usage.input_tokens, 412);
}

// Answers that are not the text.

#[test]
fn a_refusal_is_declined_with_its_words_and_billed() {
    let openai = generator(&["responses-refusal"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(failure.detail.contains("can't help"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(412, 0, 35));
    assert_eq!(openai.transport().sent().len(), 1, "never sent again");
}

#[test]
fn a_moderation_stop_is_declined_and_billed() {
    let openai = generator(&["responses-content-filter"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(failure.detail.contains("moderation"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(412, 0, 90));
}

#[test]
fn a_flagged_prompt_is_declined_once() {
    let openai = generator(&["responses-invalid-prompt"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(
        failure.detail.contains("usage policy"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, None, "the response counted nothing");
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn an_answer_cut_at_the_limit_is_unexpected_and_says_what_it_billed() {
    let openai = generator(&["responses-max-output-tokens"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(failure.detail.contains("token limit"), "{}", failure.detail);
    assert_eq!(failure.billed, billed(412, 0, 16_000));
}

#[test]
fn a_response_that_failed_after_it_began_is_a_lost_answer_sent_once() {
    let openai = generator(&["responses-failed", "responses-themes"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(failure.billed, billed(412, 0, 120));
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_connection_that_drops_after_openai_began_is_a_lost_answer_sent_once() {
    let openai = generator(&["responses-dropped-midway", "responses-themes"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(
        failure.detail.contains("stopped midway"),
        "{}",
        failure.detail
    );
    assert_eq!(failure.billed, None, "the stream counts only at its end");
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn an_error_after_the_answer_began_is_a_lost_answer_sent_once() {
    let openai = generator(&["responses-error-midway", "responses-themes"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(
        failure.detail.contains("server_error"),
        "{}",
        failure.detail
    );
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_success_that_is_not_an_answer_is_a_lost_answer() {
    let openai = scripted(vec![HttpResponse::new(200, "{\"object\":\"list\"}")]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

// Failures, and what is sent again.

#[test]
fn an_overload_that_opens_the_stream_is_sent_again_after_a_wait() {
    let (sleeper, waits) = recording_sleeper();
    let openai = OpenAiTextGenerator::with_transport(Scripted::new(vec![
        fixture("openai", "responses-overloaded-at-start"),
        fixture("openai", "responses-themes"),
    ]))
    .with_sleeper(sleeper);
    openai.generate(&key(), &json_request()).unwrap();
    assert_eq!(openai.transport().sent().len(), 2);
    assert_eq!(waits.lock().unwrap().len(), 1);
}

#[test]
fn a_lasting_overload_at_the_start_of_the_stream_is_provider_down() {
    let openai = generator(&["responses-overloaded-at-start"; 4]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert_eq!(openai.transport().sent().len(), 4);
}

#[test]
fn rate_limits_wait_as_long_as_they_ask_and_then_are_a_limit() {
    let (sleeper, waits) = recording_sleeper();
    let openai = OpenAiTextGenerator::with_transport(Scripted::new(vec![
        fixture("openai", "responses-rate-limited"),
        fixture("openai", "responses-slow-down"),
        fixture("openai", "responses-rate-limited"),
        fixture("openai", "responses-rate-limited"),
    ]))
    .with_sleeper(sleeper);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert!(failure.detail.contains("Rate limit"), "{}", failure.detail);
    // A rate limit passes by itself and never moves a request (#572).
    assert_eq!(failure.limit, Some(bardo_domain::LimitReason::RateLimit));
    assert_eq!(
        *waits.lock().unwrap(),
        [
            Duration::from_secs(4),
            Duration::from_secs(2),
            Duration::from_secs(4)
        ]
    );
}

#[test]
fn an_overload_status_is_sent_again_and_then_answered() {
    let openai = generator(&["responses-overloaded", "responses-themes"]);
    openai.generate(&key(), &json_request()).unwrap();
    assert_eq!(openai.transport().sent().len(), 2);
}

#[test]
fn credit_or_spend_used_up_is_a_limit_never_waited_on() {
    for name in ["responses-credit-exhausted", "responses-spend-limit"] {
        let (sleeper, waits) = recording_sleeper();
        let openai =
            OpenAiTextGenerator::with_transport(Scripted::new(vec![fixture("openai", name)]))
                .with_sleeper(sleeper);
        let failure = openai.generate(&key(), &json_request()).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached, "{name}");
        // Used-up credit is a limit the OpenAI route may move (#572).
        assert_eq!(
            failure.limit,
            Some(bardo_domain::LimitReason::CreditsUsedUp),
            "{name}"
        );
        assert_eq!(openai.transport().sent().len(), 1, "{name}");
        assert!(waits.lock().unwrap().is_empty(), "{name}");
    }
}

#[test]
fn a_rejected_key_fails_with_openai_s_message() {
    let openai = generator(&["responses-rejected"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Rejected);
    assert!(
        failure.detail.contains("Incorrect API key"),
        "{}",
        failure.detail
    );
}

#[test]
fn a_country_or_a_model_the_key_may_not_use_is_not_allowed() {
    for name in ["responses-country", "responses-model-not-found"] {
        let failure = generator(&[name])
            .generate(&key(), &json_request())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{name}");
    }
}

#[test]
fn a_prompt_too_long_says_so() {
    let failure = generator(&["responses-context-too-long"])
        .generate(&key(), &json_request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("context window"),
        "{}",
        failure.detail
    );
}

#[test]
fn openai_failing_on_its_side_is_told_once_and_left_to_the_queue() {
    let openai = generator(&["responses-server-error", "responses-themes"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_gateway_that_gave_up_on_openai_is_a_lost_answer_sent_once() {
    let openai = generator(&["responses-bad-gateway", "responses-themes"]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_failure_openai_asks_not_to_be_sent_again_is_not_sent_again() {
    let mut overloaded = fixture("openai", "responses-overloaded");
    overloaded
        .headers
        .push(("x-should-retry".into(), "false".into()));
    let openai = scripted(vec![overloaded, fixture("openai", "responses-themes")]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_request_that_never_left_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let openai = OpenAiTextGenerator::with_transport(Scripted::offline()).with_sleeper(sleeper);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn a_request_that_was_sent_and_got_no_answer_is_a_lost_answer() {
    let (sleeper, _) = recording_sleeper();
    let openai =
        OpenAiTextGenerator::with_transport(Scripted::losing_the_answer()).with_sleeper(sleeper);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

// Stop (ADR-0034).

fn stop_on(flag: &Arc<AtomicBool>) -> Stop {
    let flag = Arc::clone(flag);
    Stop::when(move || flag.load(Ordering::SeqCst))
}

#[test]
fn nothing_is_sent_once_the_stop_asked() {
    let openai = generator(&["responses-themes"]);
    let failure = openai
        .generate_until(&key(), &json_request(), &Stop::when(|| true))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert_eq!(failure.billed, None);
    assert!(openai.transport().sent().is_empty());
}

#[test]
fn a_wait_before_sending_again_is_given_up() {
    let asked = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&asked);
    // The stop asks during the wait.
    let sleeper: bardo_ai::retry::Sleeper = Arc::new(move |_| flag.store(true, Ordering::SeqCst));
    let openai = OpenAiTextGenerator::with_transport(Scripted::new(vec![
        fixture("openai", "responses-rate-limited"),
        fixture("openai", "responses-themes"),
    ]))
    .with_sleeper(sleeper);
    let failure = openai
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert_eq!(openai.transport().sent().len(), 1);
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
    let openai = OpenAiTextGenerator::with_transport(AsksOnSend(
        Scripted::new(vec![fixture("openai", "responses-themes")]),
        Arc::clone(&asked),
    ));
    let text = openai
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap();
    assert!(text.text.contains("Apollo 18"), "paid for, so returned");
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

const BEGUN: &str = "event: response.created\n\
    data: {\"type\":\"response.created\",\"response\":{\"status\":\"in_progress\",\
    \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[]}}\n\n\
    event: response.output_text.delta\n\
    data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\\\"themes\\\":[\"}\n\n";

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
    let openai =
        OpenAiTextGenerator::with_transport(Watched::new(transport, Duration::from_secs(600)));

    let started = Instant::now();
    let failure = openai
        .generate_until(&key(), &json_request(), &stop_on(&asked))
        .unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "within seconds"
    );
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert!(failure.detail.contains("given up"), "{}", failure.detail);
    assert_eq!(failure.billed, None);
    feed.send(b": keep-alive\n\n".to_vec()).unwrap();
    let waited = Instant::now();
    while !dropped.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(60), "never dropped");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// Ends written inline, for the cases no fixture holds.

const CREATED: &str = "event: response.created\n\
    data: {\"type\":\"response.created\",\"response\":{\"status\":\"in_progress\",\
    \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[]}}\n\n";

fn ended(events: &str) -> OpenAiTextGenerator<Scripted> {
    scripted(vec![
        HttpResponse::new(200, format!("{CREATED}{events}")),
        fixture("openai", "responses-themes"),
    ])
}

const USAGE: &str = "\"usage\":{\"input_tokens\":412,\"input_tokens_details\":{\"cached_tokens\":0},\
    \"output_tokens\":12,\"output_tokens_details\":{\"reasoning_tokens\":0}}";

#[test]
fn a_rate_limit_that_fails_the_response_is_a_limit_billed_and_not_sent_again() {
    let openai = ended(&format!(
        "event: response.failed\ndata: {{\"type\":\"response.failed\",\"response\":{{\"status\":\"failed\",\
         \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[],\"error\":{{\"code\":\"rate_limit_exceeded\",\
         \"message\":\"Rate limit reached\"}},{USAGE}}}}}\n\n"
    ));
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(failure.billed, billed(412, 0, 12));
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn credit_used_up_that_opens_the_stream_is_a_limit_never_waited_on() {
    let openai = scripted(vec![
        HttpResponse::new(
            200,
            "event: error\ndata: {\"type\":\"error\",\"code\":\"insufficient_quota\",\
             \"message\":\"You exceeded your current quota.\",\"param\":null}\n\n",
        ),
        fixture("openai", "responses-themes"),
    ]);
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(failure.billed, None);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_refusal_after_some_text_still_declines() {
    let openai = ended(&format!(
        "event: response.output_text.delta\ndata: {{\"type\":\"response.output_text.delta\",\"delta\":\"Here\"}}\n\n\
         event: response.completed\ndata: {{\"type\":\"response.completed\",\"response\":{{\"status\":\"completed\",\
         \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[{{\"type\":\"message\",\"content\":[\
         {{\"type\":\"output_text\",\"text\":\"Here\"}},{{\"type\":\"refusal\",\"refusal\":\"I can't continue.\"}}]}}],{USAGE}}}}}\n\n"
    ));
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert_eq!(failure.billed, billed(412, 0, 12));
}

#[test]
fn an_end_without_its_response_is_a_lost_answer_sent_once() {
    let openai = ended("event: response.completed\ndata: {\"type\":\"response.completed\"}\n\n");
    let failure = openai.generate(&key(), &json_request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn other_incomplete_ends_say_why_and_what_they_billed() {
    for reason in ["max_messages", "steered"] {
        let openai = ended(&format!(
            "event: response.incomplete\ndata: {{\"type\":\"response.incomplete\",\"response\":{{\"status\":\"incomplete\",\
             \"model\":\"gpt-6.2-sol-2026-11-20\",\"incomplete_details\":{{\"reason\":\"{reason}\"}},\"output\":[],{USAGE}}}}}\n\n"
        ));
        let failure = openai.generate(&key(), &json_request()).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Unexpected, "{reason}");
        assert!(failure.detail.contains(reason), "{}", failure.detail);
        assert_eq!(failure.billed, billed(412, 0, 12));
    }
}

#[test]
fn a_stream_that_lost_its_event_names_is_read_by_their_data() {
    let raw = fixture("openai", "responses-prose").body;
    let unnamed: String = raw
        .lines()
        .filter(|line| !line.starts_with("event:"))
        .map(|line| format!("{line}\n"))
        .collect();
    let openai = scripted(vec![HttpResponse::new(200, unnamed)]);
    let text = openai
        .generate(&key(), &request(TextFormat::Prose))
        .unwrap();
    assert!(text.text.starts_with("The cosmonauts"));
    assert_eq!(text.usage.cached_input_tokens, 1_024);
}
