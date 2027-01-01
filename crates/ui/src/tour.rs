//! The guided tour's mechanics (issue #105): where each [`TourAnchor`] is on
//! screen, and the spotlight that dims the window around one of them.
//!
//! The arrangements and screens tag what they draw ([`Anchored::tour_anchor`],
//! [`crate::kit::anchor`]); each tag records its bounds while the window
//! prepaints, into a map rebuilt every frame. The spotlight is drawn
//! deferred, after everything else has prepainted, so it reads the bounds
//! of the same frame: resizing the window or switching the interface style, the
//! theme or the language mid-tour only moves the light.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use bardo_app::{Side, Spot, TourAnchor};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, DispatchPhase, Element, ElementId,
    Global, GlobalElementId, HitboxBehavior, Hsla, InspectorElementId, LayoutId, MouseDownEvent,
    Pixels, Point, ScrollHandle, Size, Style, Window, WindowId, canvas, fill, outline, point, px,
    relative, size,
};

/// Space between the lit component and the ring.
pub(crate) const PADDING: f32 = 4.;
/// Space between the ring and the card.
const GAP: f32 = 12.;
/// The least space between the card and the window's edge.
const MARGIN: f32 = 12.;
/// How narrow a card that gives way ([`Spotlight::width`]) may be to stand
/// beside what is lit, and how wide to stand above or below it.
const NARROWEST: f32 = 260.;
const WIDEST: f32 = 560.;
/// The least height left to a card whose text then scrolls: its title and
/// buttons, and three lines of the text in the style with the tallest ones.
const SHORTEST: f32 = 224.;
/// A line of a card's text. A card that hides no more than this may be
/// shorter still.
const LINE: f32 = 24.;
/// How long the light takes to move to the next component.
pub(crate) const MOVE: Duration = Duration::from_millis(150);

/// Where an anchor was drawn in a frame.
#[derive(Clone)]
pub struct Tagged {
    pub bounds: Bounds<Pixels>,
    /// The part of `bounds` that an ancestor's scroll or clip leaves
    /// visible.
    pub visible: Bounds<Pixels>,
    /// `bounds` and what covers the top of the view over it, which it is
    /// scrolled clear of.
    clear: Bounds<Pixels>,
    /// The side the arrangement leaves open around it ([`Side::Open`]).
    pub facing: Side,
    /// The scroll that holds it, if any: the spotlight scrolls it into view.
    scroll: Option<ScrollHandle>,
}

/// Each window's anchors: the frame being drawn, and the last whole one.
#[derive(Default)]
struct Anchors(HashMap<WindowId, Frames>);

#[derive(Default)]
struct Frames {
    current: HashMap<TourAnchor, Tagged>,
    last: HashMap<TourAnchor, Tagged>,
    /// The scroll what prepaints now is in ([`scrolls`]).
    inside: Option<ScrollHandle>,
}

impl Global for Anchors {}

fn frames<'a>(window: &Window, cx: &'a mut App) -> &'a mut Frames {
    cx.default_global::<Anchors>()
        .0
        .entry(window.window_handle().window_id())
        .or_default()
}

/// Starts the window's map for a new frame. The window's root calls it
/// as it renders, before anything prepaints.
pub fn begin_frame(window: &Window, cx: &mut App) {
    let frames = frames(window, cx);
    frames.last = std::mem::take(&mut frames.current);
    frames.inside = None;
}

fn record(anchor: TourAnchor, tagged: Tagged, window: &Window, cx: &mut App) {
    frames(window, cx).current.insert(anchor, tagged);
}

/// Where `anchor` is in this frame, or the last one before it prepaints.
pub(crate) fn find(anchor: TourAnchor, window: &Window, cx: &mut App) -> Option<Tagged> {
    let frames = frames(window, cx);
    frames
        .current
        .get(&anchor)
        .or_else(|| frames.last.get(&anchor))
        .cloned()
}

/// An invisible child that records its parent's bounds under `anchor`.
fn probe(anchor: TourAnchor, facing: Side, scroll: Option<ScrollHandle>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let visible = bounds.intersect(&window.content_mask().bounds);
            // The scroll around it is the one it is in now: a screen may
            // name one of another view, which is not drawn.
            let scroll = frames(window, cx).inside.clone().or(scroll);
            let tagged = Tagged {
                bounds,
                visible,
                clear: crate::kit::uncovered(bounds),
                facing,
                scroll,
            };
            record(anchor, tagged, window, cx);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The first and the last child of what `scroll` scrolls: a control tagged
/// between them is known to be in it, so the tour
/// scrolls it into view rather than taking it for missing. Both are
/// invisible and take no space.
pub fn scrolls(scroll: Option<&ScrollHandle>) -> [AnyElement; 2] {
    let mark = |inside: Option<ScrollHandle>| {
        canvas(
            move |_, window, cx| frames(window, cx).inside = inside,
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
        .into_any_element()
    };
    [mark(scroll.cloned()), mark(None)]
}

/// Tags an element an arrangement draws with the anchor a tour points at.
/// Adds an invisible child that takes no space and no clicks.
pub trait Anchored: ParentElement + Sized {
    /// `facing` is the side its arrangement leaves open, where a step's card
    /// goes; `scroll`, the scroll that holds it, so the tour can bring it
    /// into view.
    fn tour_anchor(self, anchor: TourAnchor, facing: Side, scroll: Option<&ScrollHandle>) -> Self {
        self.child(probe(anchor, facing, scroll.cloned()))
    }
}

impl<E: ParentElement> Anchored for E {}

/// Scrolls `tagged` into its scroll's view. Returns whether it moved.
fn reveal(tagged: &Tagged) -> bool {
    let Some(scroll) = &tagged.scroll else {
        return false;
    };
    scroll_into_view(tagged.clear, scroll)
}

/// Scrolls `tagged` to the end of its scroll's view that leaves the most
/// room over or under it in `layer`, for a card. Returns whether it moved.
fn make_room(tagged: &Tagged, layer: Bounds<Pixels>) -> bool {
    let Some(scroll) = &tagged.scroll else {
        return false;
    };
    let current = scroll.offset();
    let by = roomier(
        tagged.clear,
        scroll.bounds(),
        layer,
        -scroll.max_offset().y - current.y..-current.y,
    );
    if by == px(0.) {
        return false;
    }
    scroll.set_offset(point(current.x, current.y + by));
    true
}

/// How far to move `lit` in `view`, within `reach`, for the most room over
/// or under it in `layer`; nothing when it has the most where it is.
fn roomier(
    lit: Bounds<Pixels>,
    view: Bounds<Pixels>,
    layer: Bounds<Pixels>,
    reach: Range<Pixels>,
) -> Pixels {
    let padding = crate::kit::scaled_px(PADDING);
    let start = view.top() + padding - lit.top();
    let end = view.bottom() - padding - lit.bottom();
    // Something longer than the view shows its start.
    let end = end.max(start);
    let room = |by: Pixels| {
        let over = lit.top() + by - layer.top();
        let under = layer.bottom() - lit.bottom() - by;
        over.max(under)
    };
    [start, end]
        .map(|by| by.min(reach.end).max(reach.start))
        .into_iter()
        .filter(|by| room(*by) > room(px(0.)) + crate::kit::fixed(1.))
        .max_by(|a, b| f32::from(room(*a)).total_cmp(&f32::from(room(*b))))
        .unwrap_or(px(0.))
}

/// Scrolls `scroll` so `bounds`, drawn inside it, shows; something taller
/// than the view shows its start. Returns whether it moved.
pub(crate) fn scroll_into_view(bounds: Bounds<Pixels>, scroll: &ScrollHandle) -> bool {
    let viewport = scroll.bounds();
    let delta = point(
        into_view(
            bounds.left(),
            bounds.right(),
            viewport.left(),
            viewport.right(),
        ),
        down_into_view(bounds, viewport),
    );
    let max = scroll.max_offset();
    let current = scroll.offset();
    let offset = current + delta;
    let offset = point(
        offset.x.clamp(-max.x, px(0.)),
        offset.y.clamp(-max.y, px(0.)),
    );
    if offset == current {
        return false;
    }
    scroll.set_offset(offset);
    true
}

/// How far what is at `bounds` moves down (up, below zero) to show in
/// `viewport`.
pub(crate) fn down_into_view(bounds: Bounds<Pixels>, viewport: Bounds<Pixels>) -> Pixels {
    into_view(
        bounds.top(),
        bounds.bottom(),
        viewport.top(),
        viewport.bottom(),
    )
}

/// How far to scroll along one axis so `start..end` shows in
/// `view_start..view_end`. Something longer than the view shows its start,
/// so the scroll settles instead of swinging between the two ends.
fn into_view(start: Pixels, end: Pixels, view_start: Pixels, view_end: Pixels) -> Pixels {
    let padding = crate::kit::scaled_px(PADDING);
    if start < view_start || end - start + padding * 2. > view_end - view_start {
        view_start - start + padding
    } else if end > view_end {
        view_end - end - padding
    } else {
        px(0.)
    }
}

/// Where the light was and is going, so it slides between components.
#[derive(Default)]
pub struct Motion {
    from: Option<Bounds<Pixels>>,
    to: Option<Bounds<Pixels>>,
    started: Option<Instant>,
}

impl Motion {
    /// The light's bounds now, heading for `target`, and whether it is
    /// still moving.
    fn at(
        &mut self,
        target: Option<Bounds<Pixels>>,
        now: Instant,
    ) -> (Option<Bounds<Pixels>>, bool) {
        if target != self.to {
            let (current, _) = self.shown(now);
            self.from = current.or(target);
            self.to = target;
            self.started = Some(now);
        }
        self.shown(now)
    }

    fn shown(&self, now: Instant) -> (Option<Bounds<Pixels>>, bool) {
        let (Some(from), Some(to), Some(started)) = (self.from, self.to, self.started) else {
            return (self.to, false);
        };
        if from == to {
            return (Some(to), false);
        }
        let t = (now.duration_since(started).as_secs_f32() / MOVE.as_secs_f32()).min(1.);
        if t >= 1. {
            return (Some(to), false);
        }
        // Ease out: quick to leave, gentle to arrive.
        let eased = 1. - (1. - t).powi(3);
        let mix = |a: Pixels, b: Pixels| a + (b - a) * eased;
        let bounds = Bounds {
            origin: point(
                mix(from.origin.x, to.origin.x),
                mix(from.origin.y, to.origin.y),
            ),
            size: Size {
                width: mix(from.size.width, to.size.width),
                height: mix(from.size.height, to.size.height),
            },
        };
        (Some(bounds), true)
    }
}

/// The ring drawn around what is lit.
#[derive(Clone, Copy)]
pub struct Ring {
    pub color: Hsla,
    pub width: Pixels,
    pub radius: Pixels,
}

/// What the spotlight lights, given which anchors this frame drew.
pub type Resolve = Rc<dyn Fn(&dyn Fn(TourAnchor) -> bool, &App) -> Spot>;

/// What a click or a missing anchor runs.
pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

/// A layer over the whole content area: the scrim around a lit component,
/// the ring, and a card placed beside the light (or in the middle).
pub struct Spotlight {
    resolve: Resolve,
    card: AnyElement,
    /// The width of a card that fills the width it is given
    /// ([`Spotlight::width`]); `None` for one that sets its own.
    width: Option<Pixels>,
    side: Side,
    scrim: Option<Hsla>,
    ring: Option<Ring>,
    /// Takes every click outside the card, so nothing changes by accident.
    block: bool,
    motion: Rc<RefCell<Motion>>,
    /// The lit anchor is missing and the step goes ([`Spot::Skip`]).
    on_skip: Option<Callback>,
    /// A click outside the card.
    on_outside: Option<Callback>,
    /// A mouse press anywhere in the window but the card, the title bar
    /// included, before whatever was pressed handles it (a pointer, #419):
    /// the layer goes first and the press goes on.
    on_any_press: Option<Callback>,
    /// A strip at the layer's top (the title bar) left undimmed and
    /// working: its window controls and drag stay usable, and an anchor
    /// there is still ringed.
    spare_top: Pixels,
}

impl Spotlight {
    pub fn new(resolve: Resolve, card: impl IntoElement, motion: Rc<RefCell<Motion>>) -> Self {
        Self {
            resolve,
            card: card.into_any_element(),
            width: None,
            side: Side::Open,
            scrim: None,
            ring: None,
            block: false,
            motion,
            on_skip: None,
            on_outside: None,
            on_any_press: None,
            spare_top: px(0.),
        }
    }

    /// For a card that fills the width it is given: it is `width` wide, or
    /// what lets it stand clear of what is lit where the window is small.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    pub fn spare_top(mut self, height: Pixels) -> Self {
        self.spare_top = height;
        self
    }

    /// The part of the layer the scrim dims and the blocking takes.
    fn cover(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        let spare = self.spare_top.min(bounds.size.height);
        Bounds {
            origin: point(bounds.origin.x, bounds.origin.y + spare),
            size: size(bounds.size.width, bounds.size.height - spare),
        }
    }

    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn dim(mut self, scrim: Hsla) -> Self {
        self.scrim = Some(scrim);
        self
    }

    pub fn ring(mut self, ring: Ring) -> Self {
        self.ring = Some(ring);
        self
    }

    pub fn block(mut self) -> Self {
        self.block = true;
        self
    }

    pub fn on_skip(mut self, callback: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_skip = Some(Rc::new(callback));
        self
    }

    pub fn on_outside(mut self, callback: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_outside = Some(Rc::new(callback));
        self
    }

    /// Runs `callback` on a press anywhere in the window but the card,
    /// without taking the press: with no [`Spotlight::block`], the control
    /// under it still does what it does.
    pub fn on_any_press(mut self, callback: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_any_press = Some(Rc::new(callback));
        self
    }
}

/// What prepaint found, for paint.
pub struct Placed {
    hole: Option<Bounds<Pixels>>,
    card: Bounds<Pixels>,
}

impl IntoElement for Spotlight {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Spotlight {
    type RequestLayoutState = ();
    type PrepaintState = Placed;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Asked here, where the text's style is inherited, and laid out in
        // `prepaint`, which knows the room what is lit leaves it.
        self.card.request_layout(window, cx);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Placed {
        // A component scrolled wholly out of view with no scroll to bring
        // it back (a screen's own control) counts as missing, so its
        // step falls back as it says instead of lighting nothing.
        let drawn: Vec<TourAnchor> = frames(window, cx)
            .current
            .iter()
            .filter(|(_, tagged)| tagged.scroll.is_some() || !tagged.visible.is_empty())
            .map(|(anchor, _)| *anchor)
            .collect();
        let spot = (self.resolve)(&|anchor| drawn.contains(&anchor), cx);
        let lit = match spot {
            Spot::Lit(anchor) => find(anchor, window, cx),
            Spot::Center => None,
            Spot::Skip => {
                if let Some(on_skip) = self.on_skip.clone() {
                    window.defer(cx, move |window, cx| on_skip(window, cx));
                }
                None
            }
        };
        if let Some(tagged) = &lit
            && tagged.visible != tagged.bounds
            && reveal(tagged)
        {
            window.request_animation_frame();
        }
        let target = lit.as_ref().and_then(|tagged| {
            let padded = tagged.visible.dilate(crate::kit::scaled_px(PADDING));
            let hole = padded.intersect(&bounds);
            (hole.size.width > px(0.) && hole.size.height > px(0.)).then_some(hole)
        });
        let (hole, moving) = self.motion.borrow_mut().at(target, Instant::now());
        if moving {
            window.request_animation_frame();
        }

        let facing = lit.as_ref().map_or(Side::Right, |tagged| tagged.facing);
        let side = match self.side {
            Side::Open => facing,
            side => side,
        };
        let ring = self.ring.map_or(px(0.), |ring| ring.width);
        let layer = self.cover(bounds);
        // The side and the size are those of where the light is going, so
        // they do not change on its way there.
        let Stand { side, size, whole } = arrange(
            layer,
            target.map(|target| target.dilate(ring)),
            side,
            self.width,
            &mut |room| {
                let room = room.map(AvailableSpace::Definite);
                self.card.layout_as_root(room, window, cx)
            },
        );
        if !whole && lit.as_ref().is_some_and(|lit| make_room(lit, layer)) {
            window.request_animation_frame();
        }
        let around = hole.map(|hole| hole.dilate(ring));
        let origin = place(layer, around, size, side);
        if self.block {
            window.insert_hitbox(layer, HitboxBehavior::BlockMouse);
        } else {
            // The card alone takes presses, scrolls and hover: what lies
            // under it never sees them. Inserted before the card's own, so
            // its buttons stay on top.
            let card = Bounds { origin, size };
            window.insert_hitbox(card, HitboxBehavior::BlockMouse);
        }
        let at = point(origin.x.round(), origin.y.round());
        self.card.prepaint_at(at, window, cx);
        Placed {
            hole,
            card: Bounds { origin, size },
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        placed: &mut Placed,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cover = self.cover(bounds);
        if let Some(scrim) = self.scrim {
            let hole = placed
                .hole
                .map(|hole| hole.intersect(&cover))
                .filter(|hole| hole.size.width > px(0.) && hole.size.height > px(0.));
            for part in around_hole(cover, hole) {
                window.paint_quad(fill(part, scrim));
            }
        }
        #[cfg(feature = "qa-plant")]
        if let Some(hole) = placed.hole.as_mut().filter(|_| self.ring.is_some()) {
            hole.origin += crate::kit::plant::ring();
        }
        if let (Some(ring), Some(hole)) = (self.ring, placed.hole) {
            window.paint_quad(
                outline(hole.dilate(ring.width), ring.color, BorderStyle::Solid)
                    .border_widths(ring.width)
                    .corner_radii(ring.radius + ring.width),
            );
        }
        self.card.paint(window, cx);
        if let Some(on_any_press) = self.on_any_press.clone() {
            let card = placed.card;
            // The capture phase runs before any element's own handler, so
            // the layer is gone before what the press opens shows.
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && !card.contains(&event.position) {
                    on_any_press(window, cx);
                }
            });
        }
        if let Some(on_outside) = self.on_outside.clone() {
            let card = placed.card;
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && cover.contains(&event.position)
                    && !card.contains(&event.position)
                {
                    on_outside(window, cx);
                }
            });
        }
    }
}

/// The layer around `hole`, as up to four rectangles; all of it without one.
fn around_hole(layer: Bounds<Pixels>, hole: Option<Bounds<Pixels>>) -> Vec<Bounds<Pixels>> {
    let Some(hole) = hole else {
        return vec![layer];
    };
    let rect = |left: Pixels, top: Pixels, right: Pixels, bottom: Pixels| Bounds {
        origin: point(left, top),
        size: Size {
            width: (right - left).max(px(0.)),
            height: (bottom - top).max(px(0.)),
        },
    };
    vec![
        rect(layer.left(), layer.top(), layer.right(), hole.top()),
        rect(layer.left(), hole.bottom(), layer.right(), layer.bottom()),
        rect(layer.left(), hole.top(), hole.left(), hole.bottom()),
        rect(hole.right(), hole.top(), layer.right(), hole.bottom()),
    ]
}

fn opposite(side: Side) -> Side {
    match side {
        Side::Right | Side::Open => Side::Left,
        Side::Left => Side::Right,
        Side::Below => Side::Above,
        Side::Above => Side::Below,
    }
}

/// The room on `side` of `lit` in `layer`, for a card that keeps its
/// distance from both. The other axis is the whole layer's.
fn room(layer: Bounds<Pixels>, lit: Bounds<Pixels>, side: Side) -> Size<Pixels> {
    let margin = crate::kit::scaled_px(MARGIN);
    let gap = crate::kit::scaled_px(GAP);
    let whole = size(
        (layer.size.width - margin * 2.).max(px(0.)),
        (layer.size.height - margin * 2.).max(px(0.)),
    );
    let beside = |free: Pixels| (free - gap - margin).max(px(0.));
    match side {
        Side::Right | Side::Open => size(beside(layer.right() - lit.right()), whole.height),
        Side::Left => size(beside(lit.left() - layer.left()), whole.height),
        Side::Below => size(whole.width, beside(layer.bottom() - lit.bottom())),
        Side::Above => size(whole.width, beside(lit.top() - layer.top())),
    }
}

/// Where a card stands beside what is lit.
struct Stand {
    side: Side,
    size: Size<Pixels>,
    /// It shows its whole text and covers nothing of what is lit.
    whole: bool,
}

/// The side of `lit` a card stands on, and its size there. `measure` lays
/// the card out in a room and says the size it took.
///
/// It is the first with room for the card as it is: `side`, the other side,
/// then the other axis. A card with a `width` gives way before it covers
/// what is lit: narrower beside it or wider above or below it, and last with
/// its text scrolling. When not even that has room, it stands where it
/// covers the least of it.
fn arrange(
    layer: Bounds<Pixels>,
    lit: Option<Bounds<Pixels>>,
    side: Side,
    width: Option<Pixels>,
    measure: &mut dyn FnMut(Size<Pixels>) -> Size<Pixels>,
) -> Stand {
    let margin = crate::kit::scaled_px(MARGIN);
    let whole = size(
        (layer.size.width - margin * 2.).max(px(0.)),
        (layer.size.height - margin * 2.).max(px(0.)),
    );
    let usual = size(width.unwrap_or(whole.width).min(whole.width), whole.height);
    let card = measure(usual);
    let Some(lit) = lit else {
        return Stand {
            side,
            size: card,
            whole: true,
        };
    };
    let across = match side {
        Side::Right | Side::Open | Side::Left => [Side::Below, Side::Above],
        Side::Below | Side::Above => [Side::Right, Side::Left],
    };
    let sides = [side, opposite(side), across[0], across[1]];
    let fits = |card: Size<Pixels>, side: Side| {
        let room = room(layer, lit, side);
        card.width <= room.width && card.height <= room.height
    };
    if let Some(side) = sides.into_iter().find(|side| fits(card, *side)) {
        return Stand {
            side,
            size: card,
            whole: true,
        };
    }
    let narrowest = crate::kit::scaled_px(NARROWEST);
    // What each side with some room gives a card that gives way.
    let given: Vec<(Side, Size<Pixels>)> = sides
        .into_iter()
        .filter(|_| width.is_some())
        .map(|side| {
            let room = room(layer, lit, side);
            let widest = match side {
                Side::Below | Side::Above => crate::kit::scaled_px(WIDEST),
                Side::Right | Side::Open | Side::Left => usual.width,
            };
            (side, size(room.width.min(widest), room.height))
        })
        .filter(|(_, given)| given.width >= narrowest)
        .collect();
    for (side, given) in &given {
        let card = measure(size(given.width, whole.height));
        if fits(card, *side) {
            return Stand {
                side: *side,
                size: card,
                whole: true,
            };
        }
    }
    // The tallest room, for a text that scrolls the least.
    let tallest = given
        .iter()
        .max_by(|(_, a), (_, b)| f32::from(a.height).total_cmp(&f32::from(b.height)));
    if let Some((side, given)) = tallest
        && {
            let whole = measure(size(given.width, whole.height)).height;
            given.height >= crate::kit::scaled_px(SHORTEST)
                || whole - given.height <= crate::kit::scaled_px(LINE)
        }
    {
        return Stand {
            side: *side,
            size: measure(*given),
            whole: false,
        };
    }
    let covered = |(side, size): &(Side, Size<Pixels>)| {
        let card = Bounds {
            origin: place(layer, Some(lit), *size, *side),
            size: *size,
        };
        let covered = card.intersect(&lit).size;
        (f32::from(covered.width) * f32::from(covered.height)).round()
    };
    let mut stands: Vec<(Side, Size<Pixels>)> = sides.map(|side| (side, card)).to_vec();
    for (side, given) in given {
        stands.push((side, measure(size(given.width, whole.height))));
    }
    let (side, chosen) = stands
        .into_iter()
        .min_by(|a, b| covered(a).total_cmp(&covered(b)))
        .unwrap_or((side, card));
    // The card is drawn as it was last laid out.
    Stand {
        side,
        size: measure(size(chosen.width, whole.height)),
        whole: false,
    }
}

/// Where a card of `size` goes: on `side` of `lit`, in the middle of
/// `layer` with nothing lit. Always inside `layer`, `MARGIN` from its edge.
fn place(
    layer: Bounds<Pixels>,
    lit: Option<Bounds<Pixels>>,
    size: Size<Pixels>,
    side: Side,
) -> Point<Pixels> {
    let margin = crate::kit::scaled_px(MARGIN);
    let gap = crate::kit::scaled_px(GAP);
    let origin = match (lit, side) {
        (None, _) => point(
            layer.left() + (layer.size.width - size.width) / 2.,
            layer.top() + (layer.size.height - size.height) / 2.,
        ),
        (Some(lit), Side::Right | Side::Open) => point(lit.right() + gap, lit.top()),
        (Some(lit), Side::Left) => point(lit.left() - gap - size.width, lit.top()),
        (Some(lit), Side::Below) => point(lit.left(), lit.bottom() + gap),
        (Some(lit), Side::Above) => point(lit.left(), lit.top() - gap - size.height),
    };
    let max_x = (layer.right() - size.width - margin).max(layer.left() + margin);
    let max_y = (layer.bottom() - size.height - margin).max(layer.top() + margin);
    point(
        origin.x.clamp(layer.left() + margin, max_x),
        origin.y.clamp(layer.top() + margin, max_y),
    )
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::UiStyle;
    use bardo_app::{CatalogPlace, Destination, Tour, WhenMissing};

    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: Size {
                width: px(w),
                height: px(h),
            },
        }
    }

    const CARD: Size<Pixels> = Size {
        width: px(360.),
        height: px(200.),
    };

    /// Where `CARD` stands.
    fn stand(layer: Bounds<Pixels>, lit: Option<Bounds<Pixels>>, side: Side) -> Bounds<Pixels> {
        stand_tall(CARD.height, layer, lit, side)
    }

    /// Where a card as wide as `CARD` and `tall` at that width stands. Its
    /// text takes the same area at any other, and scrolls in less height.
    fn stand_tall(
        tall: Pixels,
        layer: Bounds<Pixels>,
        lit: Option<Bounds<Pixels>>,
        side: Side,
    ) -> Bounds<Pixels> {
        let area = f32::from(CARD.width) * f32::from(tall);
        let mut measure = |room: Size<Pixels>| {
            let height = px(area / f32::from(room.width));
            size(room.width, height.min(room.height))
        };
        let card = arrange(layer, lit, side, Some(CARD.width), &mut measure);
        Bounds {
            origin: place(layer, lit, card.size, card.side),
            size: card.size,
        }
    }

    #[test]
    fn what_is_lit_moves_to_where_it_leaves_the_most_room() {
        let layer = rect(0., 32., 800., 568.);
        let view = rect(50., 200., 700., 400.);
        let lit = rect(60., 204., 680., 290.);
        let by = |lit, reach| roomier(lit, view, layer, reach);
        // Down, where the header leaves room over it, as far as it goes.
        assert_eq!(by(lit, px(-500.)..px(300.)), px(102.));
        assert_eq!(by(lit, px(-500.)..px(90.)), px(90.));
        // Moved, it stays.
        let moved = rect(60., 306., 680., 290.);
        assert_eq!(by(moved, px(-602.)..px(198.)), px(0.));
        // Up, at the start of the list.
        let low = rect(60., 270., 680., 120.);
        assert_eq!(by(low, px(-500.)..px(0.)), px(-66.));
        // Longer than the view, it keeps its start in it.
        let long = rect(60., 204., 680., 900.);
        assert_eq!(by(long, px(-900.)..px(300.)), px(0.));
    }

    #[test]
    fn the_card_gives_way_before_it_covers_what_is_lit() {
        let layer = rect(0., 0., 640., 560.);
        let panel = rect(330., 80., 310., 480.);
        let card = stand(layer, Some(panel), Side::Left);
        assert_eq!(card.size.width, px(306.), "narrower beside a panel");
        assert!(card.right() <= panel.left());

        let wide = rect(60., 190., 560., 190.);
        let card = stand(layer, Some(wide), Side::Right);
        assert_eq!(card.size.width, px(560.), "wider below a card");
        assert!(card.top() >= wide.bottom());

        let high = rect(60., 40., 560., 260.);
        let card = stand_tall(px(400.), layer, Some(high), Side::Right);
        assert_eq!(card.size, size(px(560.), px(236.)), "its text scrolls");
        assert!(card.top() >= high.bottom());

        // Shorter than its text needs, but for less than a line.
        let higher = rect(60., 40., 560., 290.);
        let card = stand_tall(px(330.), layer, Some(higher), Side::Right);
        assert_eq!(card.size.height, px(206.));
        assert!(card.top() >= higher.bottom());
        // With too little of its text left, it covers some instead.
        let card = stand_tall(px(400.), layer, Some(higher), Side::Right);
        assert!(card.size.height > px(250.));
        assert!(card.top() < higher.bottom());

        let most = rect(60., 40., 560., 400.);
        let card = stand(layer, Some(most), Side::Right);
        assert_eq!(card.size.width, px(560.), "over the least of it");
        assert!(card.top() > px(400.));

        let all = rect(4., 4., 632., 552.);
        let card = stand(layer, Some(all), Side::Right);
        assert_eq!(card.size, CARD, "as usual over what fills the window");
    }

    #[test]
    fn the_card_sits_on_the_preferred_side() {
        let layer = rect(0., 0., 1200., 800.);
        let sidebar_group = rect(0., 100., 216., 120.);
        assert_eq!(
            stand(layer, Some(sidebar_group), Side::Right).origin,
            point(px(228.), px(100.))
        );
        let top_tab = rect(300., 0., 120., 44.);
        assert_eq!(
            stand(layer, Some(top_tab), Side::Below).origin,
            point(px(300.), px(56.))
        );
    }

    #[test]
    fn the_card_flips_when_its_side_has_no_room() {
        let layer = rect(0., 0., 1200., 800.);
        let right_edge = rect(1000., 300., 190., 40.);
        let origin = stand(layer, Some(right_edge), Side::Right).origin;
        assert_eq!(origin, point(px(628.), px(300.)), "to the left");
        let bottom = rect(100., 700., 200., 60.);
        let origin = stand(layer, Some(bottom), Side::Below).origin;
        assert_eq!(origin, point(px(100.), px(488.)), "above");
    }

    #[test]
    fn the_card_stays_in_the_window() {
        let layer = rect(0., 0., 1200., 800.);
        let low = rect(0., 700., 216., 90.);
        let origin = stand(layer, Some(low), Side::Right).origin;
        assert_eq!(origin, point(px(228.), px(588.)), "pulled up");
        assert_eq!(
            stand(layer, None, Side::Right).origin,
            point(px(420.), px(300.)),
            "centered"
        );
    }

    #[test]
    fn the_scrim_leaves_the_hole_lit() {
        let layer = rect(0., 0., 100., 100.);
        let parts = around_hole(layer, Some(rect(20., 30., 40., 10.)));
        let area: f32 = parts
            .iter()
            .map(|part| f32::from(part.size.width) * f32::from(part.size.height))
            .sum();
        assert_eq!(area, 100. * 100. - 40. * 10.);
        for part in &parts {
            let overlap = part.intersect(&rect(20., 30., 40., 10.));
            assert!(
                overlap.size.width <= px(0.) || overlap.size.height <= px(0.),
                "{part:?} covers the hole"
            );
        }
        assert_eq!(around_hole(layer, None), vec![layer]);
    }

    #[test]
    fn scrolling_into_view_settles() {
        let view = (px(0.), px(200.));
        assert_eq!(into_view(px(50.), px(100.), view.0, view.1), px(0.));
        assert_eq!(into_view(px(-30.), px(20.), view.0, view.1), px(34.));
        assert_eq!(into_view(px(180.), px(240.), view.0, view.1), px(-44.));
        // Longer than the view: its start shows, wherever it is.
        let long = into_view(px(-30.), px(300.), view.0, view.1);
        assert_eq!(long, px(34.));
        assert_eq!(
            into_view(px(-30.) + long, px(300.) + long, view.0, view.1),
            px(0.)
        );
    }

    #[test]
    fn the_light_slides_then_settles() {
        let mut motion = Motion::default();
        let start = Instant::now();
        let first = rect(0., 0., 100., 50.);
        assert_eq!(motion.at(Some(first), start), (Some(first), false));
        let second = rect(0., 200., 100., 50.);
        assert_eq!(motion.at(Some(second), start), (Some(first), true));
        let (halfway, moving) = motion.at(Some(second), start + MOVE / 2);
        assert!(moving);
        let y = halfway.unwrap().origin.y;
        assert!(y > px(0.) && y < px(200.), "{y:?}");
        assert_eq!(
            motion.at(Some(second), start + MOVE * 2),
            (Some(second), false)
        );
    }

    /// Each interface style's arrangement, as source: its own module and
    /// what every arrangement draws the same way.
    fn style_source(style: UiStyle) -> &'static str {
        match style {
            UiStyle::Bancada => concat!(
                include_str!("layout/bancada.rs"),
                include_str!("layout/common.rs")
            ),
            UiStyle::Palco => concat!(
                include_str!("layout/palco.rs"),
                include_str!("layout/common.rs")
            ),
            UiStyle::Caderno => concat!(
                include_str!("layout/caderno.rs"),
                include_str!("layout/common.rs")
            ),
        }
    }

    /// The screens that tag their own controls, in every style alike.
    const SCREENS: [&str; 79] = [
        include_str!("research.rs"),
        include_str!("themes.rs"),
        include_str!("performance.rs"),
        include_str!("projects.rs"),
        include_str!("projects/script_page.rs"),
        include_str!("projects/brief.rs"),
        include_str!("projects/highlight.rs"),
        include_str!("dossier.rs"),
        include_str!("dossier_media.rs"),
        include_str!("media_pool.rs"),
        include_str!("media_banks.rs"),
        include_str!("projects/music.rs"),
        include_str!("projects/capture.rs"),
        include_str!("projects/scenes.rs"),
        include_str!("projects/made_review.rs"),
        include_str!("projects/scene_chat.rs"),
        include_str!("projects/found_scenes.rs"),
        include_str!("projects/custom_scenes.rs"),
        include_str!("projects/composed_scenes.rs"),
        include_str!("projects/three_d_scenes.rs"),
        include_str!("projects/render.rs"),
        include_str!("projects/stage_video.rs"),
        include_str!("projects/post_now.rs"),
        include_str!("editor.rs"),
        include_str!("editor/framing.rs"),
        include_str!("editor/timeline.rs"),
        include_str!("editor/suggestions.rs"),
        include_str!("editor/pacing.rs"),
        include_str!("editor/retention.rs"),
        include_str!("metrics.rs"),
        include_str!("personas.rs"),
        include_str!("products.rs"),
        include_str!("product_cutout.rs"),
        include_str!("world.rs"),
        include_str!("pose_sheet.rs"),
        include_str!("highlights.rs"),
        include_str!("highlights/batch.rs"),
        include_str!("highlights/posting.rs"),
        include_str!("highlights/finding.rs"),
        include_str!("highlights/matching.rs"),
        include_str!("highlights/transcript.rs"),
        include_str!("styles.rs"),
        include_str!("style_reference.rs"),
        include_str!("who_appears.rs"),
        include_str!("product_sheet.rs"),
        include_str!("ad_angles.rs"),
        include_str!("templates.rs"),
        include_str!("channels.rs"),
        include_str!("network_accounts.rs"),
        include_str!("settings.rs"),
        include_str!("settings_motion_guides.rs"),
        include_str!("settings_checks.rs"),
        include_str!("settings_keys.rs"),
        include_str!("settings_licences.rs"),
        include_str!("settings_places.rs"),
        include_str!("settings_custom_scenes.rs"),
        include_str!("settings_three_d.rs"),
        include_str!("storage.rs"),
        include_str!("project_keys.rs"),
        include_str!("backup.rs"),
        include_str!("settings_transfer.rs"),
        include_str!("updates.rs"),
        include_str!("privacy.rs"),
        include_str!("missed.rs"),
        include_str!("projects/export.rs"),
        include_str!("projects/credits.rs"),
        include_str!("projects/list.rs"),
        include_str!("projects/loose.rs"),
        include_str!("projects/upload.rs"),
        include_str!("projects/youtube.rs"),
        include_str!("projects/post_review.rs"),
        include_str!("projects/versions.rs"),
        include_str!("costs.rs"),
        include_str!("jobs.rs"),
        include_str!("project_switcher.rs"),
        include_str!("appearance_panel.rs"),
        include_str!("command_palette.rs"),
        include_str!("overview.rs"),
        include_str!("parts.rs"),
    ];

    /// How an arrangement tags `anchor`: a section's group and each place come
    /// from the navigation it is handed, which holds every one.
    fn tag(anchor: TourAnchor) -> String {
        match anchor {
            TourAnchor::NavGroup(_) => "TourAnchor::NavGroup(group.section)".to_owned(),
            TourAnchor::NavPlace(place) => {
                let pinned = Destination::PINNED.contains(&place);
                if pinned {
                    "TourAnchor::NavPlace(".to_owned()
                } else {
                    "TourAnchor::NavPlace(*place)".to_owned()
                }
            }
            part => format!("TourAnchor::{part:?}"),
        }
    }

    #[test]
    fn every_anchor_a_tour_uses_is_tagged_in_every_style() {
        for tour in Tour::ALL {
            for step in tour.steps {
                let fallback = match step.when_missing {
                    WhenMissing::LightPart(part) | WhenMissing::LightOrSkip(part) => Some(part),
                    WhenMissing::Skip | WhenMissing::Center => None,
                };
                for anchor in step.anchor.into_iter().chain(fallback) {
                    if let TourAnchor::Control(control) = anchor {
                        let tag = format!("TourAnchor::Control(Control::{control:?})");
                        assert!(
                            SCREENS.iter().any(|source| source.contains(&tag)),
                            "no screen tags {control:?} ({:?} step {})",
                            tour.id,
                            step.key
                        );
                        continue;
                    }
                    for style in UiStyle::ALL {
                        assert!(
                            style_source(*style).contains(&tag(anchor)),
                            "{style:?} does not tag {anchor:?} ({:?} step {})",
                            tour.id,
                            step.key
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_anchor_the_place_catalog_lists_is_tagged() {
        // Its tour anchors are checked above; this covers the pointer-only
        // ones too (#418).
        for place in CatalogPlace::all() {
            for anchor in place.anchors() {
                if let TourAnchor::Control(control) = anchor.anchor {
                    let tag = format!("TourAnchor::Control(Control::{control:?})");
                    assert!(
                        SCREENS.iter().any(|source| source.contains(&tag)),
                        "no screen tags {control:?} ({})",
                        place.code()
                    );
                    continue;
                }
                for style in UiStyle::ALL {
                    assert!(
                        style_source(*style).contains(&tag(anchor.anchor)),
                        "{style:?} does not tag {:?} ({})",
                        anchor.anchor,
                        place.code()
                    );
                }
            }
        }
    }

    /// The arms of the `match` an arrangement draws its pinned places with, as
    /// (the place an arm names, or `None` for `_`, and the arm's code).
    fn pinned_arms(source: &str) -> Vec<(Option<&str>, String)> {
        let start = ["nav.pinned.iter().map(", "for item in &nav.pinned {"]
            .iter()
            .find_map(|marker| source.find(marker))
            .expect("the arrangement draws the pinned places");
        let mut arms: Vec<(Option<&str>, String)> = Vec::new();
        // Arms start at the first arm's indent; a `match` inside one is its
        // code.
        let mut indent = None;
        for line in source[start..].lines().skip(1) {
            if line.starts_with("    }") {
                break;
            }
            let code = line.trim_start();
            let depth = line.len() - code.len();
            let arm = code.starts_with("Destination::") || code.starts_with("_ =>");
            if arm && indent.is_none() {
                indent = Some(depth);
            }
            if arm && indent == Some(depth) {
                let name = code
                    .strip_prefix("Destination::")
                    .and_then(|rest| rest.split_once(" =>"))
                    .map(|(name, _)| name);
                arms.push((name, String::new()));
            }
            if let Some((_, body)) = arms.last_mut() {
                body.push_str(line);
                body.push('\n');
            }
        }
        arms
    }

    #[test]
    fn every_pinned_place_is_tagged_in_every_style() {
        // Each style draws the pinned places its own way, one arm each.
        for style in UiStyle::ALL {
            let arms = pinned_arms(style_source(*style));
            for place in Destination::PINNED {
                let name = format!("{place:?}");
                let arm = arms
                    .iter()
                    .find(|(named, _)| *named == Some(name.as_str()))
                    .or_else(|| arms.iter().find(|(named, _)| named.is_none()))
                    .unwrap_or_else(|| panic!("{style:?} does not draw {name}"));
                assert!(
                    arm.1.contains("TourAnchor::NavPlace("),
                    "{style:?} does not tag {name}"
                );
            }
        }
    }

    /// A tour lights the scenes as the collection whichever form shows
    /// them: the gallery is tagged by the arrangement that lays it out,
    /// the table tags itself.
    #[test]
    fn the_scenes_are_tagged_as_the_collection_in_every_form() {
        let forms = include_str!("parts/scenes.rs");
        let table = forms
            .split("pub fn table(")
            .nth(1)
            .and_then(|rest| rest.split("\npub fn ").next())
            .expect("the table of scenes");
        assert!(table.contains("TourAnchor::Collection"));
        // The reading view tags itself too, and the scene open in it as
        // the inspector, whose place it takes.
        let reading = forms
            .split("pub fn reading(")
            .nth(1)
            .and_then(|rest| rest.split("\n/// A scene's miniature").next())
            .expect("the reading view of scenes");
        assert!(reading.contains("TourAnchor::Collection"));
        assert!(reading.contains("TourAnchor::Inspector"));
        for style in UiStyle::ALL {
            assert!(
                style_source(*style).contains("scenes::reading("),
                "{style:?}"
            );
            let source = style_source(*style);
            assert!(source.contains("scenes::gallery("), "{style:?}");
            assert!(source.contains("scenes::table("), "{style:?}");
        }
    }
}
