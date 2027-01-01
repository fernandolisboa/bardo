//! `cassettes`: the recorded answers of a QA run (`e2e/qa/cassettes`,
//! ADR-0059). `list` says what there is, `pack` makes the folder a QA build
//! answers from, and `check` says how a run on one went, failing when Bardo
//! asked for something nothing was recorded for.

use std::path::Path;

use anyhow::{bail, ensure};
use bardo_replay::{Library, PlayedBy, pack, report};

pub fn run(args: &[String]) -> anyhow::Result<()> {
    match args {
        [list] if list == "list" => {
            print!("{}", listed(&Library::read(Path::new("."))?));
            Ok(())
        }
        [command, out, wanted @ ..] if command == "pack" && !wanted.is_empty() => {
            pack(&Library::read(Path::new("."))?, wanted, Path::new(out))?;
            crate::sent::never_sent(Path::new(out))
        }
        [command, folder] if command == "check" => check(Path::new(folder)),
        _ => {
            bail!("usage: bardo-e2e cassettes <list | pack <out> <id>[:plays]... | check <folder>>")
        }
    }
}

/// One line per cassette: its id, where it comes from, who plays it when
/// the transport does not, and its call.
fn listed(library: &Library) -> String {
    library
        .cassettes
        .cassette
        .iter()
        .map(|cassette| {
            let player = match cassette.player {
                PlayedBy::Transport => "",
                PlayedBy::StandIn => " (stand-in)",
            };
            format!(
                "{}\t{}{player}\t{}\n",
                cassette.id,
                cassette.origin.code(),
                cassette.call
            )
        })
        .collect()
}

fn check(folder: &Path) -> anyhow::Result<()> {
    let report = report(folder)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    ensure!(
        report.requests > 0,
        "nothing was asked: was it a QA build, given this folder?"
    );
    ensure!(
        report.unreadable == 0,
        "{} line(s) of the log cannot be read: what they asked is not known",
        report.unreadable
    );
    ensure!(
        report.unmatched.is_empty(),
        "{} request(s) had no recording",
        report.unmatched.len()
    );
    ensure!(
        report.private.is_empty(),
        "{} request(s) held what none may",
        report.private.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use bardo_replay::{Player, Request};

    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    #[test]
    fn a_run_with_an_unmatched_request_fails_its_check() {
        let folder = std::env::temp_dir().join(format!("bardo-e2e-check-{}", std::process::id()));
        let library = Library::read(root()).unwrap();
        pack(&library, &["claude-key-check".to_owned()], &folder).unwrap();
        let ask = |url| {
            let _ = Player::open(&folder).answer(&Request {
                method: "GET",
                url,
                headers: &[],
                body: b"",
            });
        };
        let nothing = check(&folder).unwrap_err().to_string();
        assert!(nothing.contains("nothing was asked"), "{nothing}");
        ask("https://api.anthropic.com/v1/models?limit=1");
        check(&folder).unwrap();
        ask("https://api.anthropic.com/v1/files");
        let error = check(&folder).unwrap_err().to_string();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(error, "1 request(s) had no recording");
    }

    #[test]
    fn the_list_names_every_cassette() {
        let library = Library::read(root()).unwrap();
        let text = listed(&library);
        assert_eq!(text.lines().count(), library.cassettes.cassette.len());
        assert!(text.contains("claude-plan-prose\twritten (stand-in)\t"));
    }
}
