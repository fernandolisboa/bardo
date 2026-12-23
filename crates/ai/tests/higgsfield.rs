//! Higgsfield clips against recorded responses (see
//! `fixtures/higgsfield/README.md`). No test calls Higgsfield.

mod common;

use bardo_ai::HiggsfieldClips;
use bardo_ai::higgsfield::{API_URL, DEFAULT_MODEL};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, AspectRatio, ClipDurations, ClipGenerator, ClipHandle, ClipImage, ClipReference,
    ClipReferenceJob, ClipReferenceLimits, ClipRequest, ClipStatus, ImageFormat, LastFrame, Money,
    Provider, ProviderFailureKind, RequestCancel, StagedImage,
};
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "3f9e2c1a-7b4d-4e8f-9a21-5c6d7e8f9a0b:hf_secret_test_0001";
const REQUEST_ID: &str = "d7e6c0f3-6699-4f6c-bb45-2ad7fd9158ff";
const PUBLIC_URL: &str = "https://cdn.higgsfield.example/input/3f1c9a52.png";
const VIDEO_URL: &str = "https://cdn.higgsfield.example/output/d7e6c0f3.mp4";
const SUBMISSION: &str = "4b0f6f0e-2d55-4b8e-8b0a-1f2e3d4c5b6a-1";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Higgsfield, KEY).unwrap()
}

fn clips(answers: &[&str]) -> HiggsfieldClips<Scripted> {
    let answers = answers
        .iter()
        .map(|name| fixture("higgsfield", name))
        .collect();
    let (sleeper, _) = recording_sleeper();
    HiggsfieldClips::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

fn request(model: &str) -> ClipRequest {
    ClipRequest {
        references: Vec::new(),
        model: model.into(),
        prompt: "Slow push in on the launch pad, steam rising.".into(),
        image: StagedImage(PUBLIC_URL.into()),
        first_frame: ClipImage {
            bytes: vec![0x89, b'P', b'N', b'G'],
            format: ImageFormat::Png,
        },
        seconds: 8,
        aspect: AspectRatio::Landscape,
        last: None,
        guide: None,
    }
}

fn handle() -> ClipHandle {
    ClipHandle(REQUEST_ID.into())
}

#[test]
fn the_catalog_starts_with_the_default_and_says_which_lengths_each_takes() {
    let adapter = clips(&[]);
    assert_eq!(adapter.provider(), Provider::Higgsfield);
    let models = adapter.models();
    assert_eq!(models[0].id.model(), DEFAULT_MODEL);
    assert_eq!(models[0].name, "Kling 3.0 Standard");
    assert_eq!(
        models[0].durations,
        ClipDurations::Range { min: 3, max: 15 }
    );
    let kling_26 = models
        .iter()
        .find(|model| model.id.model() == "kling-video/v2.6/pro/image-to-video")
        .unwrap();
    assert_eq!(kling_26.durations, ClipDurations::Choices(vec![5, 10]));
    assert!(
        models
            .iter()
            .all(|model| model.id.provider() == Provider::Higgsfield)
    );
}

#[test]
fn the_image_goes_to_the_presigned_url_without_the_key() {
    let adapter = clips(&["upload-url", "upload-stored"]);
    let image = ClipImage {
        bytes: vec![0x89, b'P', b'N', b'G', 1, 2, 3],
        format: ImageFormat::Png,
    };
    let staged = adapter.stage_image(&key(), &image).unwrap();
    assert_eq!(staged, StagedImage(PUBLIC_URL.into()));

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url, format!("{API_URL}/files/generate-upload-url"));
    assert_eq!(
        sent[0].header("authorization"),
        Some(&*format!("Key {KEY}"))
    );
    assert_eq!(sent[0].body["content_type"], "image/png");

    assert_eq!(sent[1].method, Method::Put);
    assert!(
        sent[1]
            .url
            .starts_with("https://storage.higgsfield.example/presigned/")
    );
    assert_eq!(sent[1].header("authorization"), None, "never to storage");
    assert_eq!(sent[1].header("content-type"), Some("image/png"));
    assert_eq!(sent[1].header("x-amz-tagging"), Some("retention=temporary"));
    assert_eq!(sent[1].body, "7 bytes", "the image itself");
}

#[test]
fn a_refused_upload_is_reported() {
    let failure = clips(&["upload-url", "upload-expired"])
        .stage_image(
            &key(),
            &ClipImage {
                bytes: vec![1],
                format: ImageFormat::Jpeg,
            },
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert!(failure.detail.contains("403"));
}

#[test]
fn a_submission_is_quoted_then_sent_once_with_its_idempotency_key() {
    let adapter = clips(&["estimate", "submit-queued"]);
    let submission = adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    assert_eq!(submission.handle, handle());
    assert_eq!(submission.quote, Some(Money::from_micros(896_000)));

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].url, format!("{API_URL}/estimate/{DEFAULT_MODEL}"));
    assert_eq!(sent[0].header("idempotency-key"), None);
    let submit = &sent[1];
    assert_eq!(submit.method, Method::Post);
    assert_eq!(submit.url, format!("{API_URL}/{DEFAULT_MODEL}"));
    assert_eq!(submit.header("idempotency-key"), Some(SUBMISSION));
    assert_eq!(submit.header("authorization"), Some(&*format!("Key {KEY}")));
    assert_eq!(submit.body["image_url"], PUBLIC_URL);
    assert_eq!(submit.body["duration"], 8);
    assert_eq!(
        submit.body["prompt"],
        "Slow push in on the launch pad, steam rising."
    );
    assert_eq!(
        submit.body["sound"], "off",
        "the narration is the soundtrack"
    );
    assert_eq!(
        sent[0].body, submit.body,
        "the estimate prices this very request"
    );
}

#[test]
fn each_model_gets_its_own_fixed_fields() {
    let adapter = clips(&["estimate", "submit-queued", "estimate", "submit-queued"]);
    adapter
        .submit(
            &key(),
            &request("bytedance/seedance-2.0/image-to-video"),
            SUBMISSION,
        )
        .unwrap();
    adapter
        .submit(
            &key(),
            &request("kling-video/v2.5-turbo/standard/image-to-video"),
            SUBMISSION,
        )
        .unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent[1].body["generate_audio"], false);
    assert_eq!(sent[1].body["resolution"], "1080p");
    assert!(sent[3].body.get("sound").is_none());
    assert!(sent[3].body.get("generate_audio").is_none());
}

#[test]
fn a_long_prompt_is_cut_where_the_models_stop_reading() {
    let adapter = clips(&["estimate", "submit-queued"]);
    let mut long = request(DEFAULT_MODEL);
    long.prompt = "é".repeat(3_000);
    adapter.submit(&key(), &long, SUBMISSION).unwrap();
    let prompt = adapter.transport().sent()[1].body["prompt"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(prompt.chars().count(), 2_500);
}

#[test]
fn a_failed_estimate_does_not_stop_the_submission() {
    let adapter = clips(&["submit-overloaded", "submit-queued"]);
    let submission = adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    assert_eq!(submission.quote, None, "the rate table prices it");
    assert_eq!(submission.handle, handle());
}

#[test]
fn refused_submissions_say_why() {
    let cases = [
        (
            "submit-rejected",
            ProviderFailureKind::Rejected,
            "Invalid credentials",
        ),
        (
            "submit-no-credits",
            ProviderFailureKind::LimitReached,
            "Insufficient credits",
        ),
        (
            "submit-concurrency",
            ProviderFailureKind::ProviderDown,
            "concurrent requests",
        ),
        (
            "submit-invalid",
            ProviderFailureKind::Unexpected,
            "body.duration: Input should be less than or equal to 15",
        ),
        (
            "submit-model-not-found",
            ProviderFailureKind::NotAllowed,
            "Model not found",
        ),
    ];
    for (name, kind, detail) in cases {
        let failure = clips(&["estimate", name])
            .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
            .unwrap_err();
        assert_eq!(failure.kind, kind, "{name}");
        assert!(
            failure.detail.contains(detail),
            "{name}: {}",
            failure.detail
        );
    }
}

#[test]
fn a_busy_model_is_retried_with_the_same_key_before_failing() {
    let adapter = clips(&[
        "estimate",
        "submit-overloaded",
        "submit-overloaded",
        "submit-queued",
    ]);
    adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 4);
    assert!(
        sent[1..]
            .iter()
            .all(|request| request.header("idempotency-key") == Some(SUBMISSION))
    );
}

#[test]
fn status_follows_the_request_to_its_clip() {
    let adapter = clips(&["status-queued", "status-in-progress", "status-completed"]);
    assert_eq!(
        adapter.status(&key(), &handle()).unwrap(),
        ClipStatus::Queued
    );
    assert_eq!(
        adapter.status(&key(), &handle()).unwrap(),
        ClipStatus::Running
    );
    assert_eq!(
        adapter.status(&key(), &handle()).unwrap(),
        ClipStatus::Done {
            video: VIDEO_URL.into()
        }
    );
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].method, Method::Get);
    assert_eq!(
        sent[0].url,
        format!("{API_URL}/requests/{REQUEST_ID}/status")
    );
    assert_eq!(
        sent[0].header("authorization"),
        Some(&*format!("Key {KEY}"))
    );
}

#[test]
fn requests_that_end_without_a_clip_are_failures_of_their_kind() {
    let cases = [
        (
            "status-failed",
            ProviderFailureKind::ProviderDown,
            "Generation failed",
        ),
        ("status-nsfw", ProviderFailureKind::Declined, "moderation"),
        (
            "status-canceled",
            ProviderFailureKind::Unexpected,
            "cancelled",
        ),
        (
            "status-not-found",
            ProviderFailureKind::Unexpected,
            "does not know",
        ),
    ];
    for (name, kind, detail) in cases {
        let status = clips(&[name]).status(&key(), &handle()).unwrap();
        let (failure, lost) = match status {
            ClipStatus::Failed(failure) => (failure, false),
            ClipStatus::Lost(failure) => (failure, true),
            other => panic!("{name}: {other:?}"),
        };
        // Only work the provider cannot account for may have been charged.
        assert_eq!(lost, matches!(name, "status-not-found"), "{name}");
        assert_eq!(failure.kind, kind, "{name}");
        assert!(
            failure.detail.contains(detail),
            "{name}: {}",
            failure.detail
        );
    }
    let no_video = clips(&["status-completed-no-video"])
        .status(&key(), &handle())
        .unwrap_err();
    assert_eq!(no_video.kind, ProviderFailureKind::Unexpected);
}

#[test]
fn a_status_check_with_a_bad_key_fails_without_ending_the_request() {
    let failure = clips(&["submit-rejected"])
        .status(&key(), &handle())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Rejected);
}

#[test]
fn the_clip_downloads_without_the_key() {
    let adapter = clips(&["download-clip"]);
    let clip = adapter.download(&key(), VIDEO_URL).unwrap();
    assert_eq!(&clip.bytes[4..8], b"ftyp");
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].url, VIDEO_URL);
    assert_eq!(sent[0].header("authorization"), None);
}

#[test]
fn a_download_that_is_gone_or_not_a_clip_fails() {
    let gone = clips(&["download-expired"])
        .download(&key(), VIDEO_URL)
        .unwrap_err();
    assert_eq!(gone.kind, ProviderFailureKind::Unexpected);
    assert!(gone.detail.contains("no longer available"));
    let html = clips(&["status-completed"])
        .download(&key(), VIDEO_URL)
        .unwrap_err();
    assert!(html.detail.contains("not an MP4"));
}

#[test]
fn offline_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let adapter = HiggsfieldClips::with_transport(Scripted::offline()).with_sleeper(sleeper);
    let failure = adapter.status(&key(), &handle()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn a_model_that_takes_a_frame_shape_gets_the_first_frames() {
    let model = "kling-video/v2.6/pro/image-to-video";
    let vertical = ClipRequest {
        references: Vec::new(),
        aspect: AspectRatio::Vertical,
        ..request(model)
    };
    assert_eq!(
        bardo_ai::higgsfield::clip_body(&vertical).unwrap()["aspect_ratio"],
        "9:16"
    );
    assert_eq!(
        bardo_ai::higgsfield::clip_body(&request(model)).unwrap()["aspect_ratio"],
        "16:9"
    );
    let other = bardo_ai::higgsfield::clip_body(&ClipRequest {
        references: Vec::new(),
        aspect: AspectRatio::Vertical,
        ..request(bardo_ai::higgsfield::DEFAULT_MODEL)
    })
    .unwrap();
    assert!(
        other.get("aspect_ratio").is_none(),
        "models without one get none"
    );
}

const LAST_URL: &str = "https://cdn.higgsfield.example/input/9a8b7c6d.png";

/// `request` ending on another staged image.
fn bridge(model: &str) -> ClipRequest {
    ClipRequest {
        references: Vec::new(),
        last: Some(LastFrame {
            image: StagedImage(LAST_URL.into()),
            frame: ClipImage {
                bytes: vec![0x89, b'P', b'N', b'G', 9],
                format: ImageFormat::Png,
            },
        }),
        ..request(model)
    }
}

#[test]
fn the_models_that_document_a_last_frame_end_on_one() {
    let ends: Vec<String> = clips(&[])
        .models()
        .into_iter()
        .filter(|model| model.ends_on_frame)
        .map(|model| model.id.model().to_owned())
        .collect();
    assert_eq!(
        ends,
        [
            DEFAULT_MODEL,
            "bytedance/seedance-2.0/image-to-video",
            "minimax/h3/image-to-video",
            O3,
            "kling-video/v4.0/720p",
            "kling-video/v4.0/1080p",
        ]
    );
}

#[test]
fn the_last_frame_goes_in_the_field_each_model_names_and_is_quoted_too() {
    let adapter = clips(&[
        "estimate",
        "submit-queued",
        "estimate",
        "submit-queued",
        "estimate",
        "submit-queued",
    ]);
    for model in [
        DEFAULT_MODEL,
        "bytedance/seedance-2.0/image-to-video",
        "minimax/h3/image-to-video",
    ] {
        adapter.submit(&key(), &bridge(model), SUBMISSION).unwrap();
    }
    let sent = adapter.transport().sent();
    assert_eq!(sent[1].body["last_image_url"], LAST_URL);
    assert!(sent[1].body.get("end_image_url").is_none());
    assert_eq!(sent[3].body["end_image_url"], LAST_URL);
    assert_eq!(sent[5].body["end_image_url"], LAST_URL);
    for pair in sent.chunks(2) {
        assert_eq!(pair[0].body, pair[1].body, "the estimate prices the bridge");
        assert_eq!(pair[1].body["image_url"], PUBLIC_URL);
    }
}

#[test]
fn a_clip_without_a_last_frame_sends_no_last_frame_field() {
    let body = bardo_ai::higgsfield::clip_body(&request(DEFAULT_MODEL)).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "prompt": "Slow push in on the launch pad, steam rising.",
            "image_url": PUBLIC_URL,
            "duration": 8,
            "sound": "off",
        }),
        "a scene's clip is sent as before"
    );
    let refused = bardo_ai::higgsfield::clip_body(&bridge("wan/v2.6/image-to-video"));
    assert_eq!(refused.unwrap_err().kind, ProviderFailureKind::NotAllowed);
}

#[test]
fn a_last_frame_to_a_model_that_takes_none_is_not_sent() {
    let adapter = clips(&[]);
    for model in [
        "kling-video/v2.6/pro/image-to-video",
        "kling-video/v2.5-turbo/standard/image-to-video",
        "wan/v2.6/image-to-video",
        "minimax/hailuo-2.3/standard/image-to-video",
        "kling-video/v4.0-flash/720p",
    ] {
        let failure = adapter
            .submit(&key(), &bridge(model), SUBMISSION)
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{model}");
    }
    assert!(
        adapter.transport().sent().is_empty(),
        "not even an estimate"
    );
}

const O3: &str = "kling-video/o3/image-reference";

/// `n` people of the cast, each staged at its own address.
fn people(n: u8) -> Vec<ClipReference> {
    (1..=n)
        .map(|i| ClipReference {
            job: ClipReferenceJob::Person,
            name: format!("person {i}"),
            image: StagedImage(format!("https://cdn.higgsfield.example/input/ref-{i}.jpg")),
            picture: Some(ClipImage {
                bytes: vec![0xFF, 0xD8, i],
                format: ImageFormat::Jpeg,
            }),
        })
        .collect()
}

#[test]
fn kling_o3_and_kling_4_take_reference_pictures_beside_their_frames() {
    for model in clips(&[]).models() {
        let images = match model.id.model() {
            O3 => Some(7),
            id if id.starts_with("kling-video/v4.0") => Some(10),
            _ => None,
        };
        let expected = images.map(|images| ClipReferenceLimits {
            images,
            with_frames: true,
        });
        assert_eq!(model.references, expected, "{}", model.id.model());
    }
    let o3 = clips(&[])
        .models()
        .into_iter()
        .find(|model| model.id.model() == O3)
        .unwrap();
    assert_eq!(o3.name, "Kling O3 Reference");
    assert_eq!(o3.durations, ClipDurations::Range { min: 3, max: 15 });
}

#[test]
fn o3_gets_its_frames_and_references_in_its_own_fields_and_is_quoted_with_them() {
    let adapter = clips(&["estimate", "submit-queued"]);
    let request = ClipRequest {
        references: people(2),
        ..bridge(O3)
    };
    adapter.submit(&key(), &request, SUBMISSION).unwrap();
    let sent = adapter.transport().sent();
    let body = &sent[1].body;
    assert_eq!(sent[1].url, format!("{API_URL}/{O3}"));
    assert_eq!(body["first_frame_url"], PUBLIC_URL);
    assert!(body.get("image_url").is_none());
    assert_eq!(body["last_frame_url"], LAST_URL);
    assert_eq!(
        body["image_urls"],
        serde_json::json!([
            "https://cdn.higgsfield.example/input/ref-1.jpg",
            "https://cdn.higgsfield.example/input/ref-2.jpg",
        ])
    );
    assert_eq!(body["mode"], "std");
    assert_eq!(body["sound"], "off", "the narration is the soundtrack");
    assert_eq!(body["multi_shots"], false, "a scene is one shot");
    assert_eq!(
        sent[0].body, *body,
        "the estimate prices the references too"
    );
}

#[test]
fn o3_without_references_sends_no_reference_field() {
    let adapter = clips(&["estimate", "submit-queued"]);
    adapter.submit(&key(), &request(O3), SUBMISSION).unwrap();
    assert!(
        adapter.transport().sent()[1]
            .body
            .get("image_urls")
            .is_none()
    );
}

#[test]
fn references_a_model_cannot_take_are_never_priced_or_sent() {
    let adapter = clips(&[]);
    let to_kling_3 = ClipRequest {
        references: people(1),
        ..request(DEFAULT_MODEL)
    };
    let failure = adapter.submit(&key(), &to_kling_3, SUBMISSION).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(
        failure.detail.contains("takes no reference pictures"),
        "{failure:?}"
    );
    let too_many = ClipRequest {
        references: people(6),
        ..bridge(O3)
    };
    let failure = adapter.submit(&key(), &too_many, SUBMISSION).unwrap_err();
    assert!(
        failure.detail.contains("takes fewer reference pictures"),
        "{failure:?}"
    );
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_queued_request_is_cancelled_with_an_empty_post() {
    let adapter = clips(&["cancel-accepted"]);
    assert!(adapter.cancels_requests());
    assert_eq!(
        adapter.cancel(&key(), &handle()).unwrap(),
        RequestCancel::Cancelled
    );
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(
        sent[0].url,
        format!("{API_URL}/requests/{REQUEST_ID}/cancel")
    );
    assert!(sent[0].raw_body.is_empty());
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Key {KEY}").as_str())
    );
}

#[test]
fn a_request_being_made_is_kept_and_one_cancelled_before_is_told_apart() {
    let cancel = |names: &[&str]| clips(names).cancel(&key(), &handle());
    for status in ["status-in-progress", "status-completed", "status-failed"] {
        assert_eq!(
            cancel(&["cancel-started", status]).unwrap(),
            RequestCancel::Kept,
            "{status}"
        );
    }
    // The first answer was lost, and the second try finds it cancelled.
    assert_eq!(
        cancel(&["cancel-started", "status-canceled"]).unwrap(),
        RequestCancel::Cancelled
    );
    assert_eq!(cancel(&["status-not-found"]).unwrap(), RequestCancel::Kept);
}

#[test]
fn an_outage_leaves_a_cancel_undecided() {
    let failure = clips(&["submit-overloaded"; 8])
        .cancel(&key(), &handle())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    let failure = clips(&["cancel-started", "submit-rejected"])
        .cancel(&key(), &handle())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Rejected);
}

#[test]
fn kling_4_goes_to_the_endpoint_that_takes_what_it_carries_priced_there_too() {
    for (id, endpoint, resolution, last) in [
        ("kling-video/v4.0/720p", "kling-video/v4.0", "720p", true),
        ("kling-video/v4.0/1080p", "kling-video/v4.0", "1080p", true),
        (
            "kling-video/v4.0-flash/720p",
            "kling-video/v4.0-flash",
            "720p",
            false,
        ),
    ] {
        let adapter = clips(&["estimate", "submit-queued", "estimate", "submit-queued"]);
        let from_frames = ClipRequest {
            last: last.then(|| bridge(id).last.unwrap()),
            ..request(id)
        };
        let with_people = ClipRequest {
            prompt: "Walk in.\nReference 1, Ana: who.".into(),
            references: people(1),
            ..from_frames.clone()
        };
        adapter.submit(&key(), &from_frames, SUBMISSION).unwrap();
        adapter.submit(&key(), &with_people, SUBMISSION).unwrap();
        let sent = adapter.transport().sent();
        let route = |n: usize| match n {
            0 | 1 => "image-to-video",
            _ => "reference-to-video",
        };
        for (n, call) in sent.iter().enumerate() {
            let place = match n % 2 {
                0 => "/estimate",
                _ => "",
            };
            assert_eq!(
                call.url,
                format!("{API_URL}{place}/{endpoint}/{}", route(n))
            );
        }
        let mut expected = serde_json::json!({
            "prompt": "Slow push in on the launch pad, steam rising.\n\nOne continuous shot, no cuts.",
            "image_url": PUBLIC_URL,
            "duration": 8,
            "resolution": resolution,
        });
        if last {
            expected["end_image_url"] = LAST_URL.into();
        }
        assert_eq!(sent[1].body, expected, "{id}: only the fields it documents");
        expected["prompt"] =
            "Walk in.\nReference 1 (@image_1), Ana: who.\n\nOne continuous shot, no cuts.".into();
        expected["image_urls"] =
            serde_json::json!(["https://cdn.higgsfield.example/input/ref-1.jpg"]);
        expected["aspect_ratio"] = with_people.aspect.code().into();
        assert_eq!(sent[3].body, expected, "{id}");
        assert_eq!(sent[2].body, sent[3].body, "{id}: priced as sent");
        // Ten pictures, the frames among them.
        let room = 10 - 1 - usize::from(last);
        let pictures = |n: usize| {
            bardo_ai::higgsfield::clip_body(&ClipRequest {
                references: people(u8::try_from(n).unwrap()),
                ..from_frames.clone()
            })
        };
        assert!(pictures(room).is_ok(), "{id}");
        assert!(pictures(room + 1).is_err(), "{id}");
    }
}
