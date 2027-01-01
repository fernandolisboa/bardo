//! The AI bridge over a cut (#363, ADR-0050): the inspector's section for
//! the clip after a cut, which asks a model for a short clip from the last
//! frame before the cut to the first frame after it, and a band on V1 over
//! each bridge waiting for review. Asking, previewing, using and
//! discarding go through `Bardo`; using lays it over the cut in one
//! undoable edit.

use bardo_app::bardo_domain::{BridgeId, FindingWeight, ReviewedThing, TypedText, timecode};
use bardo_app::{
    Bardo, BridgeAsk, BridgeError, BridgeOptions, BridgeState, BridgeView, BudgetConsent,
    EditorView, FindingView, ReviewView, SpendEstimate, Text,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, MouseButton, MouseDownEvent, SharedString, Window, div, px,
};

use super::bridge_notes::{cut_of, two_lines};
use super::tokens::*;
use super::{EditorScreen, color, icon, label, tool_button};
use crate::findings::{checked_said, dismissed_said, folded, folded_said, notes_said};
use crate::icons::Lucide;
use crate::kit::{self, As, Spoken as _, Ways, grouped};
use crate::shell::tr;
use crate::spend::budget_question;

/// The panel that asks for a bridge, while open: none of it is saved.
#[derive(Default)]
pub(super) struct BridgeForm {
    /// What the cut offers, read when the panel opened.
    options: Option<BridgeOptions>,
    /// The name its note is kept under, which tells its cut from others.
    note: Option<TypedText>,
    /// The picked model, by index in the options.
    model: usize,
    /// The picked length, in seconds.
    seconds: u32,
    /// Asking would reach a budget: the ask and what it would cost.
    ask: Option<(BridgeAsk, Box<SpendEstimate>)>,
    /// The notes put aside of the bridge on show are shown too.
    aside: bool,
    /// So are the notes folded behind the first ones.
    unfolded: bool,
}

impl BridgeForm {
    /// The cut the panel is open on.
    pub(super) fn cut(&self) -> Option<usize> {
        self.options.as_ref().map(|options| options.cut)
    }
}

/// How many of a review's open notes are serious.
fn serious(review: &ReviewView) -> usize {
    let serious = |finding: &&FindingView| finding.weight == FindingWeight::Serious;
    review.open.iter().filter(serious).count()
}

/// The bridge the clip at `index` shows: the one over the cut into it, or
/// one whose cut changed and whose stretch reaches into the clip.
fn bridge_for(view: &EditorView, index: usize) -> Option<&BridgeView> {
    view.bridges
        .iter()
        .find(|bridge| bridge.cut == Some(index))
        .or_else(|| {
            let clip = view.clips.get(index)?;
            let end = clip.at + clip.duration;
            view.bridges
                .iter()
                .find(|bridge| bridge.cut.is_none() && bridge.from < end && bridge.to > clip.at)
        })
}

impl EditorScreen {
    /// The inspector's AI bridge for the clip at `index`: the bridge over
    /// the cut into it, or the button and panel that ask for one. The
    /// first clip has no cut before it.
    pub(super) fn render_bridge_controls(
        &self,
        index: usize,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let editor = self.editor.as_ref()?;
        let view = editor.view();
        let existing = bridge_for(view, index);
        if index == 0 && existing.is_none() {
            return None;
        }
        let hint = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        let section = v_flex()
            .gap_1p5()
            .child(label(tr(bardo, Text::EditorBridge), TEXT_3));
        let body = match existing {
            Some(bridge) => self.render_bridge(bardo, bridge, editor.previewed_bridge(), cx),
            None if self.bridge.cut() == Some(index) => self.render_bridge_form(bardo, cx),
            None => {
                let open = tool_button(
                    "bridge-smooth",
                    tr(bardo, Text::EditorBridgeSmooth),
                    true,
                    false,
                )
                .debug_selector(|| "bridge-smooth".into())
                .border_1()
                .border_color(color(OUTLINE))
                .child(
                    Icon::new(Lucide::Sparkles)
                        .size_4()
                        .text_color(color(ACCENT)),
                )
                .child(tr(bardo, Text::EditorBridgeSmooth))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_bridge_form(index, window, cx);
                }));
                let waits = self.waiting_note(view, index).map(|note| {
                    let said = bardo.text_with(Text::EditorBridgeNoteWaits, &[("note", note)]);
                    two_lines(
                        "bridge-note-waits",
                        said.into(),
                        note.to_owned().into(),
                        TEXT_2,
                    )
                });
                v_flex()
                    .gap_1p5()
                    .children(waits)
                    .child(h_flex().child(open))
                    .child(hint(tr(bardo, Text::EditorBridgeHint)))
                    .into_any_element()
            }
        };
        Some(section.child(body).into_any_element())
    }

    /// A bridge asked for: being made, failed, made and waiting for
    /// review, or left behind by a cut that changed.
    fn render_bridge(
        &self,
        bardo: &Bardo,
        bridge: &BridgeView,
        previewed: Option<BridgeId>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let id = bridge.id;
        let line = |text: SharedString| {
            div()
                .text_size(px(12.))
                .text_color(color(TEXT_2))
                .child(text)
        };
        let button = |name: &'static str, text: Text| {
            tool_button(name, tr(bardo, text), true, false)
                .border_1()
                .border_color(color(OUTLINE))
                .child(tr(bardo, text))
        };
        let covers = line(
            bardo
                .text_with(
                    Text::EditorBridgeCovers,
                    &[
                        ("from", &timecode(bridge.from)),
                        ("to", &timecode(bridge.to)),
                    ],
                )
                .into(),
        );
        let discard = button("bridge-discard", Text::EditorBridgeDiscard).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                this.bridge_action(cx, |bardo, editor| bardo.discard_bridge(editor, id));
            },
        ));
        let mut body = v_flex().gap_1p5();
        if bridge.cut.is_none() {
            return body
                .child(line(tr(bardo, Text::EditorBridgeStale)))
                .child(h_flex().gap_1().child(discard))
                .into_any_element();
        }
        body = body.child(covers);
        match &bridge.state {
            BridgeState::Making => body
                .child(line(
                    bardo
                        .text_with(Text::EditorBridgeMaking, &[("model", &bridge.model)])
                        .into(),
                ))
                .into_any_element(),
            BridgeState::Failed(failure) => {
                let job = bridge.job;
                let retry = button("bridge-retry", Text::EditorBridgeRetry).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        let result = this.bardo.read(cx).retry_job(job);
                        this.error = result.err().map(|error| error.message());
                        this.reload(cx);
                    },
                ));
                body.child(label(tr(bardo, Text::EditorBridgeFailed), ERROR).whitespace_normal())
                    .children(
                        failure
                            .as_ref()
                            .map(|failure| line(tr(bardo, Text::JobFailureKindName(failure.kind)))),
                    )
                    .child(h_flex().gap_1().child(retry).child(discard))
                    .into_any_element()
            }
            BridgeState::Ready { .. } => {
                let previewing = previewed == Some(id);
                let preview = tool_button(
                    "bridge-preview",
                    tr(
                        bardo,
                        if previewing {
                            Text::EditorBridgeStopPreview
                        } else {
                            Text::EditorBridgePreview
                        },
                    ),
                    true,
                    previewing,
                )
                .border_1()
                .border_color(color(OUTLINE))
                .child(icon(
                    if previewing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    TEXT_2,
                ))
                .child(tr(
                    bardo,
                    if previewing {
                        Text::EditorBridgeStopPreview
                    } else {
                        Text::EditorBridgePreview
                    },
                ))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let Some(editor) = this.editor.as_mut() else {
                        return;
                    };
                    editor.preview_bridge((!previewing).then_some(id));
                    // It plays from a second before the bridge.
                    if !previewing && !editor.is_playing() {
                        this.toggle_play(cx);
                    }
                    cx.notify();
                }));
                let use_it =
                    tool_button("bridge-use", tr(bardo, Text::EditorBridgeUse), true, true)
                        .border_1()
                        .border_color(color(ACCENT))
                        .child(tr(bardo, Text::EditorBridgeUse))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.bridge_action(cx, |bardo, editor| bardo.use_bridge(editor, id));
                        }));
                body.child(line(
                    bardo
                        .text_with(
                            Text::EditorBridgeReady,
                            &[
                                ("model", &bridge.model),
                                ("seconds", &bridge.seconds.to_string()),
                            ],
                        )
                        .into(),
                ))
                .child(h_flex().gap_1().child(preview))
                .child(h_flex().gap_1().child(use_it).child(discard))
                .children(
                    bridge
                        .review
                        .as_ref()
                        .map(|review| self.render_bridge_notes(bardo, id, review, cx)),
                )
                .into_any_element()
            }
        }
    }

    /// What the check of the video's clips said of a made bridge (#792).
    fn render_bridge_notes(
        &self,
        bardo: &Bardo,
        id: BridgeId,
        review: &ReviewView,
        cx: &Context<Self>,
    ) -> AnyElement {
        let said = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_2))
                .child(text)
        };
        let part = |label: Text, text: &str| {
            (!text.trim().is_empty())
                .then(|| said(SharedString::from(format!("{}: {text}", bardo.text(label)))))
        };
        let note = |finding: &FindingView, dismissed: bool| {
            let (at, index) = (review.reviewed_at, finding.index);
            let (weight, ink) = match finding.weight {
                FindingWeight::Serious => (Text::ScriptReviewSerious, WARNING),
                FindingWeight::Minor => (Text::ScriptReviewMinor, TEXT_2),
            };
            let turn = tool_button(
                ("bridge-note", index),
                tr(
                    bardo,
                    if dismissed {
                        Text::ScriptReviewRestore
                    } else {
                        Text::ScriptReviewDismiss
                    },
                ),
                true,
                false,
            )
            .border_1()
            .border_color(color(OUTLINE))
            .child(tr(
                bardo,
                if dismissed {
                    Text::ScriptReviewRestore
                } else {
                    Text::ScriptReviewDismiss
                },
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let Some(editor) = this.editor.as_ref() else {
                    return;
                };
                let thing = ReviewedThing::bridge(editor.project(), id);
                this.error = this
                    .bardo
                    .read(cx)
                    .dismiss_made_finding(&thing, at, index, !dismissed)
                    .err()
                    .map(|error| error.message());
                this.reload(cx);
            }));
            let kind = finding.kind.map(Text::FindingKindName);
            v_flex()
                .gap_1()
                .pt_1p5()
                .border_t_1()
                .border_color(color(OUTLINE))
                .child(
                    h_flex()
                        .gap_1p5()
                        .flex_wrap()
                        .child(label(tr(bardo, weight), ink))
                        .children(kind.map(|kind| label(tr(bardo, kind), TEXT_2))),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(color(TEXT))
                        .child(SharedString::from(finding.what.clone())),
                )
                .children(part(Text::ScriptReviewWhy, &finding.why))
                .children(part(Text::ScriptReviewMend, &finding.mend))
                .child(h_flex().child(turn))
        };
        let (stand, behind) = folded(review);
        let unfolded = self.bridge.unfolded;
        let more = (!behind.is_empty()).then(|| {
            h_flex().child(
                tool_button(
                    "bridge-notes-folded",
                    folded_said(bardo, &stand, behind.len()),
                    true,
                    unfolded,
                )
                .child(folded_said(bardo, &stand, behind.len()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.bridge.unfolded = !this.bridge.unfolded;
                    cx.notify();
                })),
            )
        });
        let aside = self.bridge.aside;
        let toggle = (!review.dismissed.is_empty()).then(|| {
            h_flex().child(
                tool_button(
                    "bridge-notes-aside",
                    dismissed_said(bardo, review.dismissed.len()),
                    true,
                    aside,
                )
                .child(dismissed_said(bardo, review.dismissed.len()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.bridge.aside = !this.bridge.aside;
                    cx.notify();
                })),
            )
        });
        let none = review.open.is_empty().then(|| {
            let text = if review.dismissed.is_empty() {
                Text::ScriptReviewClean
            } else {
                Text::ScriptReviewNoOpen
            };
            said(tr(bardo, text))
        });
        v_flex()
            .gap_1p5()
            .pt_1p5()
            .child(label(tr(bardo, Text::ClipReviewBridge), TEXT_3))
            .children(none)
            .children(stand.iter().map(|finding| note(finding, false)))
            .children(more)
            .children(
                behind
                    .iter()
                    .filter(|_| unfolded)
                    .map(|finding| note(finding, false)),
            )
            .children(toggle)
            .children(
                review
                    .dismissed
                    .iter()
                    .filter(|_| aside)
                    .map(|finding| note(finding, true)),
            )
            .children(
                [
                    (checked_said(bardo, review), Some(review.reviewed_at)),
                    (tr(bardo, Text::ClipReviewFramesOnly), None),
                ]
                .map(|(text, at)| {
                    let line = div()
                        .text_size(px(11.))
                        .text_color(color(TEXT_3))
                        .child(text);
                    match at {
                        Some(at) => {
                            kit::dated("clip-review-checked", line, bardo, at).into_any_element()
                        }
                        None => line.into_any_element(),
                    }
                }),
            )
            .into_any_element()
    }

    /// The open panel: the models that fit, the length, a note, the price,
    /// and Make.
    fn render_bridge_form(&self, bardo: &Bardo, cx: &Context<Self>) -> AnyElement {
        let Some(options) = self.bridge.options.as_ref() else {
            return div().into_any_element();
        };
        let hint = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        // A note naming a real person of the dossier goes into the
        // bridge's prompt, which is then not sent (#435).
        let note = self.bridge_note.read(cx).value().to_string();
        let real_person = self.editor.as_ref().and_then(|editor| {
            let name = bardo.real_person_in(editor.project(), &note).ok()??;
            Some(SharedString::from(bardo.text_with(
                Text::DossierPromptRealPerson,
                &[("name", &name)],
            )))
        });
        let cancel = tool_button(
            "bridge-cancel",
            tr(bardo, Text::EditorBridgeCancel),
            true,
            false,
        )
        .debug_selector(|| "bridge-cancel".into())
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorBridgeCancel))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.drop_bridge_note(cx);
            this.bridge = BridgeForm::default();
            cx.notify();
        }));
        // Where the panel only says why there is no bridge, the note is not
        // in sight: it is not dropped unseen.
        let close = tool_button(
            "bridge-cancel",
            tr(bardo, Text::EditorBridgeCancel),
            true,
            false,
        )
        .debug_selector(|| "bridge-cancel".into())
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorBridgeCancel))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.bridge = BridgeForm::default();
            cx.notify();
        }));
        let refusal = options
            .refusal
            .map(|refusal| BridgeError::Refused(refusal).message())
            .or_else(|| options.found_frame.map(Text::FoundFrameRefused))
            .or_else(|| {
                options
                    .models
                    .is_empty()
                    .then_some(Text::EditorBridgeNoModel)
            });
        if let Some(refusal) = refusal {
            return v_flex()
                .gap_1p5()
                .child(super::refusal(refusal, TEXT_2, bardo))
                .child(h_flex().child(close))
                .into_any_element();
        }
        let picked = options.models.get(self.bridge.model);
        let models = h_flex()
            .flex_wrap()
            .gap_1()
            .children(options.models.iter().enumerate().map(|(n, model)| {
                let active = n == self.bridge.model;
                let mut name = model.model.name.to_string();
                if options.shares_its_name(n) {
                    let provider = Text::ProviderName(model.model.id.provider());
                    name = format!("{name} · {}", bardo.text(provider));
                }
                let name = SharedString::from(name);
                tool_button(("bridge-model", n), name.clone(), true, active)
                    .chosen(active)
                    .h(px(24.))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(name)
                    .when(!active, |button| {
                        button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.pick_bridge_model(n);
                            cx.notify();
                        }))
                    })
            }));
        let lengths = picked.map(|model| model.lengths.as_slice()).unwrap_or(&[]);
        let at = lengths
            .iter()
            .position(|length| length.seconds == self.bridge.seconds);
        let step = |to: Option<u32>| {
            to.map(|seconds| -> super::Click {
                std::rc::Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                    this.bridge.seconds = seconds;
                    this.bridge.ask = None;
                    cx.notify();
                })
            })
        };
        let less = at
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| lengths.get(at))
            .map(|length| length.seconds);
        let more = at
            .and_then(|at| lengths.get(at + 1))
            .map(|length| length.seconds);
        let price = at.and_then(|at| lengths.get(at)).map(|length| length.price);
        // The amount is in the button (#875).
        let make_label = match price.flatten() {
            Some(price) => {
                let name = bardo.text(Text::EditorBridgeMake);
                format!("{name} · {}", bardo.amount_text(price, false)).into()
            }
            None => tr(bardo, Text::EditorBridgeMake),
        };
        let price = price.map(|price| match price {
            Some(_) => tr(bardo, Text::EditorBridgePrice),
            None => tr(bardo, Text::EditorBridgeNoPrice),
        });
        // The check that follows it by itself, paid for besides (#792).
        let check = options
            .check
            .as_ref()
            .filter(|check| !check.is_partial())
            .map(|check| {
                let price = bardo.money(check.total());
                SharedString::from(bardo.text_with(Text::ClipReviewAdds, &[("price", &price)]))
            });
        let make = tool_button("bridge-make", make_label.clone(), picked.is_some(), true)
            .debug_selector(|| "bridge-make".into())
            .border_1()
            .border_color(color(ACCENT))
            .child(
                Icon::new(Lucide::Sparkles)
                    .size_4()
                    .text_color(color(ACCENT)),
            )
            .child(make_label)
            .when(picked.is_some(), |button| {
                button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.make_bridge(BudgetConsent::Ask, cx);
                }))
            });
        let ask = self.bridge.ask.as_ref().map(|(_, estimate)| {
            super::on_app_ground(
                budget_question(
                    "bridge-budget",
                    bardo,
                    estimate,
                    cx,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.make_bridge(BudgetConsent::Confirmed, cx);
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.bridge.ask = None;
                        cx.notify();
                    }),
                ),
                cx,
            )
        });
        v_flex()
            .gap_1p5()
            .child(label(tr(bardo, Text::EditorBridgeModel), TEXT_3))
            .child(grouped(Ways::Both, models))
            .child(self.step_row(
                "bridge-length",
                tr(bardo, Text::EditorBridgeLength),
                format!("{} s", self.bridge.seconds),
                step(less),
                step(more),
                cx,
            ))
            .child(label(tr(bardo, Text::EditorBridgeNote), TEXT_3))
            .child(
                div()
                    .debug_selector(|| "bridge-note".into())
                    // The field keeps the focus a click gives it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    // In the editor's dark look, not the app's.
                    .child(kit::reached(
                        Input::new(&self.bridge_note)
                            .aria_label(tr(bardo, Text::EditorBridgeNote))
                            .small()
                            .bg(color(APP))
                            .text_color(color(TEXT))
                            .border_color(color(OUTLINE)),
                        &self.bridge_note,
                    )),
            )
            .children(real_person.map(|text| {
                div()
                    .text_size(px(11.))
                    .text_color(color(ERROR))
                    .child(text)
            }))
            .children(price.map(hint))
            .children(check.map(hint))
            .child(hint(tr(bardo, Text::EditorBridgeHint)))
            .children(ask)
            .child(h_flex().flex_wrap().gap_1().child(make).child(cancel))
            .into_any_element()
    }

    /// The note is kept as it is typed, under the cut the panel is open on.
    pub(super) fn bridge_note_typed(
        &mut self,
        input: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if let (InputEvent::Change, Some(field)) = (event, self.bridge.note) {
            let note = input.read(cx).value();
            self.bridge_notes.set(field, Some(&note));
            cx.notify();
        }
    }

    pub(super) fn keep_bridge_notes(&mut self, cx: &mut App) {
        self.bridge_notes.close(&self.bardo, cx);
    }

    /// The note of the open panel was sent, or put away by *Cancel*.
    fn drop_bridge_note(&mut self, cx: &App) {
        if let Some(field) = self.bridge.note {
            self.bridge_notes.set(field, None);
            self.bridge_notes.keep(self.bardo.read(cx));
        }
    }

    /// The panel stays with its cut: an edit may give it another index, or
    /// take it away, and then the panel closes. Its note is never sent for
    /// another cut.
    pub(super) fn sync_bridge_form(&mut self, cx: &App) {
        let (Some(note), Some(cut)) = (self.bridge.note, self.bridge.cut()) else {
            return;
        };
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let now = cut_of(editor.view()).and_then(|(plan, line)| line.noted_cut(plan, note));
        if now == Some(cut) {
            return;
        }
        let options = now.and_then(|now| self.bardo.read(cx).bridge_options(editor, now).ok());
        if options.is_none() {
            self.bridge = BridgeForm::default();
            return;
        }
        self.bridge.options = options;
        self.pick_bridge_model(self.bridge.model);
    }

    /// Opens the panel on the cut into the clip at `index`, with the first
    /// model and its shortest length picked, and the note kept of the cut.
    fn open_bridge_form(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let field = cut_of(editor.view()).and_then(|(plan, line)| line.bridge_note(plan, index));
        let note = field.and_then(|field| self.bridge_notes.of(field));
        let note = note.unwrap_or_default().to_owned();
        match self.bardo.read(cx).bridge_options(editor, index) {
            Ok(options) => {
                self.bridge = BridgeForm {
                    options: Some(options),
                    note: field,
                    ..BridgeForm::default()
                };
                self.pick_bridge_model(0);
                self.error = None;
            }
            Err(error) => self.error = Some(error.message()),
        }
        self.bridge_note.update(cx, |input, cx| {
            input.set_placeholder(
                tr(self.bardo.read(cx), Text::EditorBridgeNotePlaceholder),
                window,
                cx,
            );
            input.set_value(note, window, cx);
        });
        cx.notify();
    }

    /// Picks the model at `n`, keeping the length when it offers it and
    /// else taking its shortest.
    fn pick_bridge_model(&mut self, n: usize) {
        let Some(model) = self
            .bridge
            .options
            .as_ref()
            .and_then(|options| options.models.get(n))
        else {
            return;
        };
        self.bridge.model = n;
        if !model
            .lengths
            .iter()
            .any(|length| length.seconds == self.bridge.seconds)
        {
            self.bridge.seconds = model.lengths.first().map_or(0, |length| length.seconds);
        }
        self.bridge.ask = None;
    }

    /// Asks for the bridge the panel holds. Over a budget, the panel asks
    /// first; any other refusal shows in the banner.
    fn make_bridge(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let note = self.bridge_note.read(cx).value().to_string();
        let Some(ask) = self.bridge.options.as_ref().and_then(|options| {
            let model = options.models.get(self.bridge.model)?;
            Some(BridgeAsk {
                cut: options.cut,
                provider: model.model.id.provider(),
                model: model.model.id.model().to_owned(),
                seconds: self.bridge.seconds,
                note,
            })
        }) else {
            return;
        };
        // A yes covers only the bridge it was asked about: one changed
        // since (another length or note) is asked about again.
        let consent = match (&self.bridge.ask, consent) {
            (Some((asked, _)), BudgetConsent::Confirmed) if *asked == ask => consent,
            _ => BudgetConsent::Ask,
        };
        let Self { bardo, editor, .. } = self;
        let Some(editor) = editor.as_mut() else {
            return;
        };
        match bardo.read(cx).make_bridge(editor, ask.clone(), consent) {
            Ok(_) => {
                self.drop_bridge_note(cx);
                self.bridge = BridgeForm::default();
                self.error = None;
            }
            Err(BridgeError::OverBudget(estimate)) => {
                self.bridge.ask = Some((ask, estimate));
            }
            Err(error) => self.error = Some(error.message()),
        }
        cx.notify();
    }

    /// Runs one of the bridge's buttons, showing what refused it.
    fn bridge_action(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&Bardo, &mut bardo_app::Editor) -> Result<(), BridgeError>,
    ) {
        let Self { bardo, editor, .. } = self;
        let Some(editor) = editor.as_mut() else {
            return;
        };
        self.error = action(bardo.read(cx), editor)
            .err()
            .map(|error| error.message());
        cx.notify();
    }

    /// A band high on V1 over each bridge waiting on the cut: dashed while
    /// being made, solid once made. Clicking one selects the clip after
    /// its cut, whose inspector shows it.
    pub(super) fn render_bridge_marks(
        &self,
        view: &EditorView,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        view.bridges
            .iter()
            .enumerate()
            .filter_map(|(n, bridge)| {
                let left = self.timeline.x(bridge.from);
                let noted = bridge
                    .review
                    .as_ref()
                    .filter(|review| bridge.cut.is_some() && !review.open.is_empty())
                    .map(|review| (review.open.len(), serious(review)));
                // One with notes keeps room for how many they are.
                let least = if noted.is_some() { 18. } else { 8. };
                let width = (self.timeline.x(bridge.to) - left).max(least);
                if left + width < 0. || left > self.timeline.width() {
                    return None;
                }
                let ready = bridge.is_ready() && bridge.cut.is_some();
                let ink = match (&bridge.state, bridge.cut) {
                    (_, None) | (BridgeState::Failed(_), _) => ERROR,
                    _ => ACCENT,
                };
                let name = (width > 72.).then(|| {
                    label(
                        tr(bardo, Text::EditorBridgeMarker),
                        if ready { APP } else { TEXT },
                    )
                    .text_size(px(9.))
                    .overflow_hidden()
                    .text_ellipsis()
                });
                let index = bridge.cut.or_else(|| {
                    view.clips
                        .iter()
                        .position(|clip| clip.at + clip.duration > bridge.from)
                });
                let from = bridge.from;
                Some(
                    div()
                        .id(("bridge-mark", n))
                        .absolute()
                        .top(px(1.))
                        .h(px(11.))
                        .left(px(left))
                        .w(px(width))
                        .px_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_0p5()
                        .overflow_hidden()
                        .rounded(px(3.))
                        .when(ready, |mark| mark.bg(color(ink).opacity(0.85)))
                        .when(!ready, |mark| {
                            mark.bg(color(PANEL).opacity(0.85)).border_dashed()
                        })
                        .border_1()
                        .border_color(color(ink))
                        .cursor_pointer()
                        .children(noted.map(|(open, serious)| {
                            label(
                                SharedString::from(open.to_string()),
                                if serious > 0 { WARNING } else { TEXT },
                            )
                            .flex_none()
                            .text_size(px(9.))
                            .px_1()
                            .rounded(px(2.))
                            .bg(color(APP))
                        }))
                        .children(name)
                        .spoken(As::Button, tr(bardo, Text::EditorBridgeMarker))
                        .when_some(noted, |mark, (open, serious)| {
                            mark.tooltip(crate::kit::tip(notes_said(bardo, open, serious).1))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.seek(from, cx);
                                if let Some(index) = index {
                                    this.select(
                                        Some(bardo_app::bardo_domain::ItemRef::video(index)),
                                        cx,
                                    );
                                }
                            }),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }
}
