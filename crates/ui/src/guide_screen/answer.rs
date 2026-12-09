//! The answer page (#422, docs/spec/ask-bardo.md, "How a question
//! works"): a conversation in the Guide's content. Each question with its
//! answer: the lead, the numbered steps with *Show me* where a step has a
//! pointer, the sources as links into the guide, the marks, what it cost
//! and *Copy*. Under the last one, the question being answered with
//! *Stop* or its failure with *Try again*, then the follow-up field with
//! its own price, or *New question* once the conversation is full.
//!
//! An answer is the model's text: it is drawn as text, with the names it
//! marks in bold, and never as Markdown, so nothing in it is a link.
//! Every control is a button or a field, so Tab reaches each of them.

use std::ops::Range;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use bardo_app::bardo_domain::{HelpConversationId, HelpQuestionId, JobId};
use bardo_app::{
    AnswerKind, AnswerStep, AskRow, AskState, Bardo, BudgetConsent, FollowUp, GuidePlace, HelpPage,
    HelpPageTurn, HelpPending, HelpPendingState, HelpSource, MAX_CONVERSATION, SettingsTab, Text,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, ClipboardItem, ElementId, FontWeight, HighlightStyle, Pixels,
    SharedString, StyledText, canvas, div,
};

use super::{Confirm, GuideScreen, GuideScreenEvent};
use crate::appearance::look;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// The longest title a conversation gives the screen or a row, in
/// characters.
const TITLE_MOST: usize = 90;

/// A question as a title: on one line, cut to [`TITLE_MOST`].
pub(super) fn one_line(question: &str) -> String {
    let line = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= TITLE_MOST {
        return line;
    }
    let cut: String = line.chars().take(TITLE_MOST - 1).collect();
    format!("{}…", cut.trim_end())
}

/// The conversation's name: its first question, cut to a line.
pub(super) fn title(page: &HelpPage) -> String {
    let question = page
        .turns
        .first()
        .map(|turn| turn.turn.question.as_str())
        .or(page
            .pending
            .as_ref()
            .map(|pending| pending.question.as_str()))
        .unwrap_or_default();
    one_line(question)
}

/// Where a question's answer was drawn, for *Back to the answer*.
pub(super) fn turn_key(question: HelpQuestionId) -> String {
    format!("turn-{question}")
}

/// Records where a part of the page was drawn, under `key`.
fn probe(
    places: &Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    key: String,
) -> impl IntoElement + use<> {
    let places = Rc::clone(places);
    canvas(
        move |bounds, _, _| {
            places.borrow_mut().insert(key.clone(), bounds);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The *Ask Bardo* row's line: the model, the most the question can cost
/// and the keys that ask.
pub(super) fn price_line(bardo: &Bardo, ask: AskRow) -> String {
    bardo.text_with(
        Text::HelpAskRowReady,
        &[
            ("model", &bardo.text(Text::HelpModelName(ask.model))),
            ("price", &bardo.help_bound_text(ask.bound)),
        ],
    )
}

/// `text` with its `**names**` in bold and the marks gone. A mark with no
/// pair stays as written.
fn marked(text: &str) -> (String, Vec<Range<usize>>) {
    let parts: Vec<&str> = text.split("**").collect();
    let mut plain = String::with_capacity(text.len());
    let mut bold = Vec::new();
    for (ix, part) in parts.iter().enumerate() {
        let inside = ix % 2 == 1;
        if inside && ix + 1 == parts.len() {
            // Opened and never closed.
            plain.push_str("**");
            plain.push_str(part);
        } else if inside {
            if !part.is_empty() {
                bold.push(plain.len()..plain.len() + part.len());
            }
            plain.push_str(part);
        } else {
            plain.push_str(part);
        }
    }
    (plain, bold)
}

/// An answer's text, as text.
fn answer_text(text: &str) -> StyledText {
    let (plain, bold) = marked(text);
    StyledText::new(plain).with_highlights(bold.into_iter().map(|range| {
        (
            range,
            HighlightStyle {
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            },
        )
    }))
}

fn button_id(name: &str, a: usize, b: usize) -> ElementId {
    ElementId::Name(format!("guide-answer-{name}-{a}-{b}").into())
}

impl GuideScreen {
    /// The conversation: each question with its answer, the one being
    /// answered, and what comes next.
    pub(super) fn answer_content(&self, page: &HelpPage, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let last = page.turns.len().saturating_sub(1);
        let turns: Vec<AnyElement> = page
            .turns
            .iter()
            .enumerate()
            .map(|(ix, turn)| {
                let waits_reply = ix == last && page.pending.is_none();
                self.turn(page.conversation, ix, turn, waits_reply, cx)
            })
            .collect();
        let pending = page
            .pending
            .as_ref()
            .map(|pending| self.pending(pending, cx));
        let waiting = page
            .pending
            .as_ref()
            .is_some_and(|pending| pending.state == HelpPendingState::Waiting);
        // A follow-up follows an answer: a first question that failed has
        // *Try again*, and the field over the contents for another one.
        // The field stays while its question is answered, so the keyboard
        // stays in it.
        let next = (!page.turns.is_empty()).then(|| self.next(page, cx));
        // Nothing to remove while a first question is on its way.
        let manage = (!page.turns.is_empty() || !waiting)
            .then(|| self.manage(page.conversation, waiting, cx));
        v_flex()
            .gap_5()
            .text_sm()
            .children(turns)
            .children(pending)
            .children(next)
            .children(manage.map(|manage| {
                div()
                    .pt_3()
                    .border_t(t.border_width)
                    .border_color(t.border)
                    .child(manage)
            }))
            .into_any_element()
    }

    /// A small label over a part of the page.
    fn label(text: SharedString, cx: &Context<Self>) -> gpui_kit::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(look(cx).tokens.text2)
            .child(text.to_uppercase())
    }

    /// One question with its answer.
    fn turn(
        &self,
        conversation: HelpConversationId,
        ix: usize,
        shown: &HelpPageTurn,
        waits_reply: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let turn = &shown.turn;
        let question = v_flex()
            .gap_1()
            .child(Self::label(tr(bardo, Text::HelpAsked), cx))
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(turn.question.clone())),
            );
        let mut blocks: Vec<AnyElement> = vec![question.into_any_element()];
        let ask_again = |cx: &Context<Self>| {
            let question = turn.question.clone();
            h_flex().child(
                Button::new(button_id("again", ix, 0))
                    .small()
                    .outline()
                    .label(tr(bardo, Text::HelpAskAgain))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.ask_again(&question, window, cx);
                    })),
            )
        };
        let place = probe(&self.sections, turn_key(turn.id));
        let Some(answer) = &turn.answer else {
            blocks.push(
                kit::notice(Tone::Warning, tr(bardo, Text::HelpUnreadable), cx).into_any_element(),
            );
            blocks.push(ask_again(cx).into_any_element());
            return kit::card(cx)
                .relative()
                .p_4()
                .gap_3()
                .child(place)
                .children(blocks)
                .into_any_element();
        };
        let kind = match answer.kind {
            AnswerKind::Answer | AnswerKind::Question => None,
            AnswerKind::NotCovered => Some(Text::HelpNotCovered),
            AnswerKind::OutOfScope => Some(Text::HelpOutOfScope),
        };
        blocks.extend(
            kind.map(|kind| kit::notice(Tone::Info, tr(bardo, kind), cx).into_any_element()),
        );
        if !answer.reply.trim().is_empty() {
            blocks.push(div().child(answer_text(&answer.reply)).into_any_element());
        }
        if !answer.steps.is_empty() {
            let steps = answer.steps.iter().enumerate().map(|(step, shown)| {
                // A pointer whose place or control this version no longer
                // has was dropped when the answer was read: plain text.
                let show = shown.pointer.map(|_| {
                    let from = AnswerStep {
                        conversation,
                        question: turn.id,
                        step,
                    };
                    Button::new(button_id("show", ix, step))
                        .small()
                        .outline()
                        .icon(IconName::Eye)
                        .label(tr(bardo, Text::GuideShowMe))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(GuideScreenEvent::ShowStep(from));
                        }))
                });
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .flex_none()
                            .w_5()
                            .text_color(t.text2)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(format!("{}.", step + 1))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .child(div().child(answer_text(&shown.text)))
                            .children(show.map(|show| h_flex().child(show))),
                    )
            });
            blocks.push(v_flex().gap_3().children(steps).into_any_element());
        }
        if answer.kind == AnswerKind::Question && waits_reply {
            blocks.push(
                kit::notice(Tone::Info, tr(bardo, Text::HelpQuestionBack), cx).into_any_element(),
            );
        }
        if answer.unconfirmed {
            blocks.push(
                kit::notice(Tone::Warning, tr(bardo, Text::HelpUnconfirmed), cx).into_any_element(),
            );
        }
        if answer.unknown_names {
            blocks.push(
                kit::notice(Tone::Info, tr(bardo, Text::HelpUnknownNames), cx).into_any_element(),
            );
        }
        if !shown.sources.is_empty() {
            let heading = match answer.kind {
                AnswerKind::NotCovered => Text::HelpNearest,
                _ => Text::HelpSources,
            };
            blocks.push(self.sources(ix, heading, &shown.sources, cx));
        }
        if turn.older_version {
            blocks.push(
                v_flex()
                    .gap_2()
                    .child(kit::notice(Tone::Info, tr(bardo, Text::HelpOlder), cx))
                    .child(ask_again(cx))
                    .into_any_element(),
            );
        }
        // What it cost and the model that answered, then Copy.
        let cost = match turn.billed {
            Some(billed) => bardo.text_with(
                Text::HelpCost,
                &[("cost", &bardo.price(billed)), ("model", &turn.model)],
            ),
            None => bardo.text_with(Text::HelpCostUnknown, &[("model", &turn.model)]),
        };
        let (id, text) = (turn.id, answer.as_plain_text());
        let copied = self.copied == Some(turn.id);
        blocks.push(
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text2)
                        .child(SharedString::from(cost)),
                )
                .child(
                    Button::new(button_id("copy", ix, 0))
                        .small()
                        .ghost()
                        .icon(if copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .label(tr(
                            bardo,
                            if copied {
                                Text::HelpCopied
                            } else {
                                Text::HelpCopy
                            },
                        ))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            this.copied = Some(id);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        kit::card(cx)
            .relative()
            .p_4()
            .gap_3()
            .child(place)
            .children(blocks)
            .into_any_element()
    }

    /// An answer's sources: a link into the guide each, or text when this
    /// version's guide no longer has the page or the section.
    fn sources(
        &self,
        ix: usize,
        heading: Text,
        sources: &[HelpSource],
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let links = sources
            .iter()
            .enumerate()
            .map(|(at, source)| match &source.title {
                Some(title) => {
                    let (page, section) = (source.page.clone(), source.section.clone());
                    h_flex()
                        .child(
                            Button::new(button_id("source", ix, at))
                                .small()
                                .link()
                                .label(SharedString::from(title.clone()))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open(&page, section.as_deref(), cx);
                                })),
                        )
                        .into_any_element()
                }
                None => div()
                    .text_color(t.text2)
                    .child(SharedString::from(source.source.clone()))
                    .into_any_element(),
            });
        v_flex()
            .gap_1()
            .child(Self::label(tr(bardo, heading), cx))
            .children(links)
            .into_any_element()
    }

    /// The question being answered, with *Stop*; or the one that failed,
    /// with its reason and *Try again*.
    fn pending(&self, pending: &HelpPending, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let job: JobId = pending.job;
        let question = v_flex()
            .gap_1()
            .child(Self::label(tr(bardo, Text::HelpAsked), cx))
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(pending.question.clone())),
            );
        let state = match &pending.state {
            HelpPendingState::Waiting => h_flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(
                            div()
                                .text_color(t.text2)
                                .child(tr(bardo, Text::HelpWaiting)),
                        ),
                )
                .child(
                    Button::new("guide-answer-stop")
                        .small()
                        .outline()
                        .label(tr(bardo, Text::HelpStop))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.stop(job, cx);
                        })),
                )
                .into_any_element(),
            HelpPendingState::Failed { kind, detail } => v_flex()
                .gap_2()
                .child(kit::notice(Tone::Danger, tr(bardo, Text::HelpFailed), cx))
                .child(div().child(tr(bardo, Text::JobFailureKindName(*kind))))
                .children((!detail.trim().is_empty()).then(|| {
                    div()
                        .text_xs()
                        .text_color(t.text2)
                        .child(SharedString::from(detail.clone()))
                }))
                .child(
                    h_flex().child(
                        Button::new("guide-answer-try-again")
                            .small()
                            .primary()
                            .label(tr(bardo, Text::HelpTryAgain))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.try_again(job, BudgetConsent::Ask, cx);
                            })),
                    ),
                )
                .into_any_element(),
        };
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(question)
            .child(state)
            .into_any_element()
    }

    /// The follow-up's price, for what is typed in its field.
    fn follow_row(&self, conversation: HelpConversationId, cx: &Context<Self>) -> Option<AskRow> {
        if self.follow_text.trim().is_empty() {
            return None;
        }
        let mut kept = self.follow_row.borrow_mut();
        if let Some((text, of, stamp, row)) = &*kept
            && *text == self.follow_text
            && *of == conversation
            && *stamp == self.stamp
        {
            return Some(*row);
        }
        let row = self.bardo.read(cx).help_ask_row(
            &self.follow_text,
            self.asked_from,
            self.video,
            Some(conversation),
        );
        *kept = Some((self.follow_text.clone(), conversation, self.stamp, row));
        Some(row)
    }

    /// Under the last answer: the follow-up field with its own price, or
    /// *New question* once the conversation holds its most.
    fn next(&self, page: &HelpPage, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let state = match page.follow_up {
            FollowUp::Full => {
                return v_flex()
                    .gap_2()
                    .child(SharedString::from(bardo.text_with(
                        Text::HelpFull,
                        &[("count", &MAX_CONVERSATION.to_string())],
                    )))
                    .child(
                        h_flex().child(
                            Button::new("guide-answer-new")
                                .small()
                                .primary()
                                .label(tr(bardo, Text::HelpNewQuestion))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.clear_search(window, cx);
                                    this.focus_search(window, cx);
                                })),
                        ),
                    )
                    .into_any_element();
            }
            FollowUp::Open(state) => state,
        };
        let row = self.follow_row(page.conversation, cx);
        let label = match row {
            Some(row) => SharedString::from(bardo.text_with(
                Text::HelpFollowUpAsk,
                &[("price", &bardo.help_bound_text(row.bound))],
            )),
            None => tr(bardo, Text::HelpAskRow),
        };
        let why = match state {
            AskState::Ready => None,
            AskState::MissingKey => Some(
                v_flex()
                    .gap_1()
                    .child(kit::notice(
                        Tone::Info,
                        tr(bardo, Text::HelpAskRowMissingKey),
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            Button::new("guide-answer-add-key")
                                .small()
                                .link()
                                .label(tr(bardo, Text::HelpAskRowAddKey))
                                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                    cx.emit(GuideScreenEvent::Go(GuidePlace::Settings(
                                        SettingsTab::Keys,
                                    )));
                                })),
                        ),
                    )
                    .into_any_element(),
            ),
            AskState::Busy => Some(
                kit::notice(Tone::Info, tr(bardo, Text::HelpAskRowBusy), cx).into_any_element(),
            ),
        };
        v_flex()
            .gap_2()
            .child(
                // In a narrow window the button goes under the field.
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_48()
                            .child(Input::new(&self.follow_up).small()),
                    )
                    .child(
                        Button::new("guide-answer-follow-up")
                            .small()
                            .primary()
                            .label(label)
                            .disabled(row.is_none() || state != AskState::Ready)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_follow_up(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::HelpFollowUpHint)),
            )
            .children(why)
            .into_any_element()
    }

    /// *Delete* and *Clear my questions*, each asking once before it
    /// removes anything. The two buttons stay while the question shows
    /// under them, so the keyboard keeps its place and Tab goes on to the
    /// answers.
    fn manage(
        &self,
        conversation: HelpConversationId,
        waiting: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        // While a question is answered, its answer would be saved into
        // what was just removed: this conversation's for *Delete*, any
        // for *Clear my questions*.
        let any_waiting = waiting || bardo.help_ask_state() == AskState::Busy;
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("guide-answer-delete")
                    .small()
                    .ghost()
                    .icon(IconName::Delete)
                    .label(tr(bardo, Text::HelpDelete))
                    .disabled(waiting)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.ask_before(Confirm::Delete(conversation), cx);
                    })),
            )
            .child(
                Button::new("guide-answer-clear")
                    .small()
                    .ghost()
                    .label(tr(bardo, Text::HelpClear))
                    .disabled(any_waiting)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.ask_before(Confirm::Clear, cx);
                    })),
            );
        let confirm = self.confirm.filter(|confirm| match confirm {
            Confirm::Delete(_) => !waiting,
            Confirm::Clear => !any_waiting,
        });
        let asked = confirm.map(|confirm| {
            let (question, yes) = match confirm {
                Confirm::Delete(_) => (Text::HelpDeleteConfirm, Text::HelpDeleteYes),
                Confirm::Clear => (Text::HelpClearConfirm, Text::HelpClearYes),
            };
            v_flex()
                .gap_2()
                .child(kit::notice(Tone::Warning, tr(bardo, question), cx))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("guide-answer-confirm")
                                .small()
                                .danger()
                                .label(tr(bardo, yes))
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.remove(confirm, window, cx);
                                    },
                                )),
                        )
                        .child(
                            Button::new("guide-answer-cancel")
                                .small()
                                .ghost()
                                .label(tr(bardo, Text::HelpCancel))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.confirm = None;
                                    cx.notify();
                                })),
                        ),
                )
        });
        v_flex()
            .gap_3()
            .child(buttons)
            .children(asked)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_marked_in_bold_lose_their_marks_and_keep_their_place() {
        let (plain, bold) = marked("Open **Products** and click **New product**.");
        assert_eq!(plain, "Open Products and click New product.");
        let names: Vec<&str> = bold.iter().map(|range| &plain[range.clone()]).collect();
        assert_eq!(names, ["Products", "New product"]);
    }

    #[test]
    fn a_mark_with_no_pair_stays_as_written() {
        let (plain, bold) = marked("Open **Products and stop");
        assert_eq!(plain, "Open **Products and stop");
        assert!(bold.is_empty());
        let (plain, bold) = marked("São **Configurações** › **Chaves");
        assert_eq!(plain, "São Configurações › **Chaves");
        assert_eq!(&plain[bold[0].clone()], "Configurações");
    }

    #[test]
    fn an_answer_is_never_read_as_markdown() {
        // A link the model wrote stays text: there is nothing to click.
        let (plain, bold) = marked("See [here](https://example.com) and `code`.");
        assert_eq!(plain, "See [here](https://example.com) and `code`.");
        assert!(bold.is_empty());
    }
}
