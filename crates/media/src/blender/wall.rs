//! Starting Blender where it can do nothing but draw: through `wall.py` on
//! Windows, which says what the wall is made of; behind bubblewrap on Linux,
//! for development and tests. There is no other way to start it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, channel, sync_channel,
};
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::Failure;
use super::finding::BlenderProgram;
use super::room::{Full, Gauge, Room};

/// The log Bardo keeps of a run: half from its start, half from its end.
const LOG: usize = 1024 * 1024;
/// A line longer than this is cut.
const LINE: usize = 4 * 1024;
/// How long a run that was told to end has before its keeper is killed.
const GOODBYE: Duration = Duration::from_secs(10);
/// A run whose folder cannot be measured in this time is ended: a script can
/// hold a folder so that whoever looks into it waits for the script.
const UNMEASURED: Duration = Duration::from_secs(30);
/// A look at a run comes every moment. More than this between two is the
/// computer asleep, or Bardo at work on a frame.
const LONGEST_STEP: Duration = Duration::from_secs(1);

/// One run of Blender.
pub(super) struct Order<'a> {
    pub blender: &'a BlenderProgram,
    /// What Blender is started with.
    pub words: &'a [String],
    pub room: &'a Room,
    /// Out of reach of the user's screen. A drawing alone may go without,
    /// for a card that is not reached from there.
    #[cfg_attr(not(windows), expect(dead_code, reason = "no display is in there"))]
    pub apart: bool,
}

/// What `wall.py` says of a run, apart from what Blender prints, so that a
/// script cannot say it in its place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct Said {
    pub code: Option<u32>,
    /// `as it was`, `changed` or `not known`.
    pub clipboard: Option<String>,
    /// Whether Bardo made the window station, and not another program.
    pub own_station: Option<bool>,
    pub station_open: Option<bool>,
    pub removed: Option<bool>,
    pub closed: Option<String>,
    pub failed: Option<String>,
}

/// A run that ended by itself.
#[derive(Debug)]
pub(super) struct Ended {
    pub log: String,
    pub said: Said,
}

impl Ended {
    pub fn went_well(&self) -> bool {
        self.said.code == Some(0)
    }

    /// The last lines Blender printed.
    pub fn tail(&self) -> String {
        crate::ffmpeg::last_lines(&self.log, 12)
    }
}

/// Why a run did not get to its end.
#[derive(Debug)]
pub(super) enum Cut<E> {
    Stopped,
    TimeUp,
    /// The run wrote too much, or more than can be told, or the disk is
    /// full.
    Full(Full),
    /// Blender or its wall did not start.
    Failure(Failure),
    /// Whoever follows the run ended it.
    By(E),
}

/// Runs Blender in its wall until it ends, hears no `allowed` time any more,
/// writes too much, or `stop` asks. `follow` hears each line it prints as it
/// prints it, and may give it new time.
pub(super) fn run<E>(
    order: &Order<'_>,
    mut allowed: Duration,
    stop: &dyn Fn() -> bool,
    follow: &mut dyn FnMut(&str) -> Result<Option<Duration>, E>,
) -> Result<Ended, Cut<E>> {
    if let Some(full) = order.room.full() {
        return Err(Cut::Full(full));
    }
    let gauge = order
        .room
        .gauge()
        .map_err(|error| Cut::Failure(Failure::Wall(error.to_string())))?;
    let mut keeper = Keeper::start(order).map_err(Cut::Failure)?;
    let (sender, lines) = sync_channel(256);
    let printed = keeper.printed();
    let (keep, kept) = channel();
    // Neither thread is ever waited for without a limit: what they wait on is
    // in the run's hands.
    std::thread::spawn(move || {
        let _ = keep.send(follow_lines(printed, &sender));
    });
    let (measured, measures) = channel();
    let (over, until_over) = channel::<()>();
    std::thread::spawn(move || measure(&gauge, &measured, &until_over));
    // Both in time that passed here: a computer that slept did nothing in it,
    // and the run is not to blame.
    let (mut running, mut unmeasured) = (Duration::ZERO, Duration::ZERO);
    let mut at = Instant::now();
    let mut open = true;
    let cut = loop {
        let passed = at.elapsed().min(LONGEST_STEP);
        at = Instant::now();
        (running, unmeasured) = (running + passed, unmeasured + passed);
        match next(&lines, &mut open) {
            Some(line) => match follow(&line) {
                Ok(None) => {}
                Ok(Some(more)) => (allowed, running) = (more, Duration::ZERO),
                Err(why) => break Some(Cut::By(why)),
            },
            None if keeper.has_ended() && !open => break None,
            None => {}
        }
        if stop() {
            break Some(Cut::Stopped);
        }
        if running > allowed {
            break Some(Cut::TimeUp);
        }
        match measures.try_recv() {
            Ok(None) => unmeasured = Duration::ZERO,
            Err(TryRecvError::Empty) if unmeasured < UNMEASURED => {}
            Ok(Some(full)) => break Some(Cut::Full(full)),
            Err(_) => {
                let why = "what it wrote took too long to count".to_owned();
                break Some(Cut::Full(Full::Uncounted(why)));
            }
        }
    };
    drop(over);
    // What still waits to be told is not read any more.
    drop(lines);
    let said = keeper.end(order.room);
    let log = kept.recv_timeout(GOODBYE).unwrap_or_default();
    match (cut, said) {
        (Some(cut), _) => Err(cut),
        (None, Err(failure)) => Err(Cut::Failure(failure)),
        (None, Ok(said)) => Ok(Ended { log, said }),
    }
}

/// Measures the run each second until it is over.
fn measure(gauge: &Gauge, measured: &Sender<Option<Full>>, until_over: &Receiver<()>) {
    while until_over.recv_timeout(Duration::from_secs(1)) == Err(RecvTimeoutError::Timeout) {
        if measured.send(gauge.full()).is_err() {
            return;
        }
    }
}

/// The next line, or nothing within a moment.
fn next(lines: &Receiver<String>, open: &mut bool) -> Option<String> {
    const MOMENT: Duration = Duration::from_millis(50);
    if !*open {
        std::thread::sleep(MOMENT);
        return None;
    }
    match lines.recv_timeout(MOMENT) {
        Ok(line) => Some(line),
        Err(RecvTimeoutError::Timeout) => None,
        Err(RecvTimeoutError::Disconnected) => {
            *open = false;
            None
        }
    }
}

/// Hands on each line of `printed` and gives back what is kept of it all.
fn follow_lines(mut printed: impl Read, lines: &SyncSender<String>) -> String {
    let (mut head, mut tail) = (Vec::new(), std::collections::VecDeque::<u8>::new());
    let (mut line, mut heard) = (Vec::new(), true);
    let mut buffer = [0; 8 * 1024];
    let mut hand_on = |line: &mut Vec<u8>| {
        // A full queue keeps Blender waiting, not Bardo's memory filling.
        heard = heard
            && lines
                .send(String::from_utf8_lossy(line).trim_end().to_owned())
                .is_ok();
        line.clear();
    };
    loop {
        let read = match printed.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => &buffer[..read],
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let first = read.len().min(LOG / 2 - head.len());
        head.extend_from_slice(&read[..first]);
        tail.extend(&read[first..]);
        let over = tail.len().saturating_sub(LOG / 2);
        tail.drain(..over);
        for byte in read {
            match byte {
                b'\n' => hand_on(&mut line),
                _ if line.len() < LINE => line.push(*byte),
                _ => {}
            }
        }
    }
    if !line.is_empty() {
        hand_on(&mut line);
    }
    head.extend(tail);
    String::from_utf8_lossy(&head).into_owned()
}

/// The program that holds a run, ended with everything in it when dropped.
struct Keeper {
    child: Child,
    #[cfg(windows)]
    _job: win32job::Job,
    #[cfg(windows)]
    python: PathBuf,
}

impl Drop for Keeper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Keeper {
    fn printed(&mut self) -> std::process::ChildStderr {
        self.child.stderr.take().expect("the log is piped")
    }

    fn has_ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn wait(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let until = Instant::now() + limit;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => return None,
            }
        }
    }
}

pub(super) const WALL: &str = include_str!("wall.py");

#[cfg(windows)]
fn python(program: &Path) -> Command {
    let mut command = crate::ffmpeg::hidden(Command::new(program));
    command.args(["-I", "-c", WALL]);
    command
}

/// Half of the computer's memory, at most 16 GB, in MB.
#[cfg(windows)]
fn memory() -> u64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let half = system.total_memory() / 2;
    half.clamp(1 << 30, 16 << 30) >> 20
}

#[cfg(windows)]
impl Keeper {
    fn start(order: &Order<'_>) -> Result<Keeper, Failure> {
        use std::io::Write as _;
        use std::os::windows::io::AsRawHandle as _;

        let wall =
            |what: &str, error: &dyn std::fmt::Display| Failure::Wall(format!("{what}: {error}"));
        let python_program = order.blender.python().ok_or(Failure::NotWhole)?;
        order
            .room
            .name_container(&python_program)
            .map_err(|error| wall("its container's name was not written down", &error))?;
        let mut child = python(&python_program)
            .arg("run")
            .arg(&order.room.container)
            .arg(order.room.path())
            .arg(if order.apart { "1" } else { "0" })
            .arg(memory().to_string())
            .arg(&order.blender.path)
            .args(order.words)
            // Must not be seen from inside: the test looks for it.
            .env(super::trial::CANARY, "canary")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| wall("Blender's Python did not start", &error))?;
        // Joined before the program does anything: it waits for a line.
        let mut info = win32job::ExtendedLimitInfo::new();
        info.limit_kill_on_job_close();
        let held = win32job::Job::create_with_limit_info(&info).and_then(|job| {
            job.assign_process(child.as_raw_handle() as isize)?;
            Ok(job)
        });
        let job = match held {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(wall("no job object to hold it", &error));
            }
        };
        let mut keeper = Keeper {
            child,
            _job: job,
            python: python_program,
        };
        let input = keeper.child.stdin.as_mut().expect("its input is piped");
        input
            .write_all(b"go\n")
            .and_then(|()| input.flush())
            .map_err(|error| wall("it did not wait", &error))?;
        Ok(keeper)
    }

    /// Ends the run if it still goes, and tells what is said of it. Its
    /// container is gone after, or its name stays written down.
    fn end(mut self, room: &Room) -> Result<Said, Failure> {
        // The end of its input: it ends the run and removes the container.
        drop(self.child.stdin.take());
        let ended = self.wait(GOODBYE).is_some();
        if !ended {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let mut answer = String::new();
        if let Some(said) = self.child.stdout.take()
            && ended
        {
            let _ = said.take(64 * 1024).read_to_string(&mut answer);
        }
        let said: Result<Said, _> = serde_json::from_str(answer.trim());
        let gone = said
            .as_ref()
            .is_ok_and(|said| said.removed == Some(true) || said.closed.is_some());
        if gone || remove(&self.python, &room.container) {
            room.container_removed();
        }
        match said {
            Ok(Said {
                closed: Some(_), ..
            }) => Err(Failure::Closed),
            Ok(Said {
                failed: Some(why), ..
            }) => Err(Failure::Wall(why)),
            Ok(said) => Ok(said),
            Err(_) => Err(Failure::Wall("it ended without a word".to_owned())),
        }
    }
}

/// Removes a container by the name a run was given, with the Python of the
/// Blender it ran, or of another when that one is gone.
#[cfg(windows)]
pub(super) fn remove(program: &Path, container: &str) -> bool {
    if program.is_file() {
        return removed_with(program, container);
    }
    super::found()
        .iter()
        .filter_map(BlenderProgram::python)
        .any(|other| removed_with(&other, container))
}

#[cfg(windows)]
fn removed_with(program: &Path, container: &str) -> bool {
    python(program)
        .args(["remove", container])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|output| serde_json::from_slice::<Said>(&output.stdout).ok())
        .is_some_and(|said| said.removed == Some(true))
}

/// The folder Windows gives a container, which its run may write too.
#[cfg(windows)]
pub(super) fn container_folder(container: &str) -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join("Packages").join(container))
}

/// Blender's folder, the system's libraries and the room to read, only
/// `out` and `tmp` in it to write, no network, an environment of its own. The
/// display is not in there at all, so `apart` says nothing here; memory has
/// no limit.
#[cfg(not(windows))]
impl Keeper {
    fn start(order: &Order<'_>) -> Result<Keeper, Failure> {
        let home = order.blender.path.parent().ok_or(Failure::Closed)?;
        let room = order.room.path();
        let mut command = Command::new("bwrap");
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
            "/sys",
        ] {
            command.args(["--ro-bind-try", folder, folder]);
        }
        command.args(["--proc", "/proc", "--dev", "/dev"]);
        for device in [
            "/dev/dri",
            "/dev/nvidia0",
            "/dev/nvidiactl",
            "/dev/nvidia-uvm",
        ] {
            command.args(["--dev-bind-try", device, device]);
        }
        for folder in [home, &room] {
            command.arg("--ro-bind").arg(folder).arg(folder);
        }
        for folder in ["out", "tmp"] {
            let folder = room.join(folder);
            command.arg("--bind").arg(&folder).arg(&folder);
        }
        command.args(["--setenv", "PATH", "/usr/bin:/bin"]);
        for name in ["HOME", "TMPDIR"] {
            command.args(["--setenv", name]).arg(room.join("tmp"));
        }
        let child = command
            // Blender says most on its output, and its errors beside it.
            .args(["nice", "-n", "10", "sh", "-c", "exec \"$0\" \"$@\" >&2"])
            .arg(&order.blender.path)
            .args(order.words)
            .env(super::trial::CANARY, "canary")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| Failure::Wall(format!("bubblewrap did not start: {error}")))?;
        Ok(Keeper { child })
    }

    fn end(mut self, _: &Room) -> Result<Said, Failure> {
        let status = match self.has_ended() {
            true => self.wait(GOODBYE),
            false => None,
        };
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(Said {
            code: status.map(|status| status.code().map_or(u32::MAX, |code| code as u32)),
            ..Said::default()
        })
    }
}

#[cfg(not(windows))]
pub(super) fn remove(_: &Path, _: &str) -> bool {
    true
}

#[cfg(not(windows))]
pub(super) fn container_folder(_: &str) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_handed_on_and_a_flood_is_cut() {
        let mut printed = b"one\r\ntwo\n".to_vec();
        printed.extend(vec![b'x'; LINE * 3]);
        printed.extend(b"\nlast");
        let (sender, lines) = sync_channel(10);
        let log = follow_lines(printed.as_slice(), &sender);
        drop(sender);
        let lines: Vec<String> = lines.iter().collect();
        assert_eq!(lines[..2], ["one", "two"]);
        assert_eq!(lines[2].len(), LINE);
        assert_eq!(lines[3], "last");
        assert_eq!(log.len(), printed.len());

        let mut flood = b"first ".to_vec();
        flood.extend(vec![b'x'; LOG * 3]);
        flood.extend(b" end");
        let (sender, lines) = sync_channel(1);
        drop(lines);
        let log = follow_lines(flood.as_slice(), &sender);
        assert_eq!(log.len(), LOG);
        assert!(log.starts_with("first ") && log.ends_with(" end"));
    }

    #[test]
    fn what_the_wall_says_is_read_whole_or_not_at_all() {
        let said: Said = serde_json::from_str(
            r#"{"code": 0, "clipboard": "as it was", "own_station": true, "station_open": true, "removed": true}"#,
        )
        .unwrap();
        assert_eq!(said.code, Some(0));
        assert_eq!(said.own_station, Some(true));
        assert!(serde_json::from_str::<Said>("RAN 0x0").is_err());
    }
}
