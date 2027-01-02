//! A stand-in `claude` for the plan-run tests (ADR-0060): it answers as
//! Claude Code does from recorded files kept beside it, and logs what it
//! was given. Tests copy it, under Claude Code's name, into a folder of
//! their own with one scenario's files:
//!
//! - `version.txt`: what `--version` prints;
//! - `auth-status.json` and `auth-status.exit`: what `auth status` prints,
//!   and its exit code (0 when the file is absent);
//! - `run.jsonl`: what a `-p` run prints, line by line, with directives:
//!   `#read-stdin` reads standard input to its end into `log/stdin.txt`,
//!   `#sleep <ms>` waits, `#child` starts a child of its own that writes
//!   its process id to `log/child.pid` and waits a long time, and
//!   `#exit <code>` ends the run there.
//!
//! It also stands in for the Antigravity command line (`agy`, #577):
//! `login --status` exits with `login-status.exit` (0 when absent),
//! `models` and `usage --json` print `models.txt` and `usage.json` and
//! exit with `models.exit` and `usage.exit`, and a run is one with
//! `--input-format`; it copies the file given to `--settings` to
//! `log/settings.json`, and the file given to `--json-schema` to
//! `log/schema.json` (#578).
//!
//! A `-p` run also writes its arguments to `log/args.txt` (one a line),
//! its environment to `log/env.txt` and the names in its working folder to
//! `log/cwd.txt`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let here = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    play(&here, &args);
}

/// Answers `args` from the files in `here`. The QA run's own program plays
/// it too, behind a `claude.cmd` (`bardo-e2e stand-in`).
pub fn play(here: &Path, args: &[String]) {
    let log = here.join("log");
    if args.first().map(String::as_str) == Some("--standin-child") {
        let _ = std::fs::create_dir_all(&log);
        let _ = std::fs::write(log.join("child.pid"), std::process::id().to_string());
        std::thread::sleep(Duration::from_secs(600));
        return;
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-v") {
        print!("{}", read(&here.join("version.txt")));
        return;
    }
    if args.first().map(String::as_str) == Some("auth") {
        print!("{}", read(&here.join("auth-status.json")));
        let code = read(&here.join("auth-status.exit"))
            .trim()
            .parse()
            .unwrap_or(0);
        std::process::exit(code);
    }
    let first = args.first().map(String::as_str);
    if first == Some("login") {
        print!("{}", read(&here.join("login-status.txt")));
        std::process::exit(exit_code(&here.join("login-status.exit")));
    }
    if first == Some("models") || first == Some("usage") {
        let (text, code) = if first == Some("models") {
            ("models.txt", "models.exit")
        } else {
            ("usage.json", "usage.exit")
        };
        print!("{}", read(&here.join(text)));
        std::process::exit(exit_code(&here.join(code)));
    }
    if !args
        .iter()
        .any(|arg| arg == "-p" || arg == "--input-format")
    {
        eprintln!("stand-in: unexpected arguments {args:?}");
        std::process::exit(2);
    }
    let _ = std::fs::create_dir_all(&log);
    let _ = std::fs::write(log.join("args.txt"), args.join("\n"));
    if let Some(at) = args.iter().position(|arg| arg == "--settings")
        && let Some(file) = args.get(at + 1)
    {
        let _ = std::fs::write(log.join("settings.json"), read(Path::new(file)));
    }
    if let Some(at) = args.iter().position(|arg| arg == "--json-schema")
        && let Some(file) = args.get(at + 1)
    {
        let _ = std::fs::write(log.join("schema.json"), read(Path::new(file)));
    }
    let env: Vec<String> = std::env::vars_os()
        .map(|(name, value)| format!("{}={}", name.to_string_lossy(), value.to_string_lossy()))
        .collect();
    let _ = std::fs::write(log.join("env.txt"), env.join("\n"));
    let names: Vec<String> = std::env::current_dir()
        .and_then(std::fs::read_dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let _ = std::fs::write(log.join("cwd.txt"), names.join("\n"));
    let mut out = std::io::stdout();
    for line in read(&here.join("run.jsonl")).lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("#read-line") => {
                // One control request, as Claude Code reads it before any
                // user message.
                let mut text = String::new();
                let _ = std::io::stdin().read_line(&mut text);
                let _ = std::fs::write(log.join("control.txt"), text);
            }
            Some("#read-stdin") => {
                // The marker first, then each byte as it comes: a run ended
                // while it reads still shows what reached it.
                let _ = std::fs::write(log.join("reading"), "");
                let _ = std::fs::write(log.join("stdin.txt"), "");
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .open(log.join("stdin.txt"))
                    .ok();
                let mut byte = [0u8; 1];
                let mut stdin = std::io::stdin();
                while let Ok(1) = stdin.read(&mut byte) {
                    if let Some(file) = file.as_mut() {
                        let _ = file.write_all(&byte);
                    }
                }
            }
            Some("#sleep") => {
                let ms = words.next().and_then(|ms| ms.parse().ok()).unwrap_or(0);
                std::thread::sleep(Duration::from_millis(ms));
            }
            Some("#child") => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe)
                        .arg("--standin-child")
                        .spawn();
                }
            }
            Some("#exit") => {
                let code = words.next().and_then(|code| code.parse().ok()).unwrap_or(0);
                let _ = out.flush();
                std::process::exit(code);
            }
            _ => {
                let _ = writeln!(out, "{line}");
                let _ = out.flush();
            }
        }
    }
}

fn exit_code(path: &Path) -> i32 {
    read(path).trim().parse().unwrap_or(0)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}
