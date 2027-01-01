//! A reviewer's verdict file: `answers/<batch>-<reviewer>.json`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, ensure};
use serde::{Deserialize, Serialize};

use super::{Key, read_json};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    pub batch: String,
    /// Tells two reviewers of a batch apart: `a`, `b`.
    pub reviewer: String,
    pub model: String,
    pub verdicts: Vec<Answer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    /// The item's number in the batch, from 1.
    pub item: usize,
    pub verdict: Judged,
    /// What in the evidence decides it, in a line.
    pub why: String,
    /// The letter of the look a fail is in.
    pub look: Option<String>,
    /// Something else that looks wrong and the check does not ask about.
    pub also: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Judged {
    Pass,
    Fail,
    CantTell,
}

impl Judged {
    pub fn words(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::CantTell => "can't tell",
        }
    }
}

/// Every verdict file there is, each whole: an answer lost or given to an
/// item that is not there would close the wrong check.
pub fn read(out: &Path, key: &Key) -> anyhow::Result<Vec<Answers>> {
    let folder = out.join("answers");
    let mut paths: Vec<_> = std::fs::read_dir(&folder)
        .with_context(|| format!("reading {}", folder.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()?;
    paths.retain(|path| path.extension().is_some_and(|kind| kind == "json"));
    paths.sort();
    let mut all = Vec::new();
    for path in paths {
        let answers: Answers = read_json(&path)?;
        let name = format!("{}-{}", answers.batch, answers.reviewer);
        let called = path.file_stem().unwrap_or_default().to_string_lossy();
        ensure!(name == called, "{called}.json says it is {name}");
        let batch = key.batches.get(&answers.batch);
        let items = batch.with_context(|| format!("{name}: no such batch"))?;
        let mut given: BTreeMap<usize, usize> = BTreeMap::new();
        for answer in &answers.verdicts {
            *given.entry(answer.item).or_default() += 1;
            ensure!(
                !answer.why.trim().is_empty(),
                "{name}: {} says no why",
                answer.item
            );
        }
        ensure!(
            given == (1..=items.len()).map(|item| (item, 1)).collect(),
            "{name}: one verdict for each of 1 to {}, and it has {given:?}",
            items.len()
        );
        all.push(answers);
    }
    Ok(all)
}
