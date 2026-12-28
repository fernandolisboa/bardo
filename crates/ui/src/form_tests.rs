//! What the tests of the forms that edit a record share (issue #871): the
//! same bar under each, whatever it edits.

use bardo_app::bardo_domain::UiStyle;
use bardo_app::{Bardo, Lead, SaveBar};
use gpui_kit::{
    AppContext as _, Context, Entity, Modifiers, Render, TestAppContext, VisualTestContext, Window,
    size,
};

use crate::{appearance, kit, layout};

/// The screen `make` builds over `bardo`, alone in a window.
pub fn screen<S: Render>(
    bardo: Bardo,
    make: impl FnOnce(Entity<Bardo>, &mut Window, &mut Context<S>) -> S,
    cx: &mut TestAppContext,
) -> (Entity<S>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| make(bardo, window, cx));
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(1000.)));
    (screen, cx)
}

/// Draws the window again and says which lead holds its one primary button.
pub fn leading(cx: &mut VisualTestContext) -> Option<Lead> {
    // The strongest of a frame is granted on the next.
    for _ in 0..2 {
        cx.update(|window, cx| {
            kit::lead::begin_frame(window, cx);
            window.refresh();
        });
        cx.run_until_parked();
    }
    kit::lead::on_screen().0
}

/// The bar under the form is `bar`: the button `save` leads only while it
/// can be pressed, and one that is off says why beside it. `new`: the form
/// is of a record not made yet, so nothing else on the screen leads.
pub fn check(
    save: &'static str,
    bar: SaveBar,
    expected: SaveBar,
    new: bool,
    cx: &mut VisualTestContext,
) {
    assert_eq!(bar, expected);
    // Nor over edits of a saved one that *New* would throw away.
    let leads = match (expected, new) {
        (SaveBar::Changed, _) => Some(Lead::Decision),
        (SaveBar::Unchanged, false) => Some(Lead::Create),
        _ => None,
    };
    assert_eq!(leading(cx), leads, "{expected:?}, new: {new}");
    assert!(cx.debug_bounds(save).is_some(), "no {save}");
    if !expected.enabled() {
        let note = format!("{save}-note");
        assert!(cx.debug_bounds(note.leak()).is_some(), "{expected:?}");
    }
}

/// The most times a frame of a form may measure one gauge. It is 9 in
/// World and in Channels; it was 15 and 45 when typing there was slow.
/// The *Video settings* dialog has 7, and 9 with its style panel open.
pub const MEASURES: u32 = 12;

/// Draws the window again, as a letter typed does, and holds how many times
/// the frame measures what lies deepest in the form (issue #944).
pub fn check_measures(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    kit::gauge::take_most();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let measured = kit::gauge::take_most();
    assert!(measured > 0, "no frame was drawn");
    assert!(
        measured <= MEASURES,
        "a frame measures one leaf {measured} times: {}",
        kit::gauge::ADVICE
    );
}

/// Types `letters` with no field pressed first, as after *New*.
pub fn type_at_once(letters: &str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.simulate_input(letters);
    cx.run_until_parked();
}

/// Presses the button `id`.
pub fn press(id: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("no button {id}"));
    // The slot of a button may be wider than the button.
    let press = at.origin + gpui_kit::point(kit::fixed(12.), at.size.height * 0.5);
    cx.simulate_click(press, Modifiers::default());
    cx.run_until_parked();
}
