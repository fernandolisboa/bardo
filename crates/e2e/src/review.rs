//! `review`: what the blind reviewers of the AI QA get and what comes of
//! their answers (issue #541, `docs/qa/reviewer.md`, `docs/qa/coordinator.md`).
//! `deal` makes a run's evidence into batches with nothing in them of what
//! the harness thinks; `again` deals the checks that need a third reviewer;
//! `tally` closes checks by the rule of two; `score` says whether the
//! reviewers of a calibration run may judge a pass.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, bail, ensure};
use serde::{Deserialize, Serialize};

mod answers;
mod deal;
mod pages;
mod score;
mod tally;
#[cfg(test)]
mod tests;

const USAGE: &str = "usage: bardo-e2e review <deal <run> <out> | again <out> | tally <out> \
                     | score <out> [<batch>-<reviewer>-<item>...]>";

/// What the harness made of the run, kept beside the key.
const VERDICTS: &str = "verdicts.json";
/// The coordinator's side of a deal; no reviewer gets it.
const KEY: &str = "key.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Key {
    /// By the number in a batch's folder and answers.
    batches: BTreeMap<String, Vec<KeyItem>>,
    /// What the run was to record and did not: its checks stay open.
    missing: Vec<Missing>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Missing {
    check: String,
    look: String,
}

/// What one number of a batch stands for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct KeyItem {
    check: String,
    /// The folders of the evidence its pictures are of, in the letters'
    /// order.
    looks: Vec<String>,
    /// With a defect of the calibration set in it.
    planted: bool,
}

impl Key {
    fn read(out: &Path) -> anyhow::Result<Self> {
        read_json(&out.join(KEY))
    }

    fn write(&self, out: &Path) -> anyhow::Result<()> {
        write_json(&out.join(KEY), self)
    }
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let root = Path::new(".");
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["deal", run, out] => {
            let key = deal::deal(root, Path::new(run), Path::new(out))?;
            println!("{}", serde_json::to_string(&summary(&key))?);
            for one in &key.missing {
                println!("no evidence of {} in {}", one.check, one.look);
            }
        }
        ["again", out] => {
            let batches = deal::again(Path::new(out))?;
            println!("{}", serde_json::to_string(&batches)?);
        }
        ["tally", out] => {
            let out = Path::new(out);
            let tally = tally::tally(out)?;
            write_json(&out.join("tally.json"), &tally)?;
            std::fs::write(out.join("tally.md"), tally.table())?;
            print!("{}", tally.summary());
        }
        ["score", out, mistaken @ ..] => {
            let score = score::score(root, Path::new(out), mistaken)?;
            print!("{}", score.markdown());
            ensure!(score.passes(), "the reviewers miss the bar");
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

/// How many checks each batch holds.
fn summary(key: &Key) -> BTreeMap<&str, usize> {
    let batches = key.batches.iter();
    batches
        .map(|(name, items)| (name.as_str(), items.len()))
        .collect()
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> anyhow::Result<T> {
    let text = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&text).with_context(|| format!("reading {}", path.display()))
}

fn write_json(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    std::fs::write(path, serde_json::to_vec_pretty(value)?)
        .with_context(|| format!("writing {}", path.display()))
}
