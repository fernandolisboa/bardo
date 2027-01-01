//! What the jobs of a run came to: the harness's verdicts, which reviewers
//! do not see.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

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

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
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

impl Report {
    pub fn green(&self) -> bool {
        self.silent_shards.is_empty() && !self.runs.is_empty() && self.wrong().is_empty()
    }

    /// Everything a person has to look at, a line each.
    fn wrong(&self) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for run in &self.runs {
            found.extend(run.wrong.iter().map(|one| (run.name.clone(), one.clone())));
            for journey in &run.journeys {
                let at = format!("{}, {}", run.name, journey.id);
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
        }
        found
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
        let wrong = self.wrong();
        if !(wrong.is_empty() && self.silent_shards.is_empty()) {
            text.push_str("\n| Where | What is wrong |\n|---|---|\n");
            let cell = |text: &str| text.replace('|', "/").replace(['\r', '\n'], " ");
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
