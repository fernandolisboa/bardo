//! What Tab reaches is in sight on real screens, in each interface style
//! (issue #886). The kit's own test goes through every kind of control;
//! this one is for what a screen puts around them, and is kept short.

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{Destination, GuidePlace, ShowcasePlace};
use gpui_kit::{Modifiers, TestAppContext, size};

use crate::attention_tests::shell_on;
use crate::kit::reach::seen;
use crate::{kit, layout};

#[gpui_kit::test]
fn tab_keeps_the_focus_in_sight_on_every_kind_of_screen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let (width, height) = (kit::fixed(crate::MIN_WIDTH), kit::fixed(crate::MIN_HEIGHT));
    cx.simulate_resize(size(width, height));
    for (style, place, inspector) in [
        (
            UiStyle::Caderno,
            GuidePlace::Screen(Destination::Performance),
            false,
        ),
        (UiStyle::Bancada, GuidePlace::Stage(Stage::Publish), false),
        (UiStyle::Palco, GuidePlace::Stage(Stage::Scenes), true),
    ] {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        shell.update_in(cx, |shell, window, cx| {
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        // Only drawn: letting the jobs run would measure a video's sound.
        let draw = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        };
        draw(cx);
        if inspector {
            let open = cx.debug_bounds("inspector-open").expect("its button");
            cx.simulate_click(open.center(), Modifiers::default());
            draw(cx);
            assert!(cx.debug_bounds("inspector-over").is_some());
        }
        cx.update(|window, cx| window.blur(cx));

        let mut first = None;
        let mut scrolled = 0;
        for stop in 1.. {
            assert!(stop < 200, "Tab never came back round on {place:?}");
            let seen = seen::tab(false, cx);
            let focus = cx.update(|window, cx| window.focused(cx));
            if first.is_some() && first == focus {
                break;
            }
            first = first.or(focus);
            let said = format!("stop {stop} of {place:?} in {style:?}");
            let seen = seen.unwrap_or_else(|| panic!("{said} says where it is"));
            // A bar that never scrolls may cut the ring of a button as tall
            // as itself.
            assert!(!seen.scrolls || seen.in_sight(), "{seen:?} at {said}");
            scrolled += usize::from(seen.scrolls);
        }
        assert!(scrolled > 1, "{scrolled} stops in a scroll of {place:?}");
    }
}
