//! A browser that fails its test on purpose (#740): started by the filmer
//! as if it were one, with a file beside it that names how to fail and the
//! real browser to start where one is needed. Never shipped.

use std::ffi::OsString;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

fn main() -> ExitCode {
    let me = std::env::current_exe().expect("this program has a path");
    let how = std::fs::read_to_string(me.with_extension("how")).expect("the file beside it");
    let (how, real) = how.split_once('\n').expect("how, then the real browser");
    let mut arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match how {
        "ends" => return ExitCode::from(7),
        "never answers" => {
            std::thread::sleep(Duration::from_secs(120));
            return ExitCode::SUCCESS;
        }
        "draws no page" | "is itself" => {}
        "draws other typefaces" => arguments.push("--disable-remote-fonts".into()),
        // As one that does not know the flags would: it says nothing.
        "has a network" => arguments.retain(|argument| {
            let argument = argument.to_string_lossy();
            !["--host-resolver", "--proxy", "--webrtc", "--force-webrtc"]
                .iter()
                .any(|flag| argument.starts_with(flag))
        }),
        other => panic!("no such way to fail: {other}"),
    }
    // The pipes are inherited, as they are by the browser itself.
    let mut browser = Command::new(real)
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the real browser starts");
    let profile = arguments
        .iter()
        .find_map(|argument| argument.to_str()?.strip_prefix("--user-data-dir="))
        .expect("a profile")
        .to_owned();
    while browser.try_wait().expect("the browser's state").is_none() {
        if how == "draws no page" {
            end_pages(&profile);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    ExitCode::SUCCESS
}

/// Ends the processes the browser of `profile` draws its pages in.
fn end_pages(profile: &str) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        ProcessRefreshKind::new().with_cmd(UpdateKind::Always),
    );
    let mut ours: Vec<_> = system
        .processes()
        .iter()
        .filter(|(_, process)| {
            process
                .cmd()
                .iter()
                .any(|argument| argument.to_string_lossy().contains(profile))
        })
        .map(|(id, _)| *id)
        .collect();
    // A page's process may not name the profile: it is one its parents do.
    loop {
        let more: Vec<_> = system
            .processes()
            .iter()
            .filter(|(id, process)| {
                !ours.contains(id)
                    && process
                        .parent()
                        .is_some_and(|parent| ours.contains(&parent))
            })
            .map(|(id, _)| *id)
            .collect();
        if more.is_empty() {
            break;
        }
        ours.extend(more);
    }
    for id in ours {
        if let Some(process) = system.process(id)
            // Some systems give the whole command line as one argument.
            && process
                .cmd()
                .iter()
                .any(|argument| argument.to_string_lossy().contains("--type=renderer"))
        {
            process.kill();
        }
    }
}
