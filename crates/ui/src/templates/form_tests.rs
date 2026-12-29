//! *Save as new version* and *Discard changes* follow the text (issue #975).

use bardo_app::Lead;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::form_tests::{leading, press, screen};
use crate::headless;

const SAVE: &str = "save-template";

#[gpui_kit::test]
fn save_is_on_only_once_the_text_changed(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<TemplatesScreen>| {
        let mut screen = TemplatesScreen::new(bardo, LibraryScope::Global, window, cx);
        screen.reload(window, cx);
        screen
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let bar = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.bar(cx));
    let versions =
        |cx: &mut VisualTestContext| screen.read_with(cx, |screen, _| screen.versions.len());
    let prompt = |text: String, cx: &mut VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            screen
                .prompt
                .update(cx, |input, cx| input.set_value(text, window, cx));
            cx.notify();
        });
        cx.run_until_parked();
    };
    let typed = screen.read_with(cx, |screen, cx| screen.prompt.read(cx).value().to_string());

    // Nothing changed: nothing to save, said beside it, or to discard.
    assert_eq!(bar(cx), SaveBar::Unchanged);
    assert_ne!(leading(cx), Some(Lead::Decision));
    assert!(cx.debug_bounds("save-template-note").is_some());
    assert!(cx.debug_bounds("revert-template").is_none());
    let before = versions(cx);
    press(SAVE, cx);
    assert_eq!(versions(cx), before);

    // Saving trims the text, so spaces at its end change nothing.
    prompt(format!("{typed}\n"), cx);
    assert_eq!(bar(cx), SaveBar::Unchanged);

    prompt(format!("{typed}\nBe brief."), cx);
    assert_eq!(bar(cx), SaveBar::Changed);
    assert_eq!(leading(cx), Some(Lead::Decision));
    let discard = cx.debug_bounds("revert-template").expect("to discard");
    cx.simulate_click(discard.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(bar(cx), SaveBar::Unchanged);
    let now = screen.read_with(cx, |screen, cx| screen.prompt.read(cx).value().to_string());
    assert_eq!(now, typed);

    prompt(format!("{typed}\nBe brief."), cx);
    press(SAVE, cx);
    assert_eq!(versions(cx), before + 1);
    assert_eq!(bar(cx), SaveBar::Unchanged);
    // What the save said stands where the reason would.
    cx.run_until_parked();
    assert!(screen.read_with(cx, |screen, _| screen.notice.is_some()));

    // An older version on screen is a change: saving brings it back.
    let oldest = screen.read_with(cx, |screen, _| {
        let version = screen.versions.last().unwrap();
        version.body.prompt().to_owned()
    });
    prompt(oldest, cx);
    assert_eq!(bar(cx), SaveBar::Changed);
}
