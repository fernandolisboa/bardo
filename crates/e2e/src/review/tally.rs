//! Closes checks: two passes do, a fail asks for a third reviewer, two fails
//! are a bug, and what nobody can tell goes back to its journey.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use super::answers::{self, Judged};
use super::{Key, KeyItem, VERDICTS, read_json};
use crate::journeys::report::{Report, Verdict};

#[derive(Debug, Serialize)]
pub struct Tally {
    pub checks: Vec<Tallied>,
}

#[derive(Debug, Serialize)]
pub struct Tallied {
    #[serde(flatten)]
    pub key: KeyItem,
    pub outcome: Outcome,
    /// The worst the harness read in any run; none without `verdicts.json`.
    pub harness: Option<Verdict>,
    /// The harness and the reviewers disagree: a weak journey or a weak
    /// reviewer, to be looked at before the check closes.
    pub differs: bool,
    /// How many batches it was dealt in.
    #[serde(skip)]
    pub batches: usize,
    pub said: Vec<Said>,
    /// The looks with no evidence of it: a pass in the others closes nothing.
    pub missing: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Said {
    /// `03-a`, and the item in it.
    pub by: String,
    pub item: usize,
    pub model: String,
    pub verdict: Judged,
    pub why: String,
    /// The look's folder in the evidence, for a fail that names one.
    pub look: Option<String>,
    pub also: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Pass,
    Bug,
    BackToItsJourney,
    ThirdReviewer,
    /// Fewer than two reviewers answered.
    Waiting,
}

/// What a check's verdicts come to.
pub fn outcome(verdicts: &[Judged]) -> Outcome {
    let count = |wanted| verdicts.iter().filter(|one| **one == wanted).count();
    let (pass, fail) = (count(Judged::Pass), count(Judged::Fail));
    match verdicts.len() {
        0 | 1 => Outcome::Waiting,
        _ if fail >= 2 => Outcome::Bug,
        2 if fail == 1 => Outcome::ThirdReviewer,
        _ if pass >= 2 => Outcome::Pass,
        _ => Outcome::BackToItsJourney,
    }
}

pub fn tally(out: &Path) -> anyhow::Result<Tally> {
    let key = Key::read(out)?;
    let answers = answers::read(out, &key)?;
    let harness = harness(out)?;
    let mut said: BTreeMap<&KeyItem, (usize, Vec<Said>)> = BTreeMap::new();
    for (batch, items) in &key.batches {
        for (at, item) in items.iter().enumerate() {
            let (batches, all) = said.entry(item).or_default();
            *batches += 1;
            for reviewer in answers.iter().filter(|one| one.batch == *batch) {
                for answer in reviewer.verdicts.iter().filter(|one| one.item == at + 1) {
                    let letter = answer.look.as_deref().and_then(|look| look.bytes().next());
                    let place = letter.map(|letter| usize::from(letter.wrapping_sub(b'a')));
                    all.push(Said {
                        by: format!("{batch}-{}", reviewer.reviewer),
                        item: answer.item,
                        model: reviewer.model.clone(),
                        verdict: answer.verdict,
                        why: answer.why.clone(),
                        look: place.and_then(|at| item.looks.get(at)).cloned(),
                        also: answer.also.clone(),
                    });
                }
            }
        }
    }
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for one in &key.missing {
        let looks = missing.entry(one.check.clone()).or_default();
        looks.push(one.look.clone());
    }
    let checks = said.into_iter().map(|(item, (batches, said))| {
        let verdicts: Vec<Judged> = said.iter().map(|one| one.verdict).collect();
        let missing = missing.remove(&item.check).unwrap_or_default();
        let outcome = match outcome(&verdicts) {
            Outcome::Pass if !missing.is_empty() => Outcome::BackToItsJourney,
            outcome => outcome,
        };
        let harness = harness.get(&item.check).copied();
        Tallied {
            key: item.clone(),
            outcome,
            harness,
            differs: matches!(
                (harness, outcome),
                (Some(Verdict::Broke | Verdict::NotReached), Outcome::Pass)
                    | (Some(Verdict::Held), Outcome::Bug)
            ),
            batches,
            said,
            missing,
        }
    });
    let mut checks: Vec<Tallied> = checks.collect();
    // Those of which there is no evidence at all.
    checks.extend(missing.into_iter().map(|(check, missing)| Tallied {
        outcome: Outcome::BackToItsJourney,
        harness: harness.get(&check).copied(),
        differs: false,
        batches: 0,
        said: Vec::new(),
        missing,
        key: KeyItem {
            check,
            looks: Vec::new(),
            planted: false,
        },
    }));
    checks.sort_by(|one, other| one.key.cmp(&other.key));
    Ok(Tally { checks })
}

/// The worst verdict of each check, of `verdicts.json` when it is there.
fn harness(out: &Path) -> anyhow::Result<BTreeMap<String, Verdict>> {
    let path = out.join(VERDICTS);
    let mut worst = BTreeMap::new();
    if !path.is_file() {
        return Ok(worst);
    }
    let run: Report = read_json(&path)?;
    let journeys = run.runs.into_iter().flat_map(|run| run.journeys);
    for check in journeys.flat_map(|journey| journey.checks) {
        let so_far = worst.entry(check.check).or_insert(check.verdict);
        *so_far = (*so_far).max(check.verdict);
    }
    Ok(worst)
}

impl Tally {
    fn count(&self, outcome: Outcome) -> usize {
        let all = self.checks.iter();
        all.filter(|check| check.outcome == outcome).count()
    }

    /// The counts, and every check that is not simply closed.
    pub fn summary(&self) -> String {
        let mut text = String::from("| Checks | |\n|---|---:|\n");
        for (words, outcome) in [
            ("Passed", Outcome::Pass),
            ("Bugs", Outcome::Bug),
            ("Back to their journey", Outcome::BackToItsJourney),
            ("Waiting for a third reviewer", Outcome::ThirdReviewer),
            ("Waiting for two reviewers", Outcome::Waiting),
        ] {
            text.push_str(&format!("| {words} | {} |\n", self.count(outcome)));
        }
        let open = |check: &&Tallied| check.outcome != Outcome::Pass || check.differs;
        text.push_str(&rows(self.checks.iter().filter(open)));
        text
    }

    /// Every check, for `docs/qa/pass-YYYY-MM.md`.
    pub fn table(&self) -> String {
        rows(self.checks.iter())
    }
}

fn rows<'a>(checks: impl Iterator<Item = &'a Tallied>) -> String {
    let mut text = String::new();
    for check in checks {
        if text.is_empty() {
            text.push_str("\n| Check | Outcome | Harness | Reviewers |\n|---|---|---|---|\n");
        }
        let outcome = match check.outcome {
            Outcome::Pass => "pass",
            Outcome::Bug => "**bug**",
            Outcome::BackToItsJourney => "back to its journey",
            Outcome::ThirdReviewer => "third reviewer",
            Outcome::Waiting => "waiting",
        };
        let harness = match check.harness {
            None => "",
            Some(Verdict::Held) => "held",
            Some(Verdict::ForTheReviewers) => "no reading",
            Some(Verdict::NotReached) => "not reached",
            Some(Verdict::Broke) => "broke",
        };
        let differs = if check.differs { " (differs)" } else { "" };
        let mut said: Vec<String> = check.said.iter().map(Said::line).collect();
        if !check.missing.is_empty() {
            said.push(format!("no evidence in {}", check.missing.join(", ")));
        }
        text.push_str(&format!(
            "| {} | {outcome} | {harness}{differs} | {} |\n",
            check.key.check,
            said.join("<br>")
        ));
    }
    text
}

impl Said {
    fn line(&self) -> String {
        let look = self.look.as_ref().map(|look| format!(" in {look}"));
        let also = self.also.as_ref().map(|also| format!(" Also: {also}"));
        cell(&format!(
            "{}{}: {}{}",
            self.verdict.words(),
            look.unwrap_or_default(),
            self.why,
            also.unwrap_or_default()
        ))
    }
}

/// `text` inside a cell of a Markdown table.
pub fn cell(text: &str) -> String {
    text.replace('|', "/").replace(['\r', '\n'], " ")
}
