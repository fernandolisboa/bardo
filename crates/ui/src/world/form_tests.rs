//! *Save* on a character's form (issue #871).

use bardo_app::SaveBar;
use bardo_app::bardo_domain::{ProjectDraft, WorldItemFieldError};
use gpui_kit::{TestAppContext, size};

use super::*;
use crate::form_tests::{check, check_measures, press, screen, type_at_once};
use crate::headless;

const SAVE: &str = "save-character";

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo
        .create_project(ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        let mut screen = WorldScreen::new(bardo, WorldScope::Project, window, cx);
        screen.reload(window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(bardo, make, cx);
    let missing = |error| SaveBar::Missing(Text::WorldItemFieldError(error));
    let bar = |cx: &mut gpui_kit::VisualTestContext| screen.read_with(cx, |s, cx| s.bar(cx));
    let set = |name: &str, look: &str, cx: &mut gpui_kit::VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            let (name, look) = (name.to_owned(), look.to_owned());
            screen
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            screen
                .appearance
                .update(cx, |input, cx| input.set_value(look, window, cx));
            cx.notify();
        });
    };

    let nameless = missing(WorldItemFieldError::NameRequired);
    check(SAVE, bar(cx), nameless, true, cx);
    // Off, it does nothing.
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.editing, None));
    set("Ana", " ", cx);
    let faceless = missing(WorldItemFieldError::AppearanceRequired);
    check(SAVE, bar(cx), faceless, true, cx);
    set("Ana", "Short gray hair, a yellow raincoat", cx);
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert!(screen.editing.is_some()));
    assert_eq!(bar(cx), SaveBar::Unchanged);
    let id = screen.read_with(cx, |screen, _| screen.editing.unwrap());
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    set("Ana", "Short gray hair", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    set("", "Short gray hair", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}

#[gpui_kit::test]
fn a_frame_of_a_saved_character_measures_each_part_a_few_times(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo
        .create_project(ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        let mut screen = WorldScreen::new(bardo, WorldScope::Project, window, cx);
        screen.reload(window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(bardo, make, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen
            .name
            .update(cx, |input, cx| input.set_value("Ana", window, cx));
        screen
            .appearance
            .update(cx, |input, cx| input.set_value("Gray hair", window, cx));
        cx.notify();
    });
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert!(screen.editing.is_some()));
    check_measures(cx);
}

/// The letters typed right after *New* went nowhere (issue #947).
#[gpui_kit::test]
fn new_puts_the_keyboard_in_the_name_of_every_kind(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        WorldScreen::new(bardo, WorldScope::Project, window, cx)
    };
    let (screen, cx) = screen(bardo, make, cx);
    // A new item's form is longer than this window, so it can stay scrolled.
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    for kind in WorldKind::ALL {
        screen.update_in(cx, |screen, window, cx| {
            screen.switch_kind(kind, window, cx);
            // Far down an item's form, the name is out of sight.
            screen
                .form_scroll
                .set_offset(gpui_kit::point(kit::fixed(0.), kit::fixed(-300.)));
        });
        press("new-character", cx);
        type_at_once("Rex", cx);
        screen.read_with(cx, |screen, cx| {
            assert_eq!(screen.editing, None, "{kind:?}");
            assert_eq!(screen.name.read(cx).value(), "Rex", "{kind:?}");
            assert_eq!(screen.form_scroll.offset().y, kit::fixed(0.), "{kind:?}");
        });
    }
}
