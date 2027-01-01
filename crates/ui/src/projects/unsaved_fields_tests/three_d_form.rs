//! The form of a 3D scene (issue #735): what is typed stays with its scene,
//! places are marked on its picture, and every part of it has a name.

use bardo_app::bardo_domain::UiLanguage;
use bardo_app::bardo_domain::{
    BasisKind, DeclarationDraft, GeoPoint, Ground, GroundArea, GroundGrid, HitGrid, ImportedModel,
    Make, MapCentre, ModelDeclaration, ModelFacts, ModelFormat, ModelLook, ModelShot, ReliefMap,
    ThreeDScene,
};
use bardo_app::{ThreeDDraft, ThreeDField};
use gpui_kit::Focusable as _;

use super::composed_form::AGAIN;
use super::*;

fn canyon() -> ReliefMap {
    let at = GeoPoint::new(36.1, -112.1).unwrap();
    let name = Some("Grand Canyon".to_owned());
    ReliefMap::around(MapCentre { name, at }, 60)
}

impl Open<'_> {
    /// Makes scene `index` one in 3D, as `change` makes it.
    fn in_3d(&mut self, index: usize, make: Make, change: impl FnOnce(&mut ThreeDScene)) {
        let mut plan = self.db.scene_plan(self.video).unwrap().unwrap();
        plan.change_three_d(index, make, change, SystemTime::now())
            .unwrap();
        self.db.save_three_d_scene(&plan, index).unwrap();
        self.reload();
    }

    fn file(&mut self, name: &str, bytes: &[u8]) -> String {
        let folder = (self.screen).read_with(self.cx, |screen, cx| {
            screen.bardo.read(cx).video_folder(self.video)
        });
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), bytes).unwrap();
        name.to_owned()
    }

    fn three_d(&mut self) -> Option<ThreeDDraft> {
        self.screen.read_with(self.cx, |screen, _| {
            Some(screen.three_d_form.as_ref()?.draft.clone())
        })
    }

    fn type_3d(&mut self, field: ThreeDField, text: &str) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            let input = screen.three_d_form.as_ref().unwrap().inputs[&field].clone();
            input.read(cx).focus_handle(cx).focus(window, cx);
        });
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn change_3d(&mut self, change: impl FnOnce(&mut ThreeDDraft)) {
        self.screen.update(self.cx, |screen, cx| {
            change(&mut screen.three_d_form.as_mut().unwrap().draft);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn mark(&mut self, field: ThreeDField, x: f64, y: f64) {
        self.screen
            .update(self.cx, |screen, cx| screen.mark_at(field, x, y, cx));
        self.cx.run_until_parked();
    }

    fn stored(&self, index: usize) -> ThreeDScene {
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        (plan.scene(index).unwrap().three_d_scene().unwrap()).clone()
    }
}

/// Every way out of the form and back leaves it as typed; *Cancel* and
/// *Save* settle it, and a scene that is something else says what waits.
#[gpui_kit::test]
fn a_3d_scenes_form_stays_with_its_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.in_3d(0, Make::Map, |scene| scene.set_map(canyon()));
    let field = e.scene(0, SceneText::ThreeD);
    e.pick(0);
    let before = e.three_d().expect("the form");
    assert!(!e.shows("three-d-unsaved") && !e.unsaved_at(Stage::Scenes));
    for ends in ["three-d-cancel-0", "three-d-save-0"] {
        e.change_3d(|draft| {
            draft.add_name(Make::Map);
            draft.set_water(true);
        });
        e.type_3d(ThreeDField::Name(0), "Rim");
        e.type_3d(ThreeDField::NameAt(0), "36.2, -112.0");
        e.type_3d(ThreeDField::Metres, "800");
        let typed = e.three_d().unwrap();
        assert_eq!(typed.text(ThreeDField::Name(0)), "Rim");
        let held = |e: &mut Open, after: &str| {
            assert_eq!(e.three_d().as_ref(), Some(&typed), "{after}");
            assert!(e.unsaved_at(Stage::Scenes), "{after}");
            assert!(e.shows("three-d-unsaved"), "{after}");
            assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new(), "{after}");
        };
        held(&mut e, "typed");
        e.pick(1);
        assert_eq!(e.three_d(), None);
        let said = [format!("unsaved-{}", field.code())];
        assert_eq!(e.notices(Stage::Scenes), said);
        e.press_notice("show", field);
        held(&mut e, "shown");
        let other = e.other();
        e.video(other, Stage::Scenes);
        assert_eq!(e.three_d(), None);
        e.video(e.video, Stage::Scenes);
        held(&mut e, "another video");

        // Under another kind it waits, with its texts, and comes back.
        let as_drawn = |e: &mut Open, drawn: bool| {
            let kind = if drawn { "drawn" } else { "3d" };
            let video = e.video.to_string();
            (e.raw)
                .execute(
                    "UPDATE scene SET kind = ?2 WHERE position = 0
                     AND plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
                    [video.as_str(), kind],
                )
                .unwrap();
            e.reload();
        };
        as_drawn(&mut e, true);
        assert_eq!(e.three_d(), None);
        assert_eq!(e.notices(Stage::Scenes), said);
        as_drawn(&mut e, false);
        held(&mut e, "3D again");

        e.click(ends);
        assert!(!e.unsaved_at(Stage::Scenes), "{ends}");
        assert_eq!(e.kept(field), None, "{ends}");
        if ends.contains("cancel") {
            assert_eq!(e.three_d(), Some(before.clone()));
        }
    }
    let map = e.stored(0).map().unwrap().clone();
    assert_eq!(map.names[0].text, "Rim");
    assert_eq!(map.water.unwrap().metres, 800);
}

#[gpui_kit::test]
fn a_3d_form_says_what_it_lacks_only_once_it_is_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.in_3d(0, Make::Map, |_| {});
    e.pick(0);
    // A place picked among those offered fills the field.
    e.type_3d(ThreeDField::Centre, "Evereste");
    let offered = e.three_d().unwrap().offers(ThreeDField::Centre);
    let everest = (offered.into_iter())
        .find(|place| place.name(UiLanguage::EnUs) == "Mount Everest")
        .unwrap();
    e.screen.update(e.cx, |screen, cx| {
        screen.choose_place(ThreeDField::Centre, everest, UiLanguage::EnUs, cx);
    });
    e.cx.run_until_parked();
    let draft = e.three_d().unwrap();
    assert!(draft.at(ThreeDField::Centre).is_some());
    assert!(draft.offers(ThreeDField::Centre).is_empty());
    e.change_3d(|draft| draft.set_text(ThreeDField::Width, "40".into()));
    e.change_3d(|draft| {
        draft.add_name(Make::Map);
    });
    e.click("three-d-save-0");
    assert!(e.unsaved_at(Stage::Scenes), "a name with nothing in it");
    assert!(e.stored(0).map().is_none());
    e.change_3d(|draft| draft.remove_name(Make::Map, 0));
    e.click("three-d-save-0");
    assert!(!e.unsaved_at(Stage::Scenes));
    assert_eq!(e.stored(0).map().unwrap().width_km, 40);
}

#[gpui_kit::test]
fn a_place_is_marked_on_the_map_from_above(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let side = 32;
    let heights = (0..side * side)
        .map(|at| (at % side) as f32 * 40.)
        .collect();
    let grid = GroundGrid::new(side, heights, vec![false; side * side], 0.).unwrap();
    let file = e.file("ground.bin", &grid.to_bytes());
    e.in_3d(0, Make::Map, |scene| {
        scene.set_map(canyon());
        scene.set_ground(Ground {
            file,
            area: GroundArea::of(&canyon()),
            surveys: Vec::new(),
        });
    });
    e.pick(0);
    e.cx.run_until_parked();
    assert!(e.shows("three-d-picture"), "the map from above");
    e.change_3d(|draft| {
        draft.add_name(Make::Map);
        draft.set_route(true);
    });
    e.type_3d(ThreeDField::Name(0), "Rim");
    // With the mouse: the button, then the place on the map.
    e.click("three-d-mark-200");
    e.click("three-d-picture");
    let at = e.three_d().unwrap().at(ThreeDField::NameAt(0)).unwrap();
    assert!((at.latitude() - 36.1).abs() < 0.05, "{at:?}");
    e.mark(ThreeDField::NameAt(0), 0.5, 0.25);
    e.mark(ThreeDField::Stop(0), 0.25, 0.5);
    e.mark(ThreeDField::Stop(1), 0.75, 0.5);
    e.click("three-d-save-0");
    let map = e.stored(0).map().unwrap().clone();
    let centre = map.centre.at;
    assert!(map.names[0].at.latitude() > centre.latitude());
    assert!((map.names[0].at.longitude() - centre.longitude()).abs() < 0.01);
    let route = map.route.unwrap();
    assert!(route.points[0].longitude() < centre.longitude());
    assert!(route.points[1].longitude() > centre.longitude());
}

#[gpui_kit::test]
fn a_name_is_marked_on_the_3d_model(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.in_3d(0, Make::Model, |_| {});
    e.pick(0);
    // With no file, choosing one is all there is to do.
    assert!(e.shows("three-d-choose-model-0") && !e.shows("three-d-save-0"));
    e.screen.update(e.cx, |screen, cx| {
        screen.take_model_file("engine.glb".into(), cx);
    });
    e.cx.run_until_parked();
    assert!(e.shows("three-d-import-0") && e.unsaved_at(Stage::Scenes));
    e.click("three-d-import-cancel-0");
    assert!(!e.unsaved_at(Stage::Scenes));

    let hits = (0..16 * 9)
        // Its last columns are beside the model.
        .map(|at| (at % 16 < 12).then_some([(at % 16) as i16 * 10, 0, 0]))
        .collect();
    let hits = HitGrid::new(16, 9, hits).unwrap().to_json();
    let hits = e.file("hits.json", hits.as_bytes());
    let look = e.file("look.png", b"no picture");
    let declaration = DeclarationDraft {
        basis: BasisKind::MyOwn,
        detail: String::new(),
        credit_line: String::new(),
        notice: String::new(),
        confirmed: true,
    };
    let mut shot = ModelShot::new(ImportedModel {
        file: "engine.glb".into(),
        name: "engine.glb".into(),
        format: ModelFormat::Glb,
        digest: "ab".repeat(32),
        declaration: ModelDeclaration::new(&declaration, 1).unwrap(),
    });
    shot.look = Some(ModelLook {
        file: look,
        hits,
        of: shot.looks(),
        facts: ModelFacts {
            triangles: 6_000_000,
            size_mm: [4, 4, 4],
            distance: 4_000,
        },
    });
    e.in_3d(0, Make::Model, |scene| scene.set_model(shot));
    e.pick(0);
    e.change_3d(|draft| {
        draft.add_name(Make::Model);
    });
    e.type_3d(ThreeDField::Label(0), "Piston");
    // The keyboard alone marks it, in the middle.
    e.click("three-d-mark-400");
    let middle = e.three_d().unwrap().model.unwrap().names[0].at;
    assert!(middle.is_some());
    // A press beside the model moves nothing, and goes on waiting for one.
    e.mark(ThreeDField::Label(0), 0.99, 0.5);
    assert_eq!(e.three_d().unwrap().model.unwrap().names[0].at, middle);
    e.mark(ThreeDField::Label(0), 0.05, 0.5);
    e.click("three-d-save-0");
    let model = e.stored(0).model().unwrap().clone();
    assert_eq!(model.names[0].text, "Piston");
    assert_eq!(model.names[0].at, [0, 0, 0]);
}

#[gpui_kit::test]
fn a_3d_form_of_scenes_planned_again_is_on_no_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.in_3d(0, Make::Map, |scene| scene.set_map(canyon()));
    let field = e.scene(0, SceneText::ThreeD);
    e.pick(0);
    e.type_3d(ThreeDField::Width, "1");
    let video = e.video.to_string();
    for sql in AGAIN {
        e.raw.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        e.raw.execute(sql, [&video]).unwrap();
    }
    e.reload();
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", field.code())]
    );
    let shown = e.three_d().unwrap();
    assert_eq!(shown.text(ThreeDField::Width), "60", "the new scene's own");
    e.press_notice("discard", field);
    assert_eq!(e.kept(field), None);
}
