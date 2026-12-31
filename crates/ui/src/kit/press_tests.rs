//! Hand-drawn controls by keyboard (issue #1016): their groups, their keys
//! and where the keyboard goes when one of them goes.

use std::cell::RefCell;

use gpui_kit::{
    ClickEvent, Context, FocusHandle, KeyDownEvent, MouseButton, TestAppContext, VisualTestContext,
    point, size,
};

use super::tests::init;
use super::*;

/// A screen with keys of its own, a toolbar, a list whose rows hold a
/// button each, and a control alone.
struct Screen {
    home: FocusHandle,
    focus: FocusHandle,
    rows: Vec<usize>,
    chosen: usize,
    can: bool,
    covered: bool,
    /// The rows hold a button of the library too, and the tools have one
    /// beside them.
    more: bool,
    /// What was pressed, and the keys that reached the screen.
    did: Rc<RefCell<Vec<String>>>,
}

impl Render for Screen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reach::begin_frame(&self.home, window, cx);
        falls_back_to(&self.focus);
        let did = |name: String| {
            let did = Rc::clone(&self.did);
            move |_: &ClickEvent, _: &mut Window, _: &mut App| did.borrow_mut().push(name.clone())
        };
        let tool = |n: usize| {
            press(("tool", n), "Tool")
                .size(fixed(30.))
                .chosen(n == self.chosen)
                // The second waits for something while it cannot be pressed.
                .when(n != 1 || self.can, |tool| {
                    tool.on_click(did(format!("tool {n}")))
                })
        };
        let rows = self.rows.iter().map(|&n| {
            press_on(div().flex().gap_2(), ("row", n), "Row")
                .w(fixed(200.))
                .h(fixed(30.))
                .on_click(did(format!("row {n}")))
                .child(
                    press(("drop", n), "Drop")
                        .size(fixed(20.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.rows.retain(|row| *row != n);
                            cx.notify();
                        })),
                )
                .when(self.more, |row| {
                    let name = format!("more {n}");
                    row.child(button(("more", n), name.clone(), Rank::Quiet).on_click(did(name)))
                })
        });
        let beside = (self.more)
            .then(|| button("beside", "Beside", Rank::Quiet).on_click(did("beside".into())));
        let keys = Rc::clone(&self.did);
        let screen = div()
            .id("screen")
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let own = if on_a_control(window, cx) { "!" } else { "" };
                keys.borrow_mut()
                    .push(format!("{own}{}", event.keystroke.key));
            })
            .flex()
            .flex_col()
            .items_start()
            .gap_2()
            .child(grouped(
                Ways::Row,
                div().flex().children((0..4).map(tool)).children(beside),
            ))
            .child(grouped(Ways::Both, div().flex().flex_col().children(rows)))
            .child(
                press("alone", "Alone")
                    .size(fixed(30.))
                    .on_click(did("alone".into())),
            );
        let panel = self.covered.then(|| {
            // Over the first two tools.
            let over = div().absolute().top_0().left_0().w(fixed(60.));
            lies_over("panel", over.h(fixed(30.)))
        });
        div()
            .relative()
            .size_full()
            .track_focus(&self.home)
            .key_context(SHELL_CONTEXT)
            .on_action(|_: &NextStop, window, cx| super::tab(false, window, cx))
            .on_action(|_: &PreviousStop, window, cx| super::tab(true, window, cx))
            .child(reach::presses())
            .child(screen)
            .children(panel)
    }
}

fn screen(cx: &mut TestAppContext) -> (Entity<Screen>, &mut VisualTestContext) {
    init(cx);
    cx.update(init_stops);
    let (screen, cx) = cx.add_window_view(|_, cx| Screen {
        home: cx.focus_handle(),
        focus: cx.focus_handle(),
        rows: vec![0, 1, 2],
        chosen: 2,
        can: false,
        covered: false,
        more: false,
        did: Rc::default(),
    });
    cx.simulate_resize(size(fixed(400.), fixed(400.)));
    screen.update_in(cx, |screen, window, cx| window.focus(&screen.focus, cx));
    cx.run_until_parked();
    (screen, cx)
}

/// What each of `keys` did: what it pressed, or what of it the screen got.
/// `!` says that the ring was on a control.
fn did(keys: &str, screen: &Entity<Screen>, cx: &mut VisualTestContext) -> Vec<String> {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
        });
    }
    screen.read_with(cx, |screen, _| screen.did.take())
}

/// What Enter presses where the keyboard is.
fn on(screen: &Entity<Screen>, cx: &mut VisualTestContext) -> String {
    did("enter", screen, cx).join(" ")
}

#[gpui_kit::test]
fn a_group_is_one_stop_and_the_arrows_go_inside_it(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    // In by what is chosen; past what cannot be pressed; to the ends.
    assert_eq!(did("tab enter", screen, cx), ["tool 2"]);
    assert_eq!(did("left enter", screen, cx), ["tool 0"]);
    assert_eq!(did("left enter", screen, cx), ["tool 0"]);
    assert_eq!(did("end space", screen, cx), ["tool 3"]);
    // A row's other arrows are the screen's, and so is any other key.
    assert_eq!(did("up s", screen, cx), ["!up", "!s"]);
    // One stop each way, whichever of them had the ring.
    assert_eq!(did("tab enter", screen, cx), ["row 0"]);
    assert_eq!(did("tab enter", screen, cx), ["alone"]);
    assert_eq!(did("shift-tab enter", screen, cx), ["row 0"]);
    assert_eq!(did("shift-tab enter", screen, cx), ["tool 2"]);
    // Round past the last.
    assert_eq!(did("tab tab tab enter", screen, cx), ["tool 2"]);
}

#[gpui_kit::test]
fn a_row_comes_before_the_button_in_it_and_the_next_takes_its_place(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    assert_eq!(did("tab tab down down enter", screen, cx), ["row 1"]);
    // Its button takes the row away: the keyboard goes to the next one.
    assert_eq!(did("down enter", screen, cx), Vec::<String>::new());
    cx.run_until_parked();
    assert_eq!(on(screen, cx), "row 2");
    // The last of them: the one before.
    assert_eq!(did("down enter", screen, cx), Vec::<String>::new());
    cx.run_until_parked();
    assert_eq!(did("up enter", screen, cx), ["row 0"]);
    // None is left: the screen has it, and its keys work.
    assert_eq!(did("down enter", screen, cx), Vec::<String>::new());
    cx.run_until_parked();
    assert_eq!(did("space", screen, cx), ["space"]);
}

#[gpui_kit::test]
fn a_click_leaves_the_keys_with_the_screen(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    let click = |cx: &mut VisualTestContext| {
        cx.simulate_click(point(fixed(5.), fixed(5.)), Default::default());
    };
    click(cx);
    assert_eq!(did("space enter", screen, cx), ["tool 0", "space", "enter"]);
    // Also with the ring on it before.
    did("tab", screen, cx);
    assert!(cx.update(|window, cx| on_a_control(window, cx)));
    click(cx);
    assert!(!cx.update(|window, cx| on_a_control(window, cx)));
    assert_eq!(did("space left", screen, cx), ["tool 0", "space", "left"]);
}

#[gpui_kit::test]
fn a_group_passes_over_what_is_covered(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    screen.update(cx, |screen, cx| {
        (screen.chosen, screen.covered) = (0, true);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(did("tab enter", screen, cx), ["tool 2"]);
    assert_eq!(did("home enter", screen, cx), ["tool 2"]);
}

#[gpui_kit::test]
fn one_that_can_no_longer_be_pressed_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    screen.update(cx, |screen, cx| {
        (screen.chosen, screen.can) = (1, true);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(did("tab enter", screen, cx), ["tool 1"]);
    screen.update(cx, |screen, cx| {
        (screen.chosen, screen.can) = (0, false);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(on(screen, cx), "");
    assert_eq!(did("right enter", screen, cx), ["tool 2"]);
}

#[gpui_kit::test]
fn what_a_row_holds_comes_after_it_and_no_other_row_s_does(cx: &mut TestAppContext) {
    let (screen, cx) = screen(cx);
    let screen = &screen;
    screen.update(cx, |screen, cx| {
        screen.more = true;
        cx.notify();
    });
    cx.run_until_parked();
    let round = ["tool 2", "beside", "row 0", "more 0", "alone"];
    let here = |keys: &str, cx: &mut VisualTestContext| {
        did(keys, screen, cx);
        // One of the library's lets the key through.
        on(screen, cx).replace("!enter ", "")
    };
    // Twice round, and back.
    for name in round.iter().chain(&round) {
        assert_eq!(here("tab", cx), *name);
    }
    for name in round.iter().rev().skip(1) {
        assert_eq!(here("shift-tab", cx), *name);
    }
    // On another row, by way of its own.
    assert_eq!(here("tab tab", cx), "row 0");
    assert_eq!(here("down down", cx), "row 1");
    assert_eq!(here("tab", cx), "more 1");
    assert_eq!(here("shift-tab", cx), "row 1");
    assert_eq!(here("tab tab", cx), "alone");
}
