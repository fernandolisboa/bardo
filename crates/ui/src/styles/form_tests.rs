//! *Save* on a learned style's form (issue #871).

use bardo_app::SaveBar;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::*;
use crate::form_tests::{check, press, screen};
use crate::headless;

const SAVE: &str = "save-style";

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<StylesScreen>| {
        let mut screen = StylesScreen::new(bardo, LibraryScope::Global, window, cx);
        screen.start_new(window, cx);
        screen.by_hand = true;
        screen
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let bar = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.bar(cx));
    let name = |name: &str, cx: &mut VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            let name = name.to_owned();
            screen
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            cx.notify();
        });
    };

    let nameless = SaveBar::Missing(Text::LearnedStyleNameRequired);
    check(SAVE, bar(cx), nameless, true, cx);
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.editing, None));
    name("Paper cut", cx);
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    let id = screen.read_with(cx, |screen, _| screen.editing.expect("it was saved"));
    assert_eq!(bar(cx), SaveBar::Unchanged);
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    name("Paper cuts", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    name(" ", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}
