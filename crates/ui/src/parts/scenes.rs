//! The ready forms of a video's scenes (CONTEXT.md, "Scenes view"), which
//! every interface style draws from: the **table**, one row per scene with
//! its facts as columns, and the **gallery**, one card per scene with the
//! picture in front. An arrangement places them and puts the inspector
//! beside them; which one shows is not a screen's to ask.

use bardo_app::bardo_domain::ThemeFamily;
use bardo_app::{Side, TourAnchor};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, FocusHandle, Hsla, div, hsla};

use super::{Collection, Tile, take_keys};
use crate::appearance::look;
use crate::guide;
use crate::icons;
use crate::kit::{self, TextRoles as _};
use crate::tour::Anchored as _;

const ROW_HEIGHT: f32 = 48.;
const THUMB_WIDTH: f32 = 72.;
const THUMB_HEIGHT: f32 = 40.;
const NUMBER_WIDTH: f32 = 24.;
const TIME_WIDTH: f32 = 84.;
const FACT_WIDTH: f32 = 112.;
/// Between two columns (`gap_3`) and at each end of a row (`px_4`).
const COLUMN_GAP: f32 = 12.;
const ROW_PADDING: f32 = 16.;
/// The least the text of a scene is given before a column gives way.
const TEXT_AT_LEAST: f32 = 140.;
const DETAIL_AT_LEAST: f32 = 160.;
const HEAD_HEIGHT: f32 = 32.;
/// Rows the table always shows, however tall what leads the stage is.
const ROWS_AT_LEAST: f32 = 3.;

/// What a table has to show beyond the number, the picture and the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offered {
    numbered: bool,
    pictured: bool,
    timed: bool,
    detailed: bool,
    facts: usize,
    stated: bool,
}

/// The columns a table shows at a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Columns {
    time: bool,
    /// How many facts, from the first.
    facts: usize,
    /// The state of each row (or, with nothing to state, its marks) in
    /// one column, in place of facts.
    status: bool,
    detail: bool,
}

/// Which columns fit in `width`, giving way from the right, the least
/// needed first: the detail, then the facts from the last. A single fact
/// says less than the row's state, so when fewer than two facts fit (and
/// not all of them) the state stands in their place, and the time gives
/// way to it. Number, picture and text always show. What gives way stays
/// in the inspector beside the table.
fn columns(width: f32, offered: Offered) -> Columns {
    let column = |own: f32| own + COLUMN_GAP;
    let mut room = width - 2. * ROW_PADDING - TEXT_AT_LEAST;
    if offered.numbered {
        room -= column(NUMBER_WIDTH);
    }
    if offered.pictured {
        room -= column(THUMB_WIDTH);
    }
    let time = column(TIME_WIDTH);
    let fact = column(FACT_WIDTH);
    let fitting = |room: f32| ((room / fact).floor().max(0.) as usize).min(offered.facts);
    let timed = offered.timed && room >= time;
    let beside_time = if timed { room - time } else { room };
    let facts = fitting(beside_time);
    if facts == offered.facts || facts >= 2 {
        let left = beside_time - facts as f32 * fact;
        let status = offered.facts == 0 && offered.stated && left >= fact;
        let left = if status { left - fact } else { left };
        return Columns {
            time: timed,
            facts,
            status,
            detail: offered.detailed && facts == offered.facts && left >= column(DETAIL_AT_LEAST),
        };
    }
    let status = offered.stated && room >= fact;
    Columns {
        time: timed && (!status || beside_time >= fact),
        facts: if offered.stated { 0 } else { facts },
        status,
        detail: false,
    }
}

/// The table: the items as rows under their column names, the rows
/// scrolling under the names, then `after` (provenance of the whole
/// collection). What the keys over the rows do sits behind an ⓘ at the end
/// of the names. It takes the height it is given, never less than a few
/// rows, and shows the columns that fit in `width` ([`columns`]).
pub fn table(collection: Collection, after: Vec<AnyElement>, width: f32, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let Collection {
        id,
        controls,
        tiles,
        empty,
        headings,
        keys,
        ..
    } = collection;
    let hint = keys
        .as_ref()
        .and_then(|keys| keys.hint.clone())
        .map(|hint| guide::keys_info("table-keys", hint));
    let after = (!after.is_empty()).then(|| v_flex().px_4().py_2().gap_2().children(after));
    let Some(first) = tiles.first() else {
        return v_flex()
            .id("table-empty")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_4()
            .py_2()
            .gap_2()
            .when(!controls.is_empty(), |column| {
                column.child(h_flex().gap_2().items_center().children(controls))
            })
            .children(empty)
            .children(after)
            .tour_anchor(TourAnchor::Collection, Side::Below, None)
            .into_any_element();
    };
    let numbered = first.number.is_some();
    let pictured = first.picture.is_some() || tiles.iter().any(|tile| tile.picture.is_some());
    let timed = first.time.is_some();
    let detailed = tiles.iter().any(|tile| tile.detail.is_some());
    let facts: Vec<(gpui_kit::SharedString, bool)> = first
        .facts
        .iter()
        .map(|fact| (fact.label.clone(), fact.numeric))
        .collect();
    let shown = columns(
        width,
        Offered {
            numbered,
            pictured,
            timed,
            detailed,
            facts: facts.len(),
            stated: tiles
                .iter()
                .any(|tile| tile.status.is_some() || !tile.marks.is_empty()),
        },
    );
    let timed = shown.time;
    let detailed = shown.detail;
    let stated = shown.status;
    let facts = &facts[..shown.facts];

    let cell = |width: f32| div().w(kit::scaled(width)).flex_none();
    let heading = |text: Option<gpui_kit::SharedString>| {
        text.map(|text| text.to_uppercase()).unwrap_or_default()
    };
    let head = h_flex()
        .px_4()
        .h(kit::scaled(HEAD_HEIGHT))
        .gap_3()
        .items_center()
        .text_caption()
        .font_semibold()
        .text_color(t.text2)
        .border_b(t.border_width)
        .border_color(t.border)
        .when(numbered, |row| row.child(cell(NUMBER_WIDTH).child("#")))
        .when(pictured, |row| {
            row.child(cell(THUMB_WIDTH).child(heading(headings.picture)))
        })
        .when(timed, |row| {
            row.child(cell(TIME_WIDTH).child(heading(headings.time)))
        })
        .child(div().flex_1().min_w_0().child(heading(headings.text)))
        .when(detailed, |row| {
            row.child(div().flex_1().min_w_0().child(heading(headings.detail)))
        })
        .children(facts.iter().map(|(label, numeric)| {
            cell(FACT_WIDTH)
                .flex()
                .when(*numeric, |cell| cell.justify_end())
                .child(label.to_uppercase())
        }))
        .when(stated, |row| row.child(cell(FACT_WIDTH)));

    let mono = cx.theme().mono_font_family.clone();
    let focus = keys.as_ref().map(|keys| keys.focus.clone());
    let high_contrast = look(cx).theme.family() == ThemeFamily::HighContrast;
    let rows = tiles.into_iter().map(|tile| {
        let Tile {
            id,
            selected,
            picture,
            number,
            time,
            title,
            text,
            status,
            marks,
            failed,
            attention,
            detail,
            facts,
            on_click,
            ..
        } = tile;
        let edge = if failed {
            t.danger
        } else if attention {
            // To review is the info tone; the accent is what is chosen.
            t.info
        } else {
            t.border
        };
        h_flex()
            .id(id)
            .flex_none()
            .px_4()
            .h(kit::scaled(ROW_HEIGHT))
            .gap_3()
            .items_center()
            .text_body()
            .relative()
            .border_b(t.border_width)
            .border_color(t.border)
            .cursor_pointer()
            .map(|row| {
                if selected {
                    row.bg(t.selected)
                        .child(selection_bar(t.accent))
                        // The keyboard's focus is a ring of its own; in
                        // a table it sits just inside the row.
                        .children(
                            focus
                                .clone()
                                .map(|focus| kit::focus_ring_while(focus, t.focus, false)),
                        )
                } else {
                    row.hover(|row| row.bg(t.hover))
                }
            })
            .when(numbered, |row| {
                row.child(
                    cell(NUMBER_WIDTH)
                        .text_caption()
                        .text_color(t.text2)
                        .font_family(mono.clone())
                        .children(number),
                )
            })
            .when(pictured, |row| {
                row.child(
                    div()
                        .w(kit::scaled(THUMB_WIDTH))
                        .h(kit::scaled(THUMB_HEIGHT))
                        .flex_none()
                        .relative()
                        .overflow_hidden()
                        .rounded(t.radius)
                        .bg(t.sunken)
                        .border(t.border_width)
                        .border_color(edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|thumb| match picture {
                            Some(picture) => thumb.child(div().absolute().inset_0().child(picture)),
                            None => thumb.child(
                                Icon::new(icons::Lucide::Image)
                                    .size(kit::scaled(14.))
                                    .text_color(t.text2),
                            ),
                        }),
                )
            })
            .when(timed, |row| {
                row.child(
                    cell(TIME_WIDTH)
                        .text_caption()
                        .text_color(t.text2)
                        .font_family(mono.clone())
                        .children(time),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .children(title.map(|title| {
                        h_flex()
                            .gap_1()
                            .min_w_0()
                            // High contrast says what is chosen without
                            // color too.
                            .children((selected && high_contrast).then(|| kit::chosen_mark(cx)))
                            .child(div().font_semibold().truncate().child(title))
                    }))
                    .children(text.map(|text| div().truncate().child(text))),
            )
            .when(detailed, |row| {
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.text2)
                        .children(detail),
                )
            })
            .children(facts.into_iter().take(shown.facts).map(|fact| {
                cell(FACT_WIDTH)
                    .flex()
                    .min_w_0()
                    .overflow_hidden()
                    .when(fact.numeric, |cell| {
                        cell.justify_end().font_family(mono.clone())
                    })
                    .child(fact.value)
            }))
            // What the scene waits for or, with nothing to say, its marks.
            .when(stated, |row| {
                row.child(
                    cell(FACT_WIDTH)
                        .flex()
                        .overflow_hidden()
                        .map(|cell| match status {
                            Some(status) => cell.child(status),
                            None => cell.child(h_flex().gap_1().children(marks)),
                        }),
                )
            })
            .on_click(move |event, window, cx| on_click(event, window, cx))
    });

    let scroll = keys.as_ref().map(|keys| keys.scroll.clone());
    take_keys(v_flex().id(id), keys)
        .flex_1()
        .min_h(kit::scaled(HEAD_HEIGHT + ROWS_AT_LEAST * ROW_HEIGHT))
        .w_full()
        .when(!controls.is_empty(), |table| {
            table.child(
                h_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .children(controls),
            )
        })
        .child(head.flex_none().children(hint))
        .child(
            v_flex()
                .id("table-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .when_some(scroll, |rows, scroll| rows.track_scroll(&scroll))
                .children(rows)
                .children(after),
        )
        .tour_anchor(TourAnchor::Collection, Side::Below, None)
        .into_any_element()
}

/// The edge that marks the selected row.
fn selection_bar(color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(kit::scaled(3.))
        .bg(color)
}

/// The gallery: the items as cards, `columns` to a row.
pub fn gallery(
    tiles: Vec<Tile>,
    columns: u16,
    focus: Option<&FocusHandle>,
    cx: &App,
) -> AnyElement {
    div()
        .grid()
        .grid_cols(columns)
        .gap_3()
        .children(tiles.into_iter().map(|tile| card(tile, focus, cx)))
        .into_any_element()
}

/// A tile as a card: its picture with the number, time and state over
/// it, then its marks and two lines of text.
fn card(tile: Tile, focus: Option<&FocusHandle>, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click;
    let edge = if tile.selected {
        t.accent
    } else if tile.failed {
        t.danger
    } else if tile.attention {
        t.info
    } else {
        t.frame
    };
    // Over a picture, in every theme.
    let scrim = hsla(0., 0., 0., 0.62);
    let overlay = |text| {
        div()
            .absolute()
            .px(kit::scaled(6.))
            .rounded(t.radius)
            .bg(scrim)
            .text_color(gpui_kit::white())
            .text_caption()
            .font_family(cx.theme().mono_font_family.clone())
            .child(text)
    };
    let marked = kit::RowLook::on_screen(tile.selected, false, cx).marked;
    // The keyboard's focus is a ring outside the chosen card's edge; the
    // card clips what it holds, so the ring belongs to a box around it.
    let ring = focus
        .filter(|_| tile.selected)
        .map(|focus| kit::focus_ring_while(focus.clone(), t.focus, true));
    let card = v_flex()
        .id(tile.id)
        .min_w_0()
        .bg(t.surface)
        .border(if tile.selected {
            kit::fixed(2.)
        } else {
            t.border_width
        })
        .border_color(edge)
        .rounded(t.radius_lg)
        .overflow_hidden()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w_full()
                .aspect_ratio(16. / 9.)
                .bg(t.sunken)
                .overflow_hidden()
                .children(
                    tile.picture
                        .map(|picture| div().absolute().inset_0().child(picture)),
                )
                .children(tile.number.map(|number| overlay(number).top_2().left_2()))
                .children(tile.time.map(|time| overlay(time).bottom_2().left_2()))
                .children(
                    tile.status
                        .map(|status| div().absolute().top_2().right_2().child(status)),
                ),
        )
        .child(
            h_flex()
                .p_2()
                .gap_2()
                .items_start()
                .child(h_flex().flex_none().gap_1().children(tile.marks))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .children(tile.title.map(|title| {
                            h_flex()
                                .gap_1()
                                .children(marked.then(|| kit::chosen_mark(cx)))
                                .child(div().text_body().font_semibold().child(title))
                        }))
                        .children(tile.text.map(|text| {
                            div().text_body().line_clamp(2).text_ellipsis().child(text)
                        })),
                ),
        )
        .on_click(move |event, window, cx| on_click(event, window, cx));
    div()
        .relative()
        .min_w_0()
        .child(card)
        .children(ring)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENES: Offered = Offered {
        numbered: true,
        pictured: true,
        timed: true,
        detailed: true,
        facts: 4,
        stated: true,
    };

    fn shown(time: bool, facts: usize, status: bool, detail: bool) -> Columns {
        Columns {
            time,
            facts,
            status,
            detail,
        }
    }

    #[test]
    fn a_wide_table_shows_every_column() {
        assert_eq!(columns(1100., SCENES), shown(true, 4, false, true));
        // The detail gives way first, and the facts all stay.
        assert_eq!(columns(900., SCENES), shown(true, 4, false, false));
    }

    #[test]
    fn facts_give_way_from_the_last() {
        assert_eq!(columns(800., SCENES), shown(true, 3, false, false));
        assert_eq!(columns(700., SCENES), shown(true, 2, false, false));
    }

    #[test]
    fn fewer_than_two_facts_become_the_state_and_the_time_gives_way_to_it() {
        assert_eq!(columns(600., SCENES), shown(true, 0, true, false));
        assert_eq!(columns(480., SCENES), shown(false, 0, true, false));
    }

    #[test]
    fn number_picture_and_text_always_show() {
        assert_eq!(columns(400., SCENES), shown(true, 0, false, false));
        assert_eq!(columns(300., SCENES), shown(false, 0, false, false));
        assert_eq!(columns(0., SCENES), shown(false, 0, false, false));
    }

    #[test]
    fn a_table_without_facts_states_each_row_when_there_is_room() {
        let plain = Offered { facts: 0, ..SCENES };
        assert_eq!(columns(700., plain), shown(true, 0, true, true));
        assert_eq!(columns(480., plain), shown(true, 0, false, false));
    }

    #[test]
    fn a_single_fact_shows_when_it_fits() {
        let one = Offered {
            facts: 1,
            stated: false,
            ..SCENES
        };
        assert_eq!(columns(640., one), shown(true, 1, false, false));
        let unstated = Offered {
            stated: false,
            ..SCENES
        };
        assert_eq!(columns(600., unstated), shown(true, 1, false, false));
    }
}
