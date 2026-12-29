//! What a generation will cost, for the button that starts it (#875); the
//! month's budgets, said in a video's line; and the question asked when a
//! generation would reach a provider's monthly budget. The estimate, the
//! budget rules and the lines' texts live in `bardo_app`.

use bardo_app::bardo_domain::{BudgetLevel, Money};
use bardo_app::{Bardo, BudgetStanding, CostLine, ProviderEstimate, SpendEstimate, Text};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, ElementId, Entity, SharedString, Window, div};

use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{Notice, Price};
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

/// What a paid button costs, from its cost line (#875): its amount goes in
/// the label, the rest beside it. `kit::paid` and an `Action` take it, and
/// nothing else on a screen says a price beside a button.
pub(crate) fn line_price(bardo: &Bardo, line: &CostLine) -> Price {
    let parts = bardo.cost_parts(line);
    let price = Price {
        amount: parts.amount.map(SharedString::from),
        brief: parts.brief.map(SharedString::from),
        rest: None,
        crossings: (line.crossings.iter())
            .map(|crossing| SharedString::from(bardo.crossing_text(crossing)))
            .collect(),
        words: false,
    };
    parts.rest.iter().fold(price, Price::with)
}

/// The price of an action whose estimate is what it usually costs. Nothing
/// when the estimate calls nobody.
pub(crate) fn usual_price(bardo: &Bardo, estimate: &SpendEstimate) -> Option<Price> {
    Some(line_price(bardo, &estimate.cost_line(Text::EstimateCost)?))
}

/// The price of an action whose amount is known apart from an estimate:
/// a clip's, or the most it may be.
pub(crate) fn amount_price(bardo: &Bardo, amount: Money, at_most: bool) -> Price {
    Price {
        amount: Some(bardo.amount_text(amount, at_most).into()),
        ..Price::default()
    }
}

/// The price of an action whose estimate is the most it can cost, with
/// what such a run usually costs when that is known.
pub(crate) fn ceiling_price(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    usual: Option<Money>,
) -> Option<Price> {
    let line = estimate.ceiling_line(Text::EstimateCost, usual)?;
    Some(line_price(bardo, &line))
}

/// [`usual_price`] of an AI check, with who will do it (#787): it may not
/// be who did the last one.
pub(crate) fn check_price(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    checker: Option<String>,
) -> Option<Price> {
    let price = usual_price(bardo, estimate)?;
    Some(match checker {
        Some(checker) => price.with(checker),
        None => price,
    })
}

/// The price of work that writes and then checks (#788): the usual and
/// the most when a model apart from the writer checks, with its name; one
/// amount, as [`usual_price`], when the writer checks.
pub(crate) fn written_and_checked_price(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    usual: Option<Money>,
    checker: Option<String>,
) -> Option<Price> {
    let Some(usual) = usual else {
        return usual_price(bardo, estimate);
    };
    let price = ceiling_price(bardo, estimate, Some(usual))?;
    Some(match checker {
        Some(checker) => {
            price.with(bardo.text_with(Text::MotionGuideCheckedBy, &[("model", &checker)]))
        }
        None => price,
    })
}

/// `price`, saying in `with`'s words what else it pays for when `included`
/// (the check that follows by itself).
pub(crate) fn including(
    bardo: &Bardo,
    price: Option<Price>,
    included: bool,
    with: Text,
) -> Option<Price> {
    price.map(|price| match included {
        true => price.with(bardo.text(with)),
        false => price,
    })
}

/// Why a check asked for by hand did not start, under its button.
pub(crate) fn check_refusal(bardo: &Bardo, why: Text, cx: &App) -> AnyElement {
    kit::notice(kit::Tone::Danger, tr(bardo, why), cx)
        .text_caption()
        .into_any_element()
}

/// The cost line of the review before a large step (a batch, a post),
/// under `label`: the total among what is about to happen. Its button says
/// its price too, as every paid button does.
pub(crate) fn review_cost(
    bardo: &Bardo,
    estimate: &SpendEstimate,
    label: Text,
    cx: &App,
) -> Option<AnyElement> {
    let line = estimate.cost_line(label)?;
    Some(
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(SharedString::from(bardo.cost_line_text(&line)))
            .into_any_element(),
    )
}

/// The budgets pressing passes for the first time, one line each.
pub(crate) fn crossing_notes(crossings: Vec<SharedString>, cx: &App) -> Vec<AnyElement> {
    crossings
        .into_iter()
        .map(|crossing| {
            kit::notice(Tone::Warning, crossing, cx)
                .text_caption()
                .into_any_element()
        })
        .collect()
}

/// The month's budgets past 80% or reached (#462), for a video's
/// attention line (#899). Nothing while every budget is under 80%.
pub(crate) fn budget_notice(bardo: &Bardo, cx: &App) -> Option<Notice> {
    let alerts = &cx.try_global::<MonthBudgets>()?.0;
    let line = bardo.budget_alerts_text(alerts)?;
    let short = bardo.budget_alerts_short(alerts)?;
    // The reached ones come first: the line takes the worst one's tone.
    let tone = match alerts.first().map(|alert| alert.level) {
        Some(BudgetLevel::Reached) => Tone::Danger,
        _ => Tone::Warning,
    };
    Some(Notice::new("month-budgets", tone, short, line))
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
    budget_question_about(id, About::default(), bardo, estimate, cx, confirm, cancel)
}

/// What a question before spending says of the step it asks for, where the
/// button that asked may be out of sight.
#[derive(Default)]
pub(crate) struct About {
    /// The step by its button's words, after the scene it is of.
    pub step: Option<SharedString>,
    /// Which choice it follows.
    pub choice: Option<SharedString>,
}

/// `budget_question` that names its step.
pub(crate) fn budget_question_about(
    id: impl Into<SharedString>,
    about: About,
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
        .children(about.step.map(|step| {
            div()
                .debug_selector(|| format!("{id}-step"))
                .text_body()
                .font_semibold()
                .child(step)
        }))
        .children(lines)
        .children(cap)
        .children(unknown)
        .children(about.choice.map(|choice| div().text_body().child(choice)))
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
