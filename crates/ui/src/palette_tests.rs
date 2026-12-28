//! *Search or go to…* over the whole window (#870): the navigation's names
//! typed in it, what it closes as it opens, and the icons of its rows.

use bardo_app::bardo_domain::{ScenesForm, UiStyle};
use bardo_app::{Destination, GuidePlace, NavEntry, SettingsTab, ShowcasePlace, Stage, Text};
use gpui_kit::{AssetSource as _, Entity, TestAppContext, VisualTestContext, size};

use crate::attention_tests::{shell_on, shell_over};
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
            (name, entry.places()[0])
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
    show(&shell, GuidePlace::Screen(Destination::Themes), cx);
    show(&shell, GuidePlace::Screen(Destination::Costs), cx);
    let ideas = shell.read_with(cx, |shell, cx| {
        shell.text_for_tests(Text::NavEntryName(NavEntry::Ideas), cx)
    });
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input(&ideas);
    cx.run_until_parked();
    assert_eq!(lit(&shell, cx), Some(ideas));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let at = shell.read_with(cx, |shell, _| shell.screen_for_tests());
    assert_eq!(at, Destination::Themes);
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
