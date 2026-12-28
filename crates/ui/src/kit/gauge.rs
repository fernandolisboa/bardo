//! How many times a frame measures what lies deep in it (issue #944), for
//! the tests: a count, so it does not depend on the machine.
//!
//! The layout engine measures a column that lies in another and has no
//! width of its own twice as often as the one around it, and everything in
//! it too: ten such columns, one in another, and a word is measured some
//! thousands of times a frame. A column or a row that fills the column it
//! lies in says so with `w_full()`, which draws the same and measures it
//! once. Without it a form is slow to type in long before it looks wrong.

use std::cell::Cell;
use std::panic::Location;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, Size,
    Style, Window,
};

/// The most times a frame may measure one gauge. What says its width stays
/// under twenty in every place; one form without it was over three thousand.
pub(crate) const AT_MOST: u32 = 30;

/// What to do about a frame that measures more.
pub(crate) const ADVICE: &str = "typing there is slow. Give each column and row that fills the \
     column it lies in `w_full()` (issue #944)";

thread_local! {
    /// The most times one gauge was measured in a frame since the last
    /// [`take_most`].
    static MOST: Cell<u32> = const { Cell::new(0) };
}

/// The most times a frame measured one gauge since the last call.
pub(crate) fn take_most() -> u32 {
    MOST.take()
}

/// A leaf with no size that counts how many times each frame measures it.
/// It lies under a text, in a box that is no flex row, column or grid,
/// where it moves nothing. The engine remembers what such a box measured,
/// so a gauge there counts less than one that lies in a column itself, as
/// a text often does: [`super::gauged`] puts one there (#947).
pub(super) struct Gauge;

impl IntoElement for Gauge {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Gauge {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let times = Cell::new(0);
        let layout = window.request_measured_layout(Style::default(), move |_, _, _, _| {
            times.set(times.get() + 1);
            MOST.set(MOST.get().max(times.get()));
            Size::default()
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}
