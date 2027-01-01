//! 3D scenes from the form to the render, with a Blender and a tile service
//! that are not there.

use std::sync::atomic::Ordering;
use std::time::Duration;

use bardo_domain::{
    BasisKind, Cue, DeclarationDraft, DrawFinish, GeoPoint, Job, JobFailureKind, JobState, Make,
    MapCentre, MapName, Mark, Marks, ModelLight, NarrationRepository, ReliefMap, Scene, SceneKind,
    Stage, SyntheticReason, ThreeDState, VideoProjectId, VideoSource,
};

use super::testing::glb;
use crate::blender_room::NotReady;
use crate::scenes::ReplanLoss;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::stages::{StageNote, StageStatus};
use crate::testing::arriving::wait_until;
use crate::{Bardo, BudgetConsent, ThreeDHold, ThreeDSceneError, ThreeDSceneView, ThreeDWork};

/// A long video of three scenes, with a Blender that passed its test.
struct Set {
    h: Harness,
    app: Bardo,
    video: VideoProjectId,
}

pub(crate) fn pass(h: &Harness, app: &Bardo) {
    h.blender.installed.store(true, Ordering::SeqCst);
    let room = app.blender_room();
    room.look();
    assert!(room.begin_test());
    room.test();
}

fn canyon() -> ReliefMap {
    let at = GeoPoint::new(36.1, -112.1).unwrap();
    let name = Some("Grand Canyon".to_owned());
    ReliefMap::around(MapCentre { name, at }, 60)
}

/// The names over `map`: one of them, there from the start.
fn named(text: &str) -> ReliefMap {
    let mut map = canyon();
    map.names.push(MapName {
        text: text.to_owned(),
        at: map.centre.at,
        cue: None,
        entry: None,
    });
    map
}

impl Set {
    fn new() -> Self {
        let h = Harness::new();
        let app = h.start();
        let (video, _) = h.planned_project(&app);
        pass(&h, &app);
        let video = video.id;
        Self { h, app, video }
    }

    /// Whose first scene is `map`, with its ground.
    fn of_map(map: ReliefMap) -> Self {
        let set = Self::new();
        set.app.set_scene_map(set.video, 0, map).unwrap();
        done(&set.app, set.app.fetch_ground(set.video, 0).unwrap());
        set
    }

    fn view(&self) -> ThreeDSceneView {
        let view = self.app.scenes(self.video).unwrap();
        view.three_d.scene(0).unwrap().clone()
    }

    fn scene(&self) -> Scene {
        let plan = self.app.scenes(self.video).unwrap().plan.unwrap();
        plan.scenes()[0].clone()
    }

    fn draw(&self) -> Job {
        let quick = DrawFinish::Quick;
        let job = self.app.draw_three_d_scene(self.video, 0, quick);
        wait_done(&self.app, job.unwrap())
    }

    fn settled(&self) {
        wait_until("no job is at work", || {
            self.app.jobs().iter().all(|job| !job.state().is_active())
        });
    }

    fn files(&self) -> Vec<String> {
        let scene = self.scene();
        let files = scene.three_d_scene().unwrap().files();
        files.map(str::to_owned).collect()
    }

    fn has(&self, file: &str) -> bool {
        use bardo_domain::ProjectFiles as _;
        self.h.files.read(self.video, file).is_ok()
    }

    fn take_model(&self, basis: BasisKind) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("cube.glb");
        std::fs::write(&path, glb()).unwrap();
        let draft = DeclarationDraft {
            basis,
            detail: "https://example.com/cube".into(),
            credit_line: "Cube by Ana".into(),
            notice: String::new(),
            confirmed: true,
        };
        let import = self.app.model_import(self.video).unwrap();
        let model = import.run(&path, &draft).unwrap();
        self.app.take_scene_model(self.video, 0, model).unwrap();
        self.settled();
    }
}

#[test]
fn a_map_goes_from_its_form_to_its_clip_and_nothing_starts_by_itself() {
    let s = Set::new();
    let jobs = s.app.jobs().len();
    s.app.turn_three_d(s.video, 0, Make::Map).unwrap();
    assert_eq!(s.scene().kind(), SceneKind::ThreeD);
    assert_eq!(s.view().state, ThreeDState::ToSetUp);
    s.app.set_scene_map(s.video, 0, canyon()).unwrap();
    assert_eq!(s.view().hold, Some(ThreeDHold::ToSetUp));
    assert!(matches!(
        s.app.draw_three_d_scene(s.video, 0, DrawFinish::Full),
        Err(ThreeDSceneError::Nothing)
    ));
    assert_eq!(s.app.jobs().len(), jobs, "nothing was started");
    assert!(s.h.tiles.asked.lock().unwrap().is_empty());

    done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    let asked = s.h.tiles.asked.lock().unwrap().len();
    assert!((1..=40).contains(&asked), "{asked} tiles");
    let view = s.view();
    assert_eq!(view.state, ThreeDState::ToDraw);
    // The test's 0.1 s a frame, as a map takes it.
    let frames = bardo_domain::drawn_frames(s.scene().duration());
    assert_eq!(view.full, Some(Duration::from_millis(1_800) * frames));
    assert!(view.quick < view.full);
    assert!(s.h.blender.asked.lock().unwrap().is_empty());

    assert_eq!(s.draw().state(), JobState::Done);
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });
    let clip = s.scene().three_d().unwrap().clip().unwrap().clone();
    assert!(matches!(
        VideoSource::of(&s.scene()),
        VideoSource::Clip { ref file, .. } if *file == clip.file
    ));
    // What the last one took says what the next will.
    assert_eq!(s.view().quick, Some(Duration::from_secs(2) * frames));
    // And it is never animated, drawn by a model or a picture to look at.
    assert_eq!(s.app.scenes(s.video).unwrap().missing_images(), 2);
}

#[test]
fn a_map_is_drawn_again_with_no_network_and_keeps_whom_it_credits() {
    let s = Set::new();
    *s.h.tiles.surveys.lock().unwrap() = Some("srtm".into());
    s.app.set_scene_map(s.video, 0, canyon()).unwrap();
    done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    s.h.tiles.offline.store(true, Ordering::SeqCst);
    let asked = s.h.tiles.asked.lock().unwrap().len();
    s.draw();
    // Another camera is the same ground.
    let mut map = canyon();
    map.camera = bardo_domain::MapCamera::Orbit;
    s.app.set_scene_map(s.video, 0, map).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    s.draw();
    assert_eq!(s.h.tiles.asked.lock().unwrap().len(), asked);

    let video = s.app.themes.project(s.video).unwrap().unwrap();
    let clip = s.scene().three_d().unwrap().clip().unwrap().file.clone();
    let source = s.app.attribution_source(&video).unwrap();
    let credits = source.of(&[clip]).credits;
    assert_eq!(credits.len(), 1, "{credits:?}");

    // Another place asks for its own ground, and the old one goes.
    let old = s.files();
    let mut map = canyon();
    map.centre.at = GeoPoint::new(-22.9, -43.2).unwrap();
    s.app.set_scene_map(s.video, 0, map).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToSetUp);
    s.h.tiles.offline.store(false, Ordering::SeqCst);
    done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    s.draw();
    let now = s.files();
    for file in old {
        assert_eq!(s.has(&file), now.contains(&file), "{file}");
    }
}

#[test]
fn what_is_no_tile_is_refused_and_leaves_the_map_to_set_up() {
    let s = Set::new();
    s.app.set_scene_map(s.video, 0, canyon()).unwrap();
    s.h.tiles.broken.store(true, Ordering::SeqCst);
    let job = wait_done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    let failure = job.failure().unwrap();
    assert_eq!(failure.kind, JobFailureKind::DownloadRefused);
    assert_eq!(s.view().state, ThreeDState::ToSetUp);
    assert!(s.h.blender.asked.lock().unwrap().is_empty());
}

#[test]
fn a_name_is_written_again_with_no_blender() {
    let s = Set::of_map(named("The canyon"));
    s.draw();
    assert_eq!(s.h.blender.clips().len(), 1);
    let before = s.scene().three_d().unwrap().clip().unwrap().clone();

    s.app
        .set_scene_map(s.video, 0, named("The great canyon"))
        .unwrap();
    s.settled();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });
    let after = s.scene().three_d().unwrap().clip().unwrap().clone();
    assert_ne!(before.file, after.file);
    assert!(!s.has(&before.file) || s.files().contains(&before.file));
    assert_eq!(s.h.blender.clips().len(), 1, "Blender drew nothing again");
}

#[test]
fn another_narration_never_moves_a_name_to_another_word() {
    let mut map = named("The canyon");
    let s = Set::new();
    let narration = s.h.db.narration(s.video).unwrap();
    let words = crate::composed_scenes::scene_words(narration.as_ref(), &s.scene());
    map.names[0].cue = Cue::on(&words, 1);
    let mut wrong = map.clone();
    wrong.names[0].cue = Some(Cue {
        at: 1,
        word: "nenhuma".into(),
    });
    s.app.set_scene_map(s.video, 0, wrong).unwrap();
    done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    assert_eq!(s.view().hold, Some(ThreeDHold::WordsChanged));
    assert!(matches!(
        s.app.draw_three_d_scene(s.video, 0, DrawFinish::Full),
        Err(ThreeDSceneError::Nothing)
    ));
    s.app.use_three_d_words(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    let scene = s.scene();
    let used = scene.three_d_scene().unwrap().map().unwrap();
    assert_eq!(used.names[0].cue, map.names[0].cue);
}

#[test]
fn the_form_back_or_keeping_the_clip_draws_nothing_again() {
    let s = Set::of_map(canyon());
    s.draw();
    let mut higher = canyon();
    higher.height += 1;
    s.app.set_scene_map(s.video, 0, higher.clone()).unwrap();
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    s.app.set_scene_map(s.video, 0, canyon()).unwrap();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });

    s.app.set_scene_map(s.video, 0, higher).unwrap();
    s.app.keep_three_d_clip(s.video, 0).unwrap();
    s.settled();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });
    assert_eq!(s.h.blender.clips().len(), 1);
}

#[test]
fn a_drawing_says_its_frame_stops_when_told_and_when_its_scene_moved_on() {
    let s = Set::of_map(canyon());
    s.h.blender.hold.store(true, Ordering::SeqCst);
    let job = (s.app)
        .draw_three_d_scene(s.video, 0, DrawFinish::Full)
        .unwrap();
    wait_until("Blender is at it", || !s.h.blender.clips().is_empty());
    let ThreeDWork::Draws { at, of, left } = s.view().work.unwrap() else {
        panic!("it draws: {:?}", s.view().work);
    };
    assert_eq!((at, left), (0, s.view().full));
    assert_eq!(of, bardo_domain::drawn_frames(s.scene().duration()));
    assert!(matches!(
        s.app.draw_three_d_scene(s.video, 0, DrawFinish::Quick),
        Err(ThreeDSceneError::AtWork)
    ));
    assert!(matches!(
        s.app.draw_three_d_scenes(s.video),
        Err(ThreeDSceneError::Nothing)
    ));
    s.app.cancel_job(job).unwrap();
    assert_eq!(wait_done(&s.app, job).state(), JobState::Cancelled);
    assert_eq!(s.view().state, ThreeDState::ToDraw);

    // Changed while it is drawn: what came of it is there to look at, and
    // to keep, and the scene waits for what it is now.
    let job = (s.app)
        .draw_three_d_scene(s.video, 0, DrawFinish::Full)
        .unwrap();
    wait_until("Blender is at it", || s.h.blender.clips().len() == 2);
    let mut higher = canyon();
    higher.height += 1;
    s.app.set_scene_map(s.video, 0, higher).unwrap();
    s.h.blender.hold.store(false, Ordering::SeqCst);
    done(&s.app, job);
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    s.app.keep_three_d_clip(s.video, 0).unwrap();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: false });
}

#[test]
fn a_scene_blender_cannot_draw_says_so_and_waits_for_the_user() {
    let s = Set::of_map(canyon());
    s.h.blender.cannot.store(true, Ordering::SeqCst);
    let job = s.draw();
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::NotDrawn);
    assert_eq!(s.view().hold, Some(ThreeDHold::NotDrawn));
    assert!(s.view().not_drawn.is_some());
    // *Draw 3D scenes* tries it again with the others, for free.
    assert_eq!(s.app.scenes(s.video).unwrap().three_d.to_draw, [0]);
    s.h.blender.cannot.store(false, Ordering::SeqCst);
    assert_eq!(s.draw().state(), JobState::Done);
    assert_eq!(s.view().not_drawn, None);
}

#[test]
fn a_map_holds_the_render_and_the_stage_until_it_has_a_clip() {
    let s = Set::of_map(canyon());
    let view = s.app.scenes(s.video).unwrap();
    assert_eq!(view.three_d.to_draw, [0]);
    assert_eq!(view.three_d.time, s.view().full);
    assert_eq!(s.app.three_d_holds(s.video).unwrap().all(), 1);
    s.draw();
    assert_eq!(s.app.three_d_holds(s.video).unwrap().all(), 0);

    // It plays and needs no Blender to.
    s.h.blender.installed.store(false, Ordering::SeqCst);
    s.app.blender_room().look();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });
    assert_eq!(s.app.three_d_holds(s.video).unwrap().all(), 0);
    // One that waits for a Blender that is gone leaves as it came.
    let mut higher = canyon();
    higher.height += 1;
    s.app.set_scene_map(s.video, 0, higher).unwrap();
    assert!(matches!(
        s.app.draw_three_d_scene(s.video, 0, DrawFinish::Full),
        Err(ThreeDSceneError::NotReady(NotReady::Test))
    ));
    s.app.leave_three_d(s.video, 0).unwrap();
    assert_eq!(s.scene().kind(), SceneKind::Drawn);
    assert_eq!(s.app.three_d_holds(s.video).unwrap().all(), 0);
}

#[test]
fn only_settings_speaks_of_3d_until_a_blender_passed() {
    let h = Harness::new();
    let mut app = h.start();
    let (video, _) = h.planned_project(&app);
    // The steps of the Scenes tour that speak of it.
    fn of_3d(app: &mut Bardo) -> usize {
        let place = crate::navigation::Destination::Videos;
        app.start_tour(bardo_domain::TourId::Scenes, place, false)
            .unwrap();
        let mut told = 0;
        while let Some(step) = app.tour_step(false) {
            told += usize::from(step.more == Some(crate::i18n::Text::TourScenesThreeD));
            app.tour_next();
        }
        told
    }
    assert!(!app.scenes(video.id).unwrap().three_d.offered);
    assert_eq!(of_3d(&mut app), 0);
    pass(&h, &app);
    // What a passed test solves, and what it does not.
    assert!(app.is_over(crate::i18n::Text::ThreeDNeedsTest));
    assert!(!app.is_over(crate::i18n::Text::ThreeDNotDrawnBlender));
    assert!(app.scenes(video.id).unwrap().three_d.offered);
    assert_eq!(of_3d(&mut app), 1);
}

#[test]
fn a_3d_model_is_looked_at_by_itself_and_drawn_when_asked() {
    let s = Set::new();
    s.take_model(BasisKind::Permission);
    // It was looked at, which takes seconds, and drawn by nobody.
    let asked = s.h.blender.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].clip);
    assert_eq!(s.view().state, ThreeDState::ToDraw);
    let scene = s.scene();
    let shot = scene.three_d_scene().unwrap().model().unwrap().clone();
    let look = shot.look.as_ref().unwrap();
    assert_eq!(look.facts.triangles, 12);
    assert!(s.app.model_look_path(s.video, &scene).is_some());
    let hits = s.app.model_hits(s.video, &scene).unwrap();
    assert!(hits.at(0.5, 0.5).is_some());

    // Another light is another picture.
    let mut lit = shot;
    lit.light = (ModelLight::ALL.into_iter())
        .find(|light| *light != lit.light)
        .unwrap();
    s.app.set_scene_model(s.video, 0, lit).unwrap();
    s.settled();
    assert_eq!(s.h.blender.asked.lock().unwrap().len(), 2);

    s.draw();
    assert_eq!(s.view().state, ThreeDState::Ready { quick: true });
    let clip = s.scene().three_d().unwrap().clip().unwrap().file.clone();
    let video = s.app.themes.project(s.video).unwrap().unwrap();
    let source = s.app.attribution_source(&video).unwrap();
    assert_eq!(source.of(&[clip]).credits.len(), 1);
    let plan = s.app.scenes(s.video).unwrap().plan.unwrap();
    let shown = bardo_domain::ThreeDShown::of_plan(&plan);
    assert_eq!(bardo_domain::reused_models(&shown).count(), 1);
}

#[test]
fn a_3d_model_turns_the_disclosure_on_and_a_map_does_not() {
    let reasons = |s: &Set| {
        let marks = Marks::of(&[Mark::Fact]);
        s.app.start_dossier(s.video, marks).unwrap();
        let video = s.app.themes.project(s.video).unwrap().unwrap();
        let view = s.app.editor_view(s.video).unwrap();
        let plan = s.app.scenes(s.video).unwrap().plan;
        let timeline = view.timeline.clone().unwrap();
        (s.app.synthetic_reasons_of(&video, &timeline, plan.as_ref())).unwrap()
    };
    let map = Set::of_map(canyon());
    map.draw();
    assert!(!reasons(&map).contains(&SyntheticReason::ThreeDModel));
    let model = Set::new();
    model.take_model(BasisKind::MyOwn);
    model.draw();
    assert!(reasons(&model).contains(&SyntheticReason::ThreeDModel));
}

#[test]
fn planning_again_says_what_it_takes_away() {
    let s = Set::of_map(canyon());
    s.draw();
    let files = s.files();
    assert!(files.len() >= 2);
    let plan = s.app.scenes(s.video).unwrap().plan.unwrap();
    let loss = ReplanLoss::of(&plan);
    assert_eq!(loss.three_d, 1);
}

/// What the Scenes stage says of it, step by step.
#[test]
fn the_stage_asks_to_set_a_map_up_and_then_to_draw_it() {
    let s = Set::new();
    let note = || {
        let (stages, _) = s.app.stages_of(s.video).unwrap();
        let of = |status: &&StageStatus| status.stage == Stage::Scenes;
        stages.iter().find(of).unwrap().note
    };
    s.app.set_scene_map(s.video, 0, canyon()).unwrap();
    // The two others have nothing left to draw.
    let job = (s.app).generate_scene_images(s.video, BudgetConsent::Ask);
    done(&s.app, job.unwrap());
    assert_eq!(note(), StageNote::ThreeDToSetUp(1));
    done(&s.app, s.app.fetch_ground(s.video, 0).unwrap());
    assert_eq!(note(), StageNote::ThreeDToDraw(1));
    s.draw();
    assert_ne!(note(), StageNote::ThreeDToDraw(1));
}
