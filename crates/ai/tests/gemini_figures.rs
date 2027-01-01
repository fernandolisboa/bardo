//! Figures with a see-through ground against recorded responses (see
//! `fixtures/gemini-figures/README.md`). No test calls Google.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_ai::GeminiImages;
use bardo_ai::gemini::{IMAGE_MODEL, MAX_REFERENCES, NANO_BANANA_PRO};
use bardo_ai::gemini_figures::{INTERACTIONS_URL, LIST_TOKENS};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, FigureRequest, ImageFormat, ImageGenerator, Metered, Provider, ProviderFailure,
    ProviderFailureKind, ReferenceImage,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "AIzaSyTestKeyForBardo0000000000000000";
const PROMPT: &str = "Standing relaxed with both arms at the sides.\nA red fox in a coat.";
const FIGURE: &[u8] = include_bytes!("fixtures/gemini-figures/figure-3x4.png");
fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn request() -> FigureRequest {
    FigureRequest {
        model: IMAGE_MODEL.into(),
        prompt: PROMPT.into(),
        references: Vec::new(),
    }
}

type Waits = Arc<Mutex<Vec<Duration>>>;

fn images(answers: &[&str]) -> (GeminiImages<Scripted>, Waits) {
    let answers = answers
        .iter()
        .map(|name| match *name {
            "bad-gateway" => fixture("gemini", "generate-bad-gateway"),
            "rate-limited" => fixture("gemini", "generate-rate-limited"),
            name => fixture("gemini-figures", name),
        })
        .collect();
    let (sleeper, waits) = recording_sleeper();
    let adapter = GeminiImages::with_transport(Scripted::new(answers)).with_sleeper(sleeper);
    (adapter, waits)
}

fn refused(answers: &[&str]) -> (ProviderFailure, usize) {
    let (adapter, _) = images(answers);
    let failure = adapter.draw_figure(&key(), &request()).unwrap_err();
    (failure, adapter.transport().sent().len())
}

/// The whole request: kept by nobody, and with nothing said of what is
/// behind the figure but the see-through ground asked for.
#[test]
fn a_figure_is_asked_with_exactly_this_request() {
    let (adapter, _) = images(&["drawn"]);
    adapter.draw_figure(&key(), &request()).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(sent.url, INTERACTIONS_URL);
    assert_eq!(sent.header("x-goog-api-key"), Some(KEY));
    assert_eq!(sent.header("Api-Revision"), Some("2026-05-20"));
    assert_eq!(
        sent.body,
        serde_json::json!({
            "model": "gemini-nano-banana-3",
            "input": [{ "type": "text", "text": PROMPT }],
            "response_format": {
                "type": "image",
                "background": "transparent",
                "mime_type": "image/png",
                "aspect_ratio": "3:4",
                "image_size": "1K",
            },
            "store": false,
        })
    );
}

#[test]
fn what_it_is_drawn_from_goes_before_the_prompt() {
    let (adapter, _) = images(&["drawn"]);
    let asked = FigureRequest {
        references: vec![ReferenceImage {
            bytes: FIGURE.to_vec(),
            format: ImageFormat::Png,
        }],
        ..request()
    };
    adapter.draw_figure(&key(), &asked).unwrap();
    let input = &adapter.transport().sent()[0].body["input"];
    assert_eq!(input[0]["type"], "image");
    assert_eq!(input[0]["mime_type"], "image/png");
    assert_eq!(
        input[0]["data"],
        base64::engine::general_purpose::STANDARD.encode(FIGURE)
    );
    assert_eq!(input[1]["text"], PROMPT);
}

#[test]
fn the_picture_comes_back_with_its_thoughts_counted_as_text() {
    let (adapter, _) = images(&["drawn"]);
    let image = adapter.draw_figure(&key(), &request()).unwrap();
    assert_eq!(image.bytes, FIGURE);
    assert_eq!(image.format, ImageFormat::Png);
    assert_eq!(image.model, IMAGE_MODEL);
    assert_eq!(
        image.usage,
        Metered {
            input_tokens: 1_164,
            output_tokens: 675,
            image_tokens: 1_120,
            ..Metered::default()
        }
    );

    // One that came with no count is still a picture that was paid.
    let (adapter, _) = images(&["drawn-uncounted"]);
    let image = adapter.draw_figure(&key(), &request()).unwrap();
    assert_eq!(image.usage.image_tokens, LIST_TOKENS);
}

#[test]
fn a_refusal_that_started_nothing_goes_once_more_and_no_further() {
    let (adapter, waits) = images(&["refused", "drawn"]);
    let image = adapter.draw_figure(&key(), &request()).unwrap();
    assert_eq!(image.bytes, FIGURE);
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].body, sent[1].body);
    assert_eq!(waits.lock().unwrap().len(), 1);

    let (failure, sent) = refused(&["refused", "refused"]);
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(failure.detail.contains("prohibited content"), "{failure}");
    assert_eq!(failure.billed, None);
    assert_eq!(sent, 2);
}

#[test]
fn an_answer_that_counted_tokens_is_billed_and_never_sent_again() {
    for (answer, kind, image_tokens) in [
        ("no-picture", ProviderFailureKind::Declined, 0),
        ("not-a-picture", ProviderFailureKind::Unexpected, 1_120),
        ("refused-counted", ProviderFailureKind::Declined, 1_120),
    ] {
        let (failure, sent) = refused(&[answer]);
        assert_eq!(failure.kind, kind, "{answer}");
        let billed = failure.billed.expect(answer);
        assert_eq!(billed.model, IMAGE_MODEL);
        assert_eq!(billed.usage.image_tokens, image_tokens, "{answer}");
        assert_eq!(sent, 1, "{answer}");
    }
}

#[test]
fn a_lost_answer_is_never_sent_again() {
    let (failure, sent) = refused(&["bad-gateway"]);
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(sent, 1);
    // Nor is one lost on the second try.
    let (failure, sent) = refused(&["refused", "bad-gateway"]);
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(sent, 2);
}

#[test]
fn another_error_is_told_once_and_a_limit_is_waited_for() {
    let (failure, sent) = refused(&["invalid"]);
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert_eq!(sent, 1);
    let (adapter, _) = images(&["rate-limited", "drawn"]);
    adapter.draw_figure(&key(), &request()).unwrap();
    assert_eq!(adapter.transport().sent().len(), 2);
}

#[test]
fn only_a_model_with_a_see_through_ground_is_asked() {
    let (adapter, _) = images(&[]);
    let see_through: Vec<String> = adapter
        .models()
        .iter()
        .filter(|model| model.figures.is_some())
        .map(|model| model.id.model().to_owned())
        .collect();
    assert_eq!(see_through, [IMAGE_MODEL]);
    for model in [NANO_BANANA_PRO, "gemini-3.1-flash-image"] {
        let asked = FigureRequest {
            model: model.into(),
            ..request()
        };
        let failure = adapter.draw_figure(&key(), &asked).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    }
    let crowded = FigureRequest {
        references: vec![
            ReferenceImage {
                bytes: vec![1],
                format: ImageFormat::Png,
            };
            MAX_REFERENCES + 1
        ],
        ..request()
    };
    assert!(adapter.draw_figure(&key(), &crowded).is_err());
    assert!(adapter.transport().sent().is_empty(), "nothing was sent");
}
