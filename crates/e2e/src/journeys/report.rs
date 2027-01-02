//! What the jobs of a run came to: the harness's verdicts, which reviewers
//! do not see.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use super::rounds::Shown;

/// `result.json`, one for each run, as the runner writes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub name: String,
    pub look: String,
    /// What went wrong outside a journey: the seed, a request with no
    /// recording.
    pub wrong: Vec<String>,
    pub seconds: f64,
    /// `captured` and `written`: the recordings that answered.
    #[serde(default)]
    pub recordings: BTreeMap<String, usize>,
    pub journeys: Vec<JourneyResult>,
    /// What stopped it the first time, when it was played again: a run that
    /// then held is unstable, and is said to be.
    #[serde(default)]
    pub first_try: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JourneyResult {
    pub id: String,
    /// Where it stopped and why; none when it ran to its end, or when it
    /// is one that must stop and did.
    pub stopped: Option<String>,
    pub steps: usize,
    pub checks: Vec<CheckResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub check: String,
    pub verdict: Verdict,
    pub why: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// What a machine can read of it is right.
    Held,
    /// Nothing but the picture tells.
    ForTheReviewers,
    NotReached,
    Broke,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    /// What earlier rounds of the pull request showed.
    #[serde(default)]
    pub shown: Vec<Shown>,
    /// Jobs that left no word: a runner that froze, an install that failed.
    pub silent_shards: Vec<String>,
    pub runs: Vec<RunResult>,
}

/// Reads every job's folder under `folder`, and `plan.json` beside them to
/// miss the jobs and the runs that are not there.
pub fn read(folder: &Path) -> anyhow::Result<Report> {
    #[derive(Deserialize)]
    struct Planned {
        shards: Vec<PlannedShard>,
        #[serde(default)]
        shown: Vec<Shown>,
    }
    #[derive(Deserialize)]
    struct PlannedShard {
        name: String,
        runs: Vec<PlannedRun>,
    }
    #[derive(Deserialize)]
    struct PlannedRun {
        name: String,
        journeys: Vec<PlannedJourney>,
    }
    #[derive(Deserialize)]
    struct PlannedJourney {
        id: String,
        step: Vec<PlannedStep>,
    }
    #[derive(Deserialize)]
    struct PlannedStep {
        evidence: Vec<PlannedEvidence>,
    }
    #[derive(Deserialize)]
    struct PlannedEvidence {
        check: String,
    }
    let plan = folder.join("plan.json");
    let text = std::fs::read(&plan).with_context(|| format!("reading {}", plan.display()))?;
    let planned: Planned = serde_json::from_slice(&text)?;
    let mut runs = Vec::new();
    for file in results(folder)? {
        let text = std::fs::read(&file)?;
        let run: RunResult =
            serde_json::from_slice(&text).with_context(|| format!("reading {}", file.display()))?;
        runs.push(run);
    }
    runs.sort_by(|one, other| one.name.cmp(&other.name));
    for run in planned.shards.iter().flat_map(|shard| &shard.runs) {
        let mut results = runs.iter_mut().filter(|one| one.name == run.name);
        let Some(result) = results.next() else {
            continue;
        };
        if results.next().is_some() {
            result.wrong.push("another result has its name".to_owned());
        }
        for journey in &run.journeys {
            let Some(played) = result.journeys.iter().find(|one| one.id == journey.id) else {
                result.wrong.push(format!("{} was not played", journey.id));
                continue;
            };
            for evidence in journey.step.iter().flat_map(|step| &step.evidence) {
                if !played.checks.iter().any(|one| one.check == evidence.check) {
                    let lost = format!("{}: nothing says how {} went", journey.id, evidence.check);
                    result.wrong.push(lost);
                }
            }
        }
    }
    let silent_shards = planned
        .shards
        .iter()
        .flat_map(|shard| shard.runs.iter().map(move |run| (shard, run)))
        .filter(|(_, run)| !runs.iter().any(|one| one.name == run.name))
        .map(|(shard, run)| format!("{} (job {})", run.name, shard.name))
        .collect();
    Ok(Report {
        shown: planned.shown,
        silent_shards,
        runs,
    })
}

fn results(folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(results(&path)?);
        } else if path.file_name().is_some_and(|name| name == "result.json") {
            found.push(path);
        }
    }
    Ok(found)
}

impl RunResult {
    pub fn green(&self) -> bool {
        self.wrong().is_empty()
    }

    fn wrong(&self) -> Vec<(String, String)> {
        let mut found: Vec<_> = (self.wrong.iter())
            .map(|one| (self.name.clone(), one.clone()))
            .collect();
        for journey in &self.journeys {
            let at = format!("{}, {}", self.name, journey.id);
            found.extend(journey.stopped.iter().map(|why| (at.clone(), why.clone())));
            for check in &journey.checks {
                let said = match check.verdict {
                    Verdict::Broke => "broke",
                    // The journey says where it stopped; without that,
                    // the check would be lost with no word.
                    Verdict::NotReached if journey.stopped.is_none() => "was not reached",
                    _ => continue,
                };
                let why = check.why.as_deref().unwrap_or_default();
                found.push((at.clone(), format!("{} {said}: {why}", check.check)));
            }
        }
        found
    }
}

impl Report {
    pub fn green(&self) -> bool {
        self.silent_shards.is_empty() && !self.runs.is_empty() && self.wrong().is_empty()
    }

    /// Everything a person has to look at, a line each.
    fn wrong(&self) -> Vec<(String, String)> {
        self.runs.iter().flat_map(RunResult::wrong).collect()
    }

    /// What held only the second time, and what stopped it the first.
    fn unstable(&self) -> Vec<(&str, String)> {
        let here = (self.runs.iter())
            .filter(|run| run.green())
            .map(|run| (run.name.as_str(), &run.first_try));
        let before = (self.shown.iter()).map(|run| (run.name.as_str(), &run.first_try));
        here.chain(before)
            .filter(|(_, first)| !first.is_empty())
            .map(|(name, first)| (name, first.join("; ")))
            .collect()
    }

    pub fn markdown(&self) -> String {
        let mut verdicts: BTreeMap<Verdict, usize> = BTreeMap::new();
        let mut recordings: BTreeMap<&str, usize> = BTreeMap::new();
        let (mut journeys, mut steps, mut seconds) = (0, 0, 0.0);
        for run in &self.runs {
            seconds += run.seconds;
            journeys += run.journeys.len();
            for (origin, count) in &run.recordings {
                *recordings.entry(origin).or_default() += count;
            }
            for journey in &run.journeys {
                steps += journey.steps;
                for check in &journey.checks {
                    *verdicts.entry(check.verdict).or_default() += 1;
                }
            }
        }
        let count = |verdict| verdicts.get(&verdict).copied().unwrap_or_default();
        let from = |origin| recordings.get(origin).copied().unwrap_or_default();
        let mut text = format!(
            "### Journeys\n\n\
             {} runs, {journeys} journeys, {steps} steps in {:.0} minutes of runners.\n\n\
             | Evidence | |\n|---|---:|\n\
             | Held, by what a machine reads | {} |\n\
             | Only for the reviewers | {} |\n\
             | Broke | {} |\n\
             | Not reached | {} |\n\n\
             Recordings that answered: {} captured from a live call, {} written from the docs.\n",
            self.runs.len(),
            seconds / 60.0,
            count(Verdict::Held),
            count(Verdict::ForTheReviewers),
            count(Verdict::Broke),
            count(Verdict::NotReached),
            from("captured"),
            from("written"),
        );
        if !self.shown.is_empty() {
            let mut rounds: Vec<&str> = self.shown.iter().map(|one| one.round.as_str()).collect();
            rounds.sort_unstable();
            rounds.dedup();
            text.push_str(&format!(
                "\n{} more runs were green in earlier rounds, on this same Bardo and with the \
                 same steps and recordings, and were not played again: {}.\n",
                self.shown.len(),
                rounds.join(", ")
            ));
        }
        let cell = |text: &str| text.replace('|', "/").replace(['\r', '\n'], " ");
        let unstable = self.unstable();
        if !unstable.is_empty() {
            text.push_str(
                "\n**Unstable:** these held only the second time. Find out why: a user may meet \
                 it, too.\n\n| Run | What stopped it the first time |\n|---|---|\n",
            );
            for (name, why) in unstable {
                text.push_str(&format!("| {} | {} |\n", cell(name), cell(&why)));
            }
        }
        let wrong = self.wrong();
        if !(wrong.is_empty() && self.silent_shards.is_empty()) {
            text.push_str("\n| Where | What is wrong |\n|---|---|\n");
            for silent in &self.silent_shards {
                text.push_str(&format!("| {} | left no result |\n", cell(silent)));
            }
            for (at, why) in wrong {
                text.push_str(&format!("| {} | {} |\n", cell(&at), cell(&why)));
            }
        }
        text
    }
}
