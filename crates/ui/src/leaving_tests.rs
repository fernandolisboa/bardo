//! What was typed and not saved goes only once the user said so, and the
//! lists around it with the keyboard (issue #879).

use bardo_app::bardo_domain::{PersonaDraft, Stage, TemplateKind, UiStyle, WorldKind};
use bardo_app::{Control, Destination, GuidePlace, SettingsTab, TourAnchor};
use gpui_kit::{FocusHandle, Modifiers, TestAppContext};

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::kit::tests::take_titles;
use crate::list_keys_tests::{asks, click, focus_list, listed, more_records};
use crate::{headless, kit};

fn place(screen: &mut Screen, destination: Destination) {
    screen.open(
        UiStyle::Bancada,
        GuidePlace::Screen(destination),
        1260.,
        780.,
    );
}

fn redraw(screen: &mut Screen) {
    screen.cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    screen.cx.run_until_parked();
}

/// Presses what `id` names, wherever it is.
fn press(screen: &mut Screen, id: &'static str) {
    redraw(screen);
    let at = screen.cx.debug_bounds(id);
    let at = at.unwrap_or_else(|| panic!("no {id} on screen"));
    screen.cx.simulate_click(at.center(), Modifiers::none());
    screen.cx.run_until_parked();
}

fn focused(screen: &mut Screen) -> Option<FocusHandle> {
    screen.cx.update(|window, cx| window.focused(cx))
}

/// Types in the first field past the list where `ask` then has a question
/// up.
fn type_until(screen: &mut Screen, said: &str, ask: impl Fn(&mut Screen)) {
    type_in("end", screen, said, ask);
}

/// [`type_until`] in the record that `key` opens.
fn type_in(key: &str, screen: &mut Screen, said: &str, ask: impl Fn(&mut Screen)) {
    let list = focus_list(screen);
    for stop in 1..30 {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("q");
        ask(screen);
        if asks(screen) {
            return;
        }
        // It opened: back to a record.
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes(key);
        screen.cx.run_until_parked();
    }
    panic!("{said}: it never asked");
}

/// Every *New* asks before the words of the record on the form go, and with
/// nothing typed it opens at once.
#[gpui_kit::test]
fn a_new_record_asks_before_what_was_typed_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let styles = (screen.shell).read_with(screen.cx, |shell, _| shell.styles_for_tests());
    styles.update(screen.cx, |styles, cx| {
        styles.show_learned_for_tests(true, cx)
    });
    for (destination, new) in [
        (Destination::Channels, "new-channel"),
        (Destination::World, "new-character"),
        (Destination::Narrators, "new-persona"),
        (Destination::Products, "new-product"),
        (Destination::Styles, "new-learned-style"),
        (Destination::Highlights, "new-source"),
    ] {
        place(&mut screen, destination);
        press(&mut screen, new);
        assert!(!asks(&mut screen), "{new}: nothing was typed");
        assert_eq!(listed().open, None, "{new}");
        focus_list(&mut screen);
        screen.cx.simulate_keystrokes("end");
        screen.cx.run_until_parked();
        let last = listed().open;
        assert!(last.is_some(), "{new}");

        type_until(&mut screen, new, |screen| press(screen, new));
        assert_eq!(listed().open, last, "{new}: still there");
        click(&mut screen, "leaving-stay");
        assert!(!asks(&mut screen), "{new}");
        assert_eq!(listed().open, last, "{new}: kept");
        press(&mut screen, new);
        click(&mut screen, "leaving-save");
        assert_eq!(listed().open, None, "{new}: saved, then a new one");
        press(&mut screen, new);
        assert!(!asks(&mut screen), "{new}: nothing is left to save");
    }
}

/// Accounts: the form is an account's and the list has the channels; the
/// other channel shows after the answer, by key and by click alike.
#[gpui_kit::test]
fn another_channel_asks_before_an_account_s_words_go(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Accounts);
    let list = focus_list(&mut screen);
    screen.cx.simulate_keystrokes("home");
    screen.cx.run_until_parked();
    let first = listed().open;
    let edit = screen.lit(TourAnchor::Control(Control::AccountEdit));
    let edit = edit.expect("an account to edit").center();
    screen.cx.simulate_click(edit, Modifiers::none());
    screen.cx.run_until_parked();
    let down = |screen: &mut Screen| {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("down");
        screen.cx.run_until_parked();
        redraw(screen);
    };
    // The handle, somewhere past the cards.
    for stop in 1..40 {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("q");
        screen.cx.run_until_parked();
        if (screen.shell).read_with(screen.cx, |shell, cx| shell.account_unsaved_for_tests(cx)) {
            break;
        }
    }
    down(&mut screen);
    assert!(asks(&mut screen), "the words are not saved");
    assert_eq!(listed().open, first, "still there");
    click(&mut screen, "leaving-stay");
    assert_eq!(listed().open, first, "kept");
    down(&mut screen);
    click(&mut screen, "leaving-save");
    redraw(&mut screen);
    assert_ne!(listed().open, first, "saved, then the other one");
    assert!(!asks(&mut screen));
}

/// What `id` names is whole in the window.
fn in_sight(screen: &mut Screen, id: &'static str) -> bool {
    redraw(screen);
    redraw(screen);
    let at = screen.cx.debug_bounds(id);
    let at = at.unwrap_or_else(|| panic!("no {id} on screen"));
    let window = screen.cx.update(|window, _| window.viewport_size());
    at.top() >= kit::fixed(0.) && at.bottom() <= window.height
}

/// *Save and open* on a global template: its save asks in turn, under the
/// text, and that question comes into view.
#[gpui_kit::test]
fn a_save_that_asks_shows_its_question(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Templates);
    let list = focus_list(&mut screen);
    type_in("home", &mut screen, "templates", |screen| {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("down");
        screen.cx.run_until_parked();
    });
    click(&mut screen, "leaving-save");
    assert!(!asks(&mut screen));
    assert!(in_sight(&mut screen, "save-asks"));
}

/// *Save and open* with a wrong number at the end of an account's form: the
/// line that says so comes into view.
#[gpui_kit::test]
fn a_refused_save_shows_what_is_wrong(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Accounts);
    let list = focus_list(&mut screen);
    // The cards of the accounts come before the form.
    for stop in 16..60 {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("home");
        screen.cx.run_until_parked();
        redraw(&mut screen);
        let first = listed().open;
        let edit = screen.lit(TourAnchor::Control(Control::AccountEdit));
        let edit = edit.expect("an account to edit").center();
        screen.cx.simulate_click(edit, Modifiers::none());
        screen.cx.run_until_parked();
        screen.cx.update(|window, cx| window.focus(&list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("q");
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("down");
        screen.cx.run_until_parked();
        redraw(&mut screen);
        if !asks(&mut screen) {
            continue;
        }
        click(&mut screen, "leaving-save");
        redraw(&mut screen);
        if listed().open == first {
            assert!(in_sight(&mut screen, "field-error"));
            return;
        }
    }
    panic!("no field refused it");
}

/// World's kinds: the other one opens after the answer, never before.
#[gpui_kit::test]
fn another_kind_asks_before_what_was_typed_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::World);
    let characters = listed().items;
    let places = "world-kind-label-1";
    assert_eq!(WorldKind::ALL[1], WorldKind::Place);
    type_until(&mut screen, "kinds", |screen| {
        press(screen, places);
        if !asks(screen) {
            press(screen, "world-kind-label-0");
        }
    });
    assert_eq!(listed().items, characters, "still the characters");
    click(&mut screen, "leaving-stay");
    assert_eq!(listed().items, characters);
    press(&mut screen, places);
    click(&mut screen, "leaving-drop");
    assert_ne!(listed().items, characters, "the places");
    press(&mut screen, "world-kind-label-0");
    assert!(!asks(&mut screen), "nothing is left to drop");
}

/// A template's version of before asks; the one the editor started from
/// keeps the words, with no question.
#[gpui_kit::test]
fn an_older_version_asks_before_what_was_typed_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let now = bardo.template_in_use(TemplateKind::Script, None).unwrap();
    let body = &now.versions[0].body;
    let longer = format!("{}\nBe brief.", body.instructions());
    bardo
        .save_template_in(TemplateKind::Script, None, (&longer, body.prompt()), true)
        .unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Templates);
    let older = "template-version-1";
    let changed = |screen: &mut Screen| {
        redraw(screen);
        screen.cx.debug_bounds("revert-template").is_some()
    };
    assert!(!changed(&mut screen));
    type_in("home", &mut screen, "versions", |screen| {
        if changed(screen) {
            press(screen, older);
        }
    });
    click(&mut screen, "leaving-stay");
    place(&mut screen, Destination::Channels);
    place(&mut screen, Destination::Templates);
    assert!(changed(&mut screen), "another place, and back");
    press(&mut screen, "template-version-0");
    assert!(!asks(&mut screen), "the one it started from");
    assert!(changed(&mut screen), "the words are there");
    press(&mut screen, older);
    click(&mut screen, "leaving-drop");
    press(&mut screen, "template-version-0");
    assert!(!asks(&mut screen), "nothing is left to drop");
    assert!(!changed(&mut screen), "the current one, as saved");
}

/// *Save and open* on a narrator in use: *Save anyway* opens the one asked
/// for, and a plain save after a cancel opens nothing (#879).
#[gpui_kit::test]
fn save_anyway_opens_the_one_asked_for(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    // The narrators the showcase uses come first; one more goes after them.
    let one = bardo.personas().unwrap()[0].details.clone();
    let project = bardo.open_project().unwrap().map(|project| project.id);
    let draft = PersonaDraft {
        name: "Zed".into(),
        ..PersonaDraft::from(&one)
    };
    bardo.create_persona_in(project, draft).unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Narrators);
    let list = focus_list(&mut screen);
    screen.cx.simulate_keystrokes("home");
    let start = listed().open;
    let ask = |screen: &mut Screen| {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("down");
    };
    type_in("home", &mut screen, "in use", ask);
    click(&mut screen, "leaving-save");
    assert_eq!(listed().open, start, "its own question first");
    press(&mut screen, "persona-save-cancel");
    press(&mut screen, "save-persona");
    press(&mut screen, "persona-save-confirm");
    assert_eq!(listed().open, start, "a save of its own opens nothing");

    // Again, to the end.
    type_in("home", &mut screen, "in use again", ask);
    click(&mut screen, "leaving-save");
    press(&mut screen, "persona-save-confirm");
    assert_ne!(listed().open, start, "the one asked for");
}

/// The question has the keyboard on an answer from the start: the first, or
/// *Keep editing* where the first would drop the words.
#[gpui_kit::test]
fn the_question_starts_on_an_answer(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Channels);
    let list = focus_list(&mut screen);
    screen.cx.simulate_keystrokes("end");
    let up = |screen: &mut Screen| {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("up");
    };
    type_until(&mut screen, "answers", up);
    let on = |screen: &mut Screen, id: &'static str| {
        redraw(screen);
        let at = screen.cx.debug_bounds(id).expect("the answer");
        let seen = (screen.cx)
            .update(|window, cx| crate::kit::reach::seen::focused(window, cx))
            .expect("something has the focus");
        at.contains(&seen.bounds.center())
    };
    assert!(on(&mut screen, "leaving-save"));
    screen.enter();
    assert!(!asks(&mut screen));
    assert_eq!(focused(&mut screen), Some(list.clone()), "back on the list");

    // A new channel with a niche and no name cannot be saved.
    press(&mut screen, "new-channel");
    for _ in 0..12 {
        screen.cx.simulate_keystrokes("tab");
        screen.cx.simulate_input("q");
        up(&mut screen);
        if asks(&mut screen) {
            break;
        }
        press(&mut screen, "new-channel");
    }
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    assert!(on(&mut screen, "leaving-stay"));
    screen.enter();
    assert!(!asks(&mut screen));
    assert_eq!(listed().open, None, "the words are kept");
    take_titles();
}

/// The open record is in sight as its list first shows and after the window
/// gets lower, with no key pressed; so is the open place of Settings.
#[gpui_kit::test]
fn the_open_record_is_in_sight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let in_sight = |screen: &mut Screen, said: &str| {
        redraw(screen);
        redraw(screen);
        let list = screen.cx.debug_bounds("list-view").expect("the list");
        let row = screen.cx.debug_bounds("list-open-row").expect("the row");
        let slack = kit::fixed(1.);
        assert!(
            row.top() + slack >= list.top() && row.bottom() <= list.bottom() + slack,
            "{said}: {row:?} in {list:?}"
        );
    };
    for style in UiStyle::ALL {
        let narrators = GuidePlace::Screen(Destination::Narrators);
        screen.open(*style, narrators, 1260., 780.);
        focus_list(&mut screen);
        screen.cx.simulate_keystrokes("end");
        screen.cx.run_until_parked();
        let size = |width, height| gpui_kit::size(kit::fixed(width), kit::fixed(height));
        screen.cx.simulate_resize(size(640., 600.));
        screen.cx.run_until_parked();
        in_sight(&mut screen, &format!("{style:?}, lower"));
        place(&mut screen, Destination::Channels);
        screen.open(*style, narrators, 640., 600.);
        in_sight(&mut screen, &format!("{style:?}, back"));
        let last = SettingsTab::ALL.into_iter().last().expect("a place");
        screen.open(*style, GuidePlace::Settings(last), 1260., 600.);
        in_sight(&mut screen, &format!("{style:?}, Settings"));
    }
}

/// The tabs under a header are one Tab stop: the arrows move, Enter opens,
/// and the keyboard stays on the row.
#[gpui_kit::test]
fn the_tabs_of_a_place_take_the_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = crate::attention_tests::shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        let channels = GuidePlace::Screen(Destination::Channels);
        screen.open(*style, channels, 1260., 780.);
        let first = screen.reach("tabs", |screen| screen.cx.debug_bounds("place-tabs-0"));
        let shown = |screen: &mut Screen| {
            screen
                .shell
                .read_with(screen.cx, |it, _| it.screen_for_tests())
        };
        screen.key("right", "tabs");
        let second = focused(&mut screen).expect("the second tab");
        assert_ne!(first, second, "{style:?}");
        assert_eq!(shown(&mut screen), Destination::Channels, "{style:?}");
        screen.enter();
        assert_eq!(shown(&mut screen), Destination::Accounts, "{style:?}");
        assert_eq!(focused(&mut screen), Some(second), "{style:?}");
        screen.key("tab", "tabs");
        let after = focused(&mut screen);
        assert_ne!(after, Some(first), "{style:?}: one stop");
        screen.key("shift-tab", "tabs");
        screen.key("left", "tabs");
        screen.enter();
        assert_eq!(shown(&mut screen), Destination::Channels, "{style:?}");
    }
}

/// Cards side by side: ← and → step too. In a column they do nothing.
#[gpui_kit::test]
fn cards_step_sideways(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let world = GuidePlace::Screen(Destination::World);
    for (width, across) in [(1920., true), (1260., false)] {
        screen.open(UiStyle::Bancada, world, width, 1040.);
        focus_list(&mut screen);
        screen.cx.simulate_keystrokes("home");
        assert_eq!(listed().open, Some(0));
        screen.cx.simulate_keystrokes("right");
        screen.cx.run_until_parked();
        assert_eq!(listed().open, Some(usize::from(across)), "{width}");
        screen.cx.simulate_keystrokes("left");
        screen.cx.run_until_parked();
        assert_eq!(listed().open, Some(0), "{width}");
    }
}

/// Space over the networks of Render ticks the open one's box.
#[gpui_kit::test]
fn space_ticks_the_open_network(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = crate::attention_tests::shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let render = GuidePlace::Stage(Stage::Render);
    screen.open(UiStyle::Bancada, render, 1260., 780.);
    let list = focus_list(&mut screen);
    let videos = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    let chosen = |screen: &mut Screen| {
        videos.read_with(screen.cx, |videos, _| videos.chosen_to_render_for_tests())
    };
    let before = chosen(&mut screen);
    screen.cx.simulate_keystrokes("space");
    screen.cx.run_until_parked();
    let after = chosen(&mut screen);
    assert_eq!(before.abs_diff(after), 1, "one box");
    screen.cx.simulate_keystrokes("space");
    screen.cx.run_until_parked();
    assert_eq!(chosen(&mut screen), before);
    assert_eq!(focused(&mut screen), Some(list));
}

/// A save the form refuses, asked for by key: the keyboard is back on the
/// list, with its ring, and the words are where they were typed.
#[gpui_kit::test]
fn a_refused_save_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = crate::attention_tests::shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    place(&mut screen, Destination::Highlights);
    let list = focus_list(&mut screen);
    let up = |screen: &mut Screen| {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.cx.simulate_keystrokes("up");
    };
    press(&mut screen, "new-source");
    for stop in 1..12 {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("no address");
        up(&mut screen);
        if asks(&mut screen) {
            break;
        }
        press(&mut screen, "new-source");
    }
    assert!(asks(&mut screen));
    screen.enter();
    assert!(!asks(&mut screen));
    assert_eq!(listed().open, None, "it was not saved");
    redraw(&mut screen);
    assert_eq!(focused(&mut screen), Some(list));
    assert!(kit::reach::ring_shows());
}
