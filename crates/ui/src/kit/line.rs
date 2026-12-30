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
//!
//! A line made with [`lines`] may take more than one line, each as high
//! as the one: a toolbar whose leading action would be cut puts its end
//! on a line of its own (#637). How many it takes is decided as it is
//! laid out, from what its `plan` measured; its `arrange` decides the
//! same by the same rule and starts each further line with
//! [`Piece::next_line`].

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, SharedString, Style, Window, point, px, relative, size,
};

/// What shows on a line `room` wide (in px on screen), from its start.
pub type Arrange = Box<dyn FnOnce(Pixels, &mut Window, &mut App) -> Vec<Piece>>;

/// What an `arrange` of [`lines`] adds to its room when it decides how
/// many lines it takes: placed, the room may be a fraction of a px
/// narrower than the one the layout measured, and asking for a line more
/// than the layout gave would cut it.
pub fn laid_slack() -> Pixels {
    super::fixed(1.)
}

/// How many lines a part takes in a room this wide (in px on screen).
pub type Count = Box<dyn Fn(Pixels) -> usize>;

/// What a part of several lines measures as it asks for its layout: how
/// many lines it then takes in each room.
pub type Plan = Box<dyn FnOnce(&mut Window, &mut App) -> Count>;

/// A piece of a line: an element, at the width it needs or held to less.
pub struct Piece {
    element: AnyElement,
    /// The width it is held to; what it holds shortens to fit (see
    /// [`yielding`]).
    held_to: Option<Pixels>,
    /// Takes all the width it is held to, though it shows less: what
    /// follows it goes to the end.
    fills: bool,
    /// Starts the next line: what follows it starts at the start of the
    /// line under.
    breaks: bool,
}

impl Piece {
    /// `element` at the width it needs.
    pub fn whole(element: impl IntoElement) -> Self {
        Self {
            element: element.into_any_element(),
            held_to: None,
            fills: false,
            breaks: false,
        }
    }

    /// What ends a line of a part made with [`lines`]: the pieces after
    /// it start the next line.
    pub fn next_line() -> Self {
        Self {
            element: gpui_kit::div().into_any_element(),
            held_to: None,
            fills: false,
            breaks: true,
        }
    }

    /// A [`yielding`] element held to `width`.
    pub fn held(element: AnyElement, width: Pixels) -> Self {
        Self {
            element,
            held_to: Some(width),
            fills: false,
            breaks: false,
        }
    }

    /// [`Piece::held`], with `width` its own even where it shows less.
    pub fn filling(element: AnyElement, width: Pixels) -> Self {
        Self {
            fills: true,
            ..Self::held(element, width)
        }
    }
}

/// See the module's words.
pub struct Line {
    height: Pixels,
    gap: Pixels,
    /// For a part of several lines: what decides how many it takes.
    plan: Option<Plan>,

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
        plan: None,
        arrange: Some(Box::new(arrange)),
        placed: Vec::new(),
    }
}

/// A part of lines each `height` high, with `gap` between its pieces:
/// `plan` measures what it holds as it asks for its layout and says how
/// many lines it takes in each room; `arrange` gives what shows in the
/// room it gets, by the same rule, each line after the first started
/// with [`Piece::next_line`]. Placed, the room may be a fraction of a px
/// narrower than the one its layout was measured in ([`laid_slack`]).
/// It takes all the width its row leaves.
pub fn lines(
    height: Pixels,
    gap: Pixels,
    plan: impl FnOnce(&mut Window, &mut App) -> Count + 'static,
    arrange: impl FnOnce(Pixels, &mut Window, &mut App) -> Vec<Piece> + 'static,
) -> Line {
    Line {
        height,
        gap,
        plan: Some(Box::new(plan)),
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

/// More lines than any text said in a tooltip has.
const MANY_LINES: usize = 100;

/// A layer over a `relative` box that holds `text`, on one line or on a
/// few, and may be smaller than it: while the text is cut, pointing at it
/// says the whole of it.
pub fn whole_when_cut(id: impl Into<ElementId>, text: SharedString) -> impl IntoElement {
    let id = id.into();
    gpui_kit::canvas(
        move |bounds, window, cx| {
            is_cut(&text, bounds, window, cx).then(|| {
                let mut layer = gpui_kit::div()
                    .id(id)
                    .debug_selector(|| "whole-when-cut".into())
                    .size_full()
                    .tooltip(super::tip(text))
                    .into_any_element();
                layer.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                layer
            })
        },
        |_, layer, window, cx| {
            if let Some(mut layer) = layer {
                layer.paint(window, cx);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Whether a box at `bounds` is smaller than the `text` it holds, on one
/// line or on a few. Asked by a layer over the box, which has its text
/// style.
fn is_cut(text: &SharedString, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> bool {
    let mut line = gpui_kit::div()
        .whitespace_nowrap()
        .child(text.clone())
        .into_any_element();
    needs(&mut line, window, cx) > bounds.size.width + laid_slack() && {
        // More lines than the box shows. The box's own limit is the
        // layer's too, unless it says another.
        let wide = AvailableSpace::Definite(bounds.size.width);
        let mut whole = gpui_kit::div()
            .w(bounds.size.width)
            .whitespace_normal()
            .line_clamp(MANY_LINES)
            .child(text.clone())
            .into_any_element();
        let room = size(wide, AvailableSpace::MaxContent);
        let needs = whole.layout_as_root(room, window, cx).height;
        needs > bounds.size.height + laid_slack()
    }
}

/// Whether a text is cut in this frame, told by [`cut_probe`] to what is
/// drawn after it.
pub(super) type Cut = Rc<Cell<bool>>;

/// A layer over a `relative` box that holds `text`, which says in `cut`
/// whether the box is smaller than it.
pub(super) fn cut_probe(text: SharedString, cut: Cut) -> impl IntoElement {
    gpui_kit::canvas(
        move |bounds, window, cx| cut.set(is_cut(&text, bounds, window, cx)),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A layer over a `relative` box, after the one that fills `cut`: `whole`
/// while the text is cut, nothing while it shows whole.
pub(super) fn while_cut(cut: Cut, whole: impl IntoElement + 'static) -> impl IntoElement {
    gpui_kit::canvas(
        move |bounds, window, cx| {
            cut.get().then(|| {
                let mut layer = gpui_kit::div().size_full().child(whole).into_any_element();
                layer.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                layer
            })
        },
        |_, layer, window, cx| {
            if let Some(mut layer) = layer {
                layer.paint(window, cx);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// What of a line shows: its bounds, and before them the room a button
/// that starts it is pulled into ([`super::line_start`]), with the ring it
/// wears in focus.
fn shown(bounds: Bounds<Pixels>) -> ContentMask<Pixels> {
    let before = super::scaled_px(super::START_PAD) + super::fixed(super::families::RING_OUT);
    ContentMask {
        bounds: Bounds::from_corners(
            point(bounds.left() - before, bounds.top()),
            bounds.bottom_right(),
        ),
    }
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
        let Some(plan) = self.plan.take() else {
            style.size.height = self.height.into();
            return (window.request_layout(style, [], cx), ());
        };
        // Measured here, where the pieces can still be laid out; the
        // room is known only inside the measure, which can lay out none.
        let count = plan(window, cx);
        let height = self.height;
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let room = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent => Some(px(0.)),
                AvailableSpace::MaxContent => None,
            });
            let taken = room.map_or(1, |room| count(room).max(1));
            size(px(0.), height * taken as f32)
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
        let Some(arrange) = self.arrange.take() else {
            return;
        };
        let mut pieces = arrange(bounds.size.width, window, cx);
        let mut left = bounds.left();
        let mut line_top = bounds.top();
        window.with_content_mask(Some(shown(bounds)), |window| {
            for piece in &mut pieces {
                if piece.breaks {
                    left = bounds.left();
                    line_top += self.height;
                    continue;
                }
                let width = match piece.held_to {
                    Some(width) => AvailableSpace::Definite(width),
                    None => AvailableSpace::MaxContent,
                };
                let needed = piece.element.layout_as_root(
                    size(width, AvailableSpace::MaxContent),
                    window,
                    cx,
                );
                let top = line_top + (self.height - needed.height) / 2.;
                piece
                    .element
                    .prepaint_at(point(left.round(), top.round()), window, cx);
                let taken = piece.held_to.filter(|_| piece.fills);
                left += taken.unwrap_or(needed.width) + self.gap;
            }
        });
        self.placed = pieces
            .into_iter()
            .filter(|piece| !piece.breaks)
            .map(|piece| piece.element)
            .collect();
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
        window.with_content_mask(Some(shown(bounds)), |window| {
            for piece in &mut self.placed {
                piece.paint(window, cx);
            }
        });
    }
}
