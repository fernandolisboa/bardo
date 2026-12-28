//! A video's stages as one Tab stop: what cannot be opened, what the line
//! cuts and what a panel covers never have the focus (issue #937).

use bardo_app::StageState;
use gpui_kit::{Context, FocusHandle, TestAppContext, VisualTestContext, size};

use super::tests::init;
use super::*;

struct Page {
    home: FocusHandle,
    current: usize,
    /// How wide the strip is.
    room: f32,
    /// How much of the window's right side a panel covers.
    panel: Option<f32>,
}

const WIDE: f32 = 900.;

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reach::begin_frame(&self.home, window, cx);
        // The second is locked.
        let stage = |ix: usize| StripStage {
            name: format!("Stage {ix}").into(),
            fact: "3 to review".into(),
            state: match ix {
                1 => StageState::Locked,
                _ => StageState::Open,
            },
            unseen: false,
            current: ix == self.current,
            on_pick: (ix != 1).then(|| Rc::new(|_: &mut Window, _: &mut App| {}) as _),
        };
        let strip = div()
            .flex()
            .w(fixed(self.room))
            .child(stage_strip((0..5).map(stage).collect(), fixed(44.)));
        let panel = self.panel.map(|wide| {
            let side = div().absolute().top_0().right_0().h_full().w(fixed(wide));
            lies_over("panel", side.child(button("in", "In", Rank::Secondary)))
        });
        div()
            .relative()
            .size_full()
            .track_focus(&self.home)
            .key_context(SHELL_CONTEXT)
            .on_action(|_: &NextStop, window, cx| super::tab(false, window, cx))
            .on_action(|_: &PreviousStop, window, cx| super::tab(true, window, cx))
            .child(
                div()
                    .flex()
                    .child(button("before", "Before", Rank::Secondary)),
            )
            .child(strip)
            .child(
                div()
                    .flex()
                    .child(button("after", "After", Rank::Secondary)),
            )
            .children(panel)
    }
}

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    init(cx);
    cx.update(init_stops);
    let (page, cx) = cx.add_window_view(|_, cx| Page {
        home: cx.focus_handle(),
        current: 2,
        room: WIDE,
        panel: None,
    });
    cx.simulate_resize(size(fixed(WIDE), fixed(400.)));
    cx.run_until_parked();
    (page, cx)
}

fn change(page: &Entity<Page>, cx: &mut VisualTestContext, change: impl FnOnce(&mut Page)) {
    page.update(cx, |page, cx| {
        change(page);
        cx.notify();
    });
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
}

/// The stage each of `keys` leaves the focus on, `None` for none.
fn pressed(keys: &str, cx: &mut VisualTestContext) -> Vec<Option<usize>> {
    let mut on = Vec::new();
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        on.push(cx.update(|window, cx| {
            stage_stops(cx)
                .iter()
                .position(|stage| stage.is_focused(window))
        }));
    }
    on
}

#[gpui_kit::test]
fn the_strip_is_one_stop_and_the_arrows_pass_a_locked_stage(cx: &mut TestAppContext) {
    let (_, cx) = page(cx);
    assert_eq!(pressed("tab tab tab", cx), [None, Some(2), None]);
    assert_eq!(pressed("shift-tab", cx), [Some(2)]);
    assert_eq!(
        pressed("left left right right end right home", cx),
        [0, 0, 2, 3, 4, 4, 0].map(Some)
    );
    // Out from any of them, and back to the one on screen.
    assert_eq!(pressed("shift-tab tab", cx), [None, Some(2)]);
    assert_eq!(pressed("up down", cx), [Some(2), Some(2)]);
}

#[gpui_kit::test]
fn a_stage_the_line_cuts_takes_no_focus(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    change(&page, cx, |page| {
        page.current = 0;
        page.room = 170.;
    });
    let reached = pressed("tab tab end", cx);
    assert_eq!(reached[..2], [None, Some(0)]);
    assert!(reached[2] < Some(4), "{reached:?}");
    change(&page, cx, |page| page.current = 4);
    let reached = pressed("tab tab end", cx);
    assert!(reached[1].is_some() && reached[2] < Some(4), "{reached:?}");
}

#[gpui_kit::test]
fn with_the_stage_on_screen_covered_tab_goes_to_the_nearest_in_sight(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    change(&page, cx, |page| {
        page.current = 4;
        page.panel = Some(300.);
    });
    let reached = pressed("tab tab end", cx);
    let last = reached[1].expect("a stage in sight");
    assert!(last < 4, "{reached:?}");
    assert_eq!(reached[2], Some(last), "the arrows stop there too");
    assert_eq!(pressed("home", cx), [Some(0)]);
    assert_eq!(pressed("tab shift-tab", cx), [None, Some(last)]);
}
