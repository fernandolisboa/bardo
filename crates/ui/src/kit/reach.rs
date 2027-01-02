//! What the keyboard's focus moves to is in sight (issue #886): a press of
//! Tab scrolls whatever holds the focus's new place just enough to show it
//! whole, with its ring. A click never scrolls, and the user's own
//! scrolling is left alone until the focus moves again.
//!
//! It takes two sides, and the kit builds both, so a screen has it without
//! asking:
//!
//! - **What takes the focus says where it is** as it is laid out: a
//!   [`Reached`] control (every [`Button`], select and checkbox of the kit,
//!   and its fields), and whatever draws its ring with
//!   [`focus_ring_while`](super::focus_ring_while).
//! - **What scrolls answers** ([`Scrolls::scrolls_y`]): the innermost scroll
//!   around it moves first, and one around that moves for what is left. A
//!   long list that draws only its rows in sight answers through
//!   [`follows`].
//!
//! GPUI's own `overflow_y_scroll()` answers nothing: a test of the kit
//! fails on one anywhere else.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bardo_app::Side;
use gpui_kit::component::button::{
    Button as LibraryButton, ButtonRounded, ButtonVariant, ButtonVariants,
};
use gpui_kit::component::checkbox::Checkbox as LibraryCheckbox;
use gpui_kit::component::menu::DropdownMenu;
use gpui_kit::component::searchable_list::SearchableListDelegate;
use gpui_kit::component::select::Select;
use gpui_kit::component::{ActiveTheme as _, Disableable, Icon, Selectable, Sizable, Size};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Corners, Div, Element, ElementId, FocusHandle,
    GlobalElementId, Hsla, InspectorElementId, Interactivity, LayoutId, Length, List, ListState,
    Pixels, Point, ScrollHandle, SharedString, Stateful, StyleRefinement, Subscription,
    WeakFocusHandle, Window, div, point,
};

use super::press::Ways;
use super::stops::{Holds, Kind};
use super::{fixed, scaled_px, tokens};

/// How far the ring of a stock control goes past its edge, as the library
/// draws it: the kit does in its place (`Theme::focus_ring` is off).
const LIBRARY_RING: f32 = 3.;
/// How strong it is.
const LIBRARY_RING_ALPHA: f32 = 0.5;
/// How far a control may stand out of the fixed bar that holds it, in px
/// at 100%.
const OUT_OF_A_BAR: f32 = 6.;

/// Where the ring of `width` at `ringed` is drawn when what shows of the
/// screen, `mask`, would cut it: just inside the edge. A box flush with its
/// controls, or a bar no taller than they are, then shows it whole with
/// nothing moved to make room. `None` when nothing cuts it, or when it is
/// the control itself that is out of sight.
pub(super) fn ring_within(
    ringed: Bounds<Pixels>,
    width: f32,
    mask: Bounds<Pixels>,
) -> Option<Bounds<Pixels>> {
    let (least, most) = (fixed(0.5), fixed(width) + scaled_px(OUT_OF_A_BAR));
    let (from, to) = (ringed.origin, ringed.bottom_right());
    let cuts = [
        mask.left() - from.x,
        mask.top() - from.y,
        to.x - mask.right(),
        to.y - mask.bottom(),
    ];
    let cut = cuts.iter().any(|cut| *cut > least) && cuts.iter().all(|cut| *cut <= most);
    cut.then(|| ringed.intersect(&mask))
}

#[derive(Default)]
struct Following {
    /// What held the focus in the last frame.
    last: Option<WeakFocusHandle>,
    /// The keyboard moved the focus, and what holds it did not say where
    /// it is yet.
    moved: bool,
    /// Where it is, for the scrolls around it.
    asked: Option<Bounds<Pixels>>,
    /// The keyboard was used since the last press of the pointer.
    by_key: bool,
    /// The tooltip that opened since the keyboard last moved.
    tip: Option<gpui_kit::EntityId>,
    /// The frame drawn last has it.
    tip_drawn: bool,
    /// How many times something asked, so a scroll knows whether what it
    /// holds did.
    asks: usize,
    /// What answers a save is to come into view.
    answer: Answer,
    /// It did. The focus then goes back by itself to the field typed in, as
    /// the question closes: that does not scroll away from the answer, which
    /// comes into view again, moved by the hint the field shows.
    answered: bool,
    /// What closed by itself gives the focus back to its button, out of
    /// sight ([`focus_returns`]): nothing scrolls to that.
    returns: bool,
    /// The app gave the keyboard to this control ([`lead_to`]), which comes
    /// into view for this many frames more, whatever was pressed.
    led: Option<(WeakFocusHandle, u8)>,
    /// The button that [`lead_to`] waits for takes the keyboard as it draws.
    leads_button: bool,
}

/// Whether the frame drawn brings [`answer_mark`] into view: the one after
/// it was asked for, and no later one.
#[derive(Clone, Copy, Default, PartialEq)]
enum Answer {
    #[default]
    None,
    Asked,
    Drawn,
}

thread_local! {
    /// Bardo has one window, drawn on this thread.
    static FOLLOWING: RefCell<Following> = RefCell::default();
    /// The first answer of a card a save is answered with takes the
    /// keyboard ([`show_question`]).
    static QUESTION: Rc<Cell<bool>> = Rc::default();
}

/// How many frames [`lead_to`] keeps its control in sight: the first, and
/// one after whatever else scrolled in it.
const LED_FRAMES: u8 = 2;
/// The name over a field, which comes into view with it.
const LABEL_OVER_FIELD: f32 = 28.;
/// The heading over a button that stands for a field, likewise.
const HEADING_OVER_BUTTON: f32 = 52.;
/// The lines under a field that say what is wrong with it.
const ERROR_UNDER_FIELD: f32 = 64.;

/// A control the app gives the keyboard to.
#[derive(Clone)]
pub enum LeadTo {
    /// One whose state is at hand: a field, a select.
    Field(FocusHandle),
    /// One with [`Reached::taking_focus`] on this.
    Button(Rc<Cell<bool>>),
}

impl LeadTo {
    pub fn field(state: &impl gpui_kit::Focusable, cx: &App) -> Self {
        Self::Field(state.focus_handle(cx))
    }
}

/// Gives the keyboard to `to`, and brings it into view with its name: where
/// what is to be done next is not where the user pressed (#1012). A click
/// asked for it as well as a key, so both scroll.
pub fn lead_to(to: LeadTo, window: &mut Window, cx: &mut App) {
    match to {
        LeadTo::Field(focus) => {
            window.focus(&focus, cx);
            led(&focus);
        }
        LeadTo::Button(asked) => {
            asked.set(true);
            FOLLOWING.with_borrow_mut(|following| following.leads_button = true);
        }
    }
    window.refresh();
}

/// Whether `focus` was just given the keyboard, and is yet to be drawn with
/// it.
pub(super) fn leads_to(focus: &FocusHandle) -> bool {
    FOLLOWING.with_borrow(|following| {
        (following.led.as_ref()).is_some_and(|(led, frames)| led == focus && *frames == LED_FRAMES)
    })
}

fn led(focus: &FocusHandle) {
    FOLLOWING.with_borrow_mut(|following| {
        following.led = Some((focus.downgrade(), LED_FRAMES));
        following.leads_button = false;
    });
}

/// Starts a frame of the window. The window's root calls it as it renders,
/// before anything is laid out; `home` is its own focus.
pub fn begin_frame(home: &FocusHandle, window: &Window, cx: &mut App) {
    super::stops::begin_frame(home, window, cx);
    let focused = window.focused(cx).map(|focus| focus.downgrade());
    let by_key = window.last_input_was_keyboard();
    FOLLOWING.with_borrow_mut(|following| {
        following.asked = None;
        following.tip_drawn = false;
        if following.answer != Answer::Asked {
            QUESTION.with(|asked| asked.set(false));
        }
        following.answer = match following.answer {
            Answer::Asked => Answer::Drawn,
            Answer::None | Answer::Drawn => Answer::None,
        };
        following.by_key |= by_key;
        let returns = std::mem::take(&mut following.returns);
        if following.last == focused {
            following.moved &= by_key;
        } else {
            let by_itself = focused.is_some() && std::mem::take(&mut following.answered);
            following.moved = by_key && focused.is_some() && !by_itself && !returns;
            following.last = focused;
            if by_itself {
                following.answer = Answer::Drawn;
            }
        }
    });
    window.defer(cx, |window, _| settle_tip(window));
    #[cfg(test)]
    super::tests::forget_named();
}

/// The focus goes back by itself to what the user rolled away from: the
/// page stays where they left it.
pub(super) fn focus_returns() {
    FOLLOWING.with_borrow_mut(|following| following.returns = true);
}

/// A key moved the focus: what it reached says its name, and a tooltip open
/// where the pointer rests goes.
pub(super) fn keyed() {
    FOLLOWING.with_borrow_mut(|following| {
        following.by_key = true;
        following.tip = None;
        following.answered = false;
        following.led = None;
    });
}

/// A key moved the ring inside what has the focus (a list whose open record
/// is another now): the scrolls bring it into view as when the focus moves.
pub fn stepped() {
    keyed();
    FOLLOWING.with_borrow_mut(|following| following.moved = true);
}

/// The tooltip `tip` opened. One name shows at a time, the last asked for:
/// what has the keyboard says no name of its own while a tooltip shows.
pub(super) fn tip_opened(tip: gpui_kit::EntityId) {
    FOLLOWING.with_borrow_mut(|following| following.tip = Some(tip));
}

/// The tooltip `tip` is in the frame being drawn.
pub(super) fn tip_drawn(tip: gpui_kit::EntityId) {
    FOLLOWING.with_borrow_mut(|following| following.tip_drawn |= following.tip == Some(tip));
}

/// Once a frame is drawn: a tooltip it left out is closed, and the
/// keyboard's name comes back. GPUI asks for no frame after that one.
fn settle_tip(window: &mut Window) {
    let closed = FOLLOWING.with_borrow_mut(|following| {
        !following.tip_drawn && following.tip.take().is_some() && following.by_key
    });
    if closed {
        window.refresh();
    }
}

/// Whether a tooltip is on screen.
#[cfg(test)]
pub(crate) fn tip_open() -> bool {
    FOLLOWING.with_borrow(|following| following.tip.is_some())
}

/// Closes the tooltip open where the pointer rests: the window changed size
/// under it, and what it tells about may be elsewhere. GPUI looks for that
/// where it was until the pointer moves, but lets go of it at a turn of the
/// wheel, here one of nothing.
fn close_tip(window: &mut Window, cx: &mut App) {
    let wheel = gpui_kit::ScrollWheelEvent {
        position: window.mouse_position(),
        ..Default::default()
    };
    window.dispatch_event(gpui_kit::PlatformInput::ScrollWheel(wheel), cx);
}

/// Has the window of `T`, its root, close its tooltip as it changes size.
pub fn closes_tips<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    cx.observe_window_bounds(window, |_, window, cx| window.defer(cx, close_tip))
}

/// Whether the tooltip `tip` shows still.
pub(super) fn tip_shows(tip: gpui_kit::EntityId) -> bool {
    FOLLOWING.with_borrow(|following| following.tip == Some(tip))
}

/// Whether what has the focus says its name.
pub(super) fn name_shows() -> bool {
    FOLLOWING.with_borrow(|following| following.by_key && following.tip.is_none())
}

/// Whether what has the focus wears its ring: from a key until the pointer
/// is pressed. The pointer only moving takes no ring away (#937).
pub fn ring_shows() -> bool {
    FOLLOWING.with_borrow(|following| following.by_key)
}

/// Sees, for the window's root, to the pointer's presses: the ring of what
/// was clicked goes, and what shows with the focus of a field stays as it is
/// until the release ([`super::holds_focus`]). It draws nothing.
pub fn presses() -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| (),
        |_, (), window, _| {
            window.on_mouse_event(|press: &gpui_kit::MouseDownEvent, phase, window, cx| {
                if phase == gpui_kit::DispatchPhase::Capture
                    && FOLLOWING.with_borrow_mut(|it| {
                        it.answered = false;
                        it.led = None;
                        super::stops::pressed(press.button, window, cx);
                        std::mem::take(&mut it.by_key)
                    })
                {
                    window.refresh();
                }
            });
            // The click goes by what is drawn now: what follows from the
            // focus moves in the next frame.
            window.on_mouse_event(|release: &gpui_kit::MouseUpEvent, phase, window, _| {
                if phase == gpui_kit::DispatchPhase::Capture
                    && super::stops::released(release.button)
                {
                    window.refresh();
                }
            });
            // A release Bardo is not told of (Windows moves the window by
            // its title bar) is known by the next move.
            window.on_mouse_event(|at: &gpui_kit::MouseMoveEvent, phase, window, _| {
                if phase == gpui_kit::DispatchPhase::Capture
                    && super::stops::pointer_holds(at.pressed_button)
                {
                    window.refresh();
                }
            });
        },
    )
    .absolute()
}

/// Sees, for a screen whose keys work only while `focus` has the keyboard, to
/// the presses inside it: the button that had the ring does not take the next
/// key (#1016). It fills the screen and draws nothing.
pub fn presses_in(focus: &FocusHandle) -> impl IntoElement {
    let focus = focus.clone();
    gpui_kit::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            window.on_mouse_event(move |press: &gpui_kit::MouseDownEvent, phase, window, cx| {
                if phase == gpui_kit::DispatchPhase::Capture && bounds.contains(&press.position) {
                    super::stops::leave_for(&focus, press.position, window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Says that `focus` is at `bounds`, its ring included: when the keyboard
/// just moved there, the scrolls around it bring it into view.
/// That is `shows`: `bounds`, or more where something goes with it.
pub(super) fn ask(
    focus: &FocusHandle,
    bounds: Bounds<Pixels>,
    shows: Bounds<Pixels>,
    window: &Window,
) {
    ask_for(focus, bounds, shows, Kind::Other, window);
}

pub(super) fn ask_for(
    focus: &FocusHandle,
    bounds: Bounds<Pixels>,
    shows: Bounds<Pixels>,
    kind: Kind,
    window: &Window,
) {
    super::stops::note(focus, bounds, kind);
    if !focus.is_focused(window) {
        return;
    }
    #[cfg(test)]
    seen::note(focus, bounds, window);
    let again = FOLLOWING.with_borrow_mut(|following| {
        let led = match &mut following.led {
            Some((led, frames)) if *led == *focus => {
                *frames -= 1;
                Some(*frames > 0)
            }
            _ => None,
        };
        if led == Some(false) {
            following.led = None;
        }
        if std::mem::take(&mut following.moved) || led.is_some() {
            let mut shows = shows;
            if led.is_some() {
                let label = scaled_px(match kind {
                    Kind::Button => HEADING_OVER_BUTTON,
                    Kind::Link | Kind::Other => LABEL_OVER_FIELD,
                });
                shows.origin.y -= label;
                shows.size.height += label;
                // What is wrong with it is said under it.
                if kind != Kind::Button {
                    shows.size.height += scaled_px(ERROR_UNDER_FIELD);
                }
            }
            following.asked = Some(super::uncovered(shows));
            following.asks += 1;
        }
        led == Some(true)
    });
    if again {
        // A refresh asked for while a frame is drawn is dropped.
        window.on_next_frame(|window, _| window.refresh());
    }
}

/// Says that `shows` is to be in sight whatever has the focus: the scrolls
/// around it bring it into view.
pub(super) fn show(shows: Bounds<Pixels>) {
    FOLLOWING.with_borrow_mut(|following| {
        following.asked = Some(super::uncovered(shows));
        following.asks += 1;
    });
}

/// A save asked for from elsewhere did not go through: what the form answers
/// (the first [`answer_mark`]) comes into view in the next frame.
pub fn show_answer() {
    FOLLOWING.with_borrow_mut(|following| following.answer = Answer::Asked);
}

/// [`show_answer`] for a question of the form's own: its first answer
/// ([`Reached::answers`]) takes the keyboard too.
pub fn show_question() {
    show_answer();
    QUESTION.with(|asked| asked.set(true));
}

/// An invisible layer over what a form answers a save with, which has to be
/// `relative`: a question of its own, or what is wrong with a field, with
/// the field over it by `above` ([`show_answer`]).
pub fn answer_mark(above: f32) -> impl IntoElement {
    gpui_kit::canvas(
        move |mut bounds, _, _| {
            let wanted = FOLLOWING.with_borrow_mut(|following| {
                let wanted = following.answer == Answer::Drawn;
                following.answer = Answer::None;
                if wanted {
                    following.moved = false;
                    following.answered = true;
                }
                wanted
            });
            if wanted {
                let above = scaled_px(above);
                bounds.origin.y -= above;
                bounds.size.height += above;
                show(bounds);
            }
        },
        |_, (), _, _| (),
    )
    .absolute()
    .inset_0()
}

fn asks() -> usize {
    FOLLOWING.with_borrow(|following| following.asks)
}

/// Moves `scroll` for what asked inside it since `before`, and leaves where
/// that is now for the scroll around this one.
fn answer(scroll: &ScrollHandle, before: usize, window: &Window) {
    if asks() == before {
        return;
    }
    let Some(asked) = FOLLOWING.with_borrow_mut(|following| following.asked.take()) else {
        return;
    };
    let from = scroll.offset();
    if crate::tour::scroll_into_view(asked, scroll) {
        // A refresh asked for while a frame is drawn is dropped.
        window.on_next_frame(|window, _| window.refresh());
    }
    let moved = asked + (scroll.offset() - from);
    let shown = moved.intersect(&scroll.bounds());
    FOLLOWING.with_borrow_mut(|following| following.asked = Some(shown));
}

/// [`answer`] for a list of GPUI's own.
fn answer_in_list(list: &ListState, before: usize, window: &Window) {
    if asks() == before {
        return;
    }
    let Some(asked) = FOLLOWING.with_borrow_mut(|following| following.asked.take()) else {
        return;
    };
    let view = list.viewport_bounds();
    let down = crate::tour::down_into_view(asked, view);
    if down != fixed(0.) {
        list.scroll_by(-down);
        window.on_next_frame(|window, _| window.refresh());
    }
    let shown = (asked + point(fixed(0.), down)).intersect(&view);
    FOLLOWING.with_borrow_mut(|following| following.asked = Some(shown));
}

/// `list`, GPUI's list over `state`, keeping what the keyboard reaches in
/// sight. The keyboard reaches only what the list draws: rows with a part
/// in sight.
pub fn follows(list: List, state: &ListState) -> impl IntoElement {
    Around {
        child: list.into_any_element(),
        what: What::List(state.clone()),
    }
}

/// A box that scrolls. In place of GPUI's own `overflow_y_scroll()`.
pub trait Scrolls {
    /// Scrolls up and down, keeping what the keyboard reaches in sight.
    fn scrolls_y(self) -> Scroll;
    /// Scrolls sideways, keeping what the keyboard reaches in sight.
    fn scrolls_x(self) -> Scroll;
}

impl Scrolls for Stateful<Div> {
    fn scrolls_y(self) -> Scroll {
        Scroll {
            base: self.overflow_y_scroll(),
            handle: None,
        }
    }

    fn scrolls_x(self) -> Scroll {
        Scroll {
            base: self.overflow_x_scroll(),
            handle: None,
        }
    }
}

/// See [`Scrolls`].
#[derive(IntoElement)]
pub struct Scroll {
    base: Stateful<Div>,
    handle: Option<ScrollHandle>,
}

impl Scroll {
    /// Scrolled by `handle`, for a screen that moves it itself.
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    /// Does not scroll: what fills it does so by itself.
    pub fn still(mut self) -> Self {
        self.base.style().overflow.y = Some(gpui_kit::Overflow::Visible);
        self
    }
}

impl Styled for Scroll {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Scroll {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.base.extend(elements);
    }
}

impl InteractiveElement for Scroll {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for Scroll {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = self.handle.unwrap_or_else(|| {
            let id = self.base.interactivity().element_id.clone();
            window
                .use_keyed_state((id.expect("it has an id"), "scroll"), cx, |_, _| {
                    ScrollHandle::new()
                })
                .read(cx)
                .clone()
        });
        let scrolls = self.base.style().overflow.y == Some(gpui_kit::Overflow::Scroll);
        let was = Rc::new(Cell::new(fixed(0.)));
        let (wheel, before) = (handle.clone(), Rc::clone(&was));
        let base = self.base.when(scrolls, |base| {
            base.on_scroll_wheel(move |_, _, cx| {
                if moved(&wheel, &before) {
                    cx.stop_propagation();
                }
            })
        });
        Around {
            child: base.track_scroll(&handle).into_any_element(),
            what: What::Scroll(handle, was),
        }
    }
}

/// Whether what `handle` scrolls is elsewhere than it `was`, which is then
/// where it is. GPUI turns every scroll under the pointer at once: one that
/// moves keeps the wheel for itself, and at its end the one around it goes on.
fn moved(handle: &ScrollHandle, was: &Cell<Pixels>) -> bool {
    let most = handle.max_offset().y;
    let within = |at: Pixels| at.clamp(-most, fixed(0.));
    let now = within(handle.offset().y);
    within(was.replace(now)) != now
}

/// How a control's own focus is found.
enum Held {
    /// The library makes it as it draws the control, under the control's id.
    Drawn {
        component: &'static str,
        id: ElementId,
    },
    /// The state behind the control has it.
    State(Box<dyn FnOnce(&App) -> FocusHandle>),
}

/// A stock control that says where it is when the keyboard reaches it.
#[derive(IntoElement)]
pub struct Reached<T: IntoElement + 'static> {
    control: T,
    held: Held,
    kind: Kind,
    /// Its corners, where they are not a field's.
    corner: Option<Pixels>,
    /// Takes the keyboard's focus once it is drawn, while this is set.
    takes: Option<Rc<Cell<bool>>>,
    /// The form's *Save*.
    saves: bool,
    /// Drawn as the window's primary action.
    leads: bool,
    /// The name an icon alone says beside its ring.
    named: Option<(SharedString, Side)>,
    /// The ring's color, on a ground that is not the theme's.
    ring: Option<Hsla>,
    /// Takes the label over it ([`super::with_label`]) as its name.
    under: Option<Named<T>>,
    /// The label is all the name it has.
    #[cfg(test)]
    only_label: bool,
}

/// Gives a control the name it is told.
type Named<T> = Box<dyn FnOnce(Reached<T>, SharedString) -> Reached<T>>;

/// The kit's button: the library's, [`Reached`].
pub type Button = Reached<LibraryButton>;

/// The kit's checkbox: the library's, [`Reached`].
pub type Checkbox = Reached<LibraryCheckbox>;

/// `control`, whose focus is `state`'s, [`Reached`].
pub fn reached<T: IntoElement + 'static>(
    control: T,
    state: &(impl gpui_kit::Focusable + Clone),
) -> Reached<T> {
    let state = state.clone();
    Reached {
        control,
        held: Held::State(Box::new(move |cx| state.focus_handle(cx))),
        kind: Kind::Other,
        corner: None,
        takes: None,
        saves: false,
        leads: false,
        named: None,
        ring: None,
        under: None,
        #[cfg(test)]
        only_label: false,
    }
}

impl<T: IntoElement + 'static> Reached<T> {
    fn drawn(id: ElementId, control: T) -> Self {
        Self {
            control,
            held: Held::Drawn {
                component: std::any::type_name::<T>(),
                id,
            },
            kind: Kind::Other,
            corner: None,
            takes: None,
            saves: false,
            leads: false,
            named: None,
            ring: None,
            under: None,
            #[cfg(test)]
            only_label: false,
        }
    }

    /// Takes the focus the first time it is drawn after `asked` was set:
    /// the next of a row of decisions made by keyboard (#879).
    pub fn taking_focus(mut self, asked: &Rc<Cell<bool>>) -> Self {
        self.takes = Some(Rc::clone(asked));
        self
    }

    /// The first answer of a question a save is answered with: takes the
    /// keyboard as the question opens ([`show_question`]).
    pub fn answers(self) -> Self {
        let asked = QUESTION.with(Rc::clone);
        self.taking_focus(&asked)
    }

    /// Under a label, `name` gives it that label as its name.
    pub(super) fn under_label(
        mut self,
        name: impl FnOnce(Self, SharedString) -> Self + 'static,
    ) -> Self {
        self.under = Some(Box::new(name));
        self
    }

    /// The same for what has no other name: a test that draws it under no
    /// label fails.
    pub(super) fn named_by_label(
        mut self,
        name: impl FnOnce(Self, SharedString) -> Self + 'static,
    ) -> Self {
        #[cfg(test)]
        {
            self.only_label = true;
        }
        self.under = Some(Box::new(name));
        self
    }

    /// The *Save* of the form: a question it is answered with gives the
    /// keyboard back to it.
    pub fn saves(mut self) -> Self {
        self.saves = true;
        self
    }

    /// The window's primary action, which says where it is
    /// ([`super::lead::show_leader`]).
    pub(super) fn leading(mut self) -> Self {
        self.leads = true;
        self
    }

    /// Says `name`, which it does not show, while the ring is on it; the
    /// ring is in `ink`, that of what stands beside it.
    pub(super) fn named_by_key(mut self, name: SharedString, side: Side, ink: Hsla) -> Self {
        self.named = Some((name, side));
        self.ring = Some(ink);
        self
    }

    /// The library's control changed by `change`.
    pub fn with(mut self, change: impl FnOnce(T) -> T) -> Self {
        self.control = change(self.control);
        self
    }
}

impl<T: IntoElement + 'static> RenderOnce for Reached<T> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(under) = self.under.take() {
            let label = super::spoken::label();
            #[cfg(test)]
            super::spoken::must_be_called(!self.only_label || label.is_some());
            if let Some(label) = label {
                self = under(self, label);
            }
        }
        let focus = match self.held {
            // The one the library finds as it draws the control: a pin of
            // it that keeps the focus elsewhere fails the kit's test.
            Held::Drawn { component, id } => window
                .with_id(component, |window| {
                    window.use_keyed_state(id, cx, |_, cx| cx.focus_handle())
                })
                .read(cx)
                .clone(),
            Held::State(focus) => focus(cx),
        };
        if self.saves {
            super::stops::note_save(&focus);
        }
        if self.takes.is_some_and(|takes| takes.replace(false)) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| {
                window.focus(&focus, cx);
                if FOLLOWING.with_borrow(|following| following.leads_button) {
                    led(&focus);
                }
            });
        }
        let child = match self.named {
            Some((name, side)) => div()
                .relative()
                .flex_none()
                .child(self.control)
                .child(super::name_by_key(&focus, name, side))
                .into_any_element(),
            None => self.control.into_any_element(),
        };
        Around {
            child,
            what: What::Control {
                focus,
                ring: self.ring,
                kind: self.kind,
                corner: self.corner.unwrap_or_else(|| tokens().radius),
                leads: self.leads,
            },
        }
    }
}

impl<T: IntoElement + Styled + 'static> Styled for Reached<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.control.style()
    }
}

impl<T: IntoElement + ParentElement + 'static> ParentElement for Reached<T> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.control.extend(elements);
    }
}

impl<T: IntoElement + InteractiveElement + 'static> InteractiveElement for Reached<T> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.control.interactivity()
    }
}

impl<T: IntoElement + Disableable + 'static> Disableable for Reached<T> {
    fn disabled(self, disabled: bool) -> Self {
        self.with(|control| control.disabled(disabled))
    }
}

impl<T: IntoElement + Sizable + 'static> Sizable for Reached<T> {
    fn with_size(self, size: impl Into<Size>) -> Self {
        self.with(|control| control.with_size(size))
    }
}

impl<T: IntoElement + Selectable + 'static> Selectable for Reached<T> {
    fn selected(self, selected: bool) -> Self {
        self.with(|control| control.selected(selected))
    }

    fn is_selected(&self) -> bool {
        self.control.is_selected()
    }

    fn open(self, open: bool) -> Self {
        self.with(|control| control.open(open))
    }

    fn is_open(&self) -> bool {
        self.control.is_open()
    }
}

impl<T: IntoElement + ButtonVariants + 'static> ButtonVariants for Reached<T> {
    fn with_variant(self, variant: ButtonVariant) -> Self {
        self.with(|control| control.with_variant(variant))
    }
}

impl DropdownMenu for Button {}

/// What the library's button takes by methods of its own.
impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            kind: Kind::Button,
            ..Self::drawn(id.clone(), LibraryButton::new(id))
        }
    }

    pub fn on_click(self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.with(|button| button.on_click(handler))
    }

    /// A link in a line of text: a field it was reached from keeps its hint
    /// ([`super::holds_focus`]).
    pub(super) fn linked(mut self) -> Self {
        self.kind = Kind::Link;
        self
    }

    pub fn loading(self, loading: bool) -> Self {
        self.with(|button| button.loading(loading))
    }

    pub fn icon(self, icon: impl Into<Icon>) -> Self {
        self.with(|button| button.icon(icon.into()))
    }

    pub fn accessibility_label(self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        #[cfg(feature = "qa-plant")]
        let this = super::plant::button(self, &label);
        #[cfg(not(feature = "qa-plant"))]
        let this = self;
        this.with(|button| button.accessibility_label(label))
    }

    pub fn rounded(mut self, rounded: impl Into<ButtonRounded>) -> Self {
        let rounded = rounded.into();
        if let ButtonRounded::Size(corner) = rounded {
            self.corner = Some(corner);
        }
        self.with(|button| button.rounded(rounded))
    }

    pub fn outline(self) -> Self {
        self.with(LibraryButton::outline)
    }

    pub fn toggled(self, toggled: bool) -> Self {
        self.with(|button| button.toggled(toggled))
    }

    pub fn tooltip(self, tooltip: impl Into<SharedString>) -> Self {
        self.with(|button| button.tooltip(tooltip))
    }

    pub fn dropdown_caret(self, caret: bool) -> Self {
        self.with(|button| button.dropdown_caret(caret))
    }
}

/// What the library's checkbox takes by methods of its own.
impl Checkbox {
    pub(super) fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            // The library's own.
            corner: Some(tokens().radius / 2.),
            ..Self::drawn(id.clone(), LibraryCheckbox::new(id))
        }
    }

    pub fn on_click(self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.with(|checkbox| checkbox.on_click(handler))
    }

    pub fn accessibility_label(self, label: impl Into<SharedString>) -> Self {
        self.with(|checkbox| checkbox.accessibility_label(label))
    }
}

/// What the library's select takes by methods of its own.
impl<D: SearchableListDelegate + 'static> Reached<Select<D>> {
    pub fn accessibility_label(self, label: impl Into<SharedString>) -> Self {
        self.with(|select| select.accessibility_label(label))
    }

    pub fn placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.with(|select| select.placeholder(placeholder))
    }

    pub fn search_placeholder(self, placeholder: impl Into<SharedString>) -> Self {
        self.with(|select| select.search_placeholder(placeholder))
    }

    pub fn menu_width(self, width: impl Into<Length>) -> Self {
        self.with(|select| select.menu_width(width))
    }

    pub fn disabled(self, disabled: bool) -> Self {
        self.with(|select| select.disabled(disabled))
    }
}

enum What {
    /// With where it was as last drawn, or as last turned.
    Scroll(ScrollHandle, Rc<Cell<Pixels>>),
    List(ListState),
    Control {
        focus: FocusHandle,
        kind: Kind,
        corner: Pixels,
        leads: bool,
        ring: Option<Hsla>,
    },
    /// Something over the screen, which holds what is focused in it, and
    /// whether it keeps the focus ([`super::stops`]).
    Over(FocusHandle, Holds),
    /// Items the keyboard goes through as one ([`super::press`]).
    Group(Ways),
    /// Something that opens in the screen and covers nothing of it.
    Beside(FocusHandle),
}

/// The corner of the ring round a control whose own is `corner`, where an
/// edge holds the ring in by `held_in`: the library's where it stands
/// clear, the control's own once it is no longer outside it.
pub(super) fn ring_corner(corner: Pixels, held_in: Pixels) -> Pixels {
    corner + (fixed(LIBRARY_RING) - held_in).max(fixed(0.))
}

/// A stock control at `bounds` with the library's ring round it.
fn ringed(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let ring = point(fixed(LIBRARY_RING), fixed(LIBRARY_RING));
    Bounds::from_corners(bounds.origin - ring, bounds.bottom_right() + ring)
}

/// `child` as it is, with no box of its own.
pub(super) struct Around {
    child: AnyElement,
    what: What,
}

impl Around {
    pub(super) fn over(child: AnyElement, focus: FocusHandle, holds: Holds) -> Self {
        Self {
            child,
            what: What::Over(focus, holds),
        }
    }

    pub(super) fn group(child: AnyElement, ways: Ways) -> Self {
        Self {
            child,
            what: What::Group(ways),
        }
    }

    pub(super) fn beside(child: AnyElement, focus: FocusHandle) -> Self {
        Self {
            child,
            what: What::Beside(focus),
        }
    }
}

impl IntoElement for Around {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Around {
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
        (self.child.request_layout(window, cx), ())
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
        let before = asks();
        #[cfg(test)]
        let _inside = (matches!(self.what, What::Scroll(..) | What::List(_))).then(seen::enter);
        if let What::Over(focus, holds) = &self.what {
            super::stops::note_over(focus, bounds, *holds);
        }
        if let What::Beside(focus) = &self.what {
            super::stops::note_card(focus);
        }
        match &self.what {
            What::Scroll(..) | What::List(_) => {
                super::stops::in_view(bounds, || {
                    self.child.prepaint(window, cx);
                });
            }
            What::Group(ways) => {
                super::stops::in_group(*ways, || self.child.prepaint(window, cx));
            }
            What::Control { .. } | What::Over(..) | What::Beside(_) => {
                self.child.prepaint(window, cx);
            }
        }
        match &self.what {
            What::Over(..) | What::Beside(_) | What::Group(_) => {}
            What::Scroll(scroll, was) => {
                was.set(scroll.offset().y);
                answer(scroll, before, window);
            }
            What::List(list) => answer_in_list(list, before, window),
            What::Control {
                focus, kind, leads, ..
            } => {
                if *leads {
                    super::lead::leader_at(bounds);
                }
                ask_for(focus, ringed(bounds), ringed(bounds), *kind, window);
            }
        }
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
        self.child.paint(window, cx);
        let What::Control {
            focus,
            kind,
            corner,
            ring: ink,
            ..
        } = &self.what
        else {
            return;
        };
        let ringed_now = match kind {
            Kind::Button | Kind::Link => focus.is_focused(window),
            // An open select keeps it: its menu has the focus.
            Kind::Other => focus.contains_focused(window, cx),
        };
        if !ringed_now {
            return;
        }
        let corner = *corner;
        let outside = ringed(bounds);
        let mask = window.content_mask().bounds;
        let ring = ring_within(outside, LIBRARY_RING, mask).unwrap_or(outside);
        let round = |at: Point<Pixels>, whole: Point<Pixels>| {
            let held_in = (at.x - whole.x).abs().max((at.y - whole.y).abs());
            ring_corner(corner, held_in)
                .min(ring.size.height / 2.)
                .min(ring.size.width / 2.)
        };
        let corners = Corners {
            top_left: round(ring.origin, outside.origin),
            top_right: round(ring.top_right(), outside.top_right()),
            bottom_right: round(ring.bottom_right(), outside.bottom_right()),
            bottom_left: round(ring.bottom_left(), outside.bottom_left()),
        };
        window.paint_quad(gpui_kit::quad(
            ring,
            corners,
            gpui_kit::transparent_black(),
            fixed(LIBRARY_RING),
            ink.unwrap_or_else(|| cx.theme().ring.alpha(LIBRARY_RING_ALPHA)),
            gpui_kit::BorderStyle::default(),
        ));
    }
}

/// Where the focus was last drawn, for the tests that walk a screen.
#[cfg(test)]
pub(crate) mod seen {
    use std::cell::Cell;

    use super::*;

    #[derive(Clone, Debug)]
    pub(crate) struct Seen {
        focus: WeakFocusHandle,
        /// With its ring.
        pub(crate) bounds: Bounds<Pixels>,
        /// What the boxes around it leave in sight.
        pub(crate) mask: Bounds<Pixels>,
        /// Where its ring is drawn.
        ring: Bounds<Pixels>,
        /// Whether something around it scrolls.
        pub(crate) scrolls: bool,
    }

    thread_local! {
        static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
        /// The scrolls being laid out, one inside another.
        static INSIDE: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) struct Inside;

    pub(super) fn enter() -> Inside {
        INSIDE.set(INSIDE.get() + 1);
        Inside
    }

    impl Drop for Inside {
        fn drop(&mut self) {
            INSIDE.set(INSIDE.get() - 1);
        }
    }

    pub(super) fn note(focus: &FocusHandle, bounds: Bounds<Pixels>, window: &Window) {
        let mask = window.content_mask().bounds;
        SEEN.set(Some(Seen {
            focus: focus.downgrade(),
            bounds,
            mask,
            ring: ring_within(bounds, LIBRARY_RING, mask).unwrap_or(bounds),
            scrolls: INSIDE.get() > 0,
        }));
    }

    impl Seen {
        /// What shows it, as far as it shows.
        pub fn mask(&self) -> Bounds<Pixels> {
            self.mask
        }

        /// Whether all of it is in sight or, taller than what shows it, its
        /// start.
        pub(crate) fn in_sight(&self) -> bool {
            let (it, view) = (self.bounds, self.mask);
            let slack = fixed(1.);
            it.top() >= view.top() - slack
                && (it.bottom() <= view.bottom() + slack
                    || (it.size.height > view.size.height && it.top() < view.bottom()))
        }
    }

    impl Seen {
        /// Whether nothing cuts its ring.
        pub(crate) fn whole(&self) -> bool {
            let slack = point(fixed(0.5), fixed(0.5));
            let view =
                Bounds::from_corners(self.mask.origin - slack, self.mask.bottom_right() + slack);
            self.ring.is_contained_within(&view)
        }
    }

    /// Where what holds the focus now was drawn, if it said.
    pub(crate) fn focused(window: &Window, cx: &App) -> Option<Seen> {
        let focus = window.focused(cx)?;
        SEEN.with_borrow(|seen| seen.clone())
            .filter(|seen| seen.focus == focus)
    }

    /// Whether what has the focus wears its ring.
    pub(crate) fn ring_shows() -> bool {
        super::ring_shows()
    }

    /// Moves the focus as Tab does, or Shift+Tab for `back`, and says where
    /// it is once the window settled.
    pub(crate) fn tab(back: bool, cx: &mut gpui_kit::VisualTestContext) -> Option<Seen> {
        cx.update(|window, cx| {
            // The key itself: a ring, and a scroll, are for the keyboard.
            window.dispatch_event(
                gpui_kit::PlatformInput::KeyDown(gpui_kit::KeyDownEvent {
                    keystroke: gpui_kit::Keystroke::parse("tab").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                }),
                cx,
            );
            super::super::stops::tab(back, window, cx);
        });
        let seen = cx.update(|window, cx| focused(window, cx));
        if seen.as_ref().is_none_or(Seen::in_sight) {
            return seen;
        }
        // A scroll moves for the frame after.
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            focused(window, cx)
        })
    }
}
