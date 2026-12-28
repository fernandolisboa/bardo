//! What stays in sight at the top of a scroll while what is under it goes
//! by (issue #904): the player over a narration's notes. In its own place
//! it is drawn as anything else; scrolled past, it stops at the top of the
//! view until the end of what it is over.

use std::cell::Cell;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, FlexDirection, GlobalElementId, HitboxBehavior,
    Hsla, InspectorElementId, LayoutId, Pixels, ScrollHandle, Style, Window, div, fill, point,
    relative,
};

use super::{fixed, scaled_px};
use crate::appearance::look;

/// The room round it at the top of the view, and to what is under it.
const AROUND: f32 = 8.;
/// How far its ground goes past its sides, for the shadow of a card and the
/// ring of a control that go by under it. The page has that room.
const SIDES: f32 = 16.;
/// It takes no more than this part of the view: in a lower one it goes by
/// as the rest does.
const AT_MOST: f32 = 1. / 3.;

thread_local! {
    /// How much of the top of the view is covered for what is laid out now.
    static COVER: Cell<Pixels> = const { Cell::new(Pixels::ZERO) };
}

/// `bounds` with what covers the top of the view over it, for a scroll that
/// brings it into view: it then shows under the cover and not behind it.
pub(crate) fn uncovered(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let cover = COVER.get();
    Bounds::from_corners(
        point(bounds.left(), bounds.top() - cover),
        bounds.bottom_right(),
    )
}

/// `head` over `rest`, in the page that `scroll` scrolls: `head` stays at
/// the top of the view while `rest` goes by under it.
pub fn stuck(
    head: impl IntoElement,
    rest: impl IntoElement,
    scroll: &ScrollHandle,
) -> impl IntoElement {
    // The head is drawn last, over the rest, and comes first for Tab.
    let part = |at: isize, part: AnyElement| {
        let part = div().w_full().tab_index(at).tab_group().child(part);
        part.into_any_element()
    };
    let both = Stuck {
        head: part(0, head.into_any_element()),
        rest: part(1, rest.into_any_element()),
        scroll: scroll.clone(),
    };
    div().w_full().tab_index(0).tab_group().child(both)
}

struct Stuck {
    head: AnyElement,
    rest: AnyElement,
    scroll: ScrollHandle,
}

impl IntoElement for Stuck {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Stuck {
    type RequestLayoutState = LayoutId;
    /// The ground behind the head while it is out of its place.
    type PrepaintState = Option<Bounds<Pixels>>;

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
    ) -> (LayoutId, LayoutId) {
        let head = self.head.request_layout(window, cx);
        let rest = self.rest.request_layout(window, cx);
        let mut style = Style {
            display: gpui_kit::Display::Flex,
            flex_direction: FlexDirection::Column,
            ..Style::default()
        };
        style.size.width = relative(1.).into();
        style.gap.height = scaled_px(AROUND).into();
        (window.request_layout(style, [head, rest], cx), head)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        head: &mut LayoutId,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let head = window.layout_bounds(*head);
        let view = self.scroll.bounds();
        let (around, sides) = (scaled_px(AROUND), scaled_px(SIDES));
        let cover = head.size.height + around * 2.;
        let fits = cover <= view.size.height * AT_MOST;

        let before = COVER.replace(if fits { cover } else { fixed(0.) });
        self.rest.prepaint(window, cx);
        COVER.set(before);

        let down = (view.top() + around - head.top())
            .min(bounds.bottom() - head.bottom())
            .max(fixed(0.));
        let ground = (fits && down > fixed(0.)).then(|| {
            let ground = Bounds::from_corners(
                point(bounds.left() - sides, head.top() + down - around),
                point(bounds.right() + sides, head.bottom() + down + around),
            );
            // What goes by under it takes no click; the wheel still
            // scrolls the page.
            window.insert_hitbox(ground, HitboxBehavior::BlockMouseExceptScroll);
            ground
        });
        let down = if ground.is_some() { down } else { fixed(0.) };
        window.with_element_offset(point(fixed(0.), down), |window| {
            self.head.prepaint(window, cx);
        });
        ground
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayoutId,
        ground: &mut Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.rest.paint(window, cx);
        if let Some(ground) = *ground {
            let t = look(cx).tokens;
            let mut quad = |at: Bounds<Pixels>, ink: Hsla| window.paint_quad(fill(at, ink));
            quad(ground, t.app);
            let sides = scaled_px(SIDES);
            let (left, right) = (ground.left() + sides, ground.right() - sides);
            let edge = Bounds::from_corners(
                point(left, ground.bottom() - t.border_width),
                point(right, ground.bottom()),
            );
            quad(edge, t.border);
        }
        self.head.paint(window, cx);
    }
}
