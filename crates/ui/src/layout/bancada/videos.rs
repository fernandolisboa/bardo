//! Bancada's videos (#400, docs/design/styles.md, section 3): the video
//! a screen features, as a panel with its miniature beside what it is and
//! what moves it on, and a list of videos as a table with a miniature per
//! row.

use bardo_app::{StageState, TextRole, WindowClass};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, Pixels, SharedString, Window, div, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout::{self, common};
use crate::parts::{FeaturedVideo, VideoTable, VideoTile};

/// The stage's column of a table of videos, in px at 100% interface
/// size: as wide as the widest state said under a line of stages, no
/// narrower than a line of nine segments reads and no wider than the
/// column was before it was measured (#640).
const STAGE_LEAST: f32 = 140.;
const STAGE_MOST: f32 = 200.;
/// The next step's column: a step in a few lines of caption over its
/// button, with its estimate beside it.
const NEXT_COLUMN: f32 = 196.;
/// Between the step and its button (`gap_1`).
const NEXT_GAP: f32 = 4.;

/// A small caption over a part, as the navigation's: semibold, quiet, in
/// capitals.
fn caption(text: &SharedString, cx: &App) -> impl IntoElement {
    div()
        .text_caption()
        .font_semibold()
        .text_color(look(cx).tokens.text2)
        .child(text.to_uppercase())
}

/// The featured video: the miniature's slot, and beside it the caption,
/// the title as display, the facts, the stages with their names, then
/// the next step with its actions and, at the right, where its stage
/// stands. In a narrow window the slot is a row's, and the stages lose
/// their names.
pub(in crate::layout) fn featured_video(video: FeaturedVideo, cx: &App) -> AnyElement {
    let untold = video.state.is_none();
    let t = &look(cx).tokens;
    let narrow = layout::window_class(cx) == WindowClass::Narrow;
    let slot = if narrow {
        t.miniatures.in_row(t.row_miniature_px)
    } else {
        t.miniatures.featured
    };
    let next = v_flex()
        .gap_2()
        .child(
            div()
                .text_body()
                .text_color(if video.to_do { t.text } else { t.text2 })
                .child(video.next),
        )
        .child(
            h_flex()
                .gap_3()
                .flex_wrap()
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .children(video.actions.iter().map(|action| kit::action(action, cx))),
                )
                .children(video.state.map(|state| {
                    div()
                        .max_w_full()
                        .text_caption()
                        .text_color(t.text2)
                        .child(state)
                })),
        );
    kit::panel(cx)
        .child(
            h_flex()
                .gap(t.panel)
                .items_start()
                .child(if narrow {
                    kit::miniature(&video.miniature, slot, cx)
                } else {
                    kit::picture(&video.miniature, slot, cx)
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(caption(&video.caption, cx))
                        .child(
                            div()
                                .text_display()
                                .line_height(relative(1.25))
                                .font_semibold()
                                .child(video.title),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .child(kit::facts(&video.facts, cx))
                                .children(video.chips),
                        )
                        .child(kit::stage_segments(
                            &video.stages,
                            // Where nothing else says the stage, its name.
                            !narrow || untold,
                            cx,
                        ))
                        .child(match video.next_anchor {
                            Some(anchor) => kit::anchor(anchor, next),
                            None => next,
                        }),
                ),
        )
        .into_any_element()
}

/// A list of videos as a table in a panel: a caption row, then a row per
/// video at the density's height for a row with a miniature. The video's
/// column takes the room the other two leave: the stage's is as wide as
/// what its rows say, the next step's holds a step in two lines. In a
/// narrow window the stage's column gives way; the stage stays said
/// under the title.
pub(in crate::layout) fn video_table(
    table: VideoTable,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    if layout::is_large(cx) {
        return common::video_cards(table, t.miniatures.card, cx);
    }
    let narrow = layout::window_class(cx) == WindowClass::Narrow;
    let slot = t.miniatures.in_row(t.row_miniature_px);
    // What the rows will say is not known while they are read: the column
    // is as wide as it gets, and the titles beside it keep their lines.
    let stage_column = if table.steady {
        kit::scaled_px(STAGE_MOST)
    } else {
        stage_column(&table.tiles, window, cx)
    };
    let [video, stage, next] = table.headings;
    let captions = h_flex()
        .px(t.panel)
        .py_2()
        .gap_3()
        .child(div().flex_1().min_w_0().child(caption(&video, cx)))
        .when(!narrow, |row| {
            row.child(div().flex_none().w(stage_column).child(caption(&stage, cx)))
        })
        .child(
            div()
                .flex_none()
                .w(kit::scaled(NEXT_COLUMN))
                .child(caption(&next, cx)),
        );
    kit::card(cx)
        .id(table.id)
        .overflow_hidden()
        .child(captions)
        .child(kit::grouped(
            kit::Ways::Column,
            v_flex().children(
                table
                    .tiles
                    .into_iter()
                    .map(|tile| video_row(tile, slot, stage_column, narrow, table.steady, cx)),
            ),
        ))
        .into_any_element()
}

/// How wide the stage's column is, in px on screen: what its widest row
/// says, between [`STAGE_LEAST`] and [`STAGE_MOST`]. Flex cannot share a
/// width across rows, so it is measured.
fn stage_column(tiles: &[VideoTile], window: &mut Window, cx: &App) -> Pixels {
    let mark = kit::scaled_px(POSTED_MARK);
    tiles
        .iter()
        .flat_map(|tile| {
            // A posted row leads its state with a mark.
            let lead = if tile.stages.is_none() {
                mark
            } else {
                Pixels::ZERO
            };
            [
                (tile.state.as_ref(), lead),
                (tile.since.as_ref(), Pixels::ZERO),
            ]
        })
        .filter_map(|(text, lead)| Some((text?, lead)))
        .map(|(text, lead)| {
            lead + kit::text_width(
                text,
                TextRole::Caption,
                FontWeight::NORMAL,
                None,
                window,
                cx,
            )
        })
        .fold(kit::scaled_px(STAGE_LEAST), Pixels::max)
        .min(kit::scaled_px(STAGE_MOST))
}

/// The room a posted row's mark takes before its state: the mark and
/// the gap after it.
const POSTED_MARK: f32 = 20.;

/// A caption's line of a row, quiet, that shortens where it runs past
/// its column.
fn quiet(text: SharedString, cx: &App) -> gpui_kit::Div {
    div()
        .text_caption()
        .text_color(look(cx).tokens.text2)
        .truncate()
        .child(text)
}

/// Where a row's video stands, in the stage's column: its stages as a
/// line with the stage of its next step said under it; for a posted
/// video no line, that it is posted, after the mark of a stage done,
/// and the day under it.
fn stands(tile: &VideoTile, cx: &App) -> gpui_kit::Div {
    let t = &look(cx).tokens;
    let Some(stages) = &tile.stages else {
        return v_flex()
            .gap_1()
            .children(tile.state.clone().map(|state| {
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::stage_mark(StageState::Done))
                    .child(
                        div()
                            .text_caption()
                            .text_color(t.text)
                            .truncate()
                            .child(state),
                    )
            }))
            .children(tile.since.clone().map(|since| quiet(since, cx)));
    };
    v_flex()
        .gap_1()
        .child(kit::stage_segments(stages, false, cx))
        .children(tile.state.clone().map(|state| quiet(state, cx)))
}

fn video_row(
    tile: VideoTile,
    slot: f32,
    stage_column: Pixels,
    narrow: bool,
    steady: bool,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click.clone();
    let keeps = tile.keeps_room(steady);
    let name = tile.id.to_string();
    let facts = common::video_facts(&tile, || div().text_body().text_color(t.text2));
    let stands = stands(&tile, cx);
    let next = v_flex()
        .flex_none()
        .w(kit::scaled(NEXT_COLUMN))
        .gap_1()
        .items_start();
    let next = if keeps {
        // Two lines of a step over its button, in the middle of the row
        // where the step takes one.
        next.h(kit::caption_lines(2) + kit::scaled(NEXT_GAP) + kit::price_lines())
            .justify_center()
            .children(tile.step.map(|step| {
                div()
                    .w_full()
                    .text_caption()
                    .text_color(t.text2)
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(step)
            }))
            .children(tile.next.map(|action| kit::action_kept(&action, cx)))
    } else {
        // The step alone: the column's heading says what it is.
        next.children(tile.step.map(|step| {
            div()
                .w_full()
                .text_caption()
                .text_color(t.text2)
                .line_clamp(3)
                .text_ellipsis()
                .child(step)
        }))
        .children(tile.next.map(|action| kit::action_at_start(&action, cx)))
    };
    let stood = common::video_stands_of(&tile.state, &tile.since);
    kit::press_on(h_flex(), tile.id, tile.title.clone())
        .debug_selector(move || name)
        .min_h(t.row_miniature)
        .px(t.panel)
        .py_1()
        .gap_3()
        .items_center()
        .border_t(t.border_width)
        .border_color(t.border)
        .cursor_pointer()
        .hover(|row| row.bg(t.hover))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(kit::miniature(&tile.miniature, slot, cx))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    // The title whole, on two lines where one does not
                    // hold it; its chips go under it before it is cut.
                    h_flex()
                        .gap_x_2()
                        .flex_wrap()
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .line_clamp(2)
                                .text_ellipsis()
                                .text_body()
                                .font_semibold()
                                .child(tile.title),
                        )
                        .children(tile.chips),
                )
                // The facts on one line: a row keeps its height.
                .child(facts)
                // In a narrow window the stage has no column: said here.
                .when(narrow && keeps, |video| {
                    video.child(common::kept_line(stood.clone(), 1, cx))
                })
                .when(narrow && !keeps, |video| {
                    // A posted video's day goes under *Posted* where the
                    // line does not hold both: never a stump of a date.
                    video.children(stood.map(|stands| {
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(kit::dotted(stands))
                    }))
                }),
        )
        .when(!narrow, |row| {
            row.child(div().flex_none().w(stage_column).child(stands))
        })
        .child(next)
        .into_any_element()
}
