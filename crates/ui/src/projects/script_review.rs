//! The AI review of a video's script (#790), on the Script stage: its
//! notes beside the sentences they are about, what puts one aside, and
//! what has the writer write the script again from those left open. On
//! screen it is a check, as every AI check is (docs/CONTEXT.md).

use bardo_app::bardo_domain::{CheckedScript, FindingWeight, JobState};
use bardo_app::{
    Bardo, BudgetConsent, FindingView, ReviewView, ScriptError, ScriptReview, SpendEstimate, Text,
};
use gpui_kit::component::IconName;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Window, div};

use super::{ProjectsScreen, muted};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, check_note, check_refusal, estimate_note};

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

/// The most open notes a card shows at once: past it the minor ones fold
/// behind a line, so what comes after the card stays near.
const SHOWN: usize = 5;

/// The open notes of `review` that stand on their own, and those folded
/// behind a line: the minor ones, or past the first when none is serious.
pub(super) fn folded(review: &ReviewView) -> (Vec<&FindingView>, Vec<&FindingView>) {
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

/// A line that shows and hides the notes behind it, in line with the notes'
/// edge.
pub(super) fn fold(
    id: String,
    said: SharedString,
    open: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    h_flex().child(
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

/// The line a note starts with: how much it matters, of what kind it is
/// and, for what is heard, `when`; then what can be done with it.
pub(super) fn note_head(
    bardo: &Bardo,
    finding: &FindingView,
    when: Option<SharedString>,
    acts: Div,
    cx: &App,
) -> Div {
    let (tone, weight) = match finding.weight {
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
                    h_flex()
                        .gap_2()
                        .items_center()
                        .text_caption()
                        .children(finding.kind.map(|kind| {
                            div()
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

/// The line the notes past the first few are behind.
pub(super) fn folded_said(
    bardo: &Bardo,
    stand: &[&FindingView],
    behind: &[&FindingView],
) -> SharedString {
    let n = behind.len();
    let said = if stand
        .iter()
        .all(|finding| finding.weight == FindingWeight::Minor)
    {
        Text::ScriptReviewFolded
    } else if n == 1 {
        Text::ScriptReviewFoldedMinorOne
    } else {
        Text::ScriptReviewFoldedMinor
    };
    SharedString::from(bardo.text_with(said, &[("n", &n.to_string())]))
}

/// The line the notes put aside are behind.
pub(super) fn dismissed_said(bardo: &Bardo, review: &ReviewView) -> SharedString {
    match review.dismissed.len() {
        1 => tr(bardo, Text::ScriptReviewDismissedOne),
        n => SharedString::from(
            bardo.text_with(Text::ScriptReviewDismissed, &[("n", &n.to_string())]),
        ),
    }
}

fn running(bardo: &Bardo) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(Spinner::new().small())
        .child(
            div()
                .text_body()
                .child(tr(bardo, Text::ScriptReviewRunning)),
        )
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
        let faint = cx.theme().muted_foreground;
        let (at, index) = (review.reviewed_at, finding.index);
        let turn = kit::button(
            SharedString::from(format!("script-note-{}-{index}", slot(of))),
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
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.dismiss_finding(of, at, index, !dismissed, window, cx)
        }));
        let line = |label: Text, text: &str| {
            (!text.trim().is_empty()).then(|| {
                div()
                    .text_caption()
                    .text_color(faint)
                    .child(SharedString::from(format!("{}: {text}", bardo.text(label))))
            })
        };
        let sentence = match &finding.sentence {
            Some((_, sentence)) => SharedString::from(format!("“{sentence}”")),
            None => tr(bardo, Text::ScriptReviewWhole),
        };
        kit::well(cx)
            .py_2()
            .flex()
            .flex_col()
            .gap_1()
            .child(note_head(bardo, finding, None, h_flex().child(turn), cx))
            .child(match &finding.sentence {
                Some(_) => div().text_body().child(sentence),
                None => div().text_caption().text_color(faint).child(sentence),
            })
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(SharedString::from(finding.what.clone())),
            )
            .children(line(Text::ScriptReviewWhy, &finding.why))
            .children(line(Text::ScriptReviewMend, &finding.mend))
            .into_any_element()
    }

    fn render_findings(
        &self,
        of: CheckedScript,
        review: &ReviewView,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let shown = self.script_review.dismissed == Some(of);
        let toggle = (!review.dismissed.is_empty()).then(|| {
            fold(
                format!("script-notes-dismissed-{}", slot(of)),
                dismissed_said(bardo, review),
                shown,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let panel = &mut this.script_review;
                    panel.dismissed = (panel.dismissed != Some(of)).then_some(of);
                    cx.notify();
                }),
            )
        });
        let (stand, behind) = folded(review);
        let unfolded = self.script_review.unfolded == Some(of);
        let line = (!behind.is_empty()).then(|| {
            fold(
                format!("script-notes-folded-{}", slot(of)),
                folded_said(bardo, &stand, &behind),
                unfolded,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let panel = &mut this.script_review;
                    panel.unfolded = (panel.unfolded != Some(of)).then_some(of);
                    cx.notify();
                }),
            )
        });
        let checked = bardo.text_with(
            Text::ScriptReviewCheckedAt,
            &[
                ("when", &bardo.time_ago(review.reviewed_at)),
                ("model", bardo_app::model_name(&review.model)),
            ],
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
            .child(
                div()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(checked)),
            )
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
        let unsaved = of == CheckedScript::Current
            && self
                .loaded
                .as_deref()
                .is_some_and(|saved| self.editor.read(cx).value().trim() != saved.trim());
        let faint = cx.theme().muted_foreground;
        let mut acts = Vec::new();
        if !self.reviewing() {
            let button = kit::button(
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
            )
            .disabled(unsaved)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.act_on_review(of, Act::Check, BudgetConsent::Ask, window, cx)
            }));
            let note = if unsaved {
                Some(
                    kit::notice(Tone::Info, tr(bardo, Text::ScriptReviewSaveFirst), cx)
                        .text_caption()
                        .into_any_element(),
                )
            } else {
                check_note(bardo, &script.estimate, self.checker_name(), cx)
            };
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
            let button = kit::button(
                SharedString::from(format!("rewrite-script-{}", slot(of))),
                tr(bardo, Text::ScriptReviewRewrite),
                kit::Rank::Secondary,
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
                    .children(self.script_estimate(estimate, cx))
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
    pub(super) fn script_estimate(
        &self,
        estimate: &SpendEstimate,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let bardo = self.bardo.read(cx);
        let follows = self
            .view
            .as_ref()
            .and_then(|view| view.reviews.as_ref())
            .is_some_and(|reviews| reviews.follows);
        Some(
            h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(estimate_note(bardo, estimate, Text::EstimateCost, cx)?)
                .children(follows.then(|| {
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(format!(
                            "· {}",
                            bardo.text(Text::ScriptReviewIncluded)
                        )))
                })),
        )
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
            return Some(running(bardo).into_any_element());
        }
        if let Some((held, _)) = reviews.held.filter(|(_, script)| *script == of) {
            return Some(
                kit::notice(
                    Tone::Warning,
                    SharedString::from(format!(
                        "{} {}",
                        bardo.text(Text::ScriptReviewHeldTitle),
                        bardo.text(Text::ReviewHeldWhy(held))
                    )),
                    cx,
                )
                .text_caption()
                .into_any_element(),
            );
        }
        let job = job.filter(|job| job.state() == JobState::Failed)?;
        let failure = job.failure()?;
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::ScriptReviewStopped),
                    cx,
                ))
                .child(kit::failure(
                    "script-review-failure",
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                ))
                .into_any_element(),
        )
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
            kit::card(cx)
                .p_3()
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
