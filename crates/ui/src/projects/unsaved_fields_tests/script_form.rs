//! What is typed on a written 3D scene (issue #736): what it must show, and
//! a change being asked for. The form is a custom scene's; which kind of
//! code it is of is told by the scene.

use bardo_app::CodeKind;
use bardo_app::bardo_domain::{ChangeOf, StoredThreeDScene};

use super::*;

const SUBJECT: &str = "A door opens.";
const ONE: &str = "import bpy";
const TWO: &str = "import bpy  # two";

fn version(script: &str) -> serde_json::Value {
    serde_json::json!({"contract": 1, "page": script, "slots": {"slots": []}, "shape": "9:16",
        "faces": "", "language": "en-US", "corrections": 0})
}

/// A scene of a script in use, or of a first one that waits.
fn record(in_use: Option<&str>, waiting: Option<&str>) -> serde_json::Value {
    let mut code = serde_json::json!({"format": 1, "subject": SUBJECT, "former": "three_d"});
    for (name, script) in [("in_use", in_use), ("waiting", waiting)] {
        if let Some(script) = script {
            code[name] = version(script);
        }
    }
    serde_json::json!({"format": 1, "make": "written", "former": "drawn",
        "written": {"record": code}})
}

impl Open<'_> {
    /// Makes scene `index` of `kind` with `record` as its 3D scene.
    fn in_script(&mut self, index: usize, kind: &str, record: &serde_json::Value) {
        let record = record.to_string();
        let read = StoredThreeDScene::read(record.clone());
        assert!(read.scene().is_some_and(|scene| scene.written().is_some()));
        let changed = (self.raw)
            .execute(
                "UPDATE scene SET kind = ?3, three_d = ?4 WHERE position = ?2
                 AND plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
                rusqlite::params![
                    self.video.to_string(),
                    i64::try_from(index).unwrap(),
                    kind,
                    record
                ],
            )
            .unwrap();
        assert_eq!(changed, 1);
        self.reload();
    }
}

/// What the scene must show and a change of each version stay as typed
/// through every way out and back, and hold what would be paid without them.
#[gpui_kit::test]
fn what_is_typed_on_a_written_scene_stays_with_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.scene(0, SceneText::ScriptSubject);
    for in_use in [None, Some(ONE)] {
        e.in_script(0, "3d", &record(in_use, None));
        e.pick(0);
        assert!(!e.unsaved_at(Stage::Scenes));
        e.scratch();
        e.say("Agua fria. ");
        assert!(e.said(field).unwrap().contains("Agua fria. "));
        assert!(e.said(field).unwrap().contains(SUBJECT));
        e.stays(0, field, "custom-unsaved");
        let all = |kind| SceneAction::WriteCustom(kind);
        assert_eq!(e.waits(all(CodeKind::Script)), in_use.is_none());
        assert!(!e.waits(all(CodeKind::Page)), "no page is written over it");
        let script = CodeKind::Script;
        assert!(e.waits(SceneAction::CustomChange(script, 0, ChangeOf::InUse)));
        assert!(e.waits(SceneAction::CustomGoOn(script, 0)));
        assert!(!e.waits(SceneAction::CustomGoOn(CodeKind::Page, 0)));
        e.click("custom-cancel-0");
        e.nothing_left(field);
        assert_eq!(e.said(field).as_deref(), Some(SUBJECT));
    }

    e.in_script(0, "3d", &record(Some(ONE), Some(TWO)));
    for (of, script) in [(ChangeOf::InUse, ONE), (ChangeOf::Waiting, TWO)] {
        let change = e.change_named(0, script);
        e.ask(of);
        e.say("Mais devagar");
        e.stays(0, change, "custom-change-unsaved");
        e.click("custom-cancel-change-0");
        e.nothing_left(change);
    }
}

/// Once the scene shows something else, its words wait in a notice and come
/// back with the scene.
#[gpui_kit::test]
fn a_written_scenes_words_wait_while_it_shows_something_else(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.scene(0, SceneText::ScriptSubject);
    e.in_script(0, "3d", &record(None, None));
    e.pick(0);
    e.scratch();
    e.say("Agua. ");
    let typed = e.said(field);
    e.in_script(0, "drawn", &record(None, None));
    let waits = [format!("unsaved-{}", field.code())];
    assert_eq!(e.notices(Stage::Scenes), waits);
    assert!(!e.shows("custom-unsaved") && !e.waits(SceneAction::Redraw(0)));
    e.in_script(0, "3d", &record(None, None));
    assert_eq!(e.said(field), typed);
    assert!(e.shows("custom-unsaved"));
    e.in_script(0, "drawn", &record(None, None));
    e.press_notice("discard", field);
    e.nothing_left(field);
}

/// What a scene says of its state, in every state a script can be in, with
/// the whole panel drawn.
#[gpui_kit::test]
fn a_written_scene_says_where_it_stands(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let mut stopped = record(None, None);
    stopped["written"]["record"]["writing"] =
        serde_json::json!({"subject": SUBJECT, "next": "write"});
    let mut replaced = record(Some(TWO), None);
    replaced["written"]["replaced"] = version(ONE);
    let mut outside = record(Some(ONE), None);
    outside["written"]["record"]["in_use"]["from_outside"] = true.into();
    let states = [
        ("to write", "3d", record(None, None), Some("To write")),
        ("stopped", "3d", stopped.clone(), Some("Stopped")),
        ("to draw", "3d", record(Some(ONE), None), Some("To draw")),
        ("replaced", "3d", replaced, Some("To draw")),
        ("outside", "3d", outside, Some("To draw")),
        ("aside", "drawn", stopped, Some("Stopped writing")),
        (
            "aside new",
            "drawn",
            record(None, Some(ONE)),
            Some("Review writing"),
        ),
        (
            "aside, nothing waits",
            "drawn",
            record(Some(ONE), None),
            None,
        ),
    ];
    for (name, kind, record, says) in states {
        e.in_script(0, kind, &record);
        e.pick(1);
        e.pick(0);
        let said = (e.screen).read_with(e.cx, |screen, cx| {
            (screen.three_d_state_said(0, cx)).map(|state| state.word.to_string())
        });
        assert_eq!(said.as_deref(), says, "{name}");
        assert_eq!(e.shows("three-d-go-back-0"), name == "replaced", "{name}");
    }
}
