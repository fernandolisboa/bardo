//! A piece in the first of its forms that fits whole (issue #638): the
//! title bar's channel count, which shows whole or not at all, and the
//! Ask panel's title, which steps down a text role before it would wrap.
//! In a row too short for everything it gives way first.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Size, Style, Window, px, size,
};

/// See the module's words.
pub struct Fitting {
    forms: Vec<AnyElement>,
    /// What each form needs, measured as the piece asks for its layout.
    needs: Vec<Size<Pixels>>,
    /// Whether the last form shows held to the room when no form fits;
    /// otherwise nothing shows.
    last_holds: bool,
    shown: Option<usize>,
    /// Told when the form shown does not show whole: no form fitted.
    on_held: Option<fn()>,
    /// Whether the last form wraps in the room it is held to, so it still
    /// shows whole there (#661): `on_held` is not told.
    last_wraps: bool,
}

/// `child`, whole or not at all.
pub fn whole_or_none(child: impl IntoElement) -> Fitting {
    Fitting {
        forms: vec![child.into_any_element()],
        needs: Vec::new(),
        last_holds: false,
        shown: None,
        on_held: None,
        last_wraps: false,
    }
}

/// The first of `forms` that fits whole; where none does, the last, held
/// to the room (what it holds ends in "…").
pub fn first_fitting(forms: Vec<AnyElement>) -> Fitting {
    Fitting {
        forms,
        needs: Vec::new(),
        last_holds: true,
        shown: None,
        on_held: None,
        last_wraps: false,
    }
}

impl Fitting {
    /// `noted` runs whenever no form fits and the last is held to the
    /// room: the look job's walk records it.
    pub fn noting_held(mut self, noted: fn()) -> Self {
        self.on_held = Some(noted);
        self
    }

    /// The last form wraps where no form fits on one line: held to the
    /// room it takes more lines and is not cut, so nothing is noted.
    pub fn last_wraps(mut self) -> Self {
        self.last_wraps = true;
        self
    }
}

/// How much more readily it gives way than its neighbours: before the
/// name beside it shortens, the count leaves.
const GIVES_WAY: f32 = 1000.;

/// Whether a form that `needs` this wide shows whole in `room`.
fn shows_in(needs: Pixels, room: Pixels) -> bool {
    // Half a pixel of rounding is still whole.
    room + super::fixed(0.5) >= needs
}

/// Which of the forms, needing `widths`, shows in `room`.
fn chosen(widths: &[Pixels], room: Pixels, last_holds: bool) -> Option<usize> {
    widths
        .iter()
        .position(|width| shows_in(*width, room))
        .or_else(|| last_holds.then(|| widths.len().checked_sub(1)).flatten())
}

impl IntoElement for Fitting {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Fitting {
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
        let whole = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        self.needs = self
            .forms
            .iter_mut()
            .map(|form| form.layout_as_root(whole, window, cx))
            .collect();
        let needs = self.needs.clone();
        let last_holds = self.last_holds;
        let mut style = Style {
            flex_shrink: GIVES_WAY,
            ..Style::default()
        };
        style.min_size.width = px(0.).into();
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let widths: Vec<Pixels> = needs.iter().map(|need| need.width).collect();
            let tallest = needs
                .iter()
                .map(|need| need.height)
                .fold(px(0.), Pixels::max);
            let width = known.width.unwrap_or_else(|| match available.width {
                AvailableSpace::Definite(room) => match chosen(&widths, room, last_holds) {
                    Some(ix) => widths[ix].min(room),
                    None => px(0.),
                },
                AvailableSpace::MinContent => px(0.),
                AvailableSpace::MaxContent => widths.first().copied().unwrap_or(px(0.)),
            });
            // As tall as the form that shows whole in that width (a figure
            // a size down is shorter); the tallest while none does, since
            // the last, held to the room, may take more lines (#641).
            let height = widths
                .iter()
                .position(|need| shows_in(*need, width))
                .map_or(tallest, |ix| needs[ix].height);
            size(width, height)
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
        let room = bounds.size.width;
        let widths: Vec<Pixels> = self.needs.iter().map(|need| need.width).collect();
        self.shown = chosen(&widths, room, self.last_holds);
        if let Some(ix) = self.shown {
            let form = &mut self.forms[ix];
            let mut needed = self.needs[ix];
            let fits = shows_in(needed.width, room);
            // A last form that wraps takes the room there is, also where a
            // row left it more than it needs.
            let takes_room = self.last_wraps && ix > 0 && ix + 1 == widths.len();
            if !fits || takes_room {
                if let Some(noted) = self.on_held.filter(|_| !fits && !self.last_wraps) {
                    noted();
                }
                needed = form.layout_as_root(
                    size(AvailableSpace::Definite(room), AvailableSpace::MaxContent),
                    window,
                    cx,
                );
            }
            let mut origin = bounds.origin;
            origin.y += (bounds.size.height - needed.height) / 2.;
            form.prepaint_at(origin, window, cx);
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
        if let Some(ix) = self.shown {
            self.forms[ix].paint(window, cx);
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

    #[test]
    fn the_first_form_that_fits_shows() {
        let widths = [px(120.), px(90.)];
        assert_eq!(chosen(&widths, px(130.), true), Some(0));
        assert_eq!(chosen(&widths, px(100.), true), Some(1));
        // None fits: the last holds, or nothing shows.
        assert_eq!(chosen(&widths, px(50.), true), Some(1));
        assert_eq!(chosen(&widths, px(50.), false), None);
        assert_eq!(chosen(&[], px(50.), true), None);
    }
}
