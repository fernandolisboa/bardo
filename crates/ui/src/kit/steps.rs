//! Steps taken in order, as one card (#902): each row has its mark (its
//! number, or a check once it is done), what it asks for and why, and at
//! its end what was made or the button that takes it. Only the button of
//! the next one may lead the screen; which one that is comes as data.

use bardo_app::FirstStepState;
use gpui_kit::component::{Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, SharedString, div};

use super::{TextRoles as _, action, card, scaled};
use crate::appearance::look;
use crate::parts::StepRow;

/// The side of a step's round mark, and of the check in it.
const MARK: f32 = 28.;
const CHECK: f32 = 16.;
/// What a step's words need beside its button: with less, the button goes
/// under them.
const WORDS: f32 = 260.;

/// `steps`, one row each, in the card of the style on screen.
pub fn steps(steps: Vec<StepRow>, cx: &App) -> Div {
    let t = look(cx).tokens;
    let rows = steps.into_iter().enumerate().map(|(ix, step)| {
        row(ix, step, cx)
            .when(!t.flat, |row| row.px_4())
            .when(ix > 0, |row| {
                row.border_t(t.border_width).border_color(t.border)
            })
    });
    card(cx).w_full().children(rows)
}

fn row(ix: usize, step: StepRow, cx: &App) -> Div {
    let t = look(cx).tokens;
    let words = v_flex()
        .flex_1()
        .flex_basis(scaled(WORDS))
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_heading()
                .font_semibold()
                .text_color(t.text)
                .child(step.title),
        )
        .child(div().text_body().text_color(t.text2).child(step.why));
    let end = div()
        .debug_selector(move || format!("step-end-{ix}"))
        .max_w_full()
        .min_w_0()
        .children(step.made.map(|made| {
            div()
                .text_body()
                .font_semibold()
                .text_color(t.success)
                .child(made)
        }))
        .children(step.action.map(|does| action(&does, cx)));
    h_flex()
        .debug_selector(move || format!("step-{ix}"))
        .w_full()
        .items_start()
        .gap_3()
        .py_4()
        .child(mark(ix, step.state, cx))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .flex_wrap()
                .items_center()
                .gap_x_4()
                .gap_y_2()
                .child(words)
                .child(end),
        )
}

/// The round mark: a check once done, the number until then, in the
/// accent for the next one alone.
fn mark(ix: usize, state: FirstStepState, cx: &App) -> Div {
    let t = look(cx).tokens;
    let number = SharedString::from((ix + 1).to_string());
    let (ground, edge, ink) = match state {
        FirstStepState::Done => (t.success_bg, t.success, t.success),
        FirstStepState::Next => (t.accent, t.accent, t.on_accent),
        FirstStepState::Later => (t.sunken, t.border, t.text2),
    };
    div()
        .flex_none()
        .size(scaled(MARK))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(ground)
        .border(t.border_width)
        .border_color(edge)
        .text_body()
        .font_semibold()
        .text_color(ink)
        .map(|mark| match state {
            FirstStepState::Done => mark.child(
                Icon::new(IconName::Check)
                    .size(scaled(CHECK))
                    .text_color(ink),
            ),
            FirstStepState::Next | FirstStepState::Later => mark.child(number),
        })
}
