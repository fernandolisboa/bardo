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

/// The folders of a room a script may write. Never the room itself: what the
/// probe writes there afterwards, outside the wall, could otherwise be turned
/// into a link to any file of the user's.
const OPEN: [&str; 2] = ["out", "tmp"];

/// Blender's folder, the system's libraries and `room` to read, only the
/// `OPEN` folders to write, no network, an environment of its own.
#[cfg(not(windows))]
pub fn closed(exe: &Path, words: &[String], room: &Path) -> Result<String> {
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
    Ok(log)
}

#[cfg(windows)]
pub fn closed(exe: &Path, words: &[String], room: &Path) -> Result<String> {
    use rappct::acl::{AccessMask, ResourcePath, grant_to_package};
    use rappct::launch::{JobLimits, launch_in_container_with_io};
    use rappct::{AppContainerProfile, LaunchOptions, SecurityCapabilitiesBuilder, StdioConfig};
    use std::ffi::OsString;
    use std::io::Read;

    /// FILE_GENERIC_READ | FILE_GENERIC_EXECUTE.
    const READ: AccessMask = AccessMask(0x0012_00A9);

    let profile = AppContainerProfile::ensure(
        "Bardo.BlenderProbe",
        "Bardo Blender probe",
        Some("Spike #483"),
    )?;
    let sid = &profile.sid;
    let home = exe.parent().context("Blender's folder")?;
    // Programs installed in Program Files can already be read by every
    // AppContainer; an unpacked zip has to be opened to this one.
    grant_to_package(ResourcePath::Directory(home.to_path_buf()), sid, READ)?;
    grant_to_package(ResourcePath::Directory(room.to_path_buf()), sid, READ)?;
    for folder in OPEN {
        grant_to_package(
            ResourcePath::Directory(room.join(folder)),
            sid,
            AccessMask::GENERIC_ALL,
        )?;
    }
    // No capability at all: no network, no loopback, no user library.
    let wall = SecurityCapabilitiesBuilder::new(sid).build()?;
    // Blender's own environment, not this program's.
    let mut env: Vec<(OsString, OsString)> = [
        "SystemRoot",
        "SystemDrive",
        "windir",
        "ComSpec",
        "PATH",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
        "ProgramData",
    ]
    .iter()
    .filter_map(|name| Some((OsString::from(name), std::env::var_os(name)?)))
    .collect();
    for name in [
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "BLENDER_USER_RESOURCES",
    ] {
        env.push((name.into(), room.join("tmp").into_os_string()));
    }
    let quoted = |word: &str| format!("\"{}\"", word.trim_end_matches('\\'));
    let line: Vec<String> = std::iter::once(quoted(&exe.to_string_lossy()))
        .chain(words.iter().map(|word| quoted(word)))
        .collect();
    let options = LaunchOptions {
        exe: exe.to_path_buf(),
        cmdline: Some(line.join(" ")),
        cwd: Some(room.join("tmp")),
        env: Some(env),
        stdio: StdioConfig::Pipe,
        suspended: false,
        join_job: Some(JobLimits {
            memory_bytes: None,
            cpu_rate_percent: None,
            kill_on_job_close: true,
        }),
        startup_timeout: None,
    };
    let mut child = launch_in_container_with_io(&wall, &options)?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let read = |pipe: Option<std::fs::File>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let (out, err) = (read(stdout), read(stderr));
    let code = child.wait(Some(LIMIT))?;
    let mut log = out.join().unwrap_or_default();
    log.push_str(&err.join().unwrap_or_default());
    log.push_str(&format!("\nexit code {code}\n"));
    Ok(log)
}
