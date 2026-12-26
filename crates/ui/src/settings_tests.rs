//! What each tab of Settings holds, and its typed numbers (#878), on a
//! real Bardo with nothing saved.

use bardo_app::bardo_domain::{ExcerptLimit, UiStyle, VideoFormat};
use bardo_app::{Bardo, SettingsTab, Text};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::SettingsScreen;
use super::checks::CheckNumber;
use crate::kit::tests::take_groups;
use crate::{appearance, headless};

fn screen(
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsScreen>,
    Entity<Bardo>,
    &mut VisualTestContext,
) {
    let bardo = headless::bardo();
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
    });
    let bardo = cx.new(|_| bardo);
    let of_screen = bardo.clone();
    let (screen, cx) =
        cx.add_window_view(move |window, cx| SettingsScreen::new(of_screen, window, cx));
    (screen, bardo, cx)
}

/// The groups `tab` draws, with the guide links of each.
fn groups(
    tab: SettingsTab,
    screen: &Entity<SettingsScreen>,
    cx: &mut VisualTestContext,
) -> Vec<(String, usize)> {
    take_groups();
    screen.update(cx, |screen, cx| {
        screen.show_tab(tab, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let groups = take_groups();
    assert!(!groups.is_empty(), "{tab:?} drew no group");
    groups
}

#[gpui_kit::test]
fn a_group_links_to_the_guide_once(cx: &mut TestAppContext) {
    let (screen, _, cx) = screen(cx);
    for tab in SettingsTab::ALL {
        // It says that no project is open.
        if tab == SettingsTab::Project {
            continue;
        }
        for (name, links) in groups(tab, &screen, cx) {
            assert!(links <= 1, "{tab:?}, {name:?}: {links} links to the guide");
        }
    }
}

#[gpui_kit::test]
fn the_checks_are_in_their_own_tab(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    let checks = [
        Text::SettingsReuse,
        Text::SettingsExcerpts,
        Text::SettingsVariety,
        Text::SettingsPacing,
    ]
    .map(|text| bardo.read_with(cx, |bardo, _| bardo.text(text).into_owned()));
    let named = |groups: Vec<(String, usize)>| -> Vec<String> {
        groups.into_iter().map(|(name, _)| name).collect()
    };
    let mut in_checks = named(groups(SettingsTab::Checks, &screen, cx));
    in_checks.truncate(checks.len());
    assert_eq!(in_checks, checks);
    let in_dossier = named(groups(SettingsTab::Dossier, &screen, cx));
    assert!(
        checks.iter().all(|check| !in_dossier.contains(check)),
        "{in_dossier:?}"
    );
}

/// Types `text` in the field of `number` and presses Enter; returns what
/// the field shows then.
fn enter(
    number: CheckNumber,
    text: &str,
    screen: &Entity<SettingsScreen>,
    cx: &mut VisualTestContext,
) -> String {
    let input: Entity<InputState> =
        screen.read_with(cx, |screen, _| screen.checks.input(number).clone());
    input.update_in(cx, |input, window, cx| {
        input.set_value(text.to_owned(), window, cx);
        cx.emit(InputEvent::PressEnter {
            secondary: false,
            shift: false,
        });
    });
    cx.run_until_parked();
    input.read_with(cx, |input, _| input.value().to_string())
}

#[gpui_kit::test]
fn a_typed_number_becomes_the_nearest_the_check_takes(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    for (number, typed, shown) in [
        (CheckNumber::Reuse, "42", "40"),
        (CheckNumber::Reuse, "300", "90"),
        (CheckNumber::Variety, "68", "70"),
        (CheckNumber::LookBack, " 7 ", "7"),
        (CheckNumber::Still(VideoFormat::Short), "1", "2"),
        (CheckNumber::Still(VideoFormat::Long), "18", "18"),
        (CheckNumber::Excerpt(ExcerptLimit::Commentary), "140", "150"),
        // No number: the saved one again.
        (CheckNumber::Still(VideoFormat::Long), "soon", "18"),
        (CheckNumber::LookBack, "", "7"),
        // Blank is no limit, for an excerpt.
        (CheckNumber::Excerpt(ExcerptLimit::Length), "", ""),
    ] {
        assert_eq!(
            enter(number, typed, &screen, cx),
            shown,
            "{number:?} from {typed:?}"
        );
    }
    bardo.read_with(cx, |bardo, _| {
        assert_eq!(bardo.reuse_threshold().percent(), 90);
        assert_eq!(bardo.still_limits().of(VideoFormat::Long).seconds(), 18);
        assert_eq!(bardo.excerpt_limits().get(ExcerptLimit::Length), None);
        assert_eq!(
            bardo.excerpt_limits().get(ExcerptLimit::Commentary),
            Some(150)
        );
    });
}

#[gpui_kit::test]
fn the_fields_follow_a_change_made_elsewhere(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    bardo.update(cx, |bardo, cx| {
        bardo.set_reuse_threshold(65).unwrap();
        cx.notify();
    });
    cx.run_until_parked();
    let shown = screen.read_with(cx, |screen, cx| {
        screen
            .checks
            .input(CheckNumber::Reuse)
            .read(cx)
            .value()
            .to_string()
    });
    assert_eq!(shown, "65");
}
