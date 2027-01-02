//! *Search or go to…* over the whole window (#870): the navigation's names
//! typed in it, what it closes as it opens, and the icons of its rows.

use bardo_app::bardo_domain::{InterfaceSize, ScenesForm, UiStyle};
use bardo_app::{Destination, GuidePlace, NavEntry, SettingsTab, ShowcasePlace, Stage, Text};
use gpui_kit::{
    AssetSource as _, Entity, Modifiers, TestAppContext, VisualTestContext, point, size,
};

use crate::attention_tests::{shell_on, shell_over};
use crate::command_palette::take_lit_marks;
use crate::shell::Shell;
use crate::{headless, icons, kit, layout};

fn show(shell: &Entity<Shell>, place: GuidePlace, cx: &mut VisualTestContext) {
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    cx.run_until_parked();
}

fn lit(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, cx| shell.palette_lit(cx))
}

fn typed(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, cx| shell.palette_typed(cx))
}

#[gpui_kit::test]
fn the_name_of_an_entry_and_enter_open_it(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    let entries = Destination::SECTIONS
        .iter()
        .flat_map(|(_, entries)| entries.iter());
    let entries: Vec<(String, Destination)> = entries
        .map(|entry| {
            let name = bardo.text(Text::NavEntryName(*entry)).into_owned();
            // A tab named as its entry stands for both (#879).
            let mut tabs = entry.places().iter();
            let named = |place: &&Destination| bardo.text(Text::DestinationName(**place)) == name;
            let place = *tabs.find(named).unwrap_or(&entry.places()[0]);
            (name, place)
        })
        .chain(Destination::PINNED.map(|place| {
            let name = bardo.text(Text::DestinationName(place)).into_owned();
            (name, place)
        }))
        // Jobs is a panel beside the screen.
        .filter(|(_, place)| *place != Destination::Jobs)
        .collect();
    let (shell, cx) = shell_over(bardo, cx);
    for (name, place) in entries {
        let from = match place {
            Destination::Costs => Destination::Settings,
            _ => Destination::Costs,
        };
        show(&shell, GuidePlace::Screen(from), cx);
        cx.simulate_keystrokes("ctrl-k");
        cx.simulate_input(&name);
        // Enter comes right after the last letter, before the row is lit.
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(typed(&shell, cx), None, "{name} closes the list");
        let at = shell.read_with(cx, |shell, _| shell.screen_for_tests());
        assert_eq!(at, place, "{name}");
    }

    // An entry opens the tab last shown under it, as the navigation does.
    show(&shell, GuidePlace::Screen(Destination::Accounts), cx);
    show(&shell, GuidePlace::Screen(Destination::Costs), cx);
    let entry = shell.read_with(cx, |shell, cx| {
        shell.text_for_tests(Text::NavEntryName(NavEntry::ChannelsAndAccounts), cx)
    });
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input(&entry);
    cx.run_until_parked();
    assert_eq!(lit(&shell, cx), Some(entry));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let at = shell.read_with(cx, |shell, _| shell.screen_for_tests());
    assert_eq!(at, Destination::Accounts);
}

/// The project menu stayed on screen behind the list.
#[gpui_kit::test]
fn the_palette_closes_the_title_bars_panels(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(headless::bardo(), cx);
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        for (width, height) in [(1260., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let said = format!("{style:?} at {width}");
            for switcher in [true, false] {
                shell.update_in(cx, |shell, window, cx| {
                    shell.open_title_panel(switcher, window, cx);
                });
                cx.run_until_parked();
                let open = |cx: &mut VisualTestContext| {
                    shell.read_with(cx, |shell, cx| {
                        shell.switcher_open(cx) || shell.appearance_open(cx)
                    })
                };
                assert!(open(cx), "{said}");
                cx.simulate_keystrokes("ctrl-k");
                cx.run_until_parked();
                assert!(!open(cx), "still behind the list, {said}");
                // The keyboard is in the list's field, not lost with it.
                cx.simulate_input("cost");
                cx.run_until_parked();
                assert_eq!(typed(&shell, cx).as_deref(), Some("cost"), "{said}");
                cx.simulate_keystrokes("escape escape");
                cx.run_until_parked();
                assert_eq!(typed(&shell, cx), None, "{said}");
            }
        }
    }
}

/// With a video open, Ctrl+K then Enter never presses a paid button: what
/// is lit goes somewhere.
#[gpui_kit::test]
fn nothing_paid_is_lit_as_the_palette_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    for stage in [Stage::Script, Stage::Narration, Stage::Scenes, Stage::Clips] {
        show(&shell, GuidePlace::Stage(stage), cx);
        cx.simulate_keystrokes("ctrl-k");
        cx.run_until_parked();
        let paid = shell.read_with(cx, |shell, cx| shell.palette_lit_is_paid(cx));
        assert_eq!(paid, Some(false), "{stage:?}: {:?}", lit(&shell, cx));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
    // From another screen, the open video is the first row.
    show(&shell, GuidePlace::Screen(Destination::Costs), cx);
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let at = shell.read_with(cx, |shell, _| shell.screen_for_tests());
    assert_eq!(at, Destination::Videos);
}

/// The Guide stayed over the editor when the open video was picked there.
#[gpui_kit::test]
fn the_open_video_brings_its_editor_back_from_the_guide(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    show(&shell, GuidePlace::Stage(Stage::Edit), cx);
    let shown =
        |cx: &mut VisualTestContext| shell.read_with(cx, |shell, _| shell.editor_shown_for_tests());
    assert!(shown(cx), "the editor is open");
    cx.simulate_keystrokes("f1");
    cx.run_until_parked();
    assert!(!shown(cx), "the Guide is over it");
    cx.simulate_keystrokes("ctrl-k");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(shown(cx), "back to the editor");
}

/// The help button of the Guide over the editor did nothing: its menu was
/// held back as over the editor itself.
#[gpui_kit::test]
fn the_guide_over_the_editor_has_its_help_menu(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    show(&shell, GuidePlace::Stage(Stage::Edit), cx);
    let drawn = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, cx| shell.help_menu_drawn_for_tests(cx))
    };
    cx.simulate_keystrokes("f1");
    cx.run_until_parked();
    shell.update(cx, |shell, cx| shell.press_help_for_tests(cx));
    cx.run_until_parked();
    assert!(drawn(cx), "the menu opens on the Guide");
    shell.update(cx, |shell, cx| shell.press_help_for_tests(cx));
    cx.run_until_parked();
    assert!(!drawn(cx), "and closes");
}

/// Beside a name that filled the row, *You are here* was not drawn.
#[gpui_kit::test]
fn a_long_name_gives_way_to_you_are_here(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    let costs = bardo
        .text(Text::DestinationName(Destination::Costs))
        .into_owned();
    let (shell, cx) = shell_over(bardo, cx);
    show(&shell, GuidePlace::Screen(Destination::Costs), cx);
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        for (width, height) in [(1260., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let said = format!("{style:?} at {width}");
            cx.simulate_keystrokes("ctrl-k");
            cx.simulate_input(&costs);
            cx.run_until_parked();
            let beside = |cx: &mut VisualTestContext| {
                cx.debug_bounds("command-whole-detail")
                    .unwrap_or_else(|| panic!("not drawn, {said}"))
            };
            let short = beside(cx);
            shell.update(cx, |shell, cx| {
                shell.name_palette_rows_for_tests(&"lighthouse ".repeat(20), cx);
            });
            cx.run_until_parked();
            let long = beside(cx);
            assert_eq!(long.size.width, short.size.width, "cut, {said}");
            assert!(
                long.left() > short.left(),
                "the name takes the rest, {said}"
            );
            cx.simulate_keystrokes("escape escape");
            cx.run_until_parked();
        }
    }
}

/// An icon that is not embedded draws as nothing, with no error.
#[test]
fn every_icon_of_a_row_is_embedded() {
    let places = Destination::ALL.map(icons::destination);
    let settings = SettingsTab::ALL.map(crate::settings::place_icon);
    let others = crate::command_palette::ICONS;
    for icon in places.into_iter().chain(settings).chain(others) {
        let path = gpui_kit::component::IconNamed::path(icon);
        let file = icons::BardoAssets.load(&path).unwrap();
        assert!(file.is_some(), "{path} is not in icons.rs");
    }
}

/// Issue #940: the lit row's ground is a shade off the list's, and the
/// keyboard had no other sign of where it is.
#[gpui_kit::test]
fn the_lit_row_has_a_mark_that_follows_the_keys(cx: &mut TestAppContext) {
    let (_shell, cx) = shell_over(headless::bardo(), cx);
    let marks = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        take_lit_marks();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        take_lit_marks()
    };
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        for (width, height) in [(1260., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let said = format!("{style:?} at {width}");
            assert!(marks(cx).is_empty(), "{said}: the list is closed");
            cx.simulate_keystrokes("ctrl-k");
            let first = marks(cx);
            cx.simulate_keystrokes("down");
            let second = marks(cx);
            assert_eq!((first.len(), second.len()), (1, 1), "{said}");
            assert!(second[0].top() > first[0].bottom(), "{said}");
            for mark in [first[0], second[0]] {
                assert!(mark.size.height >= kit::fixed(16.), "{said}: {mark:?}");
                assert!(mark.size.width >= kit::fixed(2.), "{said}: {mark:?}");
            }
            cx.simulate_keystrokes("escape");
        }
    }
}

/// Issue #533: a click that came before the first row was lit ran that
/// row, whatever was clicked.
#[gpui_kit::test]
fn a_click_runs_its_own_row_however_soon_it_comes(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(headless::bardo(), cx);
    let size_now =
        |cx: &mut VisualTestContext| shell.read_with(cx, |shell, cx| shell.size_for_tests(cx));
    assert_eq!(size_now(cx), InterfaceSize::Standard);
    let mark = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        take_lit_marks();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        take_lit_marks()[0].center()
    };
    cx.simulate_keystrokes("ctrl-k");
    let first = mark(cx);
    cx.simulate_keystrokes("down");
    let row = mark(cx).y - first.y;
    cx.simulate_input("interface size");
    cx.run_until_parked();
    // The fourth and last of the sizes.
    let last = point(first.x + kit::fixed(60.), first.y + row * 3.);
    cx.simulate_click(last, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(size_now(cx), InterfaceSize::Largest);
}

/// Issue #534: a pointer left where a row of the results came to be lit
/// that row, and Enter ran it in place of the first.
#[gpui_kit::test]
fn a_row_under_a_pointer_at_rest_is_not_the_one_enter_runs(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(headless::bardo(), cx);
    let mark = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        take_lit_marks();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        take_lit_marks()[0].center()
    };
    cx.simulate_keystrokes("ctrl-k");
    let first = mark(cx);
    cx.simulate_keystrokes("down");
    let second = mark(cx);
    cx.simulate_keystrokes("escape");
    let rest = point(second.x + kit::fixed(60.), second.y);
    cx.simulate_mouse_move(rest, None, Modifiers::none());
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("interface size");
    // The list is drawn under the pointer, which did not move.
    mark(cx);
    cx.simulate_mouse_move(rest, None, Modifiers::none());
    assert_eq!(mark(cx).y, first.y);
    // The keys move from there, and a pointer that moves picks its row.
    cx.simulate_keystrokes("down");
    assert_eq!(mark(cx).y, second.y);
    cx.simulate_keystrokes("up");
    let third = point(rest.x, second.y + (second.y - first.y));
    cx.simulate_mouse_move(third, None, Modifiers::none());
    assert_eq!(mark(cx).y, third.y);
    drop(shell);
}
