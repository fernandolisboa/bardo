//! One primary action per screen (issue #397): the window's
//! [`Leads`](bardo_app::Leads), asked by every button that may lead.
//!
//! A screen never names the primary rank. It says where a button's claim
//! to it comes from ([`Lead`]: a dialog, the picked item's pending
//! decision, the stage's next step, the create action), and the kit's
//! [`button`](super::button) asks here: the first button of the strongest
//! lead on screen is drawn primary and every other secondary. The shell
//! starts a frame with [`begin_frame`] each time it draws.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bardo_app::{Lead, Leads, Rank};
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, ElementId, Pixels, ScrollHandle, Window, canvas, point};

thread_local! {
    /// Who leads the window. Bardo has one window, drawn on this thread.
    static LEADS: RefCell<Leads<ElementId>> = RefCell::new(Leads::new());
}

/// What a button asks to be: a rank it names, or the primary rank when its
/// lead is the screen's strongest.
///
/// A button asks as it is built, so a screen builds a button that may
/// lead only where it shows it: one built and then left out would hold
/// the lead unseen, and the screen would show no primary action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Rank(Rank),
    Lead(Lead),
}

impl From<Rank> for Asked {
    fn from(rank: Rank) -> Self {
        Asked::Rank(rank)
    }
}

impl From<Lead> for Asked {
    fn from(lead: Lead) -> Self {
        Asked::Lead(lead)
    }
}

/// `lead` while `leads` holds (a form's *Save* while the form has
/// changes, a step while it can run), and an ordinary action otherwise.
pub fn lead_if(leads: bool, lead: Lead) -> Asked {
    if leads {
        Asked::Lead(lead)
    } else {
        Asked::Rank(Rank::Secondary)
    }
}

thread_local! {
    /// Where the button that leads is in the frame being drawn.
    static LEADER_AT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// The button that leads the window is at `bounds`.
pub(super) fn leader_at(bounds: Bounds<Pixels>) {
    LEADER_AT.set(Some(bounds));
}

/// What is kept clear around the button that comes into view, in px at 100%.
const AROUND_LEADER: f32 = 12.;

/// What is to come into view once: asked for until it stands still, as what
/// is over it gets its height in the frames after the first (a text area
/// grows to what it holds).
#[derive(Default)]
pub struct Reveal {
    asked: Cell<bool>,
    /// Where it was in the content, and how far that scrolled.
    last: Cell<Option<(Pixels, Pixels)>>,
    /// The top of what it decides on, over it ([`reveal_from`]).
    from: Cell<Option<Pixels>>,
}

impl Reveal {
    pub fn ask(&self) {
        self.asked.set(true);
        self.last.set(None);
    }

    pub fn forget(&self) {
        self.asked.set(false);
    }

    /// Scrolls `scroll` for `bounds` to show, and again in the next frame
    /// until it is where it was in the one before.
    fn show(&self, bounds: Bounds<Pixels>, scroll: &ScrollHandle, window: &Window) {
        let bounds = self.with_what_is_over(super::uncovered(bounds), scroll.bounds());
        let stands = bounds.top() - scroll.bounds().top() - scroll.offset().y;
        let now = (stands, scroll.max_offset().y);
        let moved = crate::tour::scroll_into_view(bounds, scroll);
        if self.last.replace(Some(now)) == Some(now) {
            self.asked.set(false);
            if !moved {
                return;
            }
        }
        // A refresh asked for while a frame is drawn is dropped.
        window.on_next_frame(|window, _| window.refresh());
    }

    /// `bounds` from the top of what it decides on, or from as far up as
    /// `view` holds: an answer never comes into view without its question.
    fn with_what_is_over(&self, bounds: Bounds<Pixels>, view: Bounds<Pixels>) -> Bounds<Pixels> {
        let Some(from) = self.from.take() else {
            return bounds;
        };
        let room = view.size.height - super::scaled_px(crate::tour::PADDING) * 2.;
        // What covers the top of the view covers it over the question too.
        let cover = super::uncovered(bounds).top() - bounds.top();
        let top = (from + cover).max(bounds.bottom() - room).min(bounds.top());
        Bounds::from_corners(point(bounds.left(), top), bounds.bottom_right())
    }
}

/// An invisible layer over what the button brought into view by
/// [`reveal_settled`] decides on, which has to be `relative` and drawn
/// before the button: its first child. They come into view together, as
/// much of it as fits.
pub fn reveal_from(reveal: &Rc<Reveal>) -> impl IntoElement {
    let reveal = Rc::clone(reveal);
    canvas(
        move |bounds, _, _| reveal.from.set(Some(bounds.top())),
        |_, (), _, _| (),
    )
    .absolute()
    .inset_0()
}

/// An invisible layer over its parent, which has to be `relative`, that
/// brings it into `scroll`'s view once `reveal` asked for it: for what is
/// drawn for the first time with the page over it. What opens on a click in
/// a page already there has [`super::reveal_once`].
pub fn reveal_settled(reveal: &Rc<Reveal>, scroll: &ScrollHandle) -> impl IntoElement {
    let (reveal, scroll) = (Rc::clone(reveal), scroll.clone());
    canvas(
        move |bounds, window, _| {
            if reveal.asked.get() {
                reveal.show(bounds, &scroll, window);
            }
        },
        |_, (), _, _| (),
    )
    .absolute()
    .inset_0()
}

/// An invisible last child of what `scroll` scrolls: a page that opened,
/// which asked `opened`, scrolls just enough to have the button that leads it
/// in view (#1020). Once: from then on the scroll is the user's, also when
/// nothing led the page as it opened. A button of the page's foot, drawn
/// after it, is in view already.
pub fn show_leader(opened: &Rc<Reveal>, scroll: &ScrollHandle) -> impl IntoElement {
    let (opened, scroll) = (Rc::clone(opened), scroll.clone());
    canvas(
        move |_, window, _| {
            // The page is drawn once more when its lead is another than the
            // one before it: the button to show is that frame's.
            if !opened.asked.get() || LEADS.with_borrow(Leads::unsettled) {
                return;
            }
            let around = super::scaled_px(AROUND_LEADER);
            match LEADER_AT.get() {
                Some(at) => opened.show(at.dilate(around), &scroll, window),
                None => opened.forget(),
            }
        },
        |_, (), _, _| (),
    )
    .absolute()
}

thread_local! {
    /// What is being built is not shown.
    static UNSHOWN: Cell<bool> = const { Cell::new(false) };
}

/// What `build` makes, for a place that is `shown` or not: a panel put
/// away is built, for what it says of itself, and leads nothing.
pub fn built<T>(shown: bool, build: impl FnOnce() -> T) -> T {
    let before = UNSHOWN.replace(!shown || UNSHOWN.get());
    let made = build();
    UNSHOWN.set(before);
    made
}

/// The rank `id` is drawn with.
pub(super) fn rank(asked: Asked, id: &ElementId) -> Rank {
    match asked {
        Asked::Rank(rank) => rank,
        Asked::Lead(_) if UNSHOWN.get() => Rank::Secondary,
        Asked::Lead(lead) => LEADS.with_borrow_mut(|leads| leads.claim(lead, id.clone())),
    }
}

/// Starts a frame of the window: the strongest lead of the frame before
/// is the one this frame grants. When this frame's strongest turns out to
/// be another (a dialog opened or closed, the picked item changed), the
/// window is drawn once more.
pub fn begin_frame(window: &mut Window, _: &mut App) {
    LEADS.with_borrow_mut(Leads::begin_frame);
    LEADER_AT.set(None);
    window.on_next_frame(|window, _| {
        if LEADS.with_borrow(Leads::unsettled) {
            window.refresh();
        }
    });
}

/// Gives a stock button a screen still builds itself the rank it asks
/// for, until its slice moves it onto [`button`](super::button). The
/// button has no variant yet; `id` is the button's own.
pub trait Leading {
    fn leading(self, id: impl Into<ElementId>, asked: impl Into<Asked>) -> Self;
}

impl Leading for super::Button {
    fn leading(self, id: impl Into<ElementId>, asked: impl Into<Asked>) -> Self {
        use gpui_kit::component::button::ButtonVariants as _;
        match rank(asked.into(), &id.into()) {
            Rank::Primary => self.primary(),
            Rank::Secondary => self,
            Rank::Quiet => self.ghost(),
            Rank::Danger => self.danger(),
        }
    }
}

/// What the frame last drawn shows: the lead that holds the primary
/// action, if any, and how many buttons asked for it after it was taken.
/// The showcase walk writes both beside each shot.
#[cfg_attr(not(any(test, feature = "showcase")), expect(dead_code))]
pub fn on_screen() -> (Option<Lead>, usize) {
    LEADS.with_borrow(|leads| (leads.leading(), leads.contested()))
}

/// The button the frame last drawn shows as primary.
#[cfg(test)]
pub fn holder() -> Option<ElementId> {
    LEADS.with_borrow(|leads| leads.holder().cloned())
}

/// Forgets every claim: a test starts from a window nobody leads.
#[cfg(test)]
pub(super) fn reset() {
    LEADS.with_borrow_mut(|leads| *leads = Leads::new());
}

/// Starts a frame without a window to draw again.
#[cfg(test)]
pub(super) fn begin_test_frame() {
    LEADS.with_borrow_mut(Leads::begin_frame);
}
