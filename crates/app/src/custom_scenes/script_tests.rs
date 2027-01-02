//! The writing of 3D scenes (#736), with a fake model and a fake Blender.

use std::sync::atomic::Ordering;

use bardo_domain::{
    ChangeOf, CodeFinding, CostPurpose, CostRepository, DrawFinish, Job, JobFailureKind, JobKind,
    JobState, Make, Scene, SceneKind, ScenePlanRepository, StoredThreeDScene, ThreeDScene,
    ThreeDState, VideoProjectId, VideoSource,
};
use bardo_media::blender::Failure;
use serde_json::json;

use crate::blender_room::NotReady;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::stages::StageNote;
use crate::testing::arriving::wait_until;
use crate::three_d::tests::pass;
use crate::{
    Bardo, BudgetConsent, CustomOrder, CustomSceneError, SceneWritingView, ThreeDHold,
    ThreeDSceneError, ThreeDSceneView,
};

pub(crate) const SUBJECT: &str = "A satellite unfolds its two panels.";

pub(crate) fn script(mark: &str) -> String {
    format!("import bpy\n# {mark}\nbpy.ops.mesh.primitive_cube_add()")
}

pub(crate) fn written(mark: &str) -> String {
    json!({"cannot": "", "script": script(mark), "cues": [0]}).to_string()
}

pub(crate) fn right() -> String {
    json!({"right": true, "faults": [], "script": "", "cues": []}).to_string()
}

fn wrong(fault: &str, mark: &str) -> String {
    json!({
        "right": false,
        "faults": [{"what": fault}],
        "script": script(mark),
        "cues": [],
    })
    .to_string()
}

/// A long video of three scenes whose first is a written 3D scene, with a
/// Blender that passed its test.
pub(crate) struct Set {
    pub(crate) h: Harness,
    pub(crate) app: Bardo,
    pub(crate) video: VideoProjectId,
}

impl Set {
    pub(crate) fn new() -> Self {
        let h = Harness::new();
        let app = h.start();
        let (video, _) = h.planned_project(&app);
        pass(&h, &app);
        app.set_scene_written(video.id, 0, SUBJECT).unwrap();
        h.text.requests.lock().unwrap().clear();
        Self {
            h,
            app,
            video: video.id,
        }
    }

    /// Whose script came right at once.
    pub(crate) fn with_script(mark: &str) -> Self {
        let set = Self::new();
        set.answers([written(mark), right()]);
        assert_eq!(set.write().state(), JobState::Done);
        set
    }

    pub(crate) fn answers(&self, answers: impl IntoIterator<Item = String>) {
        answers.into_iter().for_each(|answer| self.h.answer(answer));
    }

    fn write(&self) -> Job {
        let job = self
            .app
            .write_three_d_scenes(self.video, BudgetConsent::Ask);
        wait_done(&self.app, job.unwrap())
    }

    fn order(&self, order: CustomOrder) -> Job {
        let job = (self.app).write_three_d_scene(self.video, 0, order, BudgetConsent::Ask);
        wait_done(&self.app, job.unwrap())
    }

    fn change(&self, mark: &str) {
        self.answers([written(mark), right()]);
        let job = self.order(CustomOrder::Change {
            of: ChangeOf::InUse,
            note: "Slower.".into(),
        });
        assert_eq!(job.state(), JobState::Done);
    }

    fn draw(&self) {
        let job = (self.app).draw_three_d_scene(self.video, 0, DrawFinish::Full);
        done(&self.app, job.unwrap());
    }

    pub(crate) fn view(&self) -> ThreeDSceneView {
        let view = self.app.scenes(self.video).unwrap();
        view.three_d.scene(0).unwrap().clone()
    }

    /// What the interface reads of its writing.
    fn writing(&self) -> SceneWritingView {
        let view = self.app.scenes(self.video).unwrap();
        view.three_d.written.scene(0).unwrap().clone()
    }

    fn scene(&self) -> Scene {
        let plan = self.app.scenes(self.video).unwrap().plan.unwrap();
        plan.scenes()[0].clone()
    }

    pub(crate) fn kept(&self) -> ThreeDScene {
        self.scene().three_d_scene().unwrap().clone()
    }

    pub(crate) fn sent(&self) -> usize {
        self.h.text.requests().len()
    }

    /// The scripts Blender got, in order, and whether for a whole clip.
    pub(crate) fn ran(&self) -> Vec<(String, bool)> {
        let asked = self.h.blender.asked.lock().unwrap();
        (asked.iter())
            .filter_map(|asked| Some((asked.script.clone()?, asked.clip)))
            .collect()
    }

    /// Puts the scene through what a package or a backup does to it.
    pub(crate) fn came_from_outside(&self) {
        let mut plan = self.h.db.scene_plan(self.video).unwrap().unwrap();
        let scene = plan.scene_mut(0, std::time::SystemTime::now()).unwrap();
        let kept = scene.three_d_scene_mut().unwrap();
        *kept = kept.clone().from_outside();
        self.h.db.save_three_d_scene(&plan, 0).unwrap();
    }
}

#[test]
fn a_script_right_at_once_is_two_calls_and_waits_for_the_user_to_draw_it() {
    let s = Set::new();
    assert_eq!(s.view().state, ThreeDState::ToWrite);
    assert_eq!(s.view().hold, Some(ThreeDHold::ToWrite));
    let stages = s.app.stages_of(s.video).unwrap();
    assert!(
        (stages.0.iter()).any(|stage| stage.note == StageNote::CustomToWrite(1)),
        "{stages:?}"
    );
    assert!(stages.1.custom.is_some());

    s.answers([written("one"), right()]);
    assert_eq!(s.write().state(), JobState::Done);
    let requests = s.h.text.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].prompt.contains(SUBJECT));
    assert!(requests[1].prompt.contains("# one"));
    assert_eq!(requests[1].images.len(), 3);

    // Three frames, small, and no clip: that takes minutes.
    let asked = s.h.blender.asked.lock().unwrap().pop().unwrap();
    assert_eq!((asked.size, asked.samples), ((1024, 576), 16));
    assert!(asked.told.contains("\"0\":0.0"), "{}", asked.told);
    assert!(s.h.blender.clips().is_empty());
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    let record = s.kept().written().unwrap().record().clone();
    assert_eq!(record.in_use().unwrap().frames.len(), 3);
    let frames = s.app.script_frames(s.video, &s.scene(), ChangeOf::InUse);
    assert_eq!(frames.len(), 3);
    assert_eq!(VideoSource::of(&s.scene()), VideoSource::Missing);
    let paid = s.h.db.project_costs(s.video).unwrap();
    let of_scenes = (paid.iter()).filter(|cost| cost.purpose == CostPurpose::ThreeDScenes);
    assert_eq!(of_scenes.count(), 2);

    s.draw();
    assert_eq!(s.ran(), [(script("one"), true)]);
    assert_eq!(s.view().state, ThreeDState::Ready { quick: false });
    assert!(matches!(
        VideoSource::of(&s.scene()),
        VideoSource::Clip { .. }
    ));
}

/// What Blender says of the script costs a correction and no more than
/// that: three in all, and the scene goes back to what it was.
#[test]
fn a_script_blender_refuses_costs_its_corrections_and_leaves_a_way_on() {
    let s = Set::new();
    s.h.blender.cannot.store(true, Ordering::SeqCst);
    s.answers([written("one"), written("two"), written("three"), right()]);
    assert_eq!(s.write().state(), JobState::Done);
    assert_eq!(s.sent(), 3);
    assert_eq!(s.ran().len(), 3);
    let correction = &s.h.text.requests()[1];
    assert!(correction.images.is_empty());
    assert!(
        correction.prompt.contains("camera"),
        "{}",
        correction.prompt
    );
    let scene = s.scene();
    assert_eq!(scene.kind(), SceneKind::Drawn);
    let attempt = s.kept().written().unwrap().record().attempt().cloned();
    assert!(!attempt.unwrap().faults.is_empty());
}

#[test]
fn a_script_over_the_contract_never_reaches_blender() {
    let s = Set::new();
    let long = json!({"cannot": "", "script": "#".repeat(12_001), "cues": []});
    let unknown = json!({"cannot": "", "script": script("x"), "cues": [999]});
    s.answers([
        long.to_string(),
        unknown.to_string(),
        written("good"),
        right(),
    ]);
    assert_eq!(s.write().state(), JobState::Done);
    assert_eq!(s.ran(), [(script("good"), false)]);
    let record = s.kept().written().unwrap().record().clone();
    assert_eq!(record.in_use().unwrap().corrections, 2);
}

#[test]
fn four_calls_at_most_and_using_it_anyway_is_free() {
    let s = Set::new();
    s.answers([
        written("one"),
        wrong("Fault one.", "two"),
        wrong("Fault two.", "three"),
        wrong("Fault three.", "four"),
        right(),
    ]);
    assert_eq!(s.write().state(), JobState::Done);
    assert_eq!(s.sent(), 4);
    assert_eq!(s.scene().kind(), SceneKind::Drawn);
    let attempt = s.app.script_frames(s.video, &s.scene(), ChangeOf::Attempt);
    assert_eq!(attempt.len(), 3);
    assert!(s.ran().iter().all(|(ran, _)| !ran.contains("four")));

    s.app.use_attempt_script(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    s.draw();
    assert_eq!(s.ran().last(), Some(&(script("three"), true)));
    assert_eq!(s.sent(), 4);
}

/// A Blender that cannot run is not the script's fault: nothing more is
/// paid, and what was is kept.
#[test]
fn a_blender_that_cannot_run_stops_the_writing_and_costs_nothing() {
    let s = Set::new();
    *s.h.blender.fails.lock().unwrap() = Some(Failure::DidNotStart("gone".into()));
    s.answers([written("one")]);
    let job = s.write();
    assert_eq!(
        job.failure().map(|failure| failure.kind),
        Some(JobFailureKind::Blender)
    );
    assert_eq!(s.sent(), 1);
    assert_eq!(s.view().state, ThreeDState::Stopped { has_script: false });
    assert_eq!(s.view().hold, Some(ThreeDHold::Stopped));
    // What the scene's own button shows, less than the whole writing.
    let left = s.writing().estimate.unwrap();
    let whole = Set::new().writing().estimate.unwrap();
    assert!(left.most.total() < whole.most.total());

    *s.h.blender.fails.lock().unwrap() = None;
    s.answers([right()]);
    assert_eq!(s.order(CustomOrder::GoOn).state(), JobState::Done);
    assert_eq!(s.sent(), 2);
    assert_eq!(s.view().state, ThreeDState::ToDraw);
}

#[test]
fn a_scene_at_work_is_said_to_be_written() {
    let s = Set::new();
    assert!(!s.writing().being_written);
    s.answers([written("one"), right()]);
    s.h.blender.hold.store(true, Ordering::SeqCst);
    let job = (s.app).write_three_d_scenes(s.video, BudgetConsent::Ask);
    wait_until("it draws the frames", || {
        !s.h.blender.asked.lock().unwrap().is_empty()
    });
    assert!(s.writing().being_written);
    assert!(s.app.scenes(s.video).unwrap().is_busy());
    s.h.blender.hold.store(false, Ordering::SeqCst);
    done(&s.app, job.unwrap());
    assert!(!s.writing().being_written);
}

#[test]
fn nothing_is_asked_while_no_blender_can_draw() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    app.set_scene_written(video.id, 0, SUBJECT).unwrap();
    let sent = h.text.requests().len();
    assert!(matches!(
        app.write_three_d_scenes(video.id, BudgetConsent::Ask),
        Err(CustomSceneError::NotReady(NotReady::Test))
    ));
    assert_eq!(h.text.requests().len(), sent);
}

/// The free checks tell the model what they saw, and the user what is left.
#[test]
fn frames_of_one_colour_that_never_move_are_said() {
    let s = Set::new();
    s.h.blender.black.store(true, Ordering::SeqCst);
    s.answers([written("one"), right()]);
    s.write();
    let check = &s.h.text.requests()[1].prompt;
    assert!(check.contains("<findings>"), "{check}");
    let record = s.kept().written().unwrap().record().clone();
    let findings = &record.in_use().unwrap().findings;
    assert!(findings.contains(&CodeFinding::Still), "{findings:?}");
}

#[test]
fn a_change_waits_beside_the_clip_in_use_and_can_be_taken_back() {
    let s = Set::with_script("one");
    s.draw();
    let first = s.kept().clip().unwrap().file.clone();
    s.change("two");
    // The writer sees the scene it changes, drawn with the words it waits for.
    let asked = s.h.text.requests()[2].clone();
    assert!(asked.prompt.contains("Slower."));
    assert!(asked.prompt.contains("<cues>"), "{}", asked.prompt);
    assert_eq!(asked.images.len(), 3);
    let of_the_base = {
        let asked = s.h.blender.asked.lock().unwrap();
        asked[asked.len() - 2].told.clone()
    };
    assert!(of_the_base.contains("\"cues\":{\"0\":"), "{of_the_base}");
    assert_eq!(s.view().state, ThreeDState::Review);
    assert_eq!(s.view().hold, None);
    assert_eq!(s.kept().clip().unwrap().file, first);
    let waiting = s.app.script_frames(s.video, &s.scene(), ChangeOf::Waiting);
    assert_eq!(waiting.len(), 3);

    s.app.use_new_script(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    // The former clip is kept until the new one is drawn, and what the
    // scene shows is the new one's frames.
    assert_eq!(s.kept().clip().unwrap().file, first);
    assert_eq!(s.app.three_d_clip_path(s.video, &s.scene()), None);
    let scene = s.scene();
    let shown = s.app.scene_miniature(s.video, &scene).unwrap();
    assert_eq!(shown, (waiting[1].clone(), None));
    s.app.go_back_to_script(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::Review);
    assert_eq!(s.kept().script().unwrap().page, script("one"));
    s.app.use_new_script(s.video, 0).unwrap();
    s.draw();
    assert_eq!(s.ran().last(), Some(&(script("two"), true)));
    assert_ne!(s.kept().clip().unwrap().file, first);
    assert!(matches!(
        s.app.go_back_to_script(s.video, 0),
        Err(ThreeDSceneError::Nothing)
    ));
}

#[test]
fn keeping_the_current_one_drops_the_new_and_its_frames() {
    let s = Set::with_script("one");
    s.draw();
    s.change("two");
    let waiting = s.app.script_frames(s.video, &s.scene(), ChangeOf::Waiting);
    s.app.keep_current_script(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: false });
    for frame in waiting {
        use bardo_domain::ProjectFiles as _;
        let name = frame.file_name().unwrap().to_str().unwrap();
        assert!(s.h.files.read(s.video, name).is_err(), "{name}");
    }
}

/// A script from a package or a backup runs for nobody but the user who
/// asks for its very scene.
#[test]
fn a_script_from_elsewhere_runs_only_when_its_scene_is_drawn() {
    let s = Set::with_script("one");
    s.came_from_outside();
    let ran = s.ran().len();
    assert!(s.view().from_outside);
    assert!(matches!(
        s.app.draw_three_d_scenes(s.video),
        Err(ThreeDSceneError::Nothing)
    ));
    // No model gets it to change, which would run what it answers over it.
    assert!(matches!(
        s.app.write_three_d_scene(
            s.video,
            0,
            CustomOrder::Change {
                of: ChangeOf::InUse,
                note: "Slower.".into(),
            },
            BudgetConsent::Ask
        ),
        Err(CustomSceneError::Nothing)
    ));
    assert_eq!(s.app.scenes(s.video).unwrap().three_d.to_ask(), 1);
    assert_eq!(s.ran().len(), ran);

    s.draw();
    assert_eq!(s.ran().last(), Some(&(script("one"), true)));
    assert!(!s.view().from_outside);
    assert_eq!(s.view().state, ThreeDState::Ready { quick: false });
}

/// A script under a map is not spoken of when the map is drawn, so that is
/// no word on it.
#[test]
fn drawing_a_map_does_not_let_the_script_under_it_run() {
    let s = Set::with_script("one");
    s.came_from_outside();
    let mut plan = s.h.db.scene_plan(s.video).unwrap().unwrap();
    plan.change_three_d(
        0,
        Make::Map,
        |scene| scene.set_make(Make::Map),
        std::time::SystemTime::now(),
    )
    .unwrap();
    s.h.db.save_three_d_scene(&plan, 0).unwrap();
    s.app.let_script_run(s.video, 0).unwrap();
    plan = s.h.db.scene_plan(s.video).unwrap().unwrap();
    plan.change_three_d(
        0,
        Make::Written,
        |scene| scene.set_make(Make::Written),
        std::time::SystemTime::now(),
    )
    .unwrap();
    assert!(
        plan.scenes()[0]
            .three_d_scene()
            .unwrap()
            .waits_for_the_users_draw()
    );
}

/// The render says so of a clip drawn in a hurry, whatever waits beside it.
#[test]
fn a_quick_version_is_one_with_another_script_beside_it() {
    let s = Set::with_script("one");
    let job = (s.app).draw_three_d_scene(s.video, 0, DrawFinish::Quick);
    done(&s.app, job.unwrap());
    let quick = || {
        let plan = s.app.scenes(s.video).unwrap().plan.unwrap();
        s.app.quick_three_d(&plan).unwrap()
    };
    assert_eq!(quick(), [0]);
    s.change("two");
    assert_eq!(s.view().state, ThreeDState::Review);
    assert_eq!(quick(), [0]);
}

/// Writing would wait for the drawing with every other scene held.
#[test]
fn nothing_is_written_while_blender_draws_a_clip() {
    let s = Set::with_script("one");
    s.app.set_scene_written(s.video, 1, SUBJECT).unwrap();
    s.h.blender.hold.store(true, Ordering::SeqCst);
    let job = (s.app)
        .draw_three_d_scene(s.video, 0, DrawFinish::Full)
        .unwrap();
    wait_until("it draws", || !s.h.blender.clips().is_empty());
    assert!(matches!(
        s.app.write_three_d_scenes(s.video, BudgetConsent::Ask),
        Err(CustomSceneError::Drawing)
    ));
    s.h.blender.hold.store(false, Ordering::SeqCst);
    done(&s.app, job);
}

#[test]
fn a_scene_goes_back_to_its_map_when_nothing_was_written_of_it() {
    let s = Set::new();
    s.h.blender.cannot.store(true, Ordering::SeqCst);
    s.app.turn_three_d(s.video, 1, Make::Map).unwrap();
    s.app.set_scene_written(s.video, 1, SUBJECT).unwrap();
    s.app.leave_three_d(s.video, 0).unwrap();
    s.answers([written("one"), written("two"), written("three")]);
    s.write();
    let plan = s.app.scenes(s.video).unwrap().plan.unwrap();
    // It had no map set up: it is drawn, as it was before.
    assert_eq!(plan.scenes()[1].kind(), SceneKind::Drawn);
    assert!(matches!(
        plan.scenes()[1].three_d(),
        Some(StoredThreeDScene::Readable(_))
    ));
    assert!(
        s.app
            .jobs()
            .iter()
            .all(|job| job.kind() != JobKind::Filming)
    );
}
