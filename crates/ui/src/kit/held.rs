//! Pieces that keep a row inside the card or column that holds it
//! (issue #636): a control and its info mark that move together, and the
//! width a text draws at, for a table's column that must hold its widest
//! cell in every row; and buttons side by side that go one under the
//! other when the column does not hold them (#637).

use bardo_app::TextRole;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, IntoElement, Pixels, SharedString, Window, div};

use crate::appearance::tokens;

/// `control` with the info mark that tells about it, on one line: in a row
/// that wraps they go to the next line together, and where the column is
/// narrower than both the control's label shortens ("…") while the mark
/// stays beside it.
pub fn with_mark(control: Button, mark: impl IntoElement) -> Div {
    h_flex()
        .gap_1()
        .items_center()
        .min_w_0()
        .max_w_full()
        .child(div().flex().min_w_0().child(control.max_w_full()))
        .child(div().flex_none().child(mark))
}

/// Buttons side by side, that go one under the other when the column
/// does not hold them side by side (#637): a decision's two (*Use the new
/// picture*, *Keep the current one*) in a narrow inspector.
/// The buttons go in as its children.
pub fn buttons() -> Div {
    h_flex().flex_wrap().gap_2().items_center().min_w_0()
}

/// How wide `text` draws at `role` and `weight`, in px on screen, in
/// `family` or the theme's own font: what a column of a table needs to
/// hold its widest cell whole, which flex alone cannot share across rows.
pub fn text_width(
    text: &str,
    role: TextRole,
    weight: FontWeight,
    family: Option<SharedString>,
    window: &mut Window,
    cx: &App,
) -> Pixels {
    if text.is_empty() {
        return Pixels::ZERO;
    }
    // Measured while the screen renders, before the theme's font is set
    // on the window's text: the theme says it.
    let mut style = window.text_style();
    style.font_family = family.unwrap_or_else(|| cx.theme().font_family.clone());
    style.font_weight = weight;
    let size = tokens().text(role).to_pixels(window.rem_size());
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_line(SharedString::from(text.to_owned()), size, &[run], None)
        .width()
}
