//! Spike for issue #481, pose sheets for a recurring character. See
//! Cargo.toml and docs/spikes/pose-sheets.md.

mod draw;
mod google;

use std::path::PathBuf;

use anyhow::{Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str, default: &str| {
        let at = args.iter().position(|arg| arg == name);
        PathBuf::from(
            at.and_then(|at| args.get(at + 1))
                .map_or(default, String::as_str),
        )
    };
    match args.first().map(String::as_str) {
        Some("draw") => draw::run(
            &flag("--plan", "plan.toml"),
            &flag("--paid-run", "paid-run.toml"),
            &flag("--out", "out"),
        ),
        _ => bail!(
            "usage: pose-probe draw [--plan plan.toml] [--paid-run paid-run.toml] [--out out]"
        ),
    }
}
