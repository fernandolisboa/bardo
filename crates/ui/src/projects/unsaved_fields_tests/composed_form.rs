//! The form of a composed scene (issue #957): it is kept whole, whatever it
//! reads as, and goes back to its scene alone.

use bardo_app::bardo_domain::{Design, DossierEntryId, PoseSheetId};
use bardo_app::{ComposedDraft, DraftField};
use gpui_kit::Focusable as _;

use super::*;

/// What another plan of the same scenes does to them.
pub(super) const AGAIN: [&str; 2] = [
    "UPDATE scene SET plan_id = 'e5b9a0f4-5d5e-4b0f-9d3b-1f0a53a5c001'
     WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
    "UPDATE scene_plan SET id = 'e5b9a0f4-5d5e-4b0f-9d3b-1f0a53a5c001'
     WHERE project_id = ?1",
];

impl Open<'_> {
    pub(super) fn last(&self) -> usize {
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        plan.scenes().len() - 1
    }

    pub(super) fn pick(&mut self, index: usize) {
        self.screen
            .update(self.cx, |screen, cx| screen.pick_scene(index, cx));
        self.cx.run_until_parked();
    }

    pub(super) fn form(&mut self) -> Option<(usize, ComposedDraft)> {
        self.screen.read_with(self.cx, |screen, _| {
            let form = screen.composed_form.as_ref()?;
            Some((form.index, form.draft.clone()))
        })
    }

    /// The form of scene `index`, which is on screen.
    fn draft(&mut self, index: usize) -> ComposedDraft {
        let (at, draft) = self.form().expect("the form");
        assert_eq!(at, index);
        draft
    }

    /// Types in a field of the form, with the keyboard.
    pub(super) fn type_in(&mut self, field: DraftField, text: &str) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            let input = screen.composed_form.as_ref().unwrap().inputs[&field].clone();
            input.read(cx).focus_handle(cx).focus(window, cx);
        });
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn change(&mut self, change: impl FnOnce(&mut ComposedDraft)) {
        self.screen.update(self.cx, |screen, cx| {
            screen.edit_composed_form(cx, |form| change(&mut form.draft));
        });
        self.cx.run_until_parked();
    }

    /// Picks *Composed* for scene `index`.
    pub(super) fn compose(&mut self, index: usize) {
        self.pick(index);
        self.screen.update(self.cx, |screen, cx| {
            screen.open_new_composed_form(index, cx);
        });
        self.cx.run_until_parked();
    }

    fn stored_title(&self, index: usize) -> Option<String> {
        let plan = self.db.scene_plan(self.video).unwrap().unwrap();
        let composition = plan.scene(index).unwrap().composition()?.composition()?;
        Some(ComposedDraft::of(composition).title)
    }

    pub(super) fn reopened(&mut self, stage: Stage) {
        self.screen
            .update(self.cx, |screen, cx| screen.keep_unsaved(cx));
        let bardo = (self.screen).read_with(self.cx, |screen, _| screen.bardo.clone());
        let video = self.video;
        self.screen = self.cx.update(|window, cx| {
            gpui_kit::AppContext::new(cx, |cx| {
                let mut screen = ProjectsScreen::new(bardo, window, cx);
                screen.show_project(video, window, cx);
                screen.show_stage(stage, window, cx);
                screen.prepare_composed_form(stage, window, cx);
                screen.prepare_custom_form(stage, window, cx);
                screen
            })
        });
    }
}

/// Every way out of the form of a scene, composed or not yet, and back
/// leaves it as typed, not saved. *Cancel* and *Save* settle it.
fn stays_with_its_scene(new: bool, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let index = if new { 0 } else { e.last() };
    e.video(e.video, Stage::Scenes);
    let field = e.scene(index, SceneText::Composed);
    let [save, cancel] = ["save", "cancel"].map(|button| format!("composed-{button}-{index}"));
    let open = |e: &mut Open| match new {
        true => e.compose(index),
        false => e.pick(index),
    };
    for ends in [&cancel, &save] {
        open(&mut e);
        let before = e.draft(index);
        assert!(!e.shows("composed-unsaved"));
        // Nothing done in it: nothing to keep.
        assert!(!e.unsaved_at(Stage::Scenes));
        e.type_in(DraftField::Title, "Agua fria ");
        e.change(|draft| draft.footnote = "A note".into());
        let typed = e.draft(index);
        assert!(
            typed.title.contains("Agua fria "),
            "{index} {ends}: {}",
            typed.title
        );
        let held = |e: &mut Open, after: &str| {
            assert_eq!(e.draft(index), typed, "{index} {after}");
            assert!(e.shows("composed-unsaved"), "{index} {after}");
            assert!(e.unsaved_at(Stage::Scenes), "{index} {after}");
            assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new(), "{after}");
        };
        held(&mut e, "typed");

        e.pick(1);
        assert_eq!(e.form(), None);
        assert!(e.unsaved_at(Stage::Scenes));
        let said = [format!("unsaved-{}", field.code())];
        assert_eq!(e.notices(Stage::Scenes), said);
        e.pick(index);
        held(&mut e, "another scene");

        let other = e.other();
        e.video(other, Stage::Scenes);
        assert!(e.form().is_none_or(|(_, draft)| draft.title != typed.title));
        assert!(!e.unsaved_at(Stage::Scenes));
        e.video(e.video, Stage::Scenes);
        held(&mut e, "another video");

        e.another_bardo_project();
        e.video(e.video, Stage::Scenes);
        held(&mut e, "another project");

        let first = e.screen.clone();
        e.reopened(Stage::Scenes);
        assert_eq!(e.draft(index), typed, "{index} opened again");
        assert!(e.unsaved_at(Stage::Scenes));
        e.screen = first;

        e.click(ends);
        assert!(!e.unsaved_at(Stage::Scenes), "{index} {ends}");
        assert_eq!(e.kept(field), None, "{index} {ends}");
        e.pick(1);
        e.pick(index);
        if ends == &save {
            assert_eq!(e.stored_title(index).as_deref(), Some(typed.title.trim()));
            assert_eq!(e.draft(index).title, typed.title.trim());
        } else if new {
            assert_eq!(e.form(), None);
            assert_eq!(e.stored_title(index), None);
        } else {
            assert_eq!(e.draft(index), before);
        }
    }
}

#[gpui_kit::test]
fn a_composed_scenes_form_stays_with_its_scene(cx: &mut TestAppContext) {
    stays_with_its_scene(false, cx);
}

#[gpui_kit::test]
fn a_new_form_stays_with_its_scene(cx: &mut TestAppContext) {
    stays_with_its_scene(true, cx);
}

/// Scenes planned again: the form is on none of the new ones, and its
/// texts are said, to copy or to discard.
#[gpui_kit::test]
fn a_form_of_scenes_planned_again_is_on_no_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    let field = e.scene(last, SceneText::Composed);
    e.type_in(DraftField::Title, "Agua fria ");
    let video = e.video.to_string();
    for sql in AGAIN {
        e.raw.execute(sql, [&video]).unwrap();
    }
    e.reload();
    let said = [format!("unsaved-{}", field.code())];
    for after in ["planned again", "opened again"] {
        assert!(!e.draft(last).title.contains("Agua"), "{after}");
        assert!(!e.shows("composed-unsaved"), "{after}");
        assert_eq!(e.notices(Stage::Scenes), said, "{after}");
        assert!(e.unsaved_at(Stage::Scenes), "{after}");
        // It holds nothing of the new scenes back.
        assert!(!e.waits(SceneAction::Animate(last)), "{after}");
        for index in 0..last {
            e.pick(index);
            assert_eq!(e.form(), None, "{index} {after}");
        }
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(last);
    }
    let (texts, _) = e.kept(field).unwrap();
    assert!(texts.contains("Agua fria"));
    // The new scene's own edits stand beside it.
    let now = e.scene(last, SceneText::Composed);
    e.type_in(DraftField::Title, "Outra ");
    e.pick(0);
    assert!(e.kept(now).unwrap().0.contains("Outra "));
    assert!(e.kept(field).unwrap().0.contains("Agua fria"));
    e.pick(last);
    e.click(&format!("composed-cancel-{last}"));

    e.click("attention-see-all");
    e.click(&format!("copy-{}", field.code()));
    let copied = e.cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(copied.contains("Agua fria"), "{copied}");
    e.click(&format!("discard-{}", field.code()));
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    assert_eq!(e.kept(field), None);
}

/// Another kind picked over a form: it waits for *Composed* again. What the
/// scene turns into is drawn as its own, with nothing held.
#[gpui_kit::test]
fn a_form_put_aside_comes_back_with_composed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.scene(0, SceneText::Composed);
    e.compose(0);
    // While it is on the scene, a picture for it would be paid for nothing.
    e.type_in(DraftField::Title, "Agua fria ");
    let typed = e.draft(0);
    assert!(e.waits(SceneAction::Redraw(0)) && !e.waits(SceneAction::Redraw(1)));
    assert!(e.waits(SceneAction::Animate(0)));
    e.pick(1);
    assert!(e.waits(SceneAction::Redraw(0)));
    e.pick(0);

    e.screen.update(e.cx, |screen, cx| {
        screen.close_new_composed_form(0, cx);
        cx.notify();
    });
    let said = [format!("unsaved-{}", field.code())];
    for after in ["put aside", "opened again"] {
        assert_eq!(e.form(), None, "{after}");
        assert_eq!(e.notices(Stage::Scenes), said, "{after}");
        assert!(!e.waits(SceneAction::Redraw(0)), "{after}");
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(0);
    }
    e.compose(0);
    assert_eq!(e.draft(0), typed);
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    // On the scene again, it comes back with it.
    e.pick(1);
    e.pick(0);
    assert_eq!(e.draft(0), typed);
}

/// What the scene keeps changes under the edits: they stay, the new words
/// are said, and *Cancel* shows them.
#[gpui_kit::test]
fn a_composition_that_changes_under_the_form_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    e.type_in(DraftField::Title, "Agua fria ");
    let typed = e.draft(last);
    e.written(
        "UPDATE scene SET composition = replace(composition, 'Decades later', 'A year later')
         WHERE plan_id = (SELECT id FROM scene_plan WHERE project_id = ?1)",
    );
    let said = [format!(
        "unsaved-{}",
        e.scene(last, SceneText::Composed).code()
    )];
    for after in ["changed", "opened again"] {
        assert_eq!(e.draft(last), typed, "{after}");
        assert_eq!(e.notices(Stage::Scenes), said, "{after}");
        let new = e.screen.read_with(e.cx, |screen, cx| {
            screen.changed_under_the_form(cx).unwrap()
        });
        assert!(new.contains("A year later"), "{new}");
        assert_eq!(new.lines().count(), 1, "{new}");
        let other = e.other();
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
        e.pick(last);
    }
    e.click(&format!("composed-cancel-{last}"));
    assert_eq!(e.draft(last).subtitle, "A year later");
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    assert!(!e.unsaved_at(Stage::Scenes));
}

/// A form that reads as no composition, on an entry and a character that
/// are gone, comes back as it was. One this version cannot read stays, and
/// is said, until it is discarded.
#[gpui_kit::test]
fn a_form_comes_back_whatever_it_holds(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    e.change(|draft| {
        draft.design = Design::KeyNumber;
        draft.value = "about 4".into();
        draft.entry = Some(DossierEntryId::new());
        draft.character.sheet = Some(PoseSheetId::new());
    });
    let odd = e.draft(last);
    e.pick(0);
    e.pick(last);
    assert_eq!(e.draft(last), odd);
    e.change(|draft| draft.design = Design::Character);
    let odd = e.draft(last);
    let other = e.other();
    e.video(other, Stage::Scenes);
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    assert_eq!(e.draft(last), odd);

    e.video(other, Stage::Scenes);
    let video = e.video.to_string();
    let changed = (e.raw)
        .execute(
            "UPDATE unsaved_text SET text = '{\"layout\": 99}' WHERE project_id = ?1",
            [&video],
        )
        .unwrap();
    assert_eq!(changed, 1);
    e.video(e.video, Stage::Scenes);
    // It is said, on a form as the scene has it, until it is discarded.
    let field = e.scene(last, SceneText::Composed);
    let said = [format!("unsaved-{}", field.code())];
    for _ in 0..2 {
        e.pick(last);
        assert_eq!(e.draft(last).design, Design::Title);
        assert!(!e.shows("composed-unsaved"));
        assert_eq!(e.notices(Stage::Scenes), said);
        assert!(e.kept(field).is_some());
        e.video(other, Stage::Scenes);
        e.video(e.video, Stage::Scenes);
    }
    e.click("attention-see-all");
    e.click(&format!("discard-{}", field.code()));
    assert_eq!(e.kept(field), None);
    assert!(!e.unsaved_at(Stage::Scenes));
}

/// Words typed for a design the form left again are in it too.
#[gpui_kit::test]
fn what_was_typed_for_another_design_comes_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    let before = e.draft(last);
    e.change(|draft| *draft = draft.clone().with_design(Design::Quote));
    e.type_in(DraftField::Quotation, "Um passo");
    e.change(|draft| *draft = draft.clone().with_design(Design::Title));
    // The form looks as saved: a line says where the edit is.
    for _ in 0..2 {
        assert!(e.shows("composed-unsaved") && e.shows("composed-elsewhere"));
        e.pick(0);
        e.pick(last);
        assert_eq!(e.draft(last).quotation, "Um passo");
    }
    e.click(&format!("composed-cancel-{last}"));
    assert_eq!(e.draft(last), before);
    assert!(!e.unsaved_at(Stage::Scenes) && !e.shows("composed-elsewhere"));
}

/// The chat's options wait for the texts of their own stage, in their
/// editor or not, and for a form that would replace what they make.
#[gpui_kit::test]
fn the_chats_options_wait_for_what_they_would_write_over(cx: &mut TestAppContext) {
    use bardo_app::bardo_domain::ChatOptionKind::{EditClip, EditImage, EditImageThenClip};
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let waits = |e: &mut Open| {
        (e.screen).read_with(e.cx, |screen, cx| {
            [EditImage, EditClip, EditImageThenClip]
                .map(|kind| screen.chat_waits(0, kind, cx).is_some())
        })
    };
    let image = e.scene(0, SceneText::Image);
    let lens = e.scene(0, SceneText::Camera(CameraField::Lens));
    e.video(e.video, Stage::Clips);
    e.edit(lens);
    e.put(lens, TYPED);
    assert_eq!(waits(&mut e), [false, true, true]);
    e.click("cancel-scene-prompt-0");
    assert_eq!(waits(&mut e), [false; 3]);
    e.video(e.video, Stage::Scenes);
    e.edit(image);
    e.put(image, TYPED);
    assert_eq!(waits(&mut e), [true, false, true]);
    e.edit(lens);
    assert_eq!(waits(&mut e), [true, false, true]);
    e.edit(image);
    e.click("cancel-scene-prompt-0");
    e.compose(0);
    e.type_in(DraftField::Title, "Agua fria");
    assert_eq!(waits(&mut e), [true; 3]);
}

/// A form picked over a scene whose prompt has edits hides the prompt and
/// changes nothing of it: what is paid for still waits, and **Show** goes
/// back to it.
#[gpui_kit::test]
fn a_prompt_under_a_new_form_is_still_the_scenes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let image = e.scene(0, SceneText::Image);
    e.edit(image);
    e.put(image, TYPED);
    let typed = e.holds(image).unwrap();
    let said = format!("unsaved-{}", image.code());
    for words in ["", "Agua fria"] {
        e.compose(0);
        if !words.is_empty() {
            e.type_in(DraftField::Title, words);
        }
        assert_eq!(
            e.notices(Stage::Scenes),
            std::slice::from_ref(&said),
            "{words}"
        );
        assert!(e.waits(SceneAction::Redraw(0)), "{words}");
        assert!(e.waits(SceneAction::Animate(0)), "{words}");
        e.video(e.video, Stage::Clips);
        assert!(e.waits(SceneAction::Animate(0)), "{words}");
        e.video(e.video, Stage::Scenes);
        if !e.shows(&format!("show-{}", image.code())) {
            e.click("attention-see-all");
        }
        e.click(&format!("show-{}", image.code()));
        assert_eq!(e.form(), None, "{words}");
        assert_eq!(e.holds(image).as_ref(), Some(&typed), "{words}");
        assert!(e.shows("scene-unsaved"), "{words}");
    }
    e.compose(0);
    assert_eq!(e.draft(0).title, "Agua fria");
}

/// The word picked with the keyboard leaves with the list it was in: the
/// keyboard goes back to *Pick a word*, not to the top of the window.
#[gpui_kit::test]
fn a_word_picked_by_key_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    let pick: &'static str = format!("composed-pick-word-{}", last * 100 + 90).leak();
    let on_the_button = |e: &mut Open| {
        let on = (e.cx).update(|window, cx| kit::reach::seen::focused(window, cx));
        let at = e.cx.debug_bounds(pick).expect(pick);
        on.is_some_and(|on| at.contains(&on.bounds.center()))
    };
    for _ in 0..150 {
        kit::reach::seen::tab(false, e.cx);
        if on_the_button(&mut e) {
            break;
        }
    }
    assert!(on_the_button(&mut e), "Tab reaches it");
    let before = e.draft(last);
    // A button answers as the key comes up.
    let enter = |e: &mut Open| {
        e.cx.simulate_keystrokes("enter");
        e.cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        e.cx.run_until_parked();
    };
    enter(&mut e);
    // *With the scene*, then the first word it may be on.
    for _ in 0..2 {
        kit::reach::seen::tab(false, e.cx);
    }
    enter(&mut e);
    assert_ne!(e.draft(last).title_cue, before.title_cue);
    assert!(on_the_button(&mut e));
}

/// *Composed* on what an ad shows of its product opens the form, in place
/// of what the product shot has.
#[gpui_kit::test]
fn the_form_opens_over_a_product_shot(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), true, cx);
    let last = e.last();
    e.video(e.video, Stage::Scenes);
    e.pick(last);
    assert!(e.shows(&format!("save-end-card-{last}")));
    e.compose(last);
    assert!(e.shows(&format!("composed-save-{last}")));
    assert!(!e.shows(&format!("save-end-card-{last}")));
}
