//! OpenAI pictures against recorded responses (see
//! `fixtures/openai/README.md`). No test calls OpenAI.

mod common;

use bardo_ai::OpenAiImages;
use bardo_ai::http::{Method, TransportError};
use bardo_ai::openai_images::{EDITS_URL, GENERATIONS_URL, MAX_REFERENCES, MODELS, size};
use bardo_domain::{
    ApiKey, AspectRatio, FigureRequest, Figures, ImageFormat, ImageGenerator, ImageRequest,
    ImageShape, Metered, Provider, ProviderFailureKind, ReferenceImage,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};

/// OpenAI is not yet a provider the user saves a key for (#570): any key
/// text stands in, as in the text tests.
const KEY: &str = "sk-proj-TestKeyForBardo00000000000000000001";
const PROMPT: &str = "A lighthouse on a cliff at dusk, painterly, wide frame.";
const PICTURE: &[u8] = include_bytes!("fixtures/gemini/scene-16x9.png");

fn key() -> ApiKey {
    ApiKey::parse(Provider::Claude, KEY).unwrap()
}

fn request() -> ImageRequest {
    ImageRequest {
        model: "gpt-image-2.6-sunburst/medium".into(),
        prompt: PROMPT.into(),
        shape: AspectRatio::Landscape.into(),
        references: Vec::new(),
    }
}

fn reference(bytes: &[u8], format: ImageFormat) -> ReferenceImage {
    ReferenceImage {
        bytes: bytes.to_vec(),
        format,
    }
}

fn images(answers: &[&str]) -> OpenAiImages<Scripted> {
    let answers = answers
        .iter()
        .map(|name| match *name {
            "rejected" | "bad-gateway" | "server-error" => {
                fixture("openai", &format!("responses-{name}"))
            }
            name => fixture("openai", &format!("images-{name}")),
        })
        .collect();
    let (sleeper, _) = recording_sleeper();
    OpenAiImages::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

#[test]
fn the_catalog_has_sunburst_first_and_flare_each_standard_and_fine() {
    let ids: Vec<&str> = MODELS.iter().map(|model| model.id).collect();
    assert_eq!(
        ids,
        [
            "gpt-image-2.6-sunburst/medium",
            "gpt-image-2.6-sunburst/high",
            "gpt-image-2.6-flare/medium",
            "gpt-image-2.6-flare/high",
        ]
    );
    assert_eq!(MODELS[1].name().to_string(), "GPT Image 2.6 Sunburst Fine");
    for model in MODELS {
        assert!(model.id.starts_with(model.model));
        assert!(model.id.ends_with(model.quality));
        assert_eq!(model.max_references, MAX_REFERENCES);
    }
}

#[test]
fn without_references_it_asks_for_a_generation_with_the_key_in_a_header() {
    let adapter = images(&["generated"]);
    adapter.generate(&key(), &request()).unwrap();

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(sent.url, GENERATIONS_URL);
    assert_eq!(
        sent.header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert!(!sent.url.contains(KEY));
    assert_eq!(
        sent.body,
        serde_json::json!({
            "model": "gpt-image-2.6-sunburst",
            "prompt": PROMPT,
            "size": "2048x1152",
            "quality": "medium",
            "n": 1,
            "output_format": "png",
        })
    );
}

#[test]
fn sizes_keep_the_shape_within_what_openai_allows() {
    for (shape, expected, ratio) in [
        (
            ImageShape::Frame(AspectRatio::Vertical),
            "1152x2048",
            9.0 / 16.0,
        ),
        (
            ImageShape::Frame(AspectRatio::Landscape),
            "2048x1152",
            16.0 / 9.0,
        ),
        (ImageShape::Portrait, "1024x1536", 2.0 / 3.0),
    ] {
        let size = size(shape);
        assert_eq!(size, expected);
        let (width, height) = size.split_once('x').unwrap();
        let (width, height): (u32, u32) = (width.parse().unwrap(), height.parse().unwrap());
        assert_eq!((width % 16, height % 16), (0, 0), "{size}");
        assert!((f64::from(width) / f64::from(height) - ratio).abs() < 1e-9);
        let pixels = width * height;
        assert!((655_360..=2560 * 1440).contains(&pixels), "{size}");
        assert!(width.max(height) <= 3840);
    }
}

#[test]
fn with_references_it_asks_for_an_edit_with_the_pictures_in_order() {
    let adapter = images(&["edited"]);
    let jpeg = [0xFF, 0xD8, 0xFF, 0xD9];
    let with = ImageRequest {
        model: "gpt-image-2.6-flare/high".into(),
        shape: AspectRatio::Vertical.into(),
        references: vec![
            reference(PICTURE, ImageFormat::Png),
            reference(&jpeg, ImageFormat::Jpeg),
        ],
        ..request()
    };
    adapter.generate(&key(), &with).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(sent.url, EDITS_URL);
    assert_eq!(sent.body["model"], "gpt-image-2.6-flare");
    assert_eq!(sent.body["quality"], "high");
    assert_eq!(sent.body["size"], "1152x2048");
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    assert_eq!(
        sent.body["images"],
        serde_json::json!([
            { "image_url": format!("data:image/png;base64,{}", encode(PICTURE)) },
            { "image_url": format!("data:image/jpeg;base64,{}", encode(&jpeg)) },
        ])
    );
    // OpenAI keeps an edit for 30 days unless it is told not to.
    assert_eq!(sent.body["store"], false);
    // The pictures come as a list: the prompt says which is which.
    assert_eq!(
        sent.body["prompt"],
        format!(
            "{PROMPT}\n\nThe 2 attached pictures are Reference 1 to Reference 2, in that order."
        )
    );

    let one = ImageRequest {
        references: vec![reference(PICTURE, ImageFormat::Png)],
        ..request()
    };
    let adapter = images(&["edited"]);
    adapter.generate(&key(), &one).unwrap();
    assert_eq!(
        adapter.transport().sent()[0].body["prompt"],
        format!("{PROMPT}\n\nThe attached picture is Reference 1.")
    );
}

#[test]
fn returns_the_picture_with_the_tokens_counted() {
    let image = images(&["generated"]).generate(&key(), &request()).unwrap();
    assert_eq!(image.bytes, PICTURE);
    assert_eq!(image.format, ImageFormat::Png);
    assert_eq!(image.model, "gpt-image-2.6-sunburst");
    assert_eq!(
        image.usage,
        Metered {
            input_tokens: 31,
            image_tokens: 2_860,
            ..Metered::default()
        }
    );

    let edited = images(&["edited"])
        .generate(
            &key(),
            &ImageRequest {
                model: "gpt-image-2.6-flare/high".into(),
                references: vec![reference(PICTURE, ImageFormat::Png)],
                ..request()
            },
        )
        .unwrap();
    assert_eq!(edited.model, "gpt-image-2.6-flare");
    assert_eq!(
        edited.usage,
        Metered {
            input_tokens: 1_642,
            output_tokens: 34,
            image_tokens: 6_176,
            ..Metered::default()
        },
        "pictures in count as input; text out apart from the picture"
    );
}

#[test]
fn an_answer_without_a_picture_says_what_it_billed() {
    let failure = images(&["no-picture"])
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    let billed = failure.billed.unwrap();
    assert_eq!(billed.model, "gpt-image-2.6-sunburst");
    assert_eq!(billed.usage.image_tokens, 2_860);
}

#[test]
fn a_moderation_refusal_is_declined_and_names_it() {
    let adapter = images(&["moderation-blocked"]);
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(
        failure
            .detail
            .starts_with("OpenAI's moderation blocked the picture (input): "),
        "{}",
        failure.detail
    );
    assert_eq!(adapter.transport().sent().len(), 1, "not sent again");
}

#[test]
fn an_unverified_organization_says_the_step_to_take() {
    let failure = images(&["unverified"])
        .generate(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(
        failure.detail.contains("Settings › Organization › General"),
        "{}",
        failure.detail
    );
}

#[test]
fn errors_are_classified() {
    for (name, kind) in [
        ("rejected", ProviderFailureKind::Rejected),
        ("server-error", ProviderFailureKind::ProviderDown),
        ("bad-gateway", ProviderFailureKind::AnswerLost),
    ] {
        let failure = images(&[name]).generate(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}");
    }
}

#[test]
fn a_rate_limit_is_waited_out_but_used_up_credit_is_not() {
    let adapter = images(&["rate-limited", "generated"]);
    assert!(adapter.generate(&key(), &request()).is_ok());
    assert_eq!(adapter.transport().sent().len(), 2);

    let adapter = images(&["quota"]);
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(adapter.transport().sent().len(), 1, "never sent again");

    let adapter = images(&["rate-limited"; 4]);
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert_eq!(adapter.transport().sent().len(), 4, "three retries");
}

#[test]
fn a_picture_whose_answer_is_lost_is_asked_for_once() {
    let adapter = OpenAiImages::with_transport(Scripted::with_answers(vec![Err(
        TransportError::unanswered("timed out"),
    )]));
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = OpenAiImages::with_transport(Scripted::offline());
    let failure = adapter.generate(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn a_model_not_in_the_catalog_or_too_many_references_send_nothing() {
    let adapter = images(&[]);
    for bad in [
        ImageRequest {
            model: "gpt-image-2.6-sunburst".into(),
            ..request()
        },
        ImageRequest {
            model: "gpt-image-1.5/high".into(),
            ..request()
        },
        ImageRequest {
            references: vec![reference(PICTURE, ImageFormat::Png); MAX_REFERENCES + 1],
            ..request()
        },
    ] {
        let failure = adapter.generate(&key(), &bad).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{bad:?}");
    }
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn the_catalog_is_listed_through_the_picture_port_under_openai() {
    let adapter = images(&[]);
    assert_eq!(adapter.provider(), bardo_domain::Provider::OpenAi);
    let models = adapter.models();
    assert_eq!(models.len(), MODELS.len());
    assert_eq!(models[0].id.model(), MODELS[0].id, "the default first");
    assert!(
        models
            .iter()
            .all(|model| model.id.provider() == bardo_domain::Provider::OpenAi)
    );
}

fn figure(references: Vec<ReferenceImage>) -> FigureRequest {
    FigureRequest {
        model: "gpt-image-2.6-sunburst/medium".into(),
        prompt: "The attached picture shows the character.".into(),
        references,
    }
}

/// The whole request: see-through, a pose's size, the prompt untouched.
#[test]
fn a_first_pose_is_asked_with_exactly_this_request() {
    let adapter = images(&["figure"]);
    let drawn = adapter.draw_figure(&key(), &figure(Vec::new())).unwrap();
    assert_eq!(drawn.usage.image_tokens, 1_070);
    let sent = &adapter.transport().sent()[0];
    assert_eq!(sent.url, GENERATIONS_URL);
    assert_eq!(
        sent.body,
        serde_json::json!({
            "model": "gpt-image-2.6-sunburst",
            "prompt": "The attached picture shows the character.",
            "size": "864x1152",
            "quality": "medium",
            "background": "transparent",
            "n": 1,
            "output_format": "png",
        })
    );
}

#[test]
fn a_pose_drawn_from_another_is_an_edit_openai_does_not_keep() {
    let adapter = images(&["figure-edited"]);
    let from = vec![reference(PICTURE, ImageFormat::Png)];
    adapter.draw_figure(&key(), &figure(from)).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(sent.url, EDITS_URL);
    assert_eq!(sent.body["background"], "transparent");
    assert_eq!(sent.body["store"], false);
    assert_eq!(sent.body["images"].as_array().unwrap().len(), 1);
    // A pose's prompt already says what the attached picture is.
    assert_eq!(
        sent.body["prompt"],
        "The attached picture shows the character."
    );
}

/// Nobody has compared them yet, and fine quality is not offered (#828).
#[test]
fn poses_are_offered_at_standard_quality_and_marked_as_not_compared() {
    let adapter = images(&[]);
    let offered: Vec<_> = adapter
        .models()
        .into_iter()
        .filter_map(|model| Some((model.id.model().to_owned(), model.figures?)))
        .collect();
    assert_eq!(
        offered,
        [
            (
                "gpt-image-2.6-sunburst/medium".to_owned(),
                Figures::NotCompared
            ),
            (
                "gpt-image-2.6-flare/medium".to_owned(),
                Figures::NotCompared
            ),
        ]
    );
    let mut fine = figure(Vec::new());
    fine.model = "gpt-image-2.6-flare/high".to_owned();
    let failure = adapter.draw_figure(&key(), &fine).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_figure_moderation_refuses_is_not_sent_again() {
    let adapter = images(&["moderation-blocked"]);
    let failure = adapter
        .draw_figure(&key(), &figure(Vec::new()))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert_eq!(adapter.transport().sent().len(), 1);
}
