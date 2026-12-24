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
        .child(note_head(bardo, note.kind, note.weight, None, turn, cx))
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

/// The line a note starts with: how much it matters, of what kind it is
/// and, for what is heard, `when`; then what can be done with it.
pub(crate) fn note_head(
    bardo: &Bardo,
    kind: Option<FindingKind>,
    weight: FindingWeight,
    when: Option<SharedString>,
    acts: impl IntoElement,
    cx: &App,
) -> Div {
    let (tone, weight) = match weight {
        FindingWeight::Serious => (Tone::Warning, Text::ScriptReviewSerious),
        FindingWeight::Minor => (Tone::Neutral, Text::ScriptReviewMinor),
    };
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
                .child(kit::chip(tone, tr(bardo, weight), cx))
                // The kind and its time go to the next line together.
                .child(
                    // Wraps where the panel is narrow, clear of `acts`.
                    h_flex()
                        .max_w_full()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .text_caption()
                        .children(kind.map(|kind| {
                            div()
                                .max_w_full()
                                .font_semibold()
                                .child(tr(bardo, Text::FindingKindName(kind)))
                        }))
                        .children(
                            when.map(|when| {
                                div().text_color(cx.theme().muted_foreground).child(when)
                            }),
                        ),
                ),
        )
        .child(acts)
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
