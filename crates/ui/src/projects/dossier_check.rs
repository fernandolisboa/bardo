//! The dossier check of a video's script (#438), on the Script stage:
//! the sentences that state what no confirmed entry backs, or a myth as
//! fact, and the button that checks the script again after an edit.

use bardo_app::bardo_domain::{DossierFlag, JobKind};
use bardo_app::{Bardo, BudgetConsent, DossierCheckView, ScriptError, Text};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, SharedString, Window, div};

use super::script_page::Checked;
use super::{ProjectsScreen, muted};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, check_price, check_refusal};

/// Where a check stands: out of date, or how much it flags.
fn check_status(bardo: &Bardo, check: &DossierCheckView, cx: &App) -> Div {
    if check.outdated {
        return kit::chip(Tone::Warning, tr(bardo, Text::ScriptDossierOutdated), cx);
    }
    if check.statements == 0 {
        // Nothing stated is nothing to back: neither good nor bad news.
        return kit::chip(
            Tone::Neutral,
            tr(bardo, Text::ScriptDossierNothingStated),
            cx,
        );
    }
    match check.flags.len() {
        0 => kit::chip(Tone::Success, tr(bardo, Text::ScriptDossierClean), cx),
        1 => kit::chip(Tone::Warning, tr(bardo, Text::ScriptDossierOpenOne), cx),
        n => kit::chip(
            Tone::Warning,
            SharedString::from(bardo.text_with(Text::ScriptDossierOpen, &[("n", &n.to_string())])),
            cx,
        ),
    }
}

/// What a flag says about its sentence.
pub(super) fn flag_said(flag: DossierFlag) -> Text {
    match flag {
        DossierFlag::Unbacked => Text::ScriptDossierUnbacked,
        DossierFlag::MythAsFact => Text::ScriptDossierMythAsFact,
    }
}

/// The line that says a check is being made.
fn check_running(bardo: &Bardo) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(Spinner::new().small())
        .child(
            div()
                .text_body()
                .child(tr(bardo, Text::ScriptDossierRunning)),
        )
}

/// What a check flags: each sentence, what the flag says about it and
/// what it states. `outdated_hint` says what to do about a check that is
/// out of date, and `placed` puts each flag where it goes.
fn check_findings(
    bardo: &Bardo,
    check: &DossierCheckView,
    outdated_hint: Text,
    placed: impl Fn(usize, Div) -> AnyElement,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let flags = check.flags.iter().enumerate().map(|(index, flagged)| {
        let says = (!flagged.says.trim().is_empty()).then(|| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(flagged.says.clone()))
        });
        let flag = flag_said(flagged.flag);
        let said = v_flex()
            .gap_1()
            .child(match &flagged.sentence {
                Some(sentence) => {
                    kit::notice(Tone::Warning, SharedString::from(sentence.clone()), cx)
                }
                None => kit::notice(Tone::Warning, tr(bardo, Text::ScriptDossierNoSentence), cx),
            })
            .child(div().text_caption().font_semibold().child(tr(bardo, flag)))
            .children(says);
        placed(index, said)
    });
    v_flex()
        .gap_2()
        .when(check.outdated, |findings| {
            findings.child(kit::said(Tone::Warning, outdated_hint, bardo, cx).text_caption())
        })
        .when(!check.flags.is_empty(), |findings| {
            findings
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::ScriptDossierFlagsTitle)),
                )
                .children(flags)
        })
        .child(kit::dated(
            "dossier-check-checked",
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(format!(
                    "{} · {}",
                    bardo.text_with(
                        Text::ScriptDossierCheckedAt,
                        &[("when", &bardo.time_ago(check.checked_at))],
                    ),
                    bardo_app::model_name(&check.model)
                ))),
            bardo,
            check.checked_at,
        ))
}

impl ProjectsScreen {
    /// Starts a dossier check of the current script as it is saved.
    fn check_dossier(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dossier_check_ask = None;
        let Some(id) = self.project else {
            return;
        };
        self.error = None;
        self.check_refused = match self.bardo.read(cx).check_script_dossier(id, consent) {
            Ok(_) => None,
            Err(ScriptError::OverBudget(estimate)) => {
                self.dossier_check_ask = Some(estimate);
                None
            }
            Err(error) => Some(error.message()),
        };
        self.notice = None;
        self.load(window, cx);
        cx.notify();
    }

    /// The current script's dossier check; nothing for an ad, a video
    /// with no dossier, and before its script is written.
    pub(super) fn render_dossier_check(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.view.as_ref()?;
        let dossier = view.dossier_check.as_ref()?;
        let bardo = self.bardo.read(cx);
        let check = dossier.current.as_ref();
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::ScriptDossierTitle)),
            )
            .children(check.map(|check| check_status(bardo, check, cx)))
            .child(guide::info(
                bardo,
                "dossier-check-info",
                tr(bardo, Text::ScriptDossierInfo),
                guide::refs::SCRIPT_DOSSIER_CHECK,
            ));
        let findings = match check {
            Some(check) => {
                let placed = |index, said| self.flag_well((Checked::Dossier, index), said, cx);
                check_findings(bardo, check, Text::ScriptDossierOutdatedHint, placed, cx)
                    .into_any_element()
            }
            None if dossier.entries == 0 => muted(cx, tr(bardo, Text::ScriptDossierNoEntries)),
            None => muted(cx, tr(bardo, Text::ScriptDossierNotChecked)),
        };
        // A check on request, or the check that follows the script this
        // job just wrote.
        let checking = self.running()
            && dossier.entries > 0
            && (self.job_wrote(false)
                || view
                    .job
                    .as_ref()
                    .is_some_and(|job| job.kind() == JobKind::DossierCheck));
        let running = checking.then(|| check_running(bardo));
        // The check reads the script as saved, so edits come first.
        let unsaved = self.script_unsaved(cx);
        let again = dossier
            .estimate
            .as_ref()
            .filter(|_| !self.running())
            .map(|estimate| {
                let button = kit::paid(
                    "check-dossier",
                    tr(
                        bardo,
                        if check.is_some() {
                            Text::CheckScriptDossierAgain
                        } else {
                            Text::CheckScriptDossier
                        },
                    ),
                    kit::Rank::Secondary,
                    (!unsaved)
                        .then(|| check_price(bardo, estimate, self.checker_name()))
                        .flatten(),
                )
                .disabled(unsaved)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_dossier(BudgetConsent::Ask, window, cx)
                }));
                let note = unsaved.then(|| {
                    kit::notice(Tone::Info, tr(bardo, Text::ScriptDossierSaveFirst), cx)
                        .text_caption()
                });
                v_flex()
                    .gap_1()
                    .child(h_flex().child(button))
                    .children(note)
            });
        let refused = self.check_refused.map(|why| check_refusal(bardo, why, cx));
        let ask = self.dossier_check_ask.as_ref().map(|estimate| {
            budget_question(
                "dossier-check-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_dossier(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.dossier_check_ask = None;
                    cx.notify();
                }),
            )
        });
        Some(
            v_flex()
                .gap_2()
                .child(title)
                .child(findings)
                .children(running)
                .children(again)
                .children(refused)
                .children(ask)
                .into_any_element(),
        )
    }

    /// The dossier check of the new script waiting for review, inside its
    /// card; nothing for a video whose dossier has nothing confirmed.
    pub(super) fn render_pending_dossier_check(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let dossier = self.view.as_ref()?.dossier_check.as_ref()?;
        let bardo = self.bardo.read(cx);
        let Some(check) = dossier.pending.as_ref() else {
            if dossier.entries == 0 {
                return None;
            }
            if !self.running() {
                return Some(muted(cx, tr(bardo, Text::ScriptDossierPendingMissing)));
            }
            // The job that wrote the script is still checking it.
            return self
                .job_wrote(true)
                .then(|| check_running(bardo).into_any_element());
        };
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
                                .child(tr(bardo, Text::ScriptDossierTitle)),
                        )
                        .child(check_status(bardo, check, cx)),
                )
                .child(check_findings(
                    bardo,
                    check,
                    Text::ScriptDossierPendingOutdatedHint,
                    |_, said| kit::well(cx).py_2().child(said).into_any_element(),
                    cx,
                ))
                .into_any_element(),
        )
    }
}
