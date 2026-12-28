//! A page has one left edge (issue #867): the header, the tabs and
//! what the page holds start at it, in every style and at every width.

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{Destination, GuidePlace, SettingsTab, ShowcasePlace};
use gpui_kit::{Pixels, TestAppContext, size};

use crate::shell::Shell;
use crate::{appearance, kit, layout};

/// The widths the interface is reviewed at, in px.
const WIDTHS: [f32; 4] = [640., 1000., 1260., 1920.];

/// One page of each kind: a screen with a title alone, one with a leading
/// button, one with crumbs and tabs, a stage of a video, and Settings.
/// Laying out every place at every width takes minutes in a debug build;
/// the look walk is what goes through them all.
const PAGES: [GuidePlace; 5] = [
    GuidePlace::Screen(Destination::Overview),
    GuidePlace::Screen(Destination::Videos),
    GuidePlace::Screen(Destination::Costs),
    GuidePlace::Stage(Stage::Capture),
    GuidePlace::Settings(SettingsTab::Appearance),
];

#[gpui_kit::test]
fn a_page_has_one_left_edge_in_bancada(cx: &mut TestAppContext) {
    one_left_edge(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn a_page_has_one_left_edge_in_palco(cx: &mut TestAppContext) {
    one_left_edge(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn a_page_has_one_left_edge_in_caderno(cx: &mut TestAppContext) {
    one_left_edge(UiStyle::Caderno, cx);
}

fn one_left_edge(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        crate::editor::init(cx);
        crate::guide_screen::init(cx);
        crate::appearance_panel::init(cx);
        crate::command_palette::init(cx);
        crate::kit::init_stops(cx);
        layout::follow(&bardo, cx);
    });
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(bardo, window, cx));
    shell.update(cx, |shell, cx| shell.prepare_showcase(cx));

    cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
    for page in PAGES {
        let place = ShowcasePlace::Place(page);
        shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
        cx.run_until_parked();
        for width in WIDTHS {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
            cx.run_until_parked();
            let mut left = |part| cx.debug_bounds(part).map(|part| part.left());
            let said = format!("{page:?} in {style:?}, {width} px wide");
            let Some(content) = left("page-content") else {
                // Where it has the room, a place of Settings is a record
                // beside the list of places.
                assert!(
                    matches!(page, GuidePlace::Settings(_)) && width > WIDTHS[0],
                    "no page: {said}"
                );
                continue;
            };
            // What is read stands in the middle of a window of the largest
            // class (#901).
            if matches!(page, GuidePlace::Stage(_)) && width == WIDTHS[3] {
                assert!(left("screen-start") < Some(content), "{said}");
                continue;
            }
            assert_eq!(left("screen-start"), Some(content), "the header of {said}");
            for tabs in ["place-tabs-0", "section-tabs-0"] {
                let start: Option<Pixels> = left(tabs);
                assert!(
                    start.is_none_or(|start| start == content),
                    "{tabs} of {said}"
                );
            }
        }
    }
}
