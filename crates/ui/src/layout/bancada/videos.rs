//! Bancada's videos (#400, docs/design/styles.md, section 3): the video
//! a screen features, as a panel with its miniature beside what it is and
//! what moves it on, and a list of videos as a table with a miniature per
//! row.

use bardo_app::WindowClass;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, div, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout;
use crate::parts::{FeaturedVideo, VideoTable, VideoTile};

/// The columns of a table of videos after the video's own, in px at 100%
/// interface size: where it stands, and its next step.
const STAGE_COLUMN: f32 = 200.;
const NEXT_COLUMN: f32 = 232.;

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
                .children(
                    video
                        .state
                        .map(|state| div().text_caption().text_color(t.text2).child(state)),
                ),
        );
    kit::panel(cx)
        .child(
            h_flex()
                .gap(t.panel)
                .items_start()
                .child(kit::miniature(&video.miniature, slot, cx))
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
                        .child(kit::stage_segments(&video.stages, !narrow, cx))
                        .child(match video.next_anchor {
                            Some(anchor) => kit::anchor(anchor, next),
                            None => next,
                        }),
                ),
        )
        .into_any_element()
}

/// A list of videos as a table in a panel: a caption row, then a row per
/// video at the density's height for a row with a miniature. In a narrow
/// window the stage's column gives way; the stage stays said under the
/// title.
pub(in crate::layout) fn video_table(table: VideoTable, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let narrow = layout::window_class(cx) == WindowClass::Narrow;
    let slot = t.miniatures.in_row(t.row_miniature_px);
    let [video, stage, next] = table.headings;
    let captions = h_flex()
        .px(t.panel)
        .py_2()
        .gap_3()
        .child(div().flex_1().min_w_0().child(caption(&video, cx)))
        .when(!narrow, |row| {
            row.child(
                div()
                    .flex_none()
                    .w(kit::scaled(STAGE_COLUMN))
                    .child(caption(&stage, cx)),
            )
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
        .children(
            table
                .tiles
                .into_iter()
                .map(|tile| video_row(tile, slot, narrow, cx)),
        )
        .into_any_element()
}

fn video_row(tile: VideoTile, slot: f32, narrow: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click;
    let stage = tile.stages.as_ref().map(|stages| {
        v_flex()
            .gap_1()
            .child(kit::stage_segments(stages, false, cx))
            .children(tile.state.clone().map(|state| {
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .truncate()
                    .child(state)
            }))
    });
    h_flex()
        .id(tile.id)
        .min_h(t.row_miniature)
        .px(t.panel)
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
                    h_flex()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_body()
                                .font_semibold()
                                .child(tile.title),
                        )
                        .children(tile.chips),
                )
                // The facts on one line: a row keeps its height.
                .child(
                    div()
                        .text_body()
                        .text_color(t.text2)
                        .truncate()
                        .child(SharedString::from(
                            tile.facts
                                .iter()
                                .map(|fact| fact.value.as_ref())
                                .collect::<Vec<_>>()
                                .join(" · "),
                        )),
                )
                // In a narrow window the stage has no column: said here.
                .when(narrow, |video| {
                    video.children(tile.state.map(|state| {
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .truncate()
                            .child(state)
                    }))
                }),
        )
        .when(!narrow, |row| {
            row.child(
                div()
                    .flex_none()
                    .w(kit::scaled(STAGE_COLUMN))
                    .children(stage),
            )
        })
        .child(
            v_flex()
                .flex_none()
                .w(kit::scaled(NEXT_COLUMN))
                .gap_1()
                .items_start()
                .children(tile.waiting.map(|waiting| {
                    div()
                        .w_full()
                        .text_caption()
                        .text_color(t.text2)
                        .truncate()
                        .child(waiting)
                }))
                .children(tile.next.map(|action| kit::action(&action, cx))),
        )
        .into_any_element()
}
