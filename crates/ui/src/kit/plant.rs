//! How a planted defect (`bardo_app::plant`, issue #541) is drawn: the kit
//! and the tour ask here, in a build with `qa-plant` only.

use bardo_app::plant::{Plant, Wrong, find};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::prelude::*;
use gpui_kit::{Hsla, Pixels, Point, SharedString, point};

use super::{Button, Tone, scaled, scaled_px};
use crate::appearance::Tokens;

pub fn button(button: Button, name: &SharedString) -> Button {
    let how = find(|plant| match plant {
        Plant::Button { named, how } if named == name.as_ref() => Some(*how),
        _ => None,
    });
    match how {
        None => button,
        Some(Wrong::Gone) => button.hidden(),
        Some(Wrong::Primary) => button.primary(),
        Some(Wrong::Quiet) => button.ghost(),
        Some(Wrong::Danger) => button.danger(),
        Some(Wrong::Cut(widest)) => button.max_w(scaled(widest)).overflow_hidden(),
        Some(Wrong::Moved([x, y])) => button.relative().left(scaled(x)).top(scaled(y)),
    }
}

pub fn chip(tone: Tone, label: &SharedString) -> Option<Tone> {
    let named = find(|plant| match plant {
        Plant::Chip { says, tone } if says == label.as_ref() => Some(tone.as_str()),
        _ => None,
    })?;
    let tones = [
        ("success", Tone::Success),
        ("warning", Tone::Warning),
        ("danger", Tone::Danger),
        ("info", Tone::Info),
        ("neutral", Tone::Neutral),
    ];
    let (_, planted) = tones.into_iter().find(|(name, _)| *name == named)?;
    (planted != tone).then_some(planted)
}

pub fn menu_row_gone(label: &SharedString) -> bool {
    find(|plant| {
        matches!(plant, Plant::MenuRow { named } if named == label.as_ref()).then_some(())
    })
    .is_some()
}

/// The place of the choice to draw as the one in force.
pub fn chosen(labels: &[&SharedString]) -> Option<usize> {
    find(|plant| match plant {
        Plant::Chosen { named } => labels.iter().position(|label| label.as_ref() == named),
        _ => None,
    })
}

pub fn colors(tokens: &mut Tokens) {
    find(|plant| {
        let Plant::Color { token, is } = plant else {
            return None;
        };
        Some((token.as_str(), Hsla::from(gpui_kit::rgb(*is))))
    })
    .into_iter()
    .for_each(|(token, is)| match token {
        "text" => tokens.text = is,
        "text2" => tokens.text2 = is,
        "accent" => tokens.accent = is,
        "border" => tokens.border = is,
        "frame" => tokens.frame = is,
        "success" => tokens.success = is,
        "warning" => tokens.warning = is,
        "danger" => tokens.danger = is,
        "selected" => tokens.selected = is,
        _ => panic!("no color {token} to plant in"),
    });
}

pub fn ring() -> Point<Pixels> {
    let by = find(|plant| match plant {
        Plant::Ring { by } => Some(*by),
        _ => None,
    });
    by.map_or_else(Point::default, |[x, y]| point(scaled_px(x), scaled_px(y)))
}

pub fn progress(percent: f32) -> f32 {
    find(|plant| match plant {
        Plant::Progress { percent } => Some(*percent),
        _ => None,
    })
    .unwrap_or(percent)
}

/// How much higher the jobs panel over the screen starts.
pub fn panel_up() -> f32 {
    find(|plant| match plant {
        Plant::Panel { up } => Some(*up),
        _ => None,
    })
    .unwrap_or_default()
}
