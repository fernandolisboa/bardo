//! What every arrangement draws the same way: the navigation's rows, a
//! screen's body from its parts (a list beside its record, a collection
//! with its inspector, a page), a tile as a row, the page's figures, the
//! sections as tabs, the screen's one help button and the notices as a
//! block. A style frames the columns ([`Frame`]) and draws what goes
//! around them; none of this decides what a part says or does.

use std::rc::Rc;

use bardo_app::bardo_domain::ScenesForm;
use bardo_app::{
    Columns, Destination, NavSection, Side, StageState, TextRole, TourAnchor, WindowClass,
};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::component::{Selectable as _, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Font, FontFeatures, FontStyle, FontWeight, KeyDownEvent,
    MouseButton, Pixels, Rems, ScrollHandle, SharedString, Stateful, TextRun, Window, div, px,
    relative,
};

use super::Room;
use crate::appearance::look;
use crate::icons::{self, Lucide};
use crate::kit::Scrolls as _;
use crate::kit::{self, As, Spoken as _, TextRoles as _, Tipped as _};
use crate::parts::{
    Attention, Collection, CollectionKind, Figure, Form, Header, Help, Inspector, ListRoom,
    NavItem, Navigation, OpenRow, PageRoom, ScreenParts, Sections, Stages, Tile, VideoTable,
    VideoTile, scenes,
};
use crate::tour::Anchored as _;

/// What a row of the navigation is made of, in px at 100% interface size:
/// its own padding on each side, its icon, and the gap between its
/// parts. All steps of the spacing scale.
pub(super) const NAV_ROW_PAD: f32 = 8.;
pub(super) const NAV_ICON: f32 = 16.;
pub(super) const NAV_GAP: f32 = 8.;
/// A list of records beside the one open.
pub(super) const LIST_WIDTH: f32 = 300.;
pub(super) const COMPACT_LIST_WIDTH: f32 = 240.;
/// The longest a page's text runs, unless the style names a measure of
/// its own ([`Fit::measure`]); a page of tables keeps this one.
pub(super) const PAGE_WIDTH: f32 = Columns::PAGE;
/// The dot before the current place in a navigation of text, and the
/// room every row keeps for it.
pub(super) const NAV_DOT: f32 = 6.;
/// The ground at each side of a screen's bars and of a page: its title,
/// tabs, notices, headings and cards start at one edge (#867).
pub(super) const PAGE_PAD: f32 = 16.;
/// The padding around a record beside its list.
pub(super) const RECORD_PAD: f32 = 24.;
/// The ground between a record's two columns.
pub(super) const RECORD_GAP: f32 = 24.;
/// The least one of a record's two columns is, in px at 100%: what the
/// record alone has beside its list in a window of the medium class.
const RECORD_COLUMN_LEAST: f32 = 400.;
/// The ground between a page's content and its aside, as `gap_4` draws it.
const ASIDE_GAP: f32 = 16.;
/// The gap between two cards of a row, as the grids draw it.
pub(super) const CARD_GAP: f32 = 12.;
/// A list of items shown as cards, two across, in px at 100%.
const CARD_LIST_WIDTH: f32 = 456.;
/// The least a card of that list is.
const LIST_CARD_LEAST: f32 = 180.;
/// The least a page that fills the window keeps beside its aside in a style
/// that gives the aside no other column, in px at 100%: a featured video
/// with its large picture and its title on two lines. With less the aside
/// goes under it.
const BESIDE_ASIDE_LEAST: f32 = 680.;
/// The least a place of Settings is read at beside the list of places, in
/// px at 100%: its choices keep their options on one line.
const PLACE_AT_LEAST: f32 = 400.;
/// The most of the main column's height that what leads a stage (its
/// toolbar, its notices) takes over a table of scenes; past it the lead
/// scrolls by itself, so the rows never lose their room.
pub(super) const TABLE_LEAD_AT_MOST: f32 = 0.5;
/// The same while a question waits over the rows: it shows with its buttons.
const TABLE_QUESTION_AT_MOST: f32 = 0.7;

/// How a style frames the columns of a screen (the navigation, a list,
/// the inspector).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Frame {
    /// Panels docked to the window's edges, a hairline between them.
    Docked,
    /// Cards that float over the ground, a gutter around each.
    Floating,
}

/// The ground left around a floating card, a step of the spacing scale.
pub(super) const GUTTER: f32 = 12.;

impl Frame {
    /// What a column of this frame leaves free on a side, in px at 100%
    /// interface size.
    pub(super) fn gutter(self) -> f32 {
        match self {
            Self::Docked => 0.,
            Self::Floating => GUTTER,
        }
    }

    /// What the screen's first column leaves free before it, in px at
    /// 100%: a floating card starts at the page's edge, under the header's
    /// title (#867).
    pub(super) fn start(self) -> f32 {
        match self {
            Self::Docked => 0.,
            Self::Floating => PAGE_PAD,
        }
    }
}

/// How an arrangement fits the room it has (issue #153, and the window
/// classes of docs/spec/interface-styles.md, "Narrower windows").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fit {
    /// The navigation as a rail of icons.
    pub(super) rail: bool,
    /// The navigation's own width, whole or as a rail.
    pub(super) nav: f32,
    /// The jobs panel over the screen rather than beside it.
    pub(super) jobs_over: bool,
    /// The class the columns beside the screen are fitted to: the
    /// window's, less the jobs panel while it stands beside the screen.
    pub(super) class: WindowClass,
    /// The style's widths for those columns.
    pub(super) columns: Columns,
    /// The screen's width.
    pub(super) screen: f32,
    /// How the columns are framed.
    pub(super) frame: Frame,
}

impl Fit {
    pub(super) fn of(room: Room, columns: Columns, frame: Frame) -> Self {
        let rail = !room.navigation_whole();
        let nav = if rail {
            columns.rail
        } else {
            room.nav.max(columns.navigation)
        };
        // A floating navigation keeps the ground at its outer side; the
        // screen brings the gutter between the two.
        let taken = nav + frame.gutter();
        Self {
            rail,
            nav,
            jobs_over: room.jobs_over(taken),
            class: room.columns_class(taken),
            columns,
            screen: room.screen(taken),
            frame,
        }
    }

    pub(super) fn on_screen(frame: Frame, cx: &App) -> Self {
        Self::of(super::room(cx), look(cx).tokens.columns, frame)
    }

    pub(super) fn list(self) -> f32 {
        if self.class == WindowClass::Narrow {
            COMPACT_LIST_WIDTH
        } else {
            LIST_WIDTH
        }
    }

    pub(super) fn inspector(self) -> f32 {
        self.columns.inspector_in(self.class)
    }

    /// Whether the inspector lies over the collection's right side
    /// instead of standing beside it.
    pub(super) fn inspector_over(self) -> bool {
        self.class.inspector_over()
    }

    /// How wide the aside is beside the content, in px at 100%; `None`
    /// where it goes under it, in its column: in a window too narrow for
    /// both, and in a style that gives it no column. A page that `fills`
    /// the window has a column for it in every style (#985).
    pub(super) fn aside(self, fills: bool) -> Option<f32> {
        if !self.class.aside_beside() {
            return None;
        }
        if let Some(width) = self.columns.aside_filled.filter(|_| fills) {
            let left = self.screen - 2. * PAGE_PAD - ASIDE_GAP - width;
            return (left >= BESIDE_ASIDE_LEAST).then_some(width);
        }
        (self.columns.aside > 0.).then_some(self.columns.aside)
    }

    /// What a page that fills the window has for its content, beside its
    /// aside where that stands there, in px at 100%.
    pub(super) fn filled_page(self) -> f32 {
        let aside = self.aside(true).map_or(0., |width| width + ASIDE_GAP);
        self.screen - 2. * PAGE_PAD - aside
    }

    /// The room of the reading view, in px at 100%, where its scenes take
    /// the width of the page (#985); `None` where they keep to the measure
    /// of a text.
    fn reading(self) -> Option<f32> {
        self.class.pages_fill().then(|| self.main(false))
    }

    /// The longest a page's text runs in the style on screen, in px at
    /// 100%: the width of the content's column.
    pub(super) fn measure(self) -> f32 {
        self.columns.page
    }

    /// Whether pages use the room of a window of the largest class (#901).
    pub(super) fn large(self) -> bool {
        self.class >= WindowClass::Large
    }

    /// How wide each of a record's two columns is beside a list `list`
    /// wide, in px at 100%; `None` where the window has no room for two:
    /// neither is wider than a record alone is.
    pub(super) fn record_columns(self, list: f32) -> Option<f32> {
        if !self.large() {
            return None;
        }
        let room = self.screen - list - self.frame.start() - 2. * RECORD_PAD;
        let column = ((room - RECORD_GAP) / 2.).min(self.measure() - 2. * RECORD_PAD);
        (column >= RECORD_COLUMN_LEAST).then_some(column)
    }

    /// The room of an item that fills the width beside a list of records,
    /// in px at 100%: it ends where the header does.
    pub(super) fn filled_record(self) -> f32 {
        self.screen - self.list() - self.frame.start() - RECORD_PAD - PAGE_PAD
    }

    /// How wide a list of cards is where its record still has two columns
    /// beside it, in px at 100%; `None` where it is a list of rows.
    fn card_list(self) -> Option<f32> {
        self.record_columns(CARD_LIST_WIDTH)
            .map(|_| CARD_LIST_WIDTH)
    }

    /// How wide the list of `room` is, in px at 100%.
    fn list_of(self, room: ListRoom) -> f32 {
        match room {
            ListRoom::Names => COMPACT_LIST_WIDTH,
            ListRoom::Cards => self.card_list().unwrap_or(self.list()),
            ListRoom::Column | ListRoom::Page => self.list(),
        }
    }

    /// The room of a record in one column beside a list of cards, in px at
    /// 100%; `None` where it has two columns.
    pub(super) fn record_beside_cards(self) -> Option<f32> {
        match self.record_columns(self.list_of(ListRoom::Cards)) {
            Some(_) => None,
            None => Some(self.record()),
        }
    }

    /// The room a record's form has beside its list, in px at 100%: the
    /// screen less the list and the ground around it, no wider than a
    /// page, less the record's padding on each side.
    pub(super) fn record(self) -> f32 {
        (self.screen - self.list() - self.frame.start()).min(self.measure()) - 2. * RECORD_PAD
    }

    /// The room a form has on a page with no list beside it,
    /// in px at 100%: the screen less its padding on each side, no wider
    /// than a page.
    pub(super) fn page(self) -> f32 {
        (self.screen - 2. * PAGE_PAD).min(self.measure())
    }

    /// Whether a place of Settings has room beside the list of places
    /// (#906): with less, the list is the page and the place opens over it.
    pub(super) fn place_beside(self) -> bool {
        self.beside_names() >= PLACE_AT_LEAST
    }

    /// What a place keeps beside the list of names, less its padding.
    fn beside_names(self) -> f32 {
        self.screen - COMPACT_LIST_WIDTH - self.frame.start() - 2. * RECORD_PAD
    }

    /// How wide each of the two columns of a Settings place is, where the
    /// window has room for two.
    pub(super) fn place_columns(self) -> Option<f32> {
        self.record_columns(COMPACT_LIST_WIDTH)
    }

    /// The room the form of a Settings place has, in px at 100%: beside
    /// the list of places, or a page's when the list gave way to it. Of a
    /// place `split` in two columns, one column's.
    pub(super) fn place(self, split: bool) -> f32 {
        if let Some(column) = self.place_columns().filter(|_| split) {
            column
        } else if self.place_beside() {
            self.beside_names().min(self.measure() - 2. * RECORD_PAD)
        } else {
            self.page()
        }
    }

    /// What the main column keeps of the screen's width with an
    /// inspector on it: all of it under an inspector that lies over.
    /// Floating, the ground at each side and before the inspector's card
    /// is not the column's.
    pub(super) fn main(self, inspector: bool) -> f32 {
        let gutter = self.frame.gutter();
        let room = self.screen - self.frame.start() - gutter;
        if inspector && !self.inspector_over() {
            room - self.inspector() - gutter
        } else {
            room
        }
    }

    /// What a gallery has for its cards: the main column less the page's
    /// padding at both sides.
    fn gallery(self, inspector: bool) -> f32 {
        self.main(inspector) + self.frame.start() + self.frame.gutter() - 2. * PAGE_PAD
    }
}

/// The navigation's rows: the places by section (the project's, then the
/// global library), and the pinned ones for its foot. With `rail`, each
/// row is its icon alone, its name in the tooltip and the sections apart
/// by a rule. The style frames the two columns.
pub(super) fn nav_rows(
    nav: &Navigation,
    rail: bool,
    cx: &App,
) -> (Vec<AnyElement>, Vec<AnyElement>) {
    nav_rows_as(nav, rail, NavRows::Icons, cx)
}

/// `column`, which holds the navigation's rows: the arrows move among
/// them.
pub(super) fn walked(column: Div, nav: &Navigation) -> Div {
    let stops = nav.stops_in_order();
    column.on_key_down(move |event: &KeyDownEvent, window, cx| {
        if kit::group::walk(&stops, kit::group::Along::Column, event, window, cx) {
            cx.stop_propagation();
        }
    })
}

/// How high the edge of the navigation that fades is: under half a row, so
/// that a name in view is read.
const NAV_FADE: f32 = 16.;
/// The mark on that edge that says there is more.
const NAV_MORE: f32 = 10.;
/// A navigation narrower than this is a rail of icons.
const NAV_NAMED: f32 = 100.;

/// How much of what scrolls is over its top and under its end; `scrolled`
/// counts down from 0, as GPUI's, and `pad` is the room left empty at the
/// end.
fn hidden(scrolled: Pixels, most: Pixels, pad: Pixels) -> (Pixels, Pixels) {
    let none = kit::fixed(0.);
    ((-scrolled).max(none), (most + scrolled - pad).max(none))
}

/// Brings the row of the open place clear of the edges of `nav` when that
/// place opens or the height changes.
fn keep_open_row(nav_scroll: &ScrollHandle, open: Destination, row: &OpenRow, window: &Window) {
    let view = nav_scroll.bounds();
    let at = row.at.take();
    let now = Some((open, view.size.height));
    if row.kept.replace(now) == now {
        return;
    }
    let Some(at) = at else {
        return;
    };
    let edge = kit::scaled_px(NAV_FADE);
    let from = nav_scroll.offset();
    let down = if at.top() < view.top() + edge {
        view.top() + edge - at.top()
    } else if at.bottom() > view.bottom() - edge {
        view.bottom() - edge - at.bottom()
    } else {
        return;
    };
    let y = (from.y + down).clamp(-nav_scroll.max_offset().y, kit::fixed(0.));
    if y != from.y {
        nav_scroll.set_offset(gpui_kit::point(from.x, y));
        // A refresh asked for while a frame is drawn is dropped.
        window.on_next_frame(|window, _| window.refresh());
    }
}

/// `places`, the rows of `nav` that scroll, over `pad` left empty, on
/// `ground`: their edge fades, with a mark, where there are more than it
/// shows (#975).
pub(super) fn fading(
    places: impl IntoElement,
    nav: &Navigation,
    pad: f32,
    ground: gpui_kit::Hsla,
) -> Div {
    let scroll = nav.scroll.clone();
    let stops = nav.stops_in_order();
    let (open, row) = (nav.current, Rc::clone(&nav.open_row));
    // Laid out after the rows, it knows how they stand in this frame.
    let edges = gpui_kit::canvas(
        move |bounds, window, cx| {
            keep_open_row(&scroll, open, &row, window);
            let pad = kit::scaled_px(pad);
            let (over, under) = hidden(scroll.offset().y, scroll.max_offset().y, pad);
            // The row the keyboard is on may stand at the edge, and must be
            // seen: no mark over it.
            let by_key = kit::ring_shows() && stops.iter().any(|stop| stop.is_focused(window));
            let most = kit::scaled_px(NAV_FADE);
            let ink = look(cx).tokens.text2;
            [
                (over, 0., true, "nav-more-over", IconName::ChevronUp),
                (under, 180., false, "nav-more-under", IconName::ChevronDown),
            ]
            .into_iter()
            .filter(|(more, ..)| *more > kit::fixed(1.))
            .map(|(more, angle, first, name, mark)| {
                let height = more.min(most);
                let top = if first {
                    bounds.top()
                } else {
                    bounds.bottom() - height
                };
                let marked = height == most && !by_key;
                let mut edge = div()
                    .debug_selector(|| name.into())
                    .size_full()
                    .flex()
                    // Clear of the names, which start at the left.
                    .map(|edge| match bounds.size.width < kit::scaled_px(NAV_NAMED) {
                        true => edge.justify_center(),
                        // And of the counts, which end before the padding.
                        false => edge.justify_end().pr(kit::scaled(3.)),
                    })
                    .map(|edge| match first {
                        true => edge.items_start(),
                        false => edge.items_end(),
                    })
                    .bg(gpui_kit::linear_gradient(
                        angle,
                        gpui_kit::linear_color_stop(ground.opacity(0.), 0.),
                        gpui_kit::linear_color_stop(ground, 1.),
                    ))
                    .children(marked.then(|| {
                        div()
                            .debug_selector(|| format!("{name}-mark"))
                            .child(Icon::new(mark).size(kit::scaled(NAV_MORE)).text_color(ink))
                    }))
                    .into_any_element();
                edge.prepaint_as_root(
                    gpui_kit::point(bounds.left(), top),
                    gpui_kit::size(bounds.size.width, height).into(),
                    window,
                    cx,
                );
                edge
            })
            .collect::<Vec<_>>()
        },
        |_, edges, window, cx| {
            for mut edge in edges {
                edge.paint(window, cx);
            }
        },
    )
    .absolute()
    .inset_0();
    v_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .child(places)
        .child(edges)
}

/// Notes where the row it lies in is drawn.
fn noted(row: &Rc<OpenRow>) -> impl IntoElement {
    let row = Rc::clone(row);
    let note = gpui_kit::canvas(
        move |bounds, _, _| row.at.set(Some(bounds)),
        |_, (), _, _| {},
    );
    div()
        .absolute()
        .inset_0()
        .debug_selector(|| "nav-open-row".into())
        .child(note.size_full())
}

/// How a style draws a row of the navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavRows {
    /// Its icon before its name; the current place has the selection's
    /// tint.
    Icons,
    /// Its name alone; the current place is in the strong weight after a
    /// dot in the accent, and the pinned places are in the caption's
    /// size.
    Text,
}

/// [`nav_rows`] in a style's manner.
pub(super) fn nav_rows_as(
    nav: &Navigation,
    rail: bool,
    manner: NavRows,
    cx: &App,
) -> (Vec<AnyElement>, Vec<AnyElement>) {
    let texts = manner == NavRows::Text;
    // The pinned places of a navigation of text are in the caption's
    // size: set once the sections' rows are drawn.
    let small = std::cell::Cell::new(false);
    let look = look(cx);
    let t = look.tokens;
    let figures = cx.theme().mono_font_family.clone();
    let pick = nav.on_pick.clone();
    // What stands at a row's right, in the figures family: a count or the
    // month's spending, with `mark` before it. On the rail it goes in the
    // tooltip, with the row's name.
    let row = |item: &NavItem,
               selected: bool,
               tip: Option<SharedString>,
               mark: Option<AnyElement>,
               badge: Option<AnyElement>| {
        let place = item.place;
        let pick = Rc::clone(&pick);
        // A navigation of text keeps the icon for its rail alone; whole,
        // a row starts with the room of the current place's dot.
        let icon = if texts && !rail {
            div()
                .flex_none()
                .size(kit::scaled(NAV_DOT))
                .rounded_full()
                .when(selected, |dot| dot.bg(t.accent))
                .into_any_element()
        } else {
            Icon::new(icons::entry(item.home))
                .size(kit::scaled(NAV_ICON))
                .flex_none()
                .into_any_element()
        };
        let tip = tip.or_else(|| rail.then(|| item.label.clone()));
        let row = nav_row(
            ("nav", item.home as usize),
            selected,
            texts && !rail,
            small.get(),
            cx,
        )
        .when_some(nav.stop(item), |row, focus| {
            // Enter and Space click what has the focus.
            row.relative()
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, kit::group::press)
                .children(
                    tip.clone()
                        .filter(|_| rail)
                        .map(|name| kit::name_by_key(&focus, name, Side::Right)),
                )
                .child(kit::focus_ring_in(focus, t.focus, t.radius))
        });
        let row = if rail {
            row.relative()
                .justify_center()
                .child(icon)
                .children(badge.map(|badge| {
                    div()
                        .absolute()
                        .top(kit::scaled(2.))
                        .right(kit::scaled(2.))
                        .child(badge)
                }))
                .when_some(tip, |row, tip| row.tooltip(crate::kit::tip(tip)))
        } else {
            let trailing = trailing(item, nav).map(|text| {
                h_flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .children(mark)
                    .child(
                        div()
                            .text_caption()
                            .font_weight(FontWeight::NORMAL)
                            .font_family(figures.clone())
                            .when(!selected, |count| count.text_color(t.text2))
                            .child(text),
                    )
            });
            // The sidebar is as wide as its longest row needs
            // (`navigation_width`), so a name never wraps; should a font
            // the measure did not foresee run wider, it ends in "…"
            // rather than push the count out of the row.
            row.child(icon)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(item.label.clone()),
                )
                .children(trailing)
                .when_some(tip, |row, tip| row.tooltip(crate::kit::tip(tip)))
        };
        row.on_press(
            As::Tab { chosen: selected },
            item.label.clone(),
            move |_, window, cx| pick(place, window, cx),
        )
    };
    // "Ideas · Ideas waiting for you: 5", on the rail; the count's
    // meaning alone, beside the name.
    let count_tip = |item: &NavItem| {
        item.count_line.clone().map(|line| {
            if rail {
                SharedString::from(format!("{} · {line}", item.label))
            } else {
                line
            }
        })
    };

    let groups = nav.groups.iter().enumerate().map(|(ix, group)| {
        v_flex()
            .map(|column| {
                // The global library sits under a rule: its one entry
                // names it.
                if !rail && group.section != NavSection::Library {
                    column.child(
                        h_flex()
                            .h(t.row)
                            .px_2()
                            .text_caption()
                            .font_semibold()
                            .text_color(t.text2)
                            .whitespace_nowrap()
                            .child(group.label.to_uppercase()),
                    )
                } else if ix == 0 {
                    column.pt_2()
                } else {
                    column
                        .mt_2()
                        .pt_2()
                        .border_t(t.border_width)
                        .border_color(t.border)
                }
            })
            .children(group.places.iter().map(|item| {
                // An entry stands for every place under its tabs: a tour
                // names Themes or Accounts, and this is the way there.
                item.places.iter().fold(
                    row(item, item.holds(nav.current), count_tip(item), None, None)
                        .when(item.holds(nav.current), |row| {
                            row.relative().child(noted(&nav.open_row))
                        }),
                    |row, place| {
                        row.tour_anchor(
                            TourAnchor::NavPlace(*place),
                            Side::Right,
                            Some(&nav.scroll),
                        )
                    },
                )
            }))
            .tour_anchor(
                TourAnchor::NavGroup(group.section),
                Side::Right,
                Some(&nav.scroll),
            )
            .into_any_element()
    });
    let groups: Vec<AnyElement> = groups.collect();
    small.set(texts && !rail);

    let pinned = nav.pinned.iter().map(|item| match item.place {
        Destination::Jobs => {
            // On the rail the count sits over the icon, and the jobs as a
            // line ("2 jobs in progress") in the tooltip: the title bar
            // has no room for the line in a window that narrow.
            let badge = (rail && nav.jobs > 0).then(|| {
                div()
                    .px(kit::scaled(4.))
                    .min_w(kit::scaled(16.))
                    .text_center()
                    .rounded(t.radius)
                    .bg(t.sunken)
                    .border(t.border_width)
                    .border_color(t.border)
                    .text_caption()
                    .font_family(figures.clone())
                    .child(nav.jobs.to_string())
                    .into_any_element()
            });
            // The jobs line leaves the title bar by the window's class,
            // whatever the sidebar was asked to be: its words are here
            // whenever it is not there.
            let line_here = rail || !super::window_class(cx).navigation_whole();
            let tip = line_here
                .then(|| SharedString::from(format!("{} · {}", item.label, nav.jobs_line)));
            row(item, nav.jobs_open, tip, None, badge)
                .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
                .into_any_element()
        }
        Destination::Costs => {
            // "Costs · $48.85 · 106% of this month's budgets": the name
            // and the amount with it on the rail, the budgets alone
            // beside the row that shows the other two.
            let tip = if rail {
                Some(
                    [
                        Some(item.label.clone()),
                        nav.spent.clone(),
                        nav.budgets.as_ref().map(|budgets| budgets.line.clone()),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ")
                    .into(),
                )
            } else {
                nav.budgets.as_ref().map(|budgets| budgets.line.clone())
            };
            // A budget that warns or is reached says so beside the
            // amount, with a mark and not by color alone; how far the
            // budgets stand is in the tooltip, on the Overview and on
            // Costs.
            let mark = nav
                .budgets
                .as_ref()
                .and_then(|budgets| budgets.tone)
                .map(|tone| {
                    Icon::new(tone.icon())
                        .size(kit::scaled(BUDGET_MARK))
                        .text_color(tone.ink(cx))
                        .flex_none()
                        .into_any_element()
                });
            row(item, nav.current == Destination::Costs, tip, mark, None)
                .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
                .into_any_element()
        }
        _ => row(item, nav.current == item.place, None, None, None)
            .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
            .into_any_element(),
    });
    let pinned: Vec<AnyElement> = pinned.collect();
    (groups, pinned)
}

/// A row of the sidebar, as high as the density's row; the current place
/// has the selection's tint, its ink and the strong weight.
fn nav_row(
    id: impl Into<ElementId>,
    selected: bool,
    text: bool,
    small: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let t = look(cx).tokens;
    h_flex()
        .id(id)
        .h(t.row)
        .flex_none()
        .px_2()
        .gap_2()
        .rounded(t.radius)
        .cursor_pointer()
        .map(|row| {
            if small {
                row.text_caption()
            } else {
                row.text_body()
            }
        })
        .map(|row| {
            if selected && text {
                // In a navigation of text the place on screen is told by
                // weight and by the dot before it, never by a ground.
                row.text_color(t.text).font_semibold()
            } else if selected {
                // The place on screen is told by tint, ink and weight.
                row.bg(t.selected).text_color(t.accent_text).font_semibold()
            } else {
                row.text_color(t.text2)
                    .hover(|row| row.bg(t.hover).text_color(t.text))
            }
        })
}

/// What a style draws over a screen's body: the header and, for a video,
/// its stages.
pub(super) type Top = fn(Header, Option<Stages>, Fit, &App) -> Vec<AnyElement>;

/// A screen from its parts, its columns framed as `fit` says, under what
/// `top` draws.
pub(super) fn screen(parts: ScreenParts, fit: Fit, top: Top, cx: &App) -> AnyElement {
    let ScreenParts {
        mut header,
        room,
        stages,
        attention,
        toolbar,
        tools,
        notices,
        collection,
        inspector,
        mut content,
        fill,
        foot,
        aside,
        summary,
        mut under_summary,
        sections,
        scroll,
        dock: _,
        overlay: _,
    } = parts;
    let t = &look(cx).tokens;
    let floating = fit.frame == Frame::Floating;
    let gutter = kit::scaled(fit.frame.gutter());
    #[cfg(feature = "showcase")]
    {
        NOTICES.set(0.);
        BARS_END.set(0.);
        ATTENTION.set(0.);
        FIGURE_HELD.set(false);
        kit::toolbar_cut_reset();
    }
    // What the keys over the collection do is one more sentence of the
    // help menu.
    let mut collection = collection;
    if let Some(hint) = collection
        .as_mut()
        .and_then(|collection| collection.keys.as_mut())
        .and_then(|keys| keys.hint.take())
    {
        header.help.explain(hint.text, Some(hint.section));
    }
    let top = top(header, stages, fit, cx);
    let attention = attention_bar(attention, fit.frame, cx);
    // The figures as cards, the toolbar, then the sections as tabs over
    // the one shown.
    let mut lead: Vec<AnyElement> = Vec::new();
    // Beside a list a narrow window leaves less than two cards at their
    // usual padding, in a floating frame first (#974).
    let tight = fit.class == WindowClass::Narrow
        && collection
            .as_ref()
            .is_some_and(|collection| collection.kind == CollectionKind::List);
    if !summary.is_empty() {
        lead.push(
            kit::anchor_in(
                TourAnchor::Summary,
                figures(summary, tight, cx),
                scroll.as_ref(),
            )
            .into_any_element(),
        );
    }
    // In the scroll like the figures, so a tour scrolled down to the
    // inspector brings it back into view.
    // Over a collection with its inspector the toolbar is a bar of its
    // own, under the stage strip and out of the scroll.
    let barred = collection
        .as_ref()
        .map_or(inspector.is_some(), |collection| {
            collection.kind != CollectionKind::List
        });
    let mut toolbar = toolbar;
    let mut tools = tools;
    // Where the inspector lies over the collection, the toolbar opens it.
    if barred
        && fit.inspector_over()
        && !opens_in_place(collection.as_ref(), cx)
        && let Some(inspector) = inspector.as_ref().filter(|inspector| !inspector.under)
    {
        let named = inspector.opener.clone();
        let leads = inspector.decides;
        let (whole, short) = inspector_opener(named, leads, cx);
        match toolbar.take() {
            Some(given) if tools.is_none() => {
                toolbar = Some(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(given))
                        .child(short.unwrap_or(whole))
                        .into_any_element(),
                );
            }
            given => {
                toolbar = given;
                let tools = tools.get_or_insert_default();
                let at = tools.controls.len();
                tools.shorter.extend(short.map(|short| (at, short)));
                tools.controls.push(whole);
            }
        }
    }
    // A toolbar given as data is a line the kit fits to the bar's room.
    let bar = match tools {
        Some(tools) => {
            let height = kit::scaled_px(t.bars.toolbar);
            Some(toolbar_bar(
                kit::toolbar_line(tools, height).into_any_element(),
                true,
                fit.frame,
                cx,
            ))
        }
        None => toolbar
            .take_if(|_| barred)
            .map(|toolbar| toolbar_bar(toolbar, false, fit.frame, cx)),
    };
    lead.extend(toolbar.map(|toolbar| {
        kit::anchor_in(TourAnchor::Toolbar, toolbar, scroll.as_ref()).into_any_element()
    }));
    // A page of sections holds tables (Costs): they take the room a page
    // has, whatever the style's measure for text.
    let page_measure = if sections.is_some() {
        PAGE_WIDTH.max(fit.measure())
    } else {
        fit.measure()
    };
    let room = match room {
        PageRoom::Filled if fit.class.pages_fill() => room,
        _ if fit.large() => room,
        _ => PageRoom::Measured,
    };
    let filled = room == PageRoom::Filled;
    if let Some(sections) = sections {
        let (tabs, shown) = section_tabs(sections, cx);
        lead.push(tabs);
        content.extend(shown);
    }
    // Over a list's open item it has a place of its own, as wide as the
    // item; elsewhere it leads the content.
    let beside_list = collection.as_ref().is_some_and(|collection| {
        collection.kind == CollectionKind::List && collection.room != ListRoom::Page
    });
    if !beside_list {
        content.splice(0..0, under_summary.drain(..));
    }

    // In a narrow screen the aside goes under the content, in its column.
    let aside_width = fit.aside(filled);
    let (aside, aside_under) = if aside_width.is_none() && !aside.is_empty() {
        (Vec::new(), Some(aside_under(aside, fit.frame, cx)))
    } else {
        (aside, None)
    };
    let aside_width = aside_width.unwrap_or_default();

    let body = match collection {
        Some(collection)
            if collection.kind == CollectionKind::List && collection.room == ListRoom::Page =>
        {
            list_column(collection, fit, cx)
        }
        Some(collection) if collection.kind == CollectionKind::List => {
            // Beside a list of places, what the open one holds is the
            // screen's content, for a tour to light.
            let places = collection.room == ListRoom::Names;
            // A pinned bar stays under the item's column, out of its scroll.
            let mut inspector = inspector;
            let pinned = inspector
                .as_mut()
                .and_then(|inspector| inspector.pinned.take());
            let fill = inspector
                .as_mut()
                .and_then(|inspector| inspector.fill.take());
            let record = RecordRoom::of(fit, collection.room, inspector.as_ref(), room);
            let record_width = record.width(fit).map(kit::scaled);
            // What is said over a wide record is read at the measure.
            let said = |parts: Vec<AnyElement>| match record {
                RecordRoom::Measured => parts,
                _ if parts.is_empty() => parts,
                _ => vec![measured(fit).children(parts).into_any_element()],
            };
            // Of a page that fills, the figures and the toolbar fill too.
            let notices = noticed(notices, true);
            let over: Vec<AnyElement> = if filled {
                lead.into_iter()
                    .chain(said(notices.into_iter().collect()))
                    .collect()
            } else {
                said(lead.into_iter().chain(notices).collect())
            };
            let [first, last] = crate::tour::scrolls(scroll.as_ref());
            h_flex()
                .w_full()
                .flex_1()
                .min_h_0()
                .items_start()
                .child(list_column(collection, fit, cx))
                .child(
                    v_flex()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(
                            v_flex()
                                .id("screen-record")
                                .w_full()
                                .flex_1()
                                .min_h_0()
                                .scrolls_y()
                                .when(fill.is_some(), |record| record.still())
                                .when_some(scroll, |record, scroll| record.track_scroll(&scroll))
                                .when(room == PageRoom::Read, |record| record.items_center())
                                .child(first)
                                .child(
                                    v_flex()
                                        .when(room == PageRoom::Read, |record| record.w_full())
                                        .w_full()
                                        .when_some(record_width, |record, width| {
                                            record.max_w(width)
                                        })
                                        .p_6()
                                        // What fills ends where the header does.
                                        .when(record == RecordRoom::Filled, |record| {
                                            record.pr(kit::scaled(PAGE_PAD))
                                        })
                                        .gap_4()
                                        .when(fill.is_some(), |record| {
                                            record.flex_1().min_h_0().pb_0()
                                        })
                                        .children(over)
                                        .children(under_summary)
                                        .children(inspector.map(|inspector| {
                                            inspector_body(inspector, record, fit, cx)
                                        }))
                                        .children(content)
                                        .children(aside_under)
                                        .children(
                                            fill.map(|fill| div().flex_1().min_h_0().child(fill)),
                                        ),
                                )
                                .child(last),
                        )
                        .children(pinned.map(|pinned| {
                            // Docked, a bar under the record; floating,
                            // a card of its own over the ground.
                            let bar = if floating {
                                kit::floating(cx).mx(gutter).mb(gutter)
                            } else {
                                div()
                                    .bg(t.surface)
                                    .border_t(t.border_width)
                                    .border_color(t.border)
                            };
                            bar.flex_none().child(
                                div()
                                    .when_some(record_width, |bar, width| bar.max_w(width))
                                    .px_6()
                                    .py_3()
                                    .child(pinned),
                            )
                        }))
                        .map(|record| {
                            if places {
                                record.tour_anchor(TourAnchor::Content, Side::Left, None)
                            } else {
                                record
                            }
                        }),
                )
                .when(!aside.is_empty(), |row| {
                    row.child(
                        v_flex()
                            .id("screen-aside")
                            .w(kit::scaled(aside_width))
                            .h_full()
                            .flex_none()
                            .scrolls_y()
                            .p_4()
                            .gap_3()
                            .bg(t.surface)
                            .border_l(t.border_width)
                            .border_color(t.border)
                            .children(aside),
                    )
                })
                .into_any_element()
        }
        collection @ Some(_) => main_with_inspector(
            fit, bar, lead, notices, collection, content, None, inspector, scroll, cx,
        ),
        None if inspector.is_some() || fill.is_some() => main_with_inspector(
            fit, bar, lead, notices, None, content, fill, inspector, scroll, cx,
        ),
        None => {
            // What is read stands in the middle, with what is said over it
            // and beside it.
            let beside = if aside.is_empty() {
                0.
            } else {
                aside_width + ASIDE_GAP
            };
            let read = (room == PageRoom::Read).then(|| kit::scaled(page_measure + beside));
            let row = h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(
                    v_flex()
                        .debug_selector(|| "page-content".to_owned())
                        .flex_1()
                        .min_w_0()
                        .when(!filled, |column| column.max_w(kit::scaled(page_measure)))
                        .gap_4()
                        .children(content)
                        .children(aside_under),
                )
                .when(!aside.is_empty(), |row| {
                    row.child(
                        v_flex()
                            .debug_selector(|| "page-aside".to_owned())
                            .w(kit::scaled(aside_width))
                            .flex_none()
                            .gap_3()
                            .children(aside),
                    )
                });
            let page = v_flex()
                .id("screen-page")
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .when_some(scroll.clone(), |page, scroll| page.track_scroll(&scroll))
                .px(kit::scaled(PAGE_PAD))
                .pb_6()
                .pt(kit::scaled(page_top(bar.is_some(), fit.frame, cx)))
                .gap_4();
            // What a tour lights below the fold is scrolled into view.
            let [first, last] = crate::tour::scrolls(scroll.as_ref());
            let page = page.child(first);
            let page = match read {
                Some(width) => page.items_center().child(
                    v_flex()
                        .w_full()
                        .max_w(width)
                        .gap_4()
                        .children(lead)
                        .children(noticed(notices, true))
                        .child(row),
                ),
                None => page
                    .children(lead)
                    // A notice is read: its lines keep the measure.
                    .children(noticed(notices, true).map(|notices| {
                        v_flex()
                            .w_full()
                            .when(filled, |notices| notices.max_w(kit::scaled(fit.measure())))
                            .child(notices)
                    }))
                    .child(row),
            }
            .child(last)
            .tour_anchor(TourAnchor::Content, Side::Right, None);
            let foot = foot.map(|foot| {
                let measure = match read {
                    Some(width) => width,
                    None => kit::scaled(page_measure),
                };
                v_flex()
                    .debug_selector(|| "page-foot".to_owned())
                    .w_full()
                    .flex_none()
                    .px(kit::scaled(PAGE_PAD))
                    .py_2()
                    .border_t(t.border_width)
                    .border_color(t.border)
                    .when(read.is_some(), |bar| bar.items_center())
                    .child(div().w_full().max_w(measure).child(foot))
            });
            if bar.is_none() && foot.is_none() {
                page.into_any_element()
            } else {
                // The tabs of a stage stay over the page as it scrolls, and
                // its leading button under it.
                v_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .children(bar)
                    .child(page)
                    .children(foot)
                    .into_any_element()
            }
        }
    };

    v_flex()
        .size_full()
        .bg(t.app)
        .text_color(t.text)
        .children(top)
        .children(attention)
        .child(body)
        .into_any_element()
}

/// The header: one line, on the ground. A second one takes the screen's
/// controls where the title would be cut beside them (#940).
/// From its start the way here, the title and the facts, which give way
/// in that order; at its end, at the width they need, the screen's
/// controls, the help button, the *more* menu and the actions. The tab
/// row of a place with tabs goes under it, with the screen's controls at
/// its end.
pub(super) fn screen_header(header: Header, fit: Fit, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let Header {
        back,
        trail,
        title,
        facts,
        on_facts,
        help,
        more,
        controls,
        actions,
        tabs,
    } = header;
    // Under a header whose title is the entry's, the place's own
    // controls (a choice of kind) stand at the end of the tab row: beside
    // the entry's title they cut it (#639).
    let (controls, tabs) = match tabs {
        Some(mut tabs) => {
            tabs.end.extend(controls);
            (Vec::new(), Some(tabs))
        }
        None => (controls, None),
    };
    let height = kit::scaled_px(t.bars.header);
    // An action keeps its icon alone where the title needs the room: in a
    // narrow window beside the screen's own controls, and, on the line of a
    // video (whose facts follow its title), in any but a wide one.
    let compact = match super::window_class(cx) {
        WindowClass::Narrow => !controls.is_empty() || !facts.is_empty(),
        WindowClass::Medium => !facts.is_empty(),
        WindowClass::Wide | WindowClass::Large => false,
    };
    // Icons alone stand closer together where the title is short of room.
    let tight = compact && super::window_class(cx) == WindowClass::Narrow;
    let end = h_flex()
        .debug_selector(|| "header-end".into())
        .flex_none()
        .map(|end| if tight { end.gap_1() } else { end.gap_2() })
        .child(help_button(help, fit, cx))
        .children(more.map(kit::more_menu))
        .children(actions.iter().map(|action| {
            if compact {
                kit::action_icon(action, cx)
            } else {
                kit::action(action, cx).into_any_element()
            }
        }));
    let controls = (!controls.is_empty()).then(|| h_flex().flex_none().gap_2().children(controls));
    let row = h_flex()
        .flex_none()
        .w_full()
        .px(kit::scaled(PAGE_PAD))
        .overflow_hidden();
    let row = match controls {
        // A place's own title stays whole: its controls leave the line first.
        Some(controls) if back.is_none() && trail.is_empty() && facts.is_empty() => {
            row.child(kit::header_with_controls(
                height,
                title,
                controls.into_any_element(),
                end.into_any_element(),
            ))
        }
        controls => row
            .h(height)
            .gap_3()
            .child(kit::header_line(
                height,
                back,
                trail,
                title,
                facts,
                on_facts,
                super::facts_more(cx),
            ))
            .child(end_with(controls, end, tight)),
    }
    .tour_anchor(TourAnchor::Header, Side::Below, None);
    v_flex()
        .flex_none()
        .w_full()
        .child(row)
        .children(tabs.map(|tabs| {
            div()
                .px(kit::scaled(PAGE_PAD))
                .child(super::place_tabs(tabs, cx))
        }))
        .into_any_element()
}

/// A header's end: the screen's controls, then the rest of it.
fn end_with(controls: Option<gpui_kit::Div>, end: gpui_kit::Div, tight: bool) -> gpui_kit::Div {
    h_flex()
        .flex_none()
        .h_full()
        .map(|row| if tight { row.gap_1() } else { row.gap_2() })
        .children(controls)
        .child(end)
}

/// A video's stages as the kit's strip takes them: each with its name,
/// its fact, its state and, unless locked, what picking it does.
pub(super) fn strip_stages(stages: Stages) -> Vec<kit::StripStage> {
    let on_pick = stages.on_pick;
    let current = stages.current;
    stages
        .items
        .into_iter()
        .map(|item| {
            let stage = item.status.stage;
            let on_pick = Rc::clone(&on_pick);
            kit::StripStage {
                name: item.name,
                fact: item.note,
                state: item.status.state,
                unseen: item.unseen,
                unsaved: item.unsaved,
                current: stage == current,
                on_pick: (item.status.state != StageState::Locked).then(|| {
                    Rc::new(move |window: &mut Window, cx: &mut App| on_pick(stage, window, cx))
                        as Rc<dyn Fn(&mut Window, &mut App)>
                }),
            }
        })
        .collect()
}

/// The narrowest a part of the aside goes beside another under floating
/// content, in px at 100% interface size.
const ASIDE_PART: f32 = 240.;

/// The aside's parts under the content, in a narrow screen.
fn aside_under(aside: Vec<AnyElement>, frame: Frame, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    // Docked, a rule sets it apart from the content. Floating, its parts
    // are cards like the content's, side by side while they fit (#873).
    match frame {
        Frame::Docked => v_flex()
            .id("screen-aside")
            .gap_3()
            .pt_4()
            .border_t(t.border_width)
            .border_color(t.border)
            .children(aside)
            .into_any_element(),
        Frame::Floating => h_flex()
            .id("screen-aside")
            .flex_wrap()
            .items_start()
            .gap_3()
            .children(aside.into_iter().map(|part| {
                div()
                    .flex_1()
                    .flex_basis(kit::scaled(ASIDE_PART))
                    .min_w(kit::scaled(ASIDE_PART))
                    .child(part)
            }))
            .into_any_element(),
    }
}

/// The toolbar as a bar: a line as high as the style's toolbar, with a
/// hairline under it between docked panels. What a screen puts in it that needs more than the
/// line (an estimate under an action) makes it taller, never cut.
fn toolbar_bar(toolbar: AnyElement, line: bool, frame: Frame, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let bar = h_flex()
        .debug_selector(|| "toolbar-bar".into())
        .relative()
        .flex_none()
        .min_h(kit::scaled(t.bars.toolbar))
        .px(kit::scaled(PAGE_PAD))
        // A line is as high as the bar and never wraps.
        .when(!line, |bar| bar.py_1())
        .items_center()
        // On the ground of floating cards a bar has no rule under it.
        .when(frame == Frame::Docked, |bar| {
            bar.border_b(t.border_width).border_color(t.border)
        })
        .map(|bar| {
            if line {
                bar.child(toolbar)
            } else {
                bar.child(div().flex_1().min_w_0().child(toolbar))
            }
        })
        .tour_anchor(TourAnchor::Toolbar, Side::Below, None);
    bar_end(bar)
}

/// The most of the window's height the notices take when they are all
/// shown; the rest of them scrolls.
const ATTENTION_AT_MOST: f32 = 0.45;

/// What stands between a bar and the grid under it, in px at 100%.
const UNDER_BAR: f32 = 12.;

/// [`UNDER_BAR`] on the ground of floating cards in a [`SHORT_WINDOW`]:
/// the bars are higher there, and the scenes must still start high.
const UNDER_BAR_SHORT: f32 = 2.;

/// What stands over a page's first line. Under a bar it is less: the bar is
/// one more over the work, which must still start high in a
/// [`SHORT_WINDOW`] (#969). The first control keeps the room of its focus
/// ring.
fn page_top(barred: bool, frame: Frame, cx: &App) -> f32 {
    let short = crate::layout::room(cx).height < SHORT_WINDOW;
    match (barred, frame) {
        (false, _) => 16.,
        (true, _) if !short => UNDER_BAR,
        (true, Frame::Docked) => 8.,
        // The bars are higher over floating cards.
        (true, Frame::Floating) => 4.,
    }
}

/// A window less high than this, in px at 100%, is short: the one Bardo
/// opens in is not.
const SHORT_WINDOW: f32 = 780.;

/// The screen's notices as one line (#899), and under it, once opened,
/// every one of them whole.
fn attention_bar(attention: Attention, frame: Frame, cx: &App) -> Option<AnyElement> {
    let t = &look(cx).tokens;
    let words = crate::layout::bars(cx).attention;
    let about = attention.about.clone();
    let open = crate::layout::attention_open(&about, cx);
    let toggle: crate::parts::OnClick =
        std::rc::Rc::new(move |_, _, cx| crate::layout::toggle_attention(about.clone(), cx));
    let at_most = crate::layout::room(cx).height * ATTENTION_AT_MOST;
    let shown = kit::attention(attention, open, &words, toggle, cx)?;
    let floating = frame == Frame::Floating;
    let line = div()
        .debug_selector(|| "attention-line".into())
        .relative()
        .flex_none()
        .w_full()
        .px(kit::scaled(if floating { 14. } else { PAGE_PAD }))
        .bg(shown.ground)
        // The corners are the parts' own: a box does not clip to its.
        .when(floating && shown.all.is_none(), |bar| {
            bar.rounded(t.radius_lg)
        })
        .when(floating && shown.all.is_some(), |bar| {
            bar.rounded_t(t.radius_lg)
        })
        .when(!floating, |bar| {
            bar.border_b(t.border_width).border_color(t.border)
        })
        .child(shown.line);
    #[cfg(feature = "showcase")]
    let rule = if floating {
        gpui_kit::Pixels::ZERO
    } else {
        t.border_width
    };
    #[cfg(feature = "showcase")]
    let line = line.child(
        gpui_kit::canvas(
            // With its rule, which the box around it draws.
            move |bounds, _, _| ATTENTION.set(f32::from(bounds.size.height + rule)),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    );
    let all = shown.all.map(|all| {
        let scroll = crate::layout::attention_scroll(cx);
        let list = div()
            .id("attention-all")
            .debug_selector(|| "attention-all".into())
            .w_full()
            .max_h(gpui_kit::Pixels::from(at_most))
            .scrolls_y()
            .track_scroll(&scroll)
            .px(kit::scaled(if floating { 14. } else { PAGE_PAD }))
            .py_3()
            .child(all);
        div()
            .relative()
            .flex_none()
            .w_full()
            .bg(t.surface)
            .when(floating, |all| all.rounded_b(t.radius_lg))
            // Framed where the style's cards are.
            .when(floating && t.lines, |all| {
                all.border(t.border_width).border_color(t.frame)
            })
            .when(!floating, |all| {
                all.border_b(t.border_width).border_color(t.border)
            })
            .child(list)
            // Always there while there is more than the list shows.
            .child(kit::scroll_mark(&scroll))
    });
    let bar = v_flex().relative().flex_none();
    // On the ground of floating cards the line is one of them.
    let bar = if floating {
        bar.mx(kit::scaled(PAGE_PAD)).my_1()
    } else {
        bar.w_full()
    };
    Some(bar_end(bar.child(line).children(all)))
}

/// A bar that holds the screen's toolbar (it is `relative`), for the look
/// job's walk: where it ends is where the collection may start.
pub(super) fn bar_end(bar: impl ParentElement + IntoElement) -> AnyElement {
    #[cfg(feature = "showcase")]
    let bar = bar.child(
        gpui_kit::canvas(
            |bounds, _, _| BARS_END.set(f32::from(bounds.origin.y + bounds.size.height)),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    );
    bar.into_any_element()
}

/// Whether the picked item opens in the collection itself (a video's
/// scenes in the reading view), with no inspector beside it.
fn opens_in_place(collection: Option<&Collection>, cx: &App) -> bool {
    collection.is_some_and(|collection| collection.kind == CollectionKind::Grid)
        && super::scenes_form(cx).opens_in_place()
}

/// The toolbar's button that opens the inspector over the collection, and
/// puts it away again: by name, and as its icon for a bar too short for
/// the name.
///
/// Where it leads it keeps its name: an icon alone does not say what waits.
fn inspector_opener(
    name: Option<SharedString>,
    leads: bool,
    cx: &App,
) -> (AnyElement, Option<AnyElement>) {
    let name = name.unwrap_or_else(|| super::inspector_labels(cx).1);
    let closed = super::inspector_closed(cx);
    let press = move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
        if closed {
            super::open_inspector(cx);
        } else {
            super::close_inspector(cx);
        }
    };
    let icon = || {
        Icon::new(if closed {
            icons::Lucide::PanelRightOpen
        } else {
            icons::Lucide::PanelRightClose
        })
    };
    // One id for both forms, of which one shows: opened by its name, it is
    // then an icon, and the keyboard is still on it.
    let form = |button: kit::IconButton| {
        div()
            .debug_selector(|| "inspector-open".into())
            .child(button.on_click(press))
            .into_any_element()
    };
    let asked = kit::lead_if(leads, kit::Lead::Decision);
    let whole = form(kit::icon_button_named(
        "inspector-open",
        icon(),
        name.clone(),
        asked,
    ));
    if leads {
        return (whole, None);
    }
    let short = kit::icon_button("inspector-open", icon(), name, kit::Rank::Secondary);
    (whole, Some(form(short)))
}

/// The least height of what fills a page beside its inspector, in px at
/// 100%.
const FILL_LEAST: f32 = 320.;

/// The most of the window's height that least takes.
const FILL_SHARE: f32 = 0.5;

/// What the inspector holds, under what fills the page, in its column.
fn inspector_under(inspector: Inspector, scroll: Option<&ScrollHandle>, cx: &App) -> AnyElement {
    kit::reading_column()
        .debug_selector(|| "inspector-under".to_owned())
        .gap_3()
        .children(
            inspector
                .heading
                .map(|heading| kit::inspector_heading(heading, cx)),
        )
        .children(inspector.title)
        .children(inspector.body)
        .children(
            inspector
                .sections
                .into_iter()
                .enumerate()
                .map(|(ix, section)| kit::inspector_section(section, ix, scroll, cx)),
        )
        .children(inspector.footer)
        .into_any_element()
}

/// The main column, with the inspector on the right when there is one.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of a screen, each placed once"
)]
fn main_with_inspector(
    fit: Fit,
    bar: Option<AnyElement>,
    lead: Vec<AnyElement>,
    notices: Vec<AnyElement>,
    collection: Option<Collection>,
    content: Vec<AnyElement>,
    fill: Option<AnyElement>,
    inspector: Option<Inspector>,
    scroll: Option<ScrollHandle>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let floating = fit.frame == Frame::Floating;
    let gutter = kit::scaled(fit.frame.gutter());
    let (inspector, under) = match inspector {
        Some(inspector) if inspector.under && fit.inspector_over() => {
            (None, Some(inspector_under(inspector, scroll.as_ref(), cx)))
        }
        inspector => (inspector, None),
    };
    let fill = fill.map(|fill| {
        let room = v_flex()
            .debug_selector(|| "screen-fill".to_owned())
            .w_full();
        if under.is_some() {
            // The page scrolls: it is as high as it says.
            return room.flex_none().child(fill);
        }
        // As high as what is left, and never so low that it cannot be read:
        // then the page scrolls.
        let least = FILL_LEAST.min(crate::layout::room(cx).height * FILL_SHARE);
        room.flex_1().min_h(kit::scaled(least)).child(fill)
    });
    // A video's scenes as a table: what leads the stage keeps to the top
    // (and scrolls by itself when it is tall), the rows scroll under their
    // column names, and the inspector stays beside them.
    let table = collection
        .as_ref()
        .is_some_and(|collection| collection.kind == CollectionKind::Grid)
        && super::scenes_form(cx) == ScenesForm::Table;
    // As the reading view: the picked scene opens in the list and holds
    // what the inspector holds, so no inspector shows beside it.
    let reading = opens_in_place(collection.as_ref(), cx);
    let mut inspector = inspector;
    let lead_at_most = match &collection {
        Some(collection) if collection.asked => TABLE_QUESTION_AT_MOST,
        _ => TABLE_LEAD_AT_MOST,
    };
    // A docked bar has a rule under it, where a table starts; with none,
    // a table's card stands clear of the bar as a grid does.
    let short = crate::layout::room(cx).height < SHORT_WINDOW;
    let under_bar =
        (floating && bar.is_some()).then_some(if short { UNDER_BAR_SHORT } else { UNDER_BAR });
    let main = match collection {
        Some(collection) if reading => {
            let led = !lead.is_empty() || !notices.is_empty();
            let open = inspector.take();
            #[cfg(feature = "showcase")]
            BEFORE_COLLECTION.set(under_bar.unwrap_or(0.));
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .children(bar)
                .when(led, |main| {
                    main.child(
                        v_flex()
                            .id("screen-lead")
                            .w_full()
                            .flex_shrink(1.)
                            .max_h(relative(lead_at_most))
                            .scrolls_y()
                            .when_some(scroll, |lead, scroll| lead.track_scroll(&scroll))
                            .px(kit::scaled(PAGE_PAD))
                            .py_3()
                            .gap_2()
                            .child(
                                v_flex()
                                    .when(fit.reading().is_none(), |lead| {
                                        lead.max_w(kit::scaled(scenes::READING_WIDTH))
                                    })
                                    .gap_2()
                                    .children(lead)
                                    .children(noticed(notices, false).map(|notices| {
                                        v_flex()
                                            .max_w(kit::scaled(scenes::READING_WIDTH))
                                            .child(notices)
                                    })),
                            ),
                    )
                })
                .child(if floating {
                    // The rows in a card of their own over the ground.
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .pl(kit::scaled(fit.frame.start()))
                        .pr(gutter)
                        .pb(gutter)
                        .pt(kit::scaled(under_bar.unwrap_or(0.)))
                        .child(
                            kit::floating(cx)
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_hidden()
                                .child(scenes::reading(
                                    collection,
                                    open,
                                    content,
                                    fit.reading(),
                                    cx,
                                )),
                        )
                        .into_any_element()
                } else {
                    scenes::reading(collection, open, content, fit.reading(), cx)
                })
        }
        Some(collection) if table => {
            let led = !lead.is_empty() || !notices.is_empty();
            let width = fit.main(inspector.is_some());
            #[cfg(feature = "showcase")]
            BEFORE_COLLECTION.set(under_bar.unwrap_or(0.));
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .children(bar)
                .when(led, |main| {
                    main.child(
                        v_flex()
                            .id("screen-lead")
                            .w_full()
                            .flex_shrink(1.)
                            .max_h(relative(lead_at_most))
                            .scrolls_y()
                            .when_some(scroll, |lead, scroll| lead.track_scroll(&scroll))
                            .px(kit::scaled(PAGE_PAD))
                            .py_3()
                            .gap_2()
                            .when(!floating, |lead| {
                                lead.border_b(t.border_width).border_color(t.border)
                            })
                            .children(lead)
                            .children(noticed(notices, false)),
                    )
                })
                .child(if floating {
                    // The rows in a card of their own over the ground.
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .pl(kit::scaled(fit.frame.start()))
                        .pr(gutter)
                        .pb(gutter)
                        .pt(kit::scaled(under_bar.unwrap_or(0.)))
                        .child(
                            kit::floating(cx)
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_hidden()
                                .child(scenes::table(collection, content, width, cx)),
                        )
                        .into_any_element()
                } else {
                    scenes::table(collection, content, width, cx)
                })
        }
        collection => {
            let items = collection
                .map(|collection| collection_body(collection, fit, inspector.is_some(), cx));
            #[cfg(feature = "showcase")]
            BEFORE_COLLECTION.set(under_bar.unwrap_or(UNDER_BAR));
            let [first, last] = crate::tour::scrolls(scroll.as_ref());
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .children(bar)
                .child(
                    v_flex()
                        .id("screen-main-scroll")
                        .w_full()
                        .flex_1()
                        .min_h_0()
                        .scrolls_y()
                        .when_some(scroll, |main, scroll| main.track_scroll(&scroll))
                        .px(kit::scaled(PAGE_PAD))
                        .pb_4()
                        .pt(kit::scaled(under_bar.unwrap_or(UNDER_BAR)))
                        .gap_3()
                        .child(first)
                        .children(lead)
                        .children(noticed(notices, false))
                        .children(items)
                        .children(content)
                        .children(fill)
                        .children(under)
                        .child(last),
                )
        }
    };
    // In a narrow window the inspector lies over the collection's right
    // side, put away until its button in the toolbar opens it or an item is
    // picked; its own button or Esc puts it away again.
    let over = fit.inspector_over() && inspector.is_some();
    if !over {
        return h_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_start()
            .child(main)
            .children(inspector.map(|inspector| inspector_column(inspector, fit, false, cx)))
            .into_any_element();
    }
    let closed = super::inspector_closed(cx);
    // Pressed while a pointer holds it, the inspector stays as it is held.
    let main = main.capture_any_mouse_down(move |_, _, cx| super::settle_inspector(!closed, cx));
    div()
        .id("screen-body")
        .relative()
        .flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .when(!closed, |body| {
            body.on_key_down(|event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.as_str() == "escape"
                    && !event.keystroke.modifiers.modified()
                    && super::close_inspector(cx)
                {
                    cx.stop_propagation();
                }
            })
        })
        .child(main)
        .children(
            inspector
                .filter(|_| !closed)
                .map(|inspector| inspector_column(inspector, fit, true, cx)),
        )
        .into_any_element()
}

/// The inspector in its column (a docked panel with a hairline at its
/// left, or a floating card), beside the collection, or over its right side (`over`) with the
/// button that puts it away.
fn inspector_column(inspector: Inspector, fit: Fit, over: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let footer = inspector.footer;
    let scroll = inspector.scroll;
    let sections: Vec<AnyElement> = inspector
        .sections
        .into_iter()
        .enumerate()
        .map(|(ix, section)| kit::inspector_section(section, ix, scroll.as_ref(), cx))
        .collect();
    let close = over.then(|| {
        h_flex().flex_none().justify_end().px_2().pt_2().child(
            kit::icon_button(
                "inspector-close",
                Icon::new(icons::Lucide::PanelRightClose),
                super::inspector_labels(cx).0,
                kit::Rank::Quiet,
            )
            .on_click(|_, _, cx| {
                super::close_inspector(cx);
            }),
        )
    });
    let [first, last] = crate::tour::scrolls(scroll.as_ref());
    let floating = fit.frame == Frame::Floating;
    let gutter = kit::scaled(fit.frame.gutter());
    let column = if floating {
        kit::floating(cx).overflow_hidden()
    } else {
        v_flex()
            .bg(t.surface)
            .border_l(t.border_width)
            .border_color(t.border)
    };
    let column = column
        .w(kit::scaled(fit.inspector()))
        .h_full()
        .flex_none()
        // Over the collection it is an overlay's shadow that sets it
        // apart; it takes the clicks that land on it.
        .when(over, |column| {
            column
                .debug_selector(|| "inspector-over".into())
                .occlude()
                .shadow(kit::overlay_shadow())
                .capture_any_mouse_down(|_, _, cx| super::settle_inspector(true, cx))
        })
        .children(close)
        .child(
            v_flex()
                .id("inspector")
                .w_full()
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .when_some(scroll.clone(), |inspector, scroll| {
                    inspector.track_scroll(&scroll)
                })
                .p_4()
                // Under its close button: room for the ring of what leads.
                .when(over, |inspector| inspector.pt_1())
                .gap_3()
                .child(first)
                .children(
                    inspector
                        .heading
                        .map(|heading| kit::inspector_heading(heading, cx)),
                )
                .children(inspector.title)
                // Beside a collection the column is too narrow for two.
                .children(
                    inspector
                        .form
                        .map(|form| kit::form(form, 1, scroll.as_ref(), cx)),
                )
                .children(inspector.body)
                // Sections stand farther apart than what one holds.
                .children(
                    (!sections.is_empty())
                        .then(|| v_flex().w_full().flex_none().gap_4().children(sections)),
                )
                .child(last),
        )
        .children(footer.map(|footer| {
            div()
                .flex_none()
                .px_4()
                .py_2()
                .border_t(t.border_width)
                .border_color(t.border)
                .child(footer)
        }))
        .children(inspector.pinned.map(|pinned| {
            div()
                .flex_none()
                .px_4()
                .py_2()
                .border_t(t.border_width)
                .border_color(t.border)
                .child(pinned)
        }))
        .tour_anchor(TourAnchor::Inspector, Side::Left, None)
        .into_any_element();
    // Docked, the column is the window's edge; floating, a card with the
    // ground around it.
    match (floating, over) {
        (false, false) => column,
        (false, true) => {
            let panel = div().absolute().top_0().right_0().h_full().child(column);
            kit::lies_over("inspector-lies", panel).into_any_element()
        }
        (true, false) => div()
            .flex_none()
            .h_full()
            .pr(gutter)
            .pb(gutter)
            .child(column)
            .into_any_element(),
        (true, true) => {
            let panel = div()
                .absolute()
                .top_0()
                .right_0()
                .h_full()
                .pr(gutter)
                .pb(gutter)
                .child(column);
            kit::lies_over("inspector-lies", panel).into_any_element()
        }
    }
}

fn inspector_body(inspector: Inspector, room: RecordRoom, fit: Fit, cx: &App) -> AnyElement {
    let Inspector {
        title,
        body,
        footer,
        scroll,
        pinned,
        heading,
        sections,
        mut form,
        mut leads,
        fill: _,
        second,
        wide,
        under: _,
        opener: _,
        decides: _,
    } = inspector;
    let scroll = scroll.as_ref();
    let heading = heading.map(|heading| kit::inspector_heading(heading, cx));
    let sections = sections
        .into_iter()
        .enumerate()
        .map(|(ix, section)| kit::inspector_section(section, ix, scroll, cx));
    let whole = v_flex().w_full().gap_4().children(heading).children(title);
    let columns = |width| bardo_app::form_columns(width);
    if !matches!((room, second), (RecordRoom::Columns(_), Some(_)))
        && let Some(form) = form.as_mut()
    {
        form.notices.append(&mut leads);
    }
    match (room, second) {
        (RecordRoom::Columns(width), Some(second)) => {
            let columns = columns(width);
            let Form {
                heading,
                notices,
                mut groups,
            } = form.unwrap_or_default();
            // The body comes after the groups, in the second column.
            let from = second.min(groups.len());
            let others = groups.split_off(from);
            let column = |groups, from, said: Vec<AnyElement>| {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .children(said)
                    .children(kit::form_groups(groups, from, columns, scroll, cx))
            };
            whole
                .children(heading.map(|heading| kit::form_heading(heading, scroll, cx)))
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap(kit::scaled(RECORD_GAP))
                        .child(column(groups, 0, notices).debug_selector(|| "record-first".into()))
                        .child(
                            column(others, from, leads)
                                .children(body)
                                .children(sections)
                                .children(footer)
                                .debug_selector(|| "record-second".into()),
                        ),
                )
                .children(wide)
                .children(pinned)
        }
        (RecordRoom::Filled, _) => whole
            .children({
                let read: Vec<AnyElement> = form
                    .map(|form| {
                        kit::form(form, columns(fit.record()), scroll, cx).into_any_element()
                    })
                    .into_iter()
                    .chain(body)
                    .chain(sections.map(IntoElement::into_any_element))
                    .chain(footer)
                    .collect();
                (!read.is_empty()).then(|| measured(fit).children(read))
            })
            .children(wide)
            .children(pinned),
        _ => whole
            .children(form.map(|form| kit::form(form, columns(fit.record()), scroll, cx)))
            .children(body)
            .children(sections)
            .children(footer)
            .children(wide)
            .children(pinned),
    }
    .tour_anchor(TourAnchor::Inspector, Side::Below, scroll)
    .into_any_element()
}

/// How the open item of a list takes the room beside the list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RecordRoom {
    /// One column, no wider than the measure.
    Measured,
    /// Two columns, each this wide in px at 100%.
    Columns(f32),
    /// All of it: the page fills the window, or the item holds a
    /// collection.
    Filled,
}

impl RecordRoom {
    fn of(fit: Fit, list: ListRoom, inspector: Option<&Inspector>, room: PageRoom) -> Self {
        if room == PageRoom::Filled {
            return Self::Filled;
        }
        if !fit.large() {
            return Self::Measured;
        }
        if inspector.is_some_and(|inspector| !inspector.wide.is_empty()) {
            return Self::Filled;
        }
        let split = room == PageRoom::Split
            || inspector.is_some_and(|inspector| inspector.second.is_some());
        match fit.record_columns(fit.list_of(list)).filter(|_| split) {
            Some(column) => Self::Columns(column),
            None => Self::Measured,
        }
    }

    /// The most the record takes with its padding, in px at 100%.
    fn width(self, fit: Fit) -> Option<f32> {
        match self {
            Self::Measured => Some(fit.measure()),
            Self::Columns(column) => Some(2. * (column + RECORD_PAD) + RECORD_GAP),
            Self::Filled => None,
        }
    }
}

/// A column no wider than a record alone: what a wider one holds to read.
fn measured(fit: Fit) -> Div {
    v_flex()
        .w_full()
        .max_w(kit::scaled(fit.measure() - 2. * RECORD_PAD))
        .gap_4()
}

/// Cards that share the width of their rows, none narrower than `least`
/// (px at 100%): no row ends in a dead column, and a last row with fewer
/// cards keeps them as wide as the rows over it (#640, #901).
pub(super) fn card_grid(
    cards: impl IntoIterator<Item = impl Styled + IntoElement>,
    least: f32,
) -> Div {
    let least = kit::scaled(least);
    h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap_x_3()
        // Each in a place of its own: a card's padding would count as
        // width of its own, and the last row's would be wider.
        .children(cards.into_iter().map(|card| {
            v_flex()
                .flex_1()
                .min_w(least)
                .mb_3()
                .child(card.w_full().flex_1())
        }))
        // A last row with fewer cards would share its width among them:
        // empty places, no higher than nothing, take the rest of it.
        .children((0..PLACES).map(|_| div().flex_1().min_w(least).h(px(0.))))
}

/// The room a video's card keeps on each side of its picture, in px at
/// 100% interface size: its padding (`p_2`).
const CARD_PAD: f32 = 8.;

/// A list of videos as cards, each led by its picture, then its title,
/// its facts, its stages and its next step: Palco's list in any window,
/// every style's in one from 1600 px (#901). The whole card opens the
/// video.
pub(super) fn video_cards(table: VideoTable, least: f32, cx: &App) -> AnyElement {
    let cards = card_grid(
        (table.tiles.into_iter()).map(|tile| video_card(tile, table.steady, cx)),
        least,
    )
    .id(table.id);
    kit::grouped(kit::Ways::Both, cards)
}

/// `steady` as in [`VideoTable::steady`].
fn video_card(tile: VideoTile, steady: bool, cx: &App) -> kit::Press {
    let t = &look(cx).tokens;
    let keeps = tile.keeps_room(steady);
    let on_click = tile.on_click.clone();
    let facts = video_facts(&tile, || div().text_caption().text_color(t.text2));
    let stands = video_stands_of(&tile.state, &tile.since);
    let named = !(tile.facts.is_empty() && tile.chips.is_empty());
    let name = tile.id.to_string();
    kit::press_on(kit::card(cx), tile.id, tile.title.clone())
        .debug_selector(move || name)
        .p(kit::scaled(CARD_PAD))
        .gap_2()
        .cursor_pointer()
        .hover(|card| card.bg(t.hover))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(kit::picture_wide(&tile.miniature, cx))
        .child(
            v_flex()
                .w_full()
                .min_w_0()
                .flex_1()
                .px_1()
                .pb_1()
                .gap_1()
                .child(
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_body()
                        .font_semibold()
                        .child(tile.title),
                )
                // The marks (Ad, Concept) share the facts' line, so the
                // cards of a row keep their lines level (#698). With one
                // channel picked, a published video has neither.
                .when(named, |card| {
                    card.child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().min_w_0().child(facts))
                            .children(
                                tile.chips
                                    .into_iter()
                                    .map(|chip| div().flex_none().child(chip)),
                            ),
                    )
                })
                .when(keeps, |card| {
                    card.child(kit::stages_kept(tile.stages.as_ref(), cx))
                        .children(kept_standing(stands.clone(), tile.waiting.clone(), 2, cx))
                })
                .children(
                    (tile.stages.as_ref())
                        .filter(|_| !keeps)
                        .map(|stages| kit::stage_segments(stages, false, cx)),
                )
                // A posted video's day goes under *Posted* where the line
                // does not hold both: never a stump of a date.
                .children(stands.filter(|_| !keeps).map(|stands| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(kit::dotted(stands))
                }))
                .children(tile.waiting.filter(|_| !keeps).map(|waiting| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(waiting)
                }))
                // At the card's foot: the actions of a row of cards stand
                // on one line, however much each card says above.
                .children(tile.next.map(|action| {
                    h_flex().mt_auto().pt_1().w_full().child(if keeps {
                        kit::action_kept(&action, cx)
                    } else {
                        kit::action_at_start(&action, cx)
                    })
                })),
        )
}

/// What is said of a video on `lines` lines of caption, whose room stays
/// whatever they hold, or while nothing is read yet (#1058).
pub(in crate::layout) fn kept_line(text: Option<SharedString>, lines: usize, cx: &App) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex_none()
        .h(kit::caption_lines(lines))
        .overflow_hidden()
        .relative()
        .text_caption()
        .text_color(look(cx).tokens.text2)
        .children(
            text.clone()
                .map(|text| div().line_clamp(lines).text_ellipsis().child(text)),
        )
        .children(text.map(|text| kit::whole_when_cut(text.clone(), text)))
}

/// Where a video stands, on one line, and its next step under it, on
/// `step_lines`. One with no state to say (it waits for its post) has its
/// step on all those lines, from the first: the room is the same.
pub(in crate::layout) fn kept_standing(
    state: Option<SharedString>,
    step: Option<SharedString>,
    step_lines: usize,
    cx: &App,
) -> [Div; 2] {
    let state = state.filter(|state| !state.is_empty());
    if state.is_none() && step.is_some() {
        // Over the same two rooms, so that they round to the same pixels.
        let over = kept_line(step, step_lines + 1, cx)
            .absolute()
            .top_0()
            .left_0()
            .debug_selector(|| "kept-step".into());
        let state = div().w_full().flex_none().relative();
        return [
            state.child(kept_line(None, 1, cx)).child(over),
            kept_line(None, step_lines, cx),
        ];
    }
    [
        kept_line(state, 1, cx).debug_selector(|| "kept-state".into()),
        kept_line(step, step_lines, cx).debug_selector(|| "kept-step".into()),
    ]
}

/// The narrowest a published video's card is, in px at 100%: it is looked
/// back at, not worked on, so more of them share a row.
const PUBLISHED_LEAST: f32 = 200.;

pub(super) fn published_videos(id: ElementId, videos: Vec<VideoTile>, cx: &App) -> AnyElement {
    let cards = card_grid(
        videos.into_iter().map(|tile| video_card(tile, false, cx)),
        PUBLISHED_LEAST,
    )
    .id(id);
    kit::grouped(kit::Ways::Both, cards)
}

/// How many cards a row of the widest window holds, less the one that is
/// always there: the empty places that end a last row.
const PLACES: usize = 32;

/// A list as it was last drawn.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) items: usize,
    pub(crate) open: Option<usize>,
    /// The one that wears the ring while the list has the keyboard.
    pub(crate) ringed: Option<usize>,
    pub(crate) focus: Option<gpui_kit::FocusHandle>,
}

#[cfg(test)]
thread_local! {
    static LISTED: std::cell::RefCell<Option<Listed>> = const { std::cell::RefCell::new(None) };
}

/// The list drawn last.
#[cfg(test)]
pub(crate) fn listed() -> Option<Listed> {
    LISTED.with_borrow(Clone::clone)
}

/// More than what a list has over its first item, in px at 100% interface
/// size.
const LIST_TOP: f32 = 24.;

/// A list of records in a column of its own, beside the open one.
fn list_column(collection: Collection, fit: Fit, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let empty = collection.is_empty();
    let keys = collection.keys.as_ref();
    let scroll = keys.and_then(|keys| keys.scroll.clone());
    let focus = keys.map(|keys| keys.focus.clone());
    let ringed = keys
        .and_then(|keys| keys.ringed)
        .or_else(|| collection.tiles.iter().position(|tile| tile.selected));
    #[cfg(test)]
    LISTED.set(Some(Listed {
        id: collection.id.to_string(),
        items: collection.tiles.len(),
        open: collection.tiles.iter().position(|tile| tile.selected),
        ringed,
        focus: focus.clone(),
    }));
    let open = collection.tiles.iter().position(|tile| tile.selected);
    let list = collection.id.clone();
    let ring = |ix: usize, above: Option<kit::Above>| {
        let shows = (open == Some(ix))
            .then(|| kit::open_in_view(list.clone(), ix, above.clone()).into_any_element());
        let ring = focus
            .clone()
            .filter(|_| ringed == Some(ix))
            .map(|focus| match above {
                Some(above) => {
                    kit::focus_ring_under(focus, t.focus, t.radius, above).into_any_element()
                }
                None => kit::focus_ring_in(focus, t.focus, t.radius).into_any_element(),
            });
        (shows.is_some() || ring.is_some()).then(|| {
            div()
                .absolute()
                .inset_0()
                .when(shows.is_some(), |over| {
                    over.debug_selector(|| "list-open-row".into())
                })
                .children(shows)
                .children(ring)
                .into_any_element()
        })
    };
    // Where an item has a picture, every row keeps the picture's slot,
    // so the names line up.
    let pictured =
        collection.pictured || collection.tiles.iter().any(|tile| tile.picture.is_some());
    // Beside the page's edge, a row's card starts at it (#867); inside a
    // floating card, the card does.
    let floating = fit.frame == Frame::Floating;
    let whole = collection.room == ListRoom::Page;
    let start = kit::scaled(PAGE_PAD);
    // Places are read as the navigation is: row under row.
    let places = matches!(collection.room, ListRoom::Names | ListRoom::Page);
    let mut first = true;
    let cards = collection.room == ListRoom::Cards && fit.card_list().is_some();
    let (tiles, listed) = if cards {
        (collection.tiles, Vec::new())
    } else {
        (Vec::new(), collection.tiles)
    };
    let from_the_top = || kit::Above::with_lead(kit::scaled_px(LIST_TOP));
    let grid = (!tiles.is_empty()).then(|| {
        card_grid(
            (tiles.into_iter().enumerate()).map(|(ix, tile)| {
                let above = (ix == 0).then(from_the_top);
                tile_card(tile, ring(ix, above), cx)
            }),
            LIST_CARD_LEAST,
        )
    });
    let rows = listed.into_iter().enumerate().flat_map(|(ix, mut tile)| {
        let top = std::mem::take(&mut first) && places;
        // The first of a group shows with the group's name, and the first of
        // the list from the very top.
        let above = match ix {
            0 => from_the_top(),
            _ => kit::Above::default(),
        };
        let mark = above.mark();
        let grouped = tile.group.is_some();
        let heading = tile.group.take().map(|group| {
            div()
                .debug_selector(|| format!("list-group-{ix}"))
                .relative()
                .child(mark)
                .when(floating, |heading| heading.px_2())
                .map(|heading| if top { heading.pt_1() } else { heading.pt_3() })
                .pb_1()
                .text_caption()
                .font_semibold()
                .text_color(t.text2)
                .child(group.to_uppercase())
                .into_any_element()
        });
        heading.into_iter().chain(std::iter::once({
            let ring = ring(ix, (grouped || ix == 0).then_some(above));
            row(tile, ring, pictured, cx)
        }))
    });
    let gutter = kit::scaled(fit.frame.gutter());
    let mut keys = collection.keys;
    if let Some(keys) = &mut keys {
        keys.across = cards;
    }
    let column = if floating {
        kit::floating(cx).overflow_hidden()
    } else {
        // Alone on the page, the list has nothing to be parted from.
        v_flex().bg(t.surface).when(!whole, |column| {
            column.border_r(t.border_width).border_color(t.border)
        })
    };
    let width = fit.list_of(collection.room);
    let column = column
        .h_full()
        .map(|column| {
            if whole {
                // Under the header, so less than the whole height: its
                // last rows stay in the window.
                column.w_full().min_h_0()
            } else {
                column.w(kit::scaled(width)).flex_none()
            }
        })
        .when(!collection.controls.is_empty(), |column| {
            column.child(
                h_flex()
                    .p_3()
                    .when(!floating, |controls| controls.pl(start))
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .children(collection.controls),
            )
        })
        .child(
            crate::parts::take_keys(v_flex().id(collection.id), keys)
                .debug_selector(|| "list-view".into())
                .w_full()
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .when_some(scroll, |list, scroll| list.track_scroll(&scroll))
                .p_2()
                .when(!floating, |list| list.pl(start))
                .when(places, |list| list.pt_0())
                .when(!places, |list| list.gap_1())
                .when(empty, |list| {
                    list.child(
                        div()
                            .py_1()
                            .when(floating, |empty| empty.px_1())
                            .children(collection.empty),
                    )
                })
                .children(rows)
                .children(grid)
                .children(collection.cards),
        )
        .tour_anchor(TourAnchor::Collection, Side::Right, None)
        .into_any_element();
    if floating {
        div()
            .h_full()
            .map(|around| {
                if whole {
                    (around.w_full().min_h_0()).pr(kit::scaled(fit.frame.start()))
                } else {
                    around.flex_none()
                }
            })
            .pl(kit::scaled(fit.frame.start()))
            .pb(gutter)
            .child(column)
            .into_any_element()
    } else {
        column
    }
}

/// What the navigation's widest row needs, in px at 100% interface
/// size: its padding on each side, its icon, the gap, and what follows.
pub(super) fn nav_row_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
    2. * NAV_ROW_PAD + NAV_ICON + NAV_GAP + widest_nav_row(nav, NAV_GAP, window, cx)
}

/// [`nav_row_width`] for a navigation of text ([`NavRows::Text`]): the
/// dot's room in place of the icon's.
pub(super) fn nav_text_row_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
    2. * NAV_ROW_PAD + NAV_DOT + NAV_GAP + widest_nav_row(nav, NAV_GAP, window, cx)
}

/// What the widest row of the navigation needs after its icon, in px at
/// 100% interface size, with `gap` between a row's parts. Every row is
/// measured as it is drawn at its widest: its label in the strong weight
/// (the current place's), what stands at its right in the figures
/// family, and Costs with the mark of a budget that warns.
fn widest_nav_row(nav: &Navigation, gap: f32, window: &Window, cx: &App) -> f32 {
    let t = look(cx).tokens;
    let theme = cx.theme();
    let width = |text: &SharedString, family: &SharedString, weight, size: Rems| -> f32 {
        if text.is_empty() {
            return 0.;
        }
        let run = TextRun {
            len: text.len(),
            font: Font {
                family: family.clone(),
                features: FontFeatures::default(),
                fallbacks: None,
                weight,
                style: FontStyle::Normal,
            },
            color: t.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        // At 100% interface size, as the width it gives is.
        let size = Pixels::from(size.0 * bardo_app::REM);
        let line = window
            .text_system()
            .shape_line(text.clone(), size, &[run], None);
        f32::from(line.width).ceil()
    };
    nav.groups
        .iter()
        .flat_map(|group| group.places.iter())
        .chain(nav.pinned.iter())
        .map(|item| {
            let label = width(
                &item.label,
                &theme.font_family,
                FontWeight::SEMIBOLD,
                t.body,
            );
            let trailing = trailing(item, nav).map_or(0., |text| {
                gap + width(
                    &text,
                    &theme.mono_font_family,
                    FontWeight::NORMAL,
                    t.caption,
                )
            });
            // Room for the mark of a budget that warns, whether or not
            // one does now: the navigation never changes width with it.
            let mark = if item.place == Destination::Costs {
                gap / 2. + BUDGET_MARK
            } else {
                0.
            };
            label + trailing + mark
        })
        .fold(0., f32::max)
}

/// The side of an item's picture in a row of a list.
const ROW_PICTURE: f32 = 36.;
/// How thick the bar of a row's measure is.
const MEASURE_BAR: f32 = 3.;

/// What stands at the right of an entry's row: a count (the ideas
/// waiting, the videos in progress, the jobs at work) or the month's
/// spending.
pub(super) fn trailing(item: &NavItem, nav: &Navigation) -> Option<SharedString> {
    match item.place {
        Destination::Jobs => (nav.jobs > 0).then(|| nav.jobs.to_string().into()),
        Destination::Costs => nav.spent.clone(),
        _ => item.count.clone(),
    }
}

#[cfg(feature = "showcase")]
thread_local! {
    /// The height the screen's notices showed when they were last painted.
    pub(super) static NOTICES: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// Where the toolbar's bar ended when it was last painted, from the
    /// window's top; zero on a screen with none.
    pub(super) static BARS_END: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// The height of the attention line when it was last painted; zero
    /// with none.
    pub(super) static ATTENTION: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// What the arrangement leaves between that bar and the collection
    /// when no notice is between them.
    pub(super) static BEFORE_COLLECTION: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// A figure drawn since the screen last started whose value its card
    /// did not hold at any size.
    pub(super) static FIGURE_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the look job's walk: the height of the notices in sight, and
/// where the collection starts once no notice is over it (`None` on a
/// screen whose toolbar is not a bar).
#[cfg(feature = "showcase")]
pub(super) fn lead_on_screen() -> (f32, Option<f32>) {
    let end = BARS_END.get();
    (
        NOTICES.get(),
        // The bar's end is px of the window; what follows it is written
        // for 100% interface size.
        (end > 0.).then(|| end + f32::from(kit::scaled_px(BEFORE_COLLECTION.get()))),
    )
}

/// For the look job's walk: the height of the attention line, zero with
/// none.
#[cfg(feature = "showcase")]
pub(super) fn attention_on_screen() -> f32 {
    ATTENTION.get()
}

/// The screen's notices as one block, as far apart as the parts around
/// them (a page's are `wide` apart).
pub(super) fn noticed(notices: Vec<AnyElement>, wide: bool) -> Option<AnyElement> {
    if notices.is_empty() {
        return None;
    }
    let block = v_flex()
        .relative()
        .flex_none()
        .map(|block| if wide { block.gap_4() } else { block.gap_3() })
        .children(notices);
    #[cfg(feature = "showcase")]
    let block = block.child(
        gpui_kit::canvas(
            |bounds, window, _| {
                let seen = bounds.intersect(&window.content_mask().bounds);
                NOTICES.set(seen.size.height.into());
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    );
    Some(block.into_any_element())
}

/// The side of the mark a budget that warns puts before the month's
/// spending.
pub(super) const BUDGET_MARK: f32 = 12.;

/// The narrowest screen, in px at 100% interface size, whose help button
/// names the screen's tour beside its icon: under it the header's title
/// would be cut short for the name.
pub(super) const HELP_NAMED_FROM: f32 = 780.;

/// The screen's one help button: its icon, and beside it the name of the
/// screen's tour while that is new. It opens the help menu, which starts
/// with what the screen says of itself.
pub(super) fn help_button(help: Help, fit: Fit, cx: &App) -> AnyElement {
    let words = super::bars(cx);
    let lines = help.lines;
    let open = move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
        crate::guide::open_help(lines.clone(), window, cx);
    };
    let icon = Icon::new(icons::Lucide::CircleQuestionMark);
    // A narrow window keeps the icon alone: the title needs the room,
    // and the tour's name is the menu's first row.
    // So does a screen under [`HELP_NAMED_FROM`], whatever the window:
    // a style's wider navigation or an open jobs panel takes the room.
    let narrow = super::window_class(cx) == WindowClass::Narrow || fit.screen < HELP_NAMED_FROM;
    let button = match words.help_label.filter(|_| !narrow) {
        Some(label) => kit::button_with_icon("screen-help", icon, label, kit::Rank::Quiet)
            .selected(words.help_open)
            .on_click(open)
            .tip_as("screen-help-tip", words.help)
            .into_any_element(),
        None => kit::icon_button("screen-help", icon, words.help, kit::Rank::Quiet)
            .with_button(|button| button.selected(words.help_open))
            .on_click(open)
            .into_any_element(),
    };
    kit::anchor(TourAnchor::Help, button).into_any_element()
}

/// A grid or a feed, with its controls above, beside an `inspector` or
/// not.
pub(super) fn collection_body(
    collection: Collection,
    fit: Fit,
    inspector: bool,
    cx: &App,
) -> AnyElement {
    let empty = collection.is_empty();
    let focus = collection.keys.as_ref().map(|keys| keys.focus.clone());
    let controls = (!collection.controls.is_empty()).then(|| {
        h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .children(collection.controls)
    });
    let items: AnyElement = if empty {
        div().children(collection.empty).into_any_element()
    } else if collection.kind == CollectionKind::Grid {
        // Floating cards share their row, so none is left empty beside the
        // inspector (#900); between docked panels a picture keeps its size.
        let room = (fit.frame == Frame::Floating).then(|| kit::scaled_px(fit.gallery(inspector)));
        scenes::gallery(
            collection.tiles,
            collection.upright,
            room,
            focus.as_ref(),
            cx,
        )
    } else {
        v_flex()
            .gap_3()
            .children(collection.tiles.into_iter().map(|tile| {
                let t = &look(cx).tokens;
                let ring = focus
                    .clone()
                    .filter(|_| tile.selected)
                    .map(|focus| kit::focus_ring_in(focus, t.focus, t.radius).into_any_element());
                row(tile, ring, false, cx)
            }))
            .children(card_rows(collection.cards, fit.gallery(inspector)))
            .into_any_element()
    };
    // Its full height in the scrolling column: shrunk to the column's,
    // the cards' pictures collapse (issue #153).
    crate::parts::take_keys(v_flex().id(collection.id), collection.keys)
        .w_full()
        .flex_none()
        .gap_3()
        .children(controls)
        .child(items)
        .tour_anchor(TourAnchor::Collection, Side::Below, None)
        .into_any_element()
}

/// The least a card of a feed is given beside another, in px at 100%.
const FEED_CARD: f32 = 560.;

/// A feed's cards in a column `room` wide, two in a row where it holds two
/// (#1021): alone in the width of a large window, a card's words end half
/// way and the page scrolls. In the order given, row by row.
fn card_rows(cards: Vec<AnyElement>, room: f32) -> Vec<AnyElement> {
    if room < 2. * FEED_CARD + CARD_GAP || cards.len() < 2 {
        return cards;
    }
    let mut cards = cards.into_iter();
    let mut rows = Vec::new();
    while let Some(first) = cards.next() {
        let half = |card: Option<AnyElement>| div().flex_1().min_w_0().children(card);
        rows.push(
            h_flex()
                .w_full()
                .items_start()
                .gap(kit::scaled(CARD_GAP))
                .child(half(Some(first)))
                .child(half(cards.next()))
                .into_any_element(),
        );
    }
    rows
}

/// The padding over and under a title that is alone in its row: what the
/// density's row leaves around one line of it, less room for the row's
/// outline. A title that wraps keeps it.
fn alone_pad(t: &crate::appearance::Tokens) -> Rems {
    let left = t.row - t.body * LINE;
    Rems((left.0 / 2. - kit::scaled(2.).0).max(0.))
}

/// The icon in the slot of a picture not made yet.
const NO_PICTURE: f32 = 16.;

/// The height of a line of text, in its size.
const LINE: f32 = 1.618;

/// A tile as a row, outside a collection.
pub(super) fn tile_row(tile: Tile, cx: &App) -> AnyElement {
    let pictured = tile.picture.is_some();
    row(tile, None, pictured, cx)
}

/// A tile as a row: title and state, then its line. With `pictured`, the
/// item's picture leads the row in a square slot (#402); an item without
/// one keeps the slot, empty. A row with nothing under its title is as high
/// as a row of the density, not a row of two lines (#866). `ring` is what it
/// wears while its list has the keyboard.
pub(super) fn row(tile: Tile, ring: Option<AnyElement>, pictured: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let (at, name) = (tile.at(), tile.said());
    let on_click = tile.on_click;
    let chosen = kit::RowLook::on_screen(tile.selected, false, cx);
    let lines_most = tile.title_lines;
    let measured = tile.measure.is_some();
    let (by_title, below) = if tile.unseen_by_title {
        (tile.unseen, None)
    } else {
        (None, tile.unseen)
    };
    let title_alone = !pictured && tile.text.is_none() && tile.time.is_none() && below.is_none();
    let picture = pictured.then(|| {
        div()
            .flex_none()
            .size(kit::fixed(ROW_PICTURE))
            .debug_selector(|| "row-picture".into())
            .rounded(t.radius)
            .overflow_hidden()
            .bg(t.sunken)
            .map(|slot| match tile.picture {
                Some(picture) => slot.child(picture),
                // One not made yet shows as a picture's place (#869).
                None => slot
                    .flex()
                    .items_center()
                    .justify_center()
                    .border(t.border_width)
                    .border_color(t.border)
                    .child(
                        Icon::new(Lucide::Image)
                            .size(kit::scaled(NO_PICTURE))
                            .text_color(t.text2),
                    ),
            })
    });
    let lines = v_flex()
        .flex_1()
        .min_w_0()
        .gap(kit::scaled(2.))
        .child(
            // The title keeps its words whole: where the row is too short
            // for it beside its marks and state, they go under it (#638).
            h_flex()
                .flex_wrap()
                .gap_x_2()
                .gap_y_1()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap_2()
                        .min_w_0()
                        .max_w_full()
                        .when(tile.status_under, |title| title.w_full())
                        .children(
                            tile.number
                                .map(|number| div().text_body().text_color(t.text2).child(number)),
                        )
                        // High contrast says what is chosen without
                        // color too: a check, and the strong weight.
                        // A row with an icon has the check in its place.
                        .children(
                            (chosen.marked && tile.icon.is_none()).then(|| kit::chosen_mark(cx)),
                        )
                        .children(tile.title.map(|title| {
                            div()
                                .min_w_0()
                                .max_w_full()
                                .text_body()
                                .map(|title| match lines_most {
                                    None => title,
                                    Some(1) => {
                                        title.overflow_hidden().whitespace_nowrap().text_ellipsis()
                                    }
                                    Some(most) => title.line_clamp(most).text_ellipsis(),
                                })
                                .when(chosen.marked, |title| title.font_semibold())
                                .map(|holds| match title.contains('?') && lines_most.is_none() {
                                    // Its last word keeps its mark.
                                    true => holds.child(kit::dotted(title)),
                                    false => holds.child(title),
                                })
                        }))
                        .children(by_title.map(|says| kit::unseen_eye(says, cx))),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .max_w_full()
                        .gap_1()
                        .children(tile.marks)
                        .children(tile.status),
                ),
        )
        .children(tile.text.map(|text| {
            let line = div().min_w_0().text_caption().text_color(t.text2);
            let line = if measured {
                // Its network and its date, whole.
                line.child(text)
            } else if pictured {
                // Beside a picture the line is one: a long appearance
                // would push the rows apart.
                line.overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(text)
            } else if text.contains(kit::SEPARATOR) {
                // Parts joined by a dot wrap part by part (#638).
                line.child(kit::dotted(text))
            } else {
                line.child(text)
            };
            with_tip(line, tile.text_tip)
        }))
        .children(tile.measure.map(|measure| {
            // No track under it: high contrast draws its tones alike.
            let bar = div()
                .h(kit::scaled(MEASURE_BAR))
                .w(relative(measure.share.clamp(0., 1.)))
                .rounded_full()
                .bg(t.accent_edge);
            v_flex()
                .gap(kit::scaled(2.))
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .font_semibold()
                        .child(measure.text),
                )
                .child(bar)
        }))
        .children((tile.time.is_some() || below.is_some()).then(|| {
            h_flex()
                .gap_1()
                .items_center()
                .children(below.map(|says| kit::unseen_eye(says, cx)))
                .children(tile.time.map(|time| match tile.time_warns {
                    true => kit::chip(kit::Tone::Warning, time, cx),
                    false => div().text_caption().text_color(t.text2).child(time),
                }))
        }));
    kit::row(tile.id, chosen, cx)
        .when(title_alone, |row| row.py(alone_pad(t)))
        // Inside its edge: the next row would be drawn over a ring outside.
        .children(ring)
        .child(
            h_flex()
                .min_w_0()
                .gap_2()
                .items_center()
                .children(tile.icon.map(|icon| {
                    if chosen.marked {
                        // The name stays where it was: the check adds no
                        // width to the row.
                        return kit::chosen_mark(cx).size(kit::scaled(NAV_ICON));
                    }
                    Icon::new(icon)
                        .size(kit::scaled(NAV_ICON))
                        .flex_none()
                        .text_color(if tile.selected {
                            t.accent_text
                        } else {
                            t.text2
                        })
                }))
                .children(picture)
                .child(lines),
        )
        .on_press(at, name, move |event, window, cx| {
            on_click(event, window, cx)
        })
        .into_any_element()
}

/// An item of a list as a card (#901): its picture over its name, its
/// marks and its line, chosen as a row is.
fn tile_card(tile: Tile, ring: Option<AnyElement>, cx: &App) -> Stateful<Div> {
    let t = &look(cx).tokens;
    let (at, name) = (tile.at(), tile.said());
    let on_click = tile.on_click;
    let chosen = kit::RowLook::on_screen(tile.selected, false, cx);
    let picture = div()
        .w_full()
        .aspect_ratio(CARD_PICTURE)
        .rounded(t.radius)
        .overflow_hidden()
        .bg(t.sunken)
        .map(|slot| match tile.picture {
            Some(picture) => slot.child(picture),
            None => slot
                .flex()
                .items_center()
                .justify_center()
                .border(t.border_width)
                .border_color(t.border)
                .child(
                    Icon::new(Lucide::Image)
                        .size(kit::scaled(NAV_ICON))
                        .text_color(t.text2),
                ),
        });
    let line = |text: SharedString| {
        div()
            .w_full()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text)
    };
    kit::row(tile.id, chosen, cx)
        .children(ring)
        .child(
            v_flex()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(picture)
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .children(chosen.marked.then(|| kit::chosen_mark(cx)))
                        .children(tile.title.map(|title| {
                            // A name is read whole, on two lines at most.
                            div()
                                .min_w_0()
                                .line_clamp(2)
                                .text_ellipsis()
                                .text_body()
                                .when(chosen.marked, |name| name.font_semibold())
                                .child(title)
                        })),
                )
                .children(tile.text.map(|text| {
                    with_tip(line(text).text_caption().text_color(t.text2), tile.text_tip)
                }))
                .children((!tile.marks.is_empty() || tile.status.is_some()).then(|| {
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(tile.marks)
                        .children(tile.status)
                })),
        )
        .on_press(at, name, move |event, window, cx| {
            on_click(event, window, cx)
        })
}

/// A tile's text, with what the pointer on it reads.
fn with_tip(line: Div, tip: Option<SharedString>) -> AnyElement {
    match tip {
        Some(tip) => line
            .id("tile-text")
            .tooltip(kit::tip(tip))
            .into_any_element(),
        None => line.into_any_element(),
    }
}

/// The shape of a card's picture in a list: near a square, so a face or a
/// place is told at a glance and a column still holds several.
const CARD_PICTURE: f32 = 4. / 3.;

/// The least a figure's card is given: two of them share the detail
/// column beside a list down to the narrowest window (#661), where one
/// under the other pushed the stage's action under the fold; four share
/// the width of a page (#641). A value its card does not hold at the
/// display size steps down ([`figure_value`]).
const FIGURE_AT_LEAST: f32 = 128.;
/// The same for `tight` figures, and the padding at their sides.
const FIGURE_TIGHT_LEAST: f32 = 112.;
const FIGURE_TIGHT_PAD: f32 = 10.;
/// The gap between the figures' cards, across and down.
const FIGURE_GAP: f32 = 12.;

/// The page's figures as a grid of cards (#641): four across where the
/// room holds them, two by two beside a list, one under the other only
/// where a column is narrower than two cards at their least. The cards go in pairs, so a row never holds three of four
/// and leaves the fourth alone; every card in a row is as wide as the
/// others. A figure with nothing to show ("—") is one cell like the rest.
pub(super) fn figures(summary: Vec<Figure>, tight: bool, cx: &App) -> AnyElement {
    let gap = kit::scaled(FIGURE_GAP);
    let least: Vec<Rems> = summary
        .iter()
        .map(|figure| figure_least(figure, tight, cx))
        .collect();
    let widest = least.iter().copied().fold(Rems::ZERO, wider);
    let mut cards = summary.into_iter().zip(least);
    let mut pairs = Vec::new();
    loop {
        let pair: Vec<(Figure, Rems)> = cards.by_ref().take(2).collect();
        if pair.is_empty() {
            break;
        }
        // Both cards of a pair take the wider one's least, so they stay as
        // wide as each other, or go one under the other.
        let least = pair.iter().map(|(_, least)| *least).fold(Rems::ZERO, wider);
        // A pair's least width is its cards' and the gap between them; it
        // grows by as many shares as it holds cards, so the cards of two
        // pairs in a row stay as wide as each other.
        let n = pair.len() as f32;
        pairs.push(
            h_flex()
                .flex_wrap()
                .items_stretch()
                .gap(gap)
                .flex_basis(widest * n + gap * (n - 1.))
                .flex_grow(n)
                .min_w(least)
                .children(
                    pair.into_iter()
                        .map(|(figure, _)| figure_card(figure, least, tight, cx)),
                ),
        );
    }
    h_flex()
        .flex_wrap()
        .items_stretch()
        .gap(gap)
        .children(pairs)
        .into_any_element()
}

fn wider(a: Rems, b: Rems) -> Rems {
    if a.0 >= b.0 { a } else { b }
}

/// The least a figure's card takes: no word of its label, and no part of
/// its value at the smallest size, breaks inside (#880).
fn figure_least(figure: &Figure, tight: bool, cx: &App) -> Rems {
    let t = look(cx).tokens;
    let theme = cx.theme();
    let widest = |text: &str, role, family: &SharedString, weight| {
        text.split_whitespace()
            .map(|word| word_width(word, role, family.clone(), weight, cx))
            .fold(Rems::ZERO, wider)
    };
    let semibold = gpui_kit::FontWeight::SEMIBOLD;
    let label = widest(
        &figure.label,
        TextRole::Body,
        &theme.font_family,
        gpui_kit::FontWeight::NORMAL,
    );
    let value = if said_in_words(&figure.value) {
        widest(
            &figure.value,
            TextRole::Heading,
            &theme.font_family,
            semibold,
        )
    } else {
        widest(
            &figure.value,
            TextRole::Body,
            &theme.mono_font_family,
            semibold,
        )
    };
    let beside = figure.beside.as_ref().map_or(Rems::ZERO, |beside| {
        widest(beside, TextRole::Body, &theme.font_family, semibold)
    });
    // Both sides' padding and outline, which high contrast draws thicker,
    // and a pixel for rounding.
    let outline = Rems((t.border_width * 2. + kit::fixed(1.)) / t.rem);
    let pad = if tight {
        kit::scaled(FIGURE_TIGHT_PAD)
    } else {
        t.panel
    };
    let around = pad * 2. + outline;
    let words = wider(label, wider(value, beside));
    let least = if tight {
        FIGURE_TIGHT_LEAST
    } else {
        FIGURE_AT_LEAST
    };
    wider(kit::scaled(least), words + around)
}

/// How wide `word` is at `role`: its letters one after the other,
/// which is as wide as it is drawn or a little more.
fn word_width(
    word: &str,
    role: TextRole,
    family: SharedString,
    weight: gpui_kit::FontWeight,
    cx: &App,
) -> Rems {
    // Everything here is in proportion, so any size of a rem does.
    let rem = kit::fixed(16.);
    let size = look(cx).tokens.text(role).to_pixels(rem);
    let system = cx.text_system();
    let font = system.resolve_font(&gpui_kit::Font {
        weight,
        ..gpui_kit::font(family)
    });
    let width: gpui_kit::Pixels = word
        .chars()
        .map(|letter| match system.advance(font, size, letter) {
            Ok(advance) => advance.width,
            // Not in this font: another draws it, at most an em wide.
            Err(_) => size,
        })
        .sum();
    Rems(width / rem)
}

/// A figure's card, `least` wide or more: its label over its value.
fn figure_card(figure: Figure, least: Rems, tight: bool, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let label = figure.label.clone();
    kit::panel(cx)
        .debug_selector(move || format!("figure-{label}"))
        // A flat panel has no padding at its sides to take from.
        .when(tight && !t.flat, |card| {
            card.px(kit::scaled(FIGURE_TIGHT_PAD))
        })
        .flex_1()
        .min_w(least)
        .gap_1()
        .when_some(figure.tone, |card, tone| card.border_color(tone.ink(cx)))
        .child(div().text_body().text_color(t.text2).child(figure.label))
        .child(figure_value(figure.value, figure.beside, cx))
        .children(figure.line)
        .into_any_element()
}

/// Whether a figure's value is said in words ("On", "By Claude") rather
/// than a number ("0:28", "−19.1 LUFS", "US$ 47.25", "—"): words are not
/// set at the size of a number (#641).
pub(super) fn said_in_words(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value != "—" && !value.chars().any(|c| c.is_ascii_digit())
}

/// A figure's value, and what goes beside it ("of 2 in alert"). A
/// number in the figures' face at the largest size its card holds whole
/// (Palco's figures are the largest), on two lines between a value and
/// its unit where one line of the smallest does not hold both (#661).
/// What is beside it goes under it, wrapping, where one line does not hold
/// both (#849). Never past its card. Words are in the text face at the size
/// of the numbers beside them (#1021), and wrap at a card title's where
/// their card holds no size whole.
pub(super) fn figure_value(
    value: SharedString,
    beside: Option<SharedString>,
    cx: &App,
) -> AnyElement {
    let beside_part = || {
        beside
            .clone()
            .map(|beside| div().min_w_0().text_body().font_semibold().child(beside))
    };
    let words = said_in_words(&value);
    let family = if words {
        cx.theme().font_family.clone()
    } else {
        cx.theme().mono_font_family.clone()
    };
    let number = |role: TextRole| {
        div()
            .whitespace_nowrap()
            .text_role(role)
            .font_semibold()
            .font_family(family.clone())
            .child(value.clone())
    };
    let number_alone = || {
        if words {
            return kit::first_fitting(vec![
                number(TextRole::Display).into_any_element(),
                number(TextRole::Title).into_any_element(),
                number(TextRole::Heading).into_any_element(),
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    .child(value.clone())
                    .into_any_element(),
            ])
            .last_wraps()
            .into_any_element();
        }
        kit::first_fitting(vec![
            number(TextRole::Display).into_any_element(),
            number(TextRole::Title).into_any_element(),
            number(TextRole::Heading).into_any_element(),
            number(TextRole::Body).into_any_element(),
            // In the least card a value with its unit ("−19.1 LUFS")
            // breaks between the two before it is cut (#661), and never
            // inside the number (#880).
            h_flex()
                .min_w_0()
                .flex_wrap()
                .gap_x_2()
                .text_role(TextRole::Body)
                .font_semibold()
                .font_family(family.clone())
                .children(value.split_whitespace().map(|part| {
                    div()
                        .whitespace_nowrap()
                        .child(SharedString::from(part.to_owned()))
                }))
                .into_any_element(),
        ])
        .last_wraps()
        .noting_held(note_figure_held)
        .into_any_element()
    };
    if beside.is_none() {
        return number_alone();
    }
    // What is beside the number goes under it where the card does not hold
    // both on one line, on as many lines as it needs. A row aligns its
    // boxes' bottoms, and the larger the text the higher its baseline is
    // over that: the words rise by the difference.
    let rise = under_baseline(TextRole::Display, family.clone(), cx)
        - under_baseline(TextRole::Body, cx.theme().font_family.clone(), cx);
    h_flex()
        .flex_wrap()
        .gap_x_2()
        .items_baseline()
        .child(number_alone())
        .children(beside_part().map(|beside| beside.relative().bottom(rise)))
        .into_any_element()
}

/// How far a line of `role` in `family`, semibold, goes on under its
/// baseline, at the line height texts have.
fn under_baseline(role: TextRole, family: SharedString, cx: &App) -> Rems {
    // Everything here is in proportion, so any size of a rem does.
    let rem = kit::fixed(16.);
    let size = look(cx).tokens.text(role).to_pixels(rem);
    let line = size * LINE;
    let system = cx.text_system();
    let font = system.resolve_font(&gpui_kit::Font {
        weight: gpui_kit::FontWeight::SEMIBOLD,
        ..gpui_kit::font(family)
    });
    // A line's room over and under its letters is the same. A font gives
    // its descent as a negative number on some systems.
    let descent = system.descent(font, size).abs();
    let room = (line - system.ascent(font, size) - descent) / 2.;
    Rems((room + descent) / rem)
}

/// Records, for the look job's walk, a figure whose value its card did
/// not hold at any size, or a piece none of whose forms fitted whole
/// (a fitting that notes it with [`crate::layout::note_held`]).
pub(super) fn note_figure_held() {
    #[cfg(feature = "showcase")]
    FIGURE_HELD.set(true);
}

/// For the look job's walk: whether a figure's value did not show whole
/// since the screen last started to draw (#641).
#[cfg(feature = "showcase")]
pub(super) fn figure_held_on_screen() -> bool {
    FIGURE_HELD.get()
}

/// The sections as tabs, and the one shown.
pub(super) fn section_tabs(sections: Sections, cx: &App) -> (AnyElement, Option<AnyElement>) {
    let Sections {
        items,
        selected,
        on_pick,
    } = sections;
    let mut labels = Vec::new();
    let mut shown = None;
    for (ix, section) in items.into_iter().enumerate() {
        labels.push(section.title);
        if ix == selected {
            shown = Some(section.body);
        }
    }
    let row = kit::tab_row(
        kit::Tabs {
            id: "section-tabs",
            labels,
            selected,
            on_pick,
            more: super::bars(cx).tabs_more,
        },
        cx,
    )
    .into_any_element();
    (row, shown)
}

/// A listed video's facts on one line, in the longest form the line
/// holds whole (#640): its channel and its format; then the channel
/// alone, which shortens ("…") only where even that does not fit. The
/// format never shows as a stump of itself. Each form is drawn in
/// `line`, which carries the text's role and color.
pub(in crate::layout) fn video_facts(tile: &VideoTile, line: impl Fn() -> Div) -> AnyElement {
    let said = |facts: &[crate::parts::Fact]| {
        facts
            .iter()
            .map(|fact| fact.value.as_ref())
            .collect::<Vec<_>>()
            .join(kit::SEPARATOR)
    };
    let mut forms = vec![said(&tile.facts)];
    forms.extend(tile.facts.first().map(|first| first.value.to_string()));
    forms.retain(|form| !form.is_empty());
    forms.dedup();
    let last = forms.len().saturating_sub(1);
    kit::first_fitting(
        forms
            .into_iter()
            .enumerate()
            .map(|(ix, form)| {
                let form = SharedString::from(form);
                if ix == last {
                    line()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(form)
                        .into_any_element()
                } else {
                    line().whitespace_nowrap().child(form).into_any_element()
                }
            })
            .collect(),
    )
    .into_any_element()
}

/// Where a listed video stands, on one line: its stage in words, or
/// that it is posted and since when.
pub(in crate::layout) fn video_stands_of(
    state: &Option<SharedString>,
    since: &Option<SharedString>,
) -> Option<SharedString> {
    let said: Vec<&str> = [state, since]
        .into_iter()
        .flatten()
        .map(|text| text.as_ref())
        .collect();
    (!said.is_empty()).then(|| SharedString::from(said.join(kit::SEPARATOR)))
}
