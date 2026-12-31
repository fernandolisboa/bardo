//! The last look defects of the final scored review (issue #1021).

use std::rc::Rc;

use bardo_app::bardo_domain::{TourId, UiLanguage, UiStyle};
use bardo_app::{Destination, GuidePlace, Text};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, SharedString, TestAppContext, VisualTestContext, Window, div, size,
};

use crate::attention_tests::shell_on;
use crate::leading_tests::open;
use crate::parts::Action;
use crate::{headless, kit, layout};

/// In a wide window Tab reaches the title bar's search and its jobs line,
/// and Enter opens each.
#[gpui_kit::test]
fn the_title_bars_search_and_jobs_are_tab_stops(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Overview), cx);
    let over = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        shell.read_with(cx, |shell, cx| shell.over_for_tests(cx))
    };
    let enter = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
    };
    for style in UiStyle::ALL {
        cx.update(|window, cx| {
            layout::show(*style, style.scenes(), cx);
            window.blur(cx);
        });
        cx.run_until_parked();
        let (mut palette, mut jobs) = (0, 0);
        for _ in 0..5 {
            cx.simulate_keystrokes("tab");
            let before = over(cx);
            enter(cx);
            let after = over(cx);
            if after.0 {
                palette += 1;
                cx.simulate_keystrokes("escape");
                cx.run_until_parked();
                assert!(!over(cx).0, "{style:?}");
            } else if after.1 != before.1 {
                jobs += 1;
                enter(cx);
                assert_eq!(over(cx), before, "{style:?}: the ring stays on it");
            } else {
                // A menu, or the way home.
                cx.simulate_keystrokes("escape");
            }
        }
        assert_eq!((palette, jobs), (1, 1), "{style:?}");
    }
}

/// A figure in a card of the width of a page's four.
struct Figures(&'static [(&'static str, Option<&'static str>)]);

impl Render for Figures {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values: Vec<AnyElement> = (self.0.iter())
            .map(|(value, beside)| {
                let beside = beside.map(SharedString::from);
                div()
                    .w(kit::fixed(180.))
                    .debug_selector(move || format!("figure-{value}"))
                    .child(layout::figure_beside_for_tests((*value).into(), beside, cx))
                    .into_any_element()
            })
            .collect();
        div().flex().items_start().children(values)
    }
}

/// A word stands as high as the numbers beside it, and so does a number
/// with its unit.
#[gpui_kit::test]
fn a_word_and_a_unit_do_not_make_a_figure_smaller(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
    });
    let row: &[_] = &[("0:28", None), ("On", None), ("−19.1", Some("LUFS"))];
    let (_, cx) = cx.add_window_view(|_, _| Figures(row));
    cx.simulate_resize(size(kit::fixed(900.), kit::fixed(300.)));
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, style.scenes(), cx));
        cx.run_until_parked();
        let high = |name, cx: &mut VisualTestContext| cx.debug_bounds(name).unwrap().size.height;
        let number = high("figure-0:28", cx);
        for other in ["figure-On", "figure-−19.1"] {
            let other_high = high(other, cx);
            assert!(
                (other_high - number).abs() <= kit::fixed(1.),
                "{style:?}, {other}: {other_high:?} beside {number:?}"
            );
        }
    }
}

/// Each variable of a template is one piece in its text area, and the text
/// is the one that was loaded.
#[gpui_kit::test]
fn a_templates_variables_are_whole_and_its_text_the_same(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Templates), cx);
    let templates = shell.read_with(cx, |shell, _| shell.templates_for_tests());
    let (instructions, prompt) =
        templates.read_with(cx, |templates, _| templates.fields_for_tests());
    for field in [&instructions, &prompt] {
        field.read_with(cx, |field, _| {
            let words = field.content();
            assert_eq!(words.text(), &field.value());
            assert_eq!(words.tokens().len(), field.value().matches("{{").count());
        });
    }
    let whole = prompt.read_with(cx, |field, _| field.value());
    let first = prompt.read_with(cx, |field, _| field.content().tokens()[0].range());
    // One key deletes a variable whole, and an undo brings it back.
    prompt.update_in(cx, |field, window, cx| {
        field.focus(window, cx);
        field.set_selected_range(first.end..first.end, cx);
    });
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    let left = format!("{}{}", &whole[..first.start], &whole[first.end..]);
    assert_eq!(
        prompt.read_with(cx, |field, _| field.value()).as_ref(),
        left
    );
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    assert_eq!(prompt.read_with(cx, |field, _| field.value()), whole);
    // Nothing was typed: nothing is to be saved.
    assert!(cx.debug_bounds("revert-template").is_none());
}

/// In both languages the tour's card about the open video is as short as
/// the others.
#[test]
fn the_tour_of_a_video_is_short() {
    for language in UiLanguage::ALL {
        let texts = bardo_app::Catalog::load(language);
        let said = texts.get(Text::TourStepBody(TourId::Projects, "switcher"));
        let words = said.split_whitespace().count();
        assert!(words <= 50, "{language:?}: {words}");
    }
}

/// A free next step and one with words about its price, as Caderno's rows
/// draw them in a narrow window.
struct NextSteps;

impl Render for NextSteps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |name: &'static str, price: Option<&'static str>, cx: &App| {
            let action = Action::new(name, "Continue", kit::Rank::Quiet, Rc::new(|_, _, _| ()))
                .estimate(price.map(SharedString::from));
            div()
                .debug_selector(move || format!("row-{name}"))
                .child(kit::action_icon_priced(&action, cx))
        };
        div()
            .flex()
            .items_start()
            .child(step("free", None, cx))
            .child(step("priced", Some("about $0.01"), cx))
    }
}

/// What a next step will cost is on screen, not only in a tooltip.
#[gpui_kit::test]
fn a_next_step_drawn_as_an_arrow_shows_its_price(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Caderno, crate::appearance::Choices::of(&bardo), cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| NextSteps);
    cx.run_until_parked();
    let wide = |name, cx: &mut VisualTestContext| cx.debug_bounds(name).unwrap().size.width;
    let (free, priced) = (wide("row-free", cx), wide("row-priced", cx));
    assert!(priced > free * 2., "{priced:?} beside {free:?}");
}
