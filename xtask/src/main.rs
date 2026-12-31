//! Repository checks that plain cargo cannot express.
//!
//! `cargo xtask lint-deps`: fails if any workspace crate other than `bardo-ui`
//! depends on GPUI, directly or transitively, in any dependency kind (ADR-0001),
//! or if the AI QA's recorded answers could be in a build users get, or a
//! request could go round them (ADR-0059).
//!
//! `cargo xtask lint-sizes [--list] [--record]`: the size ratchet of the
//! interface styles (issue #396): two counts of sizes the interface crate
//! writes by hand. The first is zero and has no allowance (issue #403); the
//! second may only go down.
//!
//! `cargo xtask fetch-ffmpeg`: downloads the pinned ffmpeg build into
//! `.ffmpeg/bin` (ADR-0007).
//!
//! `cargo xtask fetch-models`: downloads the pinned vision models into
//! `.models` (ADR-0024).
//!
//! `cargo xtask build-motion-guide`: builds the C++ motion-guide engine
//! into `.motion-guide` (MSVC on Windows; issue #623).
//!
//! `cargo xtask package`: stages Bardo as installed and builds the Windows
//! installer (issue #135).
//!
//! `cargo xtask mirror-ffmpeg <dir>`: the pinned ffmpeg archives and their
//! source, for the release that mirrors them.
//!
//! `cargo xtask release-plan` and `cargo xtask publish-release`: the two
//! halves of a release, run by the Release workflow (ADR-0069).

mod changelog;
mod deps;
mod ffmpeg;
mod github;
mod models;
mod motion_guide;
mod package;
mod release;
mod replay;
mod sizes;

use std::process::ExitCode;

use anyhow::Context as _;
use cargo_metadata::{CargoOpt, MetadataCommand};

const USAGE: &str = "usage: cargo xtask <lint-deps | lint-sizes [--list] [--record] | \
                     fetch-ffmpeg [--archive <path>] | \
                     fetch-models [--dir <path>] | build-motion-guide | \
                     package [--no-build] [--no-installer] | \
                     mirror-ffmpeg <dir> | \
                     release-plan --commit <sha> [--base <sha>] --notes <path> | \
                     publish-release --version <x.y.z> --dir <dir> --notes <path> \
                     [--commit <sha>] [--rehearsal]>";

fn main() -> anyhow::Result<ExitCode> {
    let task = std::env::args().nth(1);
    let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("xtask lives inside the workspace")?;
    match task.as_deref() {
        Some("lint-deps") => lint_deps(),
        Some("lint-sizes") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            sizes::lint(workspace, &args)
        }
        Some("package") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            package::package(workspace, &package::Options::parse(&args)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Some("build-motion-guide") => {
            motion_guide::build(workspace)?;
            Ok(ExitCode::SUCCESS)
        }
        Some("release-plan") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            release::run_plan(workspace, &args)?;
            Ok(ExitCode::SUCCESS)
        }
        Some("publish-release") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            release::run_publish(&args)?;
            Ok(ExitCode::SUCCESS)
        }
        Some("mirror-ffmpeg") => {
            let Some(dir) = std::env::args().nth(2) else {
                eprintln!("{USAGE}");
                return Ok(ExitCode::FAILURE);
            };
            ffmpeg::mirror(workspace, std::path::Path::new(&dir))?;
            Ok(ExitCode::SUCCESS)
        }
        Some("fetch-models") => {
            let dir = match (std::env::args().nth(2).as_deref(), std::env::args().nth(3)) {
                (Some("--dir"), Some(path)) => Some(path.into()),
                (None, _) => None,
                _ => {
                    eprintln!("usage: cargo xtask fetch-models [--dir <path>]");
                    return Ok(ExitCode::FAILURE);
                }
            };
            models::fetch(workspace, dir)?;
            Ok(ExitCode::SUCCESS)
        }
        Some("fetch-ffmpeg") => {
            let archive = match (std::env::args().nth(2).as_deref(), std::env::args().nth(3)) {
                (Some("--archive"), Some(path)) => Some(path.into()),
                (None, _) => None,
                _ => {
                    eprintln!("usage: cargo xtask fetch-ffmpeg [--archive <path>]");
                    return Ok(ExitCode::FAILURE);
                }
            };
            ffmpeg::fetch(workspace, archive)?;
            Ok(ExitCode::SUCCESS)
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn lint_deps() -> anyhow::Result<ExitCode> {
    let metadata = MetadataCommand::new()
        .features(CargoOpt::AllFeatures)
        .exec()
        .context("running cargo metadata")?;
    let graph = deps::Graph::from_metadata(&metadata)?;
    let gpui = graph.gpui_violations(deps::UI_CRATE);
    let replay = replay::violations(&metadata, metadata.workspace_root.as_std_path())?;

    if gpui.is_empty() && replay.is_empty() {
        println!("lint-deps: only {} depends on GPUI", deps::UI_CRATE);
        println!("lint-deps: recorded answers are only in a QA build, and every request asks them");
        return Ok(ExitCode::SUCCESS);
    }
    if !gpui.is_empty() {
        eprintln!(
            "lint-deps: only {} may depend on GPUI (ADR-0001)",
            deps::UI_CRATE
        );
        for violation in &gpui {
            eprintln!("  {violation}");
        }
    }
    if !replay.is_empty() {
        eprintln!("lint-deps: recorded answers and requests (ADR-0059)");
        for violation in &replay {
            eprintln!("  {violation}");
        }
    }
    Ok(ExitCode::FAILURE)
}
