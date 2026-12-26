//! What a generation will cost, shown in one line beside the button that
//! starts it; the month's budgets, said once per screen; and the question
//! asked when a generation would reach a provider's monthly budget. The
//! estimate, the budget rules and the lines' texts live in `bardo_app`.

use bardo_app::bardo_domain::{BudgetLevel, Money};
use bardo_app::{Bardo, BudgetStanding, CostLine, ProviderEstimate, SpendEstimate, Text};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, ElementId, Entity, SharedString, Window, div};

use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// The budgets past 80% or reached this month, kept by the shell as the
/// month's spend changes, so a screen draws them without a query.
#[derive(Default)]
pub(crate) struct MonthBudgets(pub Vec<BudgetStanding>);

impl gpui_kit::Global for MonthBudgets {}

/// Reads the budgets again: after the month's spend, a budget, the open
/// project or one of its keys changed.
pub(crate) fn refresh_budgets(bardo: &Entity<Bardo>, cx: &mut App) {
    let budgets = bardo.read(cx).budget_alerts().unwrap_or_default();
    cx.set_global(MonthBudgets(budgets));
}

/// The cost line of an action whose estimate is what it usually costs,
/// under `label` (`Text::EstimateCost` where the button needs no other).
/// Nothing when the estimate calls nobody.
pub(crate) fn estimate_note(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    label: Text,
    cx: &App,
) -> Option<AnyElement> {
    Some(cost_note(bardo, &estimate.cost_line(label)?, cx))
}

/// [`estimate_note`] for an AI check, with who will do it (#787): it may
/// not be who did the last one.
pub(crate) fn check_note(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    checker: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let line = estimate.cost_line(Text::EstimateCost)?;
    let said = bardo.cost_line_text(&line);
    let said = match checker {
        Some(checker) => format!("{said} · {checker}"),
        None => said,
    };
    Some(cost_said(bardo, &line, said, cx))
}

/// The cost line of work that writes and then checks (#788): the usual
/// and the most when a model apart from the writer checks, with its name;
/// one amount, as `estimate_note`, when the writer checks.
pub(crate) fn written_and_checked_note(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    usual: Option<Money>,
    label: Text,
    checker: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let Some(usual) = usual else {
        return estimate_note(bardo, estimate, label, cx);
    };
    let line = estimate.ceiling_line(label, Some(usual))?;
    let mut said = bardo.cost_line_text(&line);
    if let Some(checker) = checker {
        let by = bardo.text_with(Text::MotionGuideCheckedBy, &[("model", &checker)]);
        said = format!("{said} · {by}");
    }
    Some(cost_said(bardo, &line, said, cx))
}

/// Why a check asked for by hand did not start, under its button.
pub(crate) fn check_refusal(bardo: &Bardo, why: Text, cx: &App) -> AnyElement {
    kit::notice(kit::Tone::Danger, tr(bardo, why), cx)
        .text_caption()
        .into_any_element()
}

/// The cost line of an action whose estimate is the most it can cost,
/// with what such a run usually costs when that is known.
pub(crate) fn ceiling_note(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    usual: Option<Money>,
    cx: &App,
) -> Option<AnyElement> {
    ceiling_note_with(bardo, estimate, usual, None, cx)
}

/// [`ceiling_note`], naming beside the price what else it pays for.
pub(crate) fn ceiling_note_with(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    usual: Option<Money>,
    with: Option<Text>,
    cx: &App,
) -> Option<AnyElement> {
    let line = estimate.ceiling_line(Text::EstimateCost, usual)?;
    let mut said = bardo.cost_line_text(&line);
    if let Some(with) = with {
        said = format!("{said} · {}", bardo.text(with));
    }
    Some(cost_said(bardo, &line, said, cx))
}

/// The one line beside a paid action (#462): what it usually costs, then
/// the most it can cost. Under it, only what pressing passes for the
/// first time (a provider's budget), which says that pressing asks.
pub(crate) fn cost_note(bardo: &Bardo, line: &CostLine, cx: &App) -> AnyElement {
    cost_said(bardo, line, bardo.cost_line_text(line), cx)
}

fn cost_said(bardo: &Bardo, line: &CostLine, said: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .gap(kit::scaled(2.))
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(said)),
        )
        .children(crossing_notes(bardo, line, cx))
        .into_any_element()
}

/// The budgets pressing passes for the first time, one line each.
pub(crate) fn crossing_notes(bardo: &Bardo, line: &CostLine, cx: &App) -> Vec<AnyElement> {
    line.crossings
        .iter()
        .map(|crossing| {
            kit::notice(
                Tone::Warning,
                SharedString::from(bardo.crossing_text(crossing)),
                cx,
            )
            .text_caption()
            .into_any_element()
        })
        .collect()
}

/// The month's budgets past 80% or reached, once per screen (#462): with
/// the video header's cap line on a stage, at the top of a screen
/// elsewhere. Nothing while every budget is under 80%.
pub(crate) fn budget_notice(bardo: &Bardo, cx: &App) -> Option<AnyElement> {
    let alerts = &cx.try_global::<MonthBudgets>()?.0;
    let line = bardo.budget_alerts_text(alerts)?;
    // The reached ones come first: the line takes the worst one's tone.
    let tone = match alerts.first().map(|alert| alert.level) {
        Some(BudgetLevel::Reached) => Tone::Danger,
        _ => Tone::Warning,
    };
    Some(
        kit::notice(tone, SharedString::from(line), cx)
            .text_caption()
            .into_any_element(),
    )
}

pub(crate) fn over_line(bardo: &Bardo, provider: &ProviderEstimate) -> SharedString {
    SharedString::from(bardo.budget_reached_text(provider))
}

/// The video's cap, when the job would pass it, as one line.
pub(crate) fn cap_line(bardo: &Bardo, estimate: &SpendEstimate) -> Option<AnyElement> {
    let line = bardo.cap_reached_text(estimate)?;
    Some(
        div()
            .text_body()
            .child(SharedString::from(line))
            .into_any_element(),
    )
}

/// The models of the estimate that no rate covers, one line each: what
/// they cost is not known.
pub(crate) fn unknown_lines(bardo: &Bardo, estimate: &SpendEstimate) -> Vec<SharedString> {
    estimate
        .unpriced
        .iter()
        .map(|(provider, model)| {
            SharedString::from(bardo.text_with(
                Text::PriceUnknownLine,
                &[
                    ("provider", &bardo.text(Text::ProviderName(*provider))),
                    ("model", model),
                ],
            ))
        })
        .collect()
}

/// Asks before starting a job that would reach a budget or pass its
/// video's cap, or that calls a model without a rate: the budgets it
/// reaches, the cap and the models whose price is unknown, then "continue
/// anyway" and "cancel".
pub(crate) fn budget_question(
    id: impl Into<SharedString>,
    bardo: &Bardo,
    estimate: &SpendEstimate,
    cx: &App,
    confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    budget_question_about(id, None, bardo, estimate, cx, confirm, cancel)
}

/// `budget_question` with a line, `about`, on which choice it follows.
pub(crate) fn budget_question_about(
    id: impl Into<SharedString>,
    about: Option<SharedString>,
    bardo: &Bardo,
    estimate: &SpendEstimate,
    cx: &App,
    confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let theme = cx.theme();
    let lines = estimate
        .providers
        .iter()
        .filter(|provider| provider.level == Some(BudgetLevel::Reached))
        .map(|provider| div().text_body().child(over_line(bardo, provider)));
    let cap = cap_line(bardo, estimate);
    let unknown = unknown_lines(bardo, estimate)
        .into_iter()
        .map(|line| div().text_body().child(line));
    let title = match (estimate.over_budget().next(), estimate.cap) {
        (Some(_), _) => Text::BudgetReachedTitle,
        (None, Some(_)) => Text::CapReachedTitle,
        (None, None) if estimate.is_partial() => Text::PriceUnknownTitle,
        (None, None) => Text::BudgetReachedTitle,
    };
    kit::card(cx)
        .p_3()
        .gap_2()
        .border_color(theme.danger)
        .child(kit::notice(Tone::Danger, tr(bardo, title), cx).font_semibold())
        .children(lines)
        .children(cap)
        .children(unknown)
        .children(about.map(|about| div().text_body().child(about)))
        .child(div().text_body().child(tr(bardo, Text::BudgetQuestion)))
        .child(
            kit::buttons()
                .child(
                    kit::button(
                        ElementId::Name(format!("{id}-confirm").into()),
                        tr(bardo, Text::BudgetConfirm),
                        kit::Rank::Danger,
                    )
                    .on_click(confirm),
                )
                .child(
                    kit::button(
                        ElementId::Name(format!("{id}-cancel").into()),
                        tr(bardo, Text::BudgetCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cancel),
                ),
        )
        .into_any_element()
}
