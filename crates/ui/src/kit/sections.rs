//! What a collection with its inspector is drawn from besides rows and
//! bars (issue #401, docs/spec/interface-styles.md): a **state** in a
//! word, told by a dot when it waits on the user; a **notice** as one
//! line with its action; and the inspector's **heading** and
//! **sections**, which screens give as data.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, ElementId, SharedString, Stateful, div};

use super::{TextRoles as _, Tone, scaled, tip};
use crate::appearance::look;
use crate::parts::{InspectorHeading, InspectorSection, NoticeLine, State};
use crate::tour::Anchored as _;

/// The side of a state's dot.
const DOT: f32 = 8.;
/// The side of a notice's icon.
const NOTICE_ICON: f32 = 14.;

/// A state: its word, after a dot in its tone when it has one. The word
/// keeps the text's ink, so it reads the same in every theme; a state
/// that needs nothing is in the quieter ink and has no dot.
pub fn state(state: &State, cx: &App) -> Div {
    state_in_lines(state, 1, cx)
}

/// A state in a narrow column: its words go on to a second line, so none
/// is cut (*Failed custom*, *Palavras mudaram*).
pub fn state_in_column(state: &State, cx: &App) -> Div {
    state_in_lines(state, 2, cx)
}

fn state_in_lines(state: &State, lines: usize, cx: &App) -> Div {
    let t = &look(cx).tokens;
    h_flex()
        .flex_none()
        .max_w_full()
        .gap(scaled(6.))
        .text_body()
        .map(|row| match state.tone {
            Some(tone) => row.text_color(t.text).child(
                div()
                    .flex_none()
                    .size(scaled(DOT))
                    .rounded_full()
                    .bg(tone.ink(cx)),
            ),
            None => row.text_color(t.text2),
        })
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .map(|word| match lines {
                    1 => word.whitespace_nowrap(),
                    lines => word.whitespace_normal().line_clamp(lines),
                })
                .text_ellipsis()
                .child(state.word.clone()),
        )
}

/// The eye beside what a run ahead made and nobody looked at yet, where
/// *Unseen* has no room but in its tooltip, `says`.
pub fn unseen_eye(says: SharedString, cx: &App) -> Stateful<Div> {
    div().id("unseen-eye").flex_none().tooltip(tip(says)).child(
        Icon::new(IconName::Eye)
            .size(scaled(12.))
            .text_color(look(cx).tokens.info),
    )
}

/// A notice as one line in a panel: the tone's icon, what it says (cut
/// with an ellipsis where the line ends, whole in its tooltip).
pub fn notice_line(id: impl Into<ElementId>, notice: NoticeLine, cx: &App) -> Stateful<Div> {
    let t = &look(cx).tokens;
    let id = id.into();
    let ink = notice.tone.ink(cx);
    // A plain notice reads in the text's ink: its icon carries the tone.
    let text_ink = match notice.tone {
        Tone::Danger => ink,
        _ => t.text,
    };
    h_flex()
        .id(id.clone())
        .flex_none()
        .w_full()
        .min_w_0()
        .min_h(t.row)
        .px_3()
        .py_1()
        .gap_2()
        .items_center()
        .bg(t.surface)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(t.radius)
        .child(
            Icon::new(notice.tone.icon())
                .size(scaled(NOTICE_ICON))
                .text_color(ink)
                .flex_none(),
        )
        .child(
            div()
                .id((id, "text"))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_body()
                .text_color(text_ink)
                .child(notice.text.clone())
                .tooltip(tip(notice.text)),
        )
}

/// The inspector's heading: the item's name in the heading's role, its
/// figure (a time span) in the figures family, then its marks.
pub fn inspector_heading(heading: InspectorHeading, cx: &App) -> Div {
    let t = &look(cx).tokens;
    h_flex()
        .flex_none()
        .flex_wrap()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_none()
                .text_heading()
                .font_semibold()
                .text_color(t.text)
                .child(heading.title),
        )
        .children(heading.figure.map(|figure| {
            div()
                .flex_none()
                .text_caption()
                .text_color(t.text2)
                .font_family(cx.theme().mono_font_family.clone())
                .child(figure)
        }))
        .children(heading.marks)
}

/// A section of the inspector: its label (and value, for a fact) with
/// what stands beside it and its quiet actions at the line's end, then
/// its body. A ruled one has a hairline over it. `ix` is its place among those
/// drawn with it.
pub fn inspector_section(
    section: InspectorSection,
    ix: usize,
    scroll: Option<&gpui_kit::ScrollHandle>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    let InspectorSection {
        label,
        value,
        beside,
        actions,
        body,
        ruled,
        second: _,
        anchor,
    } = section;
    let lined = label.is_some() || value.is_some() || !beside.is_empty() || !actions.is_empty();
    // A value gives way with an ellipsis; without one the actions go under a
    // name too long for a narrow inspector.
    let wraps = value.is_none();
    let of = label.clone();
    let line = lined.then(|| {
        h_flex()
            .w_full()
            .min_w_0()
            .when(wraps, |line| line.flex_wrap())
            .gap_2()
            .items_center()
            .children(label.map(|label| {
                div()
                    .flex_none()
                    // One longer than the panel goes on under itself.
                    .when(wraps, |label| label.max_w_full())
                    .text_body()
                    .font_semibold()
                    .text_color(t.text)
                    .child(label)
            }))
            .children(value.map(|value| {
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_body()
                    .text_color(t.text)
                    .child(value)
            }))
            .children(beside)
            .child(div().flex_1())
            .children(actions)
    });
    let drawn = v_flex()
        .w_full()
        .flex_none()
        .min_w_0()
        .gap_2()
        .when(ruled, |section| {
            section
                .pt_3()
                .border_t(t.border_width)
                .border_color(t.border)
        })
        .children(line)
        .children(body);
    let drawn = match anchor {
        Some(anchor) => drawn
            .relative()
            .tour_anchor(anchor, bardo_app::Side::Below, scroll)
            .into_any_element(),
        None => drawn.into_any_element(),
    };
    match of {
        Some(name) => super::called(
            ElementId::NamedInteger(name.clone(), ix as u64),
            name,
            drawn,
        )
        .flex_none()
        .into_any_element(),
        None => drawn,
    }
}
