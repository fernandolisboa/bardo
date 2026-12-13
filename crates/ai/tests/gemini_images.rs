//! Nano Banana images against recorded responses (see
//! `fixtures/gemini/README.md`). No test calls Gemini.

mod common;

use bardo_ai::GeminiImages;
use bardo_ai::gemini::{
    IMAGE_MODEL, IMAGE_SIZE, MAX_REFERENCES, MODELS_URL, NANO_BANANA_3, NANO_BANANA_PRO,
};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, AspectRatio, ImageFormat, ImageGenerator, ImageModelRef, ImageRequest, ImageShape,
    Metered, Provider, ProviderFailureKind, ReferenceImage, current_image_model,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "AIzaSyTestKeyForBardo0000000000000000";
const PROMPT: &str = "A lighthouse on a cliff at dusk, painterly, wide frame.";
const FINAL_IMAGE: &[u8] = include_bytes!("fixtures/gemini/scene-16x9.png");

fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn request() -> ImageRequest {
    ImageRequest {
        model: IMAGE_MODEL.into(),
        prompt: PROMPT.into(),
        shape: AspectRatio::Landscape.into(),
        references: Vec::new(),
    }
}

fn images(answers: &[&str]) -> GeminiImages<Scripted> {
    let answers = answers.iter().map(|name| fixture("gemini", name)).collect();
    let (sleeper, _) = recording_sleeper();
    GeminiImages::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

#[test]
fn sends_the_prompt_for_one_wide_image_with_the_key_in_a_header() {
    let adapter = images(&["generate-image"]);
    adapter.generate(&key(), &request()).unwrap();

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(
        sent.url,
        format!("{MODELS_URL}/{IMAGE_MODEL}:generateContent")
    );
    assert_eq!(sent.header("x-goog-api-key"), Some(KEY));
    assert!(!sent.url.contains(KEY));
    assert_eq!(sent.body["contents"][0]["parts"][0]["text"], PROMPT);
    let config = &sent.body["generationConfig"];
    assert_eq!(config["responseModalities"], serde_json::json!(["IMAGE"]));
    assert_eq!(config["imageConfig"]["aspectRatio"], "16:9");
    assert_eq!(config["imageConfig"]["imageSize"], IMAGE_SIZE);
}

/// The request Bardo sent for every picture before models could be chosen
/// (#568): the default must still produce exactly this one.
#[test]
fn the_default_model_sends_the_request_it_always_sent() {
    let adapter = images(&["generate-image"]);
    assert_eq!(adapter.models()[0].id.model(), IMAGE_MODEL, "the default");
    adapter.generate(&key(), &request()).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(
        sent.url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-image:generateContent"
    );
    assert_eq!(
        sent.body,
        serde_json::json!({
            "contents": [{ "role": "user", "parts": [{ "text": PROMPT }] }],
            "generationConfig": {
                "responseModalities": ["IMAGE"],
                "imageConfig": { "aspectRatio": "16:9", "imageSize": "2K" },
            },
        })
    );
}

#[test]
fn offers_nano_banana_2_first_then_3_and_pro() {
    let adapter = images(&[]);
    assert_eq!(adapter.provider(), Provider::Gemini);
    let models = adapter.models();
    let ids: Vec<&str> = models.iter().map(|model| model.id.model()).collect();
    assert_eq!(ids, [IMAGE_MODEL, NANO_BANANA_3, NANO_BANANA_PRO]);
    let names: Vec<String> = models.iter().map(|model| model.name.to_string()).collect();
    assert_eq!(names, ["Nano Banana 2", "Nano Banana 3", "Nano Banana Pro"]);
    for model in &models {
        assert_eq!(model.id.provider(), Provider::Gemini);
        assert_eq!(model.max_references, MAX_REFERENCES);
    }
}

#[test]
fn each_new_model_draws_on_its_own_address_and_records_what_it_used() {
    for (model, fixture_name, thinking, image_tokens) in [
        (NANO_BANANA_3, "generate-image-nano-banana-3", 604, 1_680),
        (NANO_BANANA_PRO, "generate-image-pro", 1_342, 1_120),
    ] {
        let adapter = images(&[fixture_name]);
        let asked = ImageRequest {
            model: model.into(),
            ..request()
        };
        let image = adapter.generate(&key(), &asked).unwrap();
        let sent = &adapter.transport().sent()[0];
        assert_eq!(sent.url, format!("{MODELS_URL}/{model}:generateContent"));
        // The same request as the default's, on another model.
        let config = &sent.body["generationConfig"];
        assert_eq!(config["imageConfig"]["imageSize"], IMAGE_SIZE);
        assert_eq!(config["imageConfig"]["aspectRatio"], "16:9");
        assert_eq!(image.model, model);
        assert_eq!(image.bytes, FINAL_IMAGE);
        assert_eq!(
            image.usage,
            Metered {
                input_tokens: 14,
                output_tokens: thinking,
                image_tokens,
                ..Metered::default()
            },
            "{model}"
        );
    }
}

#[test]
fn a_model_not_offered_or_too_many_references_send_nothing() {
    let adapter = images(&[]);
    let unknown = ImageRequest {
        model: "imagen-4.0-generate-001".into(),
        ..request()
    };
    let failure = adapter.generate(&key(), &unknown).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    let crowded = ImageRequest {
        references: vec![
            ReferenceImage {
                bytes: FINAL_IMAGE.to_vec(),
                format: ImageFormat::Png,
            };
            MAX_REFERENCES + 1
        ],
        ..request()
    };
    let failure = adapter.generate(&key(), &crowded).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_retired_model_is_read_as_the_one_google_names_in_its_place() {
    let adapter = images(&[]);
    let (models, retired) = (adapter.models(), adapter.retired());
    for (gone, now) in [
        ("gemini-3-pro-image-preview", NANO_BANANA_PRO),
        ("gemini-3.1-flash-image-preview", NANO_BANANA_3),
        ("gemini-2.5-flash-image-preview", NANO_BANANA_3),
        ("gemini-2.0-flash-preview-image-generation", NANO_BANANA_3),
    ] {
        let saved = ImageModelRef::new(Provider::Gemini, gone).unwrap();
        let current = current_image_model(&models, &retired, &saved).unwrap();
        assert_eq!(current.model.id.model(), now, "{gone}");
        assert_eq!(current.replaces.unwrap().id, saved);
    }
    // Every replacement is offered.
    for gone in &retired {
        assert!(models.iter().any(|model| model.id == gone.replacement));
    }
}

#[test]
fn a_short_asks_for_a_tall_image() {
    let adapter = images(&["generate-image"]);
    let tall = ImageRequest {
        shape: AspectRatio::Vertical.into(),
        ..request()
    };
    adapter.generate(&key(), &tall).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(
        sent.body["generationConfig"]["imageConfig"]["aspectRatio"],
        "9:16"
    );
}

#[test]
fn reference_portraits_go_inline_after_the_prompt_in_order() {
    let adapter = images(&["generate-image"]);
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
    let with = ImageRequest {
        references: vec![
            ReferenceImage {
                bytes: FINAL_IMAGE.to_vec(),
                format: ImageFormat::Png,
            },
            ReferenceImage {
                bytes: jpeg.clone(),
                format: ImageFormat::Jpeg,
            },
        ],
        ..request()
    };
    adapter.generate(&key(), &with).unwrap();
    let parts = &adapter.transport().sent()[0].body["contents"][0]["parts"];
    assert_eq!(parts.as_array().unwrap().len(), 5);
    assert_eq!(parts[0]["text"], PROMPT);
    // Each image comes after the number the prompt calls it by.
    assert_eq!(parts[1]["text"], "Reference 1:");
    assert_eq!(parts[3]["text"], "Reference 2:");
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    assert_eq!(parts[2]["inlineData"]["mimeType"], "image/png");
    assert_eq!(parts[2]["inlineData"]["data"], encode(FINAL_IMAGE));
    assert_eq!(parts[4]["inlineData"]["mimeType"], "image/jpeg");
    assert_eq!(parts[4]["inlineData"]["data"], encode(&jpeg));
}

#[test]
fn a_persona_look_asks_for_a_portrait() {
    let adapter = images(&["generate-image"]);
    let portrait = ImageRequest {
        shape: ImageShape::Portrait,
        ..request()
    };
    adapter.generate(&key(), &portrait).unwrap();
    let config = &adapter.transport().sent()[0].body["generationConfig"]["imageConfig"];
    assert_eq!(config["aspectRatio"], "2:3");
    assert_eq!(config["imageSize"], IMAGE_SIZE);
}

#[test]
fn returns_the_final_image_not_the_drafts_with_the_tokens_counted() {
    let image = images(&["generate-image"])
        .generate(&key(), &request())
        .unwrap();
    assert_eq!(image.bytes, FINAL_IMAGE, "the thought image is a draft");
    assert_eq!(image.format, ImageFormat::Png);
    assert_eq!(image.model, "gemini-3.1-flash-image");
    assert_eq!(
        image.usage,
        Metered {
            input_tokens: 14,
            output_tokens: 218,
            image_tokens: 1_680,
            ..Metered::default()
        },
        "thinking is billed as text output, the image apart"
    );
}

#[test]
fn without_a_breakdown_the_whole_answer_counts_as_image() {
    let image = images(&["generate-image-no-breakdown"])
        .generate(&key(), &request())
        .unwrap();
    assert_eq!(image.usage.image_tokens, 1_680);
    assert_eq!(image.usage.output_tokens, 218);
}

#[test]
fn a_blocked_prompt_or_a_filtered_image_is_declined() {
    for name in ["generate-blocked-prompt", "generate-image-safety"] {
        let failure = images(&[name]).generate(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Declined, "{name}");
    }
    let safety = images(&["generate-image-safety"])
        .generate(&key(), &request())
        .unwrap_err();
    assert!(safety.detail.contains("IMAGE_SAFETY"), "{}", safety.detail);
    assert!(
        safety.detail.contains("Prohibited Use"),
        "{}",
        safety.detail
    );
}

#[test]
fn errors_are_classified() {
    for (name, kind) in [
        ("generate-rejected", ProviderFailureKind::Rejected),
        ("generate-text-only", ProviderFailureKind::Unexpected),
        ("generate-not-an-image", ProviderFailureKind::Unexpected),
    ] {
        let failure = images(&[name]).generate(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
    }
    let rejected = images(&["generate-rejected"])
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(
        rejected.detail,
        "API key not valid. Please pass a valid API key."
    );
    let text = images(&["generate-text-only"])
        .generate(&key(), &request())
        .unwrap_err();
    assert!(text.detail.contains("description of the lighthouse"));
}

#[test]
fn overload_and_rate_limits_are_retried_before_failing() {
    let adapter = images(&[
        "generate-overloaded",
        "generate-rate-limited",
        "generate-image",
    ]);
    assert!(adapter.generate(&key(), &request()).is_ok());
    assert_eq!(adapter.transport().sent().len(), 3);

    let spent = images(&[
        "generate-rate-limited",
        "generate-rate-limited",
        "generate-rate-limited",
        "generate-rate-limited",
    ])
    .generate(&key(), &request())
    .unwrap_err();
    assert_eq!(spent.kind, ProviderFailureKind::LimitReached);
}

#[test]
fn offline_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let failure = GeminiImages::with_transport(Scripted::offline())
        .with_sleeper(sleeper)
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn an_image_whose_answer_is_lost_is_asked_for_once() {
    let adapter = GeminiImages::with_transport(Scripted::losing_the_answer());
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = images(&["generate-bad-gateway"]);
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn gemini_failing_on_its_side_is_told_once_and_left_to_the_queue() {
    let adapter = images(&["generate-internal"]);
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn an_answer_without_an_image_says_what_it_billed() {
    let failure = images(&["generate-text-only"])
        .generate(&key(), &request())
        .unwrap_err();
    let billed = failure.billed.expect("the answer reports its usage");
    assert_eq!(billed.model, IMAGE_MODEL);
    // Without a breakdown the answer's tokens count as image tokens.
    assert_eq!(
        billed.usage,
        Metered {
            input_tokens: 12,
            image_tokens: 10,
            ..Metered::default()
        }
    );
    // An image held back by the safety filter was still thought about.
    let filtered = images(&["generate-image-safety"])
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(
        filtered.billed.map(|billed| billed.usage),
        Some(Metered {
            input_tokens: 12,
            output_tokens: 128,
            ..Metered::default()
        })
    );
    // A refused key used nothing.
    let rejected = images(&["generate-rejected"])
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(rejected.billed, None);
}
