//! *Save* on a narrator's form (issue #871).

use bardo_app::SaveBar;
use gpui_kit::{TestAppContext, VisualTestContext};

use super::*;
use crate::form_tests::{check, press, screen};
use crate::headless;

const SAVE: &str = "save-persona";

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<PersonasScreen>| {
        let mut screen = PersonasScreen::new(bardo, LibraryScope::Global, window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let missing = |error| SaveBar::Missing(Text::PersonaFieldError(error));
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

    let nameless = missing(PersonaFieldError::NameRequired);
    check(SAVE, bar(cx), nameless, true, cx);
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.editing, None));
    name("Helena", cx);
    let voiceless = missing(PersonaFieldError::VoiceRequired);
    check(SAVE, bar(cx), voiceless, true, cx);
    screen.update(cx, |screen, cx| {
        screen.voice = Some(VoiceRef::new(Provider::ElevenLabs, "voice-1", "Rachel").unwrap());
        cx.notify();
    });
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    let id = screen.read_with(cx, |screen, _| screen.editing.expect("it was saved"));
    assert_eq!(bar(cx), SaveBar::Unchanged);
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    name("Helena Reis", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    name("", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}
