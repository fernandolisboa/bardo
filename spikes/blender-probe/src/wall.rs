//! Starting Blender with or without the sandbox: bubblewrap on Linux, an
//! AppContainer with no capabilities on Windows. Both give what the program
//! printed.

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

/// Blender's folder, the system's libraries and `room` to read, only the
/// `open` folders of the room to write (its results and its scratch), no
/// network, an environment of its own. Never the room itself: what the probe
/// writes there afterwards, outside the wall, could otherwise be turned into a
/// link to any file of the user's.
///
/// `blind` is for Windows: here the display is not in the sandbox at all.
#[cfg(not(windows))]
pub fn closed(
    exe: &Path,
    words: &[String],
    room: &Path,
    open: [&str; 2],
    _blind: bool,
) -> Result<String> {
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
    for folder in open {
        command
            .arg("--bind")
            .arg(room.join(folder))
            .arg(room.join(folder));
    }
    command.args(["--setenv", "PATH", "/usr/bin:/bin", "--setenv", "HOME"]);
    command
        .arg(room.join(open[1]))
        .args(["--setenv", "TMPDIR"])
        .arg(room.join(open[1]));
    command.arg(exe).args(words);
    let output = command.output().context("starting bubblewrap")?;
    let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(log)
}

/// An AppContainer of its own for this run, with no capability, holding one
/// process: born in a job that ends with this program, refused any child, and
/// when `blind` in a window station of its own, away from the user's screen.
#[cfg(windows)]
pub fn closed(
    exe: &Path,
    words: &[String],
    room: &Path,
    open: [&str; 2],
    blind: bool,
) -> Result<String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    use win_custody::{
        AppContainerAccess, AppContainerProfile, Job, JobLimits, Launch, WaitOutcome,
        anonymous_pipe, read_to_end_bounded,
    };

    const LOG_LIMIT: usize = 1024 * 1024;

    // A new container each time: what a script keeps in its container's own
    // folder or registry must not be there for the next one.
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let profile = AppContainerProfile::create_or_open(
        &format!("Bardo.BlenderProbe.{now}"),
        "Bardo Blender probe",
        "One run of a scene",
    )?;
    anyhow::ensure!(profile.was_created(), "the container was not new");
    let home = exe.parent().context("Blender's folder")?;
    let opened = profile.ensure_path_access(home, AppContainerAccess::ReadExecute)?;
    println!("Blender's folder had to be opened: {opened}");
    profile.grant_path(room, AppContainerAccess::ReadExecute)?;
    for folder in open {
        profile.grant_path(room.join(folder), AppContainerAccess::ReadWrite)?;
    }
    let job = Job::create(
        &JobLimits::new()
            .kill_on_close(true)
            .die_on_unhandled_exception(true)
            .active_processes(1)
            .job_memory(12 * 1024 * 1024 * 1024),
    )?;
    let (output, child_output) = anonymous_pipe()?;
    let station = if blind {
        Some(Station::new(home, &profile.sid_string()?)?)
    } else {
        None
    };
    let mut launch = Launch::new(exe);
    if let Some(station) = &station {
        launch.desktop(&station.name);
    }
    launch
        .args(words)
        .current_dir(room.join(open[1]))
        .stdout(&child_output)
        .stderr(&child_output)
        .app_container(&profile)
        .env_clear();
    // Blender's own environment, not this program's.
    for name in ["SystemRoot", "SystemDrive", "windir", "ProgramData"] {
        if let Some(value) = std::env::var_os(name) {
            launch.env(name, value);
        }
    }
    for name in [
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "BLENDER_USER_RESOURCES",
    ] {
        launch.env(name, room.join(open[1]));
    }
    let child = launch.spawn_in_job(&job)?;
    drop(launch);
    drop(child_output);
    let reader = std::thread::spawn(move || read_to_end_bounded(&output, LOG_LIMIT));
    let ended = child.wait(Some(LIMIT))?;
    if matches!(ended, WaitOutcome::TimedOut) {
        job.terminate(1)?;
    }
    let bytes = reader.join().ok().context("reading the log")??;
    let mut log = String::from_utf8_lossy(&bytes).into_owned();
    log.push_str(&format!("\nended: {ended:?} {:?}\n", child.exit_code()?));
    drop(job);
    profile.delete()?;
    Ok(log)
}

/// `station.py` at work, outside the sandbox. It ends when this is dropped.
#[cfg(windows)]
struct Station {
    name: String,
    keeper: std::process::Child,
}

#[cfg(windows)]
impl Station {
    fn new(home: &Path, sandbox: &str) -> Result<Station> {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;

        let mut keeper = Command::new(python(home)?)
            .args(["-I", "-c", include_str!("../station.py"), sandbox])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("starting station.py")?;
        let mut name = String::new();
        let told = keeper.stdout.take().context("station.py's answer")?;
        BufReader::new(told).read_line(&mut name)?;
        let name = name.trim().to_owned();
        let station = Station { name, keeper };
        anyhow::ensure!(!station.name.is_empty(), "no window station");
        Ok(station)
    }
}

#[cfg(windows)]
impl Drop for Station {
    fn drop(&mut self) {
        drop(self.keeper.stdin.take());
        let _ = self.keeper.wait();
    }
}

/// The Python that comes with Blender, in the folder named by its version.
#[cfg(windows)]
fn python(home: &Path) -> Result<std::path::PathBuf> {
    std::fs::read_dir(home)?
        .filter_map(|entry| Some(entry.ok()?.path().join("python/bin/python.exe")))
        .find(|path| path.is_file())
        .context("Blender's own Python")
}
