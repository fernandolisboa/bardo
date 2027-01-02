//! What a screen says about money (#462): one line beside each paid
//! action, of one shape everywhere, and the month's budgets once per
//! screen. Nothing here decides what is charged, asked or held: the
//! estimate and the budget rules are in [`crate::costs`].

use bardo_domain::{BudgetLevel, KeyPayer, Money, Provider};

use crate::costs::SpendEstimate;
use crate::{Bardo, Catalog, Text};

/// The amounts a cost line names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostAmount {
    /// No rate covers any model the action calls.
    Unknown,
    /// What the action usually costs.
    About(Money),
    /// The most the action can cost, when what it usually costs is not
    /// known or is the same.
    AtMost(Money),
    /// What it usually costs, then the most it can cost.
    AboutAtMost { usual: Money, most: Money },
}

/// A provider's budget for the month that pressing a paid button passes
/// for the first time: said beside the button, since no line of the
/// screen says it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crossing {
    pub provider: Provider,
    pub paid_by: KeyPayer,
    pub spent: Money,
    pub budget: Money,
}

/// The one line beside a paid action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLine {
    /// What the amount is the cost of; `None` where the line sits in the
    /// button's own row and the button says it.
    pub label: Option<Text>,
    pub amount: CostAmount,
    /// Some call has no rate, so the amount leaves it out.
    pub unpriced: bool,
    /// Pressing asks before anything starts.
    pub asks: bool,
    /// The budgets pressing passes for the first time.
    pub crossings: Vec<Crossing>,
}

/// A cost line in the parts a paid button shows it in (#875): the amount
/// that goes into the button's label, and what stands beside the button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostParts {
    /// What the step usually costs, or the most when that is all Bardo
    /// knows; `None` when no rate covers it.
    pub amount: Option<String>,
    /// The amount in fewer letters ("~$1.40"), for a bar that has no room
    /// for the words; `None` when it has no shorter form.
    pub brief: Option<String>,
    /// The ceiling, what no rate covers and that pressing asks, in that
    /// order.
    pub rest: Vec<String>,
}

impl CostLine {
    /// The same line without a label.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.label = None;
        self
    }

    /// Whether the line itself says that pressing asks: a crossing says
    /// so in its own sentence.
    pub fn says_it_asks(&self) -> bool {
        self.asks && self.crossings.is_empty()
    }
}

impl SpendEstimate {
    /// The cost line of an action whose estimate is what it usually
    /// costs, or *up to* it when a part of it is the most it may cost.
    /// Nothing when the action calls nobody.
    pub fn cost_line(&self, label: Text) -> Option<CostLine> {
        let total = self.total();
        self.line(
            label,
            match self.at_most() {
                true => CostAmount::AtMost(total),
                false => CostAmount::About(total),
            },
        )
    }

    /// The cost line of an action whose estimate is the most it can cost
    /// (every pass, search and page at its limit), with what such a run
    /// usually costs when Bardo knows it.
    pub fn ceiling_line(&self, label: Text, usual: Option<Money>) -> Option<CostLine> {
        let most = self.total();
        self.line(
            label,
            match usual.filter(|usual| *usual < most) {
                Some(usual) => CostAmount::AboutAtMost { usual, most },
                None => CostAmount::AtMost(most),
            },
        )
    }

    fn line(&self, label: Text, amount: CostAmount) -> Option<CostLine> {
        if self.providers.is_empty() {
            return None;
        }
        let unknown = self.providers.iter().all(|p| p.amount.is_none());
        Some(CostLine {
            label: Some(label),
            amount: if unknown { CostAmount::Unknown } else { amount },
            unpriced: !unknown && self.is_partial(),
            asks: self.asks(),
            crossings: self.crossings(),
        })
    }

    /// The budgets this action passes for the first time. A budget
    /// already reached is not here: the screen says it once, for every
    /// action. (The video's cap is checked when the button is pressed;
    /// a video over it says so in its header.)
    pub fn crossings(&self) -> Vec<Crossing> {
        self.over_budget()
            .filter_map(|provider| {
                let budget = provider.budget?;
                (provider.spent < budget).then_some(Crossing {
                    provider: provider.provider,
                    paid_by: provider.paid_by,
                    spent: provider.spent,
                    budget,
                })
            })
            .collect()
    }
}

/// Where a provider's budget for the month stands. The ones past 80% or
/// reached are what a screen says once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetStanding {
    pub provider: Provider,
    /// Whose key pays, so whose budget this is: the app's or a project's
    /// own (#343).
    pub paid_by: KeyPayer,
    pub spent: Money,
    pub budget: Money,
    pub level: BudgetLevel,
    /// What was spent of the budget, in whole percent.
    pub percent: u64,
}

impl Catalog {
    /// The provider's name, said as the project's own key when that is
    /// what pays: its budget is the project's, not the app's (#343).
    pub fn paying_provider(&self, provider: Provider, paid_by: KeyPayer) -> String {
        let name = self.get(Text::ProviderName(provider));
        match paid_by {
            KeyPayer::App => name.into_owned(),
            KeyPayer::Project(_) => {
                self.format(Text::EstimateProviderOwnKey, &[("provider", &name)])
            }
        }
    }

    /// A cost line as text: the usual cost first, the ceiling after it.
    pub fn cost_line(&self, line: &CostLine) -> String {
        let cost = match line.amount {
            // The sentence names the cost itself.
            CostAmount::Unknown => {
                let unknown = self.get(Text::EstimateUnknown).into_owned();
                return self.asking(line, unknown);
            }
            CostAmount::About(amount) => self.about(amount),
            CostAmount::AtMost(most) => self.up_to(most),
            CostAmount::AboutAtMost { most, .. } if rounds_to_nothing(most) => self.money(most),
            CostAmount::AboutAtMost { usual, most } => self.format(
                Text::EstimateAboutMost,
                &[("amount", &self.money(usual)), ("most", &self.money(most))],
            ),
        };
        let mut text = match line.label {
            Some(label) => self.format(
                Text::EstimateLabeled,
                &[("label", &self.get(label)), ("cost", &cost)],
            ),
            None => cost,
        };
        if line.unpriced {
            text = self.format(Text::EstimateUnpriced, &[("line", &text)]);
        }
        self.asking(line, text)
    }

    /// A cost line as a paid button shows it (#875).
    pub fn cost_parts(&self, line: &CostLine) -> CostParts {
        let mut rest = Vec::new();
        let amount = match line.amount {
            CostAmount::Unknown => {
                rest.push(self.get(Text::EstimateUnpricedAll).into_owned());
                None
            }
            CostAmount::About(amount) => Some(self.about(amount)),
            CostAmount::AtMost(most) => Some(self.up_to(most)),
            CostAmount::AboutAtMost { usual, most } => {
                if !rounds_to_nothing(most) {
                    rest.push(self.format(Text::EstimateCeiling, &[("most", &self.money(most))]));
                }
                Some(self.about(usual))
            }
        };
        if line.unpriced {
            rest.push(self.get(Text::EstimateUnpricedRest).into_owned());
        }
        if line.says_it_asks() {
            rest.push(self.get(Text::EstimateAsksFirst).into_owned());
        }
        let brief = match line.amount {
            CostAmount::About(usual) | CostAmount::AboutAtMost { usual, .. }
                if !rounds_to_nothing(usual) =>
            {
                Some(self.format(Text::EstimateAboutBrief, &[("amount", &self.money(usual))]))
            }
            _ => None,
        };
        CostParts {
            amount,
            brief,
            rest,
        }
    }

    /// "about $1.40"; one that rounds to nothing reads "under $0.01", which
    /// says it is no exact amount already.
    fn about(&self, amount: Money) -> String {
        let money = self.money(amount);
        if rounds_to_nothing(amount) {
            return money;
        }
        self.format(Text::EstimateAbout, &[("amount", &money)])
    }

    /// "up to $1.40"; one that rounds to nothing reads "under $0.01", which
    /// says it is the most already.
    fn up_to(&self, most: Money) -> String {
        let money = self.money(most);
        if rounds_to_nothing(most) {
            return money;
        }
        self.format(Text::EstimateMost, &[("most", &money)])
    }

    fn asking(&self, line: &CostLine, text: String) -> String {
        if line.says_it_asks() {
            self.format(Text::EstimateAsks, &[("line", &text)])
        } else {
            text
        }
    }

    /// The budget pressing passes for the first time, and that it asks.
    pub fn crossing(&self, crossing: &Crossing) -> String {
        self.format(
            Text::BudgetCrossing,
            &[
                (
                    "provider",
                    &self.paying_provider(crossing.provider, crossing.paid_by),
                ),
                ("spent", &self.money(crossing.spent)),
                ("budget", &self.limit(crossing.budget)),
            ],
        )
    }

    /// The budgets past 80% or reached in one line, as the screen says
    /// once; nothing without any.
    pub fn budget_alerts(&self, alerts: &[BudgetStanding]) -> Option<String> {
        if alerts.is_empty() {
            return None;
        }
        let budgets: Vec<String> = alerts
            .iter()
            .map(|alert| self.budget_alert(alert))
            .collect();
        Some(self.format(Text::BudgetNotice, &[("budgets", &budgets.join(" · "))]))
    }

    /// One budget past 80% or reached.
    pub fn budget_alert(&self, alert: &BudgetStanding) -> String {
        let provider = self.paying_provider(alert.provider, alert.paid_by);
        let (spent, budget) = (self.money(alert.spent), self.limit(alert.budget));
        let percent = alert.percent.to_string();
        self.format(
            match alert.level {
                BudgetLevel::Reached => Text::BudgetNoticeOver,
                _ => Text::BudgetNoticeNear,
            },
            &[
                ("provider", &provider),
                ("spent", &spent),
                ("budget", &budget),
                ("percent", &percent),
            ],
        )
    }
}

/// Less than half a cent, which reads "under $0.01".
fn rounds_to_nothing(amount: Money) -> bool {
    !amount.is_zero() && amount < Money::from_micros(5_000)
}

impl Bardo {
    /// "about $1.40", or "up to" it for the most a step may cost (#494).
    pub fn amount_text(&self, amount: Money, at_most: bool) -> String {
        match at_most {
            true => self.catalog.up_to(amount),
            false => self.catalog.about(amount),
        }
    }

    /// The budget a job would reach, as one line of the question before it.
    pub fn budget_reached_text(&self, provider: &crate::ProviderEstimate) -> String {
        let amount = provider.amount.unwrap_or_default();
        self.text_with(
            Text::BudgetReachedLine,
            &[
                (
                    "provider",
                    &self.paying_provider(provider.provider, provider.paid_by),
                ),
                ("spent", &self.money(provider.spent)),
                ("budget", &self.limit(provider.budget.unwrap_or_default())),
                ("amount", &self.amount_text(amount, provider.at_most)),
            ],
        )
    }

    /// The video's cap, when the job would pass it, as one line.
    pub fn cap_reached_text(&self, estimate: &SpendEstimate) -> Option<String> {
        estimate.cap.map(|cap| {
            let line = if cap.step.is_zero() {
                // No call of it has a known price: no amount to say.
                Text::CapReachedUnknownLine
            } else if cap.one_of_several {
                Text::CapReachedBatchLine
            } else {
                Text::CapReachedLine
            };
            let left = match (cap.rest.is_zero(), cap.one_of_several) {
                (true, _) => Text::CapReachedRestNone,
                (false, true) => Text::CapReachedRestBatch,
                (false, false) => Text::CapReachedRest,
            };
            let line = self.text_with(
                line,
                &[
                    ("spent", &self.money(cap.spent)),
                    ("cap", &self.limit(cap.cap)),
                    ("amount", &self.amount_text(cap.step, estimate.at_most())),
                ],
            );
            let left = self.text_with(left, &[("rest", &self.money(cap.rest))]);
            format!("{line} {left}")
        })
    }

    /// A cost line in the interface language.
    pub fn cost_line_text(&self, line: &CostLine) -> String {
        self.catalog.cost_line(line)
    }

    /// A cost line as a paid button shows it, in the interface language.
    pub fn cost_parts(&self, line: &CostLine) -> CostParts {
        self.catalog.cost_parts(line)
    }

    /// A crossing in the interface language.
    pub fn crossing_text(&self, crossing: &Crossing) -> String {
        self.catalog.crossing(crossing)
    }

    /// A provider's name, said as the project's own key when that pays.
    pub fn paying_provider(&self, provider: Provider, paid_by: KeyPayer) -> String {
        self.catalog.paying_provider(provider, paid_by)
    }

    /// The budget alerts in one line of the interface language.
    pub fn budget_alerts_text(&self, alerts: &[BudgetStanding]) -> Option<String> {
        self.catalog.budget_alerts(alerts)
    }

    /// The same in the few words of the attention line (#899): the one
    /// budget by its provider, or how many there are.
    pub fn budget_alerts_short(&self, alerts: &[BudgetStanding]) -> Option<String> {
        Some(match alerts {
            [] => return None,
            [alert] => self.text_with(
                match alert.level {
                    BudgetLevel::Reached => Text::AttentionBudgetReached,
                    _ => Text::AttentionBudgetNear,
                },
                &[
                    (
                        "provider",
                        &self.catalog.paying_provider(alert.provider, alert.paid_by),
                    ),
                    ("percent", &alert.percent.to_string()),
                ],
            ),
            several => self.text_with(Text::AttentionBudgets, &[("n", &several.len().to_string())]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::costs::ProviderEstimate;
    use bardo_domain::UiLanguage;

    #[test]
    fn an_amount_under_a_cent_is_not_about_it() {
        let english = Catalog::load(UiLanguage::EnUs);
        assert_eq!(english.about(cents(3)), "about $0.03");
        assert_eq!(english.about(Money::from_micros(1_333)), "under $0.01");
    }

    #[test]
    fn an_amount_under_a_cent_is_not_up_to_it() {
        let english = Catalog::load(UiLanguage::EnUs);
        assert_eq!(english.up_to(cents(3)), "up to $0.03");
        assert_eq!(english.up_to(Money::from_micros(1_333)), "under $0.01");
    }

    fn cents(cents: u64) -> Money {
        Money::from_cents(cents)
    }

    fn claude(amount: Option<u64>, spent: u64, budget: Option<u64>) -> ProviderEstimate {
        let budget = budget.map(cents);
        let level = budget.map(|monthly| {
            bardo_domain::Budget {
                provider: Provider::Claude,
                monthly,
            }
            .level(cents(spent), amount.map(cents).unwrap_or_default())
        });
        ProviderEstimate {
            provider: Provider::Claude,
            amount: amount.map(cents),
            spent: cents(spent),
            budget,
            level,
            paid_by: KeyPayer::App,
            at_most: false,
        }
    }

    fn estimate(providers: Vec<ProviderEstimate>) -> SpendEstimate {
        SpendEstimate {
            providers,
            cap: None,
            unpriced: Vec::new(),
        }
    }

    fn en(line: &CostLine) -> String {
        Catalog::load(UiLanguage::EnUs).cost_line(line)
    }

    #[test]
    fn a_cost_line_says_the_usual_cost_first_and_the_ceiling_after_it() {
        let run = estimate(vec![claude(Some(741), 0, None)]);
        let line = run
            .ceiling_line(Text::EstimateCost, Some(cents(163)))
            .unwrap();
        assert_eq!(en(&line), "Estimated cost: about $1.63, at most $7.41");
        assert_eq!(en(&line.clone().bare()), "about $1.63, at most $7.41");
        let pt = Catalog::load(UiLanguage::PtBr).cost_line(&line);
        assert_eq!(
            pt,
            "Custo estimado: cerca de US$\u{a0}1,63, no máximo US$\u{a0}7,41"
        );

        // Without a usual cost, or with one that is no lower, the ceiling
        // stands alone; an estimate that is the usual cost stands alone.
        for usual in [None, Some(cents(741)), Some(cents(900))] {
            let line = run.ceiling_line(Text::EstimateCost, usual).unwrap();
            assert_eq!(en(&line), "Estimated cost: up to $7.41", "{usual:?}");
        }
        let line = run.cost_line(Text::EstimateCost).unwrap();
        assert_eq!(en(&line), "Estimated cost: about $7.41");
        assert!(!line.asks);

        // An action that calls nobody has no line.
        assert_eq!(estimate(Vec::new()).cost_line(Text::EstimateCost), None);
    }

    #[test]
    fn a_paid_button_takes_the_amount_and_the_rest_stands_beside_it() {
        let parts = |line: Option<CostLine>, language| {
            let parts = Catalog::load(language).cost_parts(&line.unwrap());
            (parts.amount.unwrap_or_default(), parts.rest.join(" · "))
        };
        let run = estimate(vec![claude(Some(741), 0, None)]);
        let en = UiLanguage::EnUs;
        assert_eq!(
            parts(run.cost_line(Text::EstimateCost), en),
            ("about $7.41".to_owned(), String::new())
        );
        assert_eq!(
            parts(run.ceiling_line(Text::EstimateCost, None), en),
            ("up to $7.41".to_owned(), String::new())
        );
        // "under" is a ceiling already.
        let small = estimate(vec![claude(Some(0), 0, None)]);
        let mut small = small.ceiling_line(Text::EstimateCost, None).unwrap();
        small.amount = CostAmount::AtMost(Money::from_micros(900));
        assert_eq!(parts(Some(small.clone()), en).0, "under $0.01");
        assert_eq!(
            parts(Some(small), UiLanguage::PtBr).0,
            "menos de US$\u{a0}0,01"
        );
        let both = run.ceiling_line(Text::EstimateCost, Some(cents(163)));
        assert_eq!(
            parts(both.clone(), en),
            ("about $1.63".to_owned(), "at most $7.41".to_owned())
        );
        assert_eq!(
            parts(both, UiLanguage::PtBr),
            (
                "cerca de US$\u{a0}1,63".to_owned(),
                "no máximo US$\u{a0}7,41".to_owned()
            )
        );
        // In fewer letters for a bar, where it has them.
        let brief = |line: Option<CostLine>| {
            let catalog = Catalog::load(UiLanguage::PtBr);
            catalog.cost_parts(&line.unwrap()).brief
        };
        assert_eq!(
            brief(run.cost_line(Text::EstimateCost)).as_deref(),
            Some("~US$\u{a0}7,41")
        );
        assert_eq!(brief(run.ceiling_line(Text::EstimateCost, None)), None);
        // A part no rate covers, and one with no rate at all: both ask.
        let mut partial = estimate(vec![claude(Some(12), 0, None), claude(None, 0, None)]);
        partial.providers[1].provider = Provider::Gemini;
        assert_eq!(
            parts(partial.cost_line(Text::EstimateCost), en),
            (
                "about $0.12".to_owned(),
                "plus calls without a rate · asks first".to_owned()
            )
        );
        let unknown = estimate(vec![claude(None, 0, None)]);
        assert_eq!(
            parts(unknown.cost_line(Text::EstimateCost), en),
            (
                String::new(),
                "price unknown: no rate covers this model · asks first".to_owned()
            )
        );
    }

    #[test]
    fn a_cost_line_says_what_no_rate_covers() {
        let mut partial = estimate(vec![claude(Some(12), 0, None), claude(None, 0, None)]);
        partial.providers[1].provider = Provider::Gemini;
        let line = partial.cost_line(Text::EstimateCost).unwrap();
        assert!(line.unpriced && line.asks);
        assert_eq!(
            en(&line),
            "Estimated cost: about $0.12, plus calls without a rate · asks first"
        );
        let unknown = estimate(vec![claude(None, 0, None)]);
        let line = unknown.cost_line(Text::EstimateCost).unwrap();
        assert_eq!(line.amount, CostAmount::Unknown);
        assert!(
            en(&line).starts_with("Estimated cost unknown"),
            "{}",
            en(&line)
        );
        assert!(en(&line).ends_with("· asks first"), "{}", en(&line));
    }

    #[test]
    fn an_action_that_passes_a_budget_says_so_beside_its_button() {
        // $7.90 of $8.00 spent, and this costs $0.21: pressing asks.
        let crossing = estimate(vec![claude(Some(21), 790, Some(800))]);
        let line = crossing.cost_line(Text::EstimateCost).unwrap();
        assert!(line.asks);
        assert_eq!(
            line.crossings,
            [Crossing {
                provider: Provider::Claude,
                paid_by: KeyPayer::App,
                spent: cents(790),
                budget: cents(800),
            }]
        );
        // The crossing's own sentence says that pressing asks.
        assert_eq!(en(&line), "Estimated cost: about $0.21");
        let catalog = Catalog::load(UiLanguage::EnUs);
        assert_eq!(
            catalog.crossing(&line.crossings[0]),
            "This takes Claude past its $8.00 budget ($7.90 spent this month): \
             pressing asks first."
        );

        // Past 80% and not to 100%: the screen says it once, the action
        // says nothing more.
        let near = estimate(vec![claude(Some(21), 655, Some(800))]);
        let line = near.cost_line(Text::EstimateCost).unwrap();
        assert_eq!(near.level(), BudgetLevel::Warning);
        assert!(!line.asks && line.crossings.is_empty());
        assert_eq!(en(&line), "Estimated cost: about $0.21");

        // Already reached: the screen says it once; every action still
        // says that pressing asks, in its one line.
        for spent in [800, 950] {
            let over = estimate(vec![claude(Some(21), spent, Some(800))]);
            let line = over.cost_line(Text::EstimateCost).unwrap();
            assert!(line.asks && line.crossings.is_empty(), "{spent}");
            assert_eq!(en(&line), "Estimated cost: about $0.21 · asks first");
        }
        // A budget of zero always asks, and nothing crosses it.
        let zero = estimate(vec![claude(Some(21), 0, Some(0))]);
        assert!(zero.crossings().is_empty());
        assert!(zero.cost_line(Text::EstimateCost).unwrap().says_it_asks());
    }

    #[test]
    fn a_budget_alert_names_the_provider_and_whose_key_pays() {
        let catalog = Catalog::load(UiLanguage::EnUs);
        let mut alert = BudgetStanding {
            provider: Provider::Claude,
            paid_by: KeyPayer::App,
            spent: cents(655),
            budget: cents(800),
            level: BudgetLevel::Warning,
            percent: 81,
        };
        let near = alert;
        assert_eq!(
            catalog.budget_alerts(&[near]).unwrap(),
            "This month's budgets: Claude $6.55 of $8.00 (81%)"
        );
        alert.level = BudgetLevel::Reached;
        alert.paid_by = KeyPayer::Project(bardo_domain::ProjectId::new());
        // One line however many budgets it names.
        assert_eq!(
            catalog.budget_alerts(&[alert, near]).unwrap(),
            "This month's budgets: Claude (this project's key) $6.55 of $8.00 \
             (reached: every paid step with this provider asks first) · Claude $6.55 of $8.00 (81%)"
        );
        assert_eq!(catalog.budget_alerts(&[]), None);
    }
}
