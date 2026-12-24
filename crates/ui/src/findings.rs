//! How a note of an AI check of the user's work (#789) reads on screen:
//! what it is about, what is wrong, why that matters and what would mend
//! it. Each stage puts it beside the thing it read.

use bardo_app::bardo_domain::{FindingKind, FindingWeight};
use bardo_app::{Bardo, Text};
use gpui_kit::component::{ActiveTheme as _, IconName, StyledExt as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Window, div};

use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// One note, as any check leaves it.
pub(crate) struct Note<'a> {
    pub(crate) kind: Option<FindingKind>,
    pub(crate) weight: FindingWeight,
    pub(crate) what: &'a str,
    pub(crate) why: &'a str,
    pub(crate) mend: &'a str,
}

/// A note in its well: how much it matters and its kind, `turn` (what puts
/// it aside or brings it back), what it is `about`, then its words.
pub(crate) fn note_well(
    bardo: &Bardo,
    note: &Note,
    about: Option<Div>,
    turn: impl IntoElement,
    cx: &App,
) -> Div {
    let faint = cx.theme().muted_foreground;
    let weight = match note.weight {
        FindingWeight::Serious => (Tone::Warning, Text::ScriptReviewSerious),
        FindingWeight::Minor => (Tone::Neutral, Text::ScriptReviewMinor),
    };
    let line = |label: Text, text: &str| {
        (!text.trim().is_empty()).then(|| {
            div()
                .text_caption()
                .text_color(faint)
                .child(SharedString::from(format!("{}: {text}", bardo.text(label))))
        })
    };
    kit::well(cx)
        .py_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(kit::chip(weight.0, tr(bardo, weight.1), cx))
                        .children(note.kind.map(|kind| {
                            div()
                                // Wraps where the panel is narrow, clear of `turn`.
                                .max_w_full()
                                .text_caption()
                                .font_semibold()
                                .child(tr(bardo, Text::FindingKindName(kind)))
                        })),
                )
                .child(turn),
        )
        .children(about)
        .child(
            div()
                .text_body()
                .font_semibold()
                .child(SharedString::from(note.what.to_owned())),
        )
        .children(line(Text::ScriptReviewWhy, note.why))
        .children(line(Text::ScriptReviewMend, note.mend))
}

/// A line that shows and hides the notes behind it, in line with the notes'
/// edge.
pub(crate) fn fold(
    id: String,
    said: SharedString,
    open: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    h_flex()
        .child(
            kit::button_with_icon(
                SharedString::from(id),
                if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                said,
                kit::Rank::Quiet,
            )
            .on_click(on_click),
        )
        .into_any_element()
}
