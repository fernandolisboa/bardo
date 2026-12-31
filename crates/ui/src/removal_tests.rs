//! The archive and delete dialog has the keyboard while it is open, by
//! whatever way it opened, and gives it back as it closes (#1010).

use bardo_app::GuidePlace;
use bardo_app::bardo_domain::{Stage, UiStyle};
use gpui_kit::{Bounds, Modifiers, Pixels, ScrollDelta, ScrollWheelEvent, TestAppContext, point};

use crate::attention_tests::shell_on;
use crate::covered_tests::Screen;
use crate::kit;
use crate::leaving_project_tests::{on, open_name, redraw};

/// The archive and the delete rows of a menu, from its last one.
const ARCHIVE: usize = 2;
const DELETE: usize = 1;

fn dialog(screen: &mut Screen) -> Option<Bounds<Pixels>> {
    redraw(screen);
    screen.cx.debug_bounds("removal")
}

fn focused(screen: &mut Screen) -> Bounds<Pixels> {
    redraw(screen);
    let seen = (screen.cx).update(|window, cx| kit::reach::seen::focused(window, cx));
    seen.expect("a control has the keyboard").bounds
}

fn is_on(screen: &mut Screen, id: &'static str) -> bool {
    // Both of the same frame: what comes between two moves it.
    let focused = focused(screen);
    let at = screen.cx.debug_bounds(id);
    let at = at.unwrap_or_else(|| panic!("no {id} on screen"));
    at.contains(&focused.center())
}

/// Opens the menu `menu` and picks its row `from_last`, by key or by click
/// on the button and Enter on the row.
fn pick(screen: &mut Screen, menu: &'static str, from_last: usize, by_key: bool) {
    redraw(screen);
    let at = screen.cx.debug_bounds(menu);
    let at = at.unwrap_or_else(|| panic!("no {menu} on screen"));
    if by_key {
        // A notice may come over it meanwhile: it is looked for where it is.
        screen.reach(menu, |screen| screen.cx.debug_bounds(menu));
        screen.enter();
    } else {
        // A click leaves the keyboard where it was: here, nowhere.
        screen.cx.update(|window, cx| window.blur(cx));
        redraw(screen);
        screen.cx.simulate_click(at.center(), Modifiers::none());
        screen.cx.run_until_parked();
    }
    redraw(screen);
    screen.cx.simulate_keystrokes("down");
    for _ in 0..from_last {
        screen.cx.simulate_keystrokes("up");
    }
    screen.enter();
}

/// Tab and Shift+Tab go round inside the open dialog.
fn stays_inside(screen: &mut Screen, said: &str) {
    for key in ["tab", "shift-tab"] {
        for _ in 0..4 {
            let dialog = dialog(screen).expect("the dialog");
            let at = focused(screen).center();
            assert!(dialog.contains(&at), "{said}: {key} left the dialog");
            screen.cx.simulate_keystrokes(key);
            screen.cx.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn a_projects_dialogs_take_the_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    for style in UiStyle::ALL {
        let overview = GuidePlace::Screen(bardo_app::Destination::Overview);
        screen.open(*style, overview, 1260., 780.);
        switcher.update_in(screen.cx, |it, window, cx| it.show(window, cx));
        screen.cx.run_until_parked();
        let ways: &[bool] = match style {
            UiStyle::Bancada => &[true, false],
            _ => &[true],
        };
        for &by_key in ways {
            let said = format!("{style:?}, archive, by key: {by_key}");
            pick(&mut screen, "project-more", ARCHIVE, by_key);
            assert!(dialog(&mut screen).is_some(), "{said}");
            assert!(!is_on(&mut screen, "removal-confirm"), "{said}");
            stays_inside(&mut screen, &said);
            screen.cx.simulate_keystrokes("escape");
            screen.cx.run_until_parked();
            assert!(dialog(&mut screen).is_none(), "{said}");
            assert!(is_on(&mut screen, "project-more"), "{said}: back");

            let said = format!("{style:?}, delete, by key: {by_key}");
            pick(&mut screen, "project-more", DELETE, by_key);
            assert!(dialog(&mut screen).is_some(), "{said}");
            // It starts on the name: what is typed goes there.
            screen.cx.simulate_input("not its name");
            switcher.read_with(screen.cx, |it, cx| {
                assert_eq!(it.typed_for_tests(cx).as_deref(), Some("not its name"));
            });
            stays_inside(&mut screen, &said);
            if by_key {
                while !is_on(&mut screen, "removal-cancel") {
                    screen.cx.simulate_keystrokes("tab");
                }
                screen.enter();
            } else {
                screen.cx.simulate_keystrokes("escape");
                screen.cx.run_until_parked();
            }
            assert!(dialog(&mut screen).is_none(), "{said}");
            assert!(is_on(&mut screen, "project-more"), "{said}: back");
        }
        switcher.update_in(screen.cx, |it, window, cx| it.put_away(window, cx));
    }

    // Archived by the keyboard alone.
    let before = open_name(&mut screen);
    switcher.update_in(screen.cx, |it, window, cx| it.show(window, cx));
    screen.cx.run_until_parked();
    pick(&mut screen, "project-more", ARCHIVE, true);
    while !is_on(&mut screen, "removal-confirm") {
        screen.cx.simulate_keystrokes("tab");
    }
    screen.enter();
    assert_ne!(open_name(&mut screen), before);

    // From the archived projects, back on the row's button.
    switcher.update_in(screen.cx, |it, window, cx| {
        it.show(window, cx);
    });
    let archived = |screen: &mut Screen| {
        redraw(screen);
        let row = screen.cx.debug_bounds("project-archived").expect("the row");
        screen.reach("the archived projects", |_| Some(row));
        screen.enter();
    };
    archived(&mut screen);
    assert!(is_on(&mut screen, "project-back"), "in the list");
    screen.enter();
    assert!(is_on(&mut screen, "project-archived"), "out of it");
    screen.enter();
    let bin = |screen: &mut Screen| {
        redraw(screen);
        let bin = screen.cx.debug_bounds("project-delete").expect("Delete");
        screen.reach("the bin", |_| Some(bin));
        screen.enter();
    };
    bin(&mut screen);
    stays_inside(&mut screen, "archived");
    screen.cx.simulate_keystrokes("escape");
    screen.cx.run_until_parked();
    assert!(dialog(&mut screen).is_none());
    assert!(is_on(&mut screen, "project-delete"), "back on its row");
}

#[gpui_kit::test]
fn a_videos_dialogs_take_the_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    on(&mut screen, bardo_app::Destination::Overview);
    for style in UiStyle::ALL {
        screen.open(*style, GuidePlace::Stage(Stage::Script), 1260., 780.);
        let ways: &[(usize, bool)] = match style {
            UiStyle::Bancada => &[
                (ARCHIVE, true),
                (DELETE, true),
                (ARCHIVE, false),
                (DELETE, false),
            ],
            _ => &[(ARCHIVE, true)],
        };
        for &(row, by_key) in ways {
            let said = format!("{style:?}, row {row} from the last, by key: {by_key}");
            pick(&mut screen, "video-more", row, by_key);
            assert!(dialog(&mut screen).is_some(), "{said}");
            assert!(!is_on(&mut screen, "removal-confirm"), "{said}");
            stays_inside(&mut screen, &said);
            screen.cx.simulate_keystrokes("escape");
            screen.cx.run_until_parked();
            assert!(dialog(&mut screen).is_none(), "{said}");
            assert!(is_on(&mut screen, "video-more"), "{said}: back");
        }
    }

    // On a scrolled page the dialog comes into sight from its title on, not
    // only what has the keyboard; the name comes into sight as it is typed.
    for style in UiStyle::ALL {
        screen.open(*style, GuidePlace::Stage(Stage::Script), 1260., 780.);
        screen.open(*style, GuidePlace::Stage(Stage::Render), 640., 600.);
        for row in [ARCHIVE, DELETE] {
            let said = format!("{style:?}, row {row}");
            for _ in 0..3 {
                redraw(&mut screen);
                screen.cx.simulate_event(ScrollWheelEvent {
                    position: point(kit::fixed(460.), kit::fixed(480.)),
                    delta: ScrollDelta::Pixels(point(kit::fixed(0.), kit::fixed(-3000.))),
                    ..Default::default()
                });
            }
            pick(&mut screen, "video-more", row, true);
            for _ in 0..4 {
                redraw(&mut screen);
            }
            let card = screen.cx.debug_bounds("removal-card").expect("the card");
            let header = screen.cx.debug_bounds("video-more").expect("the header");
            assert!(card.top() >= header.bottom(), "{said}: {card:?}");
            if row == DELETE {
                screen.cx.simulate_input("not");
                for _ in 0..3 {
                    redraw(&mut screen);
                }
                let field = focused(&mut screen);
                assert!(field.bottom() <= kit::fixed(600.), "{said}: {field:?}");
            } else {
                assert!(card.bottom() <= kit::fixed(600.), "{said}: {card:?}");
            }
            screen.cx.simulate_keystrokes("escape");
            screen.cx.run_until_parked();
        }
    }
}
