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
mod rounds;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub use format::read_folder as read;

const USAGE: &str = "usage: bardo-e2e journeys <plan <out.json> <pass> [--bardo <mark> \
     [--after <earlier rounds>]] <folder>... | report <folder>>";

pub fn run(args: &[String]) -> anyhow::Result<()> {
    match args {
        [command, out, pass, rest @ ..] if command == "plan" && !rest.is_empty() => {
            // `mark` tells one build of Bardo from another, and `after` holds
            // what the rounds before this one showed.
            let (mark, rest) = option(rest, "--bardo");
            let (after, folders) = option(rest, "--after");
            let pass = pass.parse().context("the pass's number")?;
            let mut files = Vec::new();
            for folder in folders {
                files.extend(format::read_folder(Path::new(folder))?);
            }
            let problems = format::problems(&files);
            ensure!(problems.is_empty(), "{}", problems.join("\n"));
            let mut plan = plan::plan(&files, pass, &names::Names::read(Path::new("."))?)?;
            if let Some(mark) = mark {
                rounds::mark(&mut plan, Path::new("."), mark)?;
            }
            if let Some(after) = after {
                rounds::times(&mut plan, Path::new(after))?;
                rounds::leave_out(&mut plan, &rounds::earlier(Path::new(after))?)?;
            }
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

/// `name <value>` at the start of `args`, and what follows.
fn option<'a>(args: &'a [String], name: &str) -> (Option<&'a str>, &'a [String]) {
    match args {
        [first, value, rest @ ..] if first == name => (Some(value), rest),
        _ => (None, args),
    }
}
