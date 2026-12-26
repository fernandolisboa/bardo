//! Palco's videos (#405, docs/design/styles.md, section 4): the video a
//! screen features, as a card with its picture large beside what it is
//! and what moves it on, and a list of videos as cards, each under its
//! picture.

use bardo_app::WindowClass;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, div, px, relative};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::layout::{self, common};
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
    let picture = kit::picture(&video.miniature, t.miniatures.featured, cx);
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

/// The room a card keeps on each side of its picture, in px at 100%
/// interface size: its padding (`p_2`).
const CARD_PAD: f32 = 8.;
/// The narrowest a card of the grid is, in px at 100% interface size:
/// three share a row of a window 1000 px wide, two the narrowest
/// window's.
const CARD_LEAST: f32 = 224.;
/// How many cards a row of the widest window holds, less the one that
/// is always there: the empty places that keep a last row's cards as
/// wide as the rows over it.
const PLACES: usize = 8;

/// A list of videos as cards in rows: the cards of a row share its
/// width, none narrower than [`CARD_LEAST`], so no row ends in a dead
/// column (#640). Each leads with its picture, then its
/// title, its facts, its stages and its next step. The whole card opens
/// the video.
pub(in crate::layout) fn video_table(table: VideoTable, cx: &App) -> AnyElement {
    let least = kit::scaled(CARD_LEAST);
    h_flex()
        .id(table.id)
        .flex_wrap()
        .items_stretch()
        .gap_x_3()
        .children(
            table
                .tiles
                .into_iter()
                .map(|tile| video_card(tile, cx).flex_1().min_w(least).mb_3()),
        )
        // A last row with fewer cards would share its width among them:
        // empty places, no higher than nothing, take the rest of it.
        .children((0..PLACES).map(|_| div().flex_1().min_w(least).h(px(0.))))
        .into_any_element()
}

fn video_card(tile: VideoTile, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
    let t = &look(cx).tokens;
    let on_click = tile.on_click.clone();
    let facts = common::video_facts(&tile, || div().text_caption().text_color(t.text2));
    let stands = common::video_stands_of(&tile.state, &tile.since);
    kit::card(cx)
        .id(tile.id)
        .p(kit::scaled(CARD_PAD))
        .gap_2()
        .cursor_pointer()
        .hover(|card| card.bg(t.hover))
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .child(kit::picture_wide(&tile.miniature, cx))
        .child(
            v_flex()
                .w_full()
                .min_w_0()
                .flex_1()
                .px_1()
                .pb_1()
                .gap_1()
                .child(
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_body()
                        .font_semibold()
                        .child(tile.title),
                )
                // The marks (Ad, Concept) share the facts' line, so the
                // cards of a row keep their lines level (#698).
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().min_w_0().child(facts))
                        .children(
                            tile.chips
                                .into_iter()
                                .map(|chip| div().flex_none().child(chip)),
                        ),
                )
                .children(
                    tile.stages
                        .as_ref()
                        .map(|stages| kit::stage_segments(stages, false, cx)),
                )
                // A posted video's day goes under *Posted* where the line
                // does not hold both: never a stump of a date.
                .children(stands.map(|stands| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(kit::dotted(stands))
                }))
                .children(tile.waiting.map(|waiting| {
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .line_clamp(2)
                        .text_ellipsis()
                        .child(waiting)
                }))
                // At the card's foot: the actions of a row of cards stand
                // on one line, however much each card says above.
                .children(tile.next.map(|action| {
                    h_flex()
                        .mt_auto()
                        .pt_1()
                        .child(kit::action_at_start(&action, cx))
                })),
        )
}
