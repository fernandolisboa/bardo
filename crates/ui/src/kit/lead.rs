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

use bardo_app::{Lead, Leads, Rank};
use gpui_kit::{App, ElementId, Window};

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
