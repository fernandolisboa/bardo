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

/// What refused an address or a name stayed once the field said something
/// else (issue #1037).
#[gpui_kit::test]
fn a_refusal_goes_when_its_field_is_typed_in(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<StylesScreen>| {
        let mut screen = StylesScreen::new(bardo, LibraryScope::Global, window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let (videos, name) = screen.read_with(cx, |screen, _| {
        (screen.reference.clone(), screen.name.clone())
    });
    videos.update(cx, |videos, _| videos.refuse());
    assert_eq!(
        videos.read_with(cx, |videos, _| videos.refused()),
        (true, true)
    );
    name.update(cx, |_, cx| cx.emit(InputEvent::Change));
    cx.run_until_parked();
    assert_eq!(
        videos.read_with(cx, |videos, _| videos.refused()),
        (true, false)
    );
    let link = videos.read_with(cx, |videos, _| videos.link.clone());
    link.update(cx, |_, cx| cx.emit(InputEvent::Change));
    cx.run_until_parked();
    assert_eq!(
        videos.read_with(cx, |videos, _| videos.refused()),
        (false, false)
    );
}

/// A waiting text opens to be typed in while it holds a name. It closed
/// under the keyboard once the name was gone, at the first letter typed
/// over it (issue #1037).
#[gpui_kit::test]
fn a_waiting_text_stays_open_while_its_name_is_taken_out(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<StylesScreen>| {
        StylesScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let field = StyleField::Section(StyleSection::Script);
    let ix = pending_ix(field).expect("a text may wait on Script");
    screen.update(cx, |screen, cx| {
        screen.check_pending(field, cx);
        assert!(!screen.pending_open[ix], "nothing opened it");
        screen.pending_problems[ix] = Some(StyleProblem::HoldsListedName("Deep Field".into()));
        screen.check_pending(field, cx);
        assert_eq!(screen.pending_problems[ix], None);
        assert!(screen.pending_open[ix]);
    });
}
