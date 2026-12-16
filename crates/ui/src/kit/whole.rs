//! A piece shown whole or not at all (issue #638): the title bar's
//! channel count, which a cut would leave as half a word. In a row too
//! short for everything it gives way first, and once it cannot show whole
//! it shows nothing.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Style, Window, px, size,
};

/// See the module's words.
pub struct Whole {
    child: AnyElement,
    needs: Pixels,
    shown: bool,
}

/// `child`, whole or not at all.
pub fn whole_or_none(child: impl IntoElement) -> Whole {
    Whole {
        child: child.into_any_element(),
        needs: px(0.),
        shown: false,
    }
}

/// How much more readily it gives way than its neighbours: before the
/// name beside it shortens, it leaves.
const GIVES_WAY: f32 = 1000.;

/// Whether a piece that `needs` this wide shows in `room`.
fn shows_in(needs: Pixels, room: Pixels) -> bool {
    // Half a pixel of rounding is still whole.
    room + super::fixed(0.5) >= needs
}

impl IntoElement for Whole {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Whole {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let needed = self.child.layout_as_root(
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        );
        self.needs = needed.width;
        let mut style = Style {
            flex_shrink: GIVES_WAY,
            ..Style::default()
        };
        style.min_size.width = px(0.).into();
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(room) if !shows_in(needed.width, room) => px(0.),
                AvailableSpace::MinContent => px(0.),
                _ => needed.width,
            });
            size(width, needed.height)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.shown = shows_in(self.needs, bounds.size.width);
        if self.shown {
            self.child.prepaint_at(bounds.origin, window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.shown {
            self.child.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_shows_only_where_it_fits_whole() {
        assert!(shows_in(px(40.), px(40.)));
        assert!(shows_in(px(40.), px(39.6)));
        assert!(!shows_in(px(40.), px(38.)));
        assert!(!shows_in(px(40.), px(0.)));
    }
}
