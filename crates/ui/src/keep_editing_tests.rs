//! Where the keyboard is once the question about unsaved words is put away,
//! and once a save was refused or asks in turn (#1012).

use bardo_app::bardo_domain::{BytePlusField, Provider, TemplateKind, UiStyle};
use bardo_app::{Destination, GuidePlace, SettingsTab};
use gpui_kit::{
    Entity, FocusHandle, Focusable, ScrollDelta, ScrollWheelEvent, TestAppContext, point,
};

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::kit::reach::seen;
use crate::leaving_fields_tests::two_projects;
use crate::leaving_project_tests::{on, press, redraw, shown, switch_to, type_on};
use crate::list_keys_tests::{asks, click, focus_list, more_records};
use crate::{headless, kit};

/// The windows and the looks the keyboard is checked in.
fn looks() -> impl Iterator<Item = (UiStyle, (f32, f32))> {
    let sizes = [(1260., 780.), (640., 600.)];
    (UiStyle::ALL.iter()).flat_map(move |style| sizes.map(|size| (*style, size)))
}

fn focus_of<T: Focusable>(screen: &mut Screen, of: &Entity<T>) -> FocusHandle {
    screen.cx.update(|_, cx| of.focus_handle(cx))
}

/// `field` has the keyboard and is whole in sight.
#[track_caller]
fn on_field<T: Focusable>(screen: &mut Screen, field: &Entity<T>, said: &str) {
    redraw(screen);
    let field = focus_of(screen, field);
    let now = screen.cx.update(|window, cx| window.focused(cx));
    assert_eq!(now, Some(field), "{said}: the keyboard");
    let seen = screen.cx.update(|window, cx| seen::focused(window, cx));
    let seen = seen.unwrap_or_else(|| panic!("{said}: it is not drawn"));
    assert!(seen.in_sight() && seen.whole(), "{said}: {seen:?}");
    // Its name over it too.
    let over = seen.bounds.top() - seen.mask.top();
    assert!(over >= kit::fixed(20.), "{said}: its name is cut, {seen:?}");
}

fn set<T: 'static>(
    screen: &mut Screen,
    of: &Entity<T>,
    change: impl FnOnce(&mut T, &mut gpui_kit::Window, &mut gpui_kit::Context<T>),
) {
    of.update_in(screen.cx, change);
    screen.cx.run_until_parked();
}

/// Turns the wheel to the end of what is under the middle of the window.
fn scroll_down(screen: &mut Screen) {
    redraw(screen);
    let size = screen.cx.update(|window, _| window.viewport_size());
    for x in [0.35, 0.6, 0.8] {
        screen.cx.simulate_event(ScrollWheelEvent {
            position: point(size.width * x, size.height * 0.5),
            delta: ScrollDelta::Pixels(point(kit::fixed(0.), kit::fixed(-4000.))),
            ..ScrollWheelEvent::default()
        });
        screen.cx.run_until_parked();
    }
    redraw(screen);
}

/// A form of a record: a new channel with a niche and no name, with the
/// form at its end. By a click, by Enter and by Esc.
#[gpui_kit::test]
fn a_record_with_no_name_gets_the_keyboard_in_its_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let channels = (screen.shell).read_with(screen.cx, |shell, _| shell.channels_for_tests());
    let (name, niche) = channels.read_with(screen.cx, |channels, _| channels.fields_for_tests());
    for (style, (width, height)) in looks() {
        let place = GuidePlace::Screen(Destination::Channels);
        for answer in ["click", "enter", "escape"] {
            let said = format!("{style:?} {width}x{height}, {answer}");
            screen.open(style, place, width, height);
            press(&mut screen, "new-channel");
            set(&mut screen, &niche, |niche, window, cx| {
                niche.set_value("Tides", window, cx)
            });
            scroll_down(&mut screen);
            press(&mut screen, "new-channel");
            assert!(asks(&mut screen), "{said}");
            assert!(screen.cx.debug_bounds("leaving-save").is_none(), "{said}");
            match answer {
                "click" => click(&mut screen, "leaving-stay"),
                "enter" => screen.enter(),
                key => screen.cx.simulate_keystrokes(key),
            }
            assert!(!asks(&mut screen), "{said}");
            on_field(&mut screen, &name, &said);
            // What is typed next is the name.
            screen.cx.simulate_input("N");
            let typed = name.read_with(screen.cx, |name, _| name.value());
            assert_eq!(typed, "N", "{said}");
            press(&mut screen, "new-channel");
            click(&mut screen, "leaving-drop");
        }
    }
}

/// The same from another place, before another project opens.
#[gpui_kit::test]
fn a_form_out_of_sight_comes_with_its_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let personas = (screen.shell).read_with(screen.cx, |shell, _| shell.personas_for_tests());
    let (name, tone) = personas.read_with(screen.cx, |personas, _| personas.fields_for_tests());
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}");
        let narrators = GuidePlace::Screen(Destination::Narrators);
        screen.open(style, narrators, width, height);
        press(&mut screen, "new-persona");
        set(&mut screen, &tone, |tone, window, cx| {
            tone.set_value("Dry", window, cx)
        });
        scroll_down(&mut screen);
        let away = GuidePlace::Screen(Destination::Overview);
        for answer in ["click", "enter", "escape"] {
            let said = format!("{said}, {answer}");
            screen.open(style, away, width, height);
            switch_to(&mut screen, "Product Ads");
            match answer {
                "click" => click(&mut screen, "leaving-stay"),
                "enter" => screen.enter(),
                key => screen.cx.simulate_keystrokes(key),
            }
            assert_eq!(shown(&mut screen), Destination::Narrators, "{said}");
            on_field(&mut screen, &name, &said);
            // Asked over the form itself, at its end.
            scroll_down(&mut screen);
            switch_to(&mut screen, "Product Ads");
            match answer {
                "click" => click(&mut screen, "leaving-stay"),
                "enter" => screen.enter(),
                key => screen.cx.simulate_keystrokes(key),
            }
            on_field(&mut screen, &name, &format!("{said}, here"));
        }

        // With a name, the voice is what is missing: its button.
        screen.cx.simulate_input("Somebody");
        screen.open(style, away, width, height);
        switch_to(&mut screen, "Product Ads");
        click(&mut screen, "leaving-stay");
        redraw(&mut screen);
        let at = screen.cx.debug_bounds("toggle-voices").expect("the button");
        let seen = screen.cx.update(|window, cx| seen::focused(window, cx));
        let seen = seen.unwrap_or_else(|| panic!("{said}: nothing has the keyboard"));
        assert!(at.contains(&seen.bounds.center()), "{said}: {seen:?}");
        assert!(seen.in_sight(), "{said}: {seen:?}");
        switch_to(&mut screen, "Product Ads");
        click(&mut screen, "leaving-stay");
        press(&mut screen, "new-persona");
        click(&mut screen, "leaving-drop");
    }
}

#[gpui_kit::test]
fn an_idea_with_no_title_gets_the_keyboard_in_it(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(two_projects(), cx);
    let mut screen = Screen { shell, cx };
    let themes = (screen.shell).read_with(screen.cx, |shell, _| shell.themes_for_tests());
    let title = themes.read_with(screen.cx, |themes, _| themes.title_for_tests());
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}");
        let place = GuidePlace::Screen(Destination::Themes);
        screen.open(style, place, width, height);
        press(&mut screen, "edit-theme-0");
        set(&mut screen, &title, |title, window, cx| {
            title.set_value("", window, cx)
        });
        let away = GuidePlace::Screen(Destination::Overview);
        screen.open(style, away, width, height);
        switch_to(&mut screen, "Kitchen");
        click(&mut screen, "leaving-stay");
        assert_eq!(shown(&mut screen), Destination::Themes, "{said}");
        on_field(&mut screen, &title, &said);
        press(&mut screen, "cancel-theme");
    }

    // One being written, in the panel.
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}, own");
        let place = GuidePlace::Screen(Destination::Themes);
        screen.open(style, place, width, height);
        themes.update_in(screen.cx, |themes, window, cx| {
            themes.write_own_for_tests(["", "At night"], window, cx)
        });
        let away = GuidePlace::Screen(Destination::Overview);
        screen.open(style, away, width, height);
        switch_to(&mut screen, "Kitchen");
        click(&mut screen, "leaving-stay");
        let title = themes.read_with(screen.cx, |themes, _| themes.own_title_for_tests());
        on_field(&mut screen, &title, &said);
    }
}

#[gpui_kit::test]
fn a_loose_video_with_no_title_gets_the_keyboard_in_it(cx: &mut TestAppContext) {
    let bardo = two_projects();
    bardo.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}");
        let place = GuidePlace::Screen(Destination::Videos);
        screen.open(style, place, width, height);
        press(&mut screen, "loose-new");
        let fields = projects.read_with(screen.cx, |projects, _| projects.loose_fields_for_tests());
        let (title, angle) = fields;
        set(&mut screen, &angle, |angle, window, cx| {
            angle.set_value("At night", window, cx)
        });
        let away = GuidePlace::Screen(Destination::Overview);
        screen.open(style, away, width, height);
        switch_to(&mut screen, "Deep sea");
        click(&mut screen, "leaving-stay");
        assert_eq!(shown(&mut screen), Destination::Videos, "{said}");
        on_field(&mut screen, &title, &said);
        press(&mut screen, "loose-cancel");
    }
}

/// A key of five fields: the first one empty, then the one filled in wrong.
#[gpui_kit::test]
fn a_key_half_filled_gets_the_keyboard_where_it_lacks(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(two_projects(), cx);
    let mut screen = Screen { shell, cx };
    let settings =
        (screen.shell).read_with(screen.cx, |shell, _| shell.settings_screen_for_tests());
    let keys = settings.read_with(screen.cx, |settings, _| settings.project_keys_for_tests());
    let input = |screen: &mut Screen, field| {
        keys.read_with(screen.cx, |keys, _| keys.byteplus_input_for_tests(field))
    };
    for (style, (width, height)) in looks() {
        let place = GuidePlace::Settings(SettingsTab::Project);
        let away = GuidePlace::Screen(Destination::Overview);
        screen.open(style, place, width, height);
        let key = keys.read_with(screen.cx, |keys, _| {
            keys.key_input(Provider::BytePlus).clone()
        });
        let fills: [(&[&str], _); 2] = [
            (&["", "", ""], BytePlusField::AccessKeyId),
            (
                &[
                    "access-key-0123456789",
                    "secret-key-0123456789",
                    "My Bucket",
                ],
                BytePlusField::Bucket,
            ),
        ];
        for (fill, wrong) in fills {
            let said = format!("{style:?} {width}x{height}, {wrong:?}");
            screen.open(style, place, width, height);
            set(&mut screen, &key, |key, window, cx| {
                key.set_value("stand-in-key-0123456789", window, cx)
            });
            set(&mut screen, &keys, |keys, window, cx| {
                keys.fill_byteplus_for_tests(fill, window, cx)
            });
            screen.open(style, away, width, height);
            switch_to(&mut screen, "Kitchen");
            click(&mut screen, "leaving-stay");
            assert_eq!(shown(&mut screen), Destination::Settings, "{said}");
            let field = input(&mut screen, wrong);
            on_field(&mut screen, &field, &said);
        }
    }
}

/// What can be saved: the keyboard goes back to the field it was in.
#[gpui_kit::test]
fn a_form_that_can_be_saved_gives_the_keyboard_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let personas = (screen.shell).read_with(screen.cx, |shell, _| shell.personas_for_tests());
    let (_, tone) = personas.read_with(screen.cx, |personas, _| personas.fields_for_tests());
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}");
        let place = GuidePlace::Screen(Destination::Narrators);
        screen.open(style, place, width, height);
        set(&mut screen, &tone, |tone, window, cx| {
            tone.focus(window, cx)
        });
        screen.cx.simulate_input("q");
        switch_to(&mut screen, "Product Ads");
        assert!(asks(&mut screen), "{said}");
        assert!(screen.cx.debug_bounds("leaving-save").is_some(), "{said}");
        click(&mut screen, "leaving-stay");
        redraw(&mut screen);
        let field = focus_of(&mut screen, &tone);
        let now = screen.cx.update(|window, cx| window.focused(cx));
        assert_eq!(now, Some(field), "{said}");
    }
}

/// *Save and open* that is refused: the keyboard is in the field with what
/// is wrong with it.
#[gpui_kit::test]
fn a_refused_save_gives_the_keyboard_to_the_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    on(&mut screen, Destination::Channels);
    let channels = (screen.shell).read_with(screen.cx, |shell, _| shell.channels_for_tests());
    let (_, niche) = channels.read_with(screen.cx, |channels, _| channels.fields_for_tests());
    focus_list(&mut screen);
    screen.cx.simulate_keystrokes("end");
    screen.cx.run_until_parked();
    let long = "x".repeat(2000);
    set(&mut screen, &niche, |niche, window, cx| {
        niche.set_value(long, window, cx)
    });
    scroll_down(&mut screen);
    press(&mut screen, "new-channel");
    click(&mut screen, "leaving-save");
    on_field(&mut screen, &niche, "here");
    assert!(screen.cx.debug_bounds("field-error").is_some());

    // And from another place.
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, "Product Ads");
    click(&mut screen, "leaving-save");
    assert_eq!(shown(&mut screen), Destination::Channels);
    on_field(&mut screen, &niche, "from another place");
}

/// A save that was refused, then left: staying leads to the field with what
/// is wrong, whether another project or a new channel was to open.
#[gpui_kit::test]
fn staying_after_a_refused_save_leads_to_the_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let channels = (screen.shell).read_with(screen.cx, |shell, _| shell.channels_for_tests());
    let (name, niche) = channels.read_with(screen.cx, |channels, _| channels.fields_for_tests());
    for (style, (width, height)) in looks() {
        let said = format!("{style:?} {width}x{height}");
        let place = GuidePlace::Screen(Destination::Channels);
        screen.open(style, place, width, height);
        set(&mut screen, &name, |name, window, cx| {
            name.set_value("Deep Time", window, cx)
        });
        set(&mut screen, &niche, |niche, window, cx| {
            niche.set_value("x".repeat(2_000), window, cx)
        });
        press(&mut screen, "save-channel");
        scroll_down(&mut screen);
        switch_to(&mut screen, "Product Ads");
        assert!(asks(&mut screen), "{said}");
        click(&mut screen, "leaving-stay");
        on_field(&mut screen, &niche, &format!("{said}, a project"));

        scroll_down(&mut screen);
        press(&mut screen, "new-channel");
        assert!(asks(&mut screen), "{said}");
        click(&mut screen, "leaving-stay");
        on_field(&mut screen, &niche, &format!("{said}, a new channel"));
        press(&mut screen, "new-channel");
        click(&mut screen, "leaving-drop");
    }
}

/// The form's own *Save*, refused, by a click and by Enter.
#[gpui_kit::test]
fn a_save_that_is_refused_leads_to_the_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let channels = (screen.shell).read_with(screen.cx, |shell, _| shell.channels_for_tests());
    let (_, niche) = channels.read_with(screen.cx, |channels, _| channels.fields_for_tests());
    let products = (screen.shell).read_with(screen.cx, |shell, _| shell.products_for_tests());
    let (name, _) = products.read_with(screen.cx, |products, _| products.fields_for_tests());
    for (style, (width, height)) in looks() {
        for (place, field, save) in [
            (Destination::Channels, &niche, "save-channel"),
            (Destination::Products, &name, "save-product"),
        ] {
            // The walk by Tab is long: once is enough.
            let walks = style == UiStyle::Bancada && width < 1000.;
            for by_key in [false, true].into_iter().filter(|key| !key || walks) {
                let said = format!("{style:?} {width}x{height}, {place:?}, key {by_key}");
                screen.open(style, GuidePlace::Screen(place), width, height);
                let long = "x".repeat(2_000 + usize::from(by_key));
                set(&mut screen, field, |field, window, cx| {
                    field.set_value(long, window, cx)
                });
                scroll_down(&mut screen);
                match by_key {
                    true => {
                        set(&mut screen, field, |field, window, cx| {
                            field.focus(window, cx)
                        });
                        tab_to(&mut screen, save, &said);
                        screen.enter();
                    }
                    false => press(&mut screen, save),
                }
                on_field(&mut screen, field, &said);
            }
        }
    }
}

/// *Save* turns off as it saves: the next Tab goes on from there, not from
/// the top of the window.
#[gpui_kit::test]
fn tab_goes_on_from_a_save_that_turned_off(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for (style, (width, height)) in looks() {
        for (place, save) in [
            (Destination::World, "save-character"),
            (Destination::Templates, "save-template"),
        ] {
            // Each key at one of the sizes: the walk to Save is long.
            let key = if width > 1000. { "tab" } else { "shift-tab" };
            let said = format!("{style:?} {width}x{height}, {place:?}, {key}");
            type_on(&mut screen, place);
            screen.open(style, GuidePlace::Screen(place), width, height);
            tab_to(&mut screen, save, &said);
            // What the same key reaches while it is on.
            screen.cx.simulate_keystrokes(key);
            redraw(&mut screen);
            let on = |screen: &mut Screen| {
                let seen = screen.cx.update(|window, cx| seen::focused(window, cx));
                let top = seen.expect("a control").bounds.top();
                (
                    screen.cx.update(|window, cx| window.focused(cx)),
                    top < kit::fixed(30.),
                )
            };
            let next = on(&mut screen);
            match key {
                "tab" => screen.cx.simulate_keystrokes("shift-tab"),
                _ => tab_to(&mut screen, save, &said),
            }
            on_button(&mut screen, save, &said);
            screen.enter();
            if place == Destination::Templates {
                on_button(&mut screen, "template-save-confirm", &said);
                screen.enter();
            }
            redraw(&mut screen);
            assert!(screen.cx.debug_bounds("save-asks").is_none(), "{said}");
            let button = screen.cx.debug_bounds(save).expect("Save");
            let size = screen.cx.update(|window, _| window.viewport_size());
            assert!(button.top() >= kit::fixed(0.), "{said}: {button:?}");
            assert!(button.bottom() <= size.height, "{said}: {button:?}");
            screen.cx.simulate_keystrokes(key);
            redraw(&mut screen);
            let now = on(&mut screen);
            match place {
                // A new version has a row of its own after Save.
                Destination::Templates => assert_eq!(now.1, next.1, "{said}"),
                _ => assert_eq!(now, next, "{said}"),
            }
        }
    }
}

/// What `id` names has the keyboard, in sight.
#[track_caller]
fn on_button(screen: &mut Screen, id: &'static str, said: &str) {
    redraw(screen);
    let at = screen.cx.debug_bounds(id);
    let at = at.unwrap_or_else(|| panic!("{said}: no {id}"));
    let seen = screen.cx.update(|window, cx| seen::focused(window, cx));
    let seen = seen.unwrap_or_else(|| panic!("{said}: nothing has the keyboard"));
    assert!(at.contains(&seen.bounds.center()), "{said}: {seen:?}");
    assert!(seen.in_sight(), "{said}: {seen:?}");
}

/// Tab until the button `id` has the keyboard, wherever the page scrolls.
fn tab_to(screen: &mut Screen, id: &'static str, said: &str) {
    for _ in 0..200 {
        screen.cx.simulate_keystrokes("tab");
        redraw(screen);
        let at = screen.cx.debug_bounds(id);
        let at = at.unwrap_or_else(|| panic!("{said}: no {id}"));
        let seen = screen.cx.update(|window, cx| seen::focused(window, cx));
        if seen.is_some_and(|seen| at.contains(&seen.bounds.center())) {
            return;
        }
    }
    panic!("{said}: Tab never reached {id}");
}

/// *Save anyway* has the keyboard as its card opens: by Enter on *Save*,
/// where *Cancel* gives it back, and after the question asked from another
/// place.
#[gpui_kit::test]
fn save_anyway_has_the_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (640., 600.)] {
            let said = format!("{style:?} {width}x{height}");
            type_on(&mut screen, Destination::Templates);
            let place = GuidePlace::Screen(Destination::Templates);
            screen.open(*style, place, width, height);
            tab_to(&mut screen, "save-template", &said);
            screen.enter();
            on_button(&mut screen, "template-save-confirm", &said);
            screen.cx.simulate_keystrokes("tab");
            on_button(&mut screen, "template-save-cancel", &said);
            screen.enter();
            redraw(&mut screen);
            assert!(screen.cx.debug_bounds("save-asks").is_none(), "{said}");
            on_button(&mut screen, "save-template", &said);

            let away = GuidePlace::Screen(Destination::Overview);
            screen.open(*style, away, width, height);
            switch_to(&mut screen, "Product Ads");
            assert!(asks(&mut screen), "{said}");
            click(&mut screen, "leaving-save");
            assert_eq!(shown(&mut screen), Destination::Templates, "{said}");
            on_button(&mut screen, "template-save-confirm", &said);
            screen.cx.simulate_keystrokes("tab");
            on_button(&mut screen, "template-save-cancel", &said);
            screen.enter();
            on_button(&mut screen, "save-template", &said);
        }
    }
}

/// The question says which project opens.
#[gpui_kit::test]
fn the_question_names_the_project_that_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    type_on(&mut screen, Destination::World);
    let said = |screen: &mut Screen| {
        (screen.shell).read_with(screen.cx, |shell, cx| {
            shell.leaving_words_for_tests(cx).join("\n")
        })
    };
    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    switch_to(&mut screen, "Product Ads");
    let words = said(&mut screen);
    assert!(words.contains("Opening Product Ads without"), "{words}");
    click(&mut screen, "leaving-stay");
    set(&mut screen, &switcher, |switcher, window, cx| {
        switcher.create_for_tests("  Night trains ", window, cx)
    });
    let words = said(&mut screen);
    assert!(words.contains("Opening Night trains without"), "{words}");
    click(&mut screen, "leaving-stay");
    set(&mut screen, &switcher, |switcher, window, cx| {
        switcher.open_loose(window, cx)
    });
    let words = said(&mut screen);
    assert!(words.contains("Opening No project without"), "{words}");
}

/// A template with typed words is where it was after another place: its
/// caret and its texts' scroll.
#[gpui_kit::test]
fn a_template_comes_back_where_it_was(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let now = bardo.template_in_use(TemplateKind::Script, None).unwrap();
    assert!(now.versions[0].body.prompt().lines().count() > 3);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    on(&mut screen, Destination::Templates);
    let templates = (screen.shell).read_with(screen.cx, |shell, _| shell.templates_for_tests());
    let (_, prompt) = templates.read_with(screen.cx, |templates, _| templates.fields_for_tests());
    for typed in [true, false] {
        set(&mut screen, &prompt, |prompt, window, cx| {
            prompt.focus(window, cx)
        });
        screen.cx.simulate_keystrokes("ctrl-end");
        if typed {
            screen.cx.simulate_input("q");
        }
        redraw(&mut screen);
        let caret = |screen: &mut Screen| {
            prompt.read_with(screen.cx, |prompt, _| {
                (prompt.cursor_position(), prompt.scroll_offset())
            })
        };
        let before = caret(&mut screen);
        assert!(before.0.line > 3, "{before:?}");
        on(&mut screen, Destination::Channels);
        on(&mut screen, Destination::Templates);
        redraw(&mut screen);
        assert_eq!(caret(&mut screen), before, "typed: {typed}");
    }
}
