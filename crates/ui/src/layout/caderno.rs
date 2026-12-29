//! Caderno, the third interface style (#406): the video as a document
//! read from top to bottom. No panels and no cards: the ground
//! everywhere, a rule between two things, white space around them. The
//! navigation is a column of text with no icons; in a narrow window it
//! collapses to a menu button that opens the column over the screen. A
//! screen's header stands on the ground, a video's stages are names
//! between two rules, and a page's text keeps to the style's measure
//! (680 px). A video's scenes are read as rows, the picked one open in
//! place ([`crate::parts::scenes::reading`]). What goes in the columns is
//! every style's ([`super::common`]): its columns are docked like
//! Bancada's ([`Frame::Docked`]), and the style's values draw them with
//! no ground of their own.

mod videos;

use bardo_app::{Side, TourAnchor};
use gpui_kit::component::{Icon, Selectable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, DispatchPhase, KeyDownEvent, MouseButton, MouseMoveEvent, Window, canvas, div,
};

use crate::appearance::look;
use crate::icons;
use crate::kit;
use crate::kit::Scrolls as _;
use crate::parts::{Header, Navigation, ScreenParts, Stages};
use crate::tour::Anchored as _;

pub(super) use videos::{featured_video, video_table};

use super::common::{self, Fit, Frame, NavRows};

/// The padding around the navigation's rows: a step of the spacing
/// scale.
const NAV_PAD: f32 = 12.;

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
    let row = h_flex()
        .size_full()
        .items_start()
        .bg(t.app)
        .text_color(t.text);
    if !fit.rail {
        return row
            .child(column(navigation, fit.nav, false, cx))
            .child(area)
            .children(beside)
            .into_any_element();
    }
    // Collapsed, the navigation is a menu button; open, its column lies
    // over the screen until a place is picked or it is put away.
    let open = super::navigation_menu_open(cx);
    let whole = super::room(cx).nav.max(fit.columns.navigation);
    let over = open.then(|| {
        let mut navigation = navigation;
        navigation.each_a_stop();
        let pick = navigation.on_pick.clone();
        navigation.on_pick = std::rc::Rc::new(move |place, window, cx| {
            super::close_navigation_menu(cx);
            pick(place, window, cx);
        });
        (
            // A press beside the column puts it away, unless a tour
            // holds it open to light a place.
            kit::behind(
                div()
                    .id("nav-menu-away")
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    // Beside the strip, whose button puts it away too.
                    .left(kit::scaled(fit.nav))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        super::close_navigation_menu(cx);
                    }),
                super::navigation_menu_focus(cx),
            ),
            // What holds the menu has the keyboard as it opens: the arrows
            // go from there to its rows.
            common::walked(div(), &navigation)
                .id("nav-menu-column")
                .absolute()
                .top_0()
                .left(kit::scaled(fit.nav))
                .h_full()
                .occlude()
                .when_some(super::navigation_menu_focus(cx), |column, focus| {
                    column.track_focus(&focus)
                })
                .child(column(navigation, whole, true, cx)),
        )
    });
    let (away, over) = over.unzip();
    div()
        .relative()
        .size_full()
        // Esc puts the open column away before anything under it takes
        // the key.
        .when(open, |shell| {
            shell.capture_key_down(|event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.as_str() == "escape"
                    && !event.keystroke.modifiers.modified()
                    && super::close_navigation_menu(cx)
                {
                    cx.stop_propagation();
                }
            })
        })
        .child(
            row.child(menu_strip(fit, open, cx))
                .child(area)
                .children(beside),
        )
        .children(away)
        .children(over)
        .into_any_element()
}

/// The collapsed navigation: a strip with the button that opens the
/// column over the screen, and closes it again.
fn menu_strip(fit: Fit, open: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let (open_name, close_name) = super::navigation_menu_labels(cx);
    let (icon, name) = if open {
        (icons::Lucide::X, close_name)
    } else {
        (icons::Lucide::Menu, open_name)
    };
    // Pressed, its name would come back over what the press did (#937).
    let pressed = super::navigation_menu_pressed(cx);
    let left = canvas(
        |bounds, _, _| bounds,
        move |button, _, window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && !button.contains(&event.position) {
                    super::leave_navigation_menu_button(cx);
                }
            });
        },
    );
    v_flex()
        .w(kit::scaled(fit.nav))
        .h_full()
        .flex_none()
        .items_center()
        // In line with the header's row.
        .child(
            h_flex()
                .debug_selector(|| "nav-menu".into())
                .relative()
                .h(kit::scaled(t.bars.header))
                .items_center()
                .child(
                    kit::icon_button("nav-menu", Icon::new(icon), name, kit::Rank::Quiet)
                        .tipped(!pressed)
                        .with_button(move |button| button.selected(open))
                        .on_click(|_, window, cx| super::toggle_navigation_menu(window, cx)),
                )
                .when(pressed, |button| {
                    button.child(left.absolute().top_0().left_0().size_full())
                }),
        )
        .when(open, |strip| {
            strip.child(
                div()
                    .flex_1()
                    .w_full()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        super::close_navigation_menu(cx);
                    }),
            )
        })
        .into_any_element()
}

/// The width the whole navigation takes, in px at 100% interface size:
/// the style's, or what its longest row needs when that is more.
pub(super) fn navigation_width(nav: &Navigation, window: &Window, cx: &App) -> f32 {
    let need = 2. * NAV_PAD + common::nav_text_row_width(nav, window, cx);
    need.ceil().max(look(cx).tokens.columns.navigation)
}

/// The width the navigation takes on screen, whole or as its menu
/// button's strip.
#[cfg(feature = "showcase")]
pub(super) fn navigation_on_screen(cx: &App) -> f32 {
    fit(cx).nav
}

/// The navigation as a column of text, `width` wide: the places by
/// section, which scroll, and the pinned ones at its foot in the
/// caption's size. It stands on the ground with no rule; over the screen
/// (`over`) it has a rule at its side and an overlay's shadow. Under a
/// terminal or a high contrast theme it is outlined.
fn column(nav: Navigation, width: f32, over: bool, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let (groups, pinned) = common::nav_rows_as(&nav, false, NavRows::Text, cx);
    common::walked(v_flex(), &nav)
        .w(kit::scaled(width))
        .h_full()
        .flex_none()
        .bg(t.app)
        .map(|column| {
            if t.open_outline {
                column.border(t.border_width).border_color(t.frame)
            } else if over {
                column.border_r(t.border_width).border_color(t.border)
            } else {
                column
            }
        })
        .when(over, |column| column.shadow(kit::overlay_shadow()))
        .child(common::fading(
            v_flex()
                .id("nav-groups")
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .track_scroll(&nav.scroll)
                .px_3()
                .pb_3()
                .children(groups),
            &nav,
            12.,
            t.app,
        ))
        .child(v_flex().px_3().pb_3().children(pinned))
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

/// The header on the ground, then a video's stages as names between two
/// rules; a toolbar stays a bar under them.
fn top(header: Header, stages: Option<Stages>, fit: Fit, cx: &App) -> Vec<AnyElement> {
    std::iter::once(common::screen_header(header, fit, cx))
        .chain(stages.map(|stages| strip(stages, cx)))
        .collect()
}

/// A video's stages: one row of names on the ground, a rule over it and
/// one under it. What each stage shows in the room there is, the kit
/// decides.
fn strip(stages: Stages, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let height = kit::scaled_px(t.bars.strip);
    h_flex()
        .debug_selector(|| "stage-strip".into())
        .flex_none()
        .w_full()
        .h(height)
        .px_2()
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
    use super::super::common::{COMPACT_LIST_WIDTH, Fit, Frame, PAGE_PAD, PAGE_WIDTH, RECORD_PAD};
    use bardo_app::Columns;

    /// Caderno's widths (the spec's table).
    const COLUMNS: Columns = Columns {
        navigation: 236.,
        rail: 48.,
        inspector: 372.,
        inspector_narrow: 320.,
        aside: 240.,
        aside_filled: None,
        page: 680.,
    };

    fn fit(window: f32, jobs_open: bool) -> Fit {
        Fit::of(
            Room {
                window,
                jobs_open,
                nav: 236.,
                ..Room::default()
            },
            COLUMNS,
            Frame::Docked,
        )
    }

    #[test]
    fn the_navigation_is_a_column_of_text_and_a_menu_button_in_a_narrow_window() {
        let wide = fit(1260., false);
        assert!(!wide.rail);
        assert_eq!(wide.nav, 236.);
        assert_eq!(wide.screen, 1260. - 236.);
        let narrow = fit(640., false);
        assert!(narrow.rail);
        assert_eq!(narrow.nav, 48.);
        assert_eq!(narrow.screen, 640. - 48.);
    }

    /// A page's text keeps to 680 px; a record beside its list has what
    /// is left of it inside its padding.
    #[test]
    fn a_page_s_text_keeps_to_the_style_s_measure() {
        let wide = fit(1260., false);
        assert_eq!(wide.measure(), 680.);
        assert_eq!(wide.page(), 680.);
        assert!(wide.measure() < PAGE_WIDTH);
        assert_eq!(wide.record(), 680. - 2. * RECORD_PAD);
        // A window with less than the measure gives what it has.
        let narrow = fit(640., false);
        assert_eq!(narrow.page(), 640. - 48. - 2. * PAGE_PAD);
        assert_eq!(
            narrow.record(),
            narrow.screen - COMPACT_LIST_WIDTH - 2. * RECORD_PAD
        );
    }

    #[test]
    fn the_aside_stands_beside_the_content_from_a_wide_window() {
        assert!(fit(1260., false).aside(false).is_some());
        assert!(fit(1100., false).aside(false).is_none());
        assert!(fit(640., false).aside(false).is_none());
    }

    #[test]
    fn a_form_never_gets_a_column_narrower_than_half_of_what_two_ask_for() {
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
}
