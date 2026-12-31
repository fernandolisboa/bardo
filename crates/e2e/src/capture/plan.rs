//! `e2e/qa/capture.toml`: what the capture run does, step by step, and the
//! most each step may cost. What a run starts with is decided here, before
//! any key is read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context as _, ensure};
use bardo_replay::{Address, Allowance, Sent};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The most one run may cost, whatever its steps say.
    pub ceiling_usd: f64,
    /// Requests that are neither `GET`, `PUT` nor `DELETE` and cost
    /// nothing.
    pub free: Vec<Address>,
    /// The page of each account's prices, read again before a run.
    pub price_page: Vec<PricePage>,
    pub step: Vec<Step>,
    /// Capture rows and live-judgment checks this run does not do.
    #[serde(default)]
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PricePage {
    pub account: String,
    pub page: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    /// Whose credit it spends; `free` for none.
    pub account: String,
    /// The driver that makes its calls (`drivers::find`).
    pub run: String,
    pub what: String,
    /// The cassettes it records.
    #[serde(default)]
    pub records: Vec<String>,
    /// The checks its evidence is for.
    #[serde(default)]
    pub checks: Vec<String>,
    /// The start of the `what` of each capture row it does
    /// (`e2e/qa/slices`, `providers-after-audit.toml`), as `file: start`.
    #[serde(default)]
    pub covers: Vec<String>,
    /// Steps whose files it uses.
    #[serde(default)]
    pub needs: Vec<String>,
    /// The most it may cost: booked whole when its first paid request
    /// leaves.
    #[serde(default)]
    pub most_usd: f64,
    #[serde(default)]
    pub paid: Vec<Allowance>,
    /// Cassettes that answer a rehearsal beside those it records.
    #[serde(default)]
    pub rehearse: Vec<String>,
    /// Longest it may take; 20 minutes when absent.
    #[serde(default)]
    pub minutes: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// Capture rows, as a step's `covers` names them.
    #[serde(default)]
    pub covers: Vec<String>,
    /// Live-judgment checks no step gives evidence for.
    #[serde(default)]
    pub checks: Vec<String>,
    pub why: String,
}

/// What earlier runs' ledgers say was paid for: a step's name, once per
/// run it paid in.
#[derive(Debug, Clone, Default)]
pub struct Earlier {
    pub paid_steps: BTreeMap<String, u32>,
}

impl Earlier {
    /// Reads every `*.jsonl` of `folder`. A line that cannot be read is an
    /// error: money may be behind it.
    pub fn read(folder: &Path) -> anyhow::Result<Self> {
        let mut earlier = Self::default();
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .with_context(|| format!("reading {}", folder.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<_, _>>()?;
        files.sort();
        for file in files {
            if file.extension().is_none_or(|kind| kind != "jsonl") {
                continue;
            }
            let steps: BTreeSet<String> = std::fs::read_to_string(&file)?
                .lines()
                .map(|line| serde_json::from_str::<Sent>(line).map(|sent| sent.step))
                .collect::<Result<_, _>>()
                .with_context(|| format!("{} is damaged", file.display()))?;
            for step in steps {
                *earlier.paid_steps.entry(step).or_default() += 1;
            }
        }
        Ok(earlier)
    }
}

/// What the person who starts a run asks for.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    /// Only these steps; every one when empty.
    pub only: Vec<String>,
    /// Steps to pay for once more although an earlier run did.
    pub again: Vec<String>,
    /// Never above the plan's own.
    pub ceiling_usd: Option<f64>,
}

/// The steps a run makes, and why the others stay out.
#[derive(Debug)]
pub struct Chosen {
    pub steps: Vec<Step>,
    pub skipped: Vec<(String, String)>,
    /// What earlier runs may have cost.
    pub booked_usd: f64,
    /// The most this one may.
    pub most_usd: f64,
    pub ceiling_usd: f64,
}

impl Step {
    /// Whether it may pay `host` for something.
    pub fn asks(&self, host: &str) -> bool {
        self.paid.iter().any(|one| {
            let there = one.at.0.split_once(' ').map_or("", |(_, there)| there);
            there.split('/').next() == Some(host)
        })
    }
}

impl Plan {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let file = root.join("e2e/qa/capture.toml");
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let plan: Self =
            toml::from_str(&text).with_context(|| format!("reading {}", file.display()))?;
        let problems = plan.problems();
        ensure!(problems.is_empty(), "{}", problems.join("\n"));
        Ok(plan)
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut known = BTreeSet::new();
        for step in &self.step {
            let id = &step.id;
            for need in &step.needs {
                if !known.contains(need.as_str()) {
                    problems.push(format!("{id} needs {need}, which does not come before it"));
                }
            }
            if !known.insert(id.as_str()) {
                problems.push(format!("two steps are called {id}"));
            }
            let money = step.most_usd.is_finite() && step.most_usd >= 0.0;
            if !money || (step.account == "free") != (step.most_usd == 0.0) {
                problems.push(format!(
                    "{id}: a paid step says its most, a free one costs 0"
                ));
            }
            if (step.account == "free") != step.paid.is_empty() {
                problems.push(format!("{id}: a paid step names its paid requests"));
            }
            if step.paid.iter().any(|one| one.most == 0) {
                problems.push(format!("{id}: a paid request may leave at least once"));
            }
        }
        problems
    }

    pub fn step(&self, id: &str) -> Option<&Step> {
        self.step.iter().find(|step| step.id == id)
    }

    /// Which steps run. Refuses, before anything is paid, a run that could
    /// go past the ceiling together with what earlier ones may have cost.
    pub fn choose(
        &self,
        wanted: &Wanted,
        earlier: &Earlier,
        captured: &BTreeSet<String>,
    ) -> anyhow::Result<Chosen> {
        for id in wanted.only.iter().chain(&wanted.again) {
            ensure!(self.step(id).is_some(), "{id} is not a step of the plan");
        }
        for id in &wanted.again {
            ensure!(
                wanted.only.is_empty() || wanted.only.contains(id),
                "{id} is to be made again, and is not among the steps asked for"
            );
        }
        let ceiling_usd = wanted.ceiling_usd.unwrap_or(self.ceiling_usd);
        ensure!(
            ceiling_usd.is_finite() && ceiling_usd >= 0.0 && ceiling_usd <= self.ceiling_usd,
            "a run's ceiling is between 0 and the plan's US$ {:.2}",
            self.ceiling_usd
        );
        let mut steps = Vec::new();
        let mut skipped = Vec::new();
        for step in &self.step {
            let id = &step.id;
            let paid = step.account != "free";
            let why = if !wanted.only.is_empty() && !wanted.only.contains(id) {
                Some("not asked for")
            } else if wanted.again.contains(id) || !paid {
                None
            } else if earlier.paid_steps.contains_key(id) {
                Some("an earlier run paid for it")
            } else if !step.records.is_empty()
                && step.checks.is_empty()
                && step.records.iter().all(|one| captured.contains(one))
            {
                Some("its answers are captured already")
            } else {
                None
            };
            match why {
                Some(why) => skipped.push((id.clone(), why.to_owned())),
                None => steps.push(step.clone()),
            }
        }
        // A step an earlier run paid for that has since left the plan is
        // booked at the most any step costs.
        let dearest = self.step.iter().map(|s| s.most_usd).fold(0.0, f64::max);
        let booked_usd: f64 = earlier
            .paid_steps
            .iter()
            .map(|(id, times)| {
                let most = self.step(id).map_or(dearest, |step| step.most_usd);
                most * f64::from(*times)
            })
            .sum();
        let most_usd: f64 = steps.iter().map(|step| step.most_usd).sum();
        ensure!(
            booked_usd + most_usd <= ceiling_usd + 1e-6,
            "these steps may cost up to US$ {most_usd:.2} and earlier runs may have cost US$ \
             {booked_usd:.2}: together more than the US$ {ceiling_usd:.2} allowed. Ask for fewer \
             steps."
        );
        Ok(Chosen {
            steps,
            skipped,
            booked_usd,
            most_usd,
            ceiling_usd,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        toml::from_str(
            r#"
            ceiling_usd = 10.0
            free = []
            price_page = []
            [[step]]
            id = "look"
            account = "free"
            run = "x"
            what = "x"
            [[step]]
            id = "clip"
            account = "kling"
            run = "x"
            what = "x"
            records = ["kling-clip"]
            most_usd = 4.0
            paid = [{ at = "POST a/b", most = 1 }]
            [[step]]
            id = "music"
            account = "elevenlabs"
            run = "x"
            what = "x"
            most_usd = 5.0
            paid = [{ at = "POST a/c", most = 1 }]
            "#,
        )
        .unwrap()
    }

    fn ids(chosen: &Chosen) -> Vec<&str> {
        chosen.steps.iter().map(|step| step.id.as_str()).collect()
    }

    fn paid(id: &str, times: u32) -> Earlier {
        Earlier {
            paid_steps: [(id.to_owned(), times)].into(),
        }
    }

    #[test]
    fn a_step_paid_before_is_not_paid_again_unasked() {
        let plan = plan();
        let none = BTreeSet::new();
        let all = plan
            .choose(&Wanted::default(), &Earlier::default(), &none)
            .unwrap();
        assert_eq!(ids(&all), ["look", "clip", "music"]);
        assert_eq!(all.most_usd, 9.0);
        let rest = plan
            .choose(&Wanted::default(), &paid("clip", 1), &none)
            .unwrap();
        assert_eq!(ids(&rest), ["look", "music"]);
        assert_eq!(rest.booked_usd, 4.0);
        let again = Wanted {
            only: vec!["clip".into()],
            again: vec!["clip".into()],
            ..Wanted::default()
        };
        let chosen = plan.choose(&again, &paid("clip", 1), &none).unwrap();
        assert_eq!(ids(&chosen), ["clip"]);
        // Paid twice already: a third time passes the ceiling.
        let error = plan.choose(&again, &paid("clip", 2), &none).unwrap_err();
        assert!(error.to_string().contains("more than"), "{error}");
    }

    #[test]
    fn a_captured_answer_is_not_paid_for() {
        let captured = BTreeSet::from(["kling-clip".to_owned()]);
        let chosen = plan()
            .choose(&Wanted::default(), &Earlier::default(), &captured)
            .unwrap();
        assert_eq!(ids(&chosen), ["look", "music"]);
    }

    #[test]
    fn nothing_starts_past_the_ceiling_or_with_an_unknown_step() {
        let choose = |wanted: Wanted| {
            plan()
                .choose(&wanted, &Earlier::default(), &BTreeSet::new())
                .unwrap_err()
                .to_string()
        };
        let low = choose(Wanted {
            ceiling_usd: Some(8.0),
            ..Wanted::default()
        });
        assert!(low.contains("more than"), "{low}");
        for wrong in [11.0, f64::NAN, -1.0] {
            let error = choose(Wanted {
                ceiling_usd: Some(wrong),
                ..Wanted::default()
            });
            assert!(error.contains("ceiling"), "{error}");
        }
        let unknown = choose(Wanted {
            only: vec!["clips".into()],
            ..Wanted::default()
        });
        assert!(unknown.contains("not a step"), "{unknown}");
    }

    #[test]
    fn a_paid_step_removed_from_the_plan_still_counts() {
        let chosen = plan()
            .choose(
                &Wanted {
                    only: vec!["look".into()],
                    ..Wanted::default()
                },
                &paid("gone", 1),
                &BTreeSet::new(),
            )
            .unwrap();
        assert_eq!(chosen.booked_usd, 5.0);
    }

    #[test]
    fn a_damaged_ledger_stops_the_run() {
        let folder = tempfile::tempdir().unwrap();
        let line = r#"{"step":"clip","at":"POST a/b","nth":1}"#;
        std::fs::write(folder.path().join("1.jsonl"), format!("{line}\n{line}\n")).unwrap();
        let read = Earlier::read(folder.path()).unwrap();
        assert_eq!(read.paid_steps, [("clip".to_owned(), 1)].into());
        std::fs::write(folder.path().join("2.jsonl"), "{\"step\":").unwrap();
        assert!(Earlier::read(folder.path()).is_err());
    }
}
