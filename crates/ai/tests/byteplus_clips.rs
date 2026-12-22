//! Seedance scene clips on BytePlus ModelArk (#679) against recorded
//! responses (see `fixtures/byteplus-clips/README.md`). No test calls
//! BytePlus.

mod common;

use std::sync::Arc;

use bardo_ai::BytePlusClips;
use bardo_ai::byteplus::API_URL;
use bardo_ai::byteplus_clips::{DRAFT_ID, MAX_BODY_BYTES, seed_of, with_image_names};
use bardo_ai::http::{Method, TransportError};
use bardo_domain::{
    ApiKey, AspectRatio, BytePlusCredentials, ClipDurations, ClipFinalRequest, ClipGenerator,
    ClipHandle, ClipImage, ClipReference, ClipReferenceJob, ClipReferenceLimits, ClipRequest,
    ClipStatus, DraftFinal, ImageFormat, LastFrame, Provider, ProviderFailureKind, RequestCancel,
    StagedImage, StagedVideo,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};

const API_KEY: &str = "0b6c2f6e-5a1d-4f3e-9d2a-7c8b9e0f1a2b";
const TASK: &str = "cgt-20261218120000-c1p0a";
const FLASH_2_6: &str = "seedance-2-6-flash/720p";
const FLASH_2_6_FULL: &str = "seedance-2-6-flash/1080p";
const SEEDANCE_2_6: &str = "seedance-2-6/720p";
const SEEDANCE_2_6_FULL: &str = "seedance-2-6/1080p";
const FLASH: &str = "seedance-2-5-flash/720p";
const SEEDANCE_2_5: &str = "seedance-2-5/1080p";
const SEEDANCE_2_0: &str = "seedance-2-0/1080p";
const IMAGE: [u8; 7] = [0x89, b'P', b'N', b'G', 1, 2, 3];
/// What the test adapter names its staging, and the seed that gives.
const STAGED: &str = "inline-0f8e2c1a";
const SEED: u64 = 511_894_238;

fn key() -> ApiKey {
    BytePlusCredentials::compose(
        API_KEY,
        "AKLTtestexample",
        "testSKtestSK",
        "bardo-takes",
        "ap-southeast-1",
    )
    .unwrap()
}

fn adapter_with(transport: Scripted) -> BytePlusClips<Scripted> {
    let (sleeper, _) = recording_sleeper();
    BytePlusClips::with_transport(transport)
        .with_sleeper(sleeper)
        .with_names(Arc::new(|| "0f8e2c1a".to_owned()))
}

fn clips(answers: &[&str]) -> BytePlusClips<Scripted> {
    adapter_with(Scripted::new(
        answers
            .iter()
            .map(|name| fixture("byteplus-clips", name))
            .collect(),
    ))
}

fn picture(bytes: &[u8], format: ImageFormat) -> ClipImage {
    ClipImage {
        bytes: bytes.to_vec(),
        format,
    }
}

fn request(model: &str) -> ClipRequest {
    ClipRequest {
        references: Vec::new(),
        model: model.into(),
        prompt: "Slow push in on the launch pad, steam rising.".into(),
        image: StagedImage(STAGED.into()),
        first_frame: picture(&IMAGE, ImageFormat::Png),
        seconds: 8,
        aspect: AspectRatio::Vertical,
        last: None,
        guide: None,
    }
}

fn reference(name: &str, bytes: &[u8]) -> ClipReference {
    ClipReference {
        job: ClipReferenceJob::Person,
        name: name.into(),
        image: StagedImage("inline-ref".into()),
        picture: Some(picture(bytes, ImageFormat::Jpeg)),
    }
}

fn with_references(model: &str) -> ClipRequest {
    ClipRequest {
        prompt: "Ana pours coffee.\n\nReferences (each defines only what is named; the pictures are given in this order):\nReference 1, the scene's picture: the opening frame.\nReference 2, Ana: who this person is.".into(),
        references: vec![reference("Ana", b"ana-jpeg")],
        ..request(model)
    }
}

fn inline(bytes: &[u8], mime: &str) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[test]
fn the_catalog_offers_the_seedance_models_the_cheapest_first() {
    let adapter = clips(&[]);
    assert_eq!(adapter.provider(), Provider::BytePlus);
    let models = adapter.models();
    let ids: Vec<&str> = models.iter().map(|model| model.id.model()).collect();
    assert_eq!(
        ids,
        [
            FLASH_2_6,
            FLASH_2_6_FULL,
            SEEDANCE_2_6,
            SEEDANCE_2_6_FULL,
            FLASH,
            SEEDANCE_2_5,
            SEEDANCE_2_0
        ]
    );
    assert_eq!(models[0].name, "Seedance 2.6 Flash 720p");
    assert_eq!(models[3].name, "Seedance 2.6 1080p");
    assert_eq!(models[4].name, "Seedance 2.5 Flash 720p");
    assert!(
        models[..6]
            .iter()
            .all(|model| model.durations == ClipDurations::Range { min: 4, max: 30 })
    );
    assert_eq!(
        models[6].durations,
        ClipDurations::Range { min: 4, max: 15 }
    );
    let limits: Vec<ClipReferenceLimits> = models
        .iter()
        .map(|model| model.references.unwrap())
        .collect();
    assert_eq!(
        limits.iter().map(|l| l.images).collect::<Vec<_>>(),
        [10, 10, 30, 30, 10, 30, 9]
    );
    assert!(
        limits.iter().all(|l| !l.with_frames),
        "ModelArk takes frames or references, never both"
    );
    assert!(models.iter().all(|model| model.ends_on_frame));
    // Only Seedance 2.5 has a draft mode, finished by the model itself.
    let draft = models[5].draft.as_ref().unwrap();
    assert_eq!(draft.model.model(), DRAFT_ID);
    assert_eq!(draft.final_way, DraftFinal::Finishes);
    assert_eq!(draft.final_model.model(), SEEDANCE_2_5);
    assert_eq!(draft.lifetime.unwrap().as_secs(), 14 * 24 * 3600);
    assert_eq!(
        models.iter().filter(|model| model.draft.is_some()).count(),
        1
    );
    assert!(adapter.reference_videos(SEEDANCE_2_5).is_none());
}

#[test]
fn nothing_is_staged_and_each_staging_names_a_new_seed() {
    let adapter = clips(&[]);
    let staged = adapter
        .stage_image(&key(), &picture(&IMAGE, ImageFormat::Png))
        .unwrap();
    assert_eq!(staged.0, STAGED);
    assert!(adapter.transport().sent().is_empty());
    assert_eq!(u64::from(seed_of(&request(FLASH))), SEED);
    let other = ClipRequest {
        image: StagedImage("inline-another".into()),
        ..request(FLASH)
    };
    assert_ne!(seed_of(&other), seed_of(&request(FLASH)));
    assert!(!adapter.dedupes_submissions());
    assert!(adapter.lists_submissions());
}

#[test]
fn a_clip_starts_on_the_scene_picture_inline_with_its_own_seed() {
    let adapter = clips(&["submit-submitted"]);
    let submitted = adapter.submit(&key(), &request(FLASH), "41-2-1").unwrap();
    assert_eq!(submitted.handle, ClipHandle(TASK.into()));
    assert_eq!(submitted.quote, None, "ModelArk quotes nothing");
    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1, "sent once");
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url, format!("{API_URL}/contents/generations/tasks"));
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {API_KEY}").as_str()),
        "only the ModelArk key: the bucket's keys never leave"
    );
    let body = &sent[0].body;
    assert_eq!(body["model"], "dreamina-seedance-2-5-flash-261115");
    assert_eq!(body["content"][0]["text"], request(FLASH).prompt);
    assert_eq!(body["content"][1]["role"], "first_frame");
    assert_eq!(
        body["content"][1]["image_url"]["url"],
        inline(&IMAGE, "image/png")
    );
    assert_eq!(body["content"].as_array().unwrap().len(), 2);
    assert_eq!(body["resolution"], "720p");
    assert_eq!(body["ratio"], "adaptive", "the first frame's shape");
    assert_eq!(body["duration"], 8);
    assert_eq!(body["seed"], SEED);
    assert_eq!(body["generate_audio"], false);
    assert_eq!(body["watermark"], false);
    assert!(body.get("draft").is_none());
    assert!(body.get("omni_reference_task_type").is_none());
}

#[test]
fn a_clip_that_ends_on_a_frame_sends_both_frames() {
    let adapter = clips(&["submit-submitted"]);
    let request = ClipRequest {
        last: Some(LastFrame {
            image: StagedImage("inline-last".into()),
            frame: picture(b"last-jpeg", ImageFormat::Jpeg),
        }),
        ..request(SEEDANCE_2_0)
    };
    adapter.submit(&key(), &request, "41-2-1").unwrap();
    let body = &adapter.transport().sent()[0].body;
    assert_eq!(body["model"], "dreamina-seedance-2-0-260128");
    assert_eq!(body["resolution"], "1080p");
    assert_eq!(body["content"][2]["role"], "last_frame");
    assert_eq!(
        body["content"][2]["image_url"]["url"],
        inline(b"last-jpeg", "image/jpeg")
    );
}

#[test]
fn references_go_after_the_scene_picture_each_named_in_the_prompt() {
    let adapter = clips(&["submit-submitted"]);
    adapter
        .submit(&key(), &with_references(SEEDANCE_2_5), "41-2-1")
        .unwrap();
    let body = &adapter.transport().sent()[0].body;
    let content = body["content"].as_array().unwrap();
    assert_eq!(content.len(), 3);
    assert!(
        content[1..]
            .iter()
            .all(|item| item["role"] == "reference_image"),
        "no frames beside references"
    );
    assert_eq!(content[1]["image_url"]["url"], inline(&IMAGE, "image/png"));
    assert_eq!(
        content[2]["image_url"]["url"],
        inline(b"ana-jpeg", "image/jpeg")
    );
    let prompt = content[0]["text"].as_str().unwrap();
    assert!(prompt.contains("\nReference 1 (@Image1), the scene's picture"));
    assert!(prompt.contains("\nReference 2 (@Image2), Ana"));
    assert_eq!(body["ratio"], "9:16", "the scene's shape");
    assert_eq!(body["omni_reference_task_type"], "reference");
    // Seedance 2.0 states no task type.
    let adapter = clips(&["submit-submitted"]);
    adapter
        .submit(&key(), &with_references(SEEDANCE_2_0), "41-2-1")
        .unwrap();
    assert!(
        adapter.transport().sent()[0]
            .body
            .get("omni_reference_task_type")
            .is_none()
    );
}

#[test]
fn seedance_2_6_is_asked_as_2_5_is_each_at_its_resolution() {
    let every = [
        (FLASH_2_6, "dreamina-seedance-2-6-flash-261215", "720p"),
        (
            FLASH_2_6_FULL,
            "dreamina-seedance-2-6-flash-261215",
            "1080p",
        ),
        (SEEDANCE_2_6, "dreamina-seedance-2-6-261215", "720p"),
        (SEEDANCE_2_6_FULL, "dreamina-seedance-2-6-261215", "1080p"),
    ];
    for (id, model, resolution) in every {
        let adapter = clips(&["submit-submitted", "submit-submitted"]);
        let framed = ClipRequest {
            seconds: 30,
            last: Some(LastFrame {
                image: StagedImage("inline-last".into()),
                frame: picture(b"last-jpeg", ImageFormat::Jpeg),
            }),
            ..request(id)
        };
        adapter.submit(&key(), &framed, "41-2-1").unwrap();
        adapter
            .submit(&key(), &with_references(id), "41-2-2")
            .unwrap();
        let sent = adapter.transport().sent();
        for sent in &sent {
            assert_eq!(sent.body["model"], model, "{id}");
            assert_eq!(sent.body["resolution"], resolution, "{id}");
            assert_eq!(sent.body["generate_audio"], false, "{id}");
            assert!(sent.body.get("draft").is_none(), "{id}: no draft mode");
        }
        let framed = &sent[0].body;
        assert_eq!(framed["duration"], 30, "{id}");
        assert_eq!(framed["ratio"], "adaptive", "{id}: all that frames take");
        assert_eq!(framed["content"][1]["role"], "first_frame", "{id}");
        assert_eq!(framed["content"][2]["role"], "last_frame", "{id}");
        // The task type is a hint for reference tasks alone.
        assert!(framed.get("omni_reference_task_type").is_none(), "{id}");
        let referenced = &sent[1].body;
        assert_eq!(referenced["omni_reference_task_type"], "reference", "{id}");
        assert_eq!(referenced["ratio"], "9:16", "{id}");
        assert_eq!(referenced["content"][1]["role"], "reference_image", "{id}");
    }
}

#[test]
fn a_draft_of_seedance_2_5_is_made_at_480p_and_its_final_names_only_the_draft() {
    let adapter = clips(&["submit-submitted", "submit-final"]);
    adapter
        .submit(&key(), &request(DRAFT_ID), "41-2-1")
        .unwrap();
    let body = &adapter.transport().sent()[0].body;
    assert_eq!(body["model"], "dreamina-seedance-2-5-260628");
    assert_eq!(body["resolution"], "480p");
    assert_eq!(body["draft"], true);

    let finished = adapter
        .submit_final(
            &key(),
            &ClipFinalRequest {
                model: SEEDANCE_2_5.into(),
                draft: ClipHandle(TASK.into()),
                seconds: 8,
                aspect: AspectRatio::Vertical,
            },
            "41-2-2",
        )
        .unwrap();
    assert_eq!(finished.handle.0, "cgt-20261218130000-f1n4l");
    let body = &adapter.transport().sent()[1].body;
    assert_eq!(
        body,
        &serde_json::json!({
            "model": "dreamina-seedance-2-5-260628",
            "content": [{ "type": "draft_task", "draft_task": { "id": TASK } }],
            "resolution": "1080p",
            "watermark": false,
        }),
        "nothing ModelArk reuses from the draft is sent again"
    );
}

#[test]
fn models_without_draft_mode_make_no_finals() {
    let adapter = clips(&[]);
    for model in [
        FLASH_2_6,
        FLASH_2_6_FULL,
        SEEDANCE_2_6,
        SEEDANCE_2_6_FULL,
        FLASH,
        SEEDANCE_2_0,
        DRAFT_ID,
    ] {
        let refused = adapter
            .submit_final(
                &key(),
                &ClipFinalRequest {
                    model: model.into(),
                    draft: ClipHandle(TASK.into()),
                    seconds: 8,
                    aspect: AspectRatio::Vertical,
                },
                "41-2-2",
            )
            .unwrap_err();
        assert_eq!(refused.kind, ProviderFailureKind::NotAllowed, "{model}");
    }
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn requests_modelark_would_refuse_are_never_sent() {
    let adapter = clips(&[]);
    let refused = |request: ClipRequest| {
        let failure = adapter.submit(&key(), &request, "41-2-1").unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
        failure
    };
    // References beside a last frame.
    refused(ClipRequest {
        last: Some(LastFrame {
            image: StagedImage("inline-last".into()),
            frame: picture(b"last", ImageFormat::Jpeg),
        }),
        ..with_references(SEEDANCE_2_5)
    });
    // Past the model's limit, the scene's picture counted.
    refused(ClipRequest {
        references: (0..10).map(|n| reference(&format!("P{n}"), b"p")).collect(),
        ..request(FLASH)
    });
    // A picture that can no longer be read.
    let mut unread = with_references(SEEDANCE_2_5);
    unread.references[0].picture = None;
    refused(unread);
    // A motion guide: no reference videos from Bardo.
    refused(ClipRequest {
        guide: Some(StagedVideo("https://example/guide.mp4".into())),
        ..request(SEEDANCE_2_5)
    });
    // Another provider's model.
    refused(request("kling-3.0/720p"));
    // Too large for one request.
    let large = ClipRequest {
        first_frame: picture(&vec![7u8; MAX_BODY_BYTES], ImageFormat::Png),
        ..request(FLASH)
    };
    assert!(adapter.check_submit(&key(), &large).is_err());
    refused(large);
    assert!(adapter.check_submit(&key(), &request(FLASH)).is_ok());
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_refused_submission_says_why() {
    let declined = clips(&["submit-declined"])
        .submit(&key(), &request(FLASH), "41-2-1")
        .unwrap_err();
    assert_eq!(declined.kind, ProviderFailureKind::Declined);
    assert!(declined.detail.contains("real person"));
    let rejected = clips(&["submit-rejected"])
        .submit(&key(), &request(FLASH), "41-2-1")
        .unwrap_err();
    assert_eq!(rejected.kind, ProviderFailureKind::Rejected);
}

#[test]
fn a_lost_answer_is_said_so_and_found_again_by_its_seed() {
    let lost = adapter_with(Scripted::losing_the_answer())
        .submit(&key(), &request(FLASH), "41-2-1")
        .unwrap_err();
    assert_eq!(lost.kind, ProviderFailureKind::AnswerLost);
    let offline = adapter_with(Scripted::offline())
        .submit(&key(), &request(FLASH), "41-2-1")
        .unwrap_err();
    assert_eq!(offline.kind, ProviderFailureKind::Unreachable);

    let adapter = clips(&["list-one"]);
    let found = adapter.find_submitted(&key(), &request(FLASH)).unwrap();
    assert_eq!(found, Some(ClipHandle(TASK.into())));
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].method, Method::Get);
    assert_eq!(
        sent[0].url,
        format!(
            "{API_URL}/contents/generations/tasks?page_num=1&page_size=500\
             &filter.model=dreamina-seedance-2-5-flash-261115"
        )
    );
    // A draft with that seed is another request.
    let adapter = clips(&["list-one"]);
    assert_eq!(
        adapter.find_submitted(&key(), &request(DRAFT_ID)).unwrap(),
        None
    );
    let adapter = clips(&["list-none"]);
    assert_eq!(
        adapter.find_submitted(&key(), &request(FLASH)).unwrap(),
        None
    );
    // Another model's task with that seed is another request.
    let adapter = clips(&["list-one"]);
    assert_eq!(
        adapter
            .find_submitted(&key(), &request(SEEDANCE_2_0))
            .unwrap(),
        None
    );
}

#[test]
fn a_server_error_or_an_unreadable_answer_to_a_submission_may_have_started_it() {
    for answer in [
        bardo_ai::http::HttpResponse::new(502, "<html>Bad Gateway</html>"),
        bardo_ai::http::HttpResponse::new(200, "<html>not json</html>"),
    ] {
        let lost = adapter_with(Scripted::new(vec![answer]))
            .submit(&key(), &request(FLASH), "41-2-1")
            .unwrap_err();
        assert_eq!(lost.kind, ProviderFailureKind::AnswerLost);
    }
    // ModelArk busy started nothing.
    let busy = adapter_with(Scripted::new(vec![bardo_ai::http::HttpResponse::new(
        429,
        r#"{"error":{"code":"ServerOverloaded","message":"busy"}}"#,
    )]))
    .submit(&key(), &request(FLASH), "41-2-1")
    .unwrap_err();
    assert_eq!(busy.kind, ProviderFailureKind::ProviderDown);
}

#[test]
fn a_status_check_without_an_answer_is_left_to_the_job_to_ask_again() {
    let adapter = adapter_with(Scripted::with_answers(vec![Err(
        TransportError::unanswered("timeout"),
    )]));
    let failure = adapter
        .status(&key(), &ClipHandle(TASK.into()))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

#[test]
fn statuses_say_how_the_clip_is_going() {
    let status = |name: &str| clips(&[name]).status(&key(), &ClipHandle(TASK.into()));
    assert_eq!(status("status-queued").unwrap(), ClipStatus::Queued);
    let ClipStatus::Done { video } = status("status-succeeded").unwrap() else {
        panic!("done");
    };
    assert!(video.starts_with("https://ark-content-generation"));
    let ClipStatus::Failed(refused) = status("status-failed-refused").unwrap() else {
        panic!("failed");
    };
    assert_eq!(refused.kind, ProviderFailureKind::Declined);
    assert!(matches!(
        status("status-expired").unwrap(),
        ClipStatus::Failed(_)
    ));
    assert!(matches!(
        status("status-unknown").unwrap(),
        ClipStatus::Lost(_)
    ));
    assert!(matches!(
        status("status-succeeded-no-video").unwrap(),
        ClipStatus::Lost(_)
    ));
    let adapter = clips(&[]);
    assert!(
        adapter
            .status(&key(), &ClipHandle("../../etc".into()))
            .is_err()
    );
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn the_clip_downloads_without_the_key() {
    let adapter = clips(&["download-clip"]);
    let clip = adapter
        .download(&key(), "https://ark-content-generation.example/clip.mp4")
        .unwrap();
    assert_eq!(&clip.bytes[4..8], b"ftyp");
    let sent = adapter.transport().sent();
    assert_eq!(sent[0].header("authorization"), None);
    assert!(
        clips(&[])
            .download(&key(), "http://insecure.example/clip.mp4")
            .is_err()
    );
}

#[test]
fn image_names_follow_the_reference_lines_only() {
    let prompt = "Motion.\n\nReferences (in order):\nReference 1, scene: x.\nReference 2, Ana: y.";
    assert_eq!(
        with_image_names(prompt, 2),
        "Motion.\n\nReferences (in order):\nReference 1 (@Image1), scene: x.\nReference 2 (@Image2), Ana: y."
    );
    assert_eq!(with_image_names("Motion.", 0), "Motion.");
}

#[test]
fn image_names_never_touch_the_motion_and_the_rules_always_fit() {
    let block = "\n\nReferences (each defines only what is named; the pictures are given in \
                 this order):\nReference 1, scene: x.\nReference 2, Ana: y.\n\nConsistency: same.";
    let motion = format!("Pan.\nReference 1, not a picture.{}", "m".repeat(3000));
    let named = with_image_names(&format!("{motion}{block}"), 2);
    assert!(named.starts_with("Pan.\nReference 1, not a picture."));
    assert!(named.contains("\nReference 2 (@Image2), Ana"));
    assert!(
        named.ends_with("Consistency: same."),
        "the rules at the end stay"
    );
    assert!(named.chars().count() <= 2_500);
}

#[test]
fn a_picture_past_modelarks_size_is_never_sent() {
    let adapter = clips(&[]);
    let mut big = with_references(SEEDANCE_2_5);
    big.references[0].picture = Some(picture(&vec![1u8; 30_000_000], ImageFormat::Jpeg));
    let refused = adapter.submit(&key(), &big, "41-2-1").unwrap_err();
    assert_eq!(refused.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}

/// The methods sent while cancelling the task with `answers`, and what
/// came of it.
fn cancelled(answers: &[&str]) -> (Vec<Method>, RequestCancel) {
    let adapter = clips(answers);
    let answer = adapter.cancel(&key(), &ClipHandle(TASK.into())).unwrap();
    let sent = adapter.transport().sent();
    assert!(
        sent.iter()
            .all(|sent| sent.url == format!("{API_URL}/contents/generations/tasks/{TASK}"))
    );
    (sent.iter().map(|sent| sent.method).collect(), answer)
}

#[test]
fn a_queued_task_is_cancelled_and_its_status_confirms_it() {
    assert!(clips(&[]).cancels_requests());
    assert_eq!(
        cancelled(&["status-queued", "cancel-accepted", "status-cancelled"]),
        (
            vec![Method::Get, Method::Delete, Method::Get],
            RequestCancel::Cancelled
        )
    );
    // It started between the look and the cancel.
    assert_eq!(
        cancelled(&["status-queued", "cancel-started", "status-running"]).1,
        RequestCancel::Kept
    );
}

#[test]
fn a_task_that_is_not_queued_is_never_deleted() {
    // Deleting a finished task deletes its record and the video paid for.
    for status in [
        "status-running",
        "status-succeeded",
        "status-expired",
        "status-unknown",
    ] {
        assert_eq!(
            cancelled(&[status]),
            (vec![Method::Get], RequestCancel::Kept),
            "{status}"
        );
    }
    assert_eq!(
        cancelled(&["status-cancelled"]),
        (vec![Method::Get], RequestCancel::Cancelled)
    );
}

#[test]
fn a_cancel_without_an_answer_is_sent_once_and_the_status_decides() {
    let adapter = adapter_with(Scripted::with_answers(vec![
        Ok(fixture("byteplus-clips", "status-queued")),
        Err(TransportError::unanswered("timeout: global")),
        Ok(fixture("byteplus-clips", "status-cancelled")),
    ]));
    let answer = adapter.cancel(&key(), &ClipHandle(TASK.into())).unwrap();
    assert_eq!(answer, RequestCancel::Cancelled);
    let deletes = adapter
        .transport()
        .sent()
        .iter()
        .filter(|sent| sent.method == Method::Delete)
        .count();
    assert_eq!(deletes, 1);
}

#[test]
fn an_outage_leaves_a_cancel_undecided() {
    let adapter = adapter_with(Scripted::offline());
    assert_eq!(
        adapter
            .cancel(&key(), &ClipHandle(TASK.into()))
            .unwrap_err()
            .kind,
        ProviderFailureKind::Unreachable
    );
    // Not a task id: nothing is sent.
    let adapter = clips(&[]);
    assert_eq!(
        adapter
            .cancel(&key(), &ClipHandle("../../etc".into()))
            .unwrap(),
        RequestCancel::Kept
    );
    assert!(adapter.transport().sent().is_empty());
}
