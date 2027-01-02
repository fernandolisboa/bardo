//! Costs screen: a month at a glance (spent, budgets in alert, calls
//! without a price), each paid provider's spend against its monthly budget,
//! the rate table that prices calls, and the spend by channel and video. Spend, budgets and rates live in `bardo_app`; this file
//! maps clicks to use cases and results to text.

use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{BudgetLevel, KeyPayer, Meter, Money, Month, Provider};
use bardo_app::{
    Bardo, Control, CostsView, Destination, ProjectFilter, ProjectKeySpend, ProviderSpend, RateRow,
    SpendRow, Text, TextRole, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::{ActiveTheme as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, FontWeight, Pixels, ScrollHandle, SharedString,
    Subscription, Task, Window, div, relative,
};

use crate::amounts::{Amounts, Of};
use crate::appearance::look;
use crate::guide;
use crate::icons::{self, Lucide};
use crate::kit::Scrolls as _;
use crate::kit::TextRoles as _;
use crate::kit::Tipped as _;
use crate::kit::{self, FilterChoice, FilterSelect, Tone};
use crate::layout;
use crate::parts::{EmptyState, Figure, Header, PageRoom, ScreenParts, Section, Sections};
use crate::shell::tr;

/// How often the screen checks the job queue for new costs.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The rate whose price is open in the rate editor.
#[derive(Clone, PartialEq, Eq)]
struct RateKey {
    provider: Provider,
    model: String,
    meter: Meter,
}

impl RateKey {
    fn of(row: &RateRow) -> Self {
        Self {
            provider: row.rate.provider,
            model: row.rate.model.clone(),
            meter: row.rate.meter,
        }
    }
}

/// The costs screen's tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CostsTab {
    Budgets,
    Rates,
}

pub struct CostsScreen {
    bardo: Entity<Bardo>,
    month: Month,
    /// The month it was when the screen was last opened.
    this_month: Month,
    tab: CostsTab,
    /// Whose channels and videos the breakdown shows (#333).
    filter: ProjectFilter,
    filter_select: FilterSelect,
    view: Option<CostsView>,
    /// Why the last change did not happen.
    error: Option<Text>,
    notice: Option<Text>,
    /// The budgets and the prices being typed, each in its own row.
    budgets: Amounts<Provider>,
    rates: Amounts<RateKey>,
    new_provider: Provider,
    new_meter: Meter,
    new_model: Entity<InputState>,
    new_price: Entity<InputState>,
    add_error: Option<Text>,
    revision: u64,
    /// *Deleted projects* is open (#336).
    deleted_open: bool,
    /// The providers without use are listed (#873): only once the user
    /// opens them, with nothing spent too (#974).
    unused_open: bool,
    /// The page's scroll, so a tour brings what it lights into view.
    scroll: ScrollHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl CostsScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let new_model = cx.new(|cx| InputState::new(window, cx));
        let new_price = cx.new(|cx| InputState::new(window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let filter = bardo.read(cx).starting_filter();
        let choices = kit::filter_choices(bardo.read(cx));
        let filter_select = kit::filter_select(choices, filter, window, cx);
        let mut subscriptions = vec![
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
            cx.subscribe(
                &filter_select,
                |this, _, event: &SelectEvent<SearchableVec<FilterChoice>>, cx| {
                    if let SelectEvent::Confirm(Some(filter)) = event {
                        this.filter = *filter;
                        this.load(cx);
                        cx.notify();
                    }
                },
            ),
        ];
        for input in [&new_model, &new_price] {
            subscriptions.push(cx.subscribe_in(input, window, Self::on_input));
        }
        let month = bardo.read(cx).current_month();
        let revision = bardo.read(cx).jobs_revision();
        let mut screen = Self {
            bardo,
            month,
            this_month: month,
            tab: CostsTab::Budgets,
            filter,
            filter_select,
            view: None,
            error: None,
            notice: None,
            budgets: Amounts::default(),
            rates: Amounts::default(),
            new_provider: Provider::Claude,
            new_meter: Meter::InputTokens,
            new_model,
            new_price,
            add_error: None,
            revision,
            deleted_open: false,
            unused_open: false,
            scroll: ScrollHandle::new(),
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.relabel(window, cx);
        screen.load(cx);
        screen
    }

    /// Typing clears the last error; Enter adds the price.
    fn on_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.add_error = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => self.add_rate(window, cx),
            _ => {}
        }
    }

    /// Projects were made or archived: the filter lists them as they are
    /// now, and keeps its project while it is still listed.
    pub fn projects_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = kit::filter_choices(self.bardo.read(cx));
        if !choices.iter().any(|choice| choice.value == self.filter) {
            self.filter = self.bardo.read(cx).starting_filter();
            self.load(cx);
            cx.notify();
        }
        kit::refill_filter(&self.filter_select, choices, self.filter, window, cx);
    }

    /// Another project opened: the filter starts on it, and lists the
    /// projects as they are now.
    pub fn project_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter = self.bardo.read(cx).starting_filter();
        let choices = kit::filter_choices(self.bardo.read(cx));
        kit::refill_filter(&self.filter_select, choices, self.filter, window, cx);
        self.load(cx);
        cx.notify();
    }

    /// Re-reads the month's spend (jobs ran elsewhere meanwhile). Who left
    /// it on the month under way finds the new one once the month turned.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.follow_month(cx);
        self.notice = None;
        self.error = None;
        self.load(cx);
        cx.notify();
    }

    /// A new month under way, for who was on the one before it; whether it
    /// turned.
    fn follow_month(&mut self, cx: &App) -> bool {
        let current = self.bardo.read(cx).current_month();
        let turned = current != self.this_month;
        if self.month == self.this_month {
            self.month = current;
        }
        self.this_month = current;
        turned
    }

    /// Placeholders follow the interface language.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (input, text) in [
            (&self.new_model, Text::RateModelPlaceholder),
            (&self.new_price, Text::RatePricePlaceholder),
        ] {
            let placeholder = tr(self.bardo.read(cx), text);
            input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
        let bardo = self.bardo.read(cx);
        let [budget, price] =
            [Text::BudgetPlaceholder, Text::RatePricePlaceholder].map(|text| tr(bardo, text));
        self.budgets.relabel(&budget, window, cx);
        self.rates.relabel(&price, window, cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        match self.bardo.read(cx).costs_for(self.month, self.filter) {
            Ok(view) => self.view = Some(view),
            Err(_) => {
                self.view = None;
                self.error = Some(Text::CostsNotLoaded);
            }
        }
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        let turned = self.follow_month(cx);
        if revision != self.revision || turned {
            self.revision = revision;
            self.load(cx);
            cx.notify();
        }
    }

    fn show_month(&mut self, month: Month, cx: &mut Context<Self>) {
        self.month = month;
        self.load(cx);
        cx.notify();
    }

    /// Shows the outcome of a change and re-reads the screen.
    fn done(&mut self, notice: Text, cx: &mut Context<Self>) {
        self.notice = Some(notice);
        self.error = None;
        self.load(cx);
        cx.notify();
    }

    fn edit_budget(&mut self, spend: &ProviderSpend, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let typed = spend
            .budget
            .map(|budget| bardo.amount_typed(budget))
            .unwrap_or_default();
        let placeholder = tr(bardo, Text::BudgetPlaceholder);
        let of = Of {
            list: |this: &mut Self| &mut this.budgets,
            save: |this, provider, _, cx| this.save_budget(*provider, cx),
        };
        (self.budgets).open(spend.provider, typed, placeholder, of, window, cx);
        self.notice = None;
        cx.notify();
    }

    fn save_budget(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let Some(budget) = self.budgets.get_mut(&provider) else {
            return;
        };
        let typed = budget.typed(cx);
        match self.bardo.read(cx).set_budget(provider, &typed) {
            Ok(_) => {
                self.budgets.close(&provider);
                self.done(Text::BudgetSaved, cx);
            }
            Err(error) => {
                budget.error = Some(error.message());
                cx.notify();
            }
        }
    }

    fn remove_budget(&mut self, provider: Provider, cx: &mut Context<Self>) {
        self.budgets.close(&provider);
        match self.bardo.read(cx).remove_budget(provider) {
            Ok(()) => self.done(Text::BudgetRemoved, cx),
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
            }
        }
    }

    fn edit_rate(&mut self, row: &RateRow, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let typed = bardo.amount_typed(row.rate.price);
        let placeholder = tr(bardo, Text::RatePricePlaceholder);
        let of = Of {
            list: |this: &mut Self| &mut this.rates,
            save: |this, key, _, cx| this.save_rate(key, cx),
        };
        (self.rates).open(RateKey::of(row), typed, placeholder, of, window, cx);
        self.notice = None;
        cx.notify();
    }

    fn save_rate(&mut self, key: &RateKey, cx: &mut Context<Self>) {
        let Some(price) = self.rates.get_mut(key) else {
            return;
        };
        let typed = price.typed(cx);
        match self
            .bardo
            .read(cx)
            .save_rate(key.provider, &key.model, key.meter, &typed)
        {
            Ok(_) => {
                self.rates.close(key);
                self.done(Text::RateSaved, cx);
            }
            Err(error) => {
                price.error = Some(error.message());
                cx.notify();
            }
        }
    }

    fn reset_rate(&mut self, key: RateKey, cx: &mut Context<Self>) {
        self.rates.close(&key);
        match self
            .bardo
            .read(cx)
            .reset_rate(key.provider, &key.model, key.meter)
        {
            Ok(()) => self.done(Text::RateSaved, cx),
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
            }
        }
    }

    fn add_rate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.new_model.read(cx).value();
        let price = self.new_price.read(cx).value();
        match self
            .bardo
            .read(cx)
            .save_rate(self.new_provider, model.trim(), self.new_meter, &price)
        {
            Ok(_) => {
                self.add_error = None;
                for input in [&self.new_model, &self.new_price] {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.done(Text::RateSaved, cx);
            }
            Err(error) => {
                self.add_error = Some(error.message());
                cx.notify();
            }
        }
    }

    /// Previous month, the month, next month (up to this one).
    fn month_switch(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let current = bardo.current_month();
        let month = self.month;
        let switch = h_flex()
            .gap_1()
            .items_center()
            .child(
                kit::icon_button(
                    "previous-month",
                    IconName::ChevronLeft,
                    tr(bardo, Text::CostsPreviousMonth),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.show_month(month.previous(), cx)
                })),
            )
            .child(
                div()
                    .min_w(kit::scaled(150.))
                    .text_center()
                    .text_body()
                    .font_semibold()
                    .child(SharedString::from(bardo.month_name(month))),
            )
            .child(div().w(kit::scaled(28.)).when(month < current, |slot| {
                slot.child(
                    kit::icon_button(
                        "next-month",
                        IconName::ChevronRight,
                        tr(bardo, Text::CostsNextMonth),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.show_month(month.next(), cx),
                    )),
                )
            }));
        kit::anchor(TourAnchor::Control(Control::CostsMonth), switch).into_any_element()
    }

    /// The month in three figures: what was spent, the budgets in alert and
    /// the calls without a price.
    fn figures(&self, cx: &mut Context<Self>) -> Vec<Figure> {
        let Some(view) = self.view.as_ref() else {
            return Vec::new();
        };
        let summary = view.summary();
        let unpriced = view.unpriced.first().cloned();
        let add_price = unpriced.clone().map(|(provider, model)| {
            kit::link("add-price", tr(self.bardo.read(cx), Text::AddPrice)).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.add_price(provider, &model, window, cx)
                },
            ))
        });
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let mono = cx.theme().mono_font_family.clone();
        let small = |text: SharedString| {
            div()
                .text_caption()
                .text_color(t.text2)
                .child(text)
                .into_any_element()
        };
        let chip = |tone: Tone, text: String| {
            kit::chip(tone, SharedString::from(text), cx).into_any_element()
        };

        let mut spent = Figure::new(
            bardo.text_with(
                Text::CostsTotal,
                &[("month", &bardo.month_name(view.month))],
            ),
            bardo.money(summary.total),
        );
        let across = small(SharedString::from(bardo.text_with(
            match summary.providers_used {
                0 => Text::CostsAcrossNone,
                1 => Text::CostsAcrossProvidersOne,
                _ => Text::CostsAcrossProviders,
            },
            &[("n", &summary.providers_used.to_string())],
        )));
        // The Claude plan's runs cost no money: said under the total, with
        // what the API would have charged (#548).
        let plan = view.plan.as_ref().map(|plan| {
            small(SharedString::from(bardo.text_with(
                Text::counted(plan.runs, Text::CostsPlanRunsOne, Text::CostsPlanRuns),
                &[
                    ("runs", &plan.runs.to_string()),
                    ("value", &bardo.money(plan.api_value)),
                ],
            )))
        });
        // The ChatGPT plan's runs, the same way (#572); none while its
        // route is switched off.
        let chatgpt_plan = view.chatgpt_plan.as_ref().map(|plan| {
            small(SharedString::from(bardo.text_with(
                Text::counted(
                    plan.runs,
                    Text::CostsChatGptPlanRunsOne,
                    Text::CostsChatGptPlanRuns,
                ),
                &[
                    ("runs", &plan.runs.to_string()),
                    ("value", &bardo.money(plan.api_value)),
                ],
            )))
        });
        // The Google AI plan's runs, the same way (#578).
        let google_plan = view.google_plan.as_ref().map(|plan| {
            small(SharedString::from(bardo.text_with(
                Text::counted(
                    plan.runs,
                    Text::CostsGooglePlanRunsOne,
                    Text::CostsGooglePlanRuns,
                ),
                &[
                    ("runs", &plan.runs.to_string()),
                    ("value", &bardo.money(plan.api_value)),
                ],
            )))
        });
        // The plan's limit as Claude Code last reported it in this session
        // (#549): a fact about now, so only the current month says it.
        let limit: Vec<AnyElement> = if view.month == bardo.current_month() {
            bardo
                .claude_plan_limit_lines()
                .into_iter()
                .map(|line| small(SharedString::from(line.text)))
                .collect()
        } else {
            Vec::new()
        };
        spent.line = Some(
            if plan.is_none() && chatgpt_plan.is_none() && google_plan.is_none() && limit.is_empty()
            {
                across
            } else {
                v_flex()
                    .gap_1()
                    .child(across)
                    .children(plan)
                    .children(chatgpt_plan)
                    .children(google_plan)
                    .children(limit)
                    .into_any_element()
            },
        );
        spent.brief = Some(
            h_flex()
                .gap_1()
                .items_baseline()
                .text_body()
                .child(
                    div()
                        .font_semibold()
                        .font_family(mono.clone())
                        .child(SharedString::from(bardo.money(summary.total))),
                )
                .child(
                    div()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::CostsBriefSpent)),
                )
                .into_any_element(),
        );

        let mut budgets = Figure::new(
            tr(bardo, Text::CostsBudgetsTile),
            summary.alerts.len().to_string(),
        );
        budgets.beside = (summary.budgets > 0).then(|| {
            SharedString::from(bardo.text_with(
                Text::CostsBudgetsInAlert,
                &[("total", &summary.budgets.to_string())],
            ))
        });
        budgets.line = Some(if summary.budgets == 0 {
            small(tr(bardo, Text::CostsNoBudgets))
        } else {
            h_flex()
                .gap_1()
                .flex_wrap()
                .children(summary.alerts.iter().map(|alert| {
                    let tone = if alert.level == BudgetLevel::Reached {
                        Tone::Danger
                    } else {
                        Tone::Warning
                    };
                    let provider = tr(bardo, Text::ProviderName(alert.provider));
                    // A project's own key is said by its project.
                    let project = match alert.paid_by {
                        KeyPayer::App => None,
                        KeyPayer::Project(project) => {
                            let name = view
                                .project_keys
                                .iter()
                                .find(|key| key.project == project)
                                .map_or_else(
                                    || tr(bardo, Text::CostsDeletedProjectName),
                                    |key| project_name(bardo, key),
                                );
                            Some(small(name))
                        }
                    };
                    // The project's name beside the mark, never cut in it:
                    // it goes on under it in a narrow card (#1021).
                    h_flex()
                        .min_w_0()
                        .flex_wrap()
                        .gap_x_1()
                        .items_center()
                        .child(kit::chip(tone, provider, cx).max_w_full())
                        .children(project)
                }))
                .into_any_element()
        });
        let over = summary
            .alerts
            .iter()
            .filter(|alert| alert.level == BudgetLevel::Reached)
            .count();
        let near = summary.alerts.len() - over;
        budgets.brief = Some(
            h_flex()
                .gap_1()
                .children((over > 0).then(|| {
                    chip(
                        Tone::Danger,
                        bardo.text_with(Text::CostsBriefOver, &[("n", &over.to_string())]),
                    )
                }))
                .children((near > 0).then(|| {
                    chip(
                        Tone::Warning,
                        bardo.text_with(Text::CostsBriefNear, &[("n", &near.to_string())]),
                    )
                }))
                .into_any_element(),
        );

        let count = view.unpriced.len();
        let mut unpriced_figure =
            Figure::new(tr(bardo, Text::CostsUnpricedTitle), count.to_string());
        unpriced_figure.beside = (count > 0).then(|| {
            tr(
                bardo,
                if count == 1 {
                    Text::CostsUnpricedModel
                } else {
                    Text::CostsUnpricedModels
                },
            )
        });
        unpriced_figure.tone = (count > 0).then_some(Tone::Warning);
        unpriced_figure.line = Some(match unpriced {
            Some((_, model)) => {
                let models = view
                    .unpriced
                    .iter()
                    .map(|(provider, model)| {
                        format!("{} {model}", bardo.text(Text::ProviderName(*provider)))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                // The model's name shortens before the link and its mark
                // leave the card; where the line is too short for all three
                // the link and the mark go under the name, together (#636).
                h_flex()
                    .flex_wrap()
                    .gap_x_1()
                    .gap_y_1()
                    .items_center()
                    .text_caption()
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .truncate()
                            .font_family(mono.clone())
                            .text_color(t.warning)
                            .child(SharedString::from(model)),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_1()
                            .items_center()
                            .children(add_price)
                            .child(guide::info(
                                bardo,
                                "unpriced-info",
                                SharedString::from(
                                    bardo.text_with(Text::CostsUnpriced, &[("models", &models)]),
                                ),
                                guide::refs::COSTS_RATES,
                            )),
                    )
                    .into_any_element()
            }
            None => small(tr(bardo, Text::CostsUnpricedNone)),
        });
        unpriced_figure.brief = Some(
            div()
                .children((count > 0).then(|| {
                    chip(
                        Tone::Warning,
                        bardo.text_with(Text::CostsBriefUnpriced, &[("n", &count.to_string())]),
                    )
                }))
                .into_any_element(),
        );

        vec![spent, budgets, unpriced_figure]
    }

    /// Opens the rate table with the model that has no price filled in.
    fn add_price(
        &mut self,
        provider: Provider,
        model: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab = CostsTab::Rates;
        self.new_provider = provider;
        self.add_error = None;
        let model = model.to_owned();
        self.new_model.update(cx, |input, cx| {
            input.set_value(model, window, cx);
        });
        self.new_price
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// The budgets tables' columns for this month's words and amounts.
    fn columns(&self, window: &mut Window, cx: &App) -> Columns {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let mut names = vec![(tr(bardo, Text::CostsColumnProvider), TextRole::Caption)];
        let mut amounts = vec![
            (tr(bardo, Text::CostsColumnSpent), TextRole::Caption, false),
            (tr(bardo, Text::CostsColumnBudget), TextRole::Caption, false),
        ];
        let money = |amount: Option<Money>| {
            let text = amount.map_or_else(|| "—".to_owned(), |amount| bardo.money(amount));
            (SharedString::from(text), TextRole::Body, true)
        };
        if let Some(view) = &self.view {
            for spend in &view.providers {
                names.push((
                    tr(bardo, Text::ProviderName(spend.provider)),
                    TextRole::Body,
                ));
                amounts.push(money(Some(spend.by_app())));
                amounts.push(money(spend.budget));
            }
            // A project's name shortens in the provider's column; its
            // amounts are held whole like the app's.
            for key in &view.project_keys {
                amounts.push(money(Some(key.spent)));
                amounts.push(money(key.budget));
            }
        }
        Columns::measure(&names, &amounts, mono, window, cx)
    }

    /// Every paid provider's month against its budget, as a table.
    fn budgets_table(&self, columns: &Columns, cx: &mut Context<Self>) -> AnyElement {
        // Those with nothing to say fold behind a line of their own (#873).
        let (unused, used): (Vec<&ProviderSpend>, Vec<&ProviderSpend>) = self
            .view
            .iter()
            .flat_map(|view| view.providers.iter())
            .partition(|spend| {
                // One whose budget is being typed stays in sight as they fold.
                let typed = (self.budgets.get(&spend.provider)).is_some_and(|it| it.is_changed(cx));
                let shown = typed && !self.unused_open;
                !shown && self.view.as_ref().is_some_and(|view| view.is_unused(spend))
            });
        let mut rows: Vec<AnyElement> = used
            .iter()
            .map(|spend| self.budget_row(spend, columns, cx))
            .collect();
        if !unused.is_empty() {
            let open = self.unused_open;
            rows.push(self.unused_row(&unused, open, cx));
            if open {
                rows.extend(
                    unused
                        .iter()
                        .map(|spend| self.budget_row(spend, columns, cx)),
                );
            }
        }
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let heading = |text: Text| tr(bardo, text);
        // In a narrow window the table scrolls sideways rather than cut its
        // last columns (issue #153).
        let table = kit::card(cx).id("costs-budgets").scrolls_x().child(
            v_flex()
                .min_w(columns.table)
                .child(
                    columns
                        .line(
                            div().child(heading(Text::CostsColumnProvider)),
                            div().child(heading(Text::CostsColumnUsage)),
                            div().child(heading(Text::CostsColumnSpent)),
                            div().child(heading(Text::CostsColumnBudget)),
                            h_flex().child(guide::info(
                                bardo,
                                "costs-providers-info",
                                tr(bardo, Text::CostsProvidersHint),
                                guide::refs::COSTS_BUDGETS,
                            )),
                        )
                        .py_2()
                        .text_caption()
                        .font_semibold()
                        .text_color(t.text2),
                )
                .children(rows),
        );
        kit::anchor_in(
            TourAnchor::Control(Control::CostsBudgets),
            table,
            Some(&self.scroll),
        )
        .into_any_element()
    }

    /// The line the providers without use fold behind: how many, and while
    /// closed which.
    fn unused_row(
        &self,
        unused: &[&ProviderSpend],
        open: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let said = SharedString::from(bardo.text_with(
            Text::CostsUnusedProviders,
            &[("n", &unused.len().to_string())],
        ));
        let names = unused
            .iter()
            .map(|spend| bardo.text(Text::ProviderName(spend.provider)))
            .collect::<Vec<_>>()
            .join(", ");
        h_flex()
            .px_4()
            .py_1()
            .gap_2()
            .items_center()
            .border_t(t.border_width)
            .border_color(t.border)
            .child(
                div()
                    .debug_selector(|| "costs-unused".into())
                    .flex_none()
                    .child(crate::findings::fold(
                        "costs-unused-providers".to_owned(),
                        said,
                        open,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.unused_open = !open;
                            cx.notify();
                        }),
                    )),
            )
            .children((!open).then(|| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .text_color(t.text2)
                    .child(SharedString::from(names))
            }))
            .into_any_element()
    }

    fn budget_row(
        &self,
        spend: &ProviderSpend,
        columns: &Columns,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // *Set budget* in each of the forms it may take.
        let mut on_set = [(); 3].map(|_| {
            let row = spend.clone();
            Some(
                cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                    this.edit_budget(&row, window, cx)
                }),
            )
        });
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let t = look(cx).tokens;
        let mono = theme.mono_font_family.clone();
        let provider = spend.provider;
        let level_tone = match spend.level {
            Some(BudgetLevel::Reached) => Some(Tone::Danger),
            Some(BudgetLevel::Warning) => Some(Tone::Warning),
            _ => None,
        };

        let usage: AnyElement = if let Some(budget) = self.budgets.get(&provider) {
            // The amount on a line of its own and the buttons under
            // it, wrapping: in a narrow window nothing goes over the
            // amounts beside (#653).
            v_flex()
                .gap_1()
                .child(
                    div().w_full().child(
                        kit::input(budget.input()).called(tr(bardo, Text::CostsColumnBudget)),
                    ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                ("save-budget", provider as usize),
                                tr(bardo, Text::SaveBudget),
                                kit::lead_if(self.budgets.leads(&provider), kit::Lead::Decision),
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.save_budget(provider, cx),
                            )),
                        )
                        .child(
                            kit::button(
                                ("cancel-budget", provider as usize),
                                tr(bardo, Text::CancelBudget),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.budgets.close(&provider);
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .children(
                    budget
                        .error
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
                )
                .into_any_element()
        } else {
            match spend.percent {
                Some(percent) => usage_bar(
                    ("budget-progress", provider as usize),
                    percent,
                    level_tone,
                    cx,
                ),
                // Setting one is done where the bar would be: the
                // actions column holds the icons alone (#636). The
                // words go first, then the button gives way to its
                // icon: nothing is drawn over the amounts (#653).
                None => {
                    let label = tr(bardo, Text::SetBudget);
                    let worded = h_flex()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .text_body()
                                .text_color(t.text2)
                                .child(tr(bardo, Text::BudgetNone)),
                        )
                        .child(
                            kit::button(
                                ("set-budget", provider as usize),
                                label.clone(),
                                kit::Rank::Secondary,
                            )
                            .on_click(on_set[0].take().expect("one listener per form")),
                        );
                    let button = h_flex().child(
                        kit::button(
                            ("set-budget-alone", provider as usize),
                            label.clone(),
                            kit::Rank::Secondary,
                        )
                        .on_click(on_set[1].take().expect("one listener per form")),
                    );
                    let icon = h_flex().child(
                        kit::icon_button(
                            ("set-budget-icon", provider as usize),
                            Lucide::Plus,
                            label,
                            kit::Rank::Secondary,
                        )
                        .on_click(on_set[2].take().expect("one listener per form")),
                    );
                    // At the cell's end, as the bar's figure is.
                    h_flex()
                        .w_full()
                        .justify_end()
                        .child(
                            kit::first_fitting(vec![
                                worded.into_any_element(),
                                button.into_any_element(),
                                icon.into_any_element(),
                            ])
                            .noting_held(crate::layout::note_held),
                        )
                        .into_any_element()
                }
            }
        };

        let state = match spend.level {
            Some(BudgetLevel::Reached) => {
                Some(kit::chip(Tone::Danger, tr(bardo, Text::BudgetReached), cx))
            }
            Some(BudgetLevel::Warning) => {
                Some(kit::chip(Tone::Warning, tr(bardo, Text::BudgetNear), cx))
            }
            _ => None,
        };

        let row = spend.clone();
        let actions =
            (self.budgets.get(&provider).is_none() && spend.budget.is_some()).then(|| {
                // Side by side at any width: the column never goes under both.
                h_flex()
                    .debug_selector(|| "budget-actions".into())
                    .flex_none()
                    .justify_end()
                    .gap_1()
                    .child(
                        kit::icon_button(
                            ("change-budget", provider as usize),
                            Lucide::Pencil,
                            tr(bardo, Text::ChangeBudget),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.edit_budget(&row, window, cx)
                            },
                        )),
                    )
                    .child(
                        kit::icon_button(
                            ("remove-budget", provider as usize),
                            Lucide::Trash,
                            tr(bardo, Text::RemoveBudget),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.remove_budget(provider, cx),
                        )),
                    )
            });

        // What projects' own keys paid is in the month, not in this row's
        // figure: it has lines and budgets of its own under the table.
        let by_projects = (spend.project_keys.micros() > 0).then(|| {
            div()
                .text_caption()
                .text_color(t.text2)
                .child(SharedString::from(bardo.text_with(
                    Text::CostsPaidByProjects,
                    &[("amount", &bardo.money(spend.project_keys))],
                )))
        });
        // The state goes under the bar it tells about, and what projects'
        // keys paid under the whole row (#636): neither squeezes a column.
        kit::about(
            v_flex(),
            ("budget-row", provider as usize),
            tr(bardo, Text::ProviderName(provider)),
        )
        .debug_selector(|| format!("budget-row-{}", provider as usize))
        .py(kit::scaled(10.))
        .gap_1()
        .text_body()
        .border_t(t.border_width)
        .border_color(t.border)
        .child(
            columns.line(
                div()
                    .font_semibold()
                    .child(tr(bardo, Text::ProviderName(provider))),
                usage,
                div()
                    .font_family(mono.clone())
                    .child(SharedString::from(bardo.money(spend.by_app()))),
                div()
                    .font_family(mono)
                    .text_color(t.text2)
                    .child(SharedString::from(
                        spend
                            .budget
                            .map_or_else(|| "—".to_owned(), |b| bardo.money(b)),
                    )),
                h_flex()
                    .min_w_0()
                    .children(actions.map(|actions| actions.min_w_0())),
            ),
        )
        .children(state.map(|state| columns.under_usage(state)))
        .children(by_projects.map(|note| div().px_4().child(note)))
        .into_any_element()
    }

    /// What each project's own key paid this month against the project's
    /// budget for it (#343); nothing when no project has its own key.
    fn project_keys_table(&self, columns: &Columns, cx: &mut Context<Self>) -> Option<AnyElement> {
        let keys = &self.view.as_ref()?.project_keys;
        if keys.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let t = look(cx).tokens;
        let mono = theme.mono_font_family.clone();
        let rows = keys.iter().enumerate().map(|(index, key)| {
            let level_tone = match key.level {
                Some(BudgetLevel::Reached) => Some(Tone::Danger),
                Some(BudgetLevel::Warning) => Some(Tone::Warning),
                _ => None,
            };
            let name = project_name(bardo, key);
            let usage: AnyElement = match key.percent {
                Some(percent) => {
                    usage_bar(("project-key-progress", index), percent, level_tone, cx)
                }
                None => div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::BudgetNone))
                    .into_any_element(),
            };
            let state = match key.level {
                Some(BudgetLevel::Reached) => {
                    Some(kit::chip(Tone::Danger, tr(bardo, Text::BudgetReached), cx))
                }
                Some(BudgetLevel::Warning) => {
                    Some(kit::chip(Tone::Warning, tr(bardo, Text::BudgetNear), cx))
                }
                _ if !key.saved => Some(kit::chip(
                    Tone::Neutral,
                    tr(bardo, Text::CostsProjectKeyGone),
                    cx,
                )),
                _ => None,
            };
            let line = columns.line(
                v_flex()
                    .min_w_0()
                    .child(div().font_semibold().truncate().child(name))
                    .child(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::ProviderName(key.provider))),
                    ),
                usage,
                div()
                    .font_family(mono.clone())
                    .child(SharedString::from(bardo.money(key.spent))),
                div()
                    .font_family(mono.clone())
                    .text_color(t.text2)
                    .child(SharedString::from(
                        key.budget
                            .map_or_else(|| "—".to_owned(), |b| bardo.money(b)),
                    )),
                h_flex(),
            );
            v_flex()
                .py(kit::scaled(10.))
                .gap_1()
                .text_body()
                .border_t(t.border_width)
                .border_color(t.border)
                .child(line)
                .children(state.map(|state| columns.under_usage(state)))
        });
        let card = kit::card(cx).id("costs-project-keys").scrolls_x().child(
            v_flex()
                .min_w(columns.table)
                .child(
                    h_flex()
                        .px_4()
                        .py_2()
                        .gap_2()
                        .items_center()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::CostsProjectKeysTitle))
                        .child(guide::info(
                            bardo,
                            "costs-project-keys-info",
                            tr(bardo, Text::CostsProjectKeysHint),
                            guide::refs::COSTS_PROJECT_KEYS,
                        )),
                )
                .children(rows),
        );
        Some(card.into_any_element())
    }

    /// The month's spend by project, with the filter for the lists below.
    /// Forgets a deleted project's or video's name: it shows by its number
    /// from now on.
    fn forget_name(&mut self, deleted: &bardo_app::DeletedName, cx: &mut Context<Self>) {
        self.error = self
            .bardo
            .read(cx)
            .forget_deleted_name(deleted.id)
            .err()
            .map(|_| Text::RemovalNotSaved);
        self.load(cx);
        cx.notify();
    }

    /// *Forget the name* of a deleted project or video whose name is kept.
    fn forget_button(
        &self,
        deleted: Option<&bardo_app::DeletedName>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let deleted = deleted.filter(|deleted| deleted.name.is_some())?.clone();
        let bardo = self.bardo.read(cx);
        Some(
            kit::button(
                SharedString::from(format!("forget-name-{}", deleted.short_id)),
                tr(bardo, Text::ForgetName),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.forget_name(&deleted, cx);
            }))
            .tip(tr(bardo, Text::ForgetNameHint))
            .into_any_element(),
        )
    }

    /// One collapsible line *Deleted projects*, with each one's kept name
    /// and amount when open (#336).
    fn deleted_projects(&self, view: &CostsView, cx: &mut Context<Self>) -> Option<AnyElement> {
        if view.deleted_projects.is_empty() {
            return None;
        }
        let total = view
            .deleted_projects
            .iter()
            .fold(bardo_app::bardo_domain::Money::ZERO, |sum, row| {
                sum.saturating_add(row.amount)
            });
        let open = self.deleted_open;
        let rows: Vec<AnyElement> = if open {
            view.deleted_projects
                .iter()
                .map(|row| {
                    let forget = self.forget_button(row.deleted.as_ref(), cx);
                    let bardo = self.bardo.read(cx);
                    let name = row.deleted.as_ref().map_or_else(
                        || tr(bardo, Text::CostsUnknownProject),
                        |deleted| {
                            SharedString::from(bardo.deleted_name_text(
                                deleted,
                                bardo_app::bardo_domain::DeletedKind::Project,
                            ))
                        },
                    );
                    let money = bardo.money(row.amount);
                    // The button goes under the name before it cuts the date.
                    h_flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_x_2()
                        .py_1()
                        .pl_4()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w(kit::scaled(180.))
                                .child(spend_line(cx, name, None, money)),
                        )
                        .children(forget)
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };
        let bardo = self.bardo.read(cx);
        let line = spend_line(
            cx,
            tr(bardo, Text::DeletedProjects),
            None,
            bardo.money(total),
        );
        Some(
            v_flex()
                .child(
                    kit::press_on(
                        h_flex(),
                        "costs-deleted-projects",
                        tr(bardo, Text::DeletedProjects),
                    )
                    .switched(open)
                    .gap_2()
                    .py_1()
                    .items_center()
                    .cursor_pointer()
                    .child(
                        gpui_kit::component::Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(kit::scaled(12.)),
                    )
                    .child(div().flex_1().min_w_0().child(line))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.deleted_open = !this.deleted_open;
                        cx.notify();
                    })),
                )
                .children(rows)
                .into_any_element(),
        )
    }

    fn by_project(&self, view: &CostsView, cx: &mut Context<Self>) -> AnyElement {
        let deleted = self.deleted_projects(view, cx);
        let bardo = self.bardo.read(cx);
        let rows = view.projects.iter().map(|row| {
            let name = match (&row.name, row.project) {
                (Some(name), _) => SharedString::from(name.clone()),
                (None, None) => tr(bardo, Text::FilterNoProject),
                (None, Some(_)) => tr(bardo, Text::CostsUnknownProject),
            };
            h_flex()
                .gap_2()
                .py_1()
                .items_center()
                .child(match row.color {
                    Some(color) => kit::project_swatch(color, 8.),
                    None => div().size(kit::scaled(8.)).flex_none(),
                })
                .child(div().flex_1().min_w_0().child(spend_line(
                    cx,
                    name,
                    None,
                    bardo.money(row.amount),
                )))
        });
        kit::anchor(
            TourAnchor::Control(Control::CostsProjects),
            kit::card(cx)
                .p_3()
                .gap_2()
                .child(section_title(cx, tr(bardo, Text::CostsByProject)))
                .children(rows)
                .children(deleted)
                .child(kit::field(
                    tr(bardo, Text::FilterProjectLabel),
                    None,
                    kit::select(&self.filter_select)
                        .search_placeholder(tr(bardo, Text::SelectSearch))
                        .into_any_element(),
                    None,
                )),
        )
        .into_any_element()
    }

    /// Spend by project, then by channel (with bars) and the videos that
    /// cost the most.
    fn breakdown(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.view.as_ref() else {
            return Vec::new();
        };
        let projects = self.by_project(view, cx);
        // A deleted video's kept name, and Forget the name (#336).
        let forgets: Vec<Option<AnyElement>> = view
            .videos
            .iter()
            .map(|row| self.forget_button(row.deleted.as_ref(), cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        if view.channels.is_empty() && view.videos.is_empty() {
            return vec![
                projects,
                kit::card(cx)
                    .p_4()
                    .child(kit::empty_state(
                        EmptyState::new(
                            icons::destination(Destination::Costs),
                            bardo.text_with(
                                Text::CostsEmpty,
                                &[("month", &bardo.month_name(view.month))],
                            ),
                        )
                        .why(tr(bardo, Text::CostsEmptyWhy)),
                        cx,
                    ))
                    .into_any_element(),
            ];
        }
        let most = view
            .channels
            .iter()
            .map(|row| row.amount)
            .max()
            .unwrap_or_default();
        let channels = view.channels.iter().map(|row| {
            let share = if most.is_zero() {
                0.
            } else {
                row.amount.micros() as f32 / most.micros() as f32
            };
            v_flex()
                .gap_1()
                .py_1()
                .child(spend_line(
                    cx,
                    row.name.clone().map_or_else(
                        || {
                            tr(
                                bardo,
                                if row.for_none {
                                    Text::CostsNoChannel
                                } else {
                                    Text::CostsUnknownChannel
                                },
                            )
                        },
                        SharedString::from,
                    ),
                    None,
                    bardo.money(row.amount),
                ))
                .child(
                    div()
                        .h(kit::scaled(4.))
                        .w_full()
                        .rounded(t.radius)
                        .bg(t.sunken)
                        .child(
                            div()
                                .h_full()
                                .rounded(t.radius)
                                .bg(t.text2)
                                .w(relative(share)),
                        ),
                )
        });
        let videos =
            view.videos
                .iter()
                .zip(forgets)
                .map(|(row, forget): (&SpendRow, _)| {
                    let name = match &row.deleted {
                        Some(deleted) => SharedString::from(bardo.deleted_name_text(
                            deleted,
                            bardo_app::bardo_domain::DeletedKind::Video,
                        )),
                        None => row
                            .name
                            .clone()
                            .map_or_else(|| tr(bardo, Text::CostsUnknownVideo), SharedString::from),
                    };
                    h_flex()
                        .gap_2()
                        .py_1()
                        .items_center()
                        .border_t(t.border_width)
                        .border_color(t.border)
                        .child(div().flex_1().min_w_0().child(spend_line(
                            cx,
                            name,
                            row.channel.clone().map(SharedString::from),
                            bardo.money(row.amount),
                        )))
                        .children(forget)
                });
        // An arrangement may scroll the aside apart from the page, so the
        // tour lights these where they are, without scrolling.
        vec![
            projects,
            kit::anchor(
                TourAnchor::Control(Control::CostsChannels),
                kit::card(cx)
                    .p_3()
                    .gap_1()
                    .child(section_title(cx, tr(bardo, Text::CostsChannelsTitle)))
                    .children(channels),
            )
            .into_any_element(),
            kit::anchor(
                TourAnchor::Control(Control::CostsVideos),
                kit::card(cx)
                    .p_3()
                    .gap_1()
                    .child(section_title(cx, tr(bardo, Text::CostsVideosTitle)))
                    .children(videos),
            )
            .into_any_element(),
        ]
    }

    fn render_rates(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self
            .view
            .iter()
            .flat_map(|view| view.rates.iter())
            .enumerate()
            .map(|(ix, row)| self.render_rate(ix, row, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let rates = v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .text_body()
                    .text_color(cx.theme().muted_foreground)
                    .child(guide::info(
                        bardo,
                        "rates-info",
                        tr(bardo, Text::RatesHint),
                        guide::refs::COSTS_RATES,
                    )),
            )
            .child(kit::card(cx).children(rows))
            .child(self.render_add_rate(cx));
        kit::anchor_in(
            TourAnchor::Control(Control::CostsRates),
            rates,
            Some(&self.scroll),
        )
    }

    fn render_rate(&self, ix: usize, row: &RateRow, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let key = RateKey::of(row);
        let rate = &row.rate;
        let model = if rate.model.is_empty() {
            tr(bardo, Text::RateAllModels)
        } else {
            SharedString::from(rate.model.clone())
        };
        let tag = match (row.changed, row.default) {
            (true, Some(_)) => Some(kit::chip(Tone::Info, tr(bardo, Text::RateChanged), cx)),
            (true, None) => Some(kit::chip(Tone::Neutral, tr(bardo, Text::RateAdded), cx)),
            _ => None,
        };

        let price: AnyElement = if let Some(price) = self.rates.get(&key) {
            let (saved, left) = (key.clone(), key.clone());
            v_flex()
                .gap_1()
                .child(
                    kit::buttons()
                        .child(
                            div().w(kit::scaled(120.)).child(
                                kit::input(price.input()).called(tr(bardo, Text::RatePrice)),
                            ),
                        )
                        .child(
                            kit::button(
                                ("save-rate", ix),
                                tr(bardo, Text::SaveRate),
                                kit::lead_if(self.rates.leads(&key), kit::Lead::Decision),
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.save_rate(&saved, cx),
                            )),
                        )
                        .child(
                            kit::button(
                                ("cancel-rate", ix),
                                tr(bardo, Text::CancelRate),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.rates.close(&left);
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .children(
                    price
                        .error
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
                )
                .into_any_element()
        } else {
            let edit_row = row.clone();
            let reset_key = key.clone();
            kit::buttons()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(SharedString::from(bardo.price(rate.price))),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::MeterUnit(rate.meter))),
                )
                .child(div().flex_1())
                .child(
                    kit::button(
                        ("edit-rate", ix),
                        tr(bardo, Text::EditRate),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.edit_rate(&edit_row, window, cx)
                        },
                    )),
                )
                .when(row.changed, |actions| {
                    let label = match row.default {
                        Some(default) => SharedString::from(
                            bardo.text_with(Text::ResetRate, &[("price", &bardo.price(default))]),
                        ),
                        None => tr(bardo, Text::RemoveRate),
                    };
                    actions.child(
                        kit::button(("reset-rate", ix), label, kit::Rank::Quiet).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.reset_rate(reset_key.clone(), cx)
                            }),
                        ),
                    )
                })
                .into_any_element()
        };

        // The price under the name where the two do not fit side by side.
        h_flex()
            .flex_wrap()
            .px_3()
            .py_2()
            .gap_x_3()
            .gap_y_1()
            .items_center()
            .when(ix > 0, |row| row.border_t_1().border_color(theme.border))
            .child(
                v_flex()
                    .w(kit::scaled(260.))
                    .flex_none()
                    .gap(kit::scaled(2.))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .child(tr(bardo, Text::ProviderName(rate.provider))),
                            )
                            .children(tag),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(format!(
                                "{model} · {}",
                                bardo.text(Text::MeterName(rate.meter))
                            ))),
                    ),
            )
            .child(div().flex_none().flex_grow(1.).max_w_full().child(price))
            .into_any_element()
    }

    fn render_add_rate(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.bardo.read(cx);
        let paid: Vec<Provider> = Provider::paid().collect();
        let providers = kit::segmented(
            "new-rate-provider",
            paid.clone()
                .into_iter()
                .map(|provider| tr(bardo, Text::ProviderName(provider))),
            paid.iter()
                .position(|provider| *provider == self.new_provider),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(provider) = paid.get(*picked) {
                    this.new_provider = *provider;
                    this.add_error = None;
                    cx.notify();
                }
            }),
            cx,
        );
        let meters = kit::segmented(
            "new-rate-meter",
            Meter::ALL.map(|meter| tr(bardo, Text::MeterName(meter))),
            Meter::ALL
                .into_iter()
                .position(|meter| meter == self.new_meter),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(meter) = Meter::ALL.get(*picked) {
                    this.new_meter = *meter;
                    this.add_error = None;
                    cx.notify();
                }
            }),
            cx,
        );

        kit::card(cx)
            .p_3()
            .gap_2()
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::AddRateTitle)),
            )
            .child(labeled(
                cx,
                tr(bardo, Text::RateProvider),
                providers.into_any_element(),
            ))
            .child(labeled(
                cx,
                tr(bardo, Text::RateModel),
                kit::input(&self.new_model).into_any_element(),
            ))
            .child(labeled(
                cx,
                tr(bardo, Text::RateMeter),
                meters.into_any_element(),
            ))
            .child(labeled(
                cx,
                SharedString::from(format!(
                    "{} ({})",
                    bardo.text(Text::RatePrice),
                    bardo.text(Text::MeterUnit(self.new_meter))
                )),
                div()
                    .w(kit::scaled(160.))
                    .child(kit::input(&self.new_price))
                    .into_any_element(),
            ))
            .children(
                self.add_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
            )
            .child(h_flex().child(
                kit::button("add-rate", tr(bardo, Text::AddRate), kit::Rank::Secondary).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.add_rate(window, cx)),
                ),
            ))
    }
}

/// The usage column at its narrowest, and the actions column, which always
/// holds its two icon buttons side by side (#880): in a narrow window the
/// bar gives way first. In px at 100% interface size.
const USAGE_AT_LEAST: f32 = 68.;
const ACTIONS_WIDTH: f32 = 84.;

/// The columns of the budgets tables (#636): the provider's and the two
/// amounts' as wide as their widest cell, measured, so a name never wraps
/// and two amounts never touch; usage takes what is left.
struct Columns {
    provider: Pixels,
    amount: Pixels,
    /// The table at its narrowest: under it the card scrolls sideways
    /// (#153).
    table: Pixels,
}

impl Columns {
    /// The columns for `names` (headers and provider names, at their
    /// roles, in the strong weight) and `amounts` (headers, in the strong
    /// weight, and money, in `mono`), in `window`.
    fn measure(
        names: &[(SharedString, TextRole)],
        amounts: &[(SharedString, TextRole, bool)],
        mono: SharedString,
        window: &mut Window,
        cx: &App,
    ) -> Columns {
        let mut provider = Pixels::ZERO;
        for (text, role) in names {
            provider = provider.max(kit::text_width(
                text,
                *role,
                FontWeight::SEMIBOLD,
                None,
                window,
                cx,
            ));
        }
        let mut amount = Pixels::ZERO;
        for (text, role, is_money) in amounts {
            let (weight, family) = if *is_money {
                (FontWeight::NORMAL, Some(mono.clone()))
            } else {
                (FontWeight::SEMIBOLD, None)
            };
            amount = amount.max(kit::text_width(text, *role, weight, family, window, cx));
        }
        let rem = window.rem_size();
        // The line's side padding (px_4) and its four gaps (gap_3).
        let spacing = gpui_kit::rems(2. * 1. + 4. * 0.75).to_pixels(rem);
        let rest = kit::scaled(USAGE_AT_LEAST + ACTIONS_WIDTH).to_pixels(rem) + spacing;
        Columns {
            provider,
            amount,
            table: table_width(provider, amount, rest),
        }
    }

    /// `child` on a line under a row, from where its bar starts to the
    /// table's end: a state too long for the usage column shows whole.
    fn under_usage(&self, child: impl IntoElement) -> gpui_kit::Div {
        h_flex()
            .px_4()
            .gap_3()
            .child(div().w(self.provider).flex_none())
            .child(div().min_w_0().child(child))
    }

    /// A line of a budgets table: provider, usage, spent, budget and
    /// actions, each in its column.
    fn line(
        &self,
        provider: impl IntoElement,
        usage: impl IntoElement,
        spent: impl IntoElement,
        budget: impl IntoElement,
        actions: impl IntoElement,
    ) -> gpui_kit::Div {
        let amount = |child: AnyElement| {
            div()
                .w(self.amount)
                .flex_none()
                .flex()
                .justify_end()
                .child(child)
        };
        h_flex()
            .px_4()
            .gap_3()
            .items_center()
            .child(div().w(self.provider).flex_none().min_w_0().child(provider))
            .child(
                div()
                    .flex_1()
                    .min_w(kit::scaled(USAGE_AT_LEAST))
                    .child(usage),
            )
            .child(amount(spent.into_any_element()))
            .child(amount(budget.into_any_element()))
            .child(
                div()
                    .w(kit::scaled(ACTIONS_WIDTH))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(actions),
            )
    }
}

/// The narrowest a budgets table goes: its provider column, two amount
/// columns and what does not depend on the words (`rest`).
fn table_width(provider: Pixels, amount: Pixels, rest: Pixels) -> Pixels {
    provider + amount * 2. + rest
}

/// How much of a budget is used: the bar and its share in figures.
fn usage_bar(id: impl Into<ElementId>, percent: u64, tone: Option<Tone>, cx: &App) -> AnyElement {
    h_flex()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_1()
                .child(kit::progress(id, percent.min(100) as f32, tone, cx)),
        )
        .child(
            div()
                .min_w(kit::scaled(40.))
                .flex_none()
                .text_right()
                .text_caption()
                .text_color(look(cx).tokens.text2)
                .font_family(cx.theme().mono_font_family.clone())
                .child(SharedString::from(format!("{percent}%"))),
        )
        .into_any_element()
}

/// The project a key is of, or that it is gone.
fn project_name(bardo: &Bardo, key: &ProjectKeySpend) -> SharedString {
    key.name.clone().map_or_else(
        || tr(bardo, Text::CostsDeletedProjectName),
        SharedString::from,
    )
}

fn section_title(_cx: &App, text: SharedString) -> AnyElement {
    kit::section_heading(text).into_any_element()
}

fn labeled(cx: &App, label: SharedString, field: AnyElement) -> AnyElement {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(label.clone()),
        )
        .child(kit::with_label(label, field))
        .into_any_element()
}

fn spend_line(
    cx: &App,
    name: SharedString,
    detail: Option<SharedString>,
    amount: String,
) -> AnyElement {
    h_flex()
        .gap_3()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    // A long title goes on under itself before it is cut.
                    div().text_body().line_clamp(2).text_ellipsis().child(name),
                )
                .children(detail.map(|detail| {
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(detail)
                })),
        )
        .child(
            div()
                .text_body()
                .font_semibold()
                .child(SharedString::from(amount)),
        )
        .into_any_element()
}

impl Render for CostsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let month = self.month_switch(cx);
        let summary = self.figures(cx);
        let columns = self.columns(window, cx);
        // Both are built, and only the one on screen has a button that leads.
        let budgets = kit::lead::built(self.tab == CostsTab::Budgets, || {
            v_flex()
                .gap_3()
                .child(self.budgets_table(&columns, cx))
                .children(self.project_keys_table(&columns, cx))
                .into_any_element()
        });
        let rates = kit::lead::built(self.tab == CostsTab::Rates, || {
            self.render_rates(cx).into_any_element()
        });
        let aside = self.breakdown(cx);
        let on_pick = cx.listener(|this, index: &usize, _, cx| {
            this.tab = if *index == 0 {
                CostsTab::Budgets
            } else {
                CostsTab::Rates
            };
            cx.notify();
        });
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Costs, cx);
        header
            .help
            .explain(tr(bardo, Text::CostsHint), Some(guide::refs::COSTS_MONTH));
        header.controls = vec![month];
        let mut parts = ScreenParts::new(header);
        parts.summary = summary;
        // Tables under tiles that take the whole width: one edge (#901).
        parts.room = PageRoom::Filled;
        parts.sections = Some(Sections {
            items: vec![
                Section {
                    title: tr(bardo, Text::CostsBudgetsTile),
                    body: budgets,
                },
                Section {
                    title: tr(bardo, Text::RatesTitle),
                    body: rates,
                },
            ],
            selected: match self.tab {
                CostsTab::Budgets => 0,
                CostsTab::Rates => 1,
            },
            on_pick: Rc::new(move |index, window, cx| on_pick(&index, window, cx)),
        });
        parts.notices = self
            .notice
            .map(|notice| kit::said(Tone::Success, notice, bardo, cx).into_any_element())
            .into_iter()
            .chain(
                self.error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
            )
            .collect();
        parts.aside = aside;
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
impl CostsScreen {
    /// The first provider's budget and the first rate being typed, with the
    /// providers not used this month folded.
    pub(crate) fn type_amounts_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view.as_ref().unwrap();
        let (spend, rate) = (view.providers[0].clone(), view.rates[0].clone());
        self.edit_budget(&spend, window, cx);
        self.edit_rate(&rate, window, cx);
        for input in [
            self.budgets.get(&spend.provider).unwrap().input().clone(),
            self.rates.get(&RateKey::of(&rate)).unwrap().input().clone(),
        ] {
            input.update(cx, |input, cx| input.set_value("77", window, cx));
        }
        self.unused_open = false;
        cx.notify();
    }

    pub(crate) fn show_rates_for_tests(&mut self, rates: bool, cx: &mut Context<Self>) {
        self.tab = if rates {
            CostsTab::Rates
        } else {
            CostsTab::Budgets
        };
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{UiStyle, UiTheme, UiThemePreference};
    use gpui_kit::{Modifiers, TestAppContext};

    use super::*;
    use crate::appearance::{self, Choices};
    use crate::headless;

    /// Bardo left open over the turn of a month opens Costs on the new one;
    /// a month picked by hand stays.
    #[gpui_kit::test]
    fn the_screen_follows_the_month_under_way(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let bardo = cx.new(|_| headless::bardo());
        let (screen, cx) = cx.add_window_view(|window, cx| CostsScreen::new(bardo, window, cx));
        screen.update(cx, |screen, cx| {
            let current = screen.bardo.read(cx).current_month();
            let past = current.previous();
            (screen.month, screen.this_month) = (past, past);
            screen.reload(cx);
            assert_eq!(screen.month, current, "the month turned");

            screen.show_month(past, cx);
            screen.reload(cx);
            assert_eq!(screen.month, past, "picked by hand");
        });
    }

    /// The providers of a month with no spending wait behind their line,
    /// one click away; a budget takes its provider out of it.
    #[gpui_kit::test]
    fn with_nothing_spent_the_providers_stay_folded(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let bardo = cx.new(|_| headless::bardo());
        let (screen, cx) = cx.add_window_view(|window, cx| CostsScreen::new(bardo, window, cx));
        cx.simulate_resize(gpui_kit::size(kit::fixed(1260.), kit::fixed(1600.)));
        cx.run_until_parked();
        let claude = "budget-row-0";
        assert_eq!(Provider::Claude as usize, 0);
        assert!(cx.debug_bounds(claude).is_none());

        let fold = cx.debug_bounds("costs-unused").expect("the line");
        cx.simulate_click(fold.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds(claude).is_some());

        cx.simulate_click(fold.center(), Modifiers::default());
        screen.update(cx, |screen, cx| {
            let set = screen.bardo.read(cx).set_budget(Provider::Claude, "10");
            assert!(set.is_ok());
            screen.reload(cx);
        });
        cx.run_until_parked();
        let row = cx.debug_bounds(claude).expect("over the line");
        assert!(row.bottom() <= cx.debug_bounds("costs-unused").unwrap().top());
    }

    /// The budget or the price typed for one row stays while another's
    /// field opens (#1011), and each *Save* saves its own.
    #[gpui_kit::test]
    fn an_amount_typed_is_not_replaced_by_another_rows(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let bardo = cx.new(|_| headless::bardo());
        let (screen, cx) = cx.add_window_view(|window, cx| CostsScreen::new(bardo, window, cx));
        cx.simulate_resize(gpui_kit::size(kit::fixed(1260.), kit::fixed(1600.)));
        let (spends, rates) = screen.read_with(cx, |screen, _| {
            let view = screen.view.as_ref().unwrap();
            let rates = &view.rates;
            (
                [view.providers[0].clone(), view.providers[1].clone()],
                [rates[0].clone(), rates[1].clone()],
            )
        });
        let providers = [spends[0].provider, spends[1].provider];
        let keys = [RateKey::of(&rates[0]), RateKey::of(&rates[1])];
        for (at, amount) in ["8", "5"].into_iter().enumerate() {
            screen.update_in(cx, |screen, window, cx| {
                screen.edit_budget(&spends[at], window, cx)
            });
            screen.update_in(cx, |screen, window, cx| {
                screen.edit_rate(&rates[at], window, cx)
            });
            screen.update_in(cx, |screen, window, cx| {
                let budget = screen.budgets.get(&providers[at]).unwrap().input();
                budget.update(cx, |input, cx| input.set_value(amount, window, cx));
                let price = screen.rates.get(&keys[at]).unwrap().input();
                price.update(cx, |input, cx| input.set_value("77", window, cx));
            });
            cx.run_until_parked();
        }
        screen.read_with(cx, |screen, cx| {
            let budgets = providers.map(|it| screen.budgets.get(&it).unwrap().typed(cx));
            assert_eq!(budgets, ["8", "5"]);
            for key in &keys {
                assert!(screen.rates.get(key).unwrap().is_changed(cx));
            }
            assert!(screen.budgets.leads(&providers[1]));
            assert!(!screen.budgets.leads(&providers[0]));
        });
        // The first saved, the second is still being typed.
        screen.update_in(cx, |screen, window, cx| {
            screen.save_budget(providers[0], cx);
            screen.save_rate(&keys[0], cx);
            screen.edit_rate(&rates[1], window, cx);
        });
        cx.run_until_parked();
        screen.read_with(cx, |screen, cx| {
            let view = screen.view.as_ref().unwrap();
            let budget = |of| {
                (view.providers.iter())
                    .find(|it| it.provider == of)
                    .unwrap()
                    .budget
            };
            assert!(budget(providers[0]).is_some());
            assert!(budget(providers[1]).is_none());
            assert!(screen.budgets.get(&providers[0]).is_none());
            assert_eq!(screen.budgets.get(&providers[1]).unwrap().typed(cx), "5");
            assert!(screen.rates.get(&keys[0]).is_none());
            assert!(screen.rates.get(&keys[1]).is_some());
        });
    }

    /// Two lines, and no more, for a title with room under it.
    #[gpui_kit::test]
    fn a_long_name_takes_a_second_line(cx: &mut TestAppContext) {
        struct Line(&'static str);
        impl Render for Line {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().w(kit::fixed(260.)).child(
                    div()
                        .debug_selector(|| "spend-line".into())
                        .child(spend_line(cx, self.0.into(), None, "$1.00".into())),
                )
            }
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let mut tall = |name| {
            let (_, cx) = cx.add_window_view(move |_, _| Line(name));
            cx.run_until_parked();
            f32::from(cx.debug_bounds("spend-line").unwrap().size.height)
        };
        let one = tall("Apollo");
        let two = tall("O navio que sumiu duas vezes");
        let more = tall(
            "O navio que sumiu duas vezes e voltou sem ninguém a bordo, \
             com a mesa posta e o café ainda quente",
        );
        assert!((two - 2. * one).abs() < 2., "{one} {two}");
        assert_eq!(two, more);
    }
}
