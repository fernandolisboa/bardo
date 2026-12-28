//! What a place shows before it holds anything (#869): an icon, a line of
//! what goes there, one of why there is none yet, and the button that
//! makes the first. One look for a whole page, a column of records and a
//! card, so no place is ever a sentence alone.

use gpui_kit::AssetSource as _;
use gpui_kit::component::{Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, div};

use super::{TextRoles as _, action, anchor, scaled};
use crate::appearance::look;
use crate::icons::BardoAssets;
use crate::parts::EmptyState;

/// The widest its lines grow, in px at 100% interface size: two or three
/// short lines under the icon, never one across the page.
const WIDTH: f32 = 420.;
/// The side of the tile the icon stands in, and of the icon.
const TILE: f32 = 44.;
const ICON: f32 = 20.;
/// Over and under it where it is all its page holds.
const PAGE_ROOM: f32 = 56.;

/// `state` in the middle of what holds it. Built where it is shown: its
/// button may lead the screen (see [`super::Asked`]).
pub fn empty_state(state: EmptyState, cx: &App) -> Div {
    let t = look(cx).tokens;
    // One left out of `icons.rs` draws an empty tile.
    debug_assert!(
        matches!(BardoAssets.load(&state.icon.path()), Ok(Some(_))),
        "{:?} is not embedded",
        state.icon.path()
    );
    let tile = div()
        .flex_none()
        .size(scaled(TILE))
        .flex()
        .items_center()
        .justify_center()
        .rounded(t.radius)
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .child(Icon::new(state.icon).size(scaled(ICON)).text_color(t.text2));
    let said = v_flex()
        .w_full()
        .gap_1()
        .text_center()
        .child(
            div()
                .w_full()
                .text_heading()
                .font_semibold()
                .text_color(t.text)
                .child(state.title),
        )
        .children(
            state
                .why
                .map(|why| div().w_full().text_body().text_color(t.text2).child(why)),
        );
    let does = (!state.actions.is_empty() || !state.controls.is_empty()).then(|| {
        h_flex()
            .debug_selector(|| "empty-does".into())
            .max_w_full()
            .flex_wrap()
            .justify_center()
            .items_center()
            .gap_2()
            .children(state.actions.iter().map(|does| {
                let drawn = action(does, cx);
                match does.anchor {
                    Some(at) => anchor(at, drawn).into_any_element(),
                    None => drawn.into_any_element(),
                }
            }))
            .children(state.controls)
    });
    v_flex()
        .debug_selector(|| "empty-state".into())
        .w_full()
        .items_center()
        .map(|around| {
            if state.page {
                around.py(scaled(PAGE_ROOM))
            } else {
                around.py_4()
            }
        })
        .child(
            v_flex()
                .w_full()
                .max_w(scaled(WIDTH))
                .items_center()
                .gap_3()
                .child(tile)
                .child(said)
                .children(does),
        )
}
