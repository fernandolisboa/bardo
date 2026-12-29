//! Palco's videos (#405, docs/design/styles.md, section 4): the video a
//! screen features, as a card with its picture large beside what it is
//! and what moves it on, and a list of videos as cards, each under its
//! picture.

use bardo_app::WindowClass;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, div, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout::{self, common};
use crate::parts::{FeaturedVideo, VideoTable};

/// The least the featured video's card is with its picture at the style's
/// size, in px at 100%, and the picture's height in a card with less.
const FEATURED_WHOLE_FROM: f32 = 800.;
const FEATURED_SMALLER: f32 = 172.;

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
                .children(video.state.map(|state| {
                    div()
                        .max_w_full()
                        .text_caption()
                        .text_color(t.text2)
                        .child(state)
                })),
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
    // Beside the project's panels in a window just wide enough for them
    // the picture leaves the title its lines (#985).
    let fit = super::fit(cx);
    let height = if fit.class.pages_fill() && fit.filled_page() < FEATURED_WHOLE_FROM {
        FEATURED_SMALLER.min(t.miniatures.featured)
    } else {
        t.miniatures.featured
    };
    let picture = kit::picture(&video.miniature, height, cx);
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

/// The narrowest a card of the grid is, in px at 100% interface size:
/// three share a row of a window 1000 px wide, two the narrowest
/// window's.
const CARD_LEAST: f32 = 224.;

/// A list of videos as cards in rows ([`common::video_cards`]), with
/// larger pictures in a window from 1600 px.
pub(in crate::layout) fn video_table(table: VideoTable, cx: &App) -> AnyElement {
    let least = if layout::is_large(cx) {
        look(cx).tokens.miniatures.card
    } else {
        CARD_LEAST
    };
    common::video_cards(table, least, cx)
}
