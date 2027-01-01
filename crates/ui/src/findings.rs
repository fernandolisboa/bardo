//! How a note of an AI check of the user's work (#789) reads on screen:
//! what it is about, what is wrong, why that matters and what would mend
//! it. Each stage puts it beside the thing it read.

use bardo_app::bardo_domain::{FindingKind, FindingWeight};
use bardo_app::{Bardo, FindingView, ReviewView, Text};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Window, div};

use crate::icons::Lucide;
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
    note_in(kit::well(cx).py_2(), bardo, note, about, turn, cx)
}

/// The same note inside a card's row, where a well would be a box in a box:
/// a rule at its left sets it apart (#969).
pub(crate) fn note_ruled(
    bardo: &Bardo,
    note: &Note,
    about: Option<Div>,
    turn: impl IntoElement,
    cx: &App,
) -> Div {
    let tone = match note.weight {
        FindingWeight::Serious => Tone::Warning,
        FindingWeight::Minor => Tone::Neutral,
    };
    note_in(kit::ruled(tone.ink(cx)), bardo, note, about, turn, cx)
}

fn note_in(
    frame: Div,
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
    // One note's *Dismiss* from the next one's.
    let turn = kit::about(
        div().max_w_full().child(turn),
        SharedString::from(format!("acts: {} {} {}", note.what, note.why, note.mend)),
        note.what.to_owned(),
    );
    frame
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

/// Where a stage's AI checks stand, for the button that opens them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ChecksStand {
    pub(crate) open: usize,
    pub(crate) serious: usize,
    pub(crate) working: bool,
    /// One stopped, or did not start by itself.
    pub(crate) stopped: bool,
}

/// The button of a stage's AI checks, in its toolbar (#899), with how many
/// notes are open. A mark says that one is at work, or that one stopped or
/// did not start. `short`, for a toolbar with no room for more, leaves its
/// name to the tooltip.
pub(crate) fn checks_button(
    bardo: &Bardo,
    stand: ChecksStand,
    shown: bool,
    short: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let ChecksStand {
        open,
        serious,
        working,
        stopped,
    } = stand;
    let counts = [("n", open.to_string()), ("s", serious.to_string())];
    let counts = counts.each_ref().map(|(name, n)| (*name, n.as_str()));
    let says = if working {
        tr(bardo, Text::ChecksButtonRunning)
    } else if stopped {
        tr(bardo, Text::ChecksButtonStopped)
    } else if serious > 0 {
        bardo.text_with(Text::ChecksButtonSerious, &counts).into()
    } else if open > 0 {
        bardo.text_with(Text::ChecksButtonOpen, &counts[..1]).into()
    } else {
        tr(bardo, Text::ChecksButtonHint)
    };
    let mark = if working {
        Some(Spinner::new().small().into_any_element())
    } else if stopped {
        Some(
            Icon::new(Tone::Danger.icon())
                .size(kit::scaled(14.))
                .text_color(Tone::Danger.ink(cx))
                .into_any_element(),
        )
    } else {
        (open > 0).then(|| {
            let tone = if serious > 0 {
                Tone::Warning
            } else {
                Tone::Info
            };
            kit::count(tone, open, cx).into_any_element()
        })
    };
    let (icon, name) = (Lucide::ScanEye, tr(bardo, Text::ChecksButton));
    if short {
        kit::unnamed_button_with_icon("stage-checks", icon, name, kit::Rank::Secondary)
            .px(kit::scaled(6.))
    } else {
        kit::button_with_icon("stage-checks", icon, name, kit::Rank::Secondary)
    }
    .children(mark)
    .selected(shown)
    .on_click(on_click)
    .tooltip(says)
    .into_any_element()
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
        .flex_wrap()
        .gap_x_2()
        .gap_y_1()
        .items_center()
        .child(
            // With less than this left beside them, `acts` go to a line of
            // their own rather than break the kind's words.
            h_flex()
                .flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(kit::scaled(180.))
                .min_w_0()
                .max_w_full()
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
                                .debug_selector(|| "note-kind".into())
                        }))
                        .children(
                            when.map(|when| {
                                div().text_color(cx.theme().muted_foreground).child(when)
                            }),
                        ),
                ),
        )
        .child(
            div()
                .flex_none()
                .max_w_full()
                .ml_auto()
                .child(acts)
                .debug_selector(|| "note-acts".into()),
        )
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
        .child(kit::line_start(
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
        ))
        .into_any_element()
}

/// The most open notes a card shows at once: past it the minor ones fold
/// behind a line, so what comes after the card stays near.
const SHOWN: usize = 5;

/// The open notes of `review` that stand on their own, and those folded
/// behind a line: the minor ones, or past the first when none is serious.
pub(crate) fn folded(review: &ReviewView) -> (Vec<&FindingView>, Vec<&FindingView>) {
    if review.open.len() <= SHOWN {
        return (review.open.iter().collect(), Vec::new());
    }
    let (serious, minor): (Vec<_>, Vec<_>) = review
        .open
        .iter()
        .partition(|finding| finding.weight == FindingWeight::Serious);
    if serious.is_empty() {
        (minor[..SHOWN].to_vec(), minor[SHOWN..].to_vec())
    } else {
        (serious, minor)
    }
}

/// What the line over the folded notes says: `stand` are those before it.
pub(crate) fn folded_said(bardo: &Bardo, stand: &[&FindingView], behind: usize) -> SharedString {
    let said = if stand
        .iter()
        .all(|finding| finding.weight == FindingWeight::Minor)
    {
        Text::counted(
            behind,
            Text::ScriptReviewFoldedOne,
            Text::ScriptReviewFolded,
        )
    } else if behind == 1 {
        Text::ScriptReviewFoldedMinorOne
    } else {
        Text::ScriptReviewFoldedMinor
    };
    SharedString::from(bardo.text_with(said, &[("n", &behind.to_string())]))
}

/// What the line over the dismissed notes says.
pub(crate) fn dismissed_said(bardo: &Bardo, dismissed: usize) -> SharedString {
    match dismissed {
        1 => tr(bardo, Text::ScriptReviewDismissedOne),
        n => SharedString::from(
            bardo.text_with(Text::ScriptReviewDismissed, &[("n", &n.to_string())]),
        ),
    }
}

/// Who read what a review is of, and when.
pub(crate) fn checked_said(bardo: &Bardo, review: &ReviewView) -> SharedString {
    SharedString::from(bardo.text_with(
        Text::ScriptReviewCheckedAt,
        &[
            ("when", &bardo.time_ago(review.reviewed_at)),
            ("model", bardo_app::model_name(&review.model)),
        ],
    ))
}

/// How many notes are `open` on a picture or a clip and how many are
/// `serious`, in the few words a scene's row has room for (#791, #792).
pub(crate) fn notes_said(bardo: &Bardo, open: usize, serious: usize) -> (Tone, SharedString) {
    let text = match (open, serious) {
        (1, 0) => Text::ScriptReviewOpenOne,
        (_, 0) => Text::ScriptReviewOpen,
        (1, _) => Text::PictureReviewNotesSeriousOne,
        (open, serious) if open == serious => Text::PictureReviewNotesSerious,
        _ => Text::PictureReviewNotesSome,
    };
    let said = bardo.text_with(
        text,
        &[("n", &open.to_string()), ("s", &serious.to_string())],
    );
    let tone = if serious > 0 {
        Tone::Warning
    } else {
        Tone::Info
    };
    (tone, SharedString::from(said))
}
