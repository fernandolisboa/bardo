//! Where Tab may stop (issue #931): on what is in sight, never on what an
//! open panel covers, and never out of an open dialog.
//!
//! What lies over the screen says so with one of two wrappers, and the
//! rest follows from where things are drawn:
//!
//! - [`lies_over`], a panel over a side of the screen: what it covers takes
//!   no focus while it is covered; what it leaves in sight still does.
//! - [`dialog`], over the whole screen: the focus stays in it until it
//!   closes.
//!
//! Both give the focus back, as they close, to what had it before they
//! opened. Every control the keyboard reaches says where it is as it is
//! laid out ([`super::reach`]); what is laid out before a panel, and where
//! the panel is, is under it.

use std::cell::RefCell;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Div, ElementId, FocusHandle, KeyBinding, NoAction, Pixels, Stateful,
    WeakFocusHandle, Window, actions, point,
};

use super::reach::Around;
use super::{fixed, scaled_px};

actions!(bardo, [NextStop, PreviousStop]);

/// The shell's key context: its Tab goes before the library's, which knows
/// of no panel, and after that of a field or a list that uses the key.
pub const CONTEXT: &str = "Shell";

/// The key context of a popover's content that has a field, a button or
/// choices. The library binds Enter and Space to closing its popovers, ahead
/// of whatever has the keyboard: in here they press and type instead.
pub const IN_POPOVER: &str = "InPopover";

/// The key context of a dialog in a popover: Esc closes the dialog, which
/// hears it, and not the popover, whose binding the library puts first.
pub const DIALOG_IN_POPOVER: &str = "DialogInPopover";

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextStop, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PreviousStop, Some(CONTEXT)),
        KeyBinding::new("enter", NoAction, Some(IN_POPOVER)),
        KeyBinding::new("space", NoAction, Some(IN_POPOVER)),
        KeyBinding::new("escape", NoAction, Some(DIALOG_IN_POPOVER)),
    ]);
}

/// How much of a control a panel may cover and leave it whole: its ring,
/// and what rounding takes, at both ends.
const RING_AT_MOST: f32 = 8.;
/// What must show of something a panel covers in part (a list, a wide
/// field) for it to be of use, in px at 100%. Anything smaller, and a
/// button of any size, must show whole.
const OF_USE: (f32, f32) = (160., 48.);

/// A control the keyboard reaches.
struct Stop {
    focus: WeakFocusHandle,
    /// Where it shows once the scrolls around it brought it in sight.
    at: Bounds<Pixels>,
    order: usize,
    kind: Kind,
}

/// What a control is, where it matters to Tab.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Shows whole or takes no focus: what a cover hides of it may be its
    /// price.
    Button,
    /// A button in a line of text. One in a field's hint shows only while
    /// the field has the focus.
    Link,
    Other,
}

/// What lies over the screen.
struct Over {
    focus: WeakFocusHandle,
    at: Bounds<Pixels>,
    order: usize,
    holds: Holds,
    /// A card in the screen ([`asking`]), which covers nothing.
    card: bool,
}

/// How what lies over the screen takes the keyboard as it opens.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    /// It takes no more than what it covers.
    Nothing,
    /// A dialog, which keeps it: on itself, or on one of its answers.
    Itself,
    First,
    Last,
}

/// What is laid out in a frame, in order.
#[derive(Default)]
struct Drawn {
    stops: Vec<Stop>,
    overs: Vec<Over>,
    /// What the keyboard goes through as one ([`super::group`]).
    groups: Vec<Vec<FocusHandle>>,
    /// The *Save* of the form on screen.
    save: Option<WeakFocusHandle>,
    /// The scrolls around what is laid out now, the outermost first.
    views: Vec<Bounds<Pixels>>,
    order: usize,
}

/// Something open over the screen, and what had the focus before it.
struct Opened {
    over: WeakFocusHandle,
    back: Option<WeakFocusHandle>,
    card: bool,
}

#[derive(Default)]
struct Stops {
    drawn: Drawn,
    opened: Vec<Opened>,
    /// What has the focus in this frame, and what had it before that.
    held: Option<WeakFocusHandle>,
    before: Option<WeakFocusHandle>,
    /// What has the focus and was not in the last frame.
    awaited: Option<WeakFocusHandle>,
    /// While a link has the focus, what had it before.
    before_link: Option<WeakFocusHandle>,
    /// The window's root.
    home: Option<WeakFocusHandle>,
    /// The control that took the keyboard with it as it was turned off (a
    /// *Save* with nothing left to save), while the root has it: the next
    /// Tab goes on from there.
    left: Option<WeakFocusHandle>,
}

thread_local! {
    /// Bardo has one window, drawn on this thread.
    static STOPS: RefCell<Stops> = RefCell::default();
}

/// `bounds` moved by a scroll that shows `view` until it is in sight, and
/// what shows of it then.
fn scrolled_into(bounds: Bounds<Pixels>, view: Bounds<Pixels>) -> Bounds<Pixels> {
    let along = |start: Pixels, end: Pixels, from: Pixels, to: Pixels| {
        // Of what is longer than the view, the start shows.
        if start < from || end - start > to - from {
            from - start
        } else {
            (to - end).min(fixed(0.))
        }
    };
    let by = point(
        along(bounds.left(), bounds.right(), view.left(), view.right()),
        along(bounds.top(), bounds.bottom(), view.top(), view.bottom()),
    );
    (bounds + by).intersect(&view)
}

/// The largest part of `bounds` that `cover` leaves in sight.
fn left_by(bounds: Bounds<Pixels>, cover: Bounds<Pixels>) -> Bounds<Pixels> {
    if !bounds.intersects(&cover) {
        return bounds;
    }
    let (from, to) = (bounds.origin, bounds.bottom_right());
    let area = |part: &Bounds<Pixels>| {
        let (width, height) = (f32::from(part.size.width), f32::from(part.size.height));
        width.max(0.) * height.max(0.)
    };
    [
        Bounds::from_corners(from, point(cover.left(), to.y)),
        Bounds::from_corners(point(cover.right(), from.y), to),
        Bounds::from_corners(from, point(to.x, cover.top())),
        Bounds::from_corners(point(from.x, cover.bottom()), to),
    ]
    .into_iter()
    .max_by(|a, b| area(a).total_cmp(&area(b)))
    .unwrap_or(bounds)
}

/// Whether `left` is enough of `stop` to work with.
fn of_use(left: Bounds<Pixels>, stop: &Stop) -> bool {
    let whole = stop.at;
    let enough = |left: Pixels, whole: Pixels, least: f32| {
        let whole = whole - fixed(RING_AT_MOST);
        let least = match stop.kind {
            Kind::Button => whole,
            Kind::Link | Kind::Other => whole.min(scaled_px(least)),
        };
        left >= least
    };
    enough(left.size.width, whole.size.width, OF_USE.0)
        && enough(left.size.height, whole.size.height, OF_USE.1)
}

impl Drawn {
    fn next(&mut self) -> usize {
        self.order += 1;
        self.order
    }

    fn stop(&self, focus: &FocusHandle) -> Option<&Stop> {
        // Laid out twice in a frame, it is where it was last.
        self.stops.iter().rev().find(|stop| stop.focus == *focus)
    }

    /// What covers the control that is `focus`, when too little of it shows
    /// for Tab to stop there.
    fn cover_of(&self, focus: &FocusHandle) -> Option<FocusHandle> {
        self.cover_leaving(focus, of_use)
    }

    /// What covers all of the control that is `focus`. What shows in part
    /// can still be clicked, and keeps the focus the click gives it.
    fn hides(&self, focus: &FocusHandle) -> Option<FocusHandle> {
        self.cover_leaving(focus, |left, _| {
            let ring = fixed(RING_AT_MOST);
            left.size.width > ring && left.size.height > ring
        })
    }

    /// What covers the control that is `focus`, unless what it leaves of it
    /// is `enough`.
    fn cover_leaving(
        &self,
        focus: &FocusHandle,
        enough: impl Fn(Bounds<Pixels>, &Stop) -> bool,
    ) -> Option<FocusHandle> {
        let stop = self.stop(focus)?;
        let mut left = stop.at;
        let mut cover = None;
        for over in self.overs.iter().filter(|over| over.order > stop.order) {
            if left.intersects(&over.at) {
                left = left_by(left, over.at);
                cover = Some(over);
            }
        }
        cover
            .filter(|_| !enough(left, stop))
            .and_then(|over| over.focus.upgrade())
    }

    /// The item nearest to `item` in its group that `may` take the focus.
    fn beside_in_group(
        &self,
        item: &FocusHandle,
        may: impl Fn(&FocusHandle) -> bool,
    ) -> Option<FocusHandle> {
        let (group, at) = self.groups.iter().find_map(|group| {
            let at = group.iter().position(|it| it == item)?;
            Some((group, at))
        })?;
        let shown = |it: &FocusHandle| self.stop(it).is_some() && self.cover_of(it).is_none();
        group
            .iter()
            .enumerate()
            .filter(|(_, it)| shown(it) && may(it))
            .min_by_key(|(ix, _)| ix.abs_diff(at))
            .map(|(_, it)| it.clone())
    }

    /// What is laid out before and after `from`, the nearest first.
    fn around(&self, from: &WeakFocusHandle) -> [Vec<FocusHandle>; 2] {
        let Some(at) = self.stops.iter().rposition(|stop| stop.focus == *from) else {
            return Default::default();
        };
        let there = |stop: &Stop| stop.focus.upgrade();
        [
            self.stops[..at].iter().rev().filter_map(there).collect(),
            self.stops[at + 1..].iter().filter_map(there).collect(),
        ]
    }

    /// The dialog that is open, the topmost of them.
    fn dialog(&self) -> Option<FocusHandle> {
        let over = self
            .overs
            .iter()
            .rev()
            .find(|over| over.holds != Holds::Nothing)?;
        over.focus.upgrade()
    }
}

/// Starts a frame of the window, whose root is `home`: what has the focus
/// is seen to once the frame is drawn. The root calls it as it renders.
pub(super) fn begin_frame(home: &FocusHandle, window: &Window, cx: &mut App) {
    let focused = window.focused(cx);
    STOPS.with_borrow_mut(|stops| {
        if let Some(focused) = &focused {
            let on_link = stops
                .drawn
                .stop(focused)
                .is_some_and(|stop| stop.kind == Kind::Link);
            if stops.held.as_ref().is_none_or(|held| held != focused) {
                stops.before = stops.held.replace(focused.downgrade());
                stops.before_link = stops.before.clone().filter(|_| on_link);
            }
        }
        if focused.as_ref().is_none_or(|it| it != home) {
            stops.left = None;
        }
        stops.drawn = Drawn::default();
        stops.home = Some(home.downgrade());
    });
    let home = home.clone();
    window.defer(cx, move |window, cx| settle(&home, window, cx));
}

/// Whether the focus went from `field` to a link, and is there still.
pub(super) fn reached_from(field: &FocusHandle, window: &Window) -> bool {
    STOPS.with_borrow(|stops| {
        let before = stops.before_link.as_ref();
        before
            .and_then(WeakFocusHandle::upgrade)
            .is_some_and(|before| field.contains(&before, window))
    })
}

pub(super) fn note(focus: &FocusHandle, bounds: Bounds<Pixels>, kind: Kind) {
    STOPS.with_borrow_mut(|stops| {
        let drawn = &mut stops.drawn;
        let at = drawn
            .views
            .iter()
            .rev()
            .fold(bounds, |bounds, view| scrolled_into(bounds, *view));
        let order = drawn.next();
        drawn.stops.push(Stop {
            focus: focus.downgrade(),
            at,
            order,
            kind,
        });
    });
}

pub(super) fn note_group(items: &[FocusHandle]) {
    STOPS.with_borrow_mut(|stops| stops.drawn.groups.push(items.to_vec()));
}

/// Whether too little of `focus` shows for the keyboard to stop there.
pub(super) fn covered(focus: &FocusHandle) -> bool {
    STOPS.with_borrow(|stops| stops.drawn.cover_of(focus).is_some())
}

/// Leaves the keyboard with the window's root.
pub(super) fn go_home(window: &mut Window, cx: &mut App) {
    let home = STOPS.with_borrow(|stops| stops.home.as_ref()?.upgrade());
    if let Some(home) = home {
        window.focus(&home, cx);
    }
}

pub(super) fn note_over(focus: &FocusHandle, at: Bounds<Pixels>, holds: Holds) {
    note_open(focus, at, holds, false);
}

/// A card that opens in the screen ([`asking`]).
pub(super) fn note_card(focus: &FocusHandle) {
    let nowhere = point(fixed(-1e6), fixed(-1e6));
    let nothing = Bounds::from_corners(nowhere, nowhere);
    note_open(focus, nothing, Holds::Nothing, true);
}

fn note_open(focus: &FocusHandle, at: Bounds<Pixels>, holds: Holds, card: bool) {
    STOPS.with_borrow_mut(|stops| {
        let order = stops.drawn.next();
        stops.drawn.overs.push(Over {
            focus: focus.downgrade(),
            at,
            order,
            holds,
            card,
        });
    });
}

/// `focus` is the *Save* of the form drawn.
pub(super) fn note_save(focus: &FocusHandle) {
    STOPS.with_borrow_mut(|stops| stops.drawn.save = Some(focus.downgrade()));
}

/// The pointer was pressed: Tab no longer goes on from where a control was
/// turned off.
pub(super) fn pressed() {
    STOPS.with_borrow_mut(|stops| stops.left = None);
}

/// Lays out, with `inside`, what a scroll that shows `view` holds.
pub(super) fn in_view<R>(view: Bounds<Pixels>, inside: impl FnOnce() -> R) -> R {
    STOPS.with_borrow_mut(|stops| stops.drawn.views.push(view));
    let laid_out = inside();
    STOPS.with_borrow_mut(|stops| stops.drawn.views.pop());
    laid_out
}

/// Sees, after a frame, to what has the focus: it goes into a dialog that
/// just opened, out from under a panel, back to where it was as either
/// closes, and to `home` when what had it is gone, where the shell's keys
/// still work.
fn settle(home: &FocusHandle, window: &mut Window, cx: &mut App) {
    // A key pressed over a window yet to be drawn draws it first, and what
    // the key opens has the focus by now without being in that frame: it is
    // gone only if the next one does not have it either.
    let given = window.focused(cx);
    let focused = given.clone().filter(|it| home.contains(it, window));
    // What the app just gave it to is not in that frame yet, where what it
    // was given from may still lie over it.
    if focused.as_ref().is_some_and(super::reach::leads_to) {
        return;
    }
    let awaits = STOPS.with_borrow_mut(|stops| {
        let missing = given.filter(|_| focused.is_none());
        let missing = missing.map(|it| it.downgrade());
        let awaits = missing.is_some() && missing != stops.awaited;
        stops.awaited = missing;
        awaits
    });
    if awaits {
        window.refresh();
        return;
    }
    let gone = window.focused(cx).map(|it| it.downgrade());
    let wanted = STOPS.with_borrow_mut(|stops| {
        let Stops {
            drawn,
            opened,
            before,
            left,
            ..
        } = stops;
        let open = |over: &WeakFocusHandle| drawn.overs.iter().any(|it| it.focus == *over);

        // What closed, the last opened first.
        let mut backs = Vec::new();
        opened.retain(|it| {
            let stays = open(&it.over);
            if !stays {
                // A card's *Save* asked it, wherever the save was asked for.
                let save = drawn.save.clone().filter(|_| it.card);
                backs.splice(0..0, [it.back.clone(), save]);
            }
            stays
        });
        let (mut entered, mut opens) = (None, false);
        for over in &drawn.overs {
            if opened.iter().any(|it| it.over == over.focus) {
                continue;
            }
            let Some(focus) = over.focus.upgrade() else {
                continue;
            };
            let outside = focused.as_ref().filter(|it| !focus.contains(it, window));
            opens = true;
            opened.push(Opened {
                over: over.focus.clone(),
                back: outside.map(FocusHandle::downgrade).or(before.clone()),
                card: over.card,
            });
            if outside.is_some() {
                entered = match over.holds {
                    Holds::Nothing => entered,
                    Holds::Itself => Some(Wanted::In(focus)),
                    Holds::First => Some(Wanted::FirstOf(focus)),
                    Holds::Last => Some(Wanted::LastOf(focus)),
                };
            }
        }
        let there = |it: &FocusHandle| home.contains(it, window) && drawn.cover_of(it).is_none();
        match &focused {
            Some(focused) => entered.or_else(|| {
                let cover = match opens {
                    true => drawn.cover_of(focused),
                    false => drawn.hides(focused),
                };
                cover.map(Wanted::FirstOf)
            }),
            None => {
                let off = |it: &WeakFocusHandle| {
                    let drawn = drawn.stops.iter().any(|stop| stop.focus == *it);
                    drawn && it.upgrade().is_some_and(|it| !home.contains(&it, window))
                };
                let backs: Vec<_> = backs.into_iter().flatten().collect();
                let from = gone.iter().chain(&backs).find(|it| off(it)).cloned();
                let mut back = backs.iter().filter_map(WeakFocusHandle::upgrade);
                let dialog = drawn.dialog();
                let inside = |it: &FocusHandle| {
                    dialog
                        .as_ref()
                        .is_none_or(|dialog| dialog.contains(it, window))
                };
                let back = back.find(|it| there(it) && inside(it));
                // A question starts on its answer also where it opens as
                // what had the focus goes, a menu that closed.
                let holds = (drawn.overs.iter())
                    .find(|over| dialog.as_ref().is_some_and(|it| over.focus == *it))
                    .map(|over| over.holds);
                Some(match (back, dialog) {
                    (Some(back), _) => Wanted::In(back),
                    (None, Some(dialog)) => match holds {
                        Some(Holds::First) => Wanted::FirstOf(dialog),
                        Some(Holds::Last) => Wanted::LastOf(dialog),
                        _ => Wanted::In(dialog),
                    },
                    (None, None) => {
                        *left = from;
                        Wanted::In(home.clone())
                    }
                })
            }
        }
    });
    match wanted {
        Some(Wanted::In(focus)) => window.focus(&focus, cx),
        Some(Wanted::FirstOf(panel)) => {
            window.focus(&panel, cx);
            tab(false, window, cx);
        }
        Some(Wanted::LastOf(panel)) => {
            window.focus(&panel, cx);
            tab(true, window, cx);
        }
        None => {}
    }
}

/// Where the focus goes once a frame is drawn.
enum Wanted {
    In(FocusHandle),
    /// The first control of a panel, or the last.
    FirstOf(FocusHandle),
    LastOf(FocusHandle),
}

/// Where the root has the keyboard for a control that was turned off, puts
/// it on the control beside that one, for [`tab`] to go on from.
fn go_on(back: bool, window: &mut Window, cx: &mut App) {
    let beside = STOPS.with_borrow_mut(|stops| {
        let from = stops.left.take()?;
        let home = stops.home.as_ref()?.upgrade()?;
        let [before, after] = stops.drawn.around(&from);
        let near = if back { after } else { before };
        (near.into_iter()).find(|it| home.contains(it, window) && it.tab_stop)
    });
    if let Some(beside) = beside {
        window.focus(&beside, cx);
    }
}

/// Moves the focus to the next control in sight, as Tab does, or to the
/// one before for `back`, without leaving an open dialog.
pub fn tab(back: bool, window: &mut Window, cx: &mut App) {
    super::reach::keyed();
    go_on(back, window, cx);
    let start = window.focused(cx);
    let dialog = STOPS
        .with_borrow(|stops| stops.drawn.dialog())
        .filter(|dialog| {
            // What was opened over the dialog (a menu, a card of the
            // guide) goes through its own.
            start
                .as_ref()
                .is_none_or(|start| dialog.contains(start, window))
        });
    let mut first = None;
    loop {
        match back {
            true => window.focus_prev(cx),
            false => window.focus_next(cx),
        }
        let now = window.focused(cx);
        if now.is_none() || now == start || now == first {
            // All the way round, with nowhere else to stop.
            if let Some(start) = start {
                window.focus(&start, cx);
            }
            return;
        }
        let inside = |it: &FocusHandle| {
            dialog
                .as_ref()
                .is_none_or(|dialog| dialog.contains(it, window))
        };
        let stays = now.as_ref().is_some_and(|now| {
            inside(now) && STOPS.with_borrow(|stops| stops.drawn.cover_of(now).is_none())
        });
        if stays {
            return;
        }
        // Of a group whose stop is covered, the nearest item in sight.
        let beside = now
            .as_ref()
            .and_then(|now| STOPS.with_borrow(|stops| stops.drawn.beside_in_group(now, inside)));
        if let Some(beside) = beside {
            window.focus(&beside, cx);
            return;
        }
        first = first.or(now);
    }
}

/// `layer`, a dialog over the screen: the focus, which is `focus` or in
/// it, stays there until it closes.
pub fn dialog(layer: Stateful<Div>, focus: &FocusHandle) -> AnyElement {
    holding(layer, focus, Holds::Itself)
}

/// A [`dialog`] that asks one thing: the keyboard starts on its first
/// answer, or on its `last`, where the first is not one to press unread.
pub fn question(layer: Stateful<Div>, focus: &FocusHandle, last: bool) -> AnyElement {
    let holds = if last { Holds::Last } else { Holds::First };
    // A press beside the answers leaves the keyboard on the one it is on.
    let layer = layer.on_any_mouse_down(|_, window, _| window.prevent_default());
    holding(layer, focus, holds)
}

fn holding(layer: Stateful<Div>, focus: &FocusHandle, holds: Holds) -> AnyElement {
    let layer = layer.track_focus(focus).into_any_element();
    Around::over(layer, focus.clone(), holds).into_any_element()
}

/// `panel`, over a side of the screen: what it covers takes no focus.
pub fn lies_over(id: impl Into<ElementId>, panel: Div) -> LiesOver {
    LiesOver {
        id: id.into(),
        panel,
    }
}

/// See [`lies_over`].
#[derive(IntoElement)]
pub struct LiesOver {
    id: ElementId,
    panel: Div,
}

impl RenderOnce for LiesOver {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state((self.id, "over"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let panel = self.panel.track_focus(&focus);
        Around::over(panel.into_any_element(), focus, Holds::Nothing)
    }
}

/// `card`, a question a form answers its *Save* with, in the form: it comes
/// into view as it opens ([`super::show_question`]), and as it closes the
/// keyboard goes back to what had it before. It covers nothing.
pub fn asking(id: impl Into<ElementId>, card: Div) -> Asking {
    Asking {
        id: id.into(),
        card,
    }
}

/// See [`asking`].
#[derive(IntoElement)]
pub struct Asking {
    id: ElementId,
    card: Div,
}

impl RenderOnce for Asking {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state((self.id, "asking"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let card = (self.card.relative())
            .child(super::answer_mark(0.))
            .track_focus(&focus);
        Around::beside(card.into_any_element(), focus)
    }
}

/// `layer`, which lies between the screen and a panel that `focus` holds
/// (a press on it puts the panel away): what is behind it takes no focus.
pub fn behind(layer: impl IntoElement, focus: Option<FocusHandle>) -> AnyElement {
    let layer = layer.into_any_element();
    match focus {
        Some(focus) => Around::over(layer, focus, Holds::Nothing).into_any_element(),
        None => layer,
    }
}
