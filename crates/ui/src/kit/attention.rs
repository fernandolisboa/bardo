//! The attention line (#899): a screen's notices as one line that never
//! wraps, and the list of them whole. What it names and in what order,
//! and what leaves a short line first, are `bardo_app`'s
//! (`attention_line`, `fit_attention`).

use bardo_app::{attention_line, fit_attention};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Hsla, Pixels, SharedString, div};

use super::line::yielding;
use super::{
    Piece, Rank, TextRoles as _, Tone, action, action_at_start, button_with_icon, buttons, line,
    needs, scaled, scaled_px, tip,
};
use crate::appearance::look;
use crate::layout::AttentionWords;
use crate::parts::{Action, Attention, Notice, OnClick};

/// What the line adds to a button's height, and the most the two take
/// together with the rule under them, at 100%: a style whose buttons are taller has no room around
/// them.
const AROUND: f32 = 8.;
const AT_MOST: f32 = 40.;
/// Between two pieces of the line.
const GAP: f32 = 8.;
/// The side of a notice's mark.
const MARK: f32 = 14.;

/// The parts of the attention line, for an arrangement to place.
pub struct AttentionShown {
    pub line: AnyElement,
    /// The line's ground, in the worst notice's tone.
    pub ground: Hsla,
    /// Every notice whole, worst first, while they are open.
    pub all: Option<AnyElement>,
}

/// Its tone's icon, or a spinner while it is at work.
fn mark(notice: &Notice, cx: &App) -> AnyElement {
    if notice.working {
        return Spinner::new().small().into_any_element();
    }
    Icon::new(notice.tone.icon())
        .size(scaled(MARK))
        .text_color(notice.tone.ink(cx))
        .flex_none()
        .into_any_element()
}

/// A notice in a few words, cut with an ellipsis where the line ends and
/// whole in its tooltip. `dotted` puts a middle dot before it.
fn name(notice: &Notice, dotted: bool, quiet: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    yielding(
        h_flex()
            .min_w_0()
            .gap_2()
            .text_body()
            .text_color(if quiet { t.text2 } else { t.text })
            .when(dotted, |row| {
                row.child(div().flex_none().text_color(t.text2).child("·"))
            })
            .when(quiet && notice.working, |row| {
                row.child(div().flex_none().child(mark(notice, cx)))
            })
            .child(
                div()
                    .id((
                        gpui_kit::ElementId::from(notice.id.clone()),
                        "attention-name",
                    ))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(notice.short.clone())
                    .tooltip(tip(notice.short.clone())),
            ),
    )
}

/// The attention line of `attention`, with its list while `open`; `None`
/// when there is nothing to say.
pub fn attention(
    attention: Attention,
    open: bool,
    words: &AttentionWords,
    toggle: OnClick,
    cx: &App,
) -> Option<AttentionShown> {
    let Attention {
        about: _,
        notices,
        unseen,
    } = attention;
    let weights: Vec<_> = notices.iter().map(|notice| notice.weight).collect();
    let shape = attention_line(&weights, notices.iter().position(|notice| notice.leads))?;
    let t = &look(cx).tokens;
    let control = Pixels::from(t.control.0 * f32::from(t.rem));
    let height =
        (control + scaled_px(AROUND)).min((scaled_px(AT_MOST) - t.border_width).max(control));
    let gap = scaled_px(GAP);
    let worst = &notices[shape.worst];
    let (ink, ground) = worst.tone.colors(cx);
    let alone = notices.len() == 1;
    // What the line starts with: the worst one's mark, and how many.
    let mut lead = h_flex()
        .flex_none()
        .gap_2()
        .items_center()
        .child(div().flex_none().child(mark(worst, cx)))
        .when(shape.count > 1, |lead| {
            lead.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_body()
                    .font_semibold()
                    .text_color(ink)
                    .child(SharedString::from(
                        words.count.replace("{n}", &shape.count.to_string()),
                    )),
            )
        })
        .into_any_element();
    let mut named: Vec<AnyElement> = shape
        .named
        .iter()
        .enumerate()
        .map(|(place, ix)| name(&notices[*ix], place > 0, false, cx))
        .collect();
    let at_work = shape.aside.is_some_and(|ix| notices[ix].working);
    let mut aside = shape.aside.map(|ix| name(&notices[ix], false, true, cx));
    // What it ends with never yields: what stops something, the only
    // notice's own action, *Unseen*, and what opens the rest.
    let on_line = |act: &Action| action(act, cx);
    let more = !alone || notices[0].says_more();
    let label = match (open, alone) {
        (true, _) => &words.fold,
        (false, true) => &words.details,
        (false, false) => &words.see_all,
    };
    let mut end = h_flex()
        .flex_none()
        .gap_2()
        .items_center()
        .children(
            shape
                .order
                .iter()
                .filter_map(|ix| notices[*ix].at_hand.as_ref())
                .map(on_line),
        )
        .children(
            notices
                .first()
                .filter(|notice| alone && notice.actions.len() == 1 && !open)
                .map(|notice| on_line(&notice.actions[0])),
        )
        .children(
            unseen
                .as_ref()
                .map(|unseen| on_line(unseen).debug_selector(|| "attention-unseen".into())),
        )
        .when(more, |end| {
            end.child(
                div()
                    .flex_none()
                    .debug_selector(|| "attention-see-all".into())
                    .child(
                        button_with_icon(
                            "attention-see-all",
                            if open {
                                IconName::ChevronUp
                            } else {
                                IconName::ChevronDown
                            },
                            label.clone(),
                            Rank::Quiet,
                        )
                        .on_click(move |event, window, cx| toggle(event, window, cx)),
                    ),
            )
        })
        .into_any_element();
    let all = (open && more).then(|| {
        let mut order = shape.order.clone();
        let mut left: Vec<Option<Notice>> = notices.into_iter().map(Some).collect();
        v_flex()
            .w_full()
            .gap_3()
            .children(
                order
                    .drain(..)
                    .enumerate()
                    .filter_map(|(place, ix)| Some((place, left[ix].take()?)))
                    .map(|(place, notice)| whole(notice, place > 0, cx)),
            )
            .into_any_element()
    });
    let line = line(height, gap, move |room, window, cx| {
        let lead_needs = needs(&mut lead, window, cx);
        let end_needs = needs(&mut end, window, cx);
        let named_needs: Vec<f32> = named
            .iter_mut()
            .map(|name| needs(name, window, cx).into())
            .collect();
        let aside_needs = aside
            .as_mut()
            .map(|aside| f32::from(needs(aside, window, cx)));
        // Between the mark, the names and the end.
        let words_room = room - lead_needs - end_needs - gap * 2.;
        let fit = fit_attention(
            words_room.into(),
            &named_needs,
            aside_needs,
            at_work,
            gap.into(),
        );
        let mut taken = Pixels::ZERO;
        let mut pieces = vec![Piece::whole(lead)];
        for (name, width) in named.into_iter().zip(&fit.named) {
            taken += Pixels::from(*width) + gap;
            pieces.push(Piece::held(name, Pixels::from(*width)));
        }
        let aside = aside.filter(|_| fit.aside);
        if aside.is_some() {
            taken += Pixels::from(aside_needs.unwrap_or(0.)) + gap;
        }
        // The end stands at the line's end.
        let free = room - lead_needs - end_needs - gap - taken - gap;
        if free > Pixels::ZERO {
            pieces.push(Piece::held(div().w_full().into_any_element(), free));
        }
        pieces.extend(aside.map(Piece::whole));
        pieces.push(Piece::whole(end));
        pieces
    });
    Some(AttentionShown {
        line: line.into_any_element(),
        ground,
        all,
    })
}

/// A notice where it stands by itself rather than in a line: in a review
/// before something goes out, or in a dialog.
pub fn standing(notice: Notice, cx: &App) -> AnyElement {
    // What only states something has no mark.
    let says = match notice.tone {
        // It wraps beside its info mark, not under the edge (#879).
        Tone::Neutral => div().min_w_0().text_caption().child(notice.text),
        tone => super::notice(tone, notice.text, cx).text_caption(),
    };
    v_flex()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .min_w_0()
                .gap_1()
                .items_center()
                .child(says)
                .children(notice.info.map(|info| div().flex_none().child(info))),
        )
        .children(notice.body)
        .when(!notice.actions.is_empty(), |column| {
            column.child(buttons().children(offers(&notice.actions, cx)))
        })
        .into_any_element()
}

/// [`standing`], with what it offers beside its sentence where both fit on
/// a line: for one that stands with others over what matters more (#984).
pub fn standing_in_line(notice: Notice, cx: &App) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .child(
            super::notice(notice.tone, notice.text, cx)
                .max_w_full()
                .text_caption(),
        )
        .children(offers(&notice.actions, cx))
        .into_any_element()
}

/// What a notice offers, under its text: a quiet first button starts at
/// the text's edge.
fn offers(actions: &[Action], cx: &App) -> Vec<gpui_kit::Div> {
    (actions.iter().enumerate())
        .map(|(ix, act)| match ix {
            0 => action_at_start(act, cx),
            _ => action(act, cx),
        })
        .collect()
}

/// A notice whole: its mark, all it says and all it offers.
fn whole(notice: Notice, ruled: bool, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let mark = mark(&notice, cx);
    let ink = match notice.tone {
        Tone::Danger => notice.tone.ink(cx),
        _ => t.text,
    };
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap_2()
        .when(ruled, |row| {
            row.pt_3().border_t(t.border_width).border_color(t.border)
        })
        .child(div().flex_none().pt(scaled(2.)).child(mark))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    h_flex()
                        .min_w_0()
                        .gap_1()
                        .items_start()
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .text_color(ink)
                                .child(notice.text),
                        )
                        .children(notice.info.map(|info| div().flex_none().child(info))),
                )
                .children(notice.body)
                .when(!notice.actions.is_empty(), |column| {
                    column.child(buttons().children(offers(&notice.actions, cx)))
                }),
        )
        .into_any_element()
}
