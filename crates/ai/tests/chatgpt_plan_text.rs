//! OpenAI's text on the ChatGPT plan against recorded responses (see
//! `fixtures/chatgpt-plan-text/README.md`). No test calls OpenAI.

mod common;

use bardo_ai::ChatGptPlanText;
use bardo_domain::{
    ApiKey, LimitReason, Provider, ProviderFailure, ProviderFailureKind, Stop, TextEffort,
    TextFormat, TextModel, TextRequest,
};
use common::{Scripted, fixture, recording_sleeper};

const TOKEN: &str = "eyJplan-access-token-0001";
const SCHEMA: &str = r#"{"type":"object","properties":{"themes":{"type":"array","items":{"type":"string"}}},"required":["themes"],"additionalProperties":false}"#;
const MODEL: &str = "gpt-6.2-sol";

fn token() -> ApiKey {
    ApiKey::access_token(TOKEN).unwrap()
}

fn request(format: TextFormat) -> TextRequest {
    TextRequest {
        model: TextModel::Main,
        effort: TextEffort::Careful,
        answer_tokens: Some(9_000),
        instructions: "You plan videos for a faceless channel.".into(),
        prompt: "Propose three themes about space history.".into(),
        images: Vec::new(),
        format,
    }
}

fn json() -> TextRequest {
    request(TextFormat::Json {
        schema: SCHEMA.into(),
    })
}

fn plan(
    answers: &[&str],
) -> (
    ChatGptPlanText<Scripted>,
    std::sync::Arc<std::sync::Mutex<Vec<std::time::Duration>>>,
) {
    let answers = answers
        .iter()
        .map(|name| fixture("chatgpt-plan-text", name))
        .collect();
    let (sleeper, waits) = recording_sleeper();
    (
        ChatGptPlanText::with_transport(Scripted::new(answers)).with_sleeper(sleeper),
        waits,
    )
}

fn refused(name: &str) -> (ProviderFailure, usize) {
    let (plan, _) = plan(&[name, name, name, name, name]);
    let failure = plan
        .write(MODEL, &token(), &request(TextFormat::Prose), &Stop::never())
        .unwrap_err();
    (failure, plan.transport().sent().len())
}

#[test]
fn a_plan_request_keeps_to_the_previews_rules() {
    let (plan, _) = plan(&["plan-json"]);
    plan.write(MODEL, &token(), &json(), &Stop::never())
        .unwrap();
    let sent = plan.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.url, "https://api.openai.com/v1/responses");
    assert!(
        sent.headers
            .iter()
            .any(|(name, value)| name == "authorization" && value == &format!("Bearer {TOKEN}"))
    );
    let body = &sent.body;
    assert_eq!(body["store"], false);
    assert_eq!(body["stream"], true);
    assert_eq!(body["model"], MODEL);
    assert_eq!(
        body["instructions"],
        "You plan videos for a faceless channel."
    );
    // The instructions never ride as a system message item.
    for item in body["input"].as_array().unwrap() {
        assert_ne!(item["role"], "system");
    }
    // None of the fields the preview refuses, and no cache rule it does
    // not name.
    for refused in [
        "background",
        "conversation",
        "max_output_tokens",
        "max_tool_calls",
        "metadata",
        "moderation",
        "multi_agent",
        "prompt",
        "prompt_cache_retention",
        "prompt_cache_options",
        "safety_identifier",
        "temperature",
        "top_logprobs",
        "top_p",
        "truncation",
        "user",
        "previous_response_id",
        "tools",
    ] {
        assert!(body.get(refused).is_none(), "{refused} was sent");
    }
    // JSON by schema is sent: the recorded answer takes it.
    assert_eq!(body["text"]["format"]["type"], "json_schema");
    assert_eq!(body["text"]["format"]["strict"], true);
}

#[test]
fn a_plan_answer_is_recorded_under_the_plan_at_its_model() {
    let (plan, _) = plan(&["plan-prose"]);
    let written = plan
        .write(MODEL, &token(), &request(TextFormat::Prose), &Stop::never())
        .unwrap();
    assert_eq!(written.provider, Provider::ChatGptPlan);
    assert!(written.model.starts_with("gpt-6.2-sol"));
    assert!(written.usage.output_tokens > 0);
    assert!(!written.text.is_empty());
}

#[test]
fn a_json_answer_on_the_plan_reads_as_on_the_key() {
    let (plan, _) = plan(&["plan-json"]);
    let written = plan
        .write(MODEL, &token(), &json(), &Stop::never())
        .unwrap();
    let themes: serde_json::Value = serde_json::from_str(&written.text).unwrap();
    assert_eq!(themes["themes"].as_array().unwrap().len(), 3);
}

#[test]
fn the_usage_limit_is_a_plan_limit_with_no_reset_and_is_not_sent_again() {
    let (failure, sent) = refused("plan-usage-limit");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(
        failure.limit,
        Some(LimitReason::PlanLimit { resets_at: None })
    );
    assert!(failure.refused_unbilled());
    assert_eq!(failure.provider, Some(Provider::ChatGptPlan));
    assert!(
        failure.detail.contains("Settings › Usage"),
        "{}",
        failure.detail
    );
}

#[test]
fn the_usage_limit_in_the_stream_before_any_text_is_a_plan_limit() {
    let (failure, sent) = refused("plan-usage-limit-at-start");
    assert_eq!(sent, 1);
    assert_eq!(
        failure.limit,
        Some(LimitReason::PlanLimit { resets_at: None })
    );
    assert!(failure.refused_unbilled());
}

#[test]
fn the_usage_limit_after_text_began_is_a_lost_answer() {
    let (failure, sent) = refused("plan-usage-limit-midway");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(failure.limit, None);
    assert!(!failure.refused_unbilled());
}

#[test]
fn a_plan_that_refuses_the_answers_format_sends_the_request_to_the_key_rules() {
    let (failure, sent) = refused("plan-unsupported-format");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(failure.limit, Some(LimitReason::PlanCannotTake));
    assert!(failure.detail.contains("text.format"), "{}", failure.detail);
}

#[test]
fn any_other_unsupported_capability_fails_naming_it() {
    let (failure, sent) = refused("plan-unsupported-model");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert_eq!(failure.limit, None);
    assert!(failure.detail.contains("model"), "{}", failure.detail);
}

#[test]
fn an_account_the_plan_is_not_for_is_not_allowed_and_not_retried() {
    let (failure, sent) = refused("plan-not-eligible");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(failure.detail.contains("cannot be used by this account"));
}

#[test]
fn a_refused_sign_in_reads_as_refused_structured_or_bare() {
    for name in ["plan-invalid-user", "plan-bare-401"] {
        let (failure, sent) = refused(name);
        assert_eq!(sent, 1, "{name}");
        assert_eq!(failure.kind, ProviderFailureKind::Rejected, "{name}");
    }
}

#[test]
fn the_plan_unavailable_for_now_is_tried_again_as_the_key_is() {
    for name in [
        "plan-usage-unavailable",
        "plan-user-unavailable",
        "plan-bare-503",
    ] {
        let (failure, sent) = refused(name);
        // The first try and the key route's three retries.
        assert_eq!(sent, 4, "{name}");
        assert_eq!(failure.kind, ProviderFailureKind::ProviderDown, "{name}");
    }
}

#[test]
fn a_bare_403_and_refused_grants_are_not_allowed_with_openais_reason() {
    let (failure, sent) = refused("plan-bare-403");
    assert_eq!(sent, 1);
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(failure.detail.contains("Country"), "{}", failure.detail);
    for name in [
        "plan-scope-not-authorized",
        "plan-invalid-authorization-context",
        "plan-route-not-supported",
    ] {
        let (failure, sent) = refused(name);
        assert_eq!(sent, 1, "{name}");
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{name}");
    }
}

#[test]
fn a_rate_limit_coded_or_bare_is_waited_on_and_never_reads_as_the_usage_limit() {
    for name in ["plan-rate-limit", "plan-bare-429"] {
        let (failure, sent) = refused(name);
        assert!(sent > 1, "{name}: tried again");
        assert_eq!(failure.kind, ProviderFailureKind::LimitReached, "{name}");
        assert_eq!(failure.limit, Some(LimitReason::RateLimit), "{name}");
        assert!(!failure.limit.unwrap().is_plan(), "{name}: never switches");
    }
}

#[test]
fn a_stopped_request_is_never_sent() {
    let (plan, _) = plan(&["plan-prose"]);
    let failure = plan
        .write(
            MODEL,
            &token(),
            &request(TextFormat::Prose),
            &Stop::when(|| true),
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert!(plan.transport().sent().is_empty());
}
