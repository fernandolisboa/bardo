//! The keyboard's focus stays in sight, and nothing else scrolls
//! (issue #886).

use std::path::Path;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::SelectState;
use gpui_kit::{
    Bounds, Context, FocusHandle, ListAlignment, ListState, Modifiers, ScrollDelta,
    ScrollWheelEvent, TestAppContext, VisualTestContext, list, point, size,
};

use super::choice_tests::sources;
use super::reach::seen::tab;
use super::tests::init;
use super::*;

#[derive(Clone)]
struct Voice(SharedString);

impl SearchableListItem for Voice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.0.clone()
    }

    fn value(&self) -> &SharedString {
        &self.0
    }
}

/// One of each control the keyboard reaches, far apart in a page that
/// scrolls, two of them in a scroll inside it.
struct Page {
    home: FocusHandle,
    line: Entity<InputState>,
    area: Entity<TextareaState>,
    voices: Entity<SelectState<SearchableVec<Voice>>>,
    outer: ScrollHandle,
    inner: ScrollHandle,
    rows: ListState,
}

/// The controls of [`Page`].
const STOPS: usize = 13;

impl Page {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let voices = SearchableVec::new(vec![Voice("Archivist".into())]);
        Self {
            home: cx.focus_handle(),
            line: cx.new(|cx| InputState::new(window, cx)),
            area: cx.new(|cx| TextareaState::new(window, cx).rows(20)),
            voices: cx.new(|cx| SelectState::new(voices, None, window, cx)),
            outer: ScrollHandle::new(),
            inner: ScrollHandle::new(),
            rows: ListState::new(2, ListAlignment::Top, fixed(400.)),
        }
    }
}

fn far() -> Div {
    div().flex_none().h(fixed(400.))
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reach::begin_frame(&self.home, window, cx);
        let plain = |id: &'static str| button(id, id, Rank::Secondary);
        let within = v_flex()
            .id("inner")
            .flex_none()
            .h(fixed(120.))
            .scrolls_y()
            .track_scroll(&self.inner)
            // Its lines are not as high as the window's.
            .text_body()
            .p_2()
            .child(plain("within-first"))
            .child(far())
            .child(plain("within-last"));
        // One no screen keeps a handle for.
        let own = v_flex()
            .id("own")
            .flex_none()
            .h(fixed(120.))
            .p_2()
            .scrolls_y()
            .child(far())
            .child(plain("own-last"));
        // GPUI draws the rows in sight alone, each of them whole.
        let rows = list(self.rows.clone(), move |row, _, _| match row {
            0 => v_flex()
                .p_2()
                .items_start()
                .gap(fixed(150.))
                .child(plain("row-first"))
                .child(plain("row-last"))
                .into_any_element(),
            _ => far().into_any_element(),
        });
        let rows = div()
            .flex_none()
            .w_full()
            .h(fixed(120.))
            .child(reach::follows(rows.size_full(), &self.rows));
        v_flex()
            .id("outer")
            .track_focus(&self.home)
            .size_full()
            .scrolls_y()
            .track_scroll(&self.outer)
            // Room for a ring at the page's edge, as every screen has.
            .p_2()
            .items_start()
            .child(plain("first"))
            .child(far())
            .child(icon_button("icon", IconName::Close, "Close", Rank::Quiet))
            .child(far())
            .child(within)
            .child(far())
            .child(own)
            .child(far())
            .child(rows)
            .child(far())
            .child(input(&self.line).called("Line"))
            .child(far())
            .child(text_area(&self.area).called("Area"))
            .child(far())
            .child(crate::kit::with_label("Voice", select(&self.voices)))
            .child(far())
            .child(checkbox("check", "Check", false))
            .child(far())
            .child(choice(
                "choice",
                "Choice",
                false,
                far(),
                |_, _| {},
                window,
                cx,
            ))
            .child(far())
            .child(segmented(
                "segments",
                vec!["One"],
                Some(0),
                |_, _, _| {},
                cx,
            ))
            .child(far())
    }
}

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    init(cx);
    let (page, cx) = cx.add_window_view(Page::new);
    cx.simulate_resize(size(fixed(500.), fixed(300.)));
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn tab_and_shift_tab_keep_the_focus_in_sight(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let at = |cx: &mut VisualTestContext| page.read_with(cx, |page, _| page.outer.offset().y);
    for back in [false, true] {
        let mut stops = Vec::new();
        let mut highest = fixed(-10_000.);
        for stop in 0..STOPS {
            let said = format!("stop {stop}, back: {back}");
            let seen = tab(back, cx).unwrap_or_else(|| panic!("{said} says where it is"));
            assert!(seen.in_sight(), "{seen:?} at {said}");
            let focus = cx.update(|window, cx| window.focused(cx));
            assert!(!stops.contains(&focus), "{said} was reached before");
            stops.push(focus);
            highest = highest.max(at(cx));
        }
        // Both ways end on the last of the page, by way of its top.
        assert!(highest > fixed(-10.), "back: {back}, {highest:?}");
        assert!(at(cx) < fixed(-3000.), "back: {back}");
    }
}

/// Something the page scrolled to stays where the user then puts it.
#[gpui_kit::test]
fn the_users_own_scrolling_is_left_alone(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    tab(false, cx);
    tab(false, cx);
    let moved = page.read_with(cx, |page, _| page.outer.offset());
    assert!(moved.y < fixed(0.), "Tab scrolled to the second");

    page.read_with(cx, |page, _| {
        page.outer.set_offset(point(fixed(0.), fixed(-900.)))
    });
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }
    let kept = page.read_with(cx, |page, _| page.outer.offset());
    assert_eq!(kept.y, fixed(-900.));
}

#[gpui_kit::test]
fn a_click_never_scrolls(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    // The field peeks in at the bottom, most of it out of sight.
    for _ in 0..8 {
        tab(false, cx);
    }
    let seen = tab(true, cx)
        .and_then(|_| tab(false, cx))
        .expect("the field");
    let (top, bottom) = (seen.bounds.top(), fixed(300.));
    page.read_with(cx, |page, _| {
        let at = page.outer.offset();
        page.outer
            .set_offset(at + point(fixed(0.), bottom - top - fixed(12.)));
    });
    cx.update(|window, cx| {
        window.blur(cx);
        window.refresh();
    });
    let before = page.read_with(cx, |page, _| page.outer.offset());
    cx.simulate_click(point(fixed(60.), fixed(295.)), Modifiers::default());
    cx.run_until_parked();
    let line = page.read_with(cx, |page, _| page.line.clone());
    assert!(
        cx.update(|window, cx| holds_focus(&line, window, cx)),
        "the click reached the field"
    );
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    assert_eq!(page.read_with(cx, |page, _| page.outer.offset()), before);
}

/// A scroll of GPUI's own leaves what the keyboard reaches out of sight.
#[test]
fn every_scroll_is_the_kits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let own = root.join("kit").join("reach.rs");
    let this = root.join("kit").join("reach_tests.rs");
    let found: Vec<_> = files
        .iter()
        .filter(|path| **path != own && **path != this)
        .filter(|path| {
            let source = std::fs::read_to_string(path).unwrap();
            [
                ".overflow_scroll()",
                ".overflow_x_scroll()",
                ".overflow_y_scroll()",
            ]
            .iter()
            .any(|scroll| source.contains(scroll))
                || (source.contains("ListState::new(") && !source.contains("kit::follows("))
        })
        .collect();
    assert!(
        found.is_empty(),
        "scroll with `scrolls_y()`, `scrolls_x()` or `follows()` (kit/reach.rs) in {found:?}"
    );
}

/// The library's own says nowhere where it is, so no scroll follows it.
#[test]
fn every_button_and_checkbox_is_the_kits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let kit = root.join("kit");
    let found: Vec<_> = files
        .iter()
        .filter(|path| !path.starts_with(&kit))
        .filter(|path| {
            let source = std::fs::read_to_string(path).unwrap();
            [
                "component::button::Button;",
                "component::button::Button ",
                "component::button::Button,",
                "component::button::Button>",
                "component::button::{Button,",
                "component::checkbox::Checkbox",
            ]
            .iter()
            .any(|own| source.contains(own))
        })
        .collect();
    assert!(
        found.is_empty(),
        "take `kit::Button` and `kit::Checkbox` in {found:?}"
    );
}

/// A ring that something would cut closes inside it (#931); of a control
/// that is itself out of sight, nothing is made up.
#[test]
fn a_ring_closes_inside_what_would_cut_it() {
    let at = |left: f32, top: f32, right: f32, bottom: f32| {
        Bounds::from_corners(
            point(fixed(left), fixed(top)),
            point(fixed(right), fixed(bottom)),
        )
    };
    let within = |ringed| reach::ring_within(ringed, 3., at(0., 0., 100., 32.));
    assert_eq!(within(at(10., 2., 50., 30.)), None);
    // Flush with the box at its left, and at its right.
    let flush = within(at(-3., 2., 50., 30.));
    assert_eq!(flush, Some(at(0., 2., 50., 30.)));
    let flush = within(at(50., 2., 103., 30.));
    assert_eq!(flush, Some(at(50., 2., 100., 30.)));
    // Taller than the bar it is centered in.
    let tall = within(at(10., -7., 50., 39.));
    assert_eq!(tall, Some(at(10., 0., 50., 32.)));
    // Scrolled halfway out.
    assert_eq!(within(at(10., 14., 50., 60.)), None);
}

/// The kit draws a control's ring in the library's place: two would show
/// beside each other where one closes inside an edge (#931).
#[gpui_kit::test]
fn the_library_draws_no_ring_of_its_own(cx: &mut TestAppContext) {
    init(cx);
    assert!(!cx.read(|cx| gpui_kit::component::Theme::global(cx).focus_ring));
}

/// A sliver off a ring, less than a pixel, leaves its corner where the
/// control's edge meets it.
#[test]
fn a_rings_corner_follows_how_far_it_is_held_in() {
    let corner = |held_in| reach::ring_corner(fixed(19.), fixed(held_in));
    assert_eq!(corner(0.), fixed(22.));
    assert_eq!(corner(0.5), fixed(21.5));
    assert_eq!(corner(3.), fixed(19.));
    assert_eq!(corner(7.5), fixed(19.));
}

/// A form's bar whose last save said something, or nothing yet.
struct Bar {
    home: FocusHandle,
    said: Option<&'static str>,
}

impl Render for Bar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reach::begin_frame(&self.home, window, cx);
        let save = Save {
            id: "save",
            label: "Save".into(),
            bar: bardo_app::SaveBar::Changed,
            note: "Not saved yet".into(),
            in_page: false,
        };
        let said = self.said.map(|said| {
            let said = div().debug_selector(|| "said".into()).child(said);
            (bardo_app::BarSaid::Failed, said.into_any_element())
        });
        div().size_full().track_focus(&self.home).child(record_bar(
            Vec::new(),
            save,
            said,
            |_, _, _| {},
            cx,
        ))
    }
}

/// What a refused save says stands in another row than *Not saved yet*:
/// the button is the same one in both (issue #970).
#[gpui_kit::test]
fn a_refused_save_keeps_the_focus_on_its_button(cx: &mut TestAppContext) {
    init(cx);
    let (bar, cx) = cx.add_window_view(|_, cx| Bar {
        home: cx.focus_handle(),
        said: None,
    });
    assert!(tab(false, cx).is_some(), "Tab reaches Save");
    let focus = cx.update(|window, cx| window.focused(cx));
    assert!(cx.debug_bounds("said").is_none());
    bar.update(cx, |bar, cx| {
        bar.said = Some("The disk is full");
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("said").is_some());
    cx.update(|window, cx| {
        assert_eq!(window.focused(cx), focus);
        assert!(reach::seen::focused(window, cx).is_some(), "another button");
    });
}

/// The wheel over a list inside a page turned both at once (issue #1038).
#[gpui_kit::test]
fn the_wheel_turns_one_scroll_at_a_time(cx: &mut TestAppContext) {
    init(cx);
    let (page, cx) = cx.add_window_view(Page::new);
    cx.simulate_resize(size(fixed(400.), fixed(300.)));
    cx.run_until_parked();
    let (outer, inner) = page.read_with(cx, |page, _| (page.outer.clone(), page.inner.clone()));
    outer.set_offset(point(fixed(0.), fixed(-800.)));
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();

    let start = outer.offset().y;
    let turn = |by: f32, cx: &mut VisualTestContext| {
        cx.simulate_event(ScrollWheelEvent {
            position: inner.bounds().center(),
            delta: ScrollDelta::Pixels(point(fixed(0.), fixed(by))),
            ..ScrollWheelEvent::default()
        });
        cx.run_until_parked();
    };
    turn(-60., cx);
    assert_eq!((inner.offset().y, outer.offset().y), (fixed(-60.), start));
    // At its end, the page goes on.
    turn(-5000., cx);
    assert_eq!(outer.offset().y, start);
    turn(-60., cx);
    assert_eq!(inner.offset().y, -inner.max_offset().y);
    assert_eq!(outer.offset().y, start - fixed(60.));

    // A mouse turns lines, each as high as the box's own.
    outer.set_offset(point(fixed(0.), fixed(-800.)));
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let start = outer.offset().y;
    let notch = |lines: f32, cx: &mut VisualTestContext| {
        cx.simulate_event(ScrollWheelEvent {
            position: inner.bounds().center(),
            delta: ScrollDelta::Lines(point(0., lines)),
            ..ScrollWheelEvent::default()
        });
        cx.run_until_parked();
    };
    notch(-3., cx);
    assert!(outer.offset().y < start, "the page is stuck");
    outer.set_offset(point(fixed(0.), fixed(-800.)));
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let start = outer.offset().y;
    notch(3., cx);
    assert!(inner.offset().y > -inner.max_offset().y);
    assert_eq!(outer.offset().y, start);
}
