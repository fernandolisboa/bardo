//! `journeys`: what the QA runner (`crates/e2e/qa-runner`, ADR-0059) is told
//! to do and what came of it. `plan` turns the journeys of
//! `e2e/qa/journeys/*.toml` into runs, each in one look, shared among jobs;
//! `report` puts the jobs' results into one table.

use std::path::Path;

use anyhow::{Context as _, bail, ensure};

pub mod format;
mod names;
mod plan;
pub mod report;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub use format::read_folder as read;

const USAGE: &str =
    "usage: bardo-e2e journeys <plan <out.json> <pass> <folder>... | report <folder>>";

pub fn run(args: &[String]) -> anyhow::Result<()> {
    match args {
        [command, out, pass, folders @ ..] if command == "plan" && !folders.is_empty() => {
            let pass = pass.parse().context("the pass's number")?;
            let mut files = Vec::new();
            for folder in folders {
                files.extend(format::read_folder(Path::new(folder))?);
            }
            let problems = format::problems(&files);
            ensure!(problems.is_empty(), "{}", problems.join("\n"));
            let plan = plan::plan(&files, pass, &names::Names::read(Path::new("."))?)?;
            std::fs::write(out, serde_json::to_vec_pretty(&plan)?)?;
            // The workflow's matrix, one job each.
            println!("{}", serde_json::to_string(&plan.shard_names())?);
            Ok(())
        }
        [command, folder] if command == "report" => {
            let report = report::read(Path::new(folder))?;
            print!("{}", report.markdown());
            let to = Path::new(folder).join("verdicts.json");
            std::fs::write(to, serde_json::to_vec_pretty(&report)?)?;
            ensure!(report.green(), "the run is not green");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}
