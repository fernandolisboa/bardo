//! Tab stops on what is in sight, stays in an open dialog, and the focus
//! comes back when what lies over the screen closes (issue #931).

use gpui_kit::component::input::InputState;
use gpui_kit::{Bounds, Context, FocusHandle, TestAppContext, VisualTestContext, size};

use super::reach::seen;
use super::tests::init;
use super::*;

/// A list, wide, with a button at each end of its bar, one far down its
/// scroll, a field with a hint, and what may lie over it all.
struct Page {
    home: FocusHandle,
    list: FocusHandle,
    dialog: FocusHandle,
    line: Entity<InputState>,
    /// A field that the panel leaves a little of.
    half: Entity<InputState>,
    panel_open: bool,
    dialog_open: bool,
    /// The dialog's second button.
    second: bool,
}

const WIDE: f32 = 600.;
const PANEL: f32 = 300.;

impl Page {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            home: cx.focus_handle(),
            list: cx.focus_handle().tab_index(0).tab_stop(true),
            dialog: cx.focus_handle(),
            line: cx.new(|cx| InputState::new(window, cx)),
            half: cx.new(|cx| InputState::new(window, cx)),
            panel_open: false,
            dialog_open: false,
            second: true,
        }
    }
}

fn named(id: &'static str) -> Div {
    let open = button(id, id, Rank::Secondary);
    div().debug_selector(move || id.to_owned()).child(open)
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reach::begin_frame(&self.home, window, cx);
        let on_line = holds_focus(&self.line, window, cx);
        let opener =
            button("opener", "Open", Rank::Secondary).on_click(cx.listener(|this, _, _, cx| {
                this.panel_open = true;
                cx.notify();
            }));
        let bar = h_flex()
            .justify_between()
            .p_2()
            .child(named("near"))
            .child(div().debug_selector(|| "opener".to_owned()).child(opener));
        let list = div()
            .relative()
            .debug_selector(|| "list".to_owned())
            .track_focus(&self.list)
            .h(fixed(60.))
            .w_full()
            .child(focus_ring_while(
                self.list.clone(),
                gpui_kit::black(),
                false,
            ));
        let half = div()
            .debug_selector(|| "half".to_owned())
            .ml(fixed(WIDE - PANEL - 100.))
            .w(fixed(250.))
            .child(input(&self.half).called("Half"));
        // Wide enough to be of use in part, but its end is its price.
        let spends = div().flex_none().w(fixed(WIDE - 40.)).child(
            button("spends", "Make it", Rank::Secondary)
                .debug_selector(|| "spends".to_owned())
                .w_full(),
        );
        let rows = v_flex()
            .id("rows")
            .flex_1()
            .min_h_0()
            .scrolls_y()
            .p_2()
            .child(
                v_flex()
                    .w(fixed(200.))
                    .child(input(&self.line).called("Line"))
                    .children(on_line.then(|| link("more", "More"))),
            )
            .child(div().flex_none().h(fixed(900.)))
            .child(
                h_flex()
                    .justify_between()
                    .child(named("low"))
                    .child(named("far")),
            );
        let panel = self.panel_open.then(|| {
            let side = div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(fixed(PANEL))
                .debug_selector(|| "panel".to_owned())
                .occlude()
                .p_2()
                .child(named("in-panel"));
            lies_over("panel", side)
        });
        let layer = self.dialog_open.then(|| {
            let layer = div()
                .id("dialog")
                .absolute()
                .inset_0()
                .p_6()
                .child(named("yes"))
                .when(self.second, |layer| layer.child(named("no")));
            dialog(layer, &self.dialog)
        });
        v_flex()
            .size_full()
            .track_focus(&self.home)
            .key_context(SHELL_CONTEXT)
            .on_action(|_: &NextStop, window, cx| super::tab(false, window, cx))
            .on_action(|_: &PreviousStop, window, cx| super::tab(true, window, cx))
            .child(reach::presses())
            .child(named("title"))
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(bar)
                    .child(half)
                    .child(spends)
                    .child(list)
                    .child(rows)
                    .children(panel)
                    .children(layer),
            )
    }
}

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    init(cx);
    cx.update(init_stops);
    let (page, cx) = cx.add_window_view(Page::new);
    cx.simulate_resize(size(fixed(WIDE), fixed(400.)));
    cx.run_until_parked();
    (page, cx)
}

/// Enter, down and up: a button answers as the key comes up.
fn press_enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
    });
}

/// The name of what has the focus.
fn on(cx: &mut VisualTestContext) -> String {
    let Some(seen) = cx.update(|window, cx| seen::focused(window, cx)) else {
        return "nothing".to_owned();
    };
    let at: Bounds<Pixels> = seen.bounds;
    let names = [
        "title", "near", "opener", "spends", "low", "far", "in-panel", "yes", "no", "list", "half",
    ];
    names
        .into_iter()
        .find(|name| {
            cx.debug_bounds(name)
                .is_some_and(|bounds| bounds.contains(&at.center()))
        })
        .unwrap_or("another")
        .to_owned()
}

/// Presses `key` until the focus is back on the first it reached.
fn round(key: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let mut stops: Vec<(Option<FocusHandle>, String)> = Vec::new();
    loop {
        assert!(stops.len() < 30, "never came back: {stops:?}");
        cx.simulate_keystrokes(key);
        let focus = cx.update(|window, cx| window.focused(cx));
        if stops.iter().any(|(it, _)| *it == focus) {
            return stops.into_iter().map(|(_, name)| name).collect();
        }
        let name = on(cx);
        stops.push((focus, name));
    }
}

#[gpui_kit::test]
fn tab_passes_over_what_the_panel_covers(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let all = round("tab", cx);
    for name in ["near", "opener", "half", "spends", "list", "low", "far"] {
        assert!(all.iter().any(|it| it == name), "{name} in {all:?}");
    }
    page.update(cx, |page, cx| {
        page.panel_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    // The list is under it in part; "low" and "far" stand out of sight, on
    // either side of where the panel's edge is once they are scrolled to.
    for key in ["tab", "shift-tab"] {
        let stops = round(key, cx);
        for name in ["title", "near", "list", "low", "in-panel"] {
            assert!(
                stops.iter().any(|it| it == name),
                "{key}: {name} in {stops:?}"
            );
        }
        for name in ["opener", "half", "spends", "far"] {
            assert!(
                !stops.iter().any(|it| it == name),
                "{key}: {name} in {stops:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn a_panel_over_its_own_button_takes_the_focus_and_gives_it_back(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    while on(cx) != "opener" {
        cx.simulate_keystrokes("tab");
    }
    press_enter(cx);
    assert!(page.read_with(cx, |page, _| page.panel_open));
    assert_eq!(on(cx), "in-panel");
    page.update(cx, |page, cx| {
        page.panel_open = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(on(cx), "opener");
}

#[gpui_kit::test]
fn a_click_on_what_a_panel_leaves_of_a_field_writes_in_it(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| {
        page.panel_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    let at = cx.debug_bounds("half").expect("the field");
    let shows = gpui_kit::point(at.left() + fixed(40.), at.center().y);
    cx.simulate_click(shows, gpui_kit::Modifiers::none());
    cx.simulate_input("ab");
    let half = page.read_with(cx, |page, _| page.half.clone());
    assert_eq!(half.read_with(cx, |half, _| half.value()), "ab");
}

#[gpui_kit::test]
fn a_dialog_keeps_the_focus_until_it_closes(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    while on(cx) != "near" {
        cx.simulate_keystrokes("tab");
    }
    let show = |open: bool, second: bool, cx: &mut VisualTestContext| {
        page.update(cx, |page, cx| {
            page.dialog_open = open;
            page.second = second;
            cx.notify();
        });
        cx.run_until_parked();
    };
    show(true, true, cx);
    assert_eq!(round("tab", cx), ["yes", "no"]);
    assert_eq!(round("shift-tab", cx).len(), 2);

    // What had the focus in it goes: the dialog still has the keyboard.
    while on(cx) != "no" {
        cx.simulate_keystrokes("tab");
    }
    show(true, false, cx);
    let dialog = page.read_with(cx, |page, _| page.dialog.clone());
    assert!(cx.update(|window, cx| dialog.contains_focused(window, cx)));
    // With one button, Tab stays on it.
    assert_eq!(round("tab", cx), ["yes"]);
    show(false, false, cx);
    assert_eq!(on(cx), "near");
}

#[gpui_kit::test]
fn tab_goes_through_a_hints_own_link(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let line = page.read_with(cx, |page, _| page.line.clone());
    line.update_in(cx, |line, window, cx| line.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    assert_eq!(on(cx), "another", "the hint's link");
    cx.simulate_keystrokes("tab");
    assert_eq!(on(cx), "low");
}

/// What shows with the focus of a field stays from a press to its release,
/// or a click on what is under it would be lost (issue #1085).
#[gpui_kit::test]
fn a_field_shows_its_hint_until_the_press_that_leaves_it_ends(cx: &mut TestAppContext) {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};

    let (page, cx) = page(cx);
    let none = Modifiers::none();
    let line = page.read_with(cx, |page, _| page.line.clone());
    let there = |cx: &mut VisualTestContext, name| cx.debug_bounds(name).unwrap().center();
    let list = there(cx, "list");
    let down = |cx: &mut VisualTestContext, button| {
        cx.simulate_event(MouseDownEvent {
            position: list,
            button,
            modifiers: none,
            click_count: 1,
            first_mouse: false,
        });
    };
    let up = |cx: &mut VisualTestContext, button| {
        cx.simulate_event(MouseUpEvent {
            position: list,
            button,
            modifiers: none,
            click_count: 1,
        });
    };
    // Whether it has the keyboard, and whether it shows its hint.
    let line_has = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            (
                has_keyboard(&line, window, cx),
                holds_focus(&line, window, cx),
            )
        })
    };
    let on_line = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| line.update(cx, |line, cx| line.focus(window, cx)));
        assert_eq!(line_has(cx), (true, true));
    };

    on_line(cx);
    down(cx, MouseButton::Left);
    assert_eq!(line_has(cx), (false, true), "pressed on the list");
    up(cx, MouseButton::Left);
    assert_eq!(line_has(cx), (false, false), "released");

    // From the link in the hint itself too.
    on_line(cx);
    cx.simulate_keystrokes("tab");
    assert_eq!(line_has(cx), (true, true), "on its link");
    down(cx, MouseButton::Left);
    assert_eq!(line_has(cx), (false, true));
    // Another button pressed and released meanwhile ends nothing.
    down(cx, MouseButton::Right);
    up(cx, MouseButton::Right);
    assert_eq!(line_has(cx), (false, true));
    up(cx, MouseButton::Left);
    assert_eq!(line_has(cx), (false, false));

    // A release nobody tells of: the pointer moves with no button held.
    on_line(cx);
    down(cx, MouseButton::Left);
    cx.simulate_mouse_move(list, MouseButton::Left, none);
    assert_eq!(line_has(cx), (false, true), "dragging");
    cx.simulate_mouse_move(list, None, none);
    assert_eq!(line_has(cx), (false, false));
}
