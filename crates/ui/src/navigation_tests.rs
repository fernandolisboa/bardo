//! The navigation and a video's stages with the keyboard alone (issue
//! #937): one Tab stop each, the arrows inside, Enter to open.

use bardo_app::bardo_domain::{Stage, UiStyle};
use bardo_app::{Destination, GuidePlace, TourAnchor};
use gpui_kit::{Modifiers, TestAppContext};

use crate::attention_tests::shell_on;
use crate::covered_tests::{KEYS, Screen};
use crate::kit::reach::seen;
use crate::{kit, layout};

fn on_showcase(cx: &mut TestAppContext, walks: &[fn(&mut Screen)]) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for walk in walks {
        walk(&mut screen);
    }
}

#[gpui_kit::test]
fn the_navigation_with_the_keyboard(cx: &mut TestAppContext) {
    on_showcase(
        cx,
        &[
            the_menus_name_goes_with_the_menu,
            the_arrows_and_enter_open_every_place,
        ],
    );
}

#[gpui_kit::test]
fn a_videos_stages_with_the_keyboard(cx: &mut TestAppContext) {
    on_showcase(
        cx,
        &[
            the_navigation_and_the_stages_are_a_stop_each,
            the_arrows_and_enter_open_every_stage,
        ],
    );
}

fn place(screen: &mut Screen) -> Destination {
    screen
        .shell
        .read_with(screen.cx, |shell, _| shell.screen_for_tests())
}

/// The navigation's rows, from the first to the last, as places.
fn rows() -> Vec<Destination> {
    let sections = Destination::SECTIONS.iter();
    let entries = sections.flat_map(|(_, entries)| entries.iter().map(|entry| entry.places()[0]));
    entries.chain(Destination::PINNED.iter().copied()).collect()
}

fn the_navigation_and_the_stages_are_a_stop_each(screen: &mut Screen) {
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            screen.open(*style, GuidePlace::Stage(Stage::Scenes), width, height);
            let places = screen.cx.update(|_, cx| layout::navigation_stops(cx));
            let stages = screen.cx.update(|_, cx| kit::stage_stops(cx));
            // Caderno's navigation is a button in a narrow window.
            let folded = *style == UiStyle::Caderno && width < 960.;
            for key in KEYS {
                let said = format!("{style:?} at {width}, {key}");
                let (mut in_places, mut in_stages) = (Vec::new(), 0);
                screen.round(key, &said, |_, focus, _| {
                    in_places.extend(places.iter().position(|it| it == focus));
                    in_stages += usize::from(stages.contains(focus));
                });
                let wanted = match folded {
                    true => vec![],
                    false => vec![Destination::Videos as usize],
                };
                assert_eq!(in_places, wanted, "{said}");
                assert_eq!(in_stages, 1, "{said}");
            }
        }
    }
}

fn the_arrows_and_enter_open_every_place(screen: &mut Screen) {
    let overview = GuidePlace::Screen(Destination::Overview);
    let rows = rows();
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            if *style == UiStyle::Caderno && width < 960. {
                continue;
            }
            let said = format!("{style:?} at {width}");
            screen.open(*style, overview, width, height);
            let stops = screen.cx.update(|_, cx| layout::navigation_stops(cx));
            let row = |place: Destination| stops[place as usize].clone();
            let at = |screen: &mut Screen| screen.lit(TourAnchor::NavPlace(Destination::Overview));
            assert_eq!(screen.reach(&said, at), row(Destination::Overview));
            assert_eq!(screen.key("up", &said).0, row(rows[0]), "the first");
            for home in &rows[1..] {
                assert_eq!(screen.key("down", &said).0, row(*home), "{said}");
                // The rail shows its icons alone: the name comes beside one.
                assert_eq!(kit::named().is_some(), width < 960., "{said}, {home:?}");
            }
            let last = *rows.last().unwrap();
            assert_eq!(screen.key("down", &said).0, row(last), "the last");
            assert_eq!(screen.key("home", &said).0, row(rows[0]), "{said}");
            assert_eq!(screen.key("end", &said).0, row(last), "{said}");
            assert_eq!(place(screen), Destination::Overview, "moving opens nothing");

            // From an item that is not the current one, Tab leaves.
            screen.key("home", &said);
            screen.key("down", &said);
            assert!(!stops.contains(&screen.key("tab", &said).0), "{said}");
            assert_eq!(
                screen.key("shift-tab", &said).0,
                row(Destination::Overview),
                "{said}: back on the current one"
            );

            // The pointer only moving leaves the ring; a press takes it.
            let corner = gpui_kit::point(kit::fixed(width - 4.), kit::fixed(height - 4.));
            screen
                .cx
                .simulate_mouse_move(corner, None, Modifiers::none());
            assert!(seen::ring_shows(), "{said}");
            screen.cx.simulate_click(corner, Modifiers::none());
            assert!(!seen::ring_shows(), "{said}");

            screen.open(*style, overview, width, height);
            screen.reach(&said, at);
            for home in &rows[1..] {
                screen.key("down", &said);
                // These two open something else over or beside the screen.
                if matches!(home, Destination::Guide | Destination::Jobs) {
                    continue;
                }
                screen.enter();
                // Ideas wait in the showcase, and their entry opens on them.
                let opens = match home {
                    Destination::Research => Destination::Themes,
                    home => *home,
                };
                assert_eq!(place(screen), opens, "{said}");
                // Settings gives the keyboard to its own list.
                if *home != Destination::Settings {
                    let focus = screen.cx.update(|window, cx| window.focused(cx));
                    assert_eq!(focus, Some(row(*home)), "{said}, {home:?}: it stays there");
                }
            }
        }
    }
}

fn the_arrows_and_enter_open_every_stage(screen: &mut Screen) {
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            let said = format!("{style:?} at {width}");
            screen.open(*style, GuidePlace::Stage(Stage::Scenes), width, height);
            let stages = screen.cx.update(|_, cx| kit::stage_stops(cx));
            let strip = screen.cx.debug_bounds("stage-strip").expect("the strip");
            for _ in 0..200 {
                if stages.contains(&screen.key("tab", &said).0) {
                    break;
                }
            }
            let projects = screen
                .shell
                .read_with(screen.cx, |shell, _| shell.projects_for_tests());
            let stage = |screen: &mut Screen| {
                projects.read_with(screen.cx, |projects, _| projects.current_stage())
            };
            let mut before = screen.key("home", &said);
            assert_eq!(before.0, stages[0], "{said}");
            let (mut opened, mut named) = (Vec::new(), 0);
            loop {
                // The one after Clips opens the editor over it all.
                if opened.last() != Some(&Stage::Clips) || opened.contains(&Stage::Edit) {
                    screen.enter();
                    opened.extend(stage(screen));
                    let focus = screen.cx.update(|window, cx| window.focused(cx));
                    assert_eq!(
                        focus.as_ref(),
                        Some(&before.0),
                        "{said}, {opened:?}: it stays there"
                    );
                } else {
                    opened.push(Stage::Edit);
                }
                let next = screen.key("right", &said);
                named += usize::from(kit::named().is_some());
                assert!(strip.contains(&next.1.bounds.center()), "{said}: {next:?}");
                if next.0 == before.0 {
                    break;
                }
                before = next;
            }
            // A stage whose name had no room says it when reached.
            assert_eq!(named > 0, width < 960., "{said}: {named} named");
            let mut unlike = opened.clone();
            unlike.dedup();
            assert_eq!(opened, unlike, "{said}");
            assert!(opened.len() > 5, "{said}: {opened:?}");
        }
    }
}

/// A click on the menu's X closes it, and the button's name does not come
/// back over the screen until the pointer does.
fn the_menus_name_goes_with_the_menu(screen: &mut Screen) {
    let overview = GuidePlace::Screen(Destination::Overview);
    screen.open(
        UiStyle::Caderno,
        overview,
        crate::MIN_WIDTH,
        crate::MIN_HEIGHT,
    );
    let button = screen.cx.debug_bounds("nav-menu").unwrap().center();
    let rest = |screen: &mut Screen, by: f32| {
        kit::told();
        let at = button + gpui_kit::point(kit::fixed(by), kit::fixed(0.));
        screen.cx.simulate_mouse_move(at, None, Modifiers::none());
        let long = std::time::Duration::from_secs(2);
        screen.cx.executor().advance_clock(long);
        screen.cx.run_until_parked();
        !kit::told().is_empty()
    };
    assert!(rest(screen, 1.), "it says its name");
    for _ in 0..2 {
        screen.cx.simulate_click(button, Modifiers::none());
        screen.cx.run_until_parked();
        assert!(!rest(screen, 2.), "just pressed");
    }
    assert!(!rest(screen, 200.));
    assert!(rest(screen, 1.), "it says its name again");
}
