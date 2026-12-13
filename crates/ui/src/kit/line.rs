//! A part that is one line high and never wraps (issue #399): a screen's
//! header, a tab row, a video's stage strip. A [`Line`] takes the width
//! its row leaves it and, as it is placed, asks its `arrange` what shows
//! in that room; the pieces go side by side, centered on the line, and
//! what still runs past the end is cut, never wrapped.
//!
//! `arrange` measures what each piece needs with [`needs`] and decides
//! with the rules of `bardo_app` (`fit_header`, `fit_tabs`, `fit_strip`),
//! which are tested without a window. Flex alone cannot do this: a fact
//! that leaves goes behind a "+N" that counts it, and a stage gives up its
//! fact before its name, the farthest from the stage on screen first.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Style, Window, point, px, relative, size,
};

/// What shows on a line `room` wide (in px on screen), from its start.
pub type Arrange = Box<dyn FnOnce(Pixels, &mut Window, &mut App) -> Vec<Piece>>;

/// A piece of a line: an element, at the width it needs or held to less.
pub struct Piece {
    element: AnyElement,
    /// The width it is held to; what it holds shortens to fit (see
    /// [`yielding`]).
    held_to: Option<Pixels>,
    /// Laid where the next piece starts, and under it: it takes no room
    /// on the line.
    behind: bool,
}

impl Piece {
    /// `element` at the width it needs.
    pub fn whole(element: impl IntoElement) -> Self {
        Self {
            element: element.into_any_element(),
            held_to: None,
            behind: false,
        }
    }

    /// A [`yielding`] element held to `width`.
    pub fn held(element: AnyElement, width: Pixels) -> Self {
        Self {
            element,
            held_to: Some(width),
            behind: false,
        }
    }

    /// `element`, `width` wide, laid from where the next piece starts
    /// and under the pieces that follow, taking no room of its own: a
    /// frame around several pieces (what a tour lights), which cannot
    /// hold them, since each piece is measured by itself.
    pub fn behind(element: impl IntoElement, width: Pixels) -> Self {
        Self {
            element: element.into_any_element(),
            held_to: Some(width),
            behind: true,
        }
    }
}

/// See the module's words.
pub struct Line {
    height: Pixels,
    gap: Pixels,
    arrange: Option<Arrange>,
    placed: Vec<AnyElement>,
}

/// A line `height` high, with `gap` between its pieces, that shows what
/// `arrange` gives for the room it gets. It takes all the width its row
/// leaves.
pub fn line(
    height: Pixels,
    gap: Pixels,
    arrange: impl FnOnce(Pixels, &mut Window, &mut App) -> Vec<Piece> + 'static,
) -> Line {
    Line {
        height,
        gap,
        arrange: Some(Box::new(arrange)),
        placed: Vec::new(),
    }
}

/// The width `piece` needs on a line with nothing to yield to.
pub fn needs(piece: &mut AnyElement, window: &mut Window, cx: &mut App) -> Pixels {
    piece
        .layout_as_root(
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        )
        .width
}

/// `piece` as an element that can be held to less than it needs
/// ([`Piece::held`]): what it holds shortens (a title's ellipsis) rather
/// than run on. Measured with [`needs`], it says what it needs whole.
pub fn yielding(piece: impl IntoElement) -> AnyElement {
    gpui_kit::div()
        .flex()
        .items_center()
        .min_w_0()
        .max_w_full()
        .overflow_hidden()
        .child(piece)
        .into_any_element()
}

impl IntoElement for Line {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Line {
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
        // All the width the row leaves, and none of its own to claim: the
        // pieces are placed once the room is known.
        let mut style = Style {
            flex_grow: 1.,
            flex_shrink: 1.,
            flex_basis: px(0.).into(),
            ..Style::default()
        };
        style.min_size.width = px(0.).into();
        style.max_size.width = relative(1.).into();
        style.size.height = self.height.into();
        (window.request_layout(style, [], cx), ())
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
        let Some(arrange) = self.arrange.take() else {
            return;
        };
        let mut pieces = arrange(bounds.size.width, window, cx);
        let mut left = bounds.left();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for piece in &mut pieces {
                let width = match piece.held_to {
                    Some(width) => AvailableSpace::Definite(width),
                    None => AvailableSpace::MaxContent,
                };
                let needed = piece.element.layout_as_root(
                    size(width, AvailableSpace::MaxContent),
                    window,
                    cx,
                );
                let top = bounds.top() + (bounds.size.height - needed.height) / 2.;
                piece
                    .element
                    .prepaint_at(point(left.round(), top.round()), window, cx);
                if !piece.behind {
                    left += needed.width + self.gap;
                }
            }
        });
        self.placed = pieces.into_iter().map(|piece| piece.element).collect();
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for piece in &mut self.placed {
                piece.paint(window, cx);
            }
        });
    }
}
