//! Runs ahead through a video's 3D scenes (#735), with a Blender that is
//! not there.

use std::sync::atomic::Ordering;

use bardo_domain::{GeoPoint, MapCentre, ReliefMap};

use super::tests::{of_run, order, priced, to_the_end};
use super::*;
use crate::custom_scenes::script_tests::{SUBJECT, Set, right, written};
use crate::scenes::tests::{Harness, done};
use crate::three_d::tests::pass;

fn through_scenes() -> RunOrder {
    order(RunAheadChoices {
        last: Stage::Scenes,
        ..RunAheadChoices::default()
    })
}

/// A planned video whose first scene is a map, with its ground or not.
fn planned(ground: bool, no_card: bool) -> (Harness, Bardo, VideoProjectId) {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let (video, _) = h.planned_project(&app);
    h.blender.no_card.store(no_card, Ordering::SeqCst);
    pass(&h, &app);
    let at = GeoPoint::new(36.1, -112.1).unwrap();
    let map = ReliefMap::around(MapCentre { name: None, at }, 60);
    app.set_scene_map(video.id, 0, map).unwrap();
    if ground {
        done(&app, app.fetch_ground(video.id, 0).unwrap());
    }
    (h, app, video.id)
}

fn kinds(app: &Bardo) -> Vec<JobKind> {
    of_run(app).iter().map(Job::kind).collect()
}

fn unseen(app: &Bardo, video: VideoProjectId) -> Vec<UnseenItem> {
    let list = app.unseen_list(video).unwrap();
    (list.items.into_iter())
        .filter(|item| item.thing.kind == UnseenKind::ThreeDScene)
        .collect()
}

#[test]
fn it_draws_on_a_card_and_lists_what_came_of_it() {
    let (h, app, video) = planned(true, false);
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    let kinds = kinds(&app);
    assert!(kinds.contains(&JobKind::ThreeDDrawing), "{kinds:?}");
    assert_eq!(h.blender.clips().len(), 1);
    // No model saw it, and the two others were drawn.
    assert_eq!(h.images.prompts().len(), 2);
    let items = unseen(&app, video);
    assert_eq!((items.len(), items[0].scene), (1, Some(0)));

    // Anything the user does with the scene is a look at it.
    app.leave_three_d(video, 0).unwrap();
    assert_eq!(unseen(&app, video), []);
}

/// It never asks the network for the ground.
#[test]
fn a_map_with_no_ground_is_the_users() {
    let (h, app, video) = planned(false, false);
    app.start_run_ahead(video, &through_scenes()).unwrap();
    let state = to_the_end(&app, video);
    let RunState::Halted(halt) = &state else {
        panic!("it halts: {state:?}");
    };
    assert_eq!(
        halt.reason,
        HaltReason::Yours {
            step: StepKind::SetUpThreeD(1)
        }
    );
    assert!(h.tiles.asked.lock().unwrap().is_empty());
    assert!(h.blender.asked.lock().unwrap().is_empty());
}

/// On the processor it would take the night: the user starts it.
#[test]
fn drawing_on_the_processor_is_the_users() {
    let (h, app, video) = planned(true, true);
    app.start_run_ahead(video, &through_scenes()).unwrap();
    let state = to_the_end(&app, video);
    let RunState::Halted(halt) = &state else {
        panic!("it halts: {state:?}");
    };
    assert_eq!(
        halt.reason,
        HaltReason::Yours {
            step: StepKind::DrawThreeD(1)
        }
    );
    assert!(h.blender.asked.lock().unwrap().is_empty());
}

#[test]
fn one_that_is_not_drawn_halts_it() {
    let (h, app, video) = planned(true, false);
    h.blender.cannot.store(true, Ordering::SeqCst);
    app.start_run_ahead(video, &through_scenes()).unwrap();
    let state = to_the_end(&app, video);
    let RunState::Halted(halt) = &state else {
        panic!("it halts: {state:?}");
    };
    assert!(matches!(halt.reason, HaltReason::JobFailed), "{halt:?}");
}

/// A planned video whose first scene is a written one.
fn to_write(no_card: bool) -> (Harness, Bardo, VideoProjectId) {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let (video, _) = h.planned_project(&app);
    h.blender.no_card.store(no_card, Ordering::SeqCst);
    pass(&h, &app);
    app.set_scene_written(video.id, 0, SUBJECT).unwrap();
    (h, app, video.id)
}

#[test]
fn a_written_scene_is_written_then_drawn_and_listed() {
    let (h, app, video) = to_write(false);
    h.answer(written("one"));
    h.answer(right());
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    let kinds = kinds(&app);
    let at = |kind| kinds.iter().position(|of| *of == kind);
    let (written, drawn) = (at(JobKind::ThreeDWriting), at(JobKind::ThreeDDrawing));
    assert!(written.is_some() && drawn.is_some(), "{kinds:?}");
    assert_eq!(h.blender.clips().len(), 1);
    assert_eq!(h.images.prompts().len(), 2);
    assert_eq!(unseen(&app, video).len(), 1);
    app.leave_three_d(video, 0).unwrap();
    assert_eq!(unseen(&app, video), []);
}

/// With no Blender that passed, it pays for no script it could not see.
#[test]
fn it_pays_for_no_script_that_no_blender_can_show() {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let (video, _) = h.planned_project(&app);
    app.set_scene_written(video.id, 0, SUBJECT).unwrap();
    let sent = h.text.requests().len();
    app.start_run_ahead(video.id, &through_scenes()).unwrap();
    let state = to_the_end(&app, video.id);
    let RunState::Halted(halt) = &state else {
        panic!("it halts: {state:?}");
    };
    assert!(
        matches!(halt.reason, HaltReason::Yours { .. }),
        "{:?}",
        halt.reason
    );
    assert_eq!(h.text.requests().len(), sent);
}

/// A script from elsewhere runs for the user alone.
#[test]
fn a_script_from_elsewhere_halts_it() {
    let s = Set::with_script("one");
    priced(&s.app);
    s.came_from_outside();
    let ran = s.ran().len();
    s.app.start_run_ahead(s.video, &through_scenes()).unwrap();
    let state = to_the_end(&s.app, s.video);
    let RunState::Halted(halt) = &state else {
        panic!("it halts: {state:?}");
    };
    assert_eq!(
        halt.reason,
        HaltReason::Yours {
            step: StepKind::DrawThreeD(1)
        }
    );
    assert_eq!(s.ran().len(), ran);
}
