//! The review of a video's narration against its script (#795), on the
//! Narration stage: where the two part, each with its time and a button
//! that plays it from there. Its notes look as the script check's do
//! (`script_review`).

use std::time::{Duration, SystemTime};

use bardo_app::bardo_domain::{FindingKind, FindingWeight, JobState, Provider};
use bardo_app::{
    Bardo, BudgetConsent, FindingView, NarrationCheck, NarrationError, ReviewView, SpendEstimate,
    Text, voice_provider_name,
};
use gpui_kit::component::IconName;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Window, div};

use super::script_review::status;
use super::{ProjectsScreen, clock, muted};
use crate::appearance::look;
use crate::findings::{dismissed_said, fold, folded, folded_said, note_head};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::Price;
use crate::shell::tr;
use crate::spend::{budget_question, ceiling_price, check_price, check_refusal, including};

/// What the panel holds besides the review itself.
#[derive(Default)]
pub(super) struct CheckPanel {
    /// Held back at a budget, for the user's word on its cost.
    ask: Option<SpendEstimate>,
    /// Why it did not start, said under its button.
    refused: Option<Text>,
    /// The note the narration plays from, until it is paused or started
    /// from another place.
    pub(super) playing: Option<usize>,
    /// The note picked by its mark on the wave, shown in its place until
    /// the narration goes somewhere else.
    pub(super) picked: Option<kit::Picked<usize>>,
    /// Why the note of this index could not be played or put aside, said
    /// under it.
    failed: Option<(usize, Text)>,
    /// Whether the dismissed notes are on show.
    dismissed: bool,
    /// Whether the folded notes are on show.
    pub(super) unfolded: bool,
}

fn faint(cx: &App, said: impl Into<SharedString>) -> Div {
    div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(said.into())
}

/// `label: words`, the words in their own weight.
fn side(bardo: &Bardo, label: Text, words: &str, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .items_start()
        // As large as the words, so the two share a line.
        .child(
            div()
                .flex_none()
                .text_body()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, label)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_body()
                .font_semibold()
                .child(SharedString::from(words.to_owned())),
        )
}

/// Who heard it, by the names people use: more than one when the provider
/// was changed half way.
fn heard_by(models: &str) -> String {
    models
        .split(" + ")
        .map(bardo_app::model_name)
        .collect::<Vec<_>>()
        .join(" + ")
}

impl ProjectsScreen {
    fn check_narration(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.narration_check.ask = None;
        self.narration_check.refused = None;
        match self.bardo.read(cx).check_narration(id, consent) {
            // Its notes will be others.
            Ok(_) => self.narration_check.picked = None,
            Err(NarrationError::OverBudget(estimate)) => self.narration_check.ask = Some(estimate),
            Err(error) => self.narration_check.refused = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn dismiss_narration_finding(
        &mut self,
        review: SystemTime,
        index: usize,
        dismissed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.narration_check.failed = self
            .bardo
            .read(cx)
            .dismiss_narration_finding(id, review, index, dismissed)
            .err()
            .map(|error| (index, error.message()));
        self.load(window, cx);
        cx.notify();
    }

    /// Plays the narration from note `index`, at `at`, or pauses it when it
    /// plays from there. What fails is said under the note: the player may
    /// be out of sight.
    fn play_note(&mut self, index: usize, at: Duration, cx: &mut Context<Self>) {
        let pause = self.plays_note(index);
        // The one picked on the wave gives way to another.
        if (self.narration_check.picked.as_ref()).is_some_and(|picked| !picked.is(&index)) {
            self.narration_check.picked = None;
        }
        let done = self.player(cx).map(|player| {
            if pause {
                player.toggle()
            } else {
                player.play_at(at)
            }
        });
        self.after_playback(done, cx);
        if !pause {
            self.show_word(cx);
        }
        let failed = self.narration_error.take();
        self.narration_check.playing = (!pause && failed.is_none()).then_some(index);
        self.narration_check.failed = failed.map(|why| (index, why));
    }

    /// The review whose notes have a moment in the narration heard now.
    fn timed_review(&self) -> Option<&ReviewView> {
        let review = self.narration.as_ref()?.check.as_ref()?.review.as_ref()?;
        (!review.outdated).then_some(review)
    }

    /// The notes on the wave: every one still open, folded or not.
    pub(super) fn narration_marks(&self, bardo: &Bardo) -> Vec<kit::Mark> {
        let picked = self.narration_check.picked.as_ref();
        let notes = self
            .timed_review()
            .into_iter()
            .flat_map(|review| &review.open);
        notes
            .filter_map(|note| {
                let at = note.heard.as_ref()?.from;
                let serious = note.weight == FindingWeight::Serious;
                let what = match (note.kind, serious) {
                    (Some(kind), _) => Text::FindingKindName(kind),
                    (None, true) => Text::ScriptReviewSerious,
                    (None, false) => Text::ScriptReviewMinor,
                };
                Some(kit::Mark {
                    number: note.index,
                    at,
                    says: format!("{} · {}", clock(at), bardo.text(what)).into(),
                    serious,
                    picked: picked.is_some_and(|picked| picked.is(&note.index)),
                })
            })
            .collect()
    }

    /// Plays from the note of the mark `index` and shows it, wherever it
    /// is among the others.
    pub(super) fn play_mark(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(review) = self.timed_review() else {
            return;
        };
        let folded = folded(review).1.iter().any(|note| note.index == index);
        let Some(at) = (review.open.iter())
            .find(|note| note.index == index)
            .and_then(|note| Some(note.heard.as_ref()?.from))
        else {
            return;
        };
        let panel = &mut self.narration_check;
        panel.unfolded |= folded;
        panel.picked = Some(kit::Picked::new(index, self.page_scroll.clone()));
        // From its moment again when it is the one playing.
        panel.playing = None;
        self.play_note(index, at, cx);
    }

    fn plays_note(&self, index: usize) -> bool {
        self.narration_check.playing == Some(index)
            && self
                .player
                .as_ref()
                .is_some_and(|player| player.is_playing())
    }

    /// One note: the sentence it is in, what the script says there and what
    /// was heard.
    fn render_heard_finding(
        &self,
        review: &ReviewView,
        finding: &FindingView,
        dismissed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (reviewed_at, index) = (review.reviewed_at, finding.index);
        // The times are those of the narration it heard.
        let from = finding
            .heard
            .as_ref()
            .filter(|_| !review.outdated)
            .map(|heard| heard.from);
        let playing = self.plays_note(index);
        let play = from.map(|from| {
            kit::button_with_icon(
                SharedString::from(format!("play-narration-note-{index}")),
                if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                },
                tr(
                    bardo,
                    if playing {
                        Text::NarrationPause
                    } else {
                        Text::NarrationCheckPlay
                    },
                ),
                kit::Rank::Quiet,
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.play_note(index, from, cx)),
            )
        });
        let turn = kit::button(
            SharedString::from(format!("narration-note-{index}")),
            tr(
                bardo,
                if dismissed {
                    Text::ScriptReviewRestore
                } else {
                    Text::ScriptReviewDismiss
                },
            ),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, click: &ClickEvent, window, cx| {
            // The second of a double click was for what was here before:
            // the mark that brought the note under the pointer, or the
            // note put aside.
            if click.click_count() == 1 {
                this.dismiss_narration_finding(reviewed_at, index, !dismissed, window, cx)
            }
        }));
        let said = match &finding.sentence {
            _ if !finding.what.is_empty() => finding.what.clone(),
            Some((_, sentence)) => sentence.clone(),
            None => (index + 1).to_string(),
        };
        let acts = kit::about(h_flex(), format!("note-acts-{index}"), said)
            .gap_1()
            .children(play)
            .child(turn);
        let when = finding
            .heard
            .as_ref()
            .map(|heard| SharedString::from(clock(heard.from)));
        let heard = finding.heard.as_ref().map(|heard| {
            if finding.kind == Some(FindingKind::Silence) {
                let seconds = heard.to.saturating_sub(heard.from).as_secs_f64().round();
                bardo.text_with(
                    Text::NarrationCheckSilence,
                    &[("seconds", &seconds.to_string())],
                )
            } else if heard.words.is_empty() {
                bardo.text(Text::NarrationCheckNothing).into_owned()
            } else if finding.kind == Some(FindingKind::Repeated) {
                // Once more than the script has it.
                format!("“{} … {}”", heard.words, finding.what)
            } else {
                format!("“{}”", heard.words)
            }
        });
        // A whole sentence nobody says is quoted once, as what the script
        // says there.
        let sentence = finding
            .sentence
            .as_ref()
            .filter(|(_, sentence)| *sentence != finding.what)
            .map(|(_, sentence)| {
                // For words the script does not have, it is only where
                // they were heard.
                let near = finding
                    .what
                    .is_empty()
                    .then(|| faint(cx, tr(bardo, Text::NarrationCheckNear)).text_body());
                h_flex()
                    .gap_2()
                    .items_start()
                    .children(near.map(|near| near.flex_none()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_body()
                            .child(SharedString::from(format!("“{sentence}”"))),
                    )
            });
        let failed = self
            .narration_check
            .failed
            .filter(|(at, _)| *at == index)
            .map(|(_, why)| check_refusal(bardo, why, cx));
        let picked = self
            .narration_check
            .picked
            .as_ref()
            .and_then(|picked| picked.reveal(&index));
        let tone = match finding.weight {
            FindingWeight::Serious => Tone::Warning,
            FindingWeight::Minor => Tone::Neutral,
        };
        kit::ruled(tone.ink(cx))
            .relative()
            .py_2()
            .pr_3()
            .gap_1()
            // The only one with an edge around it.
            .when(picked.is_some(), |note| {
                let t = look(cx).tokens;
                note.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border(t.border_width)
                        .border_color(t.text)
                        .rounded(t.radius),
                )
                .debug_selector(|| "narration-note-picked".into())
            })
            .child(note_head(
                bardo,
                finding.kind,
                finding.weight,
                when,
                acts,
                cx,
            ))
            .when(!finding.what.is_empty(), |note| {
                note.child(side(
                    bardo,
                    Text::NarrationCheckScript,
                    &format!("“{}”", finding.what),
                    cx,
                ))
            })
            .children(heard.map(|heard| side(bardo, Text::NarrationCheckHeard, &heard, cx)))
            .children(sentence)
            .children(failed)
            .children(picked)
            .into_any_element()
    }

    fn render_heard_findings(&self, review: &ReviewView, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let panel = &self.narration_check;
        let (stand, behind) = folded(review);
        let line = (!behind.is_empty()).then(|| {
            fold(
                "narration-notes-folded".to_owned(),
                folded_said(bardo, &stand, behind.len()),
                panel.unfolded,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.narration_check.unfolded = !this.narration_check.unfolded;
                    cx.notify();
                }),
            )
        });
        let toggle = (!review.dismissed.is_empty()).then(|| {
            fold(
                "narration-notes-dismissed".to_owned(),
                dismissed_said(bardo, review.dismissed.len()),
                panel.dismissed,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.narration_check.dismissed = !this.narration_check.dismissed;
                    cx.notify();
                }),
            )
        });
        let checked = bardo.text_with(
            Text::NarrationCheckCheckedAt,
            &[
                ("when", &bardo.time_ago(review.reviewed_at)),
                ("model", &heard_by(&review.model)),
            ],
        );
        let notes = |findings: Vec<&FindingView>, dismissed: bool| -> Vec<AnyElement> {
            findings
                .into_iter()
                .map(|finding| self.render_heard_finding(review, finding, dismissed, cx))
                .collect()
        };
        v_flex()
            .gap_2()
            .when(review.outdated, |findings| {
                findings.child(
                    kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::NarrationCheckOutdatedHint),
                        cx,
                    )
                    .text_caption(),
                )
            })
            .children(notes(stand, false))
            .children(line)
            .when(panel.unfolded, |findings| {
                findings.children(notes(behind, false))
            })
            .children(toggle)
            .when(panel.dismissed, |findings| {
                findings.children(notes(review.dismissed.iter().collect(), true))
            })
            .when(!review.outdated && !review.open.is_empty(), |findings| {
                findings.child(faint(cx, tr(bardo, Text::NarrationCheckMend)))
            })
            .child(kit::dated(
                "narration-checked",
                faint(cx, checked),
                bardo,
                review.reviewed_at,
            ))
            .into_any_element()
    }

    /// What became of the latest review: being made, stopped, or not
    /// started.
    fn render_narration_check_job(
        &self,
        check: &NarrationCheck,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let job = check.job.as_ref();
        if job.is_some_and(|job| job.state().is_active()) {
            return Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(
                        div()
                            .text_body()
                            .child(tr(bardo, Text::NarrationCheckRunning)),
                    )
                    .into_any_element(),
            );
        }
        if let Some(held) = check.held {
            let said = format!(
                "{} {}",
                bardo.text(Text::NarrationCheckHeldTitle),
                bardo.text(Text::NarrationCheckHeldWhy(held))
            );
            return Some(
                kit::notice(Tone::Warning, SharedString::from(said), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        let failure = job
            .filter(|job| job.state() == JobState::Failed)?
            .failure()?;
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::NarrationCheckStopped),
                    cx,
                ))
                .child(kit::failure(
                    "narration-check-failure",
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                ))
                .into_any_element(),
        )
    }

    /// The button that has it made, with what it sends and costs; nothing
    /// while one is at work, or once this very narration was compared.
    fn render_narration_check_act(
        &self,
        check: &NarrationCheck,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let at_work = check
            .job
            .as_ref()
            .is_some_and(|job| job.state().is_active());
        let done = check.review.as_ref().is_some_and(|review| !review.outdated);
        if at_work || done || self.narration_running() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let price = match &check.hearing {
            Some(hearing) => check_price(
                bardo,
                &hearing.estimate,
                Some(voice_provider_name(hearing.provider).to_owned()),
            ),
            None => Some(Price::said(tr(bardo, Text::NarrationCheckFree))),
        };
        let button = kit::paid(
            "check-narration",
            tr(
                bardo,
                if check.review.is_some() {
                    Text::NarrationCheckCheckAgain
                } else {
                    Text::NarrationCheckCheck
                },
            ),
            kit::Rank::Secondary,
            price,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.check_narration(BudgetConsent::Ask, window, cx)
        }));
        let panel = &self.narration_check;
        let ask = panel.ask.as_ref().map(|estimate| {
            budget_question(
                "narration-check-budget".to_owned(),
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_narration(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.narration_check.ask = None;
                    cx.notify();
                }),
            )
        });
        Some(
            v_flex()
                .gap_1()
                .child(button)
                .children(panel.refused.map(|why| check_refusal(bardo, why, cx)))
                .children(ask)
                .into_any_element(),
        )
    }

    /// What generating the narration would cost. A Google voice's review is
    /// free: nothing of it is in the price.
    pub(super) fn narration_price(
        &self,
        estimate: &SpendEstimate,
        cx: &Context<Self>,
    ) -> Option<Price> {
        let google = self
            .narration
            .as_ref()
            .and_then(|view| view.persona.as_ref())
            .is_some_and(|persona| persona.details.voice().provider() == Provider::Gemini);
        self.checked_price(estimate, !google, cx)
    }

    /// `estimate`, saying that the review that follows by itself is in it,
    /// for a narration that review pays to hear (`paid`).
    pub(super) fn checked_price(
        &self,
        estimate: &SpendEstimate,
        paid: bool,
        cx: &Context<Self>,
    ) -> Option<Price> {
        let bardo = self.bardo.read(cx);
        let follows = paid
            && self
                .narration
                .as_ref()
                .is_some_and(|view| view.check_follows);
        let price = ceiling_price(bardo, estimate, None);
        including(bardo, price, follows, Text::NarrationCheckIncluded)
    }

    /// The review of the narration; nothing before there is one.
    pub(super) fn render_narration_check(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.narration.as_ref()?;
        let check = view.check.as_ref()?;
        let bardo = self.bardo.read(cx);
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::NarrationCheckTitle)),
            )
            .children(
                check
                    .review
                    .as_ref()
                    .map(|review| status(bardo, review, cx)),
            )
            .child(guide::info(
                bardo,
                "narration-check-info",
                tr(bardo, Text::NarrationCheckInfo),
                guide::refs::AI_REVIEWS_NARRATION,
            ));
        let outdated = check.review.as_ref().is_some_and(|review| review.outdated);
        let findings = match &check.review {
            Some(review) => Some(self.render_heard_findings(review, cx)),
            // One at work says so itself.
            None if check
                .job
                .as_ref()
                .is_some_and(|job| job.state().is_active()) =>
            {
                None
            }
            None => Some(muted(cx, tr(bardo, Text::NarrationCheckNotYet))),
        };
        Some(
            kit::card(cx)
                .p_3()
                .gap_2()
                .child(title)
                // One about an older narration says enough already.
                .when(view.stale && !outdated, |card| {
                    card.child(faint(cx, tr(bardo, Text::NarrationCheckStale)))
                })
                .children(self.render_narration_check_job(check, cx))
                .children(findings)
                .children(self.render_narration_check_act(check, cx))
                .into_any_element(),
        )
    }
}
