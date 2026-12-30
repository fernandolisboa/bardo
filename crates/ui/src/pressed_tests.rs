//! Rows and choices drawn by their screen, with the keyboard alone (#1016).

use bardo_app::bardo_domain::UiStyle;
use bardo_app::{Destination, GuidePlace};
use gpui_kit::TestAppContext;

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::headless;

#[gpui_kit::test]
fn a_video_a_project_and_a_color_are_picked_by_key(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let project = bardo.open_project().unwrap().expect("a project is open").id;
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        for (place, row) in [
            (Destination::Videos, "video-list-row-0"),
            (Destination::Overview, "overview-video-0"),
        ] {
            screen.open(*style, GuidePlace::Screen(place), 1260., 780.);
            let said = format!("{style:?}, {row}");
            let mut met = std::collections::BTreeSet::new();
            screen.round("tab", &said, |screen, _, _| {
                met.extend((0..12).filter(|n| {
                    let row: String = format!("video-list-row-{n}");
                    screen.is_on(Box::leak(row.into_boxed_str()))
                }));
            });
            // In progress and published: a list each, one stop each.
            assert!(met.len() <= 2, "{said}: {met:?}");
            screen.tab_to(row);
            screen.press("enter");
            let gone = screen.cx.debug_bounds(row).is_none();
            assert!(gone, "{style:?}: {row} opens its video");
        }
    }

    let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    let named: &'static str = Box::leak(format!("project-row-{project}").into_boxed_str());
    switcher.update_in(screen.cx, |it, window, cx| it.show(window, cx));
    screen.cx.run_until_parked();
    screen.tab_to(named);
    screen.press("space");
    let closed = switcher.read_with(screen.cx, |it, _| !it.is_open());
    assert!(closed, "the project's row picks it");

    switcher.update_in(screen.cx, |it, window, cx| it.new_for_tests(window, cx));
    screen.cx.run_until_parked();
    let picked = switcher.read_with(screen.cx, |it, _| it.color_for_tests());
    let at: &'static str = Box::leak(format!("project-color-{}", picked.code()).into_boxed_str());
    screen.tab_to(at);
    screen.press("right space");
    let now = switcher.read_with(screen.cx, |it, _| it.color_for_tests());
    assert_ne!(now, picked);
}
