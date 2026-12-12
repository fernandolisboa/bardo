//! Bancada, the first interface style: a studio tool for long sessions.
//! It starts as the arrangement of the retired Workspace layout: a sidebar
//! with the project's places and the global library, with jobs, costs, the
//! guide and settings pinned at its foot; each screen's header on top, the
//! project stages as a stepper under it; a collection (or a feed) with the
//! inspector in a right column, or a list beside the record it opens. A
//! video's scenes are the gallery or the table of [`crate::parts::scenes`],
//! with the inspector beside either.

use std::rc::Rc;

use bardo_app::bardo_domain::{ScenesForm, ThemeFamily};
use bardo_app::{Destination, NavSection, Side, Stage, StageState, TourAnchor};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ElementId, FocusHandle, Hsla, SharedString, div, relative};

use crate::appearance::look;
use crate::icons;
use crate::kit::{self, TextRoles as _};
use crate::parts::{
    Collection, CollectionKind, Figure, Header, Inspector, NavItem, Navigation, OnPick,
    ScreenParts, Sections, StageItem, Stages, Tile, scenes,
};
use crate::tour::Anchored as _;

use super::Room;

const SIDEBAR_WIDTH: f32 = 216.;
/// The sidebar as a rail of icons, in a narrow window.
const RAIL_WIDTH: f32 = 56.;
/// The narrowest window with the whole sidebar: below it, the sidebar is
/// a rail of icons, each place's name in its tooltip.
const RAIL_BELOW: f32 = 960.;
/// A list of records beside the one open.
const LIST_WIDTH: f32 = 300.;
const INSPECTOR_WIDTH: f32 = 340.;
const ASIDE_WIDTH: f32 = 300.;
/// The narrowest screen with the side columns at full width (the screen
/// beside the whole sidebar in a 960-pixel window): below it the list and
/// the inspector narrow, and the aside goes under the content.
const COMPACT_BELOW: f32 = 744.;
const COMPACT_LIST_WIDTH: f32 = 240.;
const COMPACT_INSPECTOR_WIDTH: f32 = 300.;
/// The longest a page's text runs.
const PAGE_WIDTH: f32 = 920.;
/// The narrowest a screen's title column gets, with the way here above
/// it ("Ideas", "Videos › channel").
const TITLE_MIN_WIDTH: f32 = 320.;
/// The narrowest a project stage gets before the stepper scrolls.
const STEP_MIN_WIDTH: f32 = 132.;
/// The most cards per row of a grid.
const GRID_COLUMNS: u16 = 3;
/// The narrowest a card gets before the grid drops a column.
const CARD_MIN_WIDTH: f32 = 160.;
/// The space between cards, and around the main column's content.
const GRID_GAP: f32 = 12.;
const MAIN_PADDING: f32 = 16.;
/// The most of the main column's height that what leads a stage (its
/// toolbar, its notices) takes over a table of scenes; past it the lead
/// scrolls by itself, so the rows never lose their room.
const TABLE_LEAD_AT_MOST: f32 = 0.5;

/// How the arrangement fits the room it has (issue #153).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    /// The sidebar as a rail of icons.
    rail: bool,
    /// The jobs panel over the screen rather than beside it.
    jobs_over: bool,
    /// The side columns narrowed, the aside under the content.
    compact: bool,
    /// The screen's width.
    screen: f32,
}

impl Fit {
    fn of(room: Room) -> Self {
        let rail = room.window < RAIL_BELOW;
        let nav = if rail { RAIL_WIDTH } else { SIDEBAR_WIDTH };
        let screen = room.screen(nav);
        Self {
            rail,
            jobs_over: room.jobs_over(nav),
            compact: screen < COMPACT_BELOW,
            screen,
        }
    }

    fn list(self) -> f32 {
        if self.compact {
            COMPACT_LIST_WIDTH
        } else {
            LIST_WIDTH
        }
    }

    fn inspector(self) -> f32 {
        if self.compact {
            COMPACT_INSPECTOR_WIDTH
        } else {
            INSPECTOR_WIDTH
        }
    }

    /// Cards per row of a grid in the main column, beside the inspector
    /// when there is one: as many as keep each card readable.
    fn grid_columns(self, inspector: bool) -> u16 {
        let main = self.screen - 2. * MAIN_PADDING - if inspector { self.inspector() } else { 0. };
        let fit = ((main + GRID_GAP) / (CARD_MIN_WIDTH + GRID_GAP)).floor();
        (fit.max(1.) as u16).min(GRID_COLUMNS)
    }
}

pub(super) fn shell(
    navigation: Navigation,
    screen: AnyElement,
    jobs: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let fit = Fit::of(super::room(cx));
    let (area, beside) = super::screen_area(screen, jobs, fit.jobs_over);
    h_flex()
        .size_full()
        .items_start()
        .bg(t.app)
        .text_color(t.text)
        .child(sidebar(navigation, fit.rail, cx))
        .child(area)
        .children(beside)
        .into_any_element()
}

/// The places by section (the project's, then the global library), with
/// the pinned ones at the foot; as a rail of icons when `rail`, each name
/// in its icon's tooltip and the sections apart by a rule.
fn sidebar(nav: Navigation, rail: bool, cx: &App) -> AnyElement {
    let look = look(cx);
    let t = look.tokens;
    let pick = nav.on_pick.clone();
    // On the rail, `trailing` goes in the tooltip and `badge` over the icon.
    let row = |item: &NavItem,
               selected: bool,
               trailing: Option<AnyElement>,
               tip: Option<SharedString>,
               badge: Option<AnyElement>| {
        let place = item.place;
        let pick = Rc::clone(&pick);
        let icon = Icon::new(icons::destination(item.home)).size(kit::scaled(16.));
        let row = nav_row(("nav", item.home as usize), selected, cx);
        let row = if rail {
            let tip = tip.unwrap_or_else(|| item.label.clone());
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
                .tooltip(crate::kit::tip(tip.clone()))
        } else {
            row.child(icon)
                // A long name ("Channels and accounts" in a terminal
                // font) wraps to a second line rather than losing its end.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .line_height(relative(1.2))
                        .child(item.label.clone()),
                )
                .children(trailing)
        };
        row.on_click(move |_, window, cx| pick(place, window, cx))
    };

    let groups = nav.groups.iter().enumerate().map(|(ix, group)| {
        v_flex()
            .gap(kit::scaled(2.))
            .map(|column| {
                // The global library sits under a rule: its one entry
                // names it.
                if !rail && group.section != NavSection::Library {
                    column.child(
                        div()
                            .px_2()
                            .pt_3()
                            .pb_1()
                            .text_caption()
                            .font_semibold()
                            .text_color(t.text2)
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
                row(item, item.holds(nav.current), None, None, None).tour_anchor(
                    TourAnchor::NavPlace(item.home),
                    Side::Right,
                    Some(&nav.scroll),
                )
            }))
            .tour_anchor(
                TourAnchor::NavGroup(group.section),
                Side::Right,
                Some(&nav.scroll),
            )
    });

    let pinned = nav.pinned.iter().map(|item| match item.place {
        Destination::Jobs => {
            let count = (nav.jobs > 0).then(|| {
                div()
                    .px(kit::scaled(6.))
                    .min_w(kit::scaled(20.))
                    .text_center()
                    .rounded(t.radius)
                    .bg(t.sunken)
                    .border(t.border_width)
                    .border_color(t.border)
                    .text_caption()
                    .child(nav.jobs.to_string())
                    .into_any_element()
            });
            let (count, badge) = if rail { (None, count) } else { (count, None) };
            // The jobs as a line ("2 jobs running") under the entry while
            // any is queued or running, and in the rail's tooltip: what the
            // retired Studio layout kept in its status bar.
            let tip = (nav.jobs > 0).then(|| nav.jobs_line.clone());
            let line = (!rail && nav.jobs > 0).then(|| {
                div()
                    .px_2()
                    .pb_1()
                    .text_caption()
                    .text_color(t.text2)
                    .child(nav.jobs_line.clone())
            });
            v_flex()
                .child(row(item, nav.jobs_open, count, tip, badge))
                .children(line)
                .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
                .into_any_element()
        }
        Destination::Costs => {
            // On the rail: "Costs · $48.85 · 106% of this month's budgets".
            let tip = [
                Some(item.label.clone()),
                nav.spent.clone(),
                nav.budgets.as_ref().map(|budgets| budgets.line.clone()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            let spent = nav.spent.clone().map(|spent| {
                div()
                    .flex_none()
                    .text_caption()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(spent)
                    .into_any_element()
            });
            let meter = nav.budgets.as_ref().map(|budgets| {
                let ink = match budgets.tone {
                    Some(kit::Tone::Warning) => t.warning_fill,
                    Some(tone) => tone.ink(cx),
                    None => t.accent,
                };
                v_flex()
                    .px_2()
                    .pb_1()
                    .gap_1()
                    .child(
                        div()
                            .h(kit::scaled(4.))
                            .w_full()
                            .rounded(t.radius)
                            .bg(t.sunken)
                            .child(
                                div()
                                    .h_full()
                                    .rounded(t.radius)
                                    .bg(ink)
                                    .w(relative(budgets.percent.min(100) as f32 / 100.)),
                            ),
                    )
                    .when(!rail, |meter| {
                        meter.child(
                            div()
                                .text_caption()
                                .text_color(t.text2)
                                .child(budgets.line.clone()),
                        )
                    })
            });
            v_flex()
                .gap_1()
                .child(row(
                    item,
                    nav.current == Destination::Costs,
                    spent,
                    Some(tip.into()),
                    None,
                ))
                .children(meter)
                .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
                .into_any_element()
        }
        _ => {
            // The Guide opens a menu over the screen, which stays; the
            // menu's "User guide" opens the Guide screen.
            let selected = match item.place {
                Destination::Guide => nav.guide_open || nav.current == Destination::Guide,
                place => nav.current == place,
            };
            row(item, selected, None, None, None)
                .tour_anchor(TourAnchor::NavPlace(item.place), Side::Right, None)
                .into_any_element()
        }
    });

    v_flex()
        .w(kit::scaled(if rail { RAIL_WIDTH } else { SIDEBAR_WIDTH }))
        .h_full()
        .flex_none()
        .bg(t.surface)
        .border_r(t.border_width)
        .border_color(t.border)
        .child(
            v_flex()
                .id("nav-groups")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&nav.scroll)
                .px_2()
                .children(groups),
        )
        .child(
            v_flex()
                .p_2()
                .gap(kit::scaled(2.))
                .border_t(t.border_width)
                .border_color(t.border)
                .children(pinned),
        )
        .into_any_element()
}

/// A row of the sidebar; the current place is tinted.
fn nav_row(
    id: impl Into<ElementId>,
    selected: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let t = look(cx).tokens;
    h_flex()
        .id(id)
        .min_h(kit::scaled(32.))
        .py_1()
        .px_2()
        .gap_2()
        .rounded(t.radius)
        .cursor_pointer()
        .text_body()
        .map(|row| {
            if selected {
                // The place on screen is told by tint, ink and weight.
                row.bg(t.selected).text_color(t.accent_text).font_semibold()
            } else {
                row.text_color(t.text2)
                    .hover(|row| row.bg(t.hover).text_color(t.text))
            }
        })
}

pub(super) fn screen(parts: ScreenParts, cx: &App) -> AnyElement {
    let ScreenParts {
        header,
        stages,
        toolbar,
        notices,
        collection,
        inspector,
        mut content,
        aside,
        summary,
        sections,
        scroll,
        dock: _,
        overlay: _,
    } = parts;
    let t = &look(cx).tokens;
    let fit = Fit::of(super::room(cx));
    let staged = stages.is_some();
    // The figures as cards, the toolbar, then the sections as tabs over
    // the one shown.
    let mut lead: Vec<AnyElement> = Vec::new();
    if !summary.is_empty() {
        lead.push(
            kit::anchor_in(TourAnchor::Summary, figures(summary, cx), scroll.as_ref())
                .into_any_element(),
        );
    }
    // In the scroll like the figures, so a tour scrolled down to the
    // inspector brings it back into view.
    lead.extend(toolbar.map(|toolbar| {
        kit::anchor_in(TourAnchor::Toolbar, toolbar, scroll.as_ref()).into_any_element()
    }));
    if let Some(sections) = sections {
        let (tabs, shown) = section_tabs(sections);
        lead.push(tabs);
        content.extend(shown);
    }

    // In a narrow screen the aside goes under the content, in its column.
    let (aside, aside_under) = if fit.compact && !aside.is_empty() {
        (Vec::new(), Some(aside_under(aside, cx)))
    } else {
        (aside, None)
    };

    let body = match collection {
        Some(collection) if collection.kind == CollectionKind::List => {
            // A pinned bar stays under the item's column, out of its scroll.
            let mut inspector = inspector;
            let pinned = inspector
                .as_mut()
                .and_then(|inspector| inspector.pinned.take());
            h_flex()
                .flex_1()
                .min_h_0()
                .items_start()
                .child(list_column(collection, fit.list(), cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(
                            v_flex()
                                .id("screen-record")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .when_some(scroll, |record, scroll| record.track_scroll(&scroll))
                                .child(
                                    v_flex()
                                        .max_w(kit::scaled(PAGE_WIDTH))
                                        .p_6()
                                        .gap_4()
                                        .children(lead)
                                        .children(notices)
                                        .children(
                                            inspector
                                                .map(|inspector| inspector_body(inspector, cx)),
                                        )
                                        .children(content)
                                        .children(aside_under),
                                ),
                        )
                        .children(pinned.map(|pinned| {
                            div()
                                .flex_none()
                                .bg(t.surface)
                                .border_t(t.border_width)
                                .border_color(t.border)
                                .child(
                                    div()
                                        .max_w(kit::scaled(PAGE_WIDTH))
                                        .px_6()
                                        .py_3()
                                        .child(pinned),
                                )
                        })),
                )
                .when(!aside.is_empty(), |row| {
                    row.child(
                        v_flex()
                            .id("screen-aside")
                            .w(kit::scaled(ASIDE_WIDTH))
                            .h_full()
                            .flex_none()
                            .overflow_y_scroll()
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
        collection @ Some(_) => {
            main_with_inspector(fit, lead, notices, collection, content, inspector, cx)
        }
        None if inspector.is_some() => {
            main_with_inspector(fit, lead, notices, None, content, inspector, cx)
        }
        None => v_flex()
            .id("screen-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when_some(scroll, |page, scroll| page.track_scroll(&scroll))
            .px_6()
            .pb_6()
            .when(staged, |page| page.pt_4())
            .gap_4()
            .children(lead)
            .children(notices)
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .max_w(kit::scaled(PAGE_WIDTH))
                            .gap_4()
                            .children(content)
                            .children(aside_under),
                    )
                    .when(!aside.is_empty(), |row| {
                        row.child(
                            v_flex()
                                .w(kit::scaled(ASIDE_WIDTH))
                                .flex_none()
                                .gap_3()
                                .children(aside),
                        )
                    }),
            )
            .tour_anchor(TourAnchor::Content, Side::Right, None)
            .into_any_element(),
    };

    v_flex()
        .size_full()
        .bg(t.app)
        .text_color(t.text)
        .child(screen_header(header, cx))
        .children(stages.map(|stages| stepper(stages, cx)))
        .child(body)
        .into_any_element()
}

fn screen_header(header: Header, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let mut trail = Vec::new();
    for (ix, crumb) in header.trail.into_iter().enumerate() {
        if ix > 0 {
            trail.push(div().child("›").into_any_element());
        }
        trail.push(crumb);
    }
    let bar = header.bar;
    let tabs = header.tabs;
    // The title's column never gets narrower than TITLE_MIN_WIDTH: in a
    // narrow window the actions drop below it instead (issue #142).
    let row = h_flex()
        .flex_none()
        .flex_wrap()
        .px_6()
        .pt_4()
        .pb_3()
        .gap_x_4()
        .gap_y_2()
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w(kit::scaled(TITLE_MIN_WIDTH))
                .gap(kit::scaled(2.))
                .when(!trail.is_empty(), |column| {
                    column.child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .text_caption()
                            .text_color(t.text2)
                            .children(trail),
                    )
                })
                // The ⓘ and tour buttons follow the title while both fit,
                // and drop below it otherwise: they never cut the title.
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_2()
                        .gap_y_1()
                        .items_center()
                        .child(
                            div()
                                .text_title()
                                .font_semibold()
                                .min_w_0()
                                .child(header.title),
                        )
                        .children(header.info),
                )
                .children(
                    header
                        .meta
                        .map(|meta| div().text_caption().text_color(t.text2).child(meta)),
                ),
        )
        .child(
            h_flex()
                .flex_none()
                .ml_auto()
                .max_w_full()
                // Actions too wide for one line wrap instead of running off
                // the window.
                .flex_wrap()
                .gap_2()
                .items_center()
                .children(header.actions),
        );
    // The bar (a video's summary) runs the full width under the title (#330).
    v_flex()
        .flex_none()
        .child(row)
        .children(bar.map(|bar| div().px_6().pb_3().child(bar)))
        .children(tabs.map(|tabs| div().px_6().child(super::place_tabs(tabs))))
        .tour_anchor(TourAnchor::Header, Side::Below, None)
        .into_any_element()
}

fn stepper(stages: Stages, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let steps = stages
        .items
        .into_iter()
        .map(|item| step(item, stages.current, Rc::clone(&stages.on_pick), cx));
    h_flex()
        .flex_none()
        .flex_wrap()
        .px_6()
        .gap_1()
        .border_b(t.border_width)
        .border_color(t.border)
        .children(steps)
        .tour_anchor(TourAnchor::Stages, Side::Below, None)
        .into_any_element()
}

fn step(item: StageItem, current: Stage, on_pick: OnPick<Stage>, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let stage = item.status.stage;
    let state = item.status.state;
    let on = stage == current;
    let locked = state == StageState::Locked;
    let (icon, ink, tint): (Icon, Hsla, Hsla) = match state {
        _ if on => (Icon::new(icons::stage(stage)), t.on_accent, t.accent),
        StageState::Done => (Icon::new(IconName::Check), t.success, t.success_bg),
        StageState::Working => (Icon::new(IconName::LoaderCircle), t.info, t.info_bg),
        StageState::Attention => (Icon::new(IconName::TriangleAlert), t.warning, t.warning_bg),
        StageState::Partial | StageState::Open | StageState::Optional => {
            (Icon::new(icons::stage(stage)), t.text2, t.sunken)
        }
        StageState::Locked => (
            Icon::new(gpui_kit::assets::IconName::Lock),
            t.text2,
            t.sunken,
        ),
    };
    // A terminal theme squares the stage's mark; its family says so.
    let square = look(cx).theme.family() == ThemeFamily::Terminal;
    // Seven stages share the width: each takes its part, and its line
    // wraps rather than pushing the last ones out of sight; below a
    // readable width the steps go on to a second row (issue #73).
    h_flex()
        .id(("stage", stage as usize))
        .flex_1()
        .min_w(kit::scaled(STEP_MIN_WIDTH))
        .items_start()
        .gap_2()
        .px_2()
        .pt_2()
        .pb(kit::scaled(10.))
        .border_b_2()
        .border_color(if on {
            t.accent
        } else {
            gpui_kit::transparent_black()
        })
        .when(!locked, |step| {
            step.cursor_pointer()
                .hover(|step| step.bg(t.hover))
                .on_click(move |_, window, cx| on_pick(stage, window, cx))
        })
        .child(
            div()
                .size(kit::scaled(28.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .map(|mark| if square { mark } else { mark.rounded_full() })
                .bg(tint)
                .when(locked || state == StageState::Open, |dot| {
                    dot.border(t.border_width).border_color(t.border)
                })
                .child(icon.size(kit::scaled(14.)).text_color(ink)),
        )
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_body()
                        .truncate()
                        .font_semibold()
                        .text_color(if locked { t.text2 } else { t.text })
                        .child(item.name),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(match state {
                            StageState::Attention => t.warning,
                            _ => t.text2,
                        })
                        .child(item.note),
                ),
        )
        .into_any_element()
}

/// The aside's parts under the content, in a narrow screen.
fn aside_under(aside: Vec<AnyElement>, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    v_flex()
        .id("screen-aside")
        .pt_4()
        .gap_3()
        .border_t(t.border_width)
        .border_color(t.border)
        .children(aside)
        .into_any_element()
}

/// The main column, with the inspector on the right when there is one.
fn main_with_inspector(
    fit: Fit,
    lead: Vec<AnyElement>,
    notices: Vec<AnyElement>,
    collection: Option<Collection>,
    content: Vec<AnyElement>,
    inspector: Option<Inspector>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    // A video's scenes as a table: what leads the stage keeps to the top
    // (and scrolls by itself when it is tall), the rows scroll under their
    // column names, and the inspector stays beside them.
    let table = collection
        .as_ref()
        .is_some_and(|collection| collection.kind == CollectionKind::Grid)
        && super::scenes_form(cx) == ScenesForm::Table;
    let main = match collection {
        Some(collection) if table => {
            let led = !lead.is_empty() || !notices.is_empty();
            let width = fit.screen - inspector.as_ref().map_or(0., |_| fit.inspector());
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .when(led, |main| {
                    main.child(
                        v_flex()
                            .id("screen-lead")
                            .flex_shrink(1.)
                            .max_h(relative(TABLE_LEAD_AT_MOST))
                            .overflow_y_scroll()
                            .p_4()
                            .gap_3()
                            .border_b(t.border_width)
                            .border_color(t.border)
                            .children(lead)
                            .children(notices),
                    )
                })
                .child(scenes::table(collection, content, width, cx))
        }
        collection => {
            let columns = fit.grid_columns(inspector.is_some());
            let items = collection.map(|collection| collection_body(collection, columns, cx));
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .p_4()
                .gap_3()
                .children(lead)
                .children(notices)
                .children(items)
                .children(content)
        }
    };
    h_flex()
        .flex_1()
        .min_h_0()
        .items_start()
        .child(main)
        .children(inspector.map(|inspector| {
            let footer = inspector.footer;
            let scroll = inspector.scroll;
            v_flex()
                .w(kit::scaled(fit.inspector()))
                .h_full()
                .flex_none()
                .bg(t.surface)
                .border_l(t.border_width)
                .border_color(t.border)
                .child(
                    v_flex()
                        .id("inspector")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .when_some(scroll, |inspector, scroll| inspector.track_scroll(&scroll))
                        .p_4()
                        .gap_3()
                        .children(inspector.title)
                        .children(inspector.body),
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
        }))
        .into_any_element()
}

fn inspector_body(inspector: Inspector, _cx: &App) -> AnyElement {
    v_flex()
        .gap_4()
        .children(inspector.title)
        .children(inspector.body)
        .children(inspector.footer)
        .children(inspector.pinned)
        .tour_anchor(TourAnchor::Inspector, Side::Below, None)
        .into_any_element()
}

/// A grid or a feed, with its controls above.
fn collection_body(collection: Collection, columns: u16, cx: &App) -> AnyElement {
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
        scenes::gallery(collection.tiles, columns, focus.as_ref(), cx)
    } else {
        v_flex()
            .gap_3()
            .children(
                collection
                    .tiles
                    .into_iter()
                    .map(|tile| row(tile, focus.as_ref(), cx)),
            )
            .children(collection.cards)
            .into_any_element()
    };
    // Its full height in the scrolling column: shrunk to the column's,
    // the cards' pictures collapse (issue #153).
    crate::parts::take_keys(v_flex().id(collection.id), collection.keys)
        .flex_none()
        .gap_3()
        .children(controls)
        .child(items)
        .tour_anchor(TourAnchor::Collection, Side::Below, None)
        .into_any_element()
}

/// A list of records in a column of its own, beside the open one.
fn list_column(collection: Collection, width: f32, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let empty = collection.is_empty();
    let scroll = collection.keys.as_ref().map(|keys| keys.scroll.clone());
    let focus = collection.keys.as_ref().map(|keys| keys.focus.clone());
    let rows = collection.tiles.into_iter().flat_map(|mut tile| {
        let heading = tile.group.take().map(|group| {
            div()
                .px_2()
                .pt_3()
                .pb_1()
                .text_caption()
                .font_semibold()
                .text_color(t.text2)
                .child(group.to_uppercase())
                .into_any_element()
        });
        heading
            .into_iter()
            .chain(std::iter::once(row(tile, focus.as_ref(), cx)))
    });
    v_flex()
        .w(kit::scaled(width))
        .h_full()
        .flex_none()
        .bg(t.surface)
        .border_r(t.border_width)
        .border_color(t.border)
        .when(!collection.controls.is_empty(), |column| {
            column.child(
                h_flex()
                    .p_3()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .children(collection.controls),
            )
        })
        .child(
            crate::parts::take_keys(v_flex().id(collection.id), collection.keys)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .when_some(scroll, |list, scroll| list.track_scroll(&scroll))
                .p_2()
                .gap_1()
                .when(empty, |list| {
                    list.child(div().p_1().children(collection.empty))
                })
                .children(rows)
                .children(collection.cards),
        )
        .tour_anchor(TourAnchor::Collection, Side::Right, None)
        .into_any_element()
}

/// A tile as a row: title and state, then its line.
fn row(tile: Tile, focus: Option<&FocusHandle>, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click;
    let chosen = kit::RowLook::on_screen(tile.selected, false, cx);
    kit::row(tile.id, chosen, cx)
        // The chosen row shows the keyboard's focus while the list holds
        // it: a ring of its own, outside the selection's edge.
        .children(
            focus
                .filter(|_| tile.selected)
                .map(|focus| kit::focus_ring_while(focus.clone(), t.focus, true)),
        )
        .child(
            h_flex()
                .gap_2()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap_2()
                        .min_w_0()
                        .children(
                            tile.number
                                .map(|number| div().text_body().text_color(t.text2).child(number)),
                        )
                        // High contrast says what is chosen without
                        // color too: a check, and the strong weight.
                        .children(chosen.marked.then(|| kit::chosen_mark(cx)))
                        .children(tile.title.map(|title| {
                            div()
                                .min_w_0()
                                .when(chosen.marked, |title| title.font_semibold())
                                .child(title)
                        })),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .children(tile.marks)
                        .children(tile.status),
                ),
        )
        .children(
            tile.text
                .map(|text| div().text_caption().text_color(t.text2).child(text)),
        )
        .children(
            tile.time
                .map(|time| div().text_caption().text_color(t.text2).child(time)),
        )
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .into_any_element()
}

/// The page's figures as a row of cards.
fn figures(summary: Vec<Figure>, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let mono = cx.theme().mono_font_family.clone();
    h_flex()
        .gap_3()
        .flex_wrap()
        .items_stretch()
        .children(summary.into_iter().map(|figure| {
            kit::panel(cx)
                .flex_1()
                .min_w(kit::scaled(220.))
                .gap_1()
                .when_some(figure.tone, |card, tone| card.border_color(tone.ink(cx)))
                .child(div().text_body().text_color(t.text2).child(figure.label))
                .child(
                    h_flex()
                        .gap_2()
                        .items_baseline()
                        .child(
                            div()
                                .text_display()
                                .font_semibold()
                                .font_family(mono.clone())
                                .child(figure.value),
                        )
                        .children(
                            figure
                                .beside
                                .map(|beside| div().font_semibold().child(beside)),
                        ),
                )
                .children(figure.line)
        }))
        .into_any_element()
}

/// The sections as tabs, and the one shown.
fn section_tabs(sections: Sections) -> (AnyElement, Option<AnyElement>) {
    let Sections {
        id,
        items,
        selected,
        on_pick,
    } = sections;
    let mut bar = TabBar::new(id).underline().selected_index(selected);
    let mut shown = None;
    for (ix, section) in items.into_iter().enumerate() {
        bar = bar.child(Tab::new().label(section.title));
        if ix == selected {
            shown = Some(section.body);
        }
    }
    let bar = bar
        .on_click(move |ix: &usize, window, cx| on_pick(*ix, window, cx))
        .into_any_element();
    (bar, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(window: f32, jobs_open: bool) -> Fit {
        Fit::of(Room {
            window,
            height: 780.,
            jobs_open,
        })
    }

    #[test]
    fn nothing_changes_from_the_old_minimum_up() {
        for window in [960., 1260., 1920.] {
            let fit = fit(window, false);
            assert!(!fit.rail && !fit.compact, "{window}");
            assert_eq!(fit.list(), LIST_WIDTH);
            assert_eq!(fit.inspector(), INSPECTOR_WIDTH);
        }
        assert_eq!(fit(1260., false).grid_columns(true), GRID_COLUMNS);
    }

    #[test]
    fn a_laptop_snap_half_gets_the_rail_and_narrow_columns() {
        for window in [640., 683., 768., 853.] {
            let fit = fit(window, false);
            assert!(fit.rail, "{window}");
            assert_eq!(fit.screen, window - RAIL_WIDTH);
        }
        let half = fit(640., false);
        assert!(half.compact);
        assert_eq!(half.list(), COMPACT_LIST_WIDTH);
        assert_eq!(half.inspector(), COMPACT_INSPECTOR_WIDTH);
        // The record beside the list keeps a readable width.
        assert!(half.screen - half.list() >= 320.);
    }

    #[test]
    fn the_grid_drops_columns_rather_than_squeeze_its_cards() {
        for (window, columns) in [(1260., 3), (960., 2), (640., 1)] {
            let fit = fit(window, false);
            assert_eq!(fit.grid_columns(true), columns, "{window}");
            let main = fit.screen - 2. * MAIN_PADDING - fit.inspector();
            let card = (main - GRID_GAP * f32::from(columns - 1)) / f32::from(columns);
            assert!(card >= CARD_MIN_WIDTH, "{window}: {card}");
        }
    }

    #[test]
    fn the_jobs_panel_lies_over_the_screen_in_a_narrow_window() {
        assert!(!fit(1260., true).jobs_over);
        let narrow = fit(960., true);
        assert!(narrow.jobs_over);
        assert_eq!(narrow.screen, 960. - SIDEBAR_WIDTH);
    }
}
