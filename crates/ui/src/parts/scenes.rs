//! The ready forms of a video's scenes (CONTEXT.md, "Scenes view"), which
//! every interface style draws from: the **table**, one row per scene with
//! its miniature, its text and its facts as columns, and the **gallery**,
//! one picture per scene in the video's shape with its text under it, to
//! which an arrangement adds the inspector beside them; and the
//! **reading view**, one row per scene read from top to bottom, where the
//! picked scene opens in place and holds what the inspector holds. An
//! arrangement places them; which one shows is not a screen's to ask.

use bardo_app::bardo_domain::ThemeFamily;
use bardo_app::{MiniatureSlots, Side, TourAnchor, gallery_card};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, FocusHandle, Hsla, KeyDownEvent, Pixels, SharedString, div, relative,
};

use super::{Collection, Inspector, Tile, take_keys};
use crate::appearance::look;
use crate::icons;
use crate::kit::Scrolls as _;
use crate::kit::{self, Spoken as _, TextRoles as _};
use crate::tour::Anchored as _;

const NUMBER_WIDTH: f32 = 24.;
const TIME_WIDTH: f32 = 84.;
const FACT_WIDTH: f32 = 104.;
const STATE_WIDTH: f32 = 96.;
/// The state's column in a theme whose text is monospaced: *To look at* and
/// the count under it take that much.
const STATE_WIDTH_MONOSPACED: f32 = 124.;
/// The line height of a state in its row, which may take two lines over its
/// count of notes.
const STATE_LEADING: f32 = 1.25;
/// Between two columns (`gap_3`) and at each end of a row (`px_4`).
const COLUMN_GAP: f32 = 12.;
const ROW_PADDING: f32 = 16.;
/// The least the text of a scene is given before a column gives way,
/// and the least it keeps beside the facts, which are worth less than a
/// narration that can be read.
const TEXT_AT_LEAST: f32 = 160.;
const TEXT_BESIDE_FACTS: f32 = 240.;
const HEAD_HEIGHT: f32 = 32.;
/// Rows the table always shows, however tall what leads the stage is.
const ROWS_AT_LEAST: f32 = 3.;
/// The same while a question over them waits for its answer.
const ROWS_UNDER_QUESTION: f32 = 1.;
/// The edge of a chosen picture in the gallery, and of a chosen row.
const CHOSEN_EDGE: f32 = 2.;
const CHOSEN_BAR: f32 = 3.;
/// The placeholder's icon.
const PLACEHOLDER: f32 = 14.;
/// The narrowest miniature slot that has room for its column's name.
const NAMED_SLOT_FROM: f32 = 64.;

/// What a table has to show beyond the text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Offered {
    numbered: bool,
    /// The width of the miniature's slot, when the rows have pictures.
    picture: Option<f32>,
    timed: bool,
    facts: usize,
    stated: bool,
}

/// The columns a table shows at a width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Columns {
    state: bool,
    time: bool,
    /// How many facts, from the first.
    facts: usize,
}

/// Which columns fit in `width`. Number, miniature and text always show.
/// Then, while the text keeps its least: the state, which says what the
/// row waits on; the time; and the facts from the first, which give way
/// from the last, only show while the text keeps more room than its
/// least, and never one alone (the state says more). What gives way
/// stays in the inspector beside the table.
fn columns(width: f32, state_width: f32, offered: Offered) -> Columns {
    let column = |own: f32| own + COLUMN_GAP;
    let mut room = width - 2. * ROW_PADDING - TEXT_AT_LEAST;
    if offered.numbered {
        room -= column(NUMBER_WIDTH);
    }
    if let Some(picture) = offered.picture {
        room -= column(picture);
    }
    let mut take = |wanted: bool, own: f32| {
        let fits = wanted && room >= column(own);
        if fits {
            room -= column(own);
        }
        fits
    };
    let state = take(offered.stated, state_width);
    let time = take(offered.timed, TIME_WIDTH);
    let beside = room - (TEXT_BESIDE_FACTS - TEXT_AT_LEAST);
    let facts = ((beside / column(FACT_WIDTH)).floor().max(0.) as usize).min(offered.facts);
    // One fact alone says less than the state beside it.
    let facts = if facts < 2 && facts < offered.facts {
        0
    } else {
        facts
    };
    Columns { state, time, facts }
}

/// How wide the state's column is in the theme's typeface.
fn state_width(cx: &App) -> f32 {
    if cx.theme().font_family.contains("Mono") {
        STATE_WIDTH_MONOSPACED
    } else {
        STATE_WIDTH
    }
}

/// The slot of a scene's miniature in a row: as high as the density's
/// row with a miniature allows, in the video's shape.
fn row_slot(upright: bool, cx: &App) -> (f32, f32) {
    let t = &look(cx).tokens;
    let height = t.miniatures.in_row(t.row_miniature_px);
    (MiniatureSlots::shaped(height, upright), height)
}

/// The table: the items as rows under their column names, the rows
/// scrolling under the names, then `after` (provenance of the whole
/// collection). What the keys over the rows do is a sentence of the
/// screen's help. It takes the height it is given, never less than a few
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
        upright,
        asked,
        ..
    } = collection;
    let after = (!after.is_empty()).then(|| v_flex().px_4().py_2().gap_2().children(after));
    let Some(first) = tiles.first() else {
        return v_flex()
            .id("table-empty")
            .flex_1()
            .min_h_0()
            .scrolls_y()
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
    let pictured = tiles.iter().any(|tile| tile.picture.is_some());
    let (slot_width, slot_height) = row_slot(upright, cx);
    let facts: Vec<(gpui_kit::SharedString, bool)> = first
        .facts
        .iter()
        .map(|fact| (fact.label.clone(), fact.numeric))
        .collect();
    let state_width = state_width(cx);
    let shown = columns(
        width,
        state_width,
        Offered {
            numbered,
            picture: pictured.then_some(slot_width),
            timed: first.time.is_some(),
            facts: facts.len(),
            stated: tiles.iter().any(|tile| tile.state.is_some()),
        },
    );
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
            // An upright slot is narrower than its name, which the
            // text's column says too ("Narration and picture").
            row.child(
                cell(slot_width)
                    .children((slot_width >= NAMED_SLOT_FROM).then(|| heading(headings.picture))),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(heading(headings.text)),
        )
        .when(shown.time, |row| {
            row.child(cell(TIME_WIDTH).child(heading(headings.time)))
        })
        .children(facts.iter().map(|(label, numeric)| {
            cell(FACT_WIDTH)
                .flex()
                .when(*numeric, |cell| cell.justify_end())
                .child(label.to_uppercase())
        }))
        .when(shown.state, |row| {
            row.child(cell(state_width).child(heading(headings.state)))
        });

    let mono = cx.theme().mono_font_family.clone();
    let focus = keys.as_ref().map(|keys| keys.focus.clone());
    let high_contrast = look(cx).theme.family() == ThemeFamily::HighContrast;
    let rows = tiles.into_iter().map(|tile| {
        let (at, name) = (tile.at(), tile.said());
        let Tile {
            id,
            selected,
            picture,
            number,
            time,
            title,
            text,
            state,
            noted,
            unseen,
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
            .h(t.row_miniature)
            .gap_3()
            .items_center()
            .text_body()
            .relative()
            .border_b(t.border_width)
            .border_color(t.border)
            .cursor_pointer()
            .map(|row| {
                if selected {
                    // The picked row is raised off the ground the table
                    // lies on, with the selection's edge at its start.
                    row.bg(t.raised)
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
                    // The eye goes under the number, which every width
                    // shows; the state keeps its room.
                    cell(NUMBER_WIDTH)
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .text_caption()
                        .text_color(t.text2)
                        .font_family(mono.clone())
                        .children(number)
                        .children(unseen.map(|says| kit::unseen_eye(says, cx))),
                )
            })
            .when(pictured, |row| {
                row.child(slot(picture, slot_width, slot_height, edge, cx))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .children(title.map(|title| div().font_semibold().truncate().child(title)))
                    .children(text.map(|text| {
                        h_flex()
                            .gap_1()
                            .min_w_0()
                            // High contrast says what is chosen without
                            // color too.
                            .children((selected && high_contrast).then(|| kit::chosen_mark(cx)))
                            .child(div().min_w_0().truncate().child(text))
                    }))
                    // The picture's prompt, on one line under the text.
                    .children(detail.map(|detail| {
                        div()
                            .truncate()
                            .text_caption()
                            .text_color(t.text2)
                            .child(detail)
                    })),
            )
            .when(shown.time, |row| {
                row.child(
                    cell(TIME_WIDTH)
                        .text_caption()
                        .text_color(t.text2)
                        .font_family(mono.clone())
                        .children(time),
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
            .when(shown.state, |row| {
                row.child(
                    cell(state_width)
                        .flex()
                        .flex_col()
                        .items_start()
                        // Two lines and a note fit in the lowest row.
                        .line_height(relative(STATE_LEADING))
                        .max_h_full()
                        .overflow_hidden()
                        .children(state.map(|state| kit::state_in_column(&state, cx)))
                        .children(noted.map(|noted| note_in_column(noted, cx))),
                )
            })
            .on_press(at, name, move |event, window, cx| {
                on_click(event, window, cx)
            })
    });

    let rows_at_least = if asked {
        ROWS_UNDER_QUESTION
    } else {
        ROWS_AT_LEAST
    };
    let scroll = keys.as_ref().and_then(|keys| keys.scroll.clone());
    take_keys(v_flex().id(id), keys)
        .debug_selector(|| "scene-table".to_owned())
        .flex_1()
        .min_h(kit::scaled(
            HEAD_HEIGHT + rows_at_least * t.row_miniature_px,
        ))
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
        .child(head.flex_none())
        .child(
            v_flex()
                .id("table-rows")
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .when_some(scroll, |rows, scroll| rows.track_scroll(&scroll))
                .children(rows)
                .children(after),
        )
        .tour_anchor(TourAnchor::Collection, Side::Below, None)
        .into_any_element()
}

/// The longest the reading view's text runs, in px at 100% interface
/// size: a measure that reads, in every style. Its rows are as wide, but
/// in a window from 1200 px, where they take the page's width (#985).
pub const READING_WIDTH: f32 = 680.;
/// The column of a row of the reading view that holds the scene's number
/// over its time span.
const READING_TIME_WIDTH: f32 = 74.;
/// An open scene's padding on each side.
const OPEN_PADDING: f32 = 16.;
/// The column an open scene of an upright video gives what leads it,
/// its pictures: two of them side by side stand about 250 px high.
const OPEN_PICTURES_WIDTH: f32 = 296.;

/// The ground around the rows of the reading view, on each side (`px_4`).
const ROWS_PADDING: f32 = 16.;
/// The gap between two columns of an open scene, as `gap_6` draws it.
const OPEN_GAP: f32 = 24.;
/// The least the column beside the pictures of a wide video's scene is.
const OPEN_REST_LEAST: f32 = 440.;
/// The least each of two columns beside an open scene's pictures is.
const OPEN_COLUMN_LEAST: f32 = 400.;
/// The least a row's prompt has beside its narration, which keeps the whole
/// measure: a wider window never cuts a narration a narrower one shows.
const ROW_PROMPT_LEAST: f32 = 280.;
/// Between the two, so they read as two columns.
const ROW_TEXTS_GAP: f32 = 24.;

/// How an open scene of the reading view shares its width, in px at 100%.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OpenColumns {
    /// What its pictures take, with the rest beside them; `None` where the
    /// rest goes under them.
    pictures: Option<f32>,
    /// The rest in two columns.
    two: bool,
}

impl OpenColumns {
    /// The columns of a scene in a view `room` wide, `None` where the view
    /// keeps to [`READING_WIDTH`].
    fn of(room: Option<f32>, upright: bool) -> Self {
        let Some(room) = room else {
            return Self {
                pictures: upright.then_some(OPEN_PICTURES_WIDTH),
                two: false,
            };
        };
        let inside = room - 2. * ROWS_PADDING - 2. * OPEN_PADDING;
        let pictures = if upright {
            OPEN_PICTURES_WIDTH
        } else {
            // As large as they were over the rest, or nearly.
            (inside - OPEN_GAP - OPEN_REST_LEAST).min(READING_WIDTH - 2. * OPEN_PADDING)
        };
        let rest = inside - pictures - OPEN_GAP;
        Self {
            pictures: Some(pictures),
            two: rest >= 2. * OPEN_COLUMN_LEAST + OPEN_GAP,
        }
    }
}

/// Whether a row of the reading view in a page `room` wide holds a scene's
/// prompt beside its narration, not under it, past the row's other parts
/// (its number, its state, and a miniature `slot` wide).
fn prompt_beside(room: Option<f32>, state_width: f32, slot: f32) -> bool {
    let others = READING_TIME_WIDTH + state_width + slot + 3. * ROW_GAP;
    room.is_some_and(|room| {
        let texts = room - 2. * ROWS_PADDING - 2. * OPEN_PADDING - others;
        texts >= READING_WIDTH + ROW_TEXTS_GAP + ROW_PROMPT_LEAST
    })
}

/// The gap between the parts of a row of the reading view (`gap_3`).
const ROW_GAP: f32 = 12.;

/// How many columns the form of an open scene takes: what a record's
/// form takes in the reading view's measure, less the open scene's
/// padding on each side.
fn open_form_columns() -> usize {
    bardo_app::form_columns(READING_WIDTH - 2. * OPEN_PADDING)
}

/// The reading view: the items as rows between rules, read from top to
/// bottom, each with its number over its time, its text over its detail
/// (a scene's narration over its prompt), its state and a small
/// miniature in the video's shape. The picked item is not a row: it is
/// open where its row was, holding everything `open`, the inspector,
/// holds (its heading, its form, its sections with their actions, its
/// footer and its pinned bar), so no inspector shows beside this view.
/// An open item the rows do not show (a filter hides it) stays open
/// under them. Then `after` (provenance of the whole collection). With a
/// `room` (px at 100%) the rows and what is open take all of it, and each
/// text in them keeps the measure (#985).
pub fn reading(
    collection: Collection,
    open: Option<Inspector>,
    after: Vec<AnyElement>,
    room: Option<f32>,
    cx: &App,
) -> AnyElement {
    let t = look(cx).tokens;
    let Collection {
        id,
        controls,
        tiles,
        empty,
        keys,
        upright,
        ..
    } = collection;
    let scroll = keys.as_ref().and_then(|keys| keys.scroll.clone());
    let focus = keys.as_ref().map(|keys| keys.focus.clone());
    let measure = kit::scaled(READING_WIDTH);
    let (slot_width, slot_height) = row_slot(upright, cx);
    let state_width = state_width(cx);
    let beside = prompt_beside(room, state_width, slot_width);
    let mono = cx.theme().mono_font_family.clone();
    let none = tiles.is_empty();
    let mut open = open;
    // What is open scrolls with the rows: what a tour lights in it is
    // brought into view by the rows' own scroll.
    let opened = |inspector: Inspector| {
        let columns = OpenColumns::of(room, upright);
        open_item(inspector, columns, scroll.as_ref(), focus.as_ref(), cx)
            .debug_selector(|| "reading-open".to_owned())
            .when(room.is_none(), |open| open.max_w(measure))
            .into_any_element()
    };
    let mut rows: Vec<AnyElement> = Vec::new();
    for (place, tile) in tiles.into_iter().enumerate() {
        if tile.selected
            && let Some(inspector) = open.take()
        {
            rows.push(opened(inspector));
            continue;
        }
        let (at, name) = (tile.at(), tile.said());
        let Tile {
            id,
            picture,
            number,
            time,
            title,
            text,
            state,
            noted,
            unseen,
            failed,
            attention,
            detail,
            on_click,
            ..
        } = tile;
        let edge = if failed {
            t.danger
        } else if attention {
            t.info
        } else {
            t.border
        };
        rows.push(
            h_flex()
                .id(id)
                .debug_selector(move || format!("reading-row-{place}"))
                .flex_none()
                .w_full()
                .when(room.is_none(), |row| row.max_w(measure))
                .min_h(t.row_miniature)
                .py_2()
                // Inset like the open scene (#659): the hover and focus
                // ground keeps a margin around the number and the
                // miniature, and both line up with what is open.
                .px(kit::scaled(OPEN_PADDING))
                .gap_3()
                .items_center()
                .text_body()
                .border_b(t.border_width)
                .border_color(t.border)
                .cursor_pointer()
                .hover(|row| row.bg(t.hover))
                .child(
                    v_flex()
                        .w(kit::scaled(READING_TIME_WIDTH))
                        .flex_none()
                        .font_family(mono.clone())
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .children(number.map(|number| div().font_semibold().child(number)))
                                .children(unseen.map(|says| kit::unseen_eye(says, cx))),
                        )
                        .children(time.map(|time| {
                            div()
                                .text_caption()
                                .text_color(t.text2)
                                .whitespace_nowrap()
                                .child(time)
                        })),
                )
                .child({
                    let said = v_flex()
                        .debug_selector(move || format!("reading-text-{place}"))
                        .map(|said| match beside {
                            true => said.flex_none().w(measure),
                            false => said.flex_1(),
                        })
                        .min_w_0()
                        .max_w(measure)
                        .children(title.map(|title| div().font_semibold().truncate().child(title)))
                        // A text that is read keeps two lines.
                        .children(text.map(|text| div().line_clamp(2).text_ellipsis().child(text)));
                    let detail = detail.map(|detail| {
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .map(|line| {
                                if beside {
                                    line.line_clamp(2).text_ellipsis()
                                } else {
                                    line.truncate()
                                }
                            })
                            .child(detail)
                    });
                    let texts = h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(kit::scaled(ROW_TEXTS_GAP))
                        .items_center();
                    if beside {
                        // Both columns keep their place in a row with no prompt.
                        texts.child(said).child(
                            div()
                                .debug_selector(move || format!("reading-prompt-{place}"))
                                .flex_1()
                                .min_w_0()
                                .max_w(measure)
                                .children(detail),
                        )
                    } else {
                        texts.child(said.children(detail))
                    }
                })
                .map(|row| {
                    let state = state.map(|state| {
                        div()
                            .flex_none()
                            .max_w(kit::scaled(state_width))
                            .overflow_hidden()
                            .child(kit::state_in_column(&state, cx))
                            .children(noted.map(|noted| note_in_column(noted, cx)))
                    });
                    if beside {
                        // One width in every row, so the prompts line up.
                        row.child(
                            h_flex()
                                .flex_none()
                                .w(kit::scaled(state_width))
                                .justify_end()
                                .children(state),
                        )
                    } else {
                        row.children(state)
                    }
                })
                .child(slot(picture, slot_width, slot_height, edge, cx))
                .on_press(at, name, {
                    // The scene that was open closes as this one opens,
                    // and the rows move: the picked one is kept in view.
                    let scroll = scroll.clone();
                    move |event, window, cx| {
                        on_click(event, window, cx);
                        if let Some(scroll) = &scroll {
                            scroll.scroll_to_item(place);
                        }
                    }
                })
                .into_any_element(),
        );
    }
    // Open, and not among the rows on screen.
    let apart = open.map(opened);
    let after = (!after.is_empty()).then(|| v_flex().max_w(measure).py_3().gap_2().children(after));
    take_keys(v_flex().id(id), keys)
        .flex_1()
        .min_h_0()
        .w_full()
        .when(!controls.is_empty(), |column| {
            column.child(
                h_flex()
                    .flex_none()
                    .max_w(measure)
                    .px_4()
                    .py_2()
                    .gap_2()
                    .items_center()
                    .children(controls),
            )
        })
        .child(
            // The rows are this element's own children, in order: the
            // screen scrolls to one by its place among them.
            v_flex()
                .id("reading-rows")
                .flex_1()
                .min_h_0()
                .scrolls_y()
                .when_some(scroll, |rows, scroll| rows.track_scroll(&scroll))
                .px_4()
                .pb_4()
                .children(rows)
                .when(none, |column| {
                    column.child(div().max_w(measure).py_2().children(empty))
                })
                .children(apart)
                .children(after),
        )
        .tour_anchor(TourAnchor::Collection, Side::Below, None)
        .into_any_element()
}

/// Which sections of an open item go in the second of its two columns:
/// those that say so ([`crate::parts::InspectorSection::second`]), or the
/// last half where none does.
fn second_column(said: &[bool]) -> Vec<bool> {
    if said.contains(&true) {
        return said.to_vec();
    }
    let from = said.len().div_ceil(2);
    (0..said.len()).map(|ix| ix >= from).collect()
}

/// The open item of the reading view: on the style's ground for what is
/// open ([`kit::opened`]), everything its inspector holds, in the order
/// the inspector shows it. What leads an upright video's scene (its
/// pictures, before the first section a rule sets apart) stands beside
/// the rest, so the pictures keep about the
/// size they have in an inspector; a wide video's sections are one
/// column, but where the view takes the page's width (`columns`). It is
/// what a tour lights as the inspector.
fn open_item(
    inspector: Inspector,
    columns: OpenColumns,
    scroll: Option<&gpui_kit::ScrollHandle>,
    focus: Option<&FocusHandle>,
    cx: &App,
) -> Div {
    let t = look(cx).tokens;
    let Inspector {
        title,
        body,
        footer,
        pinned,
        heading,
        sections,
        form,
        ..
    } = inspector;
    // What leads a scene (its pictures, and why one failed) comes
    // before the first section a rule sets apart.
    let lead = sections
        .iter()
        .position(|section| section.ruled)
        .unwrap_or(sections.len());
    let beside = columns.pictures.is_some() && lead > 0 && lead < sections.len();
    let seconds: Vec<bool> = sections[lead..]
        .iter()
        .map(|section| section.second)
        .collect();
    let seconds = second_column(&seconds);
    // The first section of a column has nothing over it to stand apart from.
    let mut sections = sections;
    if beside {
        sections[lead].ruled = false;
        if columns.two
            && let Some(first) = seconds.iter().position(|second| *second)
        {
            sections[lead + first].ruled = false;
        }
    }
    let mut sections: Vec<AnyElement> = sections
        .into_iter()
        .enumerate()
        .map(|(ix, section)| kit::inspector_section(section, ix, scroll, cx))
        .collect();
    // Sections stand farther apart than what one holds.
    let measure = kit::scaled(READING_WIDTH);
    let column = || v_flex().flex_1().min_w_0().max_w(measure).gap_4();
    let sections = if let Some(pictures) = columns.pictures
        && beside
    {
        let rest = sections.split_off(lead);
        let (others, rest): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .zip(seconds)
            .partition(|(_, second)| columns.two && *second);
        let [rest, others] =
            [rest, others].map(|part| part.into_iter().map(|(section, _)| section));
        Some(
            h_flex()
                .flex_none()
                .items_start()
                .gap_6()
                .child(
                    v_flex()
                        .flex_none()
                        .w(kit::scaled(pictures))
                        .gap_4()
                        .children(sections),
                )
                .child(column().children(rest))
                .when(others.len() > 0, |row| row.child(column().children(others)))
                .into_any_element(),
        )
    } else if sections.is_empty() {
        None
    } else {
        Some(
            v_flex()
                .flex_none()
                .max_w(measure)
                .gap_4()
                .children(sections)
                .into_any_element(),
        )
    };
    let foot = |part: AnyElement| {
        div()
            .flex_none()
            .pt_2()
            .border_t(t.border_width)
            .border_color(t.border)
            .child(part)
    };
    // The keyboard's focus is a ring around what is open, while the
    // rows hold it.
    let [first, last] = crate::tour::scrolls(scroll);
    let ring = focus.map(|focus| kit::focus_ring_while(focus.clone(), t.focus, true));
    div().flex_none().w_full().py_2().child(
        kit::opened(cx)
            .relative()
            .p_4()
            .gap_3()
            // A key a control of the open scene leaves alone stops
            // here: under it, ↑, ↓ and Enter would step to another
            // scene or accept what is shown.
            .on_key_down(|event: &KeyDownEvent, _, cx| {
                if !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "up" | "down" | "enter")
                {
                    cx.stop_propagation();
                }
            })
            .children(ring)
            .child(first)
            .children(heading.map(|heading| kit::inspector_heading(heading, cx)))
            .children(title)
            .children(form.map(|form| {
                let form = kit::form(form, open_form_columns(), scroll, cx);
                v_flex().w_full().max_w(measure).child(form)
            }))
            .children(body)
            .children(sections)
            .children(footer.map(foot))
            .children(pinned.map(foot))
            .child(last)
            .tour_anchor(TourAnchor::Inspector, Side::Above, None),
    )
}

/// A scene's miniature in its slot, in the video's shape: the picture,
/// or the placeholder's mark on the sunken tone.
fn slot(picture: Option<AnyElement>, width: f32, height: f32, edge: Hsla, cx: &App) -> Div {
    let t = &look(cx).tokens;
    div()
        .w(kit::scaled(width))
        .h(kit::scaled(height))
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
        .map(|slot| match picture {
            Some(picture) => slot.child(div().absolute().inset_0().child(picture)),
            None => slot.child(
                Icon::new(icons::Lucide::Image)
                    .size(kit::scaled(PLACEHOLDER))
                    .text_color(t.text2),
            ),
        })
}

/// What a check noted on an item, on one line: the ink of a warning for a
/// serious note, the quieter one otherwise. The words say it too.
fn note_line(noted: (kit::Tone, SharedString), cx: &App) -> Div {
    note(noted, cx).truncate()
}

/// The same under a state in a narrow column: it goes on to a second line,
/// so the count is whole in a wide typeface too.
fn note_in_column(noted: (kit::Tone, SharedString), cx: &App) -> Div {
    note(noted, cx).line_clamp(2).text_ellipsis()
}

fn note((tone, said): (kit::Tone, SharedString), cx: &App) -> Div {
    let quiet = look(cx).tokens.text2;
    div()
        .max_w_full()
        .text_caption()
        .text_color(match tone {
            kit::Tone::Warning => tone.ink(cx),
            _ => quiet,
        })
        .child(said)
}

/// The edge that marks the selected row.
fn selection_bar(color: Hsla) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(kit::scaled(CHOSEN_BAR))
        .bg(color)
}

/// What stands between two cards of the gallery, in px at 100%.
const GALLERY_GAP: f32 = 12.;

/// The gallery: one picture per item in the video's shape (`upright` or
/// wide), at the style's size for a picture under review, wrapping into
/// rows; under each its number, its time (or its state, while it waits
/// on the user) and its text. With a `room`, the cards of a row share all
/// of it instead (`gallery_card`).
pub fn gallery(
    tiles: Vec<Tile>,
    upright: bool,
    room: Option<Pixels>,
    focus: Option<&FocusHandle>,
    cx: &App,
) -> AnyElement {
    let slots = look(cx).tokens.miniatures;
    let height = slots.gallery(upright);
    let whole = MiniatureSlots::shaped(height, upright);
    let gap = kit::scaled_px(GALLERY_GAP);
    let size = room.map_or((whole, height), |room| {
        let width = gallery_card(room.into(), whole, gap.into());
        (width, (width * height / whole).round())
    });
    h_flex()
        .flex_wrap()
        .items_start()
        .gap(gap)
        .children((tiles.into_iter()).map(|tile| card(tile, upright, size, focus, cx)))
        .into_any_element()
}

/// A tile of the gallery: its picture in front, then one line with its
/// number, marks and time, and its text. The chosen one has the
/// selection's ring around the picture; one with something left says so
/// in place of its time, after the dot of its tone when it waits on the
/// user.
fn card(
    tile: Tile,
    upright: bool,
    (width, height): (f32, f32),
    focus: Option<&FocusHandle>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let (at, name) = (tile.at(), tile.said());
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
    let marked = kit::RowLook::on_screen(tile.selected, false, cx).marked;
    // The keyboard's focus is a ring outside the chosen picture's edge;
    // the picture clips what it holds, so the ring belongs to a box
    // around it.
    let ring = focus
        .filter(|_| tile.selected)
        .map(|focus| kit::focus_ring_while(focus.clone(), t.focus, true));
    let waits = tile.state.as_ref().filter(|state| state.pending);
    let mono = cx.theme().mono_font_family.clone();
    // A picture under review keeps its px at every interface size.
    let picture = div()
        .relative()
        .flex_none()
        .w(kit::fixed(width))
        .h(kit::fixed(height))
        .child(
            div()
                .size_full()
                .relative()
                .overflow_hidden()
                .rounded(t.radius_lg)
                .bg(t.sunken)
                .border(if tile.selected {
                    kit::fixed(CHOSEN_EDGE)
                } else {
                    t.border_width
                })
                .border_color(edge)
                .flex()
                .items_center()
                .justify_center()
                .map(|slot| match tile.picture {
                    Some(picture) => slot.child(div().absolute().inset_0().child(picture)),
                    None => slot.child(
                        Icon::new(icons::Lucide::Image)
                            .size(kit::scaled(PLACEHOLDER))
                            .text_color(t.text2),
                    ),
                }),
        )
        .children(ring);
    let caption = h_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .items_center()
        .children(marked.then(|| kit::chosen_mark(cx)))
        .children(tile.number.map(|number| {
            div()
                .flex_none()
                .text_caption()
                .font_semibold()
                .text_color(t.text)
                .font_family(mono.clone())
                .child(number)
        }))
        .children(tile.marks)
        .children(tile.unseen.map(|says| kit::unseen_eye(says, cx)))
        // The state is never cut: with no room beside the marks it takes the
        // next line.
        .flex_wrap()
        .map(|line| match waits {
            Some(state) => line.child(kit::state(state, cx).ml_auto()),
            None => line.children(tile.time.map(|time| {
                div()
                    .flex_none()
                    .ml_auto()
                    .text_caption()
                    .text_color(t.text2)
                    .font_family(mono.clone())
                    .child(time)
            })),
        });
    v_flex()
        .id(tile.id)
        .flex_none()
        .w(kit::fixed(width))
        .gap_1()
        .cursor_pointer()
        .child(picture)
        .child(caption)
        .children(
            tile.noted
                .map(|noted| h_flex().justify_end().child(note_line(noted, cx))),
        )
        .children(
            tile.title
                .map(|title| div().text_body().font_semibold().truncate().child(title)),
        )
        .children(tile.text.map(|text| {
            div()
                .text_body()
                .text_color(t.text)
                .line_clamp(if upright { 3 } else { 2 })
                .text_ellipsis()
                .child(text)
        }))
        .on_press(at, name, move |event, window, cx| {
            on_click(event, window, cx)
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wide video's scenes: the miniature's slot is 96 wide.
    const SCENES: Offered = Offered {
        numbered: true,
        picture: Some(96.),
        timed: true,
        facts: 4,
        stated: true,
    };
    /// An upright video's: the slot is 30 wide.
    const UPRIGHT: Offered = Offered {
        picture: Some(30.),
        ..SCENES
    };

    fn shown(state: bool, time: bool, facts: usize) -> Columns {
        Columns { state, time, facts }
    }

    /// An open scene in a page as wide as Caderno leaves it at 1199, 1200,
    /// 1260, 1599 and 1920 px of window.
    #[test]
    fn an_open_scene_uses_the_width_of_its_page() {
        let of = |room, upright| {
            let columns = OpenColumns::of(room, upright);
            (columns.pictures, columns.two)
        };
        assert_eq!(of(None, true), (Some(OPEN_PICTURES_WIDTH), false));
        assert_eq!(of(None, false), (None, false));
        for (room, two) in [(964., false), (1024., false), (1363., true), (1684., true)] {
            assert_eq!(of(Some(room), true), (Some(OPEN_PICTURES_WIDTH), two));
        }
        // A wide picture grows to the size it had over the rest.
        assert_eq!(of(Some(964.), false), (Some(436.), false));
        assert_eq!(of(Some(1024.), false), (Some(496.), false));
        assert_eq!(of(Some(1363.), false), (Some(648.), false));
        assert_eq!(of(Some(1684.), false), (Some(648.), true));
    }

    #[test]
    fn a_section_goes_in_the_column_it_names_or_the_last_half_do() {
        assert_eq!(second_column(&[false, true, false]), [false, true, false]);
        assert_eq!(second_column(&[false; 3]), [false, false, true]);
        assert_eq!(second_column(&[false]), [false]);
    }

    #[test]
    fn a_prompt_stands_beside_its_narration_where_both_have_room() {
        assert!(!prompt_beside(None, STATE_WIDTH, 96.));
        assert!(!prompt_beside(Some(1024.), STATE_WIDTH, 30.));
        assert!(prompt_beside(Some(1363.), STATE_WIDTH, 30.));
        assert!(prompt_beside(Some(1363.), STATE_WIDTH, 96.));
    }

    #[test]
    fn a_wide_table_shows_every_column() {
        // Beside the inspector in a 1920 px window.
        assert_eq!(columns(1344., STATE_WIDTH, SCENES), shown(true, true, 4));
    }

    #[test]
    fn facts_give_way_from_the_last() {
        assert_eq!(columns(1083., STATE_WIDTH, SCENES), shown(true, true, 3));
        assert_eq!(columns(968., STATE_WIDTH, SCENES), shown(true, true, 3));
        assert_eq!(columns(967., STATE_WIDTH, SCENES), shown(true, true, 2));
        assert_eq!(columns(852., STATE_WIDTH, SCENES), shown(true, true, 2));
    }

    #[test]
    fn a_single_fact_gives_way_to_the_state() {
        assert_eq!(columns(851., STATE_WIDTH, SCENES), shown(true, true, 0));
        let one = Offered { facts: 1, ..SCENES };
        assert_eq!(columns(851., STATE_WIDTH, one), shown(true, true, 1));
    }

    #[test]
    fn the_design_window_shows_state_and_time_and_no_fact() {
        // 1280 wide: 704 beside the navigation and the inspector.
        assert_eq!(columns(704., STATE_WIDTH, SCENES), shown(true, true, 0));
        assert_eq!(columns(704., STATE_WIDTH, UPRIGHT), shown(true, true, 0));
    }

    #[test]
    fn the_time_gives_way_before_the_state() {
        // 1000 wide: 476 beside the navigation and the narrow inspector.
        assert_eq!(columns(476., STATE_WIDTH, SCENES), shown(true, false, 0));
        // An upright video's slot leaves the time its room.
        assert_eq!(columns(476., STATE_WIDTH, UPRIGHT), shown(true, true, 0));
    }

    #[test]
    fn a_monospaced_theme_gives_the_state_its_words_before_the_time() {
        let mono = STATE_WIDTH_MONOSPACED;
        assert_eq!(columns(704., mono, SCENES), shown(true, true, 0));
        assert_eq!(columns(476., mono, UPRIGHT), shown(true, false, 0));
    }

    #[test]
    fn number_picture_and_text_always_show() {
        assert_eq!(columns(400., STATE_WIDTH, SCENES), shown(false, false, 0));
        assert_eq!(columns(0., STATE_WIDTH, SCENES), shown(false, false, 0));
    }

    #[test]
    fn the_text_keeps_its_room_beside_the_facts() {
        // One fact more would leave the text under 240.
        let room = |shown: Columns| {
            let fixed = 2. * ROW_PADDING
                + NUMBER_WIDTH
                + 96.
                + 2. * COLUMN_GAP
                + f32::from(u8::from(shown.state)) * (STATE_WIDTH + COLUMN_GAP)
                + f32::from(u8::from(shown.time)) * (TIME_WIDTH + COLUMN_GAP)
                + shown.facts as f32 * (FACT_WIDTH + COLUMN_GAP);
            move |width: f32| width - fixed
        };
        for width in (300..1500).step_by(7) {
            let width = width as f32;
            let shown = columns(width, STATE_WIDTH, SCENES);
            let text = room(shown)(width);
            if shown.facts > 0 {
                assert!(text >= TEXT_BESIDE_FACTS, "{width}: {text}");
            } else if shown.state || shown.time {
                assert!(text >= TEXT_AT_LEAST, "{width}: {text}");
            }
        }
    }

    #[test]
    fn a_table_with_nothing_to_state_or_time_keeps_its_facts() {
        let plain = Offered {
            timed: false,
            stated: false,
            ..SCENES
        };
        assert_eq!(columns(704., STATE_WIDTH, plain), shown(false, false, 2));
    }
}
