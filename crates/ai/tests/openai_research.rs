//! Research on the web with OpenAI against recorded responses (see
//! `fixtures/openai/README.md`). No test calls OpenAI.

mod common;

use bardo_ai::OpenAiWebResearcher;
use bardo_ai::openai::{MAIN_MODELS, MODEL, RESPONSES_URL};
use bardo_ai::openai_research::{MAX_TOKENS, SEARCH_CONTEXT_TOKENS, SEARCH_TOOL, SOURCES};
use bardo_domain::{
    ApiKey, ImageFormat, Metered, Provider, ProviderFailureKind, ResearchLimits, ResearchRequest,
    Stop, TextImage, WebResearcher,
};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "sk-proj-test-key-0001";
const TASK: &str = "Research the Lumen Arc desk lamp. Its page: https://lumenarc.example/";
const ANSWERED_BY: &str = "gpt-6.2-sol-2026-11-20";

fn key() -> ApiKey {
    // OpenAI has no key card yet (#570); any provider's key rules hold.
    ApiKey::parse(Provider::Claude, KEY).unwrap()
}

fn request() -> ResearchRequest {
    ResearchRequest {
        instructions: "You research a product before an ad is written about it.".into(),
        prompt: TASK.into(),
        images: Vec::new(),
        limits: ResearchLimits::PRODUCT,
    }
}

fn researcher(answers: &[&str]) -> OpenAiWebResearcher<Scripted> {
    let answers = answers.iter().map(|name| fixture("openai", name)).collect();
    let (sleeper, _) = recording_sleeper();
    OpenAiWebResearcher::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

#[test]
fn the_request_carries_the_search_tool_and_the_research_s_cap() {
    let openai = researcher(&["research-whole"]);
    openai.research(&key(), &request()).unwrap();

    let sent = openai.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.url, RESPONSES_URL);
    assert_eq!(
        sent.header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    let body = &sent.body;
    assert_eq!(body["model"], MODEL);
    assert_eq!(
        body["instructions"],
        "You research a product before an ad is written about it."
    );
    assert_eq!(
        body["input"],
        json!([{"role": "user", "content": [{"type": "input_text", "text": TASK}]}])
    );
    assert_eq!(body["tools"], json!([{ "type": SEARCH_TOOL }]));
    assert_eq!(SEARCH_TOOL, "web_search", "not the legacy preview");
    assert_eq!(body["tool_choice"], "auto");
    assert_eq!(
        body["max_tool_calls"], 13,
        "8 searches and 5 pages under OpenAI's one cap"
    );
    assert_eq!(body["include"], json!([SOURCES]));
    assert_eq!(body["stream"], true);
    assert_eq!(body["store"], false);
    assert_eq!(body["prompt_cache_options"], json!({"mode": "explicit"}));
    assert_eq!(body["reasoning"], json!({"effort": "high"}));
    assert_eq!(body["max_output_tokens"], MAX_TOKENS);
    assert_eq!(body["text"]["format"], json!({"type": "text"}));
}

#[test]
fn the_research_goes_to_the_model_it_was_given() {
    let openai = researcher(&["research-whole"]).with_model(MAIN_MODELS[1]);
    assert_eq!(openai.model(), "gpt-6.3-astra");
    openai.research(&key(), &request()).unwrap();
    assert_eq!(openai.transport().sent()[0].body["model"], "gpt-6.3-astra");
}

#[test]
fn pictures_go_before_the_task() {
    let openai = researcher(&["research-whole"]);
    let mut request = request();
    request.images = vec![TextImage {
        bytes: vec![1, 2, 3],
        format: ImageFormat::Png,
        label: Some("The product".into()),
    }];
    openai.research(&key(), &request).unwrap();
    let content = &openai.transport().sent()[0].body["input"][0]["content"];
    assert_eq!(
        content[0],
        json!({"type": "input_text", "text": "The product"})
    );
    assert_eq!(
        content[1],
        json!({"type": "input_image", "image_url": "data:image/png;base64,AQID"})
    );
    assert_eq!(content[2]["text"], TASK);
}

#[test]
fn a_research_allowed_no_call_gets_no_tool() {
    let openai = researcher(&["research-whole"]);
    let mut request = request();
    request.limits = ResearchLimits {
        searches: 0,
        fetches: 0,
        page_tokens: 20_000,
    };
    openai.research(&key(), &request).unwrap();
    let body = &openai.transport().sent()[0].body;
    for field in ["tools", "tool_choice", "max_tool_calls", "include"] {
        assert!(body.get(field).is_none(), "{field} was sent");
    }
}

#[test]
fn the_notes_come_back_with_the_pages_read_and_every_call_counted() {
    let openai = researcher(&["research-whole"]);
    let notes = openai.research(&key(), &request()).unwrap();

    assert!(notes.text.starts_with("## Notes\n\nThe Lumen Arc lights"));
    assert!(notes.text.ends_with("(https://shop.example/lumen-arc)."));
    assert_eq!(notes.model, ANSWERED_BY);
    let pages: Vec<(&str, &str)> = notes
        .pages
        .iter()
        .map(|page| (page.url.as_str(), page.title.as_str()))
        .collect();
    assert_eq!(
        pages,
        [
            (
                "https://reviews.example/desk-lamps-2026",
                "Desk lamps compared 2026"
            ),
            ("https://shop.example/lumen-arc", ""),
            ("https://lumenarc.example/", "Lumen Arc — the desk lamp"),
        ],
        "the forum page was consulted and not used"
    );
    assert!(notes.pages.iter().all(|page| page.read_at.is_none()));
    assert_eq!(
        notes.usage,
        Metered {
            input_tokens: 48_210 - 30_720,
            cache_read_tokens: 30_720,
            output_tokens: 5_130,
            // A search, an opened page and a look inside it.
            searches: 3,
            ..Metered::default()
        }
    );
}

#[test]
fn a_research_cut_at_its_room_is_billed_with_its_calls() {
    let openai = researcher(&["research-max-output-tokens"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(failure.detail.contains("token limit"), "{}", failure.detail);
    let billed = failure.billed.expect("OpenAI billed what it wrote");
    assert_eq!(billed.model, ANSWERED_BY);
    assert_eq!(
        billed.usage,
        Metered {
            input_tokens: 39_800 - 20_480,
            cache_read_tokens: 20_480,
            output_tokens: 32_000,
            searches: 2,
            ..Metered::default()
        }
    );
    assert_eq!(openai.transport().sent().len(), 1, "never sent again");
}

#[test]
fn a_research_that_ends_on_a_call_wrote_no_notes_and_is_billed() {
    let openai = researcher(&["research-no-notes"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert_eq!(failure.detail, "the research wrote no notes");
    let billed = failure.billed.unwrap();
    assert_eq!(billed.usage.searches, 1);
    assert_eq!(billed.usage.input_tokens, 21_000);
}

#[test]
fn credits_used_up_fail_at_once_and_are_not_sent_again() {
    let openai = researcher(&["responses-credit-exhausted"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert!(failure.billed.is_none());
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_dropped_answer_is_lost_and_not_asked_for_again() {
    let openai = researcher(&["responses-dropped-midway"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(openai.transport().sent().len(), 1);
}

#[test]
fn a_research_already_cancelled_sends_nothing() {
    let openai = researcher(&["research-whole"]);
    let stop = Stop::when(|| true);
    let failure = openai
        .research_until(&key(), &request(), &stop)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert!(openai.transport().sent().is_empty());
}

#[test]
fn the_estimate_is_the_ceiling_of_openai_s_caps() {
    let openai = researcher(&[]);
    let most = openai.ceiling(&ResearchLimits::PRODUCT, 3_000);
    let held = 3_000 + SEARCH_CONTEXT_TOKENS + u64::from(MAX_TOKENS);
    assert_eq!(most.input_tokens, 3_000 + 13 * held);
    assert_eq!(most.output_tokens, u64::from(MAX_TOKENS));
    assert_eq!(most.searches, 13);
}

#[test]
fn a_research_that_failed_uncounted_is_still_billed_for_its_calls() {
    let openai = researcher(&["research-failed-uncounted"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    let billed = failure.billed.expect("OpenAI billed the calls it made");
    assert_eq!(billed.model, ANSWERED_BY);
    assert_eq!(
        billed.usage,
        Metered {
            searches: 2,
            ..Metered::default()
        }
    );
    assert_eq!(openai.transport().sent().len(), 1, "never sent again");
}

#[test]
fn a_research_that_wrote_nothing_is_billed_with_its_calls() {
    let openai = researcher(&["research-calls-only"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    let billed = failure.billed.unwrap();
    assert_eq!(billed.usage.searches, 1);
    assert_eq!(billed.usage.output_tokens, 2_400);
}

#[test]
fn a_research_the_moderation_stopped_is_declined_and_billed_with_its_calls() {
    let openai = researcher(&["research-content-filter"]);
    let failure = openai.research(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert_eq!(failure.billed.unwrap().usage.searches, 2);
}

#[test]
fn a_rate_limit_that_started_nothing_is_waited_out_and_the_research_sent_again() {
    let openai = researcher(&["responses-rate-limited", "research-whole"]);
    let notes = openai.research(&key(), &request()).unwrap();
    assert_eq!(notes.usage.searches, 3);
    assert_eq!(openai.transport().sent().len(), 2);
}
