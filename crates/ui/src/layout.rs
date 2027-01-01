//! Arrangements: where an interface style places the parts of
//! [`crate::parts`]. They place and frame, and decide nothing: every
//! click, state and text comes in with the parts. The profile's
//! [`UiStyle`] picks one; a new style is a variant there, a module here
//! and an arm in each switch, and no screen changes.
//!
//! A video's scenes (a [`CollectionKind::Grid`]) have ready forms every
//! style draws from: the table, the gallery and the reading view
//! ([`ScenesForm`]). Which one shows is the profile's scenes view, or the
//! style's own.

mod bancada;
mod caderno;
mod common;
mod palco;

#[cfg(test)]
pub(crate) use common::{Listed, listed};

use std::collections::HashSet;
use std::rc::Rc;

use bardo_app::bardo_domain::{ScenesForm, SidebarMode, UiStyle};
use bardo_app::{Destination, WindowClass};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, FocusHandle, Global, SharedString, Window, div};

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

/// The form a video's scenes are drawn in: the profile's or the style's
/// own, or the table where the window is too narrow for the gallery.
pub(crate) fn scenes_form(cx: &App) -> ScenesForm {
    shown(cx).scenes.in_window(room(cx).window)
}

/// Whether the window is too narrow for `form`, so the scenes show as
/// the table whatever the view asked for.
pub(crate) fn form_gives_way(form: ScenesForm, cx: &App) -> bool {
    form.in_window(room(cx).window) != form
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
    /// How the profile wants the sidebar shown (#404).
    pub sidebar: SidebarMode,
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
            sidebar: SidebarMode::Automatic,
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

    /// Whether the navigation shows whole: by the window's room, unless
    /// the profile asked for it always whole or always collapsed (#404).
    pub fn navigation_whole(self) -> bool {
        self.sidebar.whole(self.class().navigation_whole())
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
        UiStyle::Palco => palco::navigation_width(navigation, window, cx),
        UiStyle::Caderno => caderno::navigation_width(navigation, window, cx),
    }
}

/// What the bars take on screen, in px at 100% interface size: what the
/// look job's walk records with each shot (the navigation's width, the
/// header's and the stage strip's top and height, where the collection
/// starts, how tall the notices over it show, and where it starts once
/// no notice is over it).
#[cfg(feature = "showcase")]
pub(crate) fn on_screen(window: &Window, cx: &mut App) -> bardo_app::BarsSeen {
    use bardo_app::TourAnchor;
    // Everything is recorded as the interface measures it, in px at 100%
    // interface size, so a shot at another size is checked against the
    // same figures (#408).
    let measure = crate::appearance::measure;
    let mut span = |anchor| {
        crate::tour::find(anchor, window, cx).map(|tagged| {
            (
                measure(tagged.bounds.origin.y),
                measure(tagged.bounds.size.height),
            )
        })
    };
    let (header, strip, collection) = (
        span(TourAnchor::Header),
        span(TourAnchor::Stages),
        span(TourAnchor::Collection),
    );
    let attention = common::attention_on_screen();
    let (navigation, (notices, start)) = match current(cx) {
        UiStyle::Bancada => (bancada::navigation_on_screen(cx), common::lead_on_screen()),
        UiStyle::Palco => (palco::navigation_on_screen(cx), common::lead_on_screen()),
        UiStyle::Caderno => (caderno::navigation_on_screen(cx), common::lead_on_screen()),
    };
    let at_100 = |px: f32| measure(gpui_kit::Pixels::from(px));
    bardo_app::BarsSeen {
        interface: Some(crate::appearance::look(cx).size_shown),
        navigation,
        header,
        strip,
        collection: collection.map(|(top, _)| top),
        notices: at_100(notices),
        attention: at_100(attention),
        start: start.map(at_100),
        title: header.map(|_| {
            let (shown, needs) = crate::kit::title_on_screen();
            (at_100(shown), at_100(needs))
        }),
        toolbar_cut: crate::kit::toolbar_cut_on_screen(),
        figure_held: common::figure_held_on_screen(),
    }
}

/// The inspector that lies over the collection in a narrow window
/// (docs/spec/interface-styles.md, "Narrower windows"): put away until the
/// user opens it from the toolbar or picks an item, so a place opens on
/// its list (#876); its own button or Esc puts it away again.
#[derive(Clone, Debug, Default, PartialEq)]
struct InspectorOver {
    /// The places whose inspector the user opened last, kept while Bardo
    /// is open.
    opened: HashSet<Destination>,
    /// What a tour or a pointer on screen needs of it, whatever the user
    /// did: open (`true`) for what is in it, put away for anything else.
    held: Option<bool>,
    /// The names of the button that puts it away and of the one that
    /// opens it on a screen that names none.
    close: SharedString,
    open: SharedString,
}

impl Global for InspectorOver {}

impl InspectorOver {
    fn is_open(&self, place: Option<Destination>) -> bool {
        self.held
            .unwrap_or_else(|| place.is_some_and(|place| self.opened.contains(&place)))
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

/// Whether the inspector that lies over the collection is put away on the
/// place on screen.
pub(crate) fn inspector_closed(cx: &App) -> bool {
    !inspector_over(cx).is_open(shown_place(cx))
}

/// Whether the inspector of the scenes is out of sight: it lies over them
/// and is put away.
pub(crate) fn scene_inspector_hidden(cx: &App) -> bool {
    inspector_lies_over(cx) && inspector_closed(cx) && !scenes_form(cx).opens_in_place()
}

/// The names of the button that closes the inspector over the collection
/// and of the one that opens it where the screen names none.
pub(crate) fn inspector_labels(cx: &App) -> (SharedString, SharedString) {
    let state = inspector_over(cx);
    (state.close, state.open)
}

/// What the shell tells the inspector over the collection as it draws:
/// the names of its two buttons (close, open), and whether a tour or a
/// pointer holds it open or put away.
pub fn set_inspector_over(
    close: SharedString,
    open: SharedString,
    held: Option<bool>,
    cx: &mut App,
) {
    let mut wanted = inspector_over(cx);
    wanted.close = close;
    wanted.open = open;
    wanted.held = held;
    if cx.try_global::<InspectorOver>() != Some(&wanted) {
        cx.set_global(wanted);
    }
}

fn keep_inspector(place: Destination, open: bool, cx: &mut App) {
    let mut state = inspector_over(cx);
    let changed = if open {
        state.opened.insert(place)
    } else {
        state.opened.remove(&place)
    };
    if changed {
        cx.set_global(state);
        cx.refresh_windows();
    }
}

/// Puts away the inspector over the collection on the place on screen,
/// until it is opened or an item is picked there. Says whether anything
/// changed.
pub fn close_inspector(cx: &mut App) -> bool {
    let state = inspector_over(cx);
    let Some(place) = shown_place(cx).filter(|_| state.held.is_none()) else {
        return false;
    };
    let open = state.is_open(Some(place));
    keep_inspector(place, false, cx);
    open
}

/// Opens the inspector over the collection on the place on screen: its
/// button was pressed.
pub(crate) fn open_inspector(cx: &mut App) {
    if let Some(place) = shown_place(cx) {
        keep_inspector(place, true, cx);
    }
}

/// Opens the inspector of `place` where it lies over the collection: an
/// item was picked, or what was asked for is in it. Where it stands beside
/// the collection nothing is kept, so a window made narrow later still
/// starts on its list.
pub(crate) fn show_in_inspector(place: Destination, cx: &mut App) {
    if inspector_lies_over(cx) {
        keep_inspector(place, true, cx);
    }
}

/// Puts away the inspector of `place` where it lies over the collection:
/// what is asked for is under it.
pub(crate) fn put_inspector_away(place: Destination, cx: &mut App) {
    if inspector_lies_over(cx) {
        keep_inspector(place, false, cx);
    }
}

/// A press on the screen while a pointer holds the inspector: the pointer
/// goes, and the inspector stays as it was held, so what was pressed is
/// still there for the click.
pub(crate) fn settle_inspector(open: bool, cx: &mut App) {
    if inspector_over(cx).held.is_some()
        && let Some(place) = shown_place(cx)
    {
        keep_inspector(place, open, cx);
    }
}

/// What the open attention line is about (#899), if one is open: a line
/// about anything else shows folded.
#[derive(Clone, Default)]
struct OpenAttention {
    about: Option<SharedString>,
    /// How far its list is scrolled.
    scroll: gpui_kit::ScrollHandle,
}

impl Global for OpenAttention {}

/// Whether the notices about `about` show whole under their line.
pub(crate) fn attention_open(about: &SharedString, cx: &App) -> bool {
    cx.try_global::<OpenAttention>()
        .is_some_and(|open| open.about.as_ref() == Some(about))
}

/// How far the open notices are scrolled.
fn attention_scroll(cx: &App) -> gpui_kit::ScrollHandle {
    cx.try_global::<OpenAttention>()
        .map(|open| open.scroll.clone())
        .unwrap_or_default()
}

/// Shows the notices about `about` whole, or folds them into their line.
pub(crate) fn toggle_attention(about: SharedString, cx: &mut App) {
    let open = attention_open(&about, cx);
    // A list opens at its top.
    cx.set_global(OpenAttention {
        about: (!open).then_some(about),
        scroll: gpui_kit::ScrollHandle::new(),
    });
    cx.refresh_windows();
}

/// Folds the open notices into their line: one of them led to something on
/// the same screen, which they would cover half of.
pub(crate) fn fold_attention(cx: &mut App) {
    cx.set_global(OpenAttention::default());
    cx.refresh_windows();
}

/// The navigation of a style that collapses it to a menu button
/// (Caderno, in a narrow window): whether its column is open over the
/// screen, and the names of the button that opens and closes it.
#[derive(Clone, Debug, Default, PartialEq)]
struct NavigationMenu {
    open: bool,
    /// A tour or a pointer lights a place of the navigation: the column
    /// stays open whatever the user did.
    held_open: bool,
    open_name: SharedString,
    close_name: SharedString,
    /// What holds the keyboard while the column is open, so Tab walks
    /// its places and Esc puts it away.
    focus: Option<FocusHandle>,
    /// What each row of the navigation holds the keyboard with, by place,
    /// in every style.
    stops: Rc<[FocusHandle]>,
    /// The menu's button was pressed and the pointer is on it still: it
    /// says its name when the pointer comes back.
    pressed: bool,
}

impl Global for NavigationMenu {}

impl NavigationMenu {
    /// What the shell says as it draws, taken in. A navigation that is
    /// whole again, or a style that never collapses it to a button,
    /// starts collapsed the next time.
    fn told(mut self, held_open: bool, collapses: bool) -> Self {
        self.held_open = held_open && collapses;
        if !collapses {
            self.open = false;
        }
        self
    }

    fn shown(&self) -> bool {
        self.open || self.held_open
    }
}

/// What holds the keyboard in the open column of the collapsed
/// navigation.
pub(crate) fn navigation_menu_focus(cx: &App) -> Option<FocusHandle> {
    navigation_menu(cx).focus
}

/// What each row of the navigation holds the keyboard with, by place.
pub(crate) fn navigation_stops(cx: &App) -> Rc<[FocusHandle]> {
    navigation_menu(cx).stops
}

/// Whether the menu's button was pressed and the pointer is on it still.
pub(crate) fn navigation_menu_pressed(cx: &App) -> bool {
    navigation_menu(cx).pressed
}

/// The pointer left the menu's button.
pub(crate) fn leave_navigation_menu_button(cx: &mut App) {
    let mut menu = navigation_menu(cx);
    menu.pressed = false;
    cx.set_global(menu);
    cx.refresh_windows();
}

fn navigation_menu(cx: &App) -> NavigationMenu {
    cx.try_global::<NavigationMenu>()
        .cloned()
        .unwrap_or_default()
}

/// Whether the collapsed navigation's column shows over the screen.
pub(crate) fn navigation_menu_open(cx: &App) -> bool {
    navigation_menu(cx).shown()
}

/// The names of the button that opens the collapsed navigation and of
/// the one that closes it.
pub(crate) fn navigation_menu_labels(cx: &App) -> (SharedString, SharedString) {
    let menu = navigation_menu(cx);
    (menu.open_name, menu.close_name)
}

/// What the shell tells the collapsed navigation as it draws: the names
/// of its button (open, close), and whether a tour or a pointer lights
/// one of the navigation's places, which holds its column open.
pub fn set_navigation_menu(
    open_name: SharedString,
    close_name: SharedString,
    held_open: bool,
    cx: &mut App,
) {
    let mut wanted = navigation_menu(cx);
    wanted.open_name = open_name;
    wanted.close_name = close_name;
    let collapses = current(cx) == UiStyle::Caderno && !room(cx).navigation_whole();
    wanted = wanted.told(held_open, collapses);
    if wanted.focus.is_none() {
        wanted.focus = Some(cx.focus_handle());
        let stop = |_: &Destination| cx.focus_handle();
        wanted.stops = Destination::ALL.iter().map(stop).collect();
    }
    if cx.try_global::<NavigationMenu>() != Some(&wanted) {
        cx.set_global(wanted);
    }
}

/// Opens the collapsed navigation's column over the screen, or puts it
/// away.
pub(crate) fn toggle_navigation_menu(window: &mut Window, cx: &mut App) {
    let mut menu = navigation_menu(cx);
    menu.open = !menu.open;
    menu.pressed = true;
    if menu.open
        && let Some(focus) = menu.focus.clone()
    {
        focus.focus(window, cx);
    }
    cx.set_global(menu);
    cx.refresh_windows();
}

/// Puts the collapsed navigation's column away. Says whether anything
/// changed.
pub(crate) fn close_navigation_menu(cx: &mut App) -> bool {
    let mut menu = navigation_menu(cx);
    if !menu.open {
        return false;
    }
    menu.open = false;
    cx.set_global(menu);
    cx.refresh_windows();
    true
}

/// Whether the inspector lies over the collection on screen instead of
/// standing beside it: by the room the window and the jobs panel leave.
pub fn inspector_lies_over(cx: &App) -> bool {
    let fit = match current(cx) {
        UiStyle::Bancada => bancada::fit(cx),
        UiStyle::Palco => palco::fit(cx),
        UiStyle::Caderno => caderno::fit(cx),
    };
    fit.inspector_over()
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
            #[cfg(feature = "qa-plant")]
            let jobs = {
                let up = crate::kit::scaled(crate::kit::plant::panel_up());
                div()
                    .relative()
                    .top(-up)
                    .h_full()
                    .child(jobs)
                    .into_any_element()
            };
            let panel = div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .w(crate::kit::scaled(JOBS_WIDTH))
                .shadow(crate::kit::overlay_shadow())
                // A press on it is not one on what it covers.
                .occlude()
                .child(jobs);
            crate::kit::lies_over("jobs-over", panel)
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
        UiStyle::Palco => palco::shell(navigation, screen, jobs, cx),
        UiStyle::Caderno => caderno::shell(navigation, screen, jobs, cx),
    }
}

/// A tile drawn as a row of a list, as the interface style draws a
/// collection's: for a list that is not a screen's collection (the Ask
/// panel's results, #423).
pub fn tile_row(tile: crate::parts::Tile, cx: &App) -> AnyElement {
    common::tile_row(tile, cx)
}

/// A number as the figures show it: at the display size, or at the largest
/// under it that its card holds on one line (#934).
pub fn number(value: impl Into<SharedString>, cx: &App) -> AnyElement {
    common::figure_value(value.into(), None, cx)
}

/// The video a screen features, as the interface style draws it (#400).
pub fn featured_video(video: crate::parts::FeaturedVideo, cx: &App) -> AnyElement {
    match current(cx) {
        UiStyle::Bancada => bancada::featured_video(video, cx),
        UiStyle::Palco => palco::featured_video(video, cx),
        UiStyle::Caderno => caderno::featured_video(video, cx),
    }
}

/// A list of videos, each with its miniature, as the interface style
/// draws it (#400).
pub fn video_table(table: crate::parts::VideoTable, window: &mut Window, cx: &App) -> AnyElement {
    match current(cx) {
        UiStyle::Bancada => bancada::video_table(table, window, cx),
        UiStyle::Palco => palco::video_table(table, cx),
        UiStyle::Caderno => caderno::video_table(table, cx),
    }
}

/// The published videos of a list as small cards, the same in every
/// style: each its picture, its title, its day and its views (#901).
pub fn published_videos(
    id: impl Into<gpui_kit::ElementId>,
    videos: Vec<crate::parts::VideoTile>,
    cx: &App,
) -> AnyElement {
    common::published_videos(id.into(), videos, cx)
}

/// The width of a page's content column in the style on screen, in px
/// at 100% interface size: what a card set over the content (a form in
/// the notices' slot) keeps to, so it is no wider than what it sits over
/// (#698).
pub fn page_measure(cx: &App) -> f32 {
    match current(cx) {
        UiStyle::Bancada => bancada::page_measure(cx),
        UiStyle::Palco => palco::page_measure(cx),
        UiStyle::Caderno => caderno::page_measure(cx),
    }
}

/// How many columns the fields of a record's form take beside its list
/// in the style on screen (#402): what a panel that draws a form of its
/// own inside a record asks ([`crate::kit::form`]).
pub fn form_columns(cx: &App) -> usize {
    match current(cx) {
        UiStyle::Bancada => bancada::form_columns(cx),
        UiStyle::Palco => palco::form_columns(cx),
        UiStyle::Caderno => caderno::form_columns(cx),
    }
}

/// Whether a place of Settings stands beside the list of places in the
/// style on screen (#906); where it does not, the list is a page of its
/// own and a place opens over it.
pub fn place_beside(cx: &App) -> bool {
    match current(cx) {
        UiStyle::Bancada => bancada::place_beside(cx),
        UiStyle::Palco => palco::place_beside(cx),
        UiStyle::Caderno => caderno::place_beside(cx),
    }
}

/// Whether the open place of Settings puts its groups in two columns
/// where the window has room for them (#901): its panels fit their fields
/// to one column.
struct PlaceSplit(bool);

impl Global for PlaceSplit {}

/// Says whether the place of Settings on screen is one of two columns,
/// before anything of it is drawn.
pub fn split_place(split: bool, cx: &mut App) {
    cx.set_global(PlaceSplit(split));
}

fn place_split(cx: &App) -> bool {
    cx.try_global::<PlaceSplit>().is_some_and(|split| split.0)
}

/// Whether the place of Settings on screen shows its two columns side by
/// side: it is split and the window has room.
fn place_in_columns(cx: &App) -> bool {
    let columns = match current(cx) {
        UiStyle::Bancada => bancada::place_columns(cx),
        UiStyle::Palco => palco::place_columns(cx),
        UiStyle::Caderno => caderno::place_columns(cx),
    };
    place_split(cx) && columns.is_some()
}

/// The parts of a place of Settings: `second` in a column beside `first`
/// where the place is split and the window has room, under it elsewhere.
pub fn place_columns(first: Vec<AnyElement>, second: Vec<AnyElement>, cx: &App) -> AnyElement {
    let column = |parts| v_flex().w_full().min_w_0().gap_4().children(parts);
    if !place_in_columns(cx) {
        return column(first).children(second).into_any_element();
    }
    h_flex()
        .w_full()
        .items_start()
        .gap(crate::kit::scaled(common::RECORD_GAP))
        .child(
            column(first)
                .flex_1()
                .debug_selector(|| "place-first".into()),
        )
        .child(
            column(second)
                .flex_1()
                .debug_selector(|| "place-second".into()),
        )
        .into_any_element()
}

/// The groups of a place of Settings as its form, those from `second` on
/// in the second of its [`place_columns`].
pub fn place_form(
    mut groups: Vec<crate::parts::FormGroup>,
    second: usize,
    scroll: Option<&gpui_kit::ScrollHandle>,
    cx: &App,
) -> AnyElement {
    let columns = page_form_columns(cx);
    if !place_in_columns(cx) {
        let groups = crate::kit::form_groups(groups, 0, columns, scroll, cx);
        return place_columns(groups, Vec::new(), cx);
    }
    let from = second.min(groups.len());
    let others = groups.split_off(from);
    place_columns(
        crate::kit::form_groups(groups, 0, columns, scroll, cx),
        crate::kit::form_groups(others, from, columns, scroll, cx),
        cx,
    )
}

/// [`place_form`] under `head`, a group that names all of `groups`: over
/// both columns where there are two, so they start level.
pub fn place_form_under(
    head: crate::parts::FormGroup,
    mut groups: Vec<crate::parts::FormGroup>,
    second: usize,
    scroll: Option<&gpui_kit::ScrollHandle>,
    cx: &App,
) -> AnyElement {
    if !place_in_columns(cx) {
        groups.insert(0, head);
        return place_form(groups, second + 1, scroll, cx);
    }
    let columns = page_form_columns(cx);
    let others = groups.split_off(second.min(groups.len()));
    v_flex()
        .w_full()
        .gap_4()
        .children(crate::kit::form_groups([head], 0, columns, scroll, cx))
        .child(place_columns(
            crate::kit::form_groups(groups, 1, columns, scroll, cx),
            crate::kit::form_groups(others, 1 + second, columns, scroll, cx),
            cx,
        ))
        .into_any_element()
}

/// Whether records and texts use the room of a window of the largest class (#901):
/// the window's, less the jobs panel beside the screen.
pub fn is_large(cx: &App) -> bool {
    let room = room(cx);
    room.columns_class(room.nav) == WindowClass::Large
}

/// How many cards of `least` px at 100% share a row of the open item of a
/// page that fills the window beside its list
/// ([`crate::parts::PageRoom::Filled`]); one where no page fills.
pub fn filled_cards(least: f32, cx: &App) -> u16 {
    let room = room(cx);
    if !room.columns_class(room.nav).pages_fill() {
        return 1;
    }
    cards_across(least, filled_record(cx))
}

/// What the open item of a page that fills the window has beside its list,
/// in px at 100%.
pub fn filled_record(cx: &App) -> f32 {
    match current(cx) {
        UiStyle::Bancada => bancada::filled_record(cx),
        UiStyle::Palco => palco::filled_record(cx),
        UiStyle::Caderno => caderno::filled_record(cx),
    }
}

fn cards_across(least: f32, room: f32) -> u16 {
    let gap = common::CARD_GAP;
    (((room + gap) / (least + gap)).floor() as u16).max(1)
}

/// The two halves of the open item of a page that fills the window: beside
/// each other from 1600 px, under each other in a smaller window, neither
/// wider than the measure.
pub fn record_halves(first: AnyElement, second: Vec<AnyElement>, cx: &App) -> AnyElement {
    let measure = crate::kit::scaled(page_measure(cx) - 2. * common::RECORD_PAD);
    if !is_large(cx) || second.is_empty() {
        return v_flex()
            .w_full()
            .max_w(measure)
            .gap_4()
            .child(first)
            .children(second)
            .into_any_element();
    }
    let half = || v_flex().flex_1().min_w_0().max_w(measure).gap_4();
    h_flex()
        .w_full()
        .items_start()
        .gap(crate::kit::scaled(common::RECORD_GAP))
        .child(half().child(first))
        .child(half().children(second))
        .into_any_element()
}

/// The room, in px at 100%, of a record in one column beside a list of
/// cards ([`crate::parts::ListRoom::Cards`]) in the style on screen; `None`
/// where the record has two columns.
pub fn record_beside_cards(cx: &App) -> Option<f32> {
    match current(cx) {
        UiStyle::Bancada => bancada::record_beside_cards(cx),
        UiStyle::Palco => palco::record_beside_cards(cx),
        UiStyle::Caderno => caderno::record_beside_cards(cx),
    }
}

/// How many cards of `least` px at 100% share a row of an open item that
/// fills the width beside its list ([`crate::parts::Inspector::wide`]);
/// `None` where it keeps to the measure.
pub fn record_cards(least: f32, cx: &App) -> Option<u16> {
    is_large(cx).then(|| cards_across(least, filled_record(cx)))
}

/// How many columns the fields of a form take in a place of Settings, in
/// the style on screen (#551).
pub fn page_form_columns(cx: &App) -> usize {
    match current(cx) {
        UiStyle::Bancada => bancada::page_form_columns(cx),
        UiStyle::Palco => palco::page_form_columns(cx),
        UiStyle::Caderno => caderno::page_form_columns(cx),
    }
}

/// How many of `count` cards to pick from, `gap` apart in px at 100%, a
/// row takes in a place of Settings, in the style on screen
/// (#878): the themes of a mode.
pub fn page_cards_in_row(gap: f32, count: usize, cx: &App) -> usize {
    match current(cx) {
        UiStyle::Bancada => bancada::page_cards_in_row(gap, count, cx),
        UiStyle::Palco => palco::page_cards_in_row(gap, count, cx),
        UiStyle::Caderno => caderno::page_cards_in_row(gap, count, cx),
    }
}

/// A panel's section as a group of the page's form (#551): a Settings
/// panel that draws its own groups. `index` is the group's place on the
/// page; every group but the first has a hairline over it.
pub fn page_group(
    group: crate::parts::FormGroup,
    index: usize,
    scroll: Option<&gpui_kit::ScrollHandle>,
    cx: &App,
) -> AnyElement {
    crate::kit::form_group(group, index, page_form_columns(cx), scroll, cx)
}

/// [`page_group`] of the group that starts the second of its place's
/// [`place_columns`]: no hairline over it there.
pub fn page_group_second(
    group: crate::parts::FormGroup,
    index: usize,
    scroll: Option<&gpui_kit::ScrollHandle>,
    cx: &App,
) -> AnyElement {
    if !place_in_columns(cx) {
        return page_group(group, index, scroll, cx);
    }
    crate::kit::form_groups([group], index, page_form_columns(cx), scroll, cx)
        .pop()
        .unwrap_or_else(|| div().into_any_element())
}

/// A screen from its parts.
pub fn screen(mut parts: ScreenParts, cx: &App) -> AnyElement {
    // The command palette lists the screen's actions (#407).
    crate::command_palette::offer(&parts);
    let dock = parts.dock.take();
    let overlay = parts.overlay.take();
    let screen = match current(cx) {
        UiStyle::Bancada => bancada::screen(parts, cx),
        UiStyle::Palco => palco::screen(parts, cx),
        UiStyle::Caderno => caderno::screen(parts, cx),
    };
    if dock.is_none() && overlay.is_none() {
        return screen;
    }
    // The screen takes what the dock leaves; the overlay places itself.
    v_flex()
        .relative()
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

/// The words an arrangement draws on every screen's bars, and what the
/// help button shows (issue #399): the shell sets them as it draws,
/// before the screens draw, since a header holds no text of its own for
/// them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bars {
    /// The help button's name.
    pub help: SharedString,
    /// What the help button says beside its icon while the screen (or
    /// the stage) has a tour that was neither taken nor dismissed, and
    /// tours are offered: "Tour this screen".
    pub help_label: Option<SharedString>,
    /// Whether the help menu is open.
    pub help_open: bool,
    /// The name of the menu that holds the tabs a row has no room for.
    pub tabs_more: SharedString,
    /// What a header's "+N" says, with `{n}` and `{facts}` to fill.
    pub facts_more: SharedString,
    /// What the attention line says (#899).
    pub attention: AttentionWords,
}

/// The attention line's own words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttentionWords {
    /// How many notices there are, with `{n}` to fill.
    pub count: SharedString,
    /// The button that opens them all, the one that opens the only one,
    /// and the one that folds them again.
    pub see_all: SharedString,
    pub details: SharedString,
    pub fold: SharedString,
}

impl Global for Bars {}

/// Sets what the bars of every screen say from this frame on.
pub fn set_bars(bars: Bars, cx: &mut App) {
    if cx.try_global::<Bars>() != Some(&bars) {
        cx.set_global(bars);
    }
}

/// The name of a tab row's menu of the tabs it has no room for.
pub fn tabs_more(cx: &App) -> SharedString {
    bars(cx).tabs_more
}

pub(crate) fn bars(cx: &App) -> Bars {
    cx.try_global::<Bars>().cloned().unwrap_or_default()
}

/// What a header's "+N" says of the facts it holds.
pub(crate) fn facts_more(cx: &App) -> crate::kit::FactsMore {
    let template = bars(cx).facts_more;
    std::rc::Rc::new(move |n, facts| {
        template
            .replace("{n}", &n.to_string())
            .replace("{facts}", facts)
            .into()
    })
}

/// Places under one entry, as a tab row under a header (Research and
/// Themes, the global library's, the Settings tabs): the same in every
/// style, which gives the row its place.
fn place_tabs(tabs: PlaceTabs, cx: &App) -> AnyElement {
    let PlaceTabs {
        items,
        selected,
        on_pick,
        anchor,
        end,
    } = tabs;
    let row = crate::kit::tab_row_with(
        crate::kit::Tabs {
            id: "place-tabs",
            labels: items,
            selected,
            on_pick,
            more: bars(cx).tabs_more,
        },
        end,
        cx,
    );
    match anchor {
        Some(anchor) => crate::kit::anchor(anchor, row).into_any_element(),
        None => row.into_any_element(),
    }
}

/// For a [`crate::kit::first_fitting`] none of whose forms may fit: the look
/// job's walk reports the shot (`held_figure`), as it does a figure
/// whose card does not hold it (#641, #653).
pub(crate) fn note_held() {
    common::note_figure_held();
}

/// A row of a list as every style draws it, for the tests.
#[cfg(test)]
pub(crate) fn row_for_tests(tile: crate::parts::Tile, cx: &App) -> AnyElement {
    common::row(tile, None, false, cx)
}

/// A figure's value with what is beside it, for the tests.
#[cfg(test)]
pub(crate) fn figure_beside_for_tests(
    value: SharedString,
    beside: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    common::figure_value(value, beside, cx)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use bardo_app::bardo_domain::{Density, UiTheme, UiThemePreference};

    use super::*;
    use crate::parts::Tile;

    fn room(window: f32, jobs_open: bool) -> Room {
        Room {
            window,
            jobs_open,
            ..Room::default()
        }
    }

    #[test]
    fn the_navigation_s_menu_starts_collapsed_and_a_tour_holds_it_open() {
        let opened = NavigationMenu {
            open: true,
            ..NavigationMenu::default()
        };
        // Collapsed to its button: what the user opened stays open, and
        // a tour that lights a place opens it without a press.
        assert!(opened.clone().told(false, true).shown());
        assert!(NavigationMenu::default().told(true, true).shown());
        assert!(!NavigationMenu::default().told(false, true).shown());
        // The tour over, what it held open is put away again.
        let held = NavigationMenu::default().told(true, true);
        assert!(!held.told(false, true).shown());
        // Whole again, or in a style with no menu button: nothing stays
        // open for the next time, whatever a tour lights.
        assert!(!opened.clone().told(false, false).shown());
        assert!(!opened.told(true, false).open);
        assert!(!NavigationMenu::default().told(true, false).shown());
    }

    #[test]
    fn the_columns_are_classed_by_the_room_the_jobs_panel_leaves() {
        assert_eq!(room(1260., false).columns_class(204.), WindowClass::Wide);
        // Beside the screen, the panel takes 360 of the window.
        assert_eq!(room(1260., true).columns_class(204.), WindowClass::Narrow);
        assert_eq!(room(1600., true).columns_class(204.), WindowClass::Wide);
        assert_eq!(room(1600., false).columns_class(204.), WindowClass::Large);
        assert_eq!(room(1960., true).columns_class(204.), WindowClass::Large);
        // Over the screen it takes nothing.
        assert_eq!(room(1000., true).columns_class(204.), WindowClass::Medium);
        assert_eq!(room(1000., true).class(), WindowClass::Medium);
        assert_eq!(room(640., false).class(), WindowClass::Narrow);
    }

    #[test]
    fn the_inspector_over_the_collection_opens_per_place_and_a_tour_holds_it() {
        let mut state = InspectorOver::default();
        assert!(!state.is_open(Some(Destination::Videos)));
        state.opened.insert(Destination::Videos);
        assert!(state.is_open(Some(Destination::Videos)));
        assert!(!state.is_open(Some(Destination::Themes)));
        assert!(!state.is_open(None));
        // A tour has it as its step needs it, and leaves it as it was.
        state.held = Some(false);
        assert!(!state.is_open(Some(Destination::Videos)));
        state.held = Some(true);
        assert!(state.is_open(Some(Destination::Themes)));
        state.held = None;
        assert!(state.is_open(Some(Destination::Videos)));
        assert!(!state.is_open(Some(Destination::Themes)));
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

    /// Issue #641: a figure said in words is not set at a number's size;
    /// a number, a length, a level and the dash of "nothing yet" are.
    #[test]
    fn a_figure_in_words_is_told_from_a_number() {
        for words in ["On", "Ligadas", "By Claude", "Não calculado"] {
            assert!(common::said_in_words(words), "{words}");
        }
        for number in [
            "0:28",
            "16:9",
            "−19,1 LUFS",
            "US$\u{a0}47,25",
            "1 of 4",
            "27 mil",
            "—",
            "",
        ] {
            assert!(!common::said_in_words(number), "{number}");
        }
    }

    /// Three rows of a list: nothing under the title, nothing under one
    /// with its state, and a line under it.
    struct Rows;

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let tile = |id: &'static str| {
                let mut tile = Tile::new(id, Rc::new(|_, _, _| {}));
                tile.title = Some("Music prompt".into());
                tile
            };
            let mut marked = tile("marked");
            marked.status =
                Some(crate::kit::chip(crate::kit::Tone::Info, "New", cx).into_any_element());
            let mut lined = tile("lined");
            lined.text = Some("3 versions".into());
            let row = |name: &'static str, tile| {
                gpui_kit::div()
                    .debug_selector(|| name.to_owned())
                    .child(tile_row(tile, cx))
            };
            v_flex()
                .items_start()
                .w(crate::kit::scaled(300.))
                .child(row("alone", tile("alone")))
                .child(row("marked", marked))
                .child(row("lined", lined))
        }
    }

    /// Issue #866: a list of names is as tight as the density says; the
    /// rows of the templates' kinds were as high as rows of two lines.
    #[gpui_kit::test]
    fn a_row_with_nothing_under_its_title_is_a_row_of_the_density(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let choices =
                crate::appearance::Choices::themed(UiThemePreference::fixed(UiTheme::Paper));
            crate::appearance::init(UiStyle::Bancada, choices, cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Rows);
        for style in UiStyle::ALL {
            for density in Density::ALL {
                let row = cx.update(|window, cx| {
                    crate::appearance::restyle(*style, cx);
                    crate::appearance::set_density(density, cx);
                    window.refresh();
                    window.draw(cx).clear(cx);
                    crate::appearance::look(cx)
                        .tokens
                        .row
                        .to_pixels(window.rem_size())
                });
                let mut height = |name| cx.debug_bounds(name).unwrap().size.height;
                for name in ["alone", "marked"] {
                    assert_eq!(height(name), row, "{name}, {style:?}, {density:?}");
                }
                assert!(height("lined") > row, "{style:?}, {density:?}");
            }
        }
    }
}
