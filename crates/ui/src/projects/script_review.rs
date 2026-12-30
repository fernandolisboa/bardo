//! The AI review of a video's script (#790), on the Script stage: its
//! notes beside the sentences they are about, what puts one aside, and
//! what has the writer write the script again from those left open. On
//! screen it is a check, as every AI check is (docs/CONTEXT.md).

use bardo_app::bardo_domain::{CheckedScript, FindingWeight, JobFailure, JobState, ReviewHeld};
use bardo_app::{
    Bardo, BudgetConsent, FindingView, ReviewView, ScriptError, ScriptReview, SpendEstimate, Text,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Stateful, Window, div};

use super::script_page::Checked;
use super::{ProjectsScreen, muted};
use crate::findings::{Note, checked_said, dismissed_said, fold, folded, folded_said, note_well};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::Price;
use crate::shell::tr;
use crate::spend::{budget_question, check_price, check_refusal, including, usual_price};

/// What the user asks for from the panel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Check,
    WriteAgain,
}

/// What the panel holds besides the reviews themselves.
#[derive(Default)]
pub(super) struct ReviewPanel {
    /// Held back at a budget, for the user's word on its cost.
    ask: Option<(CheckedScript, Act, SpendEstimate)>,
    /// Why one did not start, said beside its button.
    refused: Option<(CheckedScript, Act, Text)>,
    /// The script whose dismissed notes are on show.
    dismissed: Option<CheckedScript>,
    /// The script whose folded notes are on show.
    unfolded: Option<CheckedScript>,
}

/// Where a review stands: out of date, or how many notes are open.
pub(super) fn status(bardo: &Bardo, review: &ReviewView, cx: &App) -> Div {
    if review.outdated {
        return kit::chip(Tone::Warning, tr(bardo, Text::ScriptReviewOutdated), cx);
    }
    let serious = review
        .open
        .iter()
        .any(|finding| finding.weight == FindingWeight::Serious);
    let tone = if serious { Tone::Warning } else { Tone::Info };
    match review.open.len() {
        0 if review.dismissed.is_empty() => {
            kit::chip(Tone::Success, tr(bardo, Text::ScriptReviewClean), cx)
        }
        0 => kit::chip(Tone::Neutral, tr(bardo, Text::ScriptReviewNoOpen), cx),
        1 => kit::chip(tone, tr(bardo, Text::ScriptReviewOpenOne), cx),
        n => kit::chip(
            tone,
            SharedString::from(bardo.text_with(Text::ScriptReviewOpen, &[("n", &n.to_string())])),
            cx,
        ),
    }
}

/// What puts a note aside, or brings it back.
pub(super) fn turn_button(
    bardo: &Bardo,
    id: String,
    dismissed: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = if dismissed {
        Text::ScriptReviewRestore
    } else {
        Text::ScriptReviewDismiss
    };
    kit::button(SharedString::from(id), tr(bardo, label), kit::Rank::Quiet)
        .on_click(on_click)
        .into_any_element()
}

/// The line that shows and hides the notes put aside; nothing with none.
pub(super) fn dismissed_line(
    bardo: &Bardo,
    id: String,
    review: &ReviewView,
    shown: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let n = review.dismissed.len();
    (n > 0).then(|| fold(id, dismissed_said(bardo, n), shown, on_click))
}

/// The line that shows and hides the notes `behind` those that `stand` on
/// their own ([`folded`]); nothing with none.
pub(super) fn folded_line(
    bardo: &Bardo,
    id: String,
    stand: &[&FindingView],
    behind: &[&FindingView],
    unfolded: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let n = behind.len();
    (n > 0).then(|| fold(id, folded_said(bardo, stand, n), unfolded, on_click))
}

/// One note of a review, with what it is `about` and `acts` on its first
/// line.
pub(super) fn note(
    bardo: &Bardo,
    finding: &FindingView,
    about: Option<Div>,
    acts: impl IntoElement,
    cx: &App,
) -> Div {
    note_well(
        bardo,
        &Note {
            kind: finding.kind,
            weight: finding.weight,
            what: &finding.what,
            why: &finding.why,
            mend: &finding.mend,
        },
        about,
        acts,
        cx,
    )
}

pub(super) fn running(bardo: &Bardo, said: Text) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(Spinner::new().small())
        .child(div().text_body().child(tr(bardo, said)))
}

/// Who read what a review is of, and when.
pub(super) fn checked_at(bardo: &Bardo, review: &ReviewView, cx: &App) -> Stateful<Div> {
    let line = div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(checked_said(bardo, review));
    kit::dated("review-checked", line, bardo, review.reviewed_at)
}

/// Why the latest review did not start by itself.
pub(super) fn held_notice(bardo: &Bardo, title: Text, held: ReviewHeld, cx: &App) -> AnyElement {
    kit::notice(
        Tone::Warning,
        SharedString::from(format!(
            "{} {}",
            bardo.text(title),
            bardo.text(Text::ReviewHeldWhy(held))
        )),
        cx,
    )
    .text_caption()
    .into_any_element()
}

/// Why the latest review stopped, with its details.
pub(super) fn stopped_notice(
    bardo: &Bardo,
    id: &'static str,
    title: Text,
    failure: &JobFailure,
    cx: &App,
) -> AnyElement {
    v_flex()
        .gap_1()
        .child(kit::said(Tone::Danger, title, bardo, cx))
        .child(kit::failure(
            id,
            tr(bardo, Text::JobFailureKindName(failure.kind)),
            tr(bardo, Text::Details),
            failure.detail.clone(),
        ))
        .into_any_element()
}

/// The part of an id that tells the two scripts' panels apart.
fn slot(of: CheckedScript) -> &'static str {
    match of {
        CheckedScript::Pending => "pending",
        CheckedScript::Current | CheckedScript::Posts => "current",
    }
}

impl ProjectsScreen {
    fn act_on_review(
        &mut self,
        of: CheckedScript,
        act: Act,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.script_review.ask = None;
        self.script_review.refused = None;
        self.error = None;
        self.notice = None;
        let bardo = self.bardo.read(cx);
        let started = match act {
            Act::Check => bardo.review_script(id, of, consent),
            Act::WriteAgain => bardo.write_script_with_notes(id, of, consent),
        };
        match started {
            Ok(_) => {}
            Err(ScriptError::OverBudget(estimate)) => {
                self.script_review.ask = Some((of, act, estimate));
            }
            Err(error) => self.script_review.refused = Some((of, act, error.message())),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn dismiss_finding(
        &mut self,
        of: CheckedScript,
        review: std::time::SystemTime,
        index: usize,
        dismissed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.error = self
            .bardo
            .read(cx)
            .dismiss_script_finding(id, of, review, index, dismissed)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// One note: the sentence it is about, what is wrong with it, why that
    /// matters and what would mend it.
    fn render_finding(
        &self,
        of: CheckedScript,
        review: &ReviewView,
        finding: &FindingView,
        dismissed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (at, index) = (review.reviewed_at, finding.index);
        let turn = turn_button(
            bardo,
            format!("script-note-{}-{index}", slot(of)),
            dismissed,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.dismiss_finding(of, at, index, !dismissed, window, cx)
            }),
        );
        let about = match &finding.sentence {
            Some((_, sentence)) => div()
                .text_body()
                .child(SharedString::from(format!("“{sentence}”"))),
            None => div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, Text::ScriptReviewWhole)),
        };
        // Only the open notes on the script on the page point into it.
        let key = (Checked::Script, index);
        let on_page = of == CheckedScript::Current && !dismissed;
        let show = on_page.then(|| self.show_in_text(key, cx)).flatten();
        let acts = Self::note_acts(h_flex().gap_1().children(show).child(turn));
        let well = note(bardo, finding, Some(about), acts, cx);
        if on_page {
            self.placed_note(key, well, cx)
        } else {
            well.into_any_element()
        }
    }

    /// Shows the open note `index` where it is behind a line.
    pub(super) fn unfold_note(&mut self, index: usize) {
        let review = self
            .view
            .as_ref()
            .and_then(|view| view.reviews.as_ref()?.current.review.as_ref());
        if review.is_some_and(|review| folded(review).1.iter().any(|note| note.index == index)) {
            self.script_review.unfolded = Some(CheckedScript::Current);
        }
    }

    fn render_findings(
        &self,
        of: CheckedScript,
        review: &ReviewView,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let shown = self.script_review.dismissed == Some(of);
        let toggle = dismissed_line(
            bardo,
            format!("script-notes-dismissed-{}", slot(of)),
            review,
            shown,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let panel = &mut this.script_review;
                panel.dismissed = (panel.dismissed != Some(of)).then_some(of);
                cx.notify();
            }),
        );
        let (stand, behind) = folded(review);
        let unfolded = self.script_review.unfolded == Some(of);
        let line = folded_line(
            bardo,
            format!("script-notes-folded-{}", slot(of)),
            &stand,
            &behind,
            unfolded,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let panel = &mut this.script_review;
                panel.unfolded = (panel.unfolded != Some(of)).then_some(of);
                cx.notify();
            }),
        );
        v_flex()
            .gap_2()
            .when(review.outdated, |findings| {
                findings.child(
                    kit::notice(Tone::Warning, tr(bardo, Text::ScriptReviewOutdatedHint), cx)
                        .text_caption(),
                )
            })
            .children(
                stand
                    .into_iter()
                    .map(|finding| self.render_finding(of, review, finding, false, cx)),
            )
            .children(line)
            .when(unfolded, |findings| {
                findings.children(
                    behind
                        .into_iter()
                        .map(|finding| self.render_finding(of, review, finding, false, cx)),
                )
            })
            .children(toggle)
            .when(shown, |findings| {
                findings.children(
                    review
                        .dismissed
                        .iter()
                        .map(|finding| self.render_finding(of, review, finding, true, cx)),
                )
            })
            .child(checked_at(bardo, review, cx))
            .into_any_element()
    }

    /// `act`'s refusal and its budget question, under its button.
    fn render_act_said(
        &self,
        of: CheckedScript,
        act: Act,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let panel = &self.script_review;
        if let Some((_, _, why)) = panel
            .refused
            .filter(|(script, refused, _)| (*script, *refused) == (of, act))
        {
            return Some(check_refusal(bardo, why, cx));
        }
        let (_, _, estimate) = panel
            .ask
            .as_ref()
            .filter(|(script, asked, _)| (*script, *asked) == (of, act))?;
        Some(budget_question(
            format!("script-review-budget-{}", slot(of)),
            bardo,
            estimate,
            cx,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.act_on_review(of, act, BudgetConsent::Confirmed, window, cx)
            }),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.script_review.ask = None;
                cx.notify();
            }),
        ))
    }

    /// What can be done about the review of script `of`: have it made, and
    /// have the script written again from its open notes.
    fn render_review_acts(
        &self,
        of: CheckedScript,
        script: &ScriptReview,
        replaces: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        // The check reads the script as saved, so edits come first.
        let unsaved = of == CheckedScript::Current && self.script_unsaved(cx);
        let faint = cx.theme().muted_foreground;
        let mut acts = Vec::new();
        if !self.reviewing() {
            let price = (!unsaved)
                .then(|| check_price(bardo, &script.estimate, self.checker_name()))
                .flatten();
            let button = kit::paid(
                SharedString::from(format!("check-script-{}", slot(of))),
                tr(
                    bardo,
                    if script.review.is_some() {
                        Text::ScriptReviewCheckAgain
                    } else {
                        Text::ScriptReviewCheck
                    },
                ),
                kit::Rank::Secondary,
                price,
            )
            .disabled(unsaved)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.act_on_review(of, Act::Check, BudgetConsent::Ask, window, cx)
            }));
            let note = unsaved.then(|| {
                kit::notice(Tone::Info, tr(bardo, Text::ScriptReviewSaveFirst), cx).text_caption()
            });
            acts.push(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(button))
                    .children(note)
                    .children(self.render_act_said(of, Act::Check, cx))
                    .into_any_element(),
            );
        }
        // While the script is being written there is nothing to ask of its
        // writer.
        if let Some(estimate) = script.rewrite.as_ref().filter(|_| !self.running()) {
            let button = kit::paid(
                SharedString::from(format!("rewrite-script-{}", slot(of))),
                tr(bardo, Text::ScriptReviewRewrite),
                kit::Rank::Secondary,
                self.script_price(estimate, cx),
            )
            .disabled(unsaved)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.act_on_review(of, Act::WriteAgain, BudgetConsent::Ask, window, cx)
            }));
            let mut hint = bardo.text(Text::ScriptReviewRewriteHint).into_owned();
            if script
                .review
                .as_ref()
                .is_some_and(|review| !folded(review).1.is_empty())
            {
                hint = format!("{hint} {}", bardo.text(Text::ScriptReviewRewriteFolded));
            }
            if replaces {
                hint = format!("{hint} {}", bardo.text(Text::ScriptReviewRewriteReplaces));
            }
            acts.push(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(button))
                    .child(
                        div()
                            .text_caption()
                            .text_color(faint)
                            .child(SharedString::from(hint)),
                    )
                    .children(self.render_act_said(of, Act::WriteAgain, cx))
                    .into_any_element(),
            );
        }
        acts
    }

    /// Whether the script's review is being made.
    fn reviewing(&self) -> bool {
        self.view
            .as_ref()
            .and_then(|view| view.reviews.as_ref()?.job.as_ref())
            .is_some_and(|(job, _)| job.state().is_active())
    }

    /// What writing the script again would cost, saying that the review
    /// that follows it by itself is in it.
    pub(super) fn script_price(&self, estimate: &SpendEstimate, cx: &App) -> Option<Price> {
        let bardo = self.bardo.read(cx);
        let follows = self
            .view
            .as_ref()
            .and_then(|view| view.reviews.as_ref())
            .is_some_and(|reviews| reviews.follows);
        let price = usual_price(bardo, estimate);
        including(bardo, price, follows, Text::ScriptReviewIncluded)
    }

    /// What became of the video's latest review, when it is one of script
    /// `of`: being made, stopped, or not started.
    fn render_review_job(&self, of: CheckedScript, cx: &Context<Self>) -> Option<AnyElement> {
        let reviews = self.view.as_ref()?.reviews.as_ref()?;
        let bardo = self.bardo.read(cx);
        let job = reviews
            .job
            .as_ref()
            .filter(|(_, read)| *read == of)
            .map(|(job, _)| job);
        if job.is_some_and(|job| job.state().is_active()) {
            return Some(running(bardo, Text::ScriptReviewRunning).into_any_element());
        }
        if let Some((held, _)) = reviews.held.filter(|(_, script)| *script == of) {
            return Some(held_notice(bardo, Text::ScriptReviewHeldTitle, held, cx));
        }
        let failure = job
            .filter(|job| job.state() == JobState::Failed)?
            .failure()?;
        Some(stopped_notice(
            bardo,
            "script-review-failure",
            Text::ScriptReviewStopped,
            failure,
            cx,
        ))
    }

    /// The review of the current script; nothing before one is written.
    pub(super) fn render_script_review(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.view.as_ref()?;
        let reviews = view.reviews.as_ref()?;
        let bardo = self.bardo.read(cx);
        let current = &reviews.current;
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::ScriptReviewTitle)),
            )
            .children(
                current
                    .review
                    .as_ref()
                    .map(|review| status(bardo, review, cx)),
            )
            .child(guide::info(
                bardo,
                "script-review-info",
                tr(
                    bardo,
                    if reviews.version {
                        Text::ScriptReviewInfoVersion
                    } else {
                        Text::ScriptReviewInfo
                    },
                ),
                guide::refs::AI_REVIEWS_SCRIPT,
            ));
        let facts = if reviews.unchecked {
            Text::ScriptReviewFactsNowhere
        } else {
            Text::ScriptReviewFactsElsewhere
        };
        let findings = match &current.review {
            Some(review) => self.render_findings(CheckedScript::Current, review, cx),
            None => muted(cx, tr(bardo, Text::ScriptReviewNotYet)),
        };
        let job = self.render_review_job(CheckedScript::Current, cx);
        Some(
            v_flex()
                .gap_2()
                .child(title)
                .child(
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(bardo, facts)),
                )
                .children(job)
                .child(findings)
                .children(self.render_review_acts(
                    CheckedScript::Current,
                    current,
                    reviews.pending.is_some(),
                    cx,
                ))
                .into_any_element(),
        )
    }

    /// The review of the new script waiting to be accepted, inside its
    /// card.
    pub(super) fn render_pending_script_review(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let pending = self.view.as_ref()?.reviews.as_ref()?.pending.as_ref()?;
        let bardo = self.bardo.read(cx);
        let job = self.render_review_job(CheckedScript::Pending, cx);
        Some(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .font_semibold()
                                .child(tr(bardo, Text::ScriptReviewTitle)),
                        )
                        .children(
                            pending
                                .review
                                .as_ref()
                                .map(|review| status(bardo, review, cx)),
                        ),
                )
                .children(job)
                .children(
                    pending
                        .review
                        .as_ref()
                        .map(|review| self.render_findings(CheckedScript::Pending, review, cx)),
                )
                .children(self.render_review_acts(CheckedScript::Pending, pending, true, cx))
                .into_any_element(),
        )
    }
}
