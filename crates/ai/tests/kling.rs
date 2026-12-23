//! Kling clips against recorded responses (see `fixtures/kling/README.md`).
//! No test calls Kling.

mod common;

use bardo_ai::KlingClips;
use bardo_ai::http::Method;
use bardo_ai::kling::{API_URL, DEFAULT_MODEL, external_task_id, with_reference_ids};
use bardo_domain::{
    ApiKey, AspectRatio, ClipDurations, ClipGenerator, ClipHandle, ClipImage, ClipReference,
    ClipReferenceJob, ClipReferenceLimits, ClipRequest, ClipStatus, ImageFormat, LastFrame,
    Provider, ProviderFailureKind, StagedImage,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "kling-test-key-0001-abcdef";
const TASK: &str = "893605946402811985";
const VIDEO_URL: &str = "https://cdn.kling.example/output/893605946402811985.mp4";
const SUBMISSION: &str = "41-2-1";
const IMAGE: [u8; 7] = [0x89, b'P', b'N', b'G', 1, 2, 3];

fn key() -> ApiKey {
    ApiKey::parse(Provider::Kling, KEY).unwrap()
}

fn clips(answers: &[&str]) -> KlingClips<Scripted> {
    let answers = answers.iter().map(|name| fixture("kling", name)).collect();
    let (sleeper, _) = recording_sleeper();
    KlingClips::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

fn request(model: &str) -> ClipRequest {
    ClipRequest {
        references: Vec::new(),
        model: model.into(),
        prompt: "Slow push in on the launch pad, steam rising.".into(),
        image: StagedImage("inline".into()),
        first_frame: ClipImage {
            bytes: IMAGE.to_vec(),
            format: ImageFormat::Png,
        },
        seconds: 8,
        aspect: AspectRatio::Landscape,
        last: None,
        guide: None,
    }
}

fn handle() -> ClipHandle {
    ClipHandle(TASK.into())
}

#[test]
fn the_catalog_starts_with_the_default_and_says_which_lengths_each_takes() {
    let adapter = clips(&[]);
    assert_eq!(adapter.provider(), Provider::Kling);
    let models = adapter.models();
    assert_eq!(models[0].id.model(), DEFAULT_MODEL);
    assert_eq!(models[0].name, "Kling 3.0 720p");
    assert_eq!(
        models[0].durations,
        ClipDurations::Range { min: 3, max: 15 }
    );
    let kling_26 = models
        .iter()
        .find(|model| model.id.model() == "kling-2.6/1080p")
        .unwrap();
    assert_eq!(kling_26.durations, ClipDurations::Choices(vec![5, 10]));
    assert_eq!(models.len(), 11);
    assert!(
        models
            .iter()
            .all(|model| model.id.provider() == Provider::Kling)
    );
}

#[test]
fn nothing_is_staged_because_the_image_goes_with_the_submission() {
    let adapter = clips(&[]);
    let staged = adapter
        .stage_image(
            &key(),
            &ClipImage {
                bytes: IMAGE.to_vec(),
                format: ImageFormat::Png,
            },
        )
        .unwrap();
    assert_eq!(staged, StagedImage("inline".into()));
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_submission_sends_the_image_inline_with_a_custom_task_id() {
    let adapter = clips(&["submit-submitted"]);
    let submission = adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    assert_eq!(submission.handle, handle());
    assert_eq!(submission.quote, None, "the rate table prices it");

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    let submit = &sent[0];
    assert_eq!(submit.method, Method::Post);
    assert_eq!(submit.url, format!("{API_URL}/image-to-video/kling-3.0"));
    assert_eq!(
        submit.header("authorization"),
        Some(&*format!("Bearer {KEY}"))
    );
    let contents = submit.body["contents"].as_array().unwrap();
    assert_eq!(contents[0]["type"], "prompt");
    assert_eq!(
        contents[0]["text"],
        "Slow push in on the launch pad, steam rising."
    );
    assert_eq!(contents[1]["type"], "first_frame");
    assert_eq!(
        contents[1]["url"],
        base64::engine::general_purpose::STANDARD.encode(IMAGE),
        "raw base64, no data: prefix"
    );
    let settings = &submit.body["settings"];
    assert_eq!(settings["resolution"], "720p");
    assert_eq!(settings["duration"], 8);
    assert_eq!(settings["audio"], "off", "the narration is the soundtrack");
    assert_eq!(settings["multi_shot"], false, "a scene is one shot");
    let options = &submit.body["options"];
    assert_eq!(options["watermark_info"]["enabled"], false);
    let external = external_task_id(&request(DEFAULT_MODEL), SUBMISSION).unwrap();
    assert_eq!(options["external_task_id"], external.as_str());
}

#[test]
fn the_custom_task_id_follows_the_submission_and_the_request() {
    let id =
        |request: &ClipRequest, submission: &str| external_task_id(request, submission).unwrap();
    let base = request(DEFAULT_MODEL);
    let first = id(&base, SUBMISSION);
    assert!(first.starts_with("bardo-") && first.len() == 38, "{first}");
    assert_eq!(first, id(&base, SUBMISSION), "the same submission");
    assert_ne!(first, id(&base, "41-2-2"), "a new submission");
    let mut edited = base.clone();
    edited.prompt.push_str(" Dusk.");
    assert_ne!(first, id(&edited, SUBMISSION), "another request");
    assert_ne!(first, id(&request("kling-3.0/1080p"), SUBMISSION));
}

#[test]
fn each_model_gets_its_own_settings() {
    let adapter = clips(&["submit-submitted", "submit-submitted"]);
    adapter
        .submit(&key(), &request("kling-2.6/1080p"), SUBMISSION)
        .unwrap();
    adapter
        .submit(&key(), &request("kling-2.5-turbo/720p"), SUBMISSION)
        .unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].url, format!("{API_URL}/image-to-video/kling-2.6"));
    assert_eq!(sent[0].body["settings"]["audio"], "off");
    assert_eq!(sent[0].body["settings"]["resolution"], "1080p");
    assert!(sent[0].body["settings"].get("multi_shot").is_none());
    assert_eq!(
        sent[1].url,
        format!("{API_URL}/image-to-video/kling-2.5-turbo")
    );
    assert!(sent[1].body["settings"].get("audio").is_none());
    assert_eq!(sent[1].body["settings"]["resolution"], "720p");
}

#[test]
fn a_model_kling_does_not_offer_is_not_sent() {
    let adapter = clips(&[]);
    let failure = adapter
        .submit(&key(), &request("kling-9.0/720p"), SUBMISSION)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_long_prompt_is_cut_where_kling_advises() {
    let adapter = clips(&["submit-submitted"]);
    let mut long = request(DEFAULT_MODEL);
    long.prompt = "é".repeat(3_000);
    adapter.submit(&key(), &long, SUBMISSION).unwrap();
    let prompt = adapter.transport().sent()[0].body["contents"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(prompt.chars().count(), 2_500);
}

#[test]
fn a_resent_submission_finds_the_task_kling_already_has() {
    let adapter = clips(&["submit-duplicate", "lookup-found"]);
    let submission = adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    assert_eq!(submission.handle, handle());
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 2);
    let external = external_task_id(&request(DEFAULT_MODEL), SUBMISSION).unwrap();
    assert_eq!(sent[1].method, Method::Get);
    assert_eq!(
        sent[1].url,
        format!("{API_URL}/tasks?external_task_ids={external}")
    );
    assert_eq!(
        sent[1].header("authorization"),
        Some(&*format!("Bearer {KEY}"))
    );
}

#[test]
fn an_invalid_request_with_no_task_behind_it_says_why() {
    let failure = clips(&["submit-invalid", "lookup-empty"])
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("settings.duration"),
        "{}",
        failure.detail
    );
}

#[test]
fn refused_submissions_say_why() {
    let retried = |name| vec![name; 4];
    let cases = [
        (
            vec!["submit-rejected"],
            ProviderFailureKind::Rejected,
            "create API key",
        ),
        (
            retried("submit-no-units"),
            ProviderFailureKind::LimitReached,
            "resource pack",
        ),
        (
            retried("submit-concurrency"),
            ProviderFailureKind::ProviderDown,
            "parallel task",
        ),
        (
            vec!["submit-declined"],
            ProviderFailureKind::Declined,
            "risk control",
        ),
        (
            vec!["submit-model-not-allowed"],
            ProviderFailureKind::NotAllowed,
            "no permission",
        ),
        (
            retried("submit-overloaded"),
            ProviderFailureKind::ProviderDown,
            "unavailable",
        ),
    ];
    for (answers, kind, detail) in cases {
        let adapter = clips(&answers);
        let failure = adapter
            .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
            .unwrap_err();
        assert_eq!(failure.kind, kind, "{answers:?}");
        assert!(
            failure.detail.contains(detail),
            "{answers:?}: {}",
            failure.detail
        );
        assert_eq!(
            adapter.transport().sent().len(),
            answers.len(),
            "no lookup for a refusal that is not about the request"
        );
    }
}

#[test]
fn a_busy_kling_is_retried_with_the_same_task_id_before_failing() {
    let adapter = clips(&[
        "submit-overloaded",
        "submit-concurrency",
        "submit-submitted",
    ]);
    adapter
        .submit(&key(), &request(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 3);
    assert!(sent.iter().all(|request| request.body == sent[0].body));
}

#[test]
fn status_follows_the_task_to_its_clip() {
    let adapter = clips(&["status-submitted", "status-processing", "status-succeeded"]);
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
        },
        "the clip without a watermark"
    );
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].method, Method::Get);
    assert_eq!(sent[0].url, format!("{API_URL}/tasks?task_ids={TASK}"));
    assert_eq!(
        sent[0].header("authorization"),
        Some(&*format!("Bearer {KEY}"))
    );
}

#[test]
fn tasks_that_end_without_a_clip_are_failures_of_their_kind() {
    let cases = [
        (
            "status-failed",
            ProviderFailureKind::ProviderDown,
            "internal error",
        ),
        (
            "status-failed-moderation",
            ProviderFailureKind::Declined,
            "risk control",
        ),
        (
            "status-unknown-task",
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
        assert_eq!(lost, matches!(name, "status-unknown-task"), "{name}");
        assert_eq!(failure.kind, kind, "{name}");
        assert!(
            failure.detail.contains(detail),
            "{name}: {}",
            failure.detail
        );
    }
    let no_video = clips(&["status-succeeded-no-video"])
        .status(&key(), &handle())
        .unwrap_err();
    assert_eq!(no_video.kind, ProviderFailureKind::Unexpected);
}

#[test]
fn a_status_check_with_a_bad_key_fails_without_ending_the_task() {
    let failure = clips(&["submit-rejected"])
        .status(&key(), &handle())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Rejected);
}

#[test]
fn a_handle_kling_did_not_give_is_never_sent() {
    let adapter = clips(&[]);
    let failure = adapter
        .status(&key(), &ClipHandle("1&task_ids=2".into()))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(adapter.transport().sent().is_empty());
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
    let html = clips(&["status-succeeded"])
        .download(&key(), VIDEO_URL)
        .unwrap_err();
    assert!(html.detail.contains("not an MP4"));
    let plain = clips(&[])
        .download(&key(), "http://cdn.kling.example/x.mp4")
        .unwrap_err();
    assert_eq!(plain.kind, ProviderFailureKind::Unexpected);
}

#[test]
fn offline_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let adapter = KlingClips::with_transport(Scripted::offline()).with_sleeper(sleeper);
    let failure = adapter.status(&key(), &handle()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

const LAST: [u8; 7] = [0x89, b'P', b'N', b'G', 7, 8, 9];

/// `request` ending on another image.
fn bridge(model: &str) -> ClipRequest {
    ClipRequest {
        references: Vec::new(),
        last: Some(LastFrame {
            image: StagedImage("inline".into()),
            frame: ClipImage {
                bytes: LAST.to_vec(),
                format: ImageFormat::Png,
            },
        }),
        ..request(model)
    }
}

#[test]
fn every_model_but_flash_and_the_older_ones_at_720p_ends_on_a_given_frame() {
    let ends: Vec<(String, bool)> = clips(&[])
        .models()
        .into_iter()
        .map(|model| (model.id.model().to_owned(), model.ends_on_frame))
        .collect();
    assert_eq!(
        ends,
        [
            ("kling-3.0/720p".to_owned(), true),
            ("kling-3.0/1080p".to_owned(), true),
            ("kling-2.6/720p".to_owned(), false),
            ("kling-2.6/1080p".to_owned(), true),
            ("kling-2.5-turbo/720p".to_owned(), false),
            ("kling-2.5-turbo/1080p".to_owned(), true),
            ("kling-3.0-omni/720p".to_owned(), true),
            ("kling-3.0-omni/1080p".to_owned(), true),
            ("kling-4.0/720p".to_owned(), true),
            ("kling-4.0/1080p".to_owned(), true),
            ("kling-4.0-flash/720p".to_owned(), false),
        ],
        "Kling takes a last frame on 2.6 and 2.5 Turbo at 1080p only"
    );
}

#[test]
fn a_last_frame_goes_inline_after_the_first() {
    let adapter = clips(&["submit-submitted"]);
    adapter
        .submit(&key(), &bridge(DEFAULT_MODEL), SUBMISSION)
        .unwrap();
    let sent = adapter.transport().sent();
    let contents = sent[0].body["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 3);
    assert_eq!(contents[1]["type"], "first_frame");
    assert_eq!(contents[2]["type"], "last_frame");
    assert_eq!(
        contents[2]["url"],
        base64::engine::general_purpose::STANDARD.encode(LAST)
    );
    let external = external_task_id(&bridge(DEFAULT_MODEL), SUBMISSION).unwrap();
    assert_eq!(
        sent[0].body["options"]["external_task_id"],
        external.as_str()
    );
    assert_ne!(
        external,
        external_task_id(&request(DEFAULT_MODEL), SUBMISSION).unwrap(),
        "the last frame is part of the request, so of its custom id"
    );
}

#[test]
fn a_clip_without_a_last_frame_keeps_its_custom_task_id() {
    // Pinned: a scene's clip sent again after an update must find the
    // task it started before.
    assert_eq!(
        external_task_id(&request(DEFAULT_MODEL), SUBMISSION).unwrap(),
        "bardo-26555605ed45d20526c9a8308d56efc9"
    );
}

#[test]
fn a_last_frame_to_a_model_that_takes_none_is_not_sent() {
    let adapter = clips(&[]);
    for model in [
        "kling-2.6/720p",
        "kling-2.5-turbo/720p",
        "kling-4.0-flash/720p",
    ] {
        let failure = adapter
            .submit(&key(), &bridge(model), SUBMISSION)
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        assert!(failure.detail.contains("cannot end a clip"), "{failure:?}");
    }
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn kling_2_6_at_1080p_ends_on_a_frame_with_its_sound_off() {
    let adapter = clips(&["submit-submitted", "submit-submitted"]);
    for model in ["kling-2.6/1080p", "kling-2.5-turbo/1080p"] {
        adapter.submit(&key(), &bridge(model), SUBMISSION).unwrap();
    }
    let sent = adapter.transport().sent();
    for submit in &sent {
        assert_eq!(submit.body["contents"][2]["type"], "last_frame");
        assert_eq!(submit.body["settings"]["resolution"], "1080p");
    }
    assert_eq!(
        sent[0].body["settings"]["audio"], "off",
        "Kling 2.6 makes no sound with a last frame"
    );
}

const OMNI: &str = "kling-3.0-omni/720p";

/// `n` people of the cast, each an inline picture of its own.
fn people(n: u8) -> Vec<ClipReference> {
    (1..=n)
        .map(|i| ClipReference {
            job: ClipReferenceJob::Person,
            name: format!("person {i}"),
            image: StagedImage("inline".into()),
            picture: Some(ClipImage {
                bytes: vec![0xFF, 0xD8, i],
                format: ImageFormat::Jpeg,
            }),
        })
        .collect()
}

/// `request` of `model` with the clip prompt naming `references`, as the
/// clip job writes it.
fn with_references(model: &str, references: Vec<ClipReference>) -> ClipRequest {
    let named: Vec<(ClipReferenceJob, &str)> = references
        .iter()
        .map(|reference| (reference.job, reference.name.as_str()))
        .collect();
    let prompt = bardo_domain::clip_prompt_with_references(
        "Slow push in on the launch pad, steam rising.",
        &named,
        false,
    );
    ClipRequest {
        prompt,
        references,
        ..request(model)
    }
}

#[test]
fn kling_3_omni_and_kling_4_take_reference_pictures_beside_their_frames() {
    let references: Vec<(String, Option<ClipReferenceLimits>)> = clips(&[])
        .models()
        .into_iter()
        .map(|model| (model.id.model().to_owned(), model.references))
        .collect();
    for (model, limits) in &references {
        let images = match model.split_once('/').unwrap().0 {
            "kling-3.0-omni" => Some(7),
            "kling-4.0" | "kling-4.0-flash" => Some(10),
            _ => None,
        };
        let expected = images.map(|images| ClipReferenceLimits {
            images,
            with_frames: true,
        });
        assert_eq!(*limits, expected, "{model}");
    }
    let omni = clips(&[])
        .models()
        .into_iter()
        .find(|model| model.id.model() == OMNI)
        .unwrap();
    assert_eq!(omni.name, "Kling 3.0 Omni 720p");
    assert_eq!(omni.durations, ClipDurations::Range { min: 3, max: 15 });
}

#[test]
fn omni_sends_the_references_inline_after_the_frames_each_with_its_id() {
    let adapter = clips(&["submit-submitted"]);
    let request = ClipRequest {
        last: bridge(OMNI).last,
        ..with_references(OMNI, people(2))
    };
    adapter.submit(&key(), &request, SUBMISSION).unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].url, format!("{API_URL}/omni-video/kling-3.0-omni"));
    let contents = sent[0].body["contents"].as_array().unwrap();
    let types: Vec<&str> = contents
        .iter()
        .map(|content| content["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "prompt",
            "first_frame",
            "last_frame",
            "refer_image",
            "refer_image"
        ]
    );
    let inline = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    assert_eq!(contents[3]["url"], inline(&[0xFF, 0xD8, 1]));
    assert_eq!(contents[3]["id"], "image_1");
    assert_eq!(contents[4]["url"], inline(&[0xFF, 0xD8, 2]));
    assert_eq!(contents[4]["id"], "image_2");
    let prompt = contents[0]["text"].as_str().unwrap();
    assert!(
        prompt.contains("\nReference 1 (@image_1), person 1: who"),
        "{prompt}"
    );
    assert!(
        prompt.contains("\nReference 2 (@image_2), person 2: who"),
        "{prompt}"
    );
    let settings = &sent[0].body["settings"];
    assert_eq!(settings["resolution"], "720p");
    assert_eq!(settings["audio"], "off");
    assert_eq!(settings["multi_shot"], false);
}

#[test]
fn omni_without_references_is_a_first_frame_clip_on_its_route() {
    let adapter = clips(&["submit-submitted"]);
    adapter.submit(&key(), &request(OMNI), SUBMISSION).unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].url, format!("{API_URL}/omni-video/kling-3.0-omni"));
    assert_eq!(sent[0].body["contents"].as_array().unwrap().len(), 2);
}

#[test]
fn the_reference_pictures_are_part_of_the_custom_task_id() {
    let one = external_task_id(&with_references(OMNI, people(1)), SUBMISSION).unwrap();
    assert_eq!(
        one,
        external_task_id(&with_references(OMNI, people(1)), SUBMISSION).unwrap(),
        "the same request sent again finds its task"
    );
    let mut other = people(1);
    other[0].picture.as_mut().unwrap().bytes.push(9);
    assert_ne!(
        one,
        external_task_id(&with_references(OMNI, other), SUBMISSION).unwrap()
    );
}

#[test]
fn references_kling_cannot_take_are_never_sent() {
    let adapter = clips(&[]);
    let failure = adapter
        .submit(
            &key(),
            &with_references(DEFAULT_MODEL, people(1)),
            SUBMISSION,
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(
        failure.detail.contains("takes no reference pictures"),
        "{failure:?}"
    );
    // Seven pictures at most, the frames among them.
    let too_many = ClipRequest {
        last: bridge(OMNI).last,
        ..with_references(OMNI, people(6))
    };
    let failure = adapter.submit(&key(), &too_many, SUBMISSION).unwrap_err();
    assert!(
        failure.detail.contains("takes fewer reference pictures"),
        "{failure:?}"
    );
    assert!(adapter.transport().sent().is_empty());
    let adapter = clips(&["submit-submitted"]);
    adapter
        .submit(&key(), &with_references(OMNI, people(6)), SUBMISSION)
        .unwrap();
}

#[test]
fn reference_ids_name_only_the_reference_lines() {
    let prompt =
        "Walk in.\n\nReferences (…):\nReference 1, Ana: who.\nReference 12, the cup: this.";
    assert_eq!(
        with_reference_ids(prompt, 1),
        "Walk in.\n\nReferences (…):\nReference 1 (@image_1), Ana: who.\nReference 12, the cup: this."
    );
    assert_eq!(
        with_reference_ids("Reference 1, at the start", 1),
        "Reference 1, at the start"
    );
}

#[test]
fn a_reference_that_can_no_longer_be_read_is_never_replaced() {
    let adapter = clips(&[]);
    let mut references = people(2);
    references[1].picture = None;
    let failure = adapter
        .submit(&key(), &with_references(OMNI, references), SUBMISSION)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(failure.detail.contains("could not be read"), "{failure:?}");
    assert!(adapter.transport().sent().is_empty());
}

const ONE_SHOT: &str = "\n\nOne continuous shot, no cuts.";

fn types(body: &serde_json::Value) -> Vec<&str> {
    body["contents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|content| content["type"].as_str().unwrap())
        .collect()
}

#[test]
fn kling_4_makes_a_clip_from_its_frames_on_image_to_video() {
    let models = clips(&[]).models();
    let lengths = |id: &str| {
        models
            .iter()
            .find(|model| model.id.model() == id)
            .unwrap()
            .durations
            .clone()
    };
    assert_eq!(
        lengths("kling-4.0/1080p"),
        ClipDurations::Range { min: 3, max: 30 }
    );
    assert_eq!(
        lengths("kling-4.0-flash/720p"),
        ClipDurations::Range { min: 3, max: 20 }
    );
    let adapter = clips(&["submit-submitted", "submit-submitted"]);
    adapter
        .submit(&key(), &bridge("kling-4.0/1080p"), SUBMISSION)
        .unwrap();
    adapter
        .submit(&key(), &request("kling-4.0-flash/720p"), SUBMISSION)
        .unwrap();
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].url, format!("{API_URL}/image-to-video/kling-4.0"));
    assert_eq!(
        sent[1].url,
        format!("{API_URL}/image-to-video/kling-4.0-flash")
    );
    assert_eq!(
        types(&sent[0].body),
        ["prompt", "first_frame", "last_frame"]
    );
    assert_eq!(types(&sent[1].body), ["prompt", "first_frame"]);
    // Neither model has a setting for its sound or its shots.
    assert_eq!(
        sent[0].body["settings"],
        serde_json::json!({ "resolution": "1080p", "duration": 8 })
    );
    assert_eq!(
        sent[1].body["settings"],
        serde_json::json!({ "resolution": "720p", "duration": 8 })
    );
    assert_eq!(
        sent[0].body["contents"][0]["text"],
        format!("Slow push in on the launch pad, steam rising.{ONE_SHOT}"),
        "the prompt asks for one shot instead"
    );
}

#[test]
fn kling_4_takes_references_on_omni_video_with_the_last_frame_last() {
    for (model, last) in [("kling-4.0", true), ("kling-4.0-flash", false)] {
        let adapter = clips(&["submit-submitted"]);
        let id = format!("{model}/720p");
        let request = ClipRequest {
            last: last.then(|| bridge(&id).last.unwrap()),
            ..with_references(&id, people(2))
        };
        adapter.submit(&key(), &request, SUBMISSION).unwrap();
        let sent = adapter.transport().sent();
        assert_eq!(sent[0].url, format!("{API_URL}/omni-video/{model}"));
        let mut expected = vec!["prompt", "first_frame", "refer_image", "refer_image"];
        expected.extend(last.then_some("last_frame"));
        assert_eq!(types(&sent[0].body), expected);
        assert_eq!(sent[0].body["contents"][3]["id"], "image_2");
        assert_eq!(
            sent[0].body["settings"],
            serde_json::json!({
                "resolution": "720p",
                "duration": 8,
                "aspect_ratio": request.aspect.code(),
            })
        );
        let prompt = sent[0].body["contents"][0]["text"].as_str().unwrap();
        assert!(prompt.contains("\nReference 2 (@image_2), person 2: who"));
        assert!(prompt.ends_with(ONE_SHOT), "{prompt}");
    }
}

#[test]
fn kling_4_takes_ten_pictures_with_the_frames_among_them() {
    let adapter = clips(&["submit-submitted"]);
    let full = with_references("kling-4.0/720p", people(9));
    adapter.submit(&key(), &full, SUBMISSION).unwrap();
    let one_more = ClipRequest {
        last: bridge("kling-4.0/720p").last,
        ..full
    };
    let failure = adapter.submit(&key(), &one_more, SUBMISSION).unwrap_err();
    assert!(
        failure.detail.contains("takes fewer reference pictures"),
        "{failure:?}"
    );
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn a_long_kling_4_prompt_keeps_its_one_shot_line() {
    let adapter = clips(&["submit-submitted"]);
    let mut long = request("kling-4.0/720p");
    long.prompt = "é".repeat(3_000);
    adapter.submit(&key(), &long, SUBMISSION).unwrap();
    assert_eq!(
        adapter.transport().sent()[0].body["contents"][0]["text"],
        format!("{}{ONE_SHOT}", "é".repeat(2_500))
    );
}

#[test]
fn a_key_that_does_not_allow_this_address_is_not_allowed() {
    for code in [1304, 1305] {
        let failure = bardo_ai::kling::kling_failure(&bardo_ai::http::HttpResponse::new(
            403,
            format!("{{\"code\":{code},\"message\":\"IP not in the whitelist\"}}"),
        ));
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed, "{code}");
    }
}
