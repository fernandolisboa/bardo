//! Starting Blender with or without the sandbox: bubblewrap on Linux, an
//! AppContainer on Windows (`wall.py`). Both give what the program
//! printed; `closed` also, apart from it, what `wall.py` says of the run
//! (nothing on Linux), so that a script cannot say it in its place.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

/// Longer than any clip here; a stuck script is stopped.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(3 * 3600);

/// As any program the user starts: every file, the network, the environment.
pub fn open(exe: &Path, words: &[String]) -> Result<String> {
    let output = Command::new(exe)
        .args(words)
        .output()
        .context("starting Blender")?;
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(log)
}

#[cfg(not(windows))]
const OPEN: [&str; 2] = ["out", "tmp"];

/// Blender's folder, the system's libraries and `room` to read, only the
/// `OPEN` folders of the room to write (its results and its scratch), no
/// network, an environment of its own. Never the room itself: what the probe
/// writes there afterwards, outside the wall, could otherwise be turned into a
/// link to any file of the user's.
///
/// `apart` is for Windows: here the display is not in the sandbox at all.
#[cfg(not(windows))]
pub fn closed(exe: &Path, words: &[String], room: &Path, _apart: bool) -> Result<(String, String)> {
    let home = exe.parent().context("Blender's folder")?;
    let mut command = Command::new("timeout");
    command.arg(LIMIT.as_secs().to_string()).arg("bwrap");
    command.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
    ]);
    for folder in [
        "/usr",
        "/lib",
        "/lib64",
        "/bin",
        "/etc/ld.so.cache",
        "/etc/fonts",
        "/etc/alternatives",
    ] {
        command.args(["--ro-bind-try", folder, folder]);
    }
    command.args([
        "--ro-bind-try",
        "/sys",
        "/sys",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
    ]);
    for device in [
        "/dev/dri",
        "/dev/nvidia0",
        "/dev/nvidiactl",
        "/dev/nvidia-uvm",
    ] {
        command.args(["--dev-bind-try", device, device]);
    }
    command.arg("--ro-bind").arg(home).arg(home);
    command.arg("--ro-bind").arg(room).arg(room);
    for folder in OPEN {
        command
            .arg("--bind")
            .arg(room.join(folder))
            .arg(room.join(folder));
    }
    command.args(["--setenv", "PATH", "/usr/bin:/bin", "--setenv", "HOME"]);
    command
        .arg(room.join("tmp"))
        .args(["--setenv", "TMPDIR"])
        .arg(room.join("tmp"));
    command.arg(exe).args(words);
    let output = command.output().context("starting bubblewrap")?;
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((log, String::new()))
}

/// Through `wall.py`, run by the Python that comes with Blender. Blender's log
/// is kept to its first megabyte; the clock ends `wall.py`, and Blender with it.
#[cfg(windows)]
pub fn closed(exe: &Path, words: &[String], room: &Path, apart: bool) -> Result<(String, String)> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    const LOG_LIMIT: u64 = 1024 * 1024;
    const MEMORY_GB: &str = "12";

    let home = exe.parent().context("Blender's folder")?;
    let mut keeper = Command::new(python(home)?)
        .args(["-I", "-c", include_str!("../wall.py")])
        .arg(room)
        .arg(if apart { "1" } else { "0" })
        .arg(MEMORY_GB)
        .arg(exe)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("starting wall.py")?;
    let mut said = keeper.stdout.take().context("wall.py's answer")?;
    let mut printed = keeper.stderr.take().context("Blender's log")?;
    let reader = std::thread::spawn(move || {
        let mut log = Vec::new();
        printed.by_ref().take(LOG_LIMIT).read_to_end(&mut log)?;
        std::io::copy(&mut printed, &mut std::io::sink())?;
        std::io::Result::Ok(log)
    });
    let began = Instant::now();
    while keeper.try_wait()?.is_none() {
        if began.elapsed() > LIMIT {
            keeper.kill()?;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let bytes = reader.join().ok().context("reading the log")??;
    let log = String::from_utf8_lossy(&bytes).into_owned();
    let mut answer = String::new();
    said.read_to_string(&mut answer)?;
    Ok((log, answer.trim().to_owned()))
}

/// The Python that comes with Blender, in the folder named by its version.
#[cfg(windows)]
fn python(home: &Path) -> Result<std::path::PathBuf> {
    std::fs::read_dir(home)?
        .filter_map(|entry| Some(entry.ok()?.path().join("python/bin/python.exe")))
        .find(|path| path.is_file())
        .context("Blender's own Python")
}
