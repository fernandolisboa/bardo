//! Runs ahead through a video's custom scenes (#741), over in-memory
//! fakes.

use serde_json::json;

use super::tests::{halted_at, of_run, order, priced, to_the_end};
use super::*;
use crate::scenes::tests::{Harness, SCRIPT, plan_answer, project};

const PAGE: &str = "<!DOCTYPE html><html lang=\"pt\"><head><meta charset=\"utf-8\"><style>\
    .a{color:var(--ink);font-size:64px;animation:a .4s both;animation-delay:var(--w0)}\
    @keyframes a{from{opacity:0}}</style></head><body><div class=\"a\">A sonda</div></body></html>";

fn through_scenes() -> RunOrder {
    order(RunAheadChoices {
        last: Stage::Scenes,
        ..RunAheadChoices::default()
    })
}

fn page() -> String {
    json!({"cannot": "", "page": PAGE, "numbers": []}).to_string()
}

fn check(right: bool) -> String {
    let faults = match right {
        true => json!([]),
        false => json!([{"what": "The probe points at the Earth."}]),
    };
    let corrected = if right { "" } else { PAGE };
    json!({"right": right, "faults": faults, "page": corrected, "numbers": []}).to_string()
}

/// A planned video whose first scene is custom and to write.
fn planned() -> (Harness, Bardo, VideoProjectId) {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let (video, _) = h.planned_project(&app);
    app.set_scene_custom(video.id, 0, "A probe leaves.")
        .unwrap();
    (h, app, video.id)
}

fn kinds(app: &Bardo) -> Vec<JobKind> {
    of_run(app).iter().map(Job::kind).collect()
}

fn unseen(app: &Bardo, video: VideoProjectId) -> Vec<UnseenItem> {
    let list = app.unseen_list(video).unwrap();
    (list.items.into_iter())
        .filter(|item| item.thing.kind == UnseenKind::CustomScene)
        .collect()
}

#[test]
fn it_writes_what_the_plan_proposed_before_it_draws() {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let video = project(&app);
    let channel = app.channels().unwrap().pop().unwrap();
    let mut draft = bardo_domain::ChannelDraft::from(&channel.details);
    draft.propose_custom = Some(true);
    app.update_channel(channel.id, draft).unwrap();
    app.custom.room.test_all(&());

    let mut plan: serde_json::Value = serde_json::from_str(&plan_answer()).unwrap();
    plan["scenes"][1]["custom"] = json!({"subject": "The probe grows small."});
    h.answer(SCRIPT.into());
    h.answer(plan.to_string());
    h.answer(page());
    h.answer(check(true));
    app.start_run_ahead(video.id, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(
        kinds(&app),
        [
            JobKind::ScriptGeneration,
            JobKind::Narration,
            JobKind::ScenePlan,
            JobKind::SceneWriting,
            JobKind::SceneImages,
        ]
    );
    // The two others were drawn, and its page waits to be looked at.
    assert_eq!(h.images.prompts().len(), 2);
    let items = unseen(&app, video.id);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].scene, Some(1));
    // What it paid is in its share.
    let view = app.run_ahead(video.id).unwrap().unwrap();
    assert_eq!(view.run_spent, view.spent);

    // Anything the user does with the scene is a look at it.
    app.leave_custom(video.id, 1).unwrap();
    assert!(unseen(&app, video.id).is_empty());
}

#[test]
fn it_halts_at_the_cap_by_the_highest_figure() {
    let (h, app, video) = planned();
    let sent = h.text.requests().len();
    let estimate = app.scenes(video).unwrap().custom.estimate.unwrap();
    let spent = app.project_spend(video).unwrap();
    let cents = (spent.saturating_add(estimate.usual.total()).micros()).div_ceil(10_000);
    let order = RunOrder {
        cap: Some(format!("{}.{:02}", cents / 100, cents % 100)),
        ..through_scenes()
    };
    app.start_run_ahead(video, &order).unwrap();
    assert_eq!(
        to_the_end(&app, video),
        halted_at(HaltReason::SpendCap, RunStepKind::WriteCustomScenes)
    );
    assert_eq!(h.text.requests().len(), sent);
}

/// A scene that does not come out right is drawn as it was, and its
/// attempt is listed.
#[test]
fn one_that_does_not_come_out_right_is_drawn() {
    let (h, app, video) = planned();
    h.answer(page());
    for _ in 0..3 {
        h.answer(check(false));
    }
    let sent = h.text.requests().len();
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(h.text.requests().len(), sent + 4);
    assert_eq!(kinds(&app), [JobKind::SceneWriting, JobKind::SceneImages]);
    assert_eq!(h.images.prompts().len(), 3);
    let items = unseen(&app, video);
    assert_eq!((items.len(), items[0].scene), (1, Some(0)));
}

/// Making the scene another kind is having looked at what the writing left
/// on it.
#[test]
fn another_kind_marks_what_a_writing_left_as_seen() {
    let (h, app, video) = planned();
    h.answer(page());
    h.answer(check(true));
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(unseen(&app, video).len(), 1);
    app.set_scene_drawn(video, 0).unwrap();
    assert_eq!(unseen(&app, video), []);
}

/// A writing that stopped is the user's to go on with: *Continue* sends
/// nothing for it.
#[test]
fn a_writing_that_stopped_is_never_gone_on_with() {
    let (h, app, video) = planned();
    *h.filmer.no_browser.lock().unwrap() = true;
    h.answer(page());
    let sent = h.text.requests().len();
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(
        to_the_end(&app, video),
        halted_at(HaltReason::JobFailed, RunStepKind::WriteCustomScenes)
    );
    assert_eq!(h.text.requests().len(), sent + 1);
    *h.filmer.no_browser.lock().unwrap() = false;
    app.continue_run_ahead(video).unwrap();
    let step = StepKind::WriteCustomScenes(1);
    assert_eq!(
        to_the_end(&app, video),
        RunState::Halted(RunHalt::new(HaltReason::Yours { step }))
    );
    assert_eq!(h.text.requests().len(), sent + 1);
}

/// A version in another language takes the page, unseen as it was, and
/// asks about its words.
#[test]
fn a_version_takes_the_page_and_what_nobody_looked_at() {
    let (h, app, video) = planned();
    h.answer(page());
    h.answer(check(true));
    app.start_run_ahead(video, &through_scenes()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    let source = app.scene_plans.scene_plan(video).unwrap().unwrap();
    let version = project(&app);
    let copy = crate::localization::copy_plan(
        &source,
        version.id,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        true,
        SystemTime::now(),
    );
    let of = |plan: &ScenePlan| {
        let page = plan.scenes()[0].custom_scene().unwrap().in_use().cloned();
        page.unwrap()
    };
    assert_eq!(of(&copy).page, of(&source).page);
    assert!(of(&source).clip.is_some() && of(&copy).clip.is_none());
    app.scene_plans.save_scene_plan(&copy).unwrap();
    carry_unseen_scenes(&*app.runs_ahead, &source, &copy).unwrap();
    assert_eq!(unseen(&app, version.id).len(), 1);
    // Each has a state of its own.
    let seen: Vec<UnseenThing> = (unseen(&app, version.id).iter())
        .map(|item| item.thing)
        .collect();
    app.mark_seen(version.id, &seen).unwrap();
    assert_eq!(unseen(&app, video).len(), 1);
}
