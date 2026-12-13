//! Bancada, the first interface style: a studio tool for long sessions.
//! It starts as the arrangement of the retired Workspace layout: a sidebar
//! with the project's places and the global library, with jobs, costs, the
//! guide and settings pinned at its foot; each screen's header on top, the
//! project stages as a stepper under it; a collection (or a feed) with the
//! inspector in a right column, or a list beside the record it opens. A
//! video's scenes are the table or the gallery of [`crate::parts::scenes`]
//! under their toolbar, with the inspector, drawn from its sections,
//! beside either (issue #401).

mod videos;

use std::rc::Rc;

use bardo_app::bardo_domain::ScenesForm;
use bardo_app::{Columns, Destination, NavSection, Side, StageState, TourAnchor, WindowClass};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::component::{Selectable as _, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ElementId, FocusHandle, Font, FontFeatures, FontStyle, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Rems, SharedString, TextRun, Window, div,
    relative,
};

use crate::appearance::look;
use crate::icons;
use crate::kit::{self, TextRoles as _, Tipped as _};
use crate::parts::{
    Collection, CollectionKind, Figure, Header, Help, Inspector, NavItem, Navigation, ScreenParts,
    Sections, Stages, Tile, scenes,
};
use crate::tour::Anchored as _;

pub(super) use videos::{featured_video, video_table};

use super::Room;

/// What a row of the navigation is made of, in px at 100% interface size:
/// the padding around the rows, a row's own on each side, its icon, and
/// the gap between its parts. All steps of the spacing scale.
const NAV_PAD: f32 = 8.;
const NAV_ROW_PAD: f32 = 8.;
const NAV_ICON: f32 = 16.;
const NAV_GAP: f32 = 8.;
/// A list of records beside the one open.
const LIST_WIDTH: f32 = 300.;
const COMPACT_LIST_WIDTH: f32 = 240.;
/// The longest a page's text runs.
const PAGE_WIDTH: f32 = 920.;
/// The padding around a record beside its list.
const RECORD_PAD: f32 = 24.;
/// The side of an item's picture in a row of a list.
const ROW_PICTURE: f32 = 36.;
/// The most of the main column's height that what leads a stage (its
/// toolbar, its notices) takes over a table of scenes; past it the lead
/// scrolls by itself, so the rows never lose their room.
const TABLE_LEAD_AT_MOST: f32 = 0.5;

/// How the arrangement fits the room it has (issue #153, and the window
/// classes of docs/spec/interface-styles.md, "Narrower windows").
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    /// The sidebar as a rail of icons.
    rail: bool,
    /// The navigation's width, whole or as a rail.
    nav: f32,
    /// The jobs panel over the screen rather than beside it.
    jobs_over: bool,
    /// The class the columns beside the screen are fitted to: the
    /// window's, less the jobs panel while it stands beside the screen.
    class: WindowClass,
    /// The style's widths for those columns.
    columns: Columns,
    /// The screen's width.
    screen: f32,
}

impl Fit {
    fn of(room: Room, columns: Columns) -> Self {
        let rail = !room.navigation_whole();
        let nav = if rail {
            columns.rail
        } else {
            room.nav.max(columns.navigation)
        };
        Self {
            rail,
            nav,
            jobs_over: room.jobs_over(nav),
            class: room.columns_class(nav),
            columns,
            screen: room.screen(nav),
        }
    }

    fn on_screen(cx: &App) -> Self {
        Self::of(super::room(cx), look(cx).tokens.columns)
    }

    fn list(self) -> f32 {
        if self.class == WindowClass::Narrow {
            COMPACT_LIST_WIDTH
        } else {
            LIST_WIDTH
        }
    }

    fn inspector(self) -> f32 {
        self.columns.inspector_in(self.class)
    }

    /// Whether the inspector lies over the collection's right side
    /// instead of standing beside it.
    fn inspector_over(self) -> bool {
        self.class.inspector_over()
    }

    /// Whether the aside goes under the content, in its column.
    fn aside_under(self) -> bool {
        !self.class.aside_beside()
    }

    /// The room a record's form has beside its list, in px at 100%: the
    /// screen less the list, no wider than a page, less the record's
    /// padding on each side.
    fn record(self) -> f32 {
        (self.screen - self.list()).min(PAGE_WIDTH) - 2. * RECORD_PAD
    }

    /// The room a form has on a page with no list beside it (Settings),
    /// in px at 100%: the screen less its padding on each side, no wider
    /// than a page.
    fn page(self) -> f32 {
        (self.screen - 2. * RECORD_PAD).min(PAGE_WIDTH)
    }

    /// What the main column keeps of the screen's width with an
    /// inspector on it: all of it under an inspector that lies over.
    fn main(self, inspector: bool) -> f32 {
        if inspector && !self.inspector_over() {
            self.screen - self.inspector()
        } else {
            self.screen
        }
    }
}

pub(super) fn shell(
    navigation: Navigation,
    screen: AnyElement,
    jobs: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let fit = Fit::on_screen(cx);
    let (area, beside) = super::screen_area(screen, jobs, fit.jobs_over);
    h_flex()
        .size_full()
        .items_start()
        .bg(t.app)
        .text_color(t.text)
        .child(sidebar(navigation, fit, cx))
        .child(area)
        .children(beside)
        .into_any_element()
}

/// What stands at the right of an entry's row: a count (the ideas
/// waiting, the videos in progress, the jobs at work) or the month's
/// spending.
fn trailing(item: &NavItem, nav: &Navigation) -> Option<SharedString> {
    match item.place {
        Destination::Jobs => (nav.jobs > 0).then(|| nav.jobs.to_string().into()),
        Destination::Costs => nav.spent.clone(),
        _ => item.count.clone(),
    }
}

/// The width the whole sidebar takes, in px at 100% interface size: the
/// style's, or what its longest row needs when that is more. Every row is
/// measured as it is drawn at its widest: its label in the strong weight
/// (the current place's), what stands at its right in the figures
/// family, and Costs with the mark of a budget that warns.
pub(super) fn navigation_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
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
    let rows = nav
        .groups
        .iter()
        .flat_map(|group| group.places.iter())
        .chain(nav.pinned.iter());
    let widest = rows
        .map(|item| {
            let label = width(
                &item.label,
                &theme.font_family,
                FontWeight::SEMIBOLD,
                t.body,
            );
            let trailing = trailing(item, nav).map_or(0., |text| {
                NAV_GAP
                    + width(
                        &text,
                        &theme.mono_font_family,
                        FontWeight::NORMAL,
                        t.caption,
                    )
            });
            // Room for the mark of a budget that warns, whether or not
            // one does now: the sidebar never changes width with it.
            let mark = if item.place == Destination::Costs {
                NAV_GAP / 2. + BUDGET_MARK
            } else {
                0.
            };
            label + trailing + mark
        })
        .fold(0., f32::max);
    let need = 2. * NAV_PAD + 2. * NAV_ROW_PAD + NAV_ICON + NAV_GAP + widest;
    need.ceil().max(t.columns.navigation)
}

/// The width the sidebar takes on screen, whole or as a rail.
#[cfg(feature = "showcase")]
pub(super) fn navigation_on_screen(cx: &App) -> f32 {
    Fit::on_screen(cx).nav
}

#[cfg(feature = "showcase")]
thread_local! {
    /// The height the screen's notices showed when they were last painted.
    static NOTICES: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// Where the toolbar's bar ended when it was last painted, from the
    /// window's top; zero on a screen with none.
    static BARS_END: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// What the arrangement leaves between that bar and the collection
    /// when no notice is between them.
    static BEFORE_COLLECTION: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

/// For the look job's walk: the height of the notices in sight, and
/// where the collection starts once no notice is over it (`None` on a
/// screen whose toolbar is not a bar).
#[cfg(feature = "showcase")]
pub(super) fn lead_on_screen() -> (f32, Option<f32>) {
    let end = BARS_END.get();
    (
        NOTICES.get(),
        (end > 0.).then(|| end + BEFORE_COLLECTION.get()),
    )
}

/// The screen's notices as one block, as far apart as the parts around
/// them (a page's are `wide` apart).
fn noticed(notices: Vec<AnyElement>, wide: bool) -> Option<AnyElement> {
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
const BUDGET_MARK: f32 = 12.;

/// The places by section (the project's, then the global library), with
/// the pinned ones at the foot: a panel with a hairline at its right. As
/// a rail of icons in a narrow window, each name in its icon's tooltip
/// and the sections apart by a rule.
fn sidebar(nav: Navigation, fit: Fit, cx: &App) -> AnyElement {
    let look = look(cx);
    let t = look.tokens;
    let rail = fit.rail;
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
        let icon = Icon::new(icons::destination(item.home))
            .size(kit::scaled(NAV_ICON))
            .flex_none();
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
                .tooltip(crate::kit::tip(tip))
        } else {
            let trailing = trailing(item, &nav).map(|text| {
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
        row.on_click(move |_, window, cx| pick(place, window, cx))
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
                row(item, item.holds(nav.current), count_tip(item), None, None).tour_anchor(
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

    v_flex()
        .w(kit::scaled(fit.nav))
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
                .pb_2()
                .children(groups),
        )
        .child(
            v_flex()
                .p_2()
                .border_t(t.border_width)
                .border_color(t.border)
                .children(pinned),
        )
        .into_any_element()
}

/// A row of the sidebar, as high as the density's row; the current place
/// has the selection's tint, its ink and the strong weight.
fn nav_row(
    id: impl Into<ElementId>,
    selected: bool,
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

/// How many columns the fields of a record's form take beside its list
/// (#402): two when the width allows, one below.
pub(super) fn form_columns(cx: &App) -> usize {
    bardo_app::form_columns(Fit::on_screen(cx).record())
}

pub(super) fn page_form_columns(cx: &App) -> usize {
    bardo_app::form_columns(Fit::on_screen(cx).page())
}

pub(super) fn screen(parts: ScreenParts, cx: &App) -> AnyElement {
    let ScreenParts {
        mut header,
        stages,
        toolbar,
        tools,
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
    let fit = Fit::on_screen(cx);
    #[cfg(feature = "showcase")]
    {
        NOTICES.set(0.);
        BARS_END.set(0.);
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
    // Over a collection with its inspector the toolbar is a bar of its
    // own, under the stage strip and out of the scroll.
    let barred = collection
        .as_ref()
        .map_or(inspector.is_some(), |collection| {
            collection.kind != CollectionKind::List
        });
    let mut toolbar = toolbar;
    // A toolbar given as data is a line the kit fits to the bar's room.
    let bar = match tools {
        Some(tools) => {
            let height = kit::scaled_px(t.bars.toolbar);
            Some(toolbar_bar(
                kit::toolbar_line(tools, height).into_any_element(),
                true,
                cx,
            ))
        }
        None => toolbar
            .take_if(|_| barred)
            .map(|toolbar| toolbar_bar(toolbar, false, cx)),
    };
    lead.extend(toolbar.map(|toolbar| {
        kit::anchor_in(TourAnchor::Toolbar, toolbar, scroll.as_ref()).into_any_element()
    }));
    if let Some(sections) = sections {
        let (tabs, shown) = section_tabs(sections, cx);
        lead.push(tabs);
        content.extend(shown);
    }

    // In a narrow screen the aside goes under the content, in its column.
    let (aside, aside_under) = if fit.aside_under() && !aside.is_empty() {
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
                                        .children(noticed(notices, true))
                                        .children(
                                            inspector.map(|inspector| {
                                                inspector_body(inspector, fit, cx)
                                            }),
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
                            .w(kit::scaled(fit.columns.aside))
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
            main_with_inspector(fit, bar, lead, notices, collection, content, inspector, cx)
        }
        None if inspector.is_some() => {
            main_with_inspector(fit, bar, lead, notices, None, content, inspector, cx)
        }
        None => v_flex()
            .id("screen-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when_some(scroll, |page, scroll| page.track_scroll(&scroll))
            .px_6()
            .pb_6()
            .pt_4()
            .gap_4()
            .children(lead)
            .children(noticed(notices, true))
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
                                .w(kit::scaled(fit.columns.aside))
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

/// The header: one line, a panel's tone apart from the ground under it.
/// From its start the way here, the title and the facts, which give way
/// in that order; at its end, at the width they need, the screen's
/// controls, the help button, the *more* menu and the actions. The tab
/// row of a place with tabs goes under it.
fn screen_header(header: Header, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let Header {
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
    let height = kit::scaled_px(t.bars.header);
    let compact = super::window_class(cx) == WindowClass::Narrow && !controls.is_empty();
    let start = kit::header_line(height, trail, title, facts, on_facts, super::facts_more(cx));
    let end = h_flex()
        .flex_none()
        .h_full()
        .gap_2()
        .children(controls)
        .child(help_button(help, cx))
        .children(more.map(kit::more_menu))
        // In a narrow window, beside the screen's own controls, an
        // action keeps its icon alone: the title needs the room.
        .children(actions.iter().map(|action| {
            if compact {
                kit::action_icon(action, cx)
            } else {
                kit::action(action, cx).into_any_element()
            }
        }));
    let row = h_flex()
        .flex_none()
        .w_full()
        .h(height)
        .px_4()
        .gap_3()
        .overflow_hidden()
        .child(start)
        .child(end)
        .tour_anchor(TourAnchor::Header, Side::Below, None);
    v_flex()
        .flex_none()
        .w_full()
        .child(row)
        .children(tabs.map(|tabs| div().px_4().child(super::place_tabs(tabs, cx))))
        .into_any_element()
}

/// The screen's one help button: its icon, and beside it the name of the
/// screen's tour while that is new. It opens the help menu, which starts
/// with what the screen says of itself.
fn help_button(help: Help, cx: &App) -> AnyElement {
    let words = super::bars(cx);
    let lines = help.lines;
    let open = move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
        crate::guide::open_help(lines.clone(), window, cx);
    };
    let icon = Icon::new(icons::Lucide::CircleQuestionMark);
    // A narrow window keeps the icon alone: the title needs the room,
    // and the tour's name is the menu's first row.
    let narrow = super::window_class(cx) == WindowClass::Narrow;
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

/// A video's stages as a strip: one row, a panel with a hairline under
/// it. What each stage shows in the room there is, the kit decides.
fn stepper(stages: Stages, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let height = kit::scaled_px(t.bars.strip);
    let on_pick = stages.on_pick;
    let current = stages.current;
    let items = stages
        .items
        .into_iter()
        .map(|item| {
            let stage = item.status.stage;
            let on_pick = Rc::clone(&on_pick);
            kit::StripStage {
                name: item.name,
                fact: item.note,
                state: item.status.state,
                current: stage == current,
                on_pick: (item.status.state != StageState::Locked).then(|| {
                    Rc::new(move |window: &mut Window, cx: &mut App| on_pick(stage, window, cx))
                        as Rc<dyn Fn(&mut Window, &mut App)>
                }),
            }
        })
        .collect();
    h_flex()
        .flex_none()
        .w_full()
        .h(height)
        .px_2()
        .bg(t.surface)
        .border_y(t.border_width)
        .border_color(t.border)
        .overflow_hidden()
        .child(kit::stage_strip(items, height - t.border_width * 2.))
        .tour_anchor(TourAnchor::Stages, Side::Below, None)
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
/// The toolbar as a bar: a line as high as the style's toolbar, a
/// hairline under it. What a screen puts in it that needs more than the
/// line (an estimate under an action) makes it taller, never cut.
fn toolbar_bar(toolbar: AnyElement, line: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let bar = h_flex()
        .relative()
        .flex_none()
        .min_h(kit::scaled(t.bars.toolbar))
        .px_4()
        // A line is as high as the bar and never wraps.
        .when(!line, |bar| bar.py_1())
        .items_center()
        .border_b(t.border_width)
        .border_color(t.border)
        .map(|bar| {
            if line {
                bar.child(toolbar)
            } else {
                bar.child(div().flex_1().min_w_0().child(toolbar))
            }
        })
        .tour_anchor(TourAnchor::Toolbar, Side::Below, None);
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
            let width = fit.main(inspector.is_some());
            #[cfg(feature = "showcase")]
            BEFORE_COLLECTION.set(0.);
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
                            .flex_shrink(1.)
                            .max_h(relative(TABLE_LEAD_AT_MOST))
                            .overflow_y_scroll()
                            .px_4()
                            .py_3()
                            .gap_2()
                            .border_b(t.border_width)
                            .border_color(t.border)
                            .children(lead)
                            .children(noticed(notices, false)),
                    )
                })
                .child(scenes::table(collection, content, width, cx))
        }
        collection => {
            let items = collection.map(|collection| collection_body(collection, cx));
            #[cfg(feature = "showcase")]
            BEFORE_COLLECTION.set(12.);
            v_flex()
                .id("screen-main")
                .flex_1()
                .min_w_0()
                .h_full()
                .children(bar)
                .child(
                    v_flex()
                        .id("screen-main-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px_4()
                        .pb_4()
                        .pt_3()
                        .gap_3()
                        .children(lead)
                        .children(noticed(notices, false))
                        .children(items)
                        .children(content),
                )
        }
    };
    // In a narrow window the inspector lies over the collection's right
    // side: it shows while an item is picked, and its own button or Esc
    // puts it away until the next pick.
    let over = fit.inspector_over() && inspector.is_some();
    if !over {
        return h_flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .child(main)
            .children(inspector.map(|inspector| inspector_column(inspector, fit, false, cx)))
            .into_any_element();
    }
    let closed = super::inspector_closed(cx);
    // A pick shows it again: a click on the collection, or the keys that
    // move the selection.
    let main = main.when(closed, |main| {
        main.on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, cx| {
            let picked = crate::tour::find(TourAnchor::Collection, window, cx)
                .is_some_and(|collection| collection.visible.contains(&event.position));
            if picked {
                super::open_inspector(cx);
            }
        })
        .on_key_down(|event: &KeyDownEvent, _, cx| {
            if matches!(
                event.keystroke.key.as_str(),
                "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
            ) {
                super::open_inspector(cx);
            }
        })
    });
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
        // Put away, it leaves a button at the corner it came from: a
        // screen whose inspector is a form, with nothing to pick yet,
        // still has a way back to it.
        .when(closed, |body| {
            body.child(
                div()
                    .absolute()
                    .top_2()
                    .right_2()
                    .rounded(t.radius)
                    .bg(t.surface)
                    .border(t.border_width)
                    .border_color(t.border)
                    .occlude()
                    .child(
                        kit::icon_button(
                            "inspector-open",
                            Icon::new(icons::Lucide::PanelRightOpen),
                            super::inspector_labels(cx).1,
                            kit::Rank::Quiet,
                        )
                        .on_click(|_, _, cx| super::open_inspector(cx)),
                    ),
            )
        })
        .children(
            inspector
                .filter(|_| !closed)
                .map(|inspector| inspector_column(inspector, fit, true, cx)),
        )
        .into_any_element()
}

/// The inspector in its column: a panel with a hairline at its left,
/// beside the collection, or over its right side (`over`) with the
/// button that puts it away.
fn inspector_column(inspector: Inspector, fit: Fit, over: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let footer = inspector.footer;
    let scroll = inspector.scroll;
    let sections: Vec<AnyElement> = inspector
        .sections
        .into_iter()
        .map(|section| kit::inspector_section(section, scroll.as_ref(), cx))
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
    v_flex()
        .w(kit::scaled(fit.inspector()))
        .h_full()
        .flex_none()
        .bg(t.surface)
        .border_l(t.border_width)
        .border_color(t.border)
        .when(over, |column| {
            // Over the collection it is an overlay's shadow that sets it
            // apart; it takes the clicks that land on it.
            column
                .absolute()
                .top_0()
                .right_0()
                .occlude()
                .shadow(kit::overlay_shadow())
        })
        .children(close)
        .child(
            v_flex()
                .id("inspector")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .when_some(scroll.clone(), |inspector, scroll| {
                    inspector.track_scroll(&scroll)
                })
                .p_4()
                .when(over, |inspector| inspector.pt_0())
                .gap_3()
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
                    (!sections.is_empty()).then(|| v_flex().flex_none().gap_4().children(sections)),
                ),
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
        .into_any_element()
}

fn inspector_body(inspector: Inspector, fit: Fit, cx: &App) -> AnyElement {
    let scroll = inspector.scroll;
    let columns = bardo_app::form_columns(fit.record());
    v_flex()
        .gap_4()
        .children(
            inspector
                .heading
                .map(|heading| kit::inspector_heading(heading, cx)),
        )
        .children(inspector.title)
        .children(
            inspector
                .form
                .map(|form| kit::form(form, columns, scroll.as_ref(), cx)),
        )
        .children(inspector.body)
        .children(
            inspector
                .sections
                .into_iter()
                .map(|section| kit::inspector_section(section, scroll.as_ref(), cx)),
        )
        .children(inspector.footer)
        .children(inspector.pinned)
        .tour_anchor(TourAnchor::Inspector, Side::Below, None)
        .into_any_element()
}

/// A grid or a feed, with its controls above.
fn collection_body(collection: Collection, cx: &App) -> AnyElement {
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
        scenes::gallery(collection.tiles, collection.upright, focus.as_ref(), cx)
    } else {
        v_flex()
            .gap_3()
            .children(
                collection
                    .tiles
                    .into_iter()
                    .map(|tile| row(tile, focus.as_ref(), false, cx)),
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
    // Where an item has a picture, every row keeps the picture's slot,
    // so the names line up.
    let pictured = collection.tiles.iter().any(|tile| tile.picture.is_some());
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
            .chain(std::iter::once(row(tile, focus.as_ref(), pictured, cx)))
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

/// A tile as a row, outside a collection.
pub(super) fn tile_row(tile: Tile, cx: &App) -> AnyElement {
    let pictured = tile.picture.is_some();
    row(tile, None, pictured, cx)
}

/// A tile as a row: title and state, then its line. With `pictured`, the
/// item's picture leads the row in a square slot (#402); an item without
/// one keeps the slot, empty.
fn row(tile: Tile, focus: Option<&FocusHandle>, pictured: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click;
    let chosen = kit::RowLook::on_screen(tile.selected, false, cx);
    let ring = focus
        .filter(|_| tile.selected)
        .map(|focus| kit::focus_ring_while(focus.clone(), t.focus, true));
    let picture = pictured.then(|| {
        div()
            .flex_none()
            .size(kit::fixed(ROW_PICTURE))
            .rounded(t.radius)
            .overflow_hidden()
            .bg(t.sunken)
            .children(tile.picture)
    });
    let lines = v_flex()
        .flex_1()
        .min_w_0()
        .gap(kit::scaled(2.))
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
        .children(tile.text.map(|text| {
            div()
                .text_caption()
                .text_color(t.text2)
                // Beside a picture the line is one: a long appearance
                // would push the rows apart.
                .when(pictured, |text| {
                    text.overflow_hidden().whitespace_nowrap().text_ellipsis()
                })
                .child(text)
        }))
        .children(
            tile.time
                .map(|time| div().text_caption().text_color(t.text2).child(time)),
        );
    kit::row(tile.id, chosen, cx)
        // The chosen row shows the keyboard's focus while the list holds
        // it: a ring of its own, outside the selection's edge.
        .children(ring)
        .child(
            h_flex()
                .min_w_0()
                .gap_2()
                .items_center()
                .children(picture)
                .child(lines),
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
fn section_tabs(sections: Sections, cx: &App) -> (AnyElement, Option<AnyElement>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Bancada's widths (the spec's table).
    const COLUMNS: Columns = Columns {
        navigation: 204.,
        rail: 48.,
        inspector: 372.,
        inspector_narrow: 320.,
        aside: 288.,
    };

    fn fit(window: f32, jobs_open: bool) -> Fit {
        Fit::of(
            Room {
                window,
                jobs_open,
                ..Room::default()
            },
            COLUMNS,
        )
    }

    /// Issue #404: the sidebar follows the window's room unless the
    /// profile asked for it always whole or always collapsed.
    #[test]
    fn the_sidebar_is_whole_or_a_rail_as_the_profile_asks() {
        use bardo_app::bardo_domain::SidebarMode;
        let fit = |window: f32, sidebar| {
            Fit::of(
                Room {
                    window,
                    sidebar,
                    ..Room::default()
                },
                COLUMNS,
            )
        };
        assert!(!fit(1260., SidebarMode::Automatic).rail);
        assert!(fit(640., SidebarMode::Automatic).rail);
        assert!(!fit(640., SidebarMode::Whole).rail);
        assert!(fit(1260., SidebarMode::Collapsed).rail);
        assert_eq!(fit(1260., SidebarMode::Collapsed).nav, COLUMNS.rail);
        // A collapsed sidebar leaves its room to the screen.
        assert!(
            fit(1260., SidebarMode::Collapsed).screen > fit(1260., SidebarMode::Automatic).screen
        );
    }

    /// Issue #402's acceptance: two columns at 1260 px, one at 640.
    #[test]
    fn a_form_beside_its_list_takes_two_columns_at_1260_and_one_at_640() {
        let wide = fit(1260., false).record();
        assert_eq!(wide, 1260. - 204. - LIST_WIDTH - 2. * RECORD_PAD);
        assert_eq!(bardo_app::form_columns(wide), 2);
        assert_eq!(bardo_app::form_columns(fit(640., false).record()), 1);
        // The jobs panel takes room: the form falls to one column before
        // its labels would be cut.
        for window in [640., 800., 960., 1100., 1260., 1920.] {
            for jobs in [false, true] {
                let room = fit(window, jobs).record();
                let columns = bardo_app::form_columns(room);
                assert!(
                    columns == 1 || room / 2. >= bardo_app::FORM_TWO_FROM / 2.,
                    "{window} {jobs}"
                );
            }
        }
    }

    /// Issue #551's forms with no list beside them (Settings): two
    /// columns from 1000 px of window, one at 640, and never a column
    /// narrower than half of what two ask for.
    #[test]
    fn a_form_on_a_page_takes_two_columns_at_1000_and_one_at_640() {
        assert_eq!(fit(1260., false).page(), PAGE_WIDTH);
        assert_eq!(bardo_app::form_columns(fit(1260., false).page()), 2);
        assert_eq!(fit(1000., false).page(), 1000. - 204. - 2. * RECORD_PAD);
        assert_eq!(bardo_app::form_columns(fit(1000., false).page()), 2);
        assert_eq!(bardo_app::form_columns(fit(640., false).page()), 1);
        for window in [640., 800., 960., 1100., 1260., 1920.] {
            for jobs in [false, true] {
                let room = fit(window, jobs).page();
                let columns = bardo_app::form_columns(room);
                assert!(
                    columns == 1 || room >= bardo_app::FORM_TWO_FROM,
                    "{window} {jobs}"
                );
            }
        }
    }

    #[test]
    fn a_wide_window_has_every_column_at_its_full_width() {
        for window in [1200., 1260., 1920.] {
            let fit = fit(window, false);
            assert!(
                !fit.rail && !fit.aside_under() && !fit.inspector_over(),
                "{window}"
            );
            assert_eq!(fit.nav, 204.);
            assert_eq!(fit.list(), LIST_WIDTH);
            assert_eq!(fit.inspector(), 372.);
            assert_eq!(fit.columns.aside, 288.);
            assert_eq!(fit.main(true), window - 204. - 372.);
        }
    }

    #[test]
    fn under_1200_the_aside_goes_under_and_the_inspector_narrows() {
        for window in [960., 1000., 1199.] {
            let fit = fit(window, false);
            assert!(
                !fit.rail && fit.aside_under() && !fit.inspector_over(),
                "{window}"
            );
            assert_eq!(fit.inspector(), 320.);
            assert_eq!(fit.list(), LIST_WIDTH);
            assert_eq!(fit.main(true), window - 204. - 320.);
        }
    }

    #[test]
    fn under_960_the_rail_shows_and_the_inspector_lies_over_the_collection() {
        for window in [640., 683., 768., 853., 959.] {
            let fit = fit(window, false);
            assert!(
                fit.rail && fit.aside_under() && fit.inspector_over(),
                "{window}"
            );
            assert_eq!(fit.screen, window - 48.);
            assert_eq!(fit.inspector(), 320.);
            // The collection keeps the screen's whole width under it.
            assert_eq!(fit.main(true), fit.screen);
        }
        let half = fit(640., false);
        assert_eq!(half.list(), COMPACT_LIST_WIDTH);
        // The record beside the list keeps a readable width.
        assert!(half.screen - half.list() >= 320.);
    }

    #[test]
    fn a_navigation_that_needs_more_than_the_style_gives_takes_it() {
        let wider = Fit::of(
            Room {
                nav: 236.,
                ..Room::default()
            },
            COLUMNS,
        );
        assert_eq!(wider.nav, 236.);
        assert_eq!(wider.screen, 1260. - 236.);
        // A rail is a rail, whatever the names need.
        let rail = Fit::of(
            Room {
                window: 640.,
                nav: 236.,
                ..Room::default()
            },
            COLUMNS,
        );
        assert_eq!(rail.nav, 48.);
    }

    #[test]
    fn the_jobs_panel_lies_over_the_screen_in_a_narrow_window() {
        assert!(!fit(1260., true).jobs_over);
        // Beside the screen it takes the room of a class or two.
        assert!(fit(1260., true).inspector_over());
        let narrow = fit(960., true);
        assert!(narrow.jobs_over);
        assert_eq!(narrow.screen, 960. - 204.);
        assert!(!narrow.inspector_over());
    }
}
