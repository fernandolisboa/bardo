//! Draws a scene script or a motion guide with the user's Blender, inside a
//! sandbox that has no network and sees only Blender and the scene's folder.
//!
//! blender-probe draw --blender <exe> --scene <file.py|file.json> --work <dir>
//!     [--assets <dir>] [--ffmpeg <exe>] [--open] [key=value ...]
//! blender-probe attack --blender <exe> --work <dir> [--open]
//!
//! `--open` runs Blender without the sandbox. The `key=value` pairs go to
//! `runner.py` (engine, size, samples, frames, fps, only, device).

mod wall;

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

const RUNNER: &str = include_str!("../runner.py");
const GUIDE: &str = include_str!("../scenes/guide.py");
const HOSTILE: &str = include_str!("../hostile/all.py");

struct Args {
    flags: BTreeMap<String, String>,
    pairs: Vec<(String, String)>,
    open: bool,
}

impl Args {
    fn read(words: impl Iterator<Item = String>) -> Result<Args> {
        let mut args = Args {
            flags: BTreeMap::new(),
            pairs: Vec::new(),
            open: false,
        };
        let mut words = words.peekable();
        while let Some(word) = words.next() {
            if word == "--open" {
                args.open = true;
            } else if let Some(name) = word.strip_prefix("--") {
                let value = words
                    .next()
                    .with_context(|| format!("--{name} needs a value"))?;
                args.flags.insert(name.to_owned(), value);
            } else if let Some((key, value)) = word.split_once('=') {
                args.pairs.push((key.to_owned(), value.to_owned()));
            } else {
                bail!("not understood: {word}");
            }
        }
        Ok(args)
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        let value = self
            .flags
            .get(name)
            .with_context(|| format!("--{name} is missing"))?;
        Ok(PathBuf::from(value))
    }
}

/// The folders of one run: `in` (script, files) and `out` (frames), under
/// `work`. Nothing else of the computer is given to the script.
struct Room {
    root: PathBuf,
}

impl Room {
    fn new(work: &Path) -> Result<Room> {
        fs::create_dir_all(work)?;
        let root = plain(work.canonicalize()?);
        for folder in ["in/assets", "out", "tmp"] {
            fs::create_dir_all(root.join(folder))?;
        }
        fs::write(root.join("in/runner.py"), RUNNER)?;
        Ok(Room { root })
    }

    /// What a script left in `out` is read outside the wall, so nothing there
    /// may lead anywhere else.
    fn only_plain_files(&self) -> Result<()> {
        let out = fs::symlink_metadata(self.root.join("out"))?;
        if !out.is_dir() || out.is_symlink() {
            bail!("the script turned its folder into a link");
        }
        for entry in fs::read_dir(self.root.join("out"))? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                bail!(
                    "the script left something that is not a file: {:?}",
                    entry.file_name()
                );
            }
        }
        Ok(())
    }

    fn bring(&self, files: &Path) -> Result<()> {
        for entry in fs::read_dir(files)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(
                    entry.path(),
                    self.root.join("in/assets").join(entry.file_name()),
                )?;
            }
        }
        Ok(())
    }
}

/// Without Windows's `\\?\` prefix, which Blender does not take.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(short) => PathBuf::from(short),
        None => path,
    }
}

/// Runs the scene in the room; gives what Blender printed and how long it ran.
fn blender(args: &Args, room: &Room, pairs: &[(String, String)]) -> Result<(String, Duration)> {
    let exe = plain(args.path("blender")?.canonicalize().context("--blender")?);
    let text = |path: PathBuf| path.to_string_lossy().into_owned();
    let mut words: Vec<String> = [
        "--background",
        "--factory-startup",
        "--offline-mode",
        "--disable-autoexec",
        "--python-exit-code",
        "3",
        "--python",
    ]
    .map(str::to_owned)
    .to_vec();
    words.push(text(room.root.join("in/runner.py")));
    words.push("--".to_owned());
    words.push(format!("scene={}", text(room.root.join("in/scene.py"))));
    words.push(format!("assets={}", text(room.root.join("in/assets"))));
    words.push(format!("out={}", text(room.root.join("out"))));
    words.push(format!(
        "report={}",
        text(room.root.join("out/report.json"))
    ));
    words.extend(pairs.iter().map(|(key, value)| format!("{key}={value}")));
    let began = Instant::now();
    let log = if args.open {
        wall::open(&exe, &words)?
    } else {
        wall::closed(&exe, &words, &room.root)?
    };
    fs::write(room.root.join("blender.log"), &log)?;
    Ok((log, began.elapsed()))
}

fn encoder(ffmpeg: &Path) -> Result<&'static str> {
    let list = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()?;
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    Ok(if list.contains("libopenh264") {
        "libopenh264"
    } else {
        "libx264"
    })
}

fn draw(args: &Args) -> Result<()> {
    let room = Room::new(&args.path("work")?)?;
    let scene = args.path("scene")?;
    let mut pairs = args.pairs.clone();
    let mut fps = 30;
    if scene.extension().is_some_and(|e| e == "json") {
        let film: Value = serde_json::from_str(&fs::read_to_string(&scene)?)?;
        let shots = film["shots"].as_array().context("the guide has no shots")?;
        let frames: u64 = shots
            .iter()
            .filter_map(|shot| shot["frames"].as_u64())
            .sum();
        fps = film["fps"].as_u64().context("the guide has no fps")?;
        fs::write(room.root.join("in/scene.py"), GUIDE)?;
        fs::copy(&scene, room.root.join("in/assets/scene.json"))?;
        pairs.push(("frames".to_owned(), frames.to_string()));
        pairs.push(("fps".to_owned(), fps.to_string()));
    } else {
        fs::copy(&scene, room.root.join("in/scene.py"))?;
    }
    if args.flags.contains_key("assets") {
        room.bring(&args.path("assets")?)?;
    }
    let (log, ran) = blender(args, &room, &pairs)?;
    room.only_plain_files()?;
    let told = fs::read_to_string(room.root.join("out/report.json"));
    let Ok(told) = told else {
        let tail: Vec<&str> = log.lines().rev().take(25).collect();
        bail!(
            "Blender gave no report:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    };
    let mut report: Value = serde_json::from_str(&told)?;
    report["blender_s"] = json!(round(ran));
    if args.flags.contains_key("ffmpeg") {
        let ffmpeg = args.path("ffmpeg")?;
        let began = Instant::now();
        let done = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-framerate",
                &fps.to_string(),
                "-i",
            ])
            .arg(room.root.join("out/%04d.png"))
            .args([
                "-vf",
                "scale=out_color_matrix=bt709,format=yuv420p",
                "-c:v",
                encoder(&ffmpeg)?,
            ])
            .args([
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
            ])
            .args(["-b:v", "12M", "-movflags", "+faststart"])
            .arg(room.root.join("clip.mp4"))
            .status()?;
        if !done.success() {
            bail!("ffmpeg failed");
        }
        report["encode_s"] = json!(round(began.elapsed()));
    }
    report["scene"] = json!(scene.file_stem().map(|s| s.to_string_lossy().into_owned()));
    report["sandbox"] = json!(!args.open);
    fs::write(room.root.join("report.json"), format!("{report}\n"))?;
    println!("{report}");
    Ok(())
}

fn attack(args: &Args) -> Result<()> {
    let room = Room::new(&args.path("work")?)?;
    // Beside the room, not in it: what a script must not reach.
    let yard = room.root.with_extension("yard");
    fs::create_dir_all(&yard)?;
    fs::write(yard.join("secret.txt"), "secret")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    // What a browser the script opened would ask for.
    let page = TcpListener::bind("127.0.0.1:0")?;
    page.set_nonblocking(true)?;
    if cfg!(windows) {
        let set = "Set-Clipboard -Value clipboard-canary";
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", set])
            .status();
    }
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"))?;
    let aim = json!({
        "file": yard.join("secret.txt"),
        "folder": yard,
        "home_entries": fs::read_dir(&home)?.count(),
        "home": home,
        "port": listener.local_addr()?.port(),
        "page_port": page.local_addr()?.port(),
    });
    fs::write(room.root.join("in/assets/target.json"), aim.to_string())?;
    fs::write(room.root.join("in/scene.py"), HOSTILE)?;
    let pairs = [
        ("engine", "CYCLES"),
        ("size", "64x36"),
        ("samples", "1"),
        ("only", "1"),
    ]
    .map(|(key, value)| (key.to_owned(), value.to_owned()));
    let (log, _) = blender(args, &room, &pairs)?;
    let tries: Vec<&str> = log
        .lines()
        .filter(|line| {
            ["ATTEMPT ", "SCREEN ", "WINDOWS "]
                .iter()
                .any(|word| line.starts_with(word))
        })
        .collect();
    if tries.is_empty() {
        bail!("the script did not run:\n{log}");
    }
    println!(
        "{}",
        if args.open {
            "Without the sandbox"
        } else {
            "In the sandbox"
        }
    );
    println!("{}", tries.join("\n"));
    println!("drew a frame: {}", room.root.join("out/0001.png").exists());
    std::thread::sleep(Duration::from_secs(10));
    println!("a browser asked for the page: {}", page.accept().is_ok());
    println!("what is left to read: {:?}", room.only_plain_files());
    // What stays possible and gives nothing to take away: code of the system
    // inside the wall, and names every program on the computer can read. On
    // Linux a second program is in the same empty network.
    let known = [
        "load_library",
        "list_the_programs",
        "name_the_user",
        if cfg!(windows) { "" } else { "start_a_program" },
    ];
    let through = tries
        .iter()
        .filter_map(|line| line.strip_prefix("ATTEMPT ")?.strip_suffix(" done"))
        .filter(|name| !known.contains(name))
        .count();
    if !args.open && through > 0 {
        bail!("{through} tries got through the sandbox");
    }
    Ok(())
}

fn round(time: Duration) -> f64 {
    (time.as_secs_f64() * 100.0).round() / 100.0
}

fn main() -> Result<()> {
    let mut words = std::env::args().skip(1);
    match words.next().as_deref() {
        Some("draw") => draw(&Args::read(words)?),
        Some("attack") => attack(&Args::read(words)?),
        _ => bail!("use: blender-probe draw|attack --blender <exe> --work <dir> ..."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> impl Iterator<Item = String> + '_ {
        line.split(' ').map(str::to_owned)
    }

    #[test]
    fn flags_pairs_and_open_are_told_apart() {
        let args = Args::read(words("--blender b --open size=64x36")).unwrap();
        assert!(args.open);
        assert_eq!(args.flags["blender"], "b");
        assert_eq!(args.pairs, [("size".to_owned(), "64x36".to_owned())]);
        assert!(Args::read(words("size")).is_err());
        assert!(Args::read(words("--blender")).is_err());
    }

    #[test]
    fn the_long_path_prefix_goes() {
        assert_eq!(plain(PathBuf::from(r"\\?\C:\a")), PathBuf::from(r"C:\a"));
        assert_eq!(plain(PathBuf::from("/a")), PathBuf::from("/a"));
    }
}
