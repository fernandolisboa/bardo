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
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, Global, div};

use crate::parts::{Navigation, PlaceTabs, ScreenParts};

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
/// pixels, and whether the jobs panel is open. The shell sets it as it
/// draws, before the screens draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub window: f32,
    /// The window's height, in logical pixels.
    pub height: f32,
    pub jobs_open: bool,
}

impl Global for Room {}

impl Default for Room {
    /// The window Bardo opens in.
    fn default() -> Self {
        Self {
            window: 1260.,
            height: 780.,
            jobs_open: false,
        }
    }
}

impl Room {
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
            height: 780.,
            jobs_open,
        }
    }

    #[test]
    fn the_jobs_panel_goes_beside_the_screen_while_the_screen_keeps_its_room() {
        let open = room(1260., true);
        assert!(!open.jobs_over(216.));
        assert_eq!(open.screen(216.), 1260. - 216. - JOBS_WIDTH);
    }

    #[test]
    fn the_jobs_panel_lies_over_a_screen_that_would_get_too_narrow() {
        let narrow = room(960., true);
        assert!(narrow.jobs_over(216.));
        assert_eq!(narrow.screen(216.), 960. - 216.);
    }

    #[test]
    fn a_closed_jobs_panel_takes_no_room() {
        let closed = room(640., false);
        assert!(!closed.jobs_over(0.));
        assert_eq!(closed.screen(0.), 640.);
    }
}
