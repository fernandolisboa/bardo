//! The AI review of the scenes' clips and of the bridges (#792).

use bardo_domain::{
    BridgeRepository, FrameSource, GenerationId, JobFailureKind, Money, ReviewedThing, SceneClip,
    ScenePlan,
};

use super::*;
use crate::clips::tests::{
    channel_drafts, channel_uses, clip_reads_as, edit_ready, following_on, model, scenes_last,
};
use crate::{BridgeAsk, MadeReviews, SceneError};

fn on(clip: i64, kind: &str, weight: &str, what: &str) -> serde_json::Value {
    serde_json::json!({
        "clip": clip, "kind": kind, "weight": weight,
        "what": what, "why": "It breaks the scene.", "mend": "Keep one face.",
    })
}

fn clips(app: &Bardo, video: &VideoProject) -> MadeReviews {
    app.scenes(video.id).unwrap().clip_reviews
}

fn plan_of(app: &Bardo, video: &VideoProject) -> ScenePlan {
    app.scenes(video.id).unwrap().plan.unwrap()
}

fn waiting(app: &Bardo, video: &VideoProject, scene: usize) -> SceneClip {
    plan_of(app, video).scenes()[scene]
        .pending_clip()
        .unwrap()
        .clone()
}

fn look_over(app: &Bardo, video: &VideoProject) -> Job {
    let id = app.review_clips(video.id, BudgetConsent::Ask).unwrap();
    wait_done(app, id)
}

fn labels(request: &TextRequest) -> Vec<String> {
    request
        .images
        .iter()
        .map(|image| image.label.clone().unwrap())
        .collect()
}

fn last_request(h: &Harness) -> TextRequest {
    h.text.review_requests().pop().unwrap()
}

fn switch_clips_on(app: &Bardo, video: &VideoProject) {
    app.set_video_review(video.id, ReviewKind::Clips, Some(true))
        .unwrap();
}

fn animate(app: &Bardo, video: &VideoProject, scene: usize) -> JobId {
    let id = app
        .generate_scene_clip(video.id, scene, BudgetConsent::Confirmed)
        .unwrap();
    done(app, id);
    id
}

fn animate_all(app: &Bardo, video: &VideoProject) -> JobId {
    let id = app
        .generate_missing_clips(video.id, BudgetConsent::Confirmed)
        .unwrap();
    done(app, id);
    id
}

/// A drawn video of three scenes, each with a clip that waits.
fn animated(h: &Harness, app: &Bardo) -> VideoProject {
    let (video, _) = h.drawn_project(app);
    channel_uses(app, &video, Some(model("fake/choices")));
    animate_all(app, &video);
    video
}

fn total(estimate: &Option<SpendEstimate>) -> Money {
    estimate.as_ref().unwrap().total()
}

#[test]
fn a_clip_is_read_as_five_frames_beside_its_picture_and_the_motion_it_was_asked_for() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_uses(&app, &video, Some(model("fake/choices")));
    assert_eq!(clips(&app, &video).estimate, None, "no clip yet");
    assert!(matches!(
        app.review_clips(video.id, BudgetConsent::Ask),
        Err(SceneError::NoClips)
    ));
    animate(&app, &video, 0);
    animate(&app, &video, 1);
    app.accept_scene_clip(video.id, 1).unwrap();
    let before = clips(&app, &video);
    assert_eq!((before.count(), before.unread()), (2, 2));
    assert!(before.estimate.is_some() && !before.follows);
    assert!(h.text.review_requests().is_empty(), "nothing by itself");

    h.media.frames.lock().unwrap().clear();
    answer(
        &h.text,
        &[
            on(
                2,
                "changes_on_the_way",
                "serious",
                "At 2.0 s the &lt;chef> is another man.",
            ),
            on(1, "comes_and_goes", "minor", "A cup vanishes at 1.0 s."),
            on(7, "wrong_motion", "serious", "Of no clip there is."),
        ],
    );
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(app.job_name(&job), Text::ClipReviewTitle);
    let request = last_request(&h);
    let labels = labels(&request);
    assert_eq!(labels.len(), 12);
    assert_eq!(labels[0], "Clip 1 was asked to start from this picture:");
    assert_eq!(labels[1], "Clip 1, frame 1 of 5, at 0.0 s:");
    assert!(labels[5].starts_with("Clip 1, frame 5 of 5, at "));
    assert_eq!(labels[6], "Clip 2 was asked to start from this picture:");
    let motion = h.clips.submissions()[0].prompt.clone();
    assert!(
        request
            .prompt
            .contains(&format!("Motion asked for: {motion}")),
        "{}",
        request.prompt
    );
    // The frames were taken once each, and are nowhere any more.
    let frames = h.media.frames.lock().unwrap().clone();
    assert_eq!(frames.len(), 10);
    let mut at: Vec<_> = frames
        .iter()
        .map(|(file, at, _)| (file.clone(), *at))
        .collect();
    at.sort();
    at.dedup();
    assert_eq!(at.len(), 10);

    let view = clips(&app, &video);
    assert_eq!((view.unread(), view.open()), (0, 2), "one named no clip");
    assert_eq!((view.to_look_at(0), view.serious_to_look_at(1)), (1, 1));
    let note = &view.scenes[1][0].review.as_ref().unwrap().open[0];
    assert_eq!(note.what, "At 2.0 s the <chef> is another man.");
    assert_eq!(note.kind, Some(FindingKind::ChangesOnTheWay));
    let costs = h.db.project_costs(video.id).unwrap();
    assert!(
        costs
            .iter()
            .any(|cost| cost.purpose == CostPurpose::ClipReview && cost.job == Some(job.id()))
    );
    // Put aside, and gone with its clip.
    let review = view.scenes[1][0].review.clone().unwrap();
    assert!(
        app.dismiss_made_finding(&view.scenes[1][0].thing, review.reviewed_at, 0, true)
            .unwrap()
    );
    assert_eq!(clips(&app, &video).open(), 1);
    app.use_scene_still(video.id, 1).unwrap();
    app.reject_scene_clip(video.id, 0).unwrap();
    assert!(h.db.reviews(video.id).unwrap().is_empty());
}

#[test]
fn a_stretched_clip_is_read_as_it_plays() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_uses(&app, &video, Some(model("fake/choices")));
    scenes_last(&h, &app, &video, &[6_500, 3_100, 4_000]);
    animate(&app, &video, 0);
    animate(&app, &video, 1);
    clip_reads_as(&h, 1280, 720, Duration::from_secs(5));
    h.media.frames.lock().unwrap().clear();
    look_over(&app, &video);
    let labels = labels(&last_request(&h));
    // It covers 6.5 s and plays a handle past them, slowed from 5 s.
    assert_eq!(labels[5], "Clip 1, frame 5 of 5, at 6.4 s:");
    let frames = h.media.frames.lock().unwrap().clone();
    assert_eq!(frames[4].1, Duration::from_millis(6_400 * 5_000 / 7_000));
    // One longer than its scene is read as far as the scene goes.
    assert_eq!(labels[11], "Clip 2, frame 5 of 5, at 3.0 s:");
    assert_eq!(frames[9].1, Duration::from_millis(3_000));
}

#[test]
fn a_draft_is_read_once_and_its_final_shows_what_was_said_of_it() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, true);
    switch_clips_on(&app, &video);
    animate(&app, &video, 0);
    answer(&h.text, &[on(1, "wrong_motion", "serious", "It stands.")]);
    assert_eq!(follow(&app).state(), JobState::Done);
    app.accept_scene_clip(video.id, 0).unwrap();
    let draft = plan_of(&app, &video).scenes()[0]
        .clip()
        .unwrap()
        .generation
        .id;

    done(
        &app,
        app.finish_scene_draft(video.id, 0, BudgetConsent::Confirmed)
            .unwrap(),
    );
    assert!(!app.start_due_reviews(), "a final starts none");
    assert_eq!(
        waiting(&app, &video, 0).final_of(),
        Some(format!("clip-{draft}.mp4").as_str())
    );
    let view = clips(&app, &video);
    assert_eq!((view.count(), view.unread(), view.open()), (1, 0, 1));
    assert!(view.scenes[0][0].on_draft && !view.scenes[0][1].on_draft);
    // In use, it keeps the notes though the draft is gone.
    app.accept_scene_clip(video.id, 0).unwrap();
    let view = clips(&app, &video);
    assert!(view.scenes[0][0].on_draft);
    assert_eq!((view.unread(), view.to_look_at(0)), (0, 1));
    assert_eq!(
        view.scenes[0][0].thing,
        ReviewedThing::clip(video.id, draft)
    );
    // Asked for, it is read itself, and its own review is the one shown.
    look_over(&app, &video);
    assert!(last_request(&h).prompt.contains("Motion asked for: "));
    let view = clips(&app, &video);
    assert!(!view.scenes[0][0].on_draft);
    assert_eq!(view.open(), 0);
    assert_eq!(h.db.reviews(video.id).unwrap().len(), 2);
}

#[test]
fn a_draft_that_became_its_final_before_it_was_read_is_read_as_the_final() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, true);
    animate(&app, &video, 0);
    app.accept_scene_clip(video.id, 0).unwrap();
    // The job was asked for the draft and could not reach the checker.
    h.text.reviews.lock().unwrap().push("Fine!".to_owned());
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    done(
        &app,
        app.finish_scene_draft(video.id, 0, BudgetConsent::Confirmed)
            .unwrap(),
    );
    app.accept_scene_clip(video.id, 0).unwrap();
    app.retry_job(job.id()).unwrap();
    assert_eq!(wait_done(&app, job.id()).state(), JobState::Done);
    let view = clips(&app, &video);
    assert_eq!(view.unread(), 0);
    assert!(!view.scenes[0][0].on_draft);
}

#[test]
fn an_edit_is_read_as_a_clip_with_what_was_asked_of_it() {
    let mut h = Harness::new();
    let (_, app, video, _) = edit_ready(&mut h);
    let alone = app.scenes(video.id).unwrap();
    assert!(alone.clips.check.is_none());
    switch_clips_on(&app, &video);
    assert!(app.scenes(video.id).unwrap().clips.check.is_some());
    done(
        &app,
        app.edit_scene_clip(
            video.id,
            2,
            "Make the <cup> white",
            BudgetConsent::Confirmed,
        )
        .unwrap(),
    );
    follow(&app);
    let request = last_request(&h);
    assert!(waiting(&app, &video, 2).is_edit());
    assert!(
        request
            .prompt
            .contains("It was then edited as asked: Make the &lt;cup> white"),
        "{}",
        request.prompt
    );
    let view = clips(&app, &video);
    assert!(view.scenes[2][0].review.is_some());
    assert!(
        view.scenes[2][1].review.is_none(),
        "only what that job made"
    );
}

#[test]
fn a_follow_on_is_held_against_the_frame_it_started_from() {
    let h = Harness::new();
    let app = h.start();
    let video = following_on(&h, &app, true);
    animate_all(&app, &video);
    let clip = waiting(&app, &video, 1);
    let Some(FrameSource::Video { file, at }) = clip.follows else {
        panic!("it follows the clip before");
    };
    h.media.frames.lock().unwrap().clear();
    look_over(&app, &video);
    let labels = labels(&last_request(&h));
    assert_eq!(labels[6], "Clip 2 was asked to start from this picture:");
    assert_eq!(labels[7], "Clip 2 was asked to end on this picture:");
    assert!(h.media.frames.lock().unwrap().iter().any(|frame| {
        frame.0 == h.files.path(video.id, &file) && frame.1.as_millis() == at.as_millis()
    }));
}

#[test]
fn by_itself_it_joins_the_estimates_and_reads_what_that_job_made() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_uses(&app, &video, Some(model("fake/choices")));
    app.save_rate(
        Provider::Higgsfield,
        "fake/",
        bardo_domain::Meter::VideoSeconds,
        "0.10",
    )
    .unwrap();
    let alone = app.scenes(video.id).unwrap().clips;
    switch_clips_on(&app, &video);
    let with = app.scenes(video.id).unwrap();
    assert!(with.clip_reviews.follows);
    let with = with.clips;
    let alone_costs = total(&alone.missing_estimate);
    let (all, one) = (total(&with.missing_estimate), total(&with.check));
    assert!(all > alone_costs.saturating_add(one));
    assert!(
        all < alone_costs
            .saturating_add(one)
            .saturating_add(one)
            .saturating_add(one),
        "three clips are one call"
    );
    assert_eq!(with.scenes[0].price, alone.scenes[0].price);

    let made = animate(&app, &video, 0);
    assert!(app.review_due_after(made, ReviewKind::Clips));
    animate(&app, &video, 1);
    assert_eq!(h.db.due_reviews().unwrap().len(), 2, "both stay due");
    while app.start_due_reviews() {
        for job in review_jobs(&app) {
            wait_done(&app, job.id());
        }
    }
    let sizes: Vec<usize> = h
        .text
        .review_requests()
        .iter()
        .map(|request| request.images.len())
        .collect();
    assert_eq!(sizes, [6, 6]);
    assert_eq!(clips(&app, &video).unread(), 0);
}

#[test]
fn a_failed_clip_job_run_again_pays_for_the_check_it_ends_in() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_uses(&app, &video, Some(model("fake/choices")));
    switch_clips_on(&app, &video);
    h.clips.fail("launch pad");
    let id = app
        .generate_scene_clip(video.id, 0, BudgetConsent::Confirmed)
        .unwrap();
    let job = wait_done(&app, id);
    assert_eq!(job.state(), JobState::Failed);
    assert!(!app.start_due_reviews(), "it waits for the job");
    let (_, calls, _) = app.clips_left(&job).unwrap();
    let purposes: Vec<CostPurpose> = calls.iter().map(|call| call.purpose).collect();
    assert_eq!(purposes, [CostPurpose::SceneClip, CostPurpose::ClipReview]);
}

#[test]
fn a_run_that_stopped_between_calls_goes_on_with_the_clips_left() {
    let h = Harness::new();
    let app = h.start();
    let video = animated(&h, &app);
    // Three clips are one call; a second clip of two scenes makes five.
    app.accept_scene_clip(video.id, 0).unwrap();
    app.accept_scene_clip(video.id, 1).unwrap();
    animate(&app, &video, 0);
    animate(&app, &video, 1);
    answer(&h.text, &[on(1, "wrong_motion", "minor", "It stands.")]);
    h.text.reviews.lock().unwrap().push("Fine!".to_owned());
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    let view = clips(&app, &video);
    assert_eq!((view.count(), view.unread(), view.open()), (5, 1, 1));
    let (_, left) = app.review_call_left(&job).unwrap();
    assert_eq!(left.len(), 1);
    app.retry_job(job.id()).unwrap();
    assert_eq!(wait_done(&app, job.id()).state(), JobState::Done);
    assert_eq!(h.text.review_requests().len(), 3);
    assert_eq!(clips(&app, &video).unread(), 0);
}

#[test]
fn a_clip_whose_file_is_gone_is_not_paid_for_and_the_others_are_read() {
    let h = Harness::new();
    let app = h.start();
    let video = animated(&h, &app);
    h.files
        .remove(video.id, &waiting(&app, &video, 1).file)
        .unwrap();
    let job = look_over(&app, &video);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::Files);
    assert_eq!(last_request(&h).images.len(), 12);
    assert!(clips(&app, &video).scenes[1][0].review.is_none());
}

#[test]
fn a_bridge_is_read_as_a_clip_between_its_two_pictures() {
    let h = Harness::new();
    let app = h.start();
    *h.speech.length.lock().unwrap() = Duration::from_secs(30);
    let (video, _) = h.drawn_project(&app);
    let mut editor = app.open_editor(video.id).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while editor.view().is_building() {
        assert!(std::time::Instant::now() < deadline, "never settled");
        std::thread::sleep(Duration::from_millis(2));
        app.refresh_editor(&mut editor).unwrap();
    }
    assert!(app.bridge_options(&editor, 1).unwrap().check.is_none());
    switch_clips_on(&app, &video);
    assert!(app.bridge_options(&editor, 1).unwrap().check.is_some());
    let ask = BridgeAsk {
        cut: 1,
        provider: Provider::Higgsfield,
        model: "fake/range".into(),
        seconds: 3,
        note: "Pan left".into(),
    };
    let id = app
        .make_bridge(&mut editor, ask, BudgetConsent::Confirmed)
        .unwrap();
    done(&app, editor.view().bridges[0].job);
    answer(&h.text, &[on(1, "comes_and_goes", "serious", "A door.")]);
    assert_eq!(follow(&app).state(), JobState::Done);
    let request = last_request(&h);
    let labels = labels(&request);
    assert_eq!(labels.len(), 7);
    assert_eq!(labels[1], "Clip 1 was asked to end on this picture:");
    assert!(request.prompt.contains("Pan left"));

    app.refresh_editor(&mut editor).unwrap();
    let review = editor.view().bridges[0].review.clone().unwrap();
    assert_eq!(review.open[0].what, "A door.");
    let view = clips(&app, &video);
    assert_eq!((view.open(), view.bridges_to_look_at()), (1, 1));
    assert_eq!(view.bridges_serious(), 1);
    assert_eq!(view.scenes_to_look_at(), 0);
    // Once its cut changed it can only be discarded: it is no longer counted
    // nor read again, here or in what that would cost.
    let with = view.estimate.unwrap().total();
    let swap = crate::EditAction::Reorder { from: 0, to: 1 };
    app.edit(&mut editor, swap).unwrap();
    let view = clips(&app, &video);
    assert_eq!((view.count(), view.bridges_to_look_at()), (0, 0));
    assert!(view.estimate.is_none(), "{with:?} was the bridge's alone");
    // Discarded, its notes go with it.
    app.discard_bridge(&mut editor, id).unwrap();
    assert!(h.db.reviews(video.id).unwrap().is_empty());
    assert!(h.db.bridges(video.id).unwrap().is_empty());
}

#[test]
fn a_review_of_a_clip_that_is_no_generation_of_the_video_is_let_go() {
    let h = Harness::new();
    let app = h.start();
    let video = animated(&h, &app);
    let stray = ReviewedThing::clip(video.id, GenerationId::new());
    h.db.save_review(&ContentReview {
        thing: stray.clone(),
        subject: stray.name.clone(),
        findings: Vec::new(),
        reviewed_at: std::time::UNIX_EPOCH,
        model: "gone".into(),
        job: None,
    })
    .unwrap();
    look_over(&app, &video);
    let kept = h.db.reviews(video.id).unwrap();
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|review| review.thing != stray));
}
