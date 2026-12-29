//! Follow-ons that extend the clip before (#494).

use bardo_media::ffmpeg::{MediaInfo, VideoStream};

use super::*;
use crate::testing::EXTENDED;

const ASK: BudgetConsent = BudgetConsent::Ask;

/// Files that hold `bytes` read as a 1280 × 720 video `length` long.
fn reads_as(h: &Harness, bytes: &[u8], length: Duration) {
    h.media.probes.lock().unwrap().insert(
        String::from_utf8_lossy(bytes).into_owned(),
        MediaInfo {
            duration: length,
            video: Some(VideoStream {
                codec: "h264".into(),
                width: 1280,
                height: 720,
                frame_rate: (24, 1),
            }),
            audio: None,
        },
    );
}

/// How long the fake's cut of the clip before is.
const TAIL: Duration = Duration::from_secs(4);

/// A drawn project whose second scene extends the first's clip, which is
/// made and in use. The provider gives back that clip and the new seconds
/// after it.
pub(super) fn extending(h: &Harness, app: &Bardo) -> VideoProject {
    let (project, _) = h.drawn_project(app);
    channel_uses(app, &project, Some(model("fake/range")));
    h.clips
        .extending
        .store(true, std::sync::atomic::Ordering::SeqCst);
    app.set_scene_follow_on(project.id, 1, true).unwrap();
    app.set_scene_extends_before(project.id, 1, true).unwrap();
    done(app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    app.accept_scene_clip(project.id, 0).unwrap();
    h.clips.requests.lock().unwrap().clear();
    let new = next(app, &project).seconds.unwrap();
    reads_as(h, CLIP, Duration::from_secs(20));
    reads_as(h, b"joined 1", TAIL);
    reads_as(h, EXTENDED, TAIL + Duration::from_secs(new.into()));
    project
}

fn next(app: &Bardo, project: &VideoProject) -> SceneClipView {
    app.scenes(project.id).unwrap().clips.scenes[1].clone()
}

/// The seconds Costs holds for the clips of the project's second scene:
/// the first's is one record of its own.
fn seconds_in_costs(h: &Harness, project: &VideoProject) -> Vec<u64> {
    h.db.project_costs(project.id)
        .unwrap()
        .into_iter()
        .filter(|record| record.purpose == CostPurpose::SceneClip)
        .map(|record| record.usage.video_seconds)
        .collect()
}

fn no_tails_left(h: &Harness, project: &VideoProject) {
    let left: Vec<_> = h
        .files
        .names(project.id)
        .into_iter()
        .filter(|name| name.starts_with("follow-on-"))
        .collect();
    assert!(left.is_empty(), "the stretch sent is not kept: {left:?}");
}

#[test]
fn an_extension_hands_the_end_of_the_clip_over_and_keeps_the_new_seconds() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let plan = plan_of(&app, &project);
    let before = plan.scenes()[0].clip().unwrap().clone();
    let tail = plan.follow_on_tail(1, Duration::from_secs(10)).unwrap();
    let view = next(&app, &project);
    assert!(view.follow_on.extends_offered && view.follow_on.extends_before);
    assert!(view.price_up_to);
    let missing = app.scenes(project.id).unwrap().clips.missing_estimate;
    let mut missing = missing.expect("a clip to pay for");
    assert!(missing.at_most(), "so is what animating the rest costs");
    // And the questions before it say so.
    let line = app.budget_reached_text(&missing.providers[0]);
    assert!(line.contains("this costs up to $"), "{line}");
    missing.cap = Some(crate::CapReached {
        cap: Money::from_cents(1),
        spent: Money::default(),
        step: missing.total(),
        rest: Money::default(),
        one_of_several: false,
    });
    let line = app.cap_reached_text(&missing).unwrap();
    assert!(line.contains("this step adds up to $"), "{line}");
    // One with no known price has no amount to say.
    for provider in &mut missing.providers {
        provider.amount = None;
    }
    let cap = missing.cap.as_mut().unwrap();
    cap.step = Money::default();
    let line = app.cap_reached_text(&missing).unwrap();
    assert!(
        line.contains("what this step adds is not known") && !line.contains("adds about"),
        "{line}"
    );

    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());

    let sent = h.clips.extensions();
    assert_eq!(sent.len(), 1);
    assert_eq!(h.clips.submissions().len(), 1, "and nothing else");
    assert!(sent[0].prompt.starts_with(bardo_domain::EXTEND_PROMPT));
    assert!(sent[0].prompt.contains("drifting away"));
    assert_eq!(sent[0].video.0, "https://fake/tail-1");
    assert_eq!(Some(sent[0].seconds), view.seconds);
    assert_eq!(h.clips.staged.lock().unwrap().len(), 1, "no picture for it");

    // The clip before up to where the cut leaves it, then the new part of
    // what came back.
    let joins = h.media.joins.lock().unwrap().clone();
    assert_eq!(joins.len(), 2, "{joins:?}");
    let (parts, size, fps) = &joins[0];
    assert_eq!(parts[0].path, h.files.path(project.id, &before.file));
    assert_eq!((parts[0].from, parts[0].to), (tail.from, tail.to));
    assert_eq!(*fps, 24);
    assert_eq!(size.0.max(size.1), 1280);
    let (parts, _, _) = &joins[1];
    assert_eq!(parts[0].from, TAIL);
    assert_eq!(
        parts[0].to,
        TAIL + Duration::from_secs(sent[0].seconds.into())
    );

    let plan = plan_of(&app, &project);
    let clip = plan.scenes()[1].pending_clip().unwrap();
    assert_eq!(clip.follows, plan.follow_on_from(1));
    assert_eq!(clip.seconds, sent[0].seconds);
    assert!(
        clip.generation.instructions.contains("extends the clip of"),
        "{}",
        clip.generation.instructions
    );
    assert_eq!(h.files.read(project.id, &clip.file).unwrap(), b"joined 1");
    no_tails_left(&h, &project);
}

#[test]
fn an_extension_is_recorded_at_the_most_until_the_provider_says_what_it_billed() {
    for (says, whole) in [(Some(6), false), (None, true)] {
        let h = Harness::new();
        let app = h.start();
        let project = extending(&h, &app);
        let earlier = seconds_in_costs(&h, &project).len();
        *h.clips.billed.lock().unwrap() = says;
        h.clips.hold(true);
        h.clips.polls.lock().unwrap().clear();
        let view = next(&app, &project);
        let id = app.generate_scene_clip(project.id, 1, ASK).unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        let recorded = |h: &Harness| {
            let all = seconds_in_costs(h, &project);
            assert_eq!(all.len(), earlier + 1, "one record: {all:?}");
            all
        };
        let most = u64::from(view.billed_seconds.unwrap());
        assert!(recorded(&h).contains(&most), "{most}: {:?}", recorded(&h));
        h.clips.hold(false);
        done(&app, id);
        let told = if whole { most } else { 6 };
        assert!(recorded(&h).contains(&told), "{told}: {:?}", recorded(&h));
    }
}

#[test]
fn the_price_shown_and_checked_is_the_most_an_extension_may_cost() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let plan = plan_of(&app, &project);
    let view = next(&app, &project);
    let before = plan.length_before(1).min(Duration::from_secs(10));
    let billed = u64::from(view.billed_seconds.unwrap());
    assert!(
        Duration::from_secs(billed - u64::from(view.seconds.unwrap())) + Duration::from_millis(40)
            >= before,
        "{billed} for {before:?}"
    );
    let calls = clip_calls(&app.scenes(project.id).unwrap().clips.scenes, &[1], false);
    assert_eq!(calls[0].video_seconds, view.billed_seconds);

    app.set_scene_extends_before(project.id, 1, false).unwrap();
    let plain = next(&app, &project);
    assert!(!plain.price_up_to && plain.follow_on.extends_offered);
    assert_eq!(plain.billed_seconds, plain.seconds);
    assert!(plain.price.unwrap() < view.price.unwrap());

    // Nothing to extend with another model.
    app.set_scene_extends_before(project.id, 1, true).unwrap();
    app.set_scene_clip_model(project.id, 1, Some(model("fake/choices")))
        .unwrap();
    let other = next(&app, &project);
    assert!(!other.price_up_to && !other.follow_on.extends_offered);
}

#[test]
fn a_scene_before_that_ends_on_its_still_leaves_an_ordinary_follow_on() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    app.use_scene_still(project.id, 0).unwrap();
    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    assert!(h.clips.extensions().is_empty());
    let sent = h.clips.submissions();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].prompt.starts_with(FOLLOW_ON_PROMPT));
    let records = seconds_in_costs(&h, &project);
    assert!(records.contains(&u64::from(sent[0].seconds)), "{records:?}");
}

#[test]
fn an_answer_with_the_new_seconds_alone_is_kept_as_it_is() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let new = next(&app, &project).seconds.unwrap();
    reads_as(&h, EXTENDED, Duration::from_secs(new.into()));
    // Unless it is as long as the whole would be, too.
    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    let plan = plan_of(&app, &project);
    let clip = plan.scenes()[1].pending_clip().unwrap();
    assert_eq!(h.files.read(project.id, &clip.file).unwrap(), EXTENDED);
}

#[test]
fn an_answer_with_nothing_new_ends_the_scene_and_keeps_its_cost() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let long = Duration::from_secs(10);
    reads_as(&h, b"joined 1", long);
    reads_as(&h, EXTENDED, long);
    let earlier = seconds_in_costs(&h, &project).len();
    let id = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    wait_until_failed(&app, &project, 1);
    wait_done(&app, id);
    let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
    let failure = &job.failure().unwrap().detail;
    assert!(failure.contains("nothing new after it"), "{failure}");
    assert_eq!(seconds_in_costs(&h, &project).len(), earlier + 1);
    assert!(plan_of(&app, &project).scenes()[1].pending_clip().is_none());
    no_tails_left(&h, &project);
}

#[test]
fn a_refusal_for_the_region_says_so_and_costs_nothing() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let earlier = seconds_in_costs(&h, &project).len();
    *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::NotAllowed,
        "Google does not edit or extend clips for this account's region",
    ));
    let id = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    wait_until_failed(&app, &project, 1);
    wait_done(&app, id);
    let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
    let failure = &job.failure().unwrap().detail;
    assert!(failure.contains("account's region"), "{failure}");
    assert_eq!(seconds_in_costs(&h, &project).len(), earlier);
    no_tails_left(&h, &project);
}

#[test]
fn a_lost_extension_is_never_sent_again_and_counts_the_most_it_may_cost() {
    let mut h = Harness::new();
    let clips = Arc::new(FakeClips {
        no_idempotency: true,
        ..FakeClips::default()
    });
    h.clips = Arc::clone(&clips);
    let app = h.start();
    let project = extending(&h, &app);
    *clips.lost.lock().unwrap() = 1;
    let id = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    wait_until_failed(&app, &project, 1);
    wait_done(&app, id);
    assert_eq!(clips.extensions().len(), 1);
    assert_eq!(*clips.lookups.lock().unwrap(), 0, "it is listed nowhere");
    let most = u64::from(next(&app, &project).billed_seconds.unwrap());
    let records = seconds_in_costs(&h, &project);
    assert!(records.contains(&most), "{most}: {records:?}");
}

#[test]
fn a_cut_that_runs_a_frame_long_is_recorded_as_it_was_estimated() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    let view = next(&app, &project);
    // Longer than the plan says, by more than a frame of the file.
    let long = TAIL + Duration::from_millis(600);
    reads_as(&h, b"joined 1", long);
    let new = Duration::from_secs(view.seconds.unwrap().into());
    reads_as(&h, EXTENDED, long + new);
    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    let records = seconds_in_costs(&h, &project);
    let shown = u64::from(view.billed_seconds.unwrap());
    assert!(records.contains(&shown), "{shown}: {records:?}");
}

#[test]
fn a_scene_before_with_no_clip_leaves_nothing_to_go_on_from_yet() {
    let h = Harness::new();
    let app = h.start();
    let project = extending(&h, &app);
    assert!(!next(&app, &project).follow_on.extends_nothing);
    app.use_scene_still(project.id, 0).unwrap();
    assert!(next(&app, &project).follow_on.extends_nothing);

    // Off, there is nothing to say.
    app.set_scene_extends_before(project.id, 1, false).unwrap();
    assert!(!next(&app, &project).follow_on.extends_nothing);
    app.set_scene_extends_before(project.id, 1, true).unwrap();

    // With a clip on its way there is.
    h.clips.hold(true);
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    assert!(!next(&app, &project).follow_on.extends_nothing);
    h.clips.hold(false);
    done(&app, id);
}
