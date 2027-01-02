//! What is typed on a custom scene (issue #958): what it must show, and a
//! change being asked for, each back in its field and in no other.

use bardo_app::bardo_domain::{ChangeOf, JobId, ScenesForm, UiStyle};
use bardo_app::{ChangeSent, ChangeWent, ClipsAsked, CodeKind, DraftField, SpendEstimate, Text};

use super::composed_form::AGAIN;
use super::*;

const SUBJECT: &str = "A crank turns a piston.";

/// What a scene written once keeps, or twice with `waiting`.
fn record(in_use: Option<&str>, waiting: Option<&str>) -> String {
    let page = |page: &str| {
        format!(
            r#"{{"page":"{page}","contract":1,"shape":"9:16","faces":"modern","language":"en-US",
                "slots":{{"slots":[]}},"writer":null,"checker":null}}"#
        )
    };
    let mut record = format!(r#"{{"format":1,"subject":"{SUBJECT}","former":"drawn""#);
    for (name, version) in [("in_use", in_use), ("waiting", waiting)] {
        if let Some(version) = version {
            record.push_str(&format!(r#","{name}":{}"#, page(version)));
        }
    }
    record + "}"
}

impl Open<'_> {
    /// Makes scene `index` of `kind` with `record` as its custom scene.
    fn custom(&mut self, index: usize, kind: &str, record: &str) {
        let video = self.video.to_string();
        let changed = (self.raw)
            .execute(
                "UPDATE scene SET kind = ?3, custom = ?4 WHERE position = ?2
                 AND plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
                rusqlite::params![video, i64::try_from(index).unwrap(), kind, record],
            )
            .unwrap();
        assert_eq!(changed, 1);
        self.reload();
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        assert!(plan.scene(index).unwrap().custom_scene().is_some());
    }

    /// Picks *Custom* for scene `index`, which never was one.
    fn describe(&mut self, index: usize) {
        self.pick(index);
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.open_new_custom_form(index, window, cx);
        });
        self.cx.run_until_parked();
    }

    pub(super) fn ask(&mut self, of: ChangeOf) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.ask_change(of, window, cx)
        });
        self.cx.run_until_parked();
    }

    pub(super) fn scratch(&mut self) {
        self.screen
            .update_in(self.cx, |screen, window, cx| screen.rewrite(window, cx));
        self.cx.run_until_parked();
    }

    /// Types with the keyboard, in the field just opened.
    pub(super) fn say(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    /// What the form on screen holds for `field`.
    pub(super) fn said(&mut self, field: TypedText) -> Option<String> {
        self.screen.read_with(self.cx, |screen, cx| {
            let fields = screen.custom_fields(cx);
            let field = fields.into_iter().find(|(of, ..)| *of == field);
            field.map(|(_, typed, _)| typed)
        })
    }

    pub(super) fn change_named(&mut self, index: usize, page: &str) -> TypedText {
        self.scene(index, SceneText::Change(Said::of(page)))
    }

    pub(super) fn press_notice(&mut self, button: &str, field: TypedText) {
        let button = format!("{button}-{}", field.code());
        if !self.shows(&button) {
            self.click("attention-see-all");
        }
        self.click(&button);
    }

    fn subject_saved(&self, index: usize) -> Option<String> {
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        let custom = plan.scene(index).unwrap().custom_scene()?;
        Some(custom.subject().to_owned())
    }

    /// Every way out of the form of scene `index` and back leaves `field` as
    /// typed, marked by `chip`.
    pub(super) fn stays(&mut self, index: usize, field: TypedText, chip: &str) {
        let typed = self.said(field).expect("its field");
        let held = |e: &mut Self, after: &str| {
            assert_eq!(e.said(field).as_ref(), Some(&typed), "{field:?} {after}");
            assert!(e.shows(chip), "{field:?} {after}");
            assert!(e.unsaved_at(Stage::Scenes), "{field:?} {after}");
            assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new(), "{after}");
        };
        held(self, "typed");
        self.pick(index + 1);
        assert_eq!(self.said(field), None);
        let away = [format!("unsaved-{}", field.code())];
        assert_eq!(self.notices(Stage::Scenes), away);
        self.pick(index);
        held(self, "another scene");
        self.pick(index + 1);
        self.press_notice("show", field);
        held(self, "shown");

        let other = self.other();
        self.video(other, Stage::Scenes);
        assert_eq!(self.said(field), None);
        assert!(!self.unsaved_at(Stage::Scenes));
        self.video(self.video, Stage::Scenes);
        held(self, "another video");

        self.another_bardo_project();
        self.video(self.video, Stage::Scenes);
        held(self, "another project");

        let first = self.screen.clone();
        self.reopened(Stage::Scenes);
        assert_eq!(self.said(field).as_ref(), Some(&typed), "opened again");
        assert!(self.unsaved_at(Stage::Scenes));
        self.screen = first;
    }

    pub(super) fn nothing_left(&mut self, field: TypedText) {
        assert_eq!(self.kept(field), None, "{field:?}");
        assert!(!self.unsaved_at(Stage::Scenes), "{field:?}");
        assert_eq!(self.notices(Stage::Scenes), Vec::<String>::new());
    }
}

/// What a scene must show, for one that is not custom yet: *Cancel* drops
/// it, *Save for later* keeps it.
#[gpui_kit::test]
fn what_a_new_custom_scene_must_show_stays_with_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.scene(0, SceneText::Subject);
    for ends in ["custom-cancel-0", "custom-later-0"] {
        e.describe(0);
        assert!(!e.shows("custom-unsaved") && !e.unsaved_at(Stage::Scenes));
        e.say("Um pistao sobe");
        e.stays(0, field, "custom-unsaved");
        // A picture for it would be paid for nothing meanwhile.
        assert!(e.waits(SceneAction::Redraw(0)) && !e.waits(SceneAction::Redraw(1)));
        assert!(e.waits(SceneAction::Animate(0)));
        e.click(ends);
        e.nothing_left(field);
        e.pick(1);
        e.pick(0);
        assert!(!e.shows("custom-unsaved"));
    }
    assert_eq!(e.subject_saved(0).as_deref(), Some("Um pistao sobe"));
    assert_eq!(e.said(field).as_deref(), Some("Um pistao sobe"));
}

/// The same for one that waits to be written, and for one written from
/// scratch, whose field is open again on the words typed.
#[gpui_kit::test]
fn what_a_custom_scene_must_show_stays_with_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.scene(0, SceneText::Subject);
    for in_use in [None, Some("<p>1</p>")] {
        e.custom(0, "custom", &record(in_use, None));
        e.pick(0);
        assert!(!e.unsaved_at(Stage::Scenes));
        if in_use.is_some() {
            // Opened and left as it was: nothing to keep.
            e.scratch();
            e.pick(1);
            e.pick(0);
            assert!(!e.shows("custom-cancel-0"));
        }
        e.scratch();
        e.say("Agua fria. ");
        assert!(e.said(field).unwrap().contains("Agua fria. "));
        assert!(e.said(field).unwrap().contains(SUBJECT));
        e.stays(0, field, "custom-unsaved");
        assert_eq!(
            e.waits(SceneAction::WriteCustom(CodeKind::Page)),
            in_use.is_none()
        );
        assert!(e.waits(SceneAction::CustomChange(
            CodeKind::Page,
            0,
            ChangeOf::InUse
        )));
        assert!(e.waits(SceneAction::CustomGoOn(CodeKind::Page, 0)));
        e.click("custom-cancel-0");
        e.nothing_left(field);
        assert_eq!(e.said(field).as_deref(), Some(SUBJECT));
        assert!(!e.waits(SceneAction::WriteCustom(CodeKind::Page)));
        assert_eq!(e.subject_saved(0).as_deref(), Some(SUBJECT));
    }
}

/// A change follows its version when that one is put in use, goes with the
/// job once sent, and is said when its version is gone.
#[gpui_kit::test]
fn a_change_stays_with_its_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.custom(0, "custom", &record(Some("<p>1</p>"), Some("<p>2</p>")));
    e.pick(0);
    let [used, new] = ["<p>1</p>", "<p>2</p>"].map(|page| e.change_named(0, page));
    e.ask(ChangeOf::Waiting);
    assert!(!e.shows("custom-change-unsaved") && !e.unsaved_at(Stage::Scenes));
    e.say("Mais devagar");
    e.stays(0, new, "custom-change-unsaved");
    // Asked again of the same version: nothing is typed over.
    e.ask(ChangeOf::Waiting);
    assert_eq!(e.said(new).as_deref(), Some("Mais devagar"));

    // A change of the other version, and the subject, stand beside it.
    e.ask(ChangeOf::InUse);
    assert_eq!(e.said(used).as_deref(), Some(""));
    e.say("Maior");
    assert_eq!(e.said(used).as_deref(), Some("Maior"));
    e.scratch();
    e.say("Agua. ");
    let subject = e.scene(0, SceneText::Subject);
    let mut away = e.notices(Stage::Scenes);
    away.sort();
    let mut both = [used, new].map(|field| format!("unsaved-{}", field.code()));
    both.sort();
    assert_eq!(away, both);
    e.press_notice("show", used);
    assert_eq!(e.said(used).as_deref(), Some("Maior"));
    assert!(e.waits(SceneAction::CustomChange(
        CodeKind::Page,
        0,
        ChangeOf::InUse
    )));
    e.click("custom-cancel-change-0");
    assert_eq!(e.kept(used), None);
    assert!(e.kept(new).is_some() && e.kept(subject).is_some());
    e.press_notice("show", subject);
    assert!(e.shows("custom-unsaved"));
    e.click("custom-cancel-0");
    assert_eq!(e.kept(subject), None);
    assert_eq!(e.said(new).as_deref(), Some("Mais devagar"));

    // *Use new*.
    e.custom(0, "custom", &record(Some("<p>2</p>"), None));
    assert_eq!(e.said(new).as_deref(), Some("Mais devagar"));
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    e.screen.read_with(e.cx, |screen, cx| {
        let asked = |of| screen.change_asked((CodeKind::Page, 0), of, cx);
        assert_eq!(asked(ChangeOf::InUse).as_deref(), Some("Mais devagar"));
        assert_eq!(asked(ChangeOf::Waiting), None);
    });

    // Another version took its place.
    e.custom(0, "custom", &record(Some("<p>3</p>"), None));
    let gone = [format!("unsaved-{}", new.code())];
    for after in ["gone", "opened again"] {
        assert_eq!(e.said(new), None, "{after}");
        assert_eq!(e.notices(Stage::Scenes), gone, "{after}");
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(0);
    }
    e.press_notice("copy", new);
    let copied = e.cx.read_from_clipboard().unwrap().text().unwrap();
    assert_eq!(copied, "Mais devagar");
    e.press_notice("discard", new);
    e.nothing_left(new);
}

impl Open<'_> {
    /// The job `job` writes the change `note` of scene 0, and this is what
    /// came of it. Loading the scenes again forgets it.
    fn went(&mut self, job: JobId, note: &str, went: ChangeWent) {
        self.screen.update(self.cx, |screen, cx| {
            let custom = &mut screen.scenes.as_mut().unwrap().custom;
            custom.scenes[0].as_mut().unwrap().being_written = went == ChangeWent::Waiting;
            custom.change_sent = Some(ChangeSent {
                job,
                scene: 0,
                note: note.to_owned(),
                went,
            });
            screen.settle_change_sent(cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn sent(&mut self, of: ChangeOf) {
        self.screen.update(self.cx, |screen, cx| {
            screen.custom_change_sent((CodeKind::Page, 0), of, cx)
        });
    }
}

/// A change sent is not said as unsaved while its job comes to it, is back
/// in its field when the job stops before that, and goes once the scene has
/// it. The same words typed after that are another change.
#[gpui_kit::test]
fn a_change_sent_is_lost_only_to_its_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.custom(0, "custom", &record(Some("<p>1</p>"), None));
    e.pick(0);
    let field = e.change_named(0, "<p>1</p>");
    let [first, second] = [JobId::new(), JobId::new()];
    e.ask(ChangeOf::InUse);
    e.say("Maior");
    e.sent(ChangeOf::InUse);
    e.went(first, "Maior", ChangeWent::Waiting);
    assert!(!e.unsaved_at(Stage::Scenes) && !e.shows("custom-change-unsaved"));
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    let sent = e.scene(0, SceneText::ChangeSent(Said::of("<p>1</p>")));
    assert!(e.kept(field).is_none() && e.kept(sent).is_some());

    e.went(first, "Maior", ChangeWent::Unused);
    assert_eq!(e.said(field).as_deref(), Some("Maior"));
    assert!(e.shows("custom-change-unsaved") && e.unsaved_at(Stage::Scenes));

    // Another change typed while the scene is written says where it is,
    // with nothing to show yet.
    e.went(second, "Menor", ChangeWent::Waiting);
    let away = format!("unsaved-{}", field.code());
    assert_eq!(e.notices(Stage::Scenes), [away]);
    assert!(!e.shows("custom-change-unsaved"));
    assert!(!e.shows(&format!("show-{}", field.code())));
    e.went(second, "Menor", ChangeWent::Used);
    assert_eq!(e.said(field).as_deref(), Some("Maior"));

    // Sent again and used: gone, and the same words typed again are not,
    // with that job still the last one.
    e.sent(ChangeOf::InUse);
    e.went(first, "Maior", ChangeWent::Used);
    e.screen.update(e.cx, |screen, cx| screen.keep_unsaved(cx));
    e.nothing_left(field);
    assert_eq!((e.said(field), e.kept(sent)), (None, None));
    e.ask(ChangeOf::InUse);
    e.say("Maior");
    e.screen.update(e.cx, |screen, cx| screen.keep_unsaved(cx));
    e.went(first, "Maior", ChangeWent::Used);
    e.stays(0, field, "custom-change-unsaved");

    // The same words for two versions: one is sent, and the other stays.
    e.custom(0, "custom", &record(Some("<p>1</p>"), Some("<p>2</p>")));
    let new = e.change_named(0, "<p>2</p>");
    e.ask(ChangeOf::Waiting);
    e.say("Maior");
    e.sent(ChangeOf::Waiting);
    e.went(second, "Maior", ChangeWent::Used);
    e.screen.update(e.cx, |screen, cx| screen.keep_unsaved(cx));
    assert!(e.kept(field).is_some() && e.kept(new).is_none());

    // The job is not there to say: the words come back.
    e.ask(ChangeOf::Waiting);
    e.say("Menor");
    e.sent(ChangeOf::Waiting);
    e.reload();
    e.screen.update(e.cx, |screen, cx| screen.keep_unsaved(cx));
    assert!(e.kept(new).is_some());
}

/// The field of a change says which version it is of, when there are more.
#[gpui_kit::test]
fn a_change_says_its_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let named = |e: &mut Open<'_>, of| {
        e.ask(of);
        e.screen.read_with(e.cx, |screen, _| screen.change_says())
    };
    e.custom(0, "custom", &record(Some("<p>1</p>"), None));
    e.pick(0);
    assert_eq!(named(&mut e, ChangeOf::InUse), None);
    e.custom(0, "custom", &record(Some("<p>1</p>"), Some("<p>2</p>")));
    let [used, new] = [Text::SceneCurrentImage, Text::SceneNewImage];
    assert_eq!(named(&mut e, ChangeOf::InUse), Some(used));
    assert_eq!(named(&mut e, ChangeOf::Waiting), Some(new));
}

/// A page is written over an attempt only once the change typed for it is
/// sent or dropped.
#[gpui_kit::test]
fn writing_all_waits_for_a_change_of_an_attempt(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let waiting = record(None, Some("<p>2</p>"));
    e.custom(0, "custom", &waiting);
    e.pick(0);
    e.ask(ChangeOf::Waiting);
    e.say("Maior");
    let waits = |e: &mut Open<'_>, to_write: Vec<usize>| {
        e.screen.update(e.cx, |screen, _| {
            screen.scenes.as_mut().unwrap().custom.to_write = to_write;
        });
        e.waits(SceneAction::WriteCustom(CodeKind::Page))
    };
    assert!(waits(&mut e, vec![0]) && !waits(&mut e, vec![1]));
}

/// A question to pay for a change goes when what it is of may be another
/// version, and a job of one scene closes no field of another.
#[gpui_kit::test]
fn a_question_and_a_job_are_of_their_own_change_and_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.custom(0, "custom", &record(Some("<p>1</p>"), Some("<p>2</p>")));
    e.pick(0);
    e.screen.update_in(e.cx, |screen, window, cx| {
        let estimate = SpendEstimate {
            providers: Vec::new(),
            ..Default::default()
        };
        screen.scenes_ask = Some((
            SceneAction::CustomChange(CodeKind::Page, 0, ChangeOf::InUse),
            estimate,
        ));
        screen.custom_action(window, cx, |bardo, id| bardo.use_new_page(id, 0));
        assert!(screen.scenes_ask.is_none());
    });
    e.cx.run_until_parked();
    e.scratch();
    e.say("Agua. ");
    e.screen
        .update(e.cx, |screen, _| screen.custom_write_started(1));
    e.cx.run_until_parked();
    assert!(e.shows("custom-unsaved"));
}

/// Scenes planned again: neither text is on a new scene, and each is said.
#[gpui_kit::test]
fn a_custom_scenes_texts_go_to_no_scene_planned_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.custom(0, "custom", &record(Some("<p>1</p>"), None));
    e.pick(0);
    let (subject, change) = (
        e.scene(0, SceneText::Subject),
        e.change_named(0, "<p>1</p>"),
    );
    e.scratch();
    e.say("Agua. ");
    e.ask(ChangeOf::InUse);
    e.say("Maior");
    let video = e.video.to_string();
    for sql in AGAIN {
        e.raw.execute(sql, [&video]).unwrap();
    }
    e.reload();
    let mut left = [subject, change].map(|field| format!("unsaved-{}", field.code()));
    left.sort();
    for after in ["planned again", "opened again"] {
        let mut said = e.notices(Stage::Scenes);
        said.sort();
        assert_eq!(said, left, "{after}");
        let now = e.scene(0, SceneText::Subject);
        assert_eq!(e.said(now).as_deref(), Some(SUBJECT), "{after}");
        assert!(
            !e.waits(SceneAction::CustomGoOn(CodeKind::Page, 0)),
            "{after}"
        );
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(0);
    }
    for field in [subject, change] {
        e.press_notice("discard", field);
        assert_eq!(e.kept(field), None);
    }
    e.nothing_left(subject);
}

/// Another kind picked over the form: it waits for *Custom*, holds nothing,
/// and is back whole. **Show** on the prompt under it does the same.
#[gpui_kit::test]
fn a_custom_form_put_aside_comes_back_with_custom(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let image = e.scene(0, SceneText::Image);
    let (field, aside) = (
        e.scene(0, SceneText::Subject),
        e.scene(0, SceneText::SubjectAside),
    );
    e.edit(image);
    e.put(image, TYPED);
    let prompt = e.holds(image).unwrap();
    e.describe(0);
    e.say("Um pistao");
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", image.code())]
    );
    e.press_notice("show", image);
    assert_eq!(e.holds(image), Some(prompt));
    assert!(e.shows("scene-unsaved") && !e.shows("custom-unsaved"));
    e.click("cancel-scene-prompt-0");
    let waits = [format!("unsaved-{}", aside.code())];
    for after in ["put aside", "opened again"] {
        assert_eq!(e.said(field), None, "{after}");
        assert_eq!(e.notices(Stage::Scenes), waits, "{after}");
        assert!(!e.waits(SceneAction::Redraw(0)), "{after}");
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(0);
    }
    e.describe(0);
    assert_eq!(e.said(field).as_deref(), Some("Um pistao"));
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    // Picked again while it is open, it keeps what it holds.
    e.describe(0);
    assert_eq!(e.said(field).as_deref(), Some("Um pistao"));
    e.screen
        .update(e.cx, |screen, cx| screen.put_new_custom_aside(0, cx));
    e.press_notice("discard", aside);
    e.nothing_left(aside);

    // A custom scene that shows a drawing again waits the same way.
    e.custom(0, "custom", &record(None, None));
    e.pick(0);
    e.scratch();
    e.say("Agua. ");
    let typed = e.said(field);
    e.custom(0, "drawn", &record(None, None));
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", field.code())]
    );
    assert!(!e.shows("custom-unsaved") && !e.waits(SceneAction::Redraw(0)));
    e.custom(0, "custom", &record(None, None));
    assert_eq!(e.said(field), typed);
    assert!(e.shows("custom-unsaved"));
    e.custom(0, "drawn", &record(None, None));
    e.press_notice("discard", field);
    e.nothing_left(field);
}

/// A form of one kind over a form of the other: the one under it is said,
/// and **Show** goes back to it.
#[gpui_kit::test]
fn a_form_over_another_says_the_one_under_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    // A composed scene, with *Custom* picked over its edits.
    let last = e.last();
    e.pick(last);
    e.type_in(DraftField::Title, "Agua ");
    e.describe(last);
    let composed = e.scene(last, SceneText::Composed);
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", composed.code())]
    );
    e.press_notice("show", composed);
    assert!(e.shows("composed-unsaved"));
    e.click(&format!("composed-cancel-{last}"));

    // A custom scene, with *Composed* picked over its edits.
    e.custom(0, "custom", &record(None, None));
    e.pick(0);
    let subject = e.scene(0, SceneText::Subject);
    e.scratch();
    e.say("Agua. ");
    let typed = e.said(subject);
    e.compose(0);
    assert!(!e.shows("custom-unsaved"));
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", subject.code())]
    );
    assert!(e.waits(SceneAction::WriteCustom(CodeKind::Page)));
    e.press_notice("show", subject);
    assert!(e.shows("custom-unsaved"));
    assert_eq!(e.said(subject), typed);
}

/// What the scene keeps changes under the edits, and under a field with
/// none.
#[gpui_kit::test]
fn a_subject_that_changes_under_the_edits_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let other = record(None, None).replace(SUBJECT, "Two gears.");
    let field = e.scene(0, SceneText::Subject);
    e.custom(0, "custom", &record(None, None));
    e.pick(0);
    e.custom(0, "custom", &other);
    assert_eq!(e.said(field).as_deref(), Some("Two gears."));
    e.nothing_left(field);

    e.scratch();
    e.say("Agua. ");
    let typed = e.said(field);
    e.custom(0, "custom", &record(None, None));
    let said = [format!("unsaved-{}", field.code())];
    for after in ["changed", "opened again"] {
        assert_eq!(e.said(field), typed, "{after}");
        assert_eq!(e.notices(Stage::Scenes), said, "{after}");
        let video = e.other();
        e.video(video, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(0);
    }
    e.click("custom-cancel-0");
    assert_eq!(e.said(field).as_deref(), Some(SUBJECT));
    e.nothing_left(field);
}

/// The question stands over the list while another scene is picked (#978):
/// it names its step and the scene that step is of.
#[gpui_kit::test]
fn the_question_names_its_scene_with_another_on_screen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    e.custom(0, "custom", &record(Some("<p>1</p>"), None));
    e.pick(1);
    let mut names = |action: SceneAction| {
        e.screen.update(e.cx, |screen, cx| {
            screen.scenes_ask = Some((action, SpendEstimate::default()));
            cx.notify();
        });
        e.cx.run_until_parked();
        assert!(e.shows("scenes-budget-step"), "{action:?}");
        (e.screen).read_with(e.cx, |screen, cx| screen.step_name(action, cx).unwrap())
    };
    let change = SceneAction::CustomChange(CodeKind::Page, 0, ChangeOf::InUse);
    assert_eq!(names(change), "Scene 1 · Write the change");
    assert_eq!(
        names(SceneAction::CustomWrite(CodeKind::Page, 0)),
        "Scene 1 · Write from scratch"
    );
    assert_eq!(
        names(SceneAction::CustomGoOn(CodeKind::Page, 0)),
        "Scene 1 · Go on with the writing"
    );
    assert_eq!(names(SceneAction::Redraw(1)), "Scene 2 · Draw again");
    // Which clips it pays for is still said beside the scene.
    let anew = SceneAction::AnimateNew(ClipsAsked::Scene(1), 1);
    assert!(names(anew).starts_with("Scene 2 · Animate"));
    // A batch says of how many scenes it is.
    e.screen.update(e.cx, |screen, _| {
        screen.scenes.as_mut().unwrap().custom.to_write = vec![0, 1];
    });
    let all = (e.screen).read_with(e.cx, |screen, cx| {
        screen.step_name(SceneAction::WriteCustom(CodeKind::Page), cx)
    });
    assert_eq!(all.as_deref(), Some("Write custom scenes (2)"));
}

/// *Go on* keeps to the words its writing started with, and says so once
/// the scene has others (#978).
#[gpui_kit::test]
fn a_writing_that_stopped_says_the_words_it_goes_by(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let stopped = |subject: &str| {
        let kept = record(None, None);
        format!(
            r#"{},"writing":{{"subject":"{subject}","next":"write"}}}}"#,
            kept.strip_suffix('}').unwrap()
        )
    };
    for (subject, says) in [(SUBJECT, false), ("Two gears.", true)] {
        e.custom(0, "custom", &stopped(subject));
        e.pick(0);
        let go_on = e.shows("custom-go-on-0") || e.shows("priced-custom-go-on-0");
        assert!(go_on, "{subject}");
        assert_eq!(e.shows("custom-former-subject"), says, "{subject}");
    }
}

/// Open notices take half of the screen: a question asked from one of them
/// folds them, so that its buttons are in sight.
#[gpui_kit::test]
fn a_question_folds_the_open_notices(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let notices: gpui_kit::SharedString = "notices".into();
    e.screen.update_in(e.cx, |screen, window, cx| {
        crate::layout::toggle_attention(notices.clone(), cx);
        let plan = SceneAction::Plan {
            discard_images: false,
        };
        screen.run_scene(plan, bardo_app::BudgetConsent::Ask, window, cx);
        assert!(screen.confirm_replan || screen.scenes_ask.is_some());
        assert!(!crate::layout::attention_open(&notices, cx));
    });
}

/// In a small window the rows leave a question over them the room of its
/// buttons, and the details that lie over the list go (#535).
#[gpui_kit::test]
fn a_question_shows_with_its_buttons_in_a_small_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    for &style in UiStyle::ALL {
        e.cx.update(|_, cx| crate::layout::show(style, ScenesForm::Table, cx));
        e.cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
        e.cx.run_until_parked();
        e.screen.update_in(e.cx, |screen, window, cx| {
            crate::layout::show_in_inspector(bardo_app::Destination::Videos, cx);
            let plan = SceneAction::Plan {
                discard_images: false,
            };
            screen.run_scene(plan, bardo_app::BudgetConsent::Ask, window, cx);
        });
        e.cx.run_until_parked();
        let [answer, rows] = ["cancel-replan-scenes", "scene-table"]
            .map(|id| (e.cx.debug_bounds(id)).unwrap_or_else(|| panic!("no {id} in {style:?}")));
        assert!(
            answer.bottom() <= rows.top(),
            "{style:?}: {answer:?} {rows:?}"
        );
        let over = e.cx.update(|_, cx| crate::layout::inspector_lies_over(cx));
        let away = e.cx.update(|_, cx| crate::layout::inspector_closed(cx));
        assert!(over && away, "{style:?}: the details stay over it");
    }
}
