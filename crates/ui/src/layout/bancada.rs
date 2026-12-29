//! Bancada, the first interface style: a studio tool for long sessions.
//! It starts as the arrangement of the retired Workspace layout: a sidebar
//! with the project's places and the global library, with jobs, costs, the
//! guide and settings pinned at its foot; each screen's header on top, the
//! project stages as a stepper under it; a collection (or a feed) with the
//! inspector in a right column, or a list beside the record it opens. A
//! video's scenes are the table or the gallery of [`crate::parts::scenes`]
//! under their toolbar, with the inspector, drawn from its sections,
//! beside either (issue #401). Its columns are docked panels
//! ([`Frame::Docked`]); what goes in them is every style's
//! ([`super::common`]).

mod videos;

use bardo_app::{Side, TourAnchor};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Window};

use crate::appearance::look;
use crate::kit;
use crate::kit::Scrolls as _;
use crate::parts::{Header, Navigation, ScreenParts, Stages};
use crate::tour::Anchored as _;

pub(super) use videos::{featured_video, video_table};

use super::common::{self, Fit, Frame};

/// What a row of the navigation is made of, in px at 100% interface size:
/// the padding around the rows, a row's own on each side, its icon, and
/// the gap between its parts. All steps of the spacing scale.
const NAV_PAD: f32 = 8.;

pub(super) fn fit(cx: &App) -> Fit {
    Fit::on_screen(Frame::Docked, cx)
}

pub(super) fn shell(
    navigation: Navigation,
    screen: AnyElement,
    jobs: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let fit = fit(cx);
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

/// The width the whole sidebar takes, in px at 100% interface size: the
/// style's, or what its longest row needs when that is more.
pub(super) fn navigation_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
    let need = 2. * NAV_PAD + common::nav_row_width(nav, window, cx);
    need.ceil().max(look(cx).tokens.columns.navigation)
}

/// The width the sidebar takes on screen, whole or as a rail.
#[cfg(feature = "showcase")]
pub(super) fn navigation_on_screen(cx: &App) -> f32 {
    fit(cx).nav
}

/// The places by section (the project's, then the global library), with
/// the pinned ones at the foot: a panel with a hairline at its right. As
/// a rail of icons in a narrow window.
fn sidebar(nav: Navigation, fit: Fit, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let (groups, pinned) = common::nav_rows(&nav, fit.rail, cx);
    common::walked(v_flex(), &nav)
        .w(kit::scaled(fit.nav))
        .h_full()
        .flex_none()
        .bg(t.surface)
        .border_r(t.border_width)
        .border_color(t.border)
        .child(common::fading(
            v_flex()
                .id("nav-groups")
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .track_scroll(&nav.scroll)
                .px_2()
                .pb_2()
                .children(groups),
            &nav,
            8.,
            t.surface,
        ))
        .child(
            v_flex()
                .p_2()
                .border_t(t.border_width)
                .border_color(t.border)
                .children(pinned),
        )
        .into_any_element()
}

/// The width of the page's content column, in px at 100% (#698).
pub(super) fn page_measure(cx: &App) -> f32 {
    fit(cx).measure()
}

/// How many columns the fields of a record's form take beside its list
/// (#402): two when the width allows, one below.
pub(super) fn form_columns(cx: &App) -> usize {
    bardo_app::form_columns(fit(cx).record())
}

pub(super) fn page_form_columns(cx: &App) -> usize {
    bardo_app::form_columns(fit(cx).place(super::place_split(cx)))
}

/// The room of a record in one column beside a list of cards.
pub(super) fn record_beside_cards(cx: &App) -> Option<f32> {
    fit(cx).record_beside_cards()
}

/// What an item that fills the width beside its list has, in px at 100%.
pub(super) fn filled_record(cx: &App) -> f32 {
    fit(cx).filled_record()
}

/// How wide each column of a place of Settings split in two is.
pub(super) fn place_columns(cx: &App) -> Option<f32> {
    fit(cx).place_columns()
}

pub(super) fn place_beside(cx: &App) -> bool {
    fit(cx).place_beside()
}

pub(super) fn page_cards_in_row(gap: f32, count: usize, cx: &App) -> usize {
    bardo_app::cards_in_row(fit(cx).place(super::place_split(cx)), gap, count)
}

pub(super) fn screen(parts: ScreenParts, cx: &App) -> AnyElement {
    common::screen(parts, fit(cx), top, cx)
}

/// The header, then a video's stages as a strip of their own; a toolbar
/// stays a bar under them.
fn top(header: Header, stages: Option<Stages>, fit: Fit, cx: &App) -> Vec<AnyElement> {
    std::iter::once(common::screen_header(header, fit, cx))
        .chain(stages.map(|stages| stepper(stages, cx)))
        .collect()
}

/// A video's stages as a strip: one row, a panel with a hairline under
/// it. What each stage shows in the room there is, the kit decides.
fn stepper(stages: Stages, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let height = kit::scaled_px(t.bars.strip);
    h_flex()
        .debug_selector(|| "stage-strip".into())
        .flex_none()
        .w_full()
        .h(height)
        .px_2()
        .bg(t.surface)
        .border_y(t.border_width)
        .border_color(t.border)
        .overflow_hidden()
        .child(kit::stage_strip(
            common::strip_stages(stages),
            height - t.border_width * 2.,
        ))
        .tour_anchor(TourAnchor::Stages, Side::Below, None)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::super::Room;
    use super::super::common::{
        COMPACT_LIST_WIDTH, Fit, Frame, LIST_WIDTH, PAGE_PAD, PAGE_WIDTH, RECORD_PAD,
    };
    use bardo_app::Columns;

    /// Bancada's widths (the spec's table).
    const COLUMNS: Columns = Columns {
        navigation: 204.,
        rail: 48.,
        inspector: 372.,
        inspector_narrow: 320.,
        aside: 288.,
        aside_filled: None,
        page: 920.,
    };

    fn fit(window: f32, jobs_open: bool) -> Fit {
        Fit::of(
            Room {
                window,
                jobs_open,
                ..Room::default()
            },
            COLUMNS,
            Frame::Docked,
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
                Frame::Docked,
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
        assert_eq!(fit(1000., false).page(), 1000. - 204. - 2. * PAGE_PAD);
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
                !fit.rail && fit.aside(false).is_some() && !fit.inspector_over(),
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
                !fit.rail && fit.aside(false).is_none() && !fit.inspector_over(),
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
                fit.rail && fit.aside(false).is_none() && fit.inspector_over(),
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
            Frame::Docked,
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
            Frame::Docked,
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
