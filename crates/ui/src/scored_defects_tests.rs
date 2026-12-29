//! Small defects the scored review left (issue #975).

use bardo_app::bardo_domain::{ScenesForm, UiStyle};
use gpui_kit::prelude::*;
use gpui_kit::{Context, ScrollDelta, ScrollWheelEvent, TestAppContext, Window, div, point, size};

use crate::attention_tests::shell_on;
use crate::parts::Tile;
use crate::{headless, kit, layout};

/// The navigation hid its last places in a low window, with nothing that
/// said so.
#[gpui_kit::test]
fn the_navigation_fades_where_it_hides_places(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, cx) = shell_on(folder.path(), cx);
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(2000.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("nav-more-under").is_none(), "{style:?}");
        assert!(cx.debug_bounds("nav-more-over").is_none(), "{style:?}");

        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(420.)));
        cx.run_until_parked();
        let edge = cx.debug_bounds("nav-more-under");
        let edge = edge.unwrap_or_else(|| panic!("{style:?}: nothing says there is more"));
        assert!(cx.debug_bounds("nav-more-over").is_none(), "{style:?}");

        let wheel = |by: f32, cx: &mut gpui_kit::VisualTestContext| {
            cx.simulate_event(ScrollWheelEvent {
                position: edge.center(),
                delta: ScrollDelta::Pixels(point(kit::fixed(0.), kit::fixed(by))),
                ..ScrollWheelEvent::default()
            });
            cx.run_until_parked();
        };
        wheel(-3000., cx);
        assert!(cx.debug_bounds("nav-more-under").is_none(), "{style:?}");
        assert!(cx.debug_bounds("nav-more-over").is_some(), "{style:?}");
        wheel(3000., cx);

        // The row the keyboard is on may stand at the edge: it is seen.
        let faded = |cx: &mut gpui_kit::VisualTestContext| {
            cx.run_until_parked();
            f32::from(cx.debug_bounds("nav-more-under").unwrap().size.height)
        };
        let before = faded(cx);
        let reached = (0..30).any(|_| {
            cx.simulate_keystrokes("tab");
            faded(cx) < before / 2.
        });
        assert!(reached, "{style:?}: {before} px over the row in focus");
        cx.simulate_click(edge.center(), gpui_kit::Modifiers::default());
        assert_eq!(faded(cx), before, "{style:?}");
    }
}

/// A row of a list whose title takes `lines` at most.
struct Row(Option<usize>);

impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tile = Tile::new("row", std::rc::Rc::new(|_, _, _| {}));
        tile.title = Some("What a paid request that was sent and got no answer costs".into());
        tile.title_lines = self.0;
        div().w(kit::fixed(180.)).child(
            div()
                .debug_selector(|| "row-of-list".into())
                .child(layout::row_for_tests(tile, cx)),
        )
    }
}

/// The guide's index cut its longest names to one line.
#[gpui_kit::test]
fn a_rows_title_takes_the_lines_it_may(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
    });
    let mut height = |lines| {
        let (_, cx) = cx.add_window_view(|_, _| Row(lines));
        cx.debug_bounds("row-of-list").unwrap().size.height
    };
    let (one, two, all) = (height(Some(1)), height(Some(2)), height(None));
    assert!(one < two, "{one:?}, {two:?}");
    assert!(two < all, "{two:?}, {all:?}");
}

/// A text in a box of `lines` lines, with the layer that says the whole.
struct Said(&'static str, usize);

impl Render for Said {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let said = div().relative().w(kit::fixed(120.)).min_w_0();
        // The window stretches what it shows; the box is as high as its text.
        div().child(
            match self.1 {
                1 => said.truncate(),
                most => said.line_clamp(most).text_ellipsis(),
            }
            .child(self.0)
            .child(kit::whole_when_cut("said", self.0.into())),
        )
    }
}

#[gpui_kit::test]
fn the_tooltip_says_the_whole_only_of_what_is_cut(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
    });
    let mut cut = |text, lines| {
        let (_, cx) = cx.add_window_view(|_, _| Said(text, lines));
        cx.debug_bounds("whole-when-cut").is_some()
    };
    let (short, two, long) = (
        "A probe",
        "A probe that went out past",
        "A probe that went out past the last planet and has not said a word \
         since the winter it was built in, to anyone who still listens",
    );
    assert!(!cut(short, 1));
    assert!(cut(two, 1));
    assert!(!cut(two, 2));
    assert!(cut(long, 1));
    assert!(cut(long, 2));
}
