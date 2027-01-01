//! *Save* on a narrator's form (issue #871).

use bardo_app::SaveBar;
use gpui_kit::{TestAppContext, VisualTestContext, size};

use super::*;
use crate::form_tests::{check, press, screen, type_at_once};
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

/// The letters typed right after *New* went nowhere (issue #947).
#[gpui_kit::test]
fn new_puts_the_keyboard_in_the_name(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<PersonasScreen>| {
        PersonasScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    // A new one's form is longer than this window, so it can stay scrolled.
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    screen.update_in(cx, |screen, _, _| {
        screen
            .form_scroll
            .set_offset(gpui_kit::point(kit::fixed(0.), kit::fixed(-300.)));
    });
    press("new-persona", cx);
    type_at_once("Rex", cx);
    screen.read_with(cx, |screen, cx| {
        assert_eq!(screen.name.read(cx).value(), "Rex");
        assert_eq!(screen.form_scroll.offset().y, kit::fixed(0.));
    });
}

/// The list stayed open on the voices of before, or on the line that it
/// was loading them, after a key was saved on Settings (issue #1038).
#[gpui_kit::test]
fn an_open_list_of_voices_follows_the_keys(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<PersonasScreen>| {
        PersonasScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    screen.update(cx, |screen, cx| screen.toggle_picker(cx));
    screen.read_with(cx, |screen, _| assert!(screen.picker_error.is_some()));

    // Google's voices are ready-made: listing them sends nothing.
    screen.update_in(cx, |screen, window, cx| {
        screen.bardo.update(cx, |bardo, _| {
            bardo
                .save_provider_key(Provider::Gemini, "AIza-a-key-of-the-tests")
                .unwrap();
        });
        screen.reload(window, cx);
    });
    cx.run_until_parked();
    screen.read_with(cx, |screen, cx| {
        assert_eq!(screen.picker_error, None);
        assert!(screen.bardo.read(cx).voice_list().is_some());
        assert!(screen.listing.is_none());
    });

    // Taken out while a list of its voices is on its way.
    screen.update_in(cx, |screen, _, cx| {
        screen.load_voices(cx);
        screen.bardo.update(cx, |bardo, _| {
            bardo.remove_provider_key(Provider::Gemini).unwrap();
        });
    });
    cx.run_until_parked();
    screen.read_with(cx, |screen, cx| {
        assert!(screen.bardo.read(cx).voice_list().is_none());
        assert!(screen.picker_error.is_some());
    });
}
