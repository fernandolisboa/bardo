//! Small defects the reviews of the empty screens and of the first use
//! left (issue #940).

use std::path::PathBuf;

use bardo_app::bardo_domain::{ScenesForm, UiLanguage, UiStyle};
use bardo_app::{Destination, GuidePlace, ShowcasePlace};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{Context, TestAppContext, Window, size};

use crate::attention_tests::{shell_at_first, shell_on};
use crate::kit::Tone;
use crate::{headless, kit, layout};

/// A column that starts its children at the left, with a notice in it.
struct Column;

impl Render for Column {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = "Idea added. Rank the ideas to see where it lands.";
        v_flex()
            .w(kit::fixed(180.))
            .items_start()
            .child(kit::notice(Tone::Success, text, cx).debug_selector(|| "column-notice".into()))
    }
}

#[gpui_kit::test]
fn a_notice_wraps_in_a_column_that_starts_at_the_left(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Column);
    let said = cx.debug_bounds("column-notice").unwrap();
    assert!(said.size.width <= kit::fixed(180.), "{said:?}");
}

/// The bar for the file the installer was given said its whole path, up to
/// seven lines of it.
#[gpui_kit::test]
fn the_installers_file_is_said_by_its_name(cx: &mut TestAppContext) {
    let mut bardo = headless::bardo();
    let folder: PathBuf = std::iter::repeat_n("a folder with a long name", 9).collect();
    bardo.offer_settings_file(folder.join("mine.bardo-settings"));
    let (_, cx) = shell_at_first(bardo, cx);
    let mut tallest = kit::fixed(0.);
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
        cx.run_until_parked();
        let said = cx.debug_bounds("settings-offer-text").expect("the bar");
        tallest = tallest.max(said.size.height);
    }
    // The tests' font is wider than the app's: five of its
    // lines, where the path took over twenty.
    assert!(tallest < kit::fixed(130.), "{tallest:?}");
}

/// A narrow window cut World's title down to two letters: its kinds, whose
/// names are long, take a line of their own first.
#[gpui_kit::test]
fn worlds_title_is_whole_in_a_narrow_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    // The longer names.
    bardo.update(cx, |bardo, cx| {
        bardo.set_ui_language(UiLanguage::PtBr).unwrap();
        cx.notify();
    });
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        for width in [640., 1260.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
            for place in [Destination::World, Destination::Styles] {
                shell.update_in(cx, |shell, window, cx| {
                    let place = ShowcasePlace::Place(GuidePlace::Screen(place));
                    shell.show_place(place, window, cx);
                });
                cx.run_until_parked();
                let (shown, needs) = kit::title_on_screen();
                assert!(shown + 0.5 >= needs, "{place:?}, {style:?} at {width}");
                let end = f32::from(cx.debug_bounds("header-end").unwrap().right());
                assert!(width - end < 40., "{place:?}, {style:?}: ends at {end}");
            }
        }
    }
}

/// A line that says how long ago something was.
struct Aged(gpui_kit::Entity<bardo_app::Bardo>, std::time::SystemTime);

impl Render for Aged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.0.read(cx);
        let line = gpui_kit::div().child(bardo.time_ago(self.1));
        gpui_kit::div().child(kit::dated("aged", line, bardo, self.1))
    }
}

/// An age is rounded: the pointer on it reads the exact day and time.
#[gpui_kit::test]
fn an_age_tells_its_exact_time(cx: &mut TestAppContext) {
    let bardo = cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
        cx.new(|_| bardo)
    });
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 86_400);
    let exact = bardo.read_with(cx, |bardo, _| bardo.exact_time(at));
    let (_, cx) = cx.add_window_view(|_, _| Aged(bardo, at));
    kit::told();
    for x in [4., 5.] {
        let on = gpui_kit::point(kit::fixed(x), kit::fixed(4.));
        cx.simulate_mouse_move(on, None, gpui_kit::Modifiers::none());
    }
    let long = std::time::Duration::from_secs(2);
    cx.executor().advance_clock(long);
    cx.run_until_parked();
    assert_eq!(kit::told(), [exact]);
}

/// A row to pick whose title may be cut, with an age at its end.
struct AgedPick(gpui_kit::Entity<bardo_app::Bardo>, std::time::SystemTime);

const LONG: &str = "The whales that sing in the dark, and who listens";

impl Render for AgedPick {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.0.read(cx);
        let line = gpui_kit::div()
            .debug_selector(|| "age".into())
            .child(bardo.time_ago(self.1));
        let end = kit::dated("aged", line, bardo, self.1).into_any_element();
        let row = kit::choice_row("pick", LONG, None, Some(end), |_, _| (), window, cx);
        gpui_kit::div().child(gpui_kit::div().w(kit::fixed(260.)).child(row))
    }
}

/// The title's tooltip lay over the whole row, and the age under it said
/// nothing.
#[gpui_kit::test]
fn a_cut_title_leaves_the_age_beside_it_its_own_tooltip(cx: &mut TestAppContext) {
    let bardo = cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
        kit::init_stops(cx);
        cx.new(|_| bardo)
    });
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 86_400);
    let exact = bardo.read_with(cx, |bardo, _| bardo.exact_time(at));
    let (_, cx) = cx.add_window_view(|_, _| AgedPick(bardo, at));
    let title = cx.debug_bounds("whole-when-cut").expect("the title is cut");
    let age = cx.debug_bounds("age").unwrap();
    for (place, says) in [(age.center(), exact.as_str()), (title.center(), LONG)] {
        kit::told();
        for by in [0., 1.] {
            let on = place + gpui_kit::point(kit::fixed(by), kit::fixed(0.));
            cx.simulate_mouse_move(on, None, gpui_kit::Modifiers::none());
        }
        let long = std::time::Duration::from_secs(2);
        cx.executor().advance_clock(long);
        cx.run_until_parked();
        assert_eq!(kit::told().last().map(String::as_str), Some(says));
    }
}
