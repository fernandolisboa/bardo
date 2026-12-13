//! Palco's videos (#405, docs/design/styles.md, section 4): the video a
//! screen features, as a card with its picture large beside what it is
//! and what moves it on, and a list of videos as cards, each under its
//! picture.

use bardo_app::{MiniatureSlots, WindowClass};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, div, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout;
use crate::parts::{FeaturedVideo, VideoTable, VideoTile};

/// The featured video: its picture at the style's featured size, and
/// beside it the caption, the title as display, the facts, the stages
/// with their names, then the next step with its actions and where its
/// stage stands. In a narrow window the picture goes over the rest, and
/// the stages lose their names.
pub(in crate::layout) fn featured_video(video: FeaturedVideo, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let narrow = layout::window_class(cx) == WindowClass::Narrow;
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
    let said = v_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(
            div()
                .text_caption()
                .font_semibold()
                .text_color(t.text2)
                .child(video.caption.to_uppercase()),
        )
        .child(
            div()
                .text_display()
                .line_height(relative(1.1))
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
        });
    let picture = kit::miniature(&video.miniature, t.miniatures.featured, cx);
    let card = kit::panel(cx);
    if narrow {
        card.child(picture).child(said).into_any_element()
    } else {
        card.child(
            h_flex()
                .gap(t.panel)
                .items_start()
                .child(picture)
                .child(said),
        )
        .into_any_element()
    }
}

/// A list of videos as cards that wrap into rows: each as wide as its
/// picture, which leads it, then its title, its facts, its stages and
/// its next step. The whole card opens the video.
pub(in crate::layout) fn video_table(table: VideoTable, cx: &App) -> AnyElement {
    h_flex()
        .id(table.id)
        .flex_wrap()
        .items_stretch()
        .gap_3()
        .children(table.tiles.into_iter().map(|tile| video_card(tile, cx)))
        .into_any_element()
}

fn video_card(tile: VideoTile, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let on_click = tile.on_click;
    let height = t.miniatures.gallery_wide;
    let width = MiniatureSlots::width(height);
    let facts = SharedString::from(
        tile.facts
            .iter()
            .map(|fact| fact.value.as_ref())
            .collect::<Vec<_>>()
            .join(" · "),
    );
    kit::card(cx)
        .id(tile.id)
        .flex_none()
        .p_2()
        .gap_2()
        .cursor_pointer()
        .hover(|card| card.bg(t.hover))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(kit::miniature(&tile.miniature, height, cx))
        .child(
            v_flex()
                .w(kit::scaled(width))
                .flex_1()
                .px_1()
                .pb_1()
                .gap_1()
                .child(
                    div()
                        .truncate()
                        .text_body()
                        .font_semibold()
                        .child(tile.title),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .truncate()
                        .child(facts),
                )
                .when(!tile.chips.is_empty(), |said| {
                    said.child(h_flex().gap_1().flex_wrap().children(tile.chips))
                })
                .children(
                    tile.stages
                        .as_ref()
                        .map(|stages| kit::stage_segments(stages, false, cx)),
                )
                .children(tile.state.map(|state| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .truncate()
                        .child(state)
                }))
                .children(tile.waiting.map(|waiting| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .truncate()
                        .child(waiting)
                }))
                .children(
                    tile.next
                        .map(|action| h_flex().pt_1().child(kit::action(&action, cx))),
                ),
        )
        .into_any_element()
}
