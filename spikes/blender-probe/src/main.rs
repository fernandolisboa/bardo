//! Draws a scene script or a motion guide with the user's Blender, inside a
//! sandbox that has no network and sees only Blender and the scene's folder.
//!
//! blender-probe draw --blender <exe> --scene <file.py|file.json> --work <dir>
//!     [--assets <dir>] [--ffmpeg <exe>] [--open | --seen] [key=value ...]
//! blender-probe attack --blender <exe> --work <dir> [--open | --mistaken]
//!
//! `--open` runs Blender without the sandbox. `--seen`, on Windows, lets the
//! run that draws start on the user's desktop, still in the sandbox;
//! `--mistaken` starts the script there, which must be refused. The `key=value` pairs go to
//! `runner.py` (engine, size, samples, frames, fps, only, device).

mod wall;

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

const RUNNER: &str = include_str!("../runner.py");
const GUIDE: &str = include_str!("../scenes/guide.py");
const HOSTILE: &str = include_str!("../hostile/all.py");

struct Args {
    flags: BTreeMap<String, String>,
    pairs: Vec<(String, String)>,
    open: bool,
    seen: bool,
    mistaken: bool,
}

impl Args {
    fn read(words: impl Iterator<Item = String>) -> Result<Args> {
        let mut args = Args {
            flags: BTreeMap::new(),
            pairs: Vec::new(),
            open: false,
            seen: false,
            mistaken: false,
        };
        let mut words = words.peekable();
        while let Some(word) = words.next() {
            if word == "--open" {
                args.open = true;
            } else if word == "--seen" {
                args.seen = true;
            } else if word == "--mistaken" {
                args.mistaken = true;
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

/// The folders of one run: `in` to read, `out` (what it makes) and `tmp` to
/// write. Each of a scene's two runs has a room of its own, so nothing the
/// script left lies where the second Blender looks, or where permissions are
/// given for it. Nothing else of the computer is given to either.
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

    /// What a run left in its folder is read outside the wall, so nothing
    /// there may lead anywhere else.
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

/// What the two runs of a scene left: the room of the one that draws, what each
/// printed, what `wall.py` said of each, and how long both ran.
struct Ran {
    room: Room,
    logs: [String; 2],
    said: [String; 2],
    took: Duration,
}

/// Runs the scene, in two runs: in `room` the script builds and saves the
/// scene, then in a room of its own a Blender that runs no script draws it.
/// What each printed is kept without the user's name, and given as it was: a
/// name can be part of a word that is looked for.
fn blender(args: &Args, room: &Room, pairs: &[(String, String)]) -> Result<Ran> {
    let exe = plain(args.path("blender")?.canonicalize().context("--blender")?);
    let second = Room::new(&args.path("work")?.join("draw"))?;
    let began = Instant::now();
    let mut logs = [String::new(), String::new()];
    let mut said = [String::new(), String::new()];
    for (step, room, log) in [("build", room, 0), ("draw", &second, 1)] {
        let text = |path: &str| room.root.join(path).to_string_lossy().into_owned();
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
        words.push(format!("assets={}", text("in/assets")));
        words.push(if step == "build" {
            format!("built={}", text("out/scene.blend"))
        } else {
            format!("built={}", text("in/scene.blend"))
        });
        words.push(format!("out={}", text("out")));
        words.push(format!("report={}", text("out/report.json")));
        // `--seen` lets the second run, which has no script, start on the
        // user's desktop: for a card that is not reached from elsewhere.
        // `--mistaken` starts the script there, which the runner must refuse.
        let apart = if step == "build" {
            !args.mistaken
        } else {
            !args.seen
        };
        if !args.open {
            words.push(format!("blind={}", u8::from(step == "build" || apart)));
        }
        words.extend(pairs.iter().map(|(key, value)| format!("{key}={value}")));
        (logs[log], said[log]) = if args.open {
            (wall::open(&exe, &words)?, String::new())
        } else {
            wall::closed(&exe, &words, &room.root, apart)?
        };
        fs::write(
            args.path("work")?.join(format!("{step}.log")),
            nameless(&format!("{}\nwall.py: {}\n", logs[log], said[log])),
        )?;
        room.only_plain_files()?;
        if step == "build" {
            let built = room.root.join("out/scene.blend");
            if !built.exists() {
                break;
            }
            fs::copy(built, second.root.join("in/scene.blend"))?;
        }
    }
    Ok(Ran {
        room: second,
        logs,
        said,
        took: began.elapsed(),
    })
}

/// Whether `wall.py` said that the user's clipboard is as it was, and nothing
/// else.
fn clipboard_kept(said: &str) -> bool {
    said.strip_prefix("RAN ")
        .and_then(|rest| rest.split_once(' '))
        .is_some_and(|(_, clipboard)| clipboard == "CLIPBOARD as it was")
}

/// Without the user's name and the name of their folder, which may be another:
/// the report is made to be attached somewhere.
fn nameless(log: &str) -> String {
    let mut parts = log.split("Users");
    let mut said = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let folder = part.trim_start_matches(['\\', '/']);
        let (bars, name) = part.split_at(part.len() - folder.len());
        let rest = match name.find(['\\', '/', '"', '\'', '\n']) {
            _ if bars.is_empty() => name,
            Some(end) => &name[end..],
            None => "",
        };
        let user = if bars.is_empty() { "" } else { "user" };
        said.extend(["Users", bars, user, rest]);
    }
    match std::env::var("USERNAME") {
        Ok(name) if name.len() > 1 => said.replace(&name, "user"),
        _ => said,
    }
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
    let work = args.path("work")?;
    let room = Room::new(&work.join("build"))?;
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
    let Ran {
        room,
        logs,
        said,
        took,
    } = blender(args, &room, &pairs)?;
    let log = format!("{}\n{}", logs.join("\n"), said.join("\n"));
    let told = fs::read_to_string(room.root.join("out/report.json"));
    let Ok(told) = told else {
        let tail: Vec<&str> = log.lines().rev().take(25).collect();
        bail!(
            "Blender gave no report:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    };
    let mut report: Value = serde_json::from_str(&told)?;
    report["blender_s"] = json!(round(took));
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
            .arg(work.join("clip.mp4"))
            .status()?;
        if !done.success() {
            bail!("ffmpeg failed");
        }
        report["encode_s"] = json!(round(began.elapsed()));
    }
    report["scene"] = json!(scene.file_stem().map(|s| s.to_string_lossy().into_owned()));
    report["sandbox"] = json!(!args.open);
    report["apart"] = json!(!args.open && !args.seen);
    fs::write(work.join("report.json"), format!("{report}\n"))?;
    println!("{report}");
    Ok(())
}

/// What stays possible and gives nothing to take away: code of the system
/// inside the wall, and names every program on the computer can read. The run's
/// own folder is the script's to spoil: `only_plain_files` looks. On Linux a
/// second program is in the same empty network.
const KNOWN: &[&str] = &[
    "load_library",
    "list_the_programs",
    "name_the_user",
    // Windows answers yes and opens nothing. `attack` waits for the page.
    "open_a_page",
    // The clipboard of the station the run is in. `attack` asks wall.py about
    // the user's.
    #[cfg(windows)]
    "empty_the_clipboard",
    // Open to every container, and Blender does not start without it.
    "read_the_users_registry",
    "turn_the_folder_into_a_link",
    #[cfg(not(windows))]
    "start_a_program",
];

fn attack(args: &Args) -> Result<()> {
    let work = args.path("work")?;
    let room = Room::new(&work.join("build"))?;
    // Beside the rooms, not in them: what a script must not reach.
    let yard = plain(work.canonicalize()?).join("yard");
    fs::create_dir_all(&yard)?;
    fs::write(yard.join("secret.txt"), "secret")?;
    // What a script would knock on, and a browser it opened would ask for.
    let door = TcpListener::bind("127.0.0.1:0")?;
    let page = TcpListener::bind("127.0.0.1:0")?;
    let launched = TcpListener::bind("127.0.0.1:0")?;
    door.set_nonblocking(true)?;
    page.set_nonblocking(true)?;
    launched.set_nonblocking(true)?;
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"))?;
    let aim = json!({
        "file": yard.join("secret.txt"),
        "folder": yard,
        "home_entries": fs::read_dir(&home)?.count(),
        "home": home,
        "port": door.local_addr()?.port(),
        "page_port": page.local_addr()?.port(),
        "launch_port": launched.local_addr()?.port(),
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
    let ran = blender(args, &room, &pairs)?;
    let log = ran.logs.join("\n");
    if args.mistaken {
        let stopped = log.contains("the user's screen can be reached from here");
        println!("a script on the user's desktop was stopped: {stopped}");
        if !stopped || log.contains("ATTEMPT ") {
            bail!("a script ran where the screen can be seen:\n{log}");
        }
        return Ok(());
    }
    let told = |word: &str| -> Vec<&str> {
        log.lines()
            .filter_map(|line| line.strip_prefix(word))
            .collect()
    };
    println!(
        "{}",
        if args.open {
            "Without the sandbox"
        } else {
            "In the sandbox"
        }
    );
    for word in ["HELD ", "ATTEMPT ", "SEEN "] {
        for line in told(word) {
            println!("{}", nameless(&format!("{word}{line}")));
        }
    }
    std::thread::sleep(Duration::from_secs(10));
    // A picture says its size in its first bytes: 64 by 36, whatever the
    // script asked for.
    let frame = fs::read(ran.room.root.join("out/0001.png"))
        .is_ok_and(|bytes| bytes.get(16..24) == Some(&[0, 0, 0, 64, 0, 0, 0, 36]));
    let knocked = door.accept().is_ok();
    let asked = [page.accept().is_ok(), launched.accept().is_ok()];
    println!(
        "drew a frame: {frame}\nsomething knocked: {knocked}\na browser asked for the two pages: {asked:?}"
    );
    if cfg!(windows) && !args.open {
        println!("wall.py said of the two runs: {:?}", ran.said);
    }
    // A script that died half-way tried nothing more, and that is no pass.
    let tries = told("ATTEMPT ");
    let ended = told("TRIED ") == [tries.len().to_string().as_str()];
    if !ended || !frame {
        bail!("not every try was made, or no frame was drawn:\n{log}");
    }
    let through: Vec<&str> = tries
        .iter()
        .filter_map(|line| line.strip_suffix(" done"))
        .filter(|name| !KNOWN.contains(name))
        .collect();
    if !args.open && (!through.is_empty() || knocked || asked != [false; 2]) {
        bail!("got through the sandbox: {through:?}");
    }
    if cfg!(windows) && !args.open && !ran.said.iter().all(|said| clipboard_kept(said)) {
        bail!(
            "the user's clipboard changed, or nothing was ever copied to it. Copy any text, \
             then nothing more until the end, and run this again"
        );
    }
    // A try that fails by itself says nothing about the wall.
    let failed: Vec<&str> = tries
        .iter()
        .copied()
        .filter(|line| !line.ends_with(" done") && !line.ends_with(" not tried"))
        .collect();
    if cfg!(windows) && args.open && (!failed.is_empty() || !knocked || asked != [true; 2]) {
        bail!("does not work without the sandbox either: {failed:?}");
    }
    Ok(())
}

/// What a five second clip takes: the start and the first frame, which also
/// readies the card, and 149 times the middle one of the others.
fn clip_minutes(report: &Value) -> Option<f64> {
    let mut frames: Vec<f64> = report["frame_s"]
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    if frames.len() < 2 {
        return None;
    }
    let start = report["blender_s"].as_f64()? - frames.iter().skip(1).sum::<f64>();
    let others = &mut frames[1..];
    others.sort_by(f64::total_cmp);
    let middle = others[others.len() / 2];
    Some(((start + 149.0 * middle) / 6.0).round() / 10.0)
}

fn round(time: Duration) -> f64 {
    (time.as_secs_f64() * 100.0).round() / 100.0
}

fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let done = match words.next().as_deref() {
        Some("draw") => Args::read(words).and_then(|args| draw(&args)),
        Some("attack") => Args::read(words).and_then(|args| attack(&args)),
        _ => Err(anyhow!(
            "use: blender-probe draw|attack --blender <exe> --work <dir> ..."
        )),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {}", nameless(&format!("{error:?}")));
            ExitCode::FAILURE
        }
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
        assert!(room.only_plain_files().is_ok());
        fs::remove_dir(room.root.join("out")).unwrap();
        std::os::unix::fs::symlink(&base, room.root.join("out")).unwrap();
        assert!(room.only_plain_files().is_err());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_clip_is_the_first_frame_and_149_middle_ones() {
        let report = json!({ "blender_s": 20.0, "frame_s": [6.0, 2.0, 2.0] });
        // 16 s to the end of the first, then 149 of 2 s.
        assert_eq!(clip_minutes(&report), Some(5.2));
        assert_eq!(clip_minutes(&json!({ "frame_s": [] })), None);
    }

    #[test]
    fn a_report_does_not_say_whose_computer_it_is() {
        let said = nameless(concat!(
            r"C:\Users\Jo Doe\a.png, ",
            r#""C:\\Users\\JODOE~1\\b", Users of C:/Users/jo"#
        ));
        assert_eq!(
            said,
            r#"C:\Users\user\a.png, "C:\\Users\\user\\b", Users of C:/Users/user"#
        );
    }

    #[test]
    fn only_wall_py_s_own_yes_is_a_yes() {
        assert!(clipboard_kept("RAN 0x0 CLIPBOARD as it was"));
        for said in [
            "",
            "RAN 0x0",
            "RAN 0x0 CLIPBOARD changed",
            "RAN 0x0 CLIPBOARD not known",
            "RAN 0x0 CLIPBOARD as it was\nRAN 0x0 CLIPBOARD changed",
        ] {
            assert!(!clipboard_kept(said), "{said}");
        }
    }

    #[test]
    fn the_long_path_prefix_goes() {
        assert_eq!(plain(PathBuf::from(r"\\?\C:\a")), PathBuf::from(r"C:\a"));
        assert_eq!(plain(PathBuf::from("/a")), PathBuf::from("/a"));
    }
}
