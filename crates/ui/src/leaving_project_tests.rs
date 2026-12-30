//! Another project opens in place of the open one only once the user said
//! what becomes of the words not saved, wherever they were typed (#1004).

use bardo_app::bardo_domain::{ProjectId, UiLanguage, UiStyle, VideoProjectId};
use bardo_app::{Destination, GuidePlace};
use gpui_kit::{Modifiers, TestAppContext, point};

use crate::ad_angles::{OpenProject, Opens};
use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::list_keys_tests::{asks, click, focus_list, listed, more_records};
use crate::{headless, kit};

const FORMS: [Destination; 8] = [
    Destination::Channels,
    Destination::Accounts,
    Destination::World,
    Destination::Styles,
    Destination::Narrators,
    Destination::Products,
    Destination::Templates,
    Destination::Highlights,
];

pub(crate) fn on(screen: &mut Screen, place: Destination) {
    screen.open(UiStyle::Bancada, GuidePlace::Screen(place), 1260., 780.);
}

pub(crate) fn redraw(screen: &mut Screen) {
    for _ in 0..2 {
        screen.cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        screen.cx.run_until_parked();
    }
}

pub(crate) fn typed(screen: &mut Screen) -> Vec<Destination> {
    (screen.shell).read_with(screen.cx, |shell, cx| shell.typed_for_tests(cx))
}

pub(crate) fn shown(screen: &mut Screen) -> Destination {
    (screen.shell).read_with(screen.cx, |shell, _| shell.screen_for_tests())
}

pub(crate) fn open_name(screen: &mut Screen) -> Option<String> {
    let bardo = (screen.shell).read_with(screen.cx, |shell, _| shell.bardo());
    bardo.read_with(screen.cx, |bardo, _| {
        let open = bardo.open_project().unwrap();
        open.map(|project| project.name().to_owned())
    })
}

pub(crate) fn press(screen: &mut Screen, id: &'static str) {
    redraw(screen);
    let at = screen.cx.debug_bounds(id);
    let at = at.unwrap_or_else(|| panic!("no {id} on screen"));
    screen.cx.simulate_click(at.center(), Modifiers::none());
    screen.cx.run_until_parked();
}

/// Types a letter in the first field past the list of `place` that its form
/// saves.
pub(crate) fn type_on(screen: &mut Screen, place: Destination) {
    if place == Destination::Styles {
        let styles = (screen.shell).read_with(screen.cx, |shell, _| shell.styles_for_tests());
        styles.update(screen.cx, |styles, cx| {
            styles.show_learned_for_tests(true, cx)
        });
    }
    on(screen, place);
    let list = focus_list(screen);
    // More records come last; the accounts are the first channel's.
    let row = if place == Destination::Accounts {
        "home"
    } else {
        "end"
    };
    screen.cx.simulate_keystrokes(row);
    screen.cx.run_until_parked();
    if place == Destination::Accounts {
        let edit = bardo_app::TourAnchor::Control(bardo_app::Control::AccountEdit);
        let edit = screen.lit(edit).expect("an account to edit").center();
        screen.cx.simulate_click(edit, Modifiers::none());
        screen.cx.run_until_parked();
    }
    for stop in 1..60 {
        screen.cx.update(|window, cx| window.focus(&list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("q");
        screen.cx.run_until_parked();
        if typed(screen).contains(&place) {
            return;
        }
    }
    panic!("{place:?}: no field holds words");
}

/// Opens the project called `name` from the switcher.
pub(crate) fn switch_to(screen: &mut Screen, name: &str) {
    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    switcher.update_in(screen.cx, |it, window, cx| {
        it.open_for_tests(name, window, cx)
    });
    screen.cx.run_until_parked();
}

/// Opens the switcher by its button.
fn press_switcher(screen: &mut Screen) {
    let button = bardo_app::TourAnchor::Control(bardo_app::Control::OpenProject);
    let button = screen.lit(button).expect("the switcher's button");
    let name = button.origin + point(kit::fixed(20.), button.size.height / 2.);
    screen.cx.simulate_click(name, Modifiers::none());
    screen.cx.run_until_parked();
}

const HERE: &str = "Archives";
const THERE: &str = "Kitchen Lab";

/// With nothing typed the project opens at once; then one form, on screen
/// or not: keep, drop and save.
#[gpui_kit::test]
fn another_project_asks_before_the_words_of_one_form_go(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for place in FORMS {
        on(&mut screen, place);
    }
    assert_eq!(typed(&mut screen), [], "nothing typed yet");
    switch_to(&mut screen, THERE);
    assert!(!asks(&mut screen));
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    switch_to(&mut screen, HERE);
    assert_eq!(typed(&mut screen), [], "nothing typed since");

    type_on(&mut screen, Destination::Channels);
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    // A press beside the answers leaves the keyboard on one.
    redraw(&mut screen);
    let layer = screen.cx.debug_bounds("leaving-card").unwrap();
    let beside = layer.origin - point(kit::fixed(20.), kit::fixed(20.));
    screen.cx.simulate_click(beside, Modifiers::none());
    screen.cx.run_until_parked();
    redraw(&mut screen);
    let (seen, first) = (
        (screen.cx).update(|window, cx| kit::reach::seen::focused(window, cx)),
        screen.cx.debug_bounds("leaving-save").unwrap(),
    );
    assert!(first.contains(&seen.expect("an answer").bounds.center()));

    screen.cx.simulate_keystrokes("escape");
    screen.cx.run_until_parked();
    assert!(!asks(&mut screen));
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    assert_eq!(shown(&mut screen), Destination::Overview);
    assert_eq!(typed(&mut screen), [Destination::Channels], "kept");

    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(typed(&mut screen), [], "dropped");
    switch_to(&mut screen, HERE);
    assert!(!asks(&mut screen), "nothing is left to drop");
}

/// Words on every form at once: one question for all, and dropped they are
/// gone from every one of them.
#[gpui_kit::test]
fn one_question_covers_every_form(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for place in FORMS {
        type_on(&mut screen, place);
    }
    assert_eq!(typed(&mut screen), FORMS);
    // Whole in every style, language and width, with every place named.
    let bardo = (screen.shell).read_with(screen.cx, |shell, _| shell.bardo());
    for language in UiLanguage::ALL {
        bardo.update(screen.cx, |bardo, cx| {
            bardo.set_ui_language(language).unwrap();
            cx.notify();
        });
        for style in UiStyle::ALL {
            for (width, height) in [(1260., 780.), (640., 600.)] {
                let said = format!("{language:?}, {style:?} at {width}");
                let overview = GuidePlace::Screen(Destination::Overview);
                screen.open(*style, overview, width, height);
                switch_to(&mut screen, THERE);
                assert!(asks(&mut screen), "{said}");
                let card = screen.cx.debug_bounds("leaving-card").unwrap();
                let (window, edge) = (kit::fixed(width), kit::fixed(height));
                assert!(card.left() >= kit::fixed(0.) && card.right() <= window);
                assert!(card.top() >= kit::fixed(0.) && card.bottom() <= edge);
                for id in ["leaving-save", "leaving-drop", "leaving-stay"] {
                    let at = screen.cx.debug_bounds(id).expect("an answer");
                    assert!(
                        at.left() >= card.left() && at.right() <= card.right(),
                        "{said}: {id}"
                    );
                }
                click(&mut screen, "leaving-stay");
            }
        }
    }
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(typed(&mut screen), []);
    for place in FORMS {
        on(&mut screen, place);
        assert_eq!(typed(&mut screen), [], "{place:?}");
    }
}

/// Two forms at once are both saved, and then the project opens. A new
/// channel half typed is no channel of the next project.
#[gpui_kit::test]
fn two_forms_are_saved_before_the_project_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    type_on(&mut screen, Destination::World);
    on(&mut screen, Destination::Channels);
    press(&mut screen, "new-channel");
    screen.cx.simulate_input("Half typed");
    screen.cx.run_until_parked();
    let both = [Destination::Channels, Destination::World];
    assert_eq!(typed(&mut screen), both);
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert!(!asks(&mut screen));
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(typed(&mut screen), []);
    let bardo = (screen.shell).read_with(screen.cx, |shell, _| shell.bardo());
    bardo.read_with(screen.cx, |bardo, _| {
        let all = bardo.all_channels().unwrap();
        let new = (all.iter()).find(|channel| channel.details.name() == "Half typed");
        let of = bardo.projects().unwrap().into_iter();
        let of = of
            .into_iter()
            .find(|it| Some(it.id) == new.map(|it| it.project));
        assert_eq!(of.expect("it was saved").name(), HERE);
    });

    // Dropped, the form of a new channel is empty in the next project.
    on(&mut screen, Destination::Channels);
    press(&mut screen, "new-channel");
    screen.cx.simulate_input("Not this one");
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(typed(&mut screen), []);
}

/// A form that cannot be saved: the question says so, offers no save, and
/// *Keep editing* brings its place to the front.
#[gpui_kit::test]
fn a_form_that_cannot_be_saved_keeps_the_project(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    type_on(&mut screen, Destination::Channels);
    on(&mut screen, Destination::World);
    press(&mut screen, "new-character");
    // A name and no look.
    screen.cx.simulate_input("Nobody");
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    click(&mut screen, "leaving-stay");
    assert_eq!(shown(&mut screen), Destination::World);
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    let both = [Destination::Channels, Destination::World];
    assert_eq!(typed(&mut screen), both);
}

/// A save that asks in turn: its place comes to the front with the question
/// in sight and the project stays; *Save anyway* then opens the other one.
#[gpui_kit::test]
fn save_anyway_then_opens_the_project(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    type_on(&mut screen, Destination::Templates);
    type_on(&mut screen, Destination::Channels);
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(shown(&mut screen), Destination::Templates);
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    assert_eq!(typed(&mut screen), [Destination::Templates]);
    redraw(&mut screen);
    let at = screen.cx.debug_bounds("save-asks").expect("its question");
    let window = screen.cx.update(|window, _| window.viewport_size());
    assert!(at.top() >= kit::fixed(0.) && at.bottom() <= window.height);
    press(&mut screen, "template-save-confirm");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(typed(&mut screen), []);
}

/// The same without leaving the place: the save's question is in sight with
/// the keyboard on it, not on the field typed in (#1012).
#[gpui_kit::test]
fn the_save_s_question_shows_over_the_field_typed_in(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for (width, height) in [(1260., 780.), (640., 600.)] {
        type_on(&mut screen, Destination::Templates);
        let field = screen.cx.update(|window, cx| window.focused(cx));
        let place = GuidePlace::Screen(Destination::Templates);
        screen.open(UiStyle::Bancada, place, width, height);
        (screen.cx).update(|window, cx| window.focus(field.as_ref().unwrap(), cx));
        redraw(&mut screen);
        // By hand, so the keyboard goes where it does for the user.
        screen.cx.simulate_keystrokes("ctrl-k");
        screen.cx.simulate_input(THERE);
        screen.cx.run_until_parked();
        screen.cx.simulate_keystrokes("enter");
        screen.cx.run_until_parked();
        redraw(&mut screen);
        assert!(asks(&mut screen));
        screen.enter();
        screen.cx.run_until_parked();
        redraw(&mut screen);
        redraw(&mut screen);
        let on = screen
            .cx
            .update(|window, cx| kit::reach::seen::focused(window, cx));
        let on = on.expect("something has the keyboard").bounds.center();
        let answer = screen.cx.debug_bounds("template-save-confirm").unwrap();
        assert!(answer.contains(&on), "its first answer has the keyboard");
        let at = screen.cx.debug_bounds("save-asks").expect("its question");
        let window = screen.cx.update(|window, _| window.viewport_size());
        assert!(
            at.top() >= kit::fixed(0.) && at.bottom() <= window.height,
            "at {width}: {at:?}"
        );
    }
}

/// The switcher by keyboard: a space goes into a name, Enter creates, and
/// Enter on a button presses it.
#[gpui_kit::test]
fn enter_and_space_do_what_they_say_in_the_switcher(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    on(&mut screen, Destination::Overview);
    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    press_switcher(&mut screen);
    redraw(&mut screen);
    switcher.update_in(screen.cx, |it, window, cx| it.new_for_tests(window, cx));
    screen.cx.run_until_parked();
    redraw(&mut screen);
    screen.cx.simulate_input("Night");
    screen.cx.simulate_keystrokes("space");
    screen.cx.simulate_input("Trains");
    let name = switcher.read_with(screen.cx, |it, cx| it.new_name_for_tests(cx));
    assert_eq!(name.as_deref(), Some("Night Trains"));
    screen.cx.simulate_keystrokes("enter");
    screen.cx.run_until_parked();
    assert_eq!(open_name(&mut screen).as_deref(), Some("Night Trains"));

    press_switcher(&mut screen);
    redraw(&mut screen);
    switcher.update_in(screen.cx, |it, window, cx| it.archive_for_tests(window, cx));
    screen.cx.run_until_parked();
    redraw(&mut screen);
    let button = screen.cx.debug_bounds("removal-confirm").expect("Archive");
    let reached = (0..20).any(|_| {
        let seen = (screen.cx).update(|window, cx| kit::reach::seen::focused(window, cx));
        if seen.is_some_and(|seen| button.contains(&seen.bounds.center())) {
            return true;
        }
        screen.cx.simulate_keystrokes("tab");
        redraw(&mut screen);
        false
    });
    assert!(reached, "Archive takes the keyboard");
    screen.enter();
    screen.cx.run_until_parked();
    assert_ne!(open_name(&mut screen).as_deref(), Some("Night Trains"));
}

/// Every other way of changing the open project asks as the switcher does.
#[gpui_kit::test]
fn every_way_of_changing_the_project_asks(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let there: ProjectId = (bardo.projects().unwrap().iter())
        .find(|project| project.name() == THERE)
        .unwrap()
        .id;
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    let products = (screen.shell).read_with(screen.cx, |shell, _| shell.products_for_tests());
    type_on(&mut screen, Destination::Narrators);
    let held = |screen: &mut Screen, said: &str| {
        assert!(asks(screen), "{said}");
        assert_eq!(open_name(screen).as_deref(), Some(HERE), "{said}");
        click(screen, "leaving-stay");
        assert_eq!(open_name(screen).as_deref(), Some(HERE), "{said}");
        assert_eq!(typed(screen), [Destination::Narrators], "{said}");
    };

    for name in [THERE, "No project"] {
        screen.cx.simulate_keystrokes("ctrl-k");
        screen.cx.simulate_input(name);
        screen.cx.run_until_parked();
        screen.cx.simulate_keystrokes("enter");
        screen.cx.run_until_parked();
        held(&mut screen, name);
    }

    let video = VideoProjectId::new();
    for opens in [Opens::NoProject, Opens::Project(there)] {
        products.update(screen.cx, |_, cx| cx.emit(OpenProject { video, opens }));
        screen.cx.run_until_parked();
        held(&mut screen, "an ad's video");
    }

    switcher.update_in(screen.cx, |it, window, cx| {
        it.create_for_tests("Brand new", window, cx)
    });
    screen.cx.run_until_parked();
    held(&mut screen, "a new project");
    // What was typed for it is there when the switcher opens again.
    switcher.update_in(screen.cx, |it, window, cx| {
        assert!(!it.is_open());
        it.show(window, cx);
        assert_eq!(it.new_name_for_tests(cx).as_deref(), Some("Brand new"));
        it.put_away(window, cx);
        it.show(window, cx);
        assert_eq!(it.new_name_for_tests(cx), None);
        it.put_away(window, cx);
    });

    switcher.update_in(screen.cx, |it, window, cx| it.archive_for_tests(window, cx));
    screen.cx.run_until_parked();
    held(&mut screen, "archiving");
    switcher.update_in(screen.cx, |it, window, cx| it.archive_for_tests(window, cx));
    screen.cx.run_until_parked();
    click(&mut screen, "leaving-save");
    // The narrator is in use: its form asks in turn.
    assert_eq!(shown(&mut screen), Destination::Narrators);
    press(&mut screen, "persona-save-confirm");
    assert_eq!(typed(&mut screen), [], "saved");
    switcher.read_with(screen.cx, |it, _| {
        assert!(it.is_open() && it.removes_for_tests(), "then its dialog");
    });

    // Searching puts the question away, with everything as it was.
    switcher.update_in(screen.cx, |it, window, cx| it.put_away(window, cx));
    type_on(&mut screen, Destination::Narrators);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    screen.cx.simulate_keystrokes("ctrl-k");
    screen.cx.run_until_parked();
    assert!(!asks(&mut screen));
    screen.cx.simulate_keystrokes("escape");

    switcher.update_in(screen.cx, |it, window, cx| {
        it.create_for_tests("Brand new", window, cx)
    });
    screen.cx.run_until_parked();
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some("Brand new"));
    assert_eq!(typed(&mut screen), []);
}

/// A project that opens by itself, as a first channel's does, asks nothing:
/// the new records typed with no project open are still there.
#[gpui_kit::test]
fn a_project_that_opens_by_itself_keeps_new_records(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    bardo.open_loose_videos().unwrap();
    let there = bardo.projects().unwrap();
    let there = there.iter().find(|it| it.name() == THERE).unwrap().id;
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let mut new = Vec::new();
    for (place, id) in [
        (Destination::Narrators, "new-persona"),
        (Destination::Products, "new-product"),
    ] {
        on(&mut screen, place);
        press(&mut screen, id);
        screen.cx.simulate_input("Typed before");
        screen.cx.run_until_parked();
        new.push(place);
        assert_eq!(typed(&mut screen), new);
    }
    let bardo = (screen.shell).read_with(screen.cx, |shell, _| shell.bardo());
    bardo.read_with(screen.cx, |bardo, _| bardo.switch_project(there).unwrap());
    on(&mut screen, Destination::Overview);
    assert!(!asks(&mut screen));
    assert_eq!(typed(&mut screen), new);
}

/// Another record opens at the top of its form, by key and with its name in
/// sight, however far down the one before was.
#[gpui_kit::test]
fn another_record_opens_at_its_top(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let styles = (screen.shell).read_with(screen.cx, |shell, _| shell.styles_for_tests());
    styles.update(screen.cx, |styles, cx| {
        styles.show_learned_for_tests(true, cx)
    });
    let scrolls = (screen.shell).read_with(screen.cx, |shell, cx| shell.form_scrolls_for_tests(cx));
    for (place, scroll) in scrolls {
        on(&mut screen, place);
        focus_list(&mut screen);
        screen.cx.simulate_keystrokes("home");
        redraw(&mut screen);
        assert!(
            scroll.max_offset().y > kit::fixed(0.),
            "{place:?}: too short"
        );
        scroll.set_offset(point(kit::fixed(0.), -scroll.max_offset().y));
        redraw(&mut screen);
        assert!(scroll.offset().y < kit::fixed(0.), "{place:?}");
        let before = listed().open;
        screen.cx.simulate_keystrokes("down");
        redraw(&mut screen);
        assert_ne!(listed().open, before, "{place:?}");
        assert_eq!(scroll.offset().y, kit::fixed(0.), "{place:?}");
    }
}
