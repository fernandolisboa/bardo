//! Arrangements: where an interface style places the parts of
//! [`crate::parts`]. They place and frame, and decide nothing: every
//! click, state and text comes in with the parts. The profile's
//! [`UiStyle`] picks one; a new style is a variant there, a module here
//! and an arm in each switch, and no screen changes.
//!
//! A video's scenes (a [`CollectionKind::Grid`]) have ready forms every
//! style draws from: the table and the gallery ([`ScenesForm`]). Which one
//! shows is the profile's scenes view, or the style's own.

mod bancada;

use bardo_app::bardo_domain::{ScenesForm, UiStyle};
use bardo_app::{Destination, WindowClass};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, Global, SharedString, Window, div};

use crate::parts::{Navigation, PlaceTabs, ScreenParts, ShownPlace};

/// The interface style on screen, and the form a video's scenes take.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Current {
    style: UiStyle,
    scenes: ScenesForm,
}

impl Global for Current {}

fn shown(cx: &App) -> Current {
    cx.try_global::<Current>().copied().unwrap_or_else(|| {
        let style = UiStyle::default();
        Current {
            style,
            scenes: style.scenes(),
        }
    })
}

/// The interface style every screen is arranged in.
pub fn current(cx: &App) -> UiStyle {
    shown(cx).style
}

/// The form a video's scenes are drawn in.
pub(crate) fn scenes_form(cx: &App) -> ScenesForm {
    shown(cx).scenes
}

/// Arranges every window in `style`, with a video's scenes as `scenes`,
/// from the next frame on. Screens keep their state (the place, the
/// selection), so only where things go changes.
pub fn show(style: UiStyle, scenes: ScenesForm, cx: &mut App) {
    // The style's shapes and sizes come with its arrangement.
    crate::appearance::restyle(style, cx);
    let wanted = Current { style, scenes };
    if cx.try_global::<Current>() == Some(&wanted) {
        return;
    }
    cx.set_global(wanted);
    cx.refresh_windows();
}

/// Arranges every window as `bardo`'s profile asks: its interface style
/// and its scenes view.
pub fn follow(bardo: &bardo_app::Bardo, cx: &mut App) {
    show(bardo.ui_style(), bardo.scenes_form(), cx);
}

/// The jobs panel's width.
pub const JOBS_WIDTH: f32 = 360.;
/// The narrowest a screen gets with the jobs panel beside it: in a
/// narrower window the panel lies over the screen's right side instead of
/// squeezing it (issue #153).
const SCREEN_MIN_BESIDE_JOBS: f32 = 640.;

/// What an arrangement fits its columns to: the window's width, in logical
/// pixels, whether the jobs panel is open, and the width the whole
/// navigation takes. The shell sets it as it draws, before the screens
/// draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub window: f32,
    /// The window's height, in logical pixels.
    pub height: f32,
    pub jobs_open: bool,
    /// The whole navigation's width ([`navigation_width`]): the style's
    /// own, or what its longest entry needs when that is more.
    pub nav: f32,
}

impl Global for Room {}

impl Default for Room {
    /// The window Bardo opens in.
    fn default() -> Self {
        Self {
            window: 1260.,
            height: 780.,
            jobs_open: false,
            nav: 204.,
        }
    }
}

impl Room {
    /// The window's class (docs/spec/interface-styles.md, "Narrower
    /// windows"): whether the navigation shows whole and the title bar
    /// carries the jobs line.
    pub fn class(self) -> WindowClass {
        WindowClass::of(self.window)
    }

    /// The class the columns beside a screen (the inspector, the aside)
    /// are fitted to: the window's, less what the jobs panel takes while
    /// it stands beside the screen, with `nav` taken by the navigation.
    pub fn columns_class(self, nav: f32) -> WindowClass {
        let jobs = if self.jobs_open && !self.jobs_over(nav) {
            JOBS_WIDTH
        } else {
            0.
        };
        WindowClass::of(self.window - jobs)
    }

    /// Whether the jobs panel lies over the screen rather than beside it,
    /// with `nav` taken by the navigation beside the screen.
    pub fn jobs_over(self, nav: f32) -> bool {
        self.jobs_open && self.window - nav - JOBS_WIDTH < SCREEN_MIN_BESIDE_JOBS
    }

    /// The screen's width, with `nav` taken by the navigation beside it.
    pub fn screen(self, nav: f32) -> f32 {
        let jobs = if self.jobs_open && !self.jobs_over(nav) {
            JOBS_WIDTH
        } else {
            0.
        };
        self.window - nav - jobs
    }
}

/// Fits the screens to `room` from this frame on.
pub fn set_room(room: Room, cx: &mut App) {
    if cx.try_global::<Room>() != Some(&room) {
        cx.set_global(room);
    }
}

pub(crate) fn room(cx: &App) -> Room {
    cx.try_global::<Room>().copied().unwrap_or_default()
}

/// The width the whole navigation takes in the style on screen: the
/// style's own, or what its longest entry needs when that is more (a
/// terminal theme's monospace family runs wide), so no entry wraps or
/// is cut in any language. In px at 100% interface size.
pub fn navigation_width(navigation: &Navigation, window: &Window, cx: &App) -> f32 {
    match current(cx) {
        UiStyle::Bancada => bancada::navigation_width(navigation, window, cx),
    }
}

/// The width the navigation takes on screen, whole or collapsed, in px at
/// 100% interface size: what the look job's walk records with each shot.
#[cfg(feature = "showcase")]
pub(crate) fn navigation_on_screen(cx: &App) -> f32 {
    match current(cx) {
        UiStyle::Bancada => bancada::navigation_on_screen(cx),
    }
}

/// The inspector that lies over the collection in a narrow window
/// (docs/spec/interface-styles.md, "Narrower windows"): it shows while an
/// item is picked, and its own button or Esc puts it away until the next
/// pick.
#[derive(Clone, Debug, Default, PartialEq)]
struct InspectorOver {
    /// The place whose inspector the user closed; another place starts
    /// with its inspector open.
    closed_on: Option<Destination>,
    /// A tour or a pointer is on screen: what it lights may be in the
    /// inspector, which stays open whatever the user closed.
    held_open: bool,
    /// The names of the button that puts it away and of the one that
    /// shows it again.
    close: SharedString,
    open: SharedString,
}

impl Global for InspectorOver {}

impl InspectorOver {
    fn closed(&self, place: Option<Destination>) -> bool {
        !self.held_open && place.is_some() && self.closed_on == place
    }
}

fn shown_place(cx: &App) -> Option<Destination> {
    cx.try_global::<ShownPlace>().map(|place| place.0)
}

fn inspector_over(cx: &App) -> InspectorOver {
    cx.try_global::<InspectorOver>()
        .cloned()
        .unwrap_or_default()
}

/// Whether the user put away the inspector that lies over the collection
/// on the place on screen.
pub(crate) fn inspector_closed(cx: &App) -> bool {
    inspector_over(cx).closed(shown_place(cx))
}

/// The names of the button that closes the inspector over the collection
/// and of the one that shows it again.
pub(crate) fn inspector_labels(cx: &App) -> (SharedString, SharedString) {
    let state = inspector_over(cx);
    (state.close, state.open)
}

/// What the shell tells the inspector over the collection as it draws:
/// the names of its two buttons (close, show again), and whether a tour
/// or a pointer holds it open.
pub fn set_inspector_over(close: SharedString, open: SharedString, held_open: bool, cx: &mut App) {
    let mut wanted = inspector_over(cx);
    wanted.close = close;
    wanted.open = open;
    wanted.held_open = held_open;
    if cx.try_global::<InspectorOver>() != Some(&wanted) {
        cx.set_global(wanted);
    }
}

/// Puts away the inspector over the collection on the place on screen,
/// until an item is picked there. Says whether anything changed.
pub fn close_inspector(cx: &mut App) -> bool {
    let place = shown_place(cx);
    let mut state = inspector_over(cx);
    if place.is_none() || state.closed(place) || state.held_open {
        return false;
    }
    state.closed_on = place;
    cx.set_global(state);
    cx.refresh_windows();
    true
}

/// Shows the inspector over the collection again: an item was picked, or
/// its button pressed.
pub(crate) fn open_inspector(cx: &mut App) {
    let mut state = inspector_over(cx);
    if state.closed_on.take().is_some() {
        cx.set_global(state);
        cx.refresh_windows();
    }
}

/// Whether the window on screen is one where the inspector lies over the
/// collection, so Esc may close it.
pub fn inspector_lies_over(cx: &App) -> bool {
    room(cx).class().inspector_over()
}

/// The screen's area, with the jobs panel over its right side when `over`;
/// otherwise the panel comes back to go beside it.
pub fn screen_area(
    screen: AnyElement,
    jobs: Option<AnyElement>,
    over: bool,
) -> (Div, Option<AnyElement>) {
    let (over, beside) = if over { (jobs, None) } else { (None, jobs) };
    let area = div()
        .relative()
        .flex_1()
        .h_full()
        .min_w_0()
        .child(screen)
        .children(over.map(|jobs| {
            div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(crate::kit::scaled(JOBS_WIDTH))
                .shadow(crate::kit::overlay_shadow())
                .child(jobs)
        }));
    (area, beside)
}

/// The window: the navigation around the current screen, and the jobs
/// panel beside it when open (over it when the window is narrow).
pub fn shell(
    navigation: Navigation,
    screen: AnyElement,
    jobs: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    match current(cx) {
        UiStyle::Bancada => bancada::shell(navigation, screen, jobs, cx),
    }
}

/// A screen from its parts.
pub fn screen(mut parts: ScreenParts, cx: &App) -> AnyElement {
    let dock = parts.dock.take();
    let overlay = parts.overlay.take();
    let screen = match current(cx) {
        UiStyle::Bancada => bancada::screen(parts, cx),
    };
    if dock.is_none() && overlay.is_none() {
        return screen;
    }
    // The screen takes what the dock leaves; the overlay places itself.
    v_flex()
        .size_full()
        .child(v_flex().flex_1().min_h_0().w_full().child(screen))
        .children(dock)
        .children(overlay)
        .into_any_element()
}

/// The narrowest and the shortest window the scene chat docks at the
/// bottom or floats in (#371): below them, as with Bancada's rail of
/// icons, the screen has no room to spare and the chat shows beside the
/// scene.
const CHAT_PLACED_FROM: f32 = 960.;
const CHAT_PLACED_FROM_HEIGHT: f32 = 700.;

/// The window's class: what yields to a narrower window.
pub fn window_class(cx: &App) -> WindowClass {
    room(cx).class()
}

/// The window's width, in logical pixels.
pub fn window_width(cx: &App) -> f32 {
    room(cx).window
}

/// Whether the window is too narrow or too short for the scene chat to
/// dock or float.
pub fn narrow_for_chat(cx: &App) -> bool {
    let room = room(cx);
    room.window < CHAT_PLACED_FROM || room.height < CHAT_PLACED_FROM_HEIGHT
}

/// Places under one entry, as tabs under a header (Research and Themes,
/// the global library's): the same in every style.
fn place_tabs(tabs: PlaceTabs) -> AnyElement {
    use gpui_kit::component::tab::{Tab, TabBar};
    let PlaceTabs {
        items,
        selected,
        on_pick,
        anchor,
    } = tabs;
    let mut bar = TabBar::new("place-tabs")
        .underline()
        .selected_index(selected);
    for item in items {
        bar = bar.child(Tab::new().label(item));
    }
    let bar = bar.on_click(move |ix: &usize, window, cx| on_pick(*ix, window, cx));
    match anchor {
        Some(anchor) => crate::kit::anchor(anchor, bar).into_any_element(),
        None => bar.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(window: f32, jobs_open: bool) -> Room {
        Room {
            window,
            jobs_open,
            ..Room::default()
        }
    }

    #[test]
    fn the_columns_are_classed_by_the_room_the_jobs_panel_leaves() {
        assert_eq!(room(1260., false).columns_class(204.), WindowClass::Wide);
        // Beside the screen, the panel takes 360 of the window.
        assert_eq!(room(1260., true).columns_class(204.), WindowClass::Narrow);
        assert_eq!(room(1600., true).columns_class(204.), WindowClass::Wide);
        // Over the screen it takes nothing.
        assert_eq!(room(1000., true).columns_class(204.), WindowClass::Medium);
        assert_eq!(room(1000., true).class(), WindowClass::Medium);
        assert_eq!(room(640., false).class(), WindowClass::Narrow);
    }

    #[test]
    fn the_inspector_over_the_collection_closes_per_place_and_a_tour_holds_it_open() {
        let mut state = InspectorOver::default();
        assert!(!state.closed(Some(Destination::Videos)));
        state.closed_on = Some(Destination::Videos);
        assert!(state.closed(Some(Destination::Videos)));
        // Another place starts open, and so does no place at all.
        assert!(!state.closed(Some(Destination::Themes)));
        assert!(!state.closed(None));
        state.held_open = true;
        assert!(!state.closed(Some(Destination::Videos)));
    }

    #[test]
    fn the_jobs_panel_goes_beside_the_screen_while_the_screen_keeps_its_room() {
        let open = room(1260., true);
        assert!(!open.jobs_over(204.));
        assert_eq!(open.screen(204.), 1260. - 204. - JOBS_WIDTH);
    }

    #[test]
    fn the_jobs_panel_lies_over_a_screen_that_would_get_too_narrow() {
        let narrow = room(960., true);
        assert!(narrow.jobs_over(204.));
        assert_eq!(narrow.screen(204.), 960. - 204.);
    }

    #[test]
    fn a_closed_jobs_panel_takes_no_room() {
        let closed = room(640., false);
        assert!(!closed.jobs_over(0.));
        assert_eq!(closed.screen(0.), 640.);
    }
}
