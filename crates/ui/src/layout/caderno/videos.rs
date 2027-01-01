//! Caderno's videos (#406, docs/design/styles.md, section 5): the video
//! a screen features, as text beside its miniature with its stages as a
//! line of names, and a list of videos as rows between rules, each with
//! its miniature, its title as a heading, one line and its next step.

use bardo_app::WindowClass;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, div, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout::{self, common};
use crate::parts::{FeaturedVideo, StageLine, VideoTable, VideoTile};

/// A quiet caption over a part: the caption's size, as written.
fn caption(text: &SharedString, cx: &App) -> impl IntoElement {
    div()
        .text_caption()
        .text_color(look(cx).tokens.text2)
        .child(text.clone())
}

/// Where a video stands, as a line of text: the stages' names in order,
/// each after its mark, the one the video is at in the text color and
/// the strong weight.
fn stage_names(line: &StageLine, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    h_flex()
        .w_full()
        .gap_x_3()
        .gap_y_1()
        .flex_wrap()
        .text_caption()
        .children(line.stages.iter().enumerate().map(|(ix, (state, name))| {
            let current = line.current == Some(ix);
            h_flex()
                .flex_none()
                .gap_1()
                .items_center()
                .text_color(if current { t.text } else { t.text2 })
                .when(current, |stage| stage.font_semibold())
                .child(kit::stage_mark(*state))
                .child(name.clone())
        }))
        .into_any_element()
}

/// The featured video: its miniature's slot, and beside it the caption,
/// the title as display, the facts, the stages as a line of names, then
/// the next step with its actions and where its stage stands. No card
/// holds it: it stands on the ground. In a narrow window the slot is a
/// row's.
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
    v_flex()
        .gap_3()
        .pb(t.panel)
        .child(caption(&video.caption, cx))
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
                        .child(
                            div()
                                .text_display()
                                .line_height(relative(1.15))
                                .font_semibold()
                                .child(video.title),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .flex_wrap()
                                .child(kit::facts(&video.facts, cx))
                                .children(video.chips),
                        ),
                ),
        )
        .child(stage_names(&video.stages, cx))
        .child(match video.next_anchor {
            Some(anchor) => kit::anchor(anchor, next),
            None => next,
        })
        .into_any_element()
}

/// A list of videos as rows between rules: each its miniature, its
/// title as a heading, its facts on one line, where it stands, and its
/// next step at the row's end. The whole row opens the video. The
/// table's column names have no place over rows of text and are not
/// drawn.
pub(in crate::layout) fn video_table(table: VideoTable, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    if layout::is_large(cx) {
        return common::video_cards(table, t.miniatures.card, cx);
    }
    let slot = t.miniatures.in_row(t.row_miniature_px);
    v_flex()
        .id(table.id)
        .border_b(t.border_width)
        .border_color(t.border)
        .child(kit::grouped(
            kit::Ways::Column,
            v_flex().children(
                table
                    .tiles
                    .into_iter()
                    .map(|tile| video_row(tile, slot, table.steady, cx)),
            ),
        ))
        .into_any_element()
}

/// The column of a steady row's next step, in px at 100% interface size:
/// its button with the price beside it, or the icon alone with it.
const NEXT_COLUMN: f32 = 236.;
const NEXT_COLUMN_NARROW: f32 = 164.;

fn video_row(tile: VideoTile, slot: f32, steady: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let keeps = tile.keeps_room(steady);
    let name = tile.id.to_string();
    // The step in words takes one line where the page fills its window.
    let step_lines = if super::fit(cx).class.pages_fill() {
        1
    } else {
        2
    };
    let on_click = tile.on_click.clone();
    let narrow = layout::window_class(cx) == WindowClass::Narrow;
    let facts = common::video_facts(&tile, || div().text_caption().text_color(t.text2));
    // Where it stands: its stage in words (or that it is posted, and
    // since when), and what it waits on.
    let stands = common::video_stands_of(&tile.state, &tile.since)
        .into_iter()
        .chain(tile.waiting.clone().filter(|_| !keeps))
        .collect::<Vec<_>>()
        .join(kit::SEPARATOR);
    // Its picture is at its edge: the ring stands clear of it (#1021).
    kit::press_on(h_flex(), tile.id, tile.title.clone())
        .clear_ring()
        .debug_selector(move || name)
        .min_h(t.row_miniature)
        .py_3()
        .gap(t.panel)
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
                .gap(kit::scaled(2.))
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
                                .text_heading()
                                .font_semibold()
                                .child(tile.title),
                        )
                        .children(tile.chips),
                )
                .child(facts)
                .when(keeps, |video| {
                    video
                        .child(kit::stages_kept(tile.stages.as_ref(), cx))
                        .children(common::kept_standing(
                            Some(stands.clone().into()),
                            tile.waiting,
                            step_lines,
                            cx,
                        ))
                })
                .children(
                    (tile.stages.as_ref())
                        .filter(|_| !keeps)
                        .map(|stages| kit::stage_segments(stages, false, cx)),
                )
                .when(!stands.is_empty() && !keeps, |video| {
                    video.child(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .min_w_0()
                            // Whole items on as many lines as they take
                            // (#659): a cut line ended in a separator.
                            .child(kit::dotted(stands)),
                    )
                }),
        )
        .children(tile.next.map(|mut action| {
            let place = div().flex_none().when(keeps, |place| {
                // The title beside it keeps its lines, whatever it costs.
                place.w(kit::scaled(if narrow {
                    NEXT_COLUMN_NARROW
                } else {
                    NEXT_COLUMN
                }))
            });
            place.child(if narrow {
                // Its icon alone says "go to it", never the kit's plus,
                // which reads as "add" (#652). One with a price has the
                // amount beside the same arrow (#1021).
                action
                    .icon
                    .get_or_insert_with(|| IconName::ArrowRight.into());
                if keeps {
                    kit::action_icon_kept(&action, cx).into_any_element()
                } else {
                    kit::action_icon_priced(&action, cx)
                }
            } else if keeps {
                kit::action_kept(&action, cx).into_any_element()
            } else {
                kit::action(&action, cx).into_any_element()
            })
        }))
        .into_any_element()
}
