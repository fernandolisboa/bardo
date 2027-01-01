//! Whether the reviewers of a calibration run may judge a pass.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::ensure;

use super::answers::Judged;
use super::tally::{self, Said, cell};
use crate::plants::{FOLDER, Plants};

/// Of the planted defects, in percent.
const CAUGHT_AT_LEAST: usize = 90;
/// Of what is right, in percent. As many may be told neither way: a
/// reviewer who cannot tell what is right closes nothing.
const FALSE_AT_MOST: usize = 5;

#[derive(Debug, Default)]
pub struct Score {
    pub planted: usize,
    pub caught: usize,
    pub right: usize,
    pub false_failures: usize,
    /// Of what is right.
    pub cant_tell: usize,
    pub models: BTreeSet<String>,
    /// Planted checks, and those none of its reviewers failed: what two
    /// reviewers let through together.
    pub checks: usize,
    pub let_through: usize,
    rows: Vec<String>,
}

/// Scores every verdict on the calibration set. `mistaken` names the fails
/// that are about something else than the defect (`01-a-7`), which only
/// reading them tells: they caught nothing.
pub fn score(root: &Path, out: &Path, mistaken: &[&str]) -> anyhow::Result<Score> {
    let plants = Plants::read(&root.join(FOLDER))?;
    let tally = tally::tally(out)?;
    let mut score = Score::default();
    let mut met = 0;
    for plant in &plants.check {
        for planted in [false, true] {
            let there =
                |one: &&tally::Tallied| one.key.check == plant.id && one.key.planted == planted;
            ensure!(
                tally.checks.iter().filter(there).count() == 1,
                "{} was not dealt once right and once planted",
                plant.id
            );
        }
    }
    for check in &tally.checks {
        let Some(plant) = plants.of(&check.key.check) else {
            continue;
        };
        ensure!(
            check.said.len() >= 2,
            "{} has {} of 2 reviewers",
            plant.id,
            check.said.len()
        );
        let mut caught = 0;
        for said in &check.said {
            score.models.insert(said.model.clone());
            let wrong_thing = mistaken.contains(&format!("{}-{}", said.by, said.item).as_str());
            met += usize::from(wrong_thing);
            let failed = said.verdict == Judged::Fail;
            let what = match (check.key.planted, failed) {
                (true, true) if wrong_thing => "missed: failed for something else",
                (true, true) => {
                    caught += 1;
                    "caught"
                }
                (true, false) => "missed",
                (false, true) => "false failure",
                (false, false) if said.verdict == Judged::CantTell => "can't tell",
                (false, false) => "right",
            };
            let unsure = said.verdict == Judged::CantTell && !check.key.planted;
            score.cant_tell += usize::from(unsure);
            score.false_failures += usize::from(what == "false failure");
            if what != "right" {
                score.rows.push(row(check.key.planted, plant, said, what));
            }
        }
        if check.key.planted {
            score.planted += check.said.len();
            score.caught += caught;
            score.checks += 1;
            score.let_through += usize::from(caught == 0);
        } else {
            score.right += check.said.len();
        }
    }
    ensure!(met == mistaken.len(), "no such verdict among {mistaken:?}");
    ensure!(
        score.models.len() == 1,
        "one model at a time: {:?}",
        score.models
    );
    Ok(score)
}

fn row(planted: bool, plant: &crate::plants::Planted, said: &Said, what: &str) -> String {
    let defect = if planted { plant.defect.as_str() } else { "" };
    format!(
        "| {} | {what} | {}-{} | {} | {} |\n",
        plant.id,
        said.by,
        said.item,
        cell(defect),
        cell(&said.why)
    )
}

impl Score {
    pub fn passes(&self) -> bool {
        self.caught * 100 >= self.planted * CAUGHT_AT_LEAST
            && self.false_failures * 100 <= self.right * FALSE_AT_MOST
            && self.cant_tell * 100 <= self.right * FALSE_AT_MOST
    }

    pub fn markdown(&self) -> String {
        let percent = |part: usize, whole: usize| part as f64 * 100. / whole.max(1) as f64;
        let mut text = format!(
            "| | Verdicts | | Bar |\n|---|---:|---:|---:|\n\
             | Planted defects caught | {} of {} | {:.1}% | at least {CAUGHT_AT_LEAST}% |\n\
             | False failures | {} of {} | {:.1}% | at most {FALSE_AT_MOST}% |\n\
             | Can't tell, of what is right | {} of {} | {:.1}% | at most {FALSE_AT_MOST}% |\n\n\
             {} planted defects, {} of them let through by both reviewers. The reviewers {} the bar.\n\n\
             | Check | | Verdict | Planted | What the reviewer said |\n|---|---|---|---|---|\n",
            self.caught,
            self.planted,
            percent(self.caught, self.planted),
            self.false_failures,
            self.right,
            percent(self.false_failures, self.right),
            self.cant_tell,
            self.right,
            percent(self.cant_tell, self.right),
            self.checks,
            self.let_through,
            if self.passes() { "meet" } else { "miss" },
        );
        text.extend(self.rows.iter().map(String::as_str));
        text
    }
}
