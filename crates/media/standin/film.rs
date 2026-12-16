//! A stand-in for the C++ engine's `film.exe` (#623) for the tests of
//! `bardo_media::cpp_guide`: never shipped, the installer packages the
//! engine `cargo xtask build-motion-guide` builds. Tests copy it, under the
//! engine's name, into an engine folder of their own (`d3d11/`, `cpu/`)
//! with one scenario's files beside it:
//!
//! - `fail-start.txt`: printed on stderr, then it exits with 3 before any
//!   frame, as the Direct3D engine does without a usable device;
//! - `fail-after.txt`: a number of frames written before it exits with 1;
//! - `refuse.txt`: printed on stderr, then it exits with 2 before any
//!   frame, as the film does with a scene it cannot read;
//! - `hang.txt`: after its frames it waits that many milliseconds before
//!   it exits;
//! - `slow.txt`: milliseconds to wait before each frame;
//! - `adapter.txt`: printed after "Hardware adapter: " on stderr.
//!
//! It reads the scene as the real film does (`MOTION_GUIDE_SCENE`, `-` for
//! standard input), takes the real film's arguments (`first count pass
//! clean`) and writes `count` frames of 1920 × 1080 RGB, every byte of
//! frame `first + i` equal to `(first + i) % 251`. It logs its arguments to
//! `log/args.txt`, the scene to `log/scene.json` and the names in its
//! working folder to `log/cwd.txt`.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FRAME: usize = 1920 * 1080 * 3;

fn main() {
    let here = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let read = |name: &str| std::fs::read_to_string(here.join(name)).ok();
    let log = here.join("log");
    let _ = std::fs::create_dir_all(&log);

    let args: Vec<String> = std::env::args().skip(1).collect();
    let _ = std::fs::write(log.join("args.txt"), args.join("\n"));
    let mut cwd: Vec<String> = std::fs::read_dir(".")
        .map(|dir| {
            dir.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    cwd.sort();
    let _ = std::fs::write(log.join("cwd.txt"), cwd.join("\n"));

    let scene = match std::env::var("MOTION_GUIDE_SCENE").as_deref() {
        Ok("-") => {
            let mut text = String::new();
            let _ = std::io::stdin().read_to_string(&mut text);
            text
        }
        Ok(path) => std::fs::read_to_string(path).unwrap_or_default(),
        Err(_) => {
            eprintln!("Set MOTION_GUIDE_SCENE to a scene file");
            std::process::exit(2);
        }
    };
    let _ = std::fs::write(log.join("scene.json"), scene);

    if let Some(adapter) = read("adapter.txt") {
        eprintln!("Hardware adapter: {}", adapter.trim());
    }
    if let Some(message) = read("fail-start.txt") {
        eprintln!("{}", message.trim());
        std::process::exit(3);
    }
    if let Some(message) = read("refuse.txt") {
        eprintln!("{}", message.trim());
        std::process::exit(2);
    }
    let number = |i: usize| -> u32 { args.get(i).and_then(|a| a.parse().ok()).unwrap_or(0) };
    let (first, count) = (number(0), number(1));
    let fail_after: Option<u32> = read("fail-after.txt").and_then(|n| n.trim().parse().ok());
    let slow = read("slow.txt")
        .and_then(|ms| ms.trim().parse().ok())
        .map(Duration::from_millis);

    let mut out = std::io::stdout().lock();
    for i in 0..count {
        if fail_after == Some(i) {
            let _ = out.flush();
            eprintln!("Frame {}: Geometry failed", first + i);
            std::process::exit(1);
        }
        if let Some(pause) = slow {
            std::thread::sleep(pause);
        }
        let frame = vec![((first + i) % 251) as u8; FRAME];
        if out.write_all(&frame).is_err() {
            std::process::exit(1);
        }
    }
    let _ = out.flush();
    if let Some(ms) = read("hang.txt").and_then(|ms| ms.trim().parse().ok()) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
