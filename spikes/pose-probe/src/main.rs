//! Spike for issue #481, pose sheets for a recurring character. See
//! Cargo.toml and docs/spikes/pose-sheets.md.

mod clip;
mod draw;
mod google;
mod mouth;
mod sheet;
mod talk;

use std::path::PathBuf;

use anyhow::{Result, bail};

const USAGE: &str = "usage:
  pose-probe draw [--plan plan.toml] [--paid-run paid-run.toml] [--out out]
      Draws the paid run's stages. Needs SPIKE_GEMINI_API_KEY; costs money.
  pose-probe sheet --sheet sheet.png --out folder
      Cuts a transparent sheet into its figures.
  pose-probe mouths --poses folder --out folder
      Cuts the mouth patches of the folder's mouth-<pose>-<shape>.png.
  pose-probe clip --poses folder --mouths folder --narration x.json --audio x.wav
      --out x.mp4 [--drive words|loudness|both] [--shapes 2|3|4] [--encoder libx264]
      Renders a sample clip.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = |name: &str, default: &str| {
        let at = args.iter().position(|arg| arg == name);
        at.and_then(|at| args.get(at + 1))
            .map_or(default, String::as_str)
            .to_owned()
    };
    let path = |name: &str, default: &str| PathBuf::from(text(name, default));
    match args.first().map(String::as_str) {
        Some("draw") => draw::run(
            &path("--plan", "plan.toml"),
            &path("--paid-run", "paid-run.toml"),
            &path("--out", "out"),
        ),
        Some("sheet") => sheet::run(&path("--sheet", "sheet.png"), &path("--out", "figures")),
        Some("mouths") => mouth::run(&path("--poses", "."), &path("--out", "mouths")),
        Some("clip") => clip::run(&clip::Ask {
            poses: &path("--poses", "."),
            mouths: &path("--mouths", "mouths"),
            narration: &path("--narration", "narration.json"),
            audio: &path("--audio", "narration.wav"),
            drive: match text("--drive", "both").as_str() {
                "words" => talk::Drive::Words,
                "loudness" => talk::Drive::Loudness,
                "both" => talk::Drive::Both,
                other => bail!("no drive called {other}"),
            },
            shapes: text("--shapes", "4").parse()?,
            encoder: &text("--encoder", "libx264"),
            out: &path("--out", "clip.mp4"),
        }),
        _ => bail!(USAGE),
    }
}
