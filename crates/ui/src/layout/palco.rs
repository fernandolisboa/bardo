//! Palco, the second interface style (#405): the picture in front, in
//! the open project's color. The navigation is a card that floats over a
//! ground tinted with the accent; each screen's header stands on that
//! ground, a video's stages under it, and the stage's toolbar as a bar
//! of its own over what it works on. A list, the inspector and a table of scenes are floating
//! cards ([`Frame::Floating`]); a page's aside goes under its content,
//! as cards like the content's. What goes in the columns is every
//! style's ([`super::common`]); the shapes (round buttons, the corners,
//! the shadow of a card in a light theme) come with the style's values.

mod videos;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Window, div};

use crate::appearance::look;
use crate::kit;
use crate::kit::Scrolls as _;
use crate::parts::{Header, Navigation, ScreenParts, Stages};

pub(super) use videos::{featured_video, video_table};

use super::common::{self, Fit, Frame, GUTTER};

/// The padding around the navigation's rows, inside its card: a step of
/// the spacing scale.
const NAV_PAD: f32 = 8.;

pub(super) fn fit(cx: &App) -> Fit {
    Fit::on_screen(Frame::Floating, cx)
}

pub(super) fn shell(
    navigation: Navigation,
    screen: AnyElement,
    jobs: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let fit = fit(cx);
    let gutter = kit::scaled(GUTTER);
    let (area, beside) = super::screen_area(screen, jobs, fit.jobs_over);
    h_flex()
        .size_full()
        .items_start()
        .bg(t.app)
        .text_color(t.text)
        // The ground shows around the navigation; the screen brings the
        // gutter between the two.
        .child(
            div()
                .flex_none()
                .h_full()
                .pl(gutter)
                .py(gutter)
                .child(navigation_card(navigation, fit, cx)),
        )
        .child(area)
        .children(beside)
        .into_any_element()
}

/// The width the whole navigation takes, in px at 100% interface size:
/// the style's, or what its longest row needs when that is more.
pub(super) fn navigation_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
    let need = 2. * NAV_PAD + common::nav_row_width(nav, window, cx);
    need.ceil().max(look(cx).tokens.columns.navigation)
}

/// The width the navigation's card takes on screen, whole or as a rail.
#[cfg(feature = "showcase")]
pub(super) fn navigation_on_screen(cx: &App) -> f32 {
    fit(cx).nav
}

/// The navigation as a floating card: the places by section, which
/// scroll, and the pinned ones at its foot under a rule. As a rail of
/// icons in a narrow window.
fn navigation_card(nav: Navigation, fit: Fit, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let (groups, pinned) = common::nav_rows(&nav, fit.rail, cx);
    common::walked(kit::floating(cx), &nav)
        .w(kit::scaled(fit.nav))
        .h_full()
        .overflow_hidden()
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

/// How many columns the fields of a record's form take beside its list:
/// two when the width allows, one below.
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

/// The header on the ground, then a video's stages. The toolbar is a bar
/// of its own under them, as in every style (#900): in the strip's row it
/// took the names of most stages.
fn top(header: Header, stages: Option<Stages>, fit: Fit, cx: &App) -> Vec<AnyElement> {
    std::iter::once(common::screen_header(header, fit, cx))
        .chain(stages.map(|stages| strip(stages, cx)))
        .collect()
}

/// A video's stages on the ground, each a round button.
fn strip(stages: Stages, cx: &App) -> AnyElement {
    use crate::tour::Anchored as _;
    use bardo_app::{Side, TourAnchor};
    let t = &look(cx).tokens;
    let height = kit::scaled_px(t.bars.strip);
    h_flex()
        .debug_selector(|| "stage-strip".into())
        .relative()
        .flex_none()
        .w_full()
        .h(height)
        .px(kit::scaled(common::PAGE_PAD))
        .overflow_hidden()
        .child(kit::stage_strip(common::strip_stages(stages), height))
        .tour_anchor(TourAnchor::Stages, Side::Below, None)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::super::Room;
    use super::super::common::{Fit, Frame, GUTTER, LIST_WIDTH, PAGE_PAD, PAGE_WIDTH, RECORD_PAD};
    use bardo_app::Columns;

    /// Palco's widths (the spec's table).
    const COLUMNS: Columns = Columns {
        navigation: 212.,
        rail: 56.,
        inspector: 330.,
        inspector_narrow: 300.,
        aside: 0.,
        aside_filled: Some(280.),
        page: 920.,
    };

    fn fit(window: f32, jobs_open: bool) -> Fit {
        Fit::of(
            Room {
                window,
                jobs_open,
                nav: 212.,
                ..Room::default()
            },
            COLUMNS,
            Frame::Floating,
        )
    }

    #[test]
    fn the_ground_around_the_navigation_is_not_the_screen_s() {
        let wide = fit(1260., false);
        assert!(!wide.rail);
        assert_eq!(wide.nav, 212.);
        assert_eq!(wide.screen, 1260. - 212. - GUTTER);
        let narrow = fit(640., false);
        assert!(narrow.rail);
        assert_eq!(narrow.nav, 56.);
        assert_eq!(narrow.screen, 640. - 56. - GUTTER);
    }

    #[test]
    fn the_main_column_leaves_the_ground_around_the_inspector_s_card() {
        let wide = fit(1260., false);
        assert!(!wide.inspector_over());
        assert_eq!(wide.inspector(), 330.);
        assert_eq!(
            wide.main(true),
            wide.screen - PAGE_PAD - GUTTER - 330. - GUTTER
        );
        assert_eq!(wide.main(false), wide.screen - PAGE_PAD - GUTTER);
        // Under an inspector that lies over, the column keeps its room.
        let narrow = fit(640., false);
        assert!(narrow.inspector_over());
        assert_eq!(narrow.inspector(), 300.);
        assert_eq!(narrow.main(true), narrow.screen - PAGE_PAD - GUTTER);
    }

    #[test]
    fn the_aside_stands_beside_a_page_that_fills_and_under_any_other() {
        for window in [640., 960., 1260., 1920.] {
            assert!(fit(window, false).aside(false).is_none(), "{window}");
        }
        // Just over 1200 the featured video needs all of it.
        for window in [640., 960., 1199., 1200., 1231.] {
            assert_eq!(fit(window, false).aside(true), None, "{window}");
        }
        for window in [1232., 1260., 1599., 1600., 1920.] {
            assert_eq!(fit(window, false).aside(true), Some(280.), "{window}");
        }
        // The open jobs panel takes the room of the class under it.
        assert_eq!(fit(1500., true).aside(true), None);
        // A navigation as wide as a monospace family needs leaves the
        // content too little beside the aside.
        let wide_names = Fit {
            screen: 900.,
            ..fit(1260., false)
        };
        assert_eq!(wide_names.aside(true), None);
    }

    /// The forms keep the columns Bancada gives them: two at 1260 px,
    /// one at 640, and never a column narrower than half of what two ask
    /// for.
    #[test]
    fn a_form_takes_two_columns_at_1260_and_one_at_640() {
        let wide = fit(1260., false);
        assert_eq!(
            wide.record(),
            wide.screen - LIST_WIDTH - PAGE_PAD - 2. * RECORD_PAD
        );
        assert_eq!(bardo_app::form_columns(wide.record()), 2);
        assert_eq!(wide.page(), PAGE_WIDTH);
        assert_eq!(bardo_app::form_columns(wide.page()), 2);
        assert_eq!(bardo_app::form_columns(fit(640., false).record()), 1);
        assert_eq!(bardo_app::form_columns(fit(640., false).page()), 1);
        for window in [640., 800., 960., 1100., 1260., 1920.] {
            for jobs in [false, true] {
                let fit = fit(window, jobs);
                for room in [fit.record(), fit.page()] {
                    let columns = bardo_app::form_columns(room);
                    assert!(
                        columns == 1 || room >= bardo_app::FORM_TWO_FROM,
                        "{window} {jobs}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_jobs_panel_lies_over_the_screen_in_a_narrow_window() {
        assert!(!fit(1260., true).jobs_over);
        assert!(fit(960., true).jobs_over);
    }
}
