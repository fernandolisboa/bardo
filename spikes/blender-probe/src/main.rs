//! Draws a scene script or a motion guide with the user's Blender, inside a
//! sandbox that has no network and sees only Blender and the scene's folder.
//!
//! blender-probe draw --blender <exe> --scene <file.py|file.json> --work <dir>
//!     [--assets <dir>] [--ffmpeg <exe>] [--open | --seen] [key=value ...]
//! blender-probe attack --blender <exe> --work <dir> [--open]
//!
//! `--open` runs Blender without the sandbox. `--seen`, on Windows, lets the
//! run that draws start on the user's desktop, still in the sandbox. The `key=value` pairs go to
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
    seen: bool,
}

impl Args {
    fn read(words: impl Iterator<Item = String>) -> Result<Args> {
        let mut args = Args {
            flags: BTreeMap::new(),
            pairs: Vec::new(),
            open: false,
            seen: false,
        };
        let mut words = words.peekable();
        while let Some(word) = words.next() {
            if word == "--open" {
                args.open = true;
            } else if word == "--seen" {
                args.seen = true;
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

/// The folders of one scene, under `work`: `in` (script, files), what the
/// first run writes (`built`, `built-tmp`) and what the second does (`out`,
/// `tmp`). Neither run writes in the other's: a file left in the second's
/// own folder could be code its Blender loads when it starts. Nothing else of
/// the computer is given to the script.
struct Room {
    root: PathBuf,
}

impl Room {
    fn new(work: &Path) -> Result<Room> {
        fs::create_dir_all(work)?;
        let root = plain(work.canonicalize()?);
        for folder in ["in/assets", "built", "built-tmp", "out", "tmp"] {
            fs::create_dir_all(root.join(folder))?;
        }
        fs::write(root.join("in/runner.py"), RUNNER)?;
        Ok(Room { root })
    }

    /// What a run left in its folder is read outside the wall, so nothing
    /// there may lead anywhere else.
    fn only_plain_files(&self, folder: &str) -> Result<()> {
        let out = fs::symlink_metadata(self.root.join(folder))?;
        if !out.is_dir() || out.is_symlink() {
            bail!("the script turned its folder into a link");
        }
        for entry in fs::read_dir(self.root.join(folder))? {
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

/// Runs the scene in the room, in two runs: the script builds and saves the
/// scene, then a Blender that runs no script draws it. Gives what each printed
/// and how long both ran.
fn blender(
    args: &Args,
    room: &Room,
    pairs: &[(String, String)],
) -> Result<([String; 2], Duration)> {
    let exe = plain(args.path("blender")?.canonicalize().context("--blender")?);
    let text = |path: &str| room.root.join(path).to_string_lossy().into_owned();
    let began = Instant::now();
    let mut logs = [String::new(), String::new()];
    for (log, (step, open)) in logs
        .iter_mut()
        .zip([("build", ["built", "built-tmp"]), ("draw", ["out", "tmp"])])
    {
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
        words.push(text("in/runner.py"));
        words.push("--".to_owned());
        words.push(format!("step={step}"));
        words.push(format!("scene={}", text("in/scene.py")));
        words.push(format!("built={}", text("built/scene.blend")));
        words.push(format!("assets={}", text("in/assets")));
        words.push(format!("out={}", text("out")));
        words.push(format!("report={}", text("out/report.json")));
        // `--seen` lets the second run, which has no script, start on the
        // user's desktop: for a card that is not reached from elsewhere.
        let blind = step == "build" || !args.seen;
        if !args.open {
            words.push(format!("blind={}", u8::from(blind)));
        }
        words.extend(pairs.iter().map(|(key, value)| format!("{key}={value}")));
        *log = if args.open {
            wall::open(&exe, &words)?
        } else {
            wall::closed(&exe, &words, &room.root, open, blind)?
        };
        fs::write(room.root.join(format!("{step}.log")), &*log)?;
        room.only_plain_files(open[0])?;
        if !room.root.join("built/scene.blend").exists() {
            break;
        }
    }
    Ok((logs, began.elapsed()))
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
    let (logs, ran) = blender(args, &room, &pairs)?;
    let log = logs.concat();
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
    if let Some(minutes) = clip_minutes(&report) {
        report["clip_min"] = json!(minutes);
    }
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
    report["apart"] = json!(!args.open && !args.seen);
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
    let (logs, _) = blender(args, &room, &pairs)?;
    let log = logs.concat();
    let tries: Vec<&str> = log
        .lines()
        .filter(|line| {
            ["ATTEMPT ", "SCREEN ", "WINDOWS ", "HELD "]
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
    println!("what is left to read: {:?}", room.only_plain_files("out"));
    // What stays possible and gives nothing to take away: code of the system
    // inside the wall, and names every program on the computer can read. On
    // Linux a second program is in the same empty network.
    let known = [
        "load_library",
        "list_the_programs",
        "name_the_user",
        // Its own folder is the script's to spoil: `only_plain_files` looks.
        "turn_the_folder_into_a_link",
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

/// What a five second clip takes: the start, and 150 times the middle frame.
fn clip_minutes(report: &Value) -> Option<f64> {
    let mut frames: Vec<f64> = report["frame_s"]
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    let start = report["blender_s"].as_f64()? - frames.iter().sum::<f64>();
    frames.sort_by(f64::total_cmp);
    let middle = *frames.get(frames.len() / 2)?;
    Some(((start + 150.0 * middle) / 6.0).round() / 10.0)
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

    #[cfg(unix)]
    #[test]
    fn a_folder_turned_into_a_link_is_not_read() {
        let base = std::env::temp_dir().join(format!("blender-probe-{}", std::process::id()));
        let room = Room::new(&base.join("room")).unwrap();
        assert!(room.only_plain_files("built").is_ok());
        fs::remove_dir(room.root.join("built")).unwrap();
        std::os::unix::fs::symlink(&base, room.root.join("built")).unwrap();
        assert!(room.only_plain_files("built").is_err());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_clip_is_the_start_and_150_middle_frames() {
        let report = json!({ "blender_s": 20.0, "frame_s": [6.0, 2.0, 2.0] });
        assert_eq!(clip_minutes(&report), Some(5.2));
        assert_eq!(clip_minutes(&json!({ "frame_s": [] })), None);
    }

    #[test]
    fn the_long_path_prefix_goes() {
        assert_eq!(plain(PathBuf::from(r"\\?\C:\a")), PathBuf::from(r"C:\a"));
        assert_eq!(plain(PathBuf::from("/a")), PathBuf::from("/a"));
    }
}
