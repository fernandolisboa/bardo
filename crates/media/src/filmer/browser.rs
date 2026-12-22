//! A browser started for a job and ended with it: its command line, the
//! pipes it is driven through, its throwaway profile, and everything it
//! started.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::lock;
use super::wire::{CallError, Stop, Wire};
use super::{BrowserFailure, Step};

/// How long a browser that was asked to close has to do it.
const GOODBYE: Duration = Duration::from_secs(3);

/// How long the system may hold a profile's files after the browser ended.
const RELEASE: Duration = Duration::from_secs(10);

/// What every browser is started with but its pipes and its profile.
const FLAGS: &[&str] = &[
    "--headless=new",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-domain-reliability",
    "--disable-breakpad",
    "--disable-crash-reporter",
    "--no-pings",
    "--mute-audio",
    "--hide-scrollbars",
    // The same pixels on every computer: drawn by the processor, in sRGB,
    // letters neither hinted nor coloured at the edges.
    "--disable-gpu",
    "--force-color-profile=srgb",
    "--force-device-scale-factor=1",
    "--font-render-hinting=none",
    "--disable-lcd-text",
    // A frame depends on its time alone, not on the frame before: no layer
    // moved by the compositor's own clock, no tile repainted only in part.
    "--disable-threaded-animation",
    "--disable-partial-raster",
    // Tabs side by side are all drawn, none is put to sleep.
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
];

/// The first guard: a browser with nowhere to connect to, this computer
/// included. The only one that held alone in the spike; the test every
/// browser takes tries it.
const NO_NETWORK: &[&str] = &[
    "--host-resolver-rules=MAP * ~NOTFOUND",
    "--proxy-server=http://127.0.0.1:9",
    "--proxy-bypass-list=<-loopback>",
    "--webrtc-ip-handling-policy=disable_non_proxied_udp",
    "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
];

/// A browser under way. Dropping it ends it, all it started and its
/// profile.
pub struct Browser {
    child: Arc<Mutex<Child>>,
    #[cfg(windows)]
    job: Option<win32job::Job>,
    wire: Option<Wire>,
    profile: Profile,
    /// As the browser names itself: `Edg/159.0.4012.5`.
    pub version: String,
    /// Its user agent, which names Opera.
    pub agent: String,
    stuck: bool,
}

/// Why a browser is not under way.
#[derive(Debug)]
pub enum StartError {
    Stopped,
    Failed(BrowserFailure),
}

impl Browser {
    /// Starts `program` with the network guard on, a profile of its own in
    /// `profiles`, and waits up to `patience` for its first answer.
    pub fn start(
        program: &Path,
        profiles: &Path,
        patience: Duration,
        stop: &Stop,
    ) -> Result<Browser, StartError> {
        Browser::start_with(NO_NETWORK, program, profiles, patience, stop)
    }

    /// One that can reach the network, to show that the ways out are real.
    #[cfg(test)]
    pub fn with_network(
        program: &Path,
        profiles: &Path,
        patience: Duration,
        stop: &Stop,
    ) -> Result<Browser, StartError> {
        Browser::start_with(&[], program, profiles, patience, stop)
    }

    fn start_with(
        network: &[&str],
        program: &Path,
        profiles: &Path,
        patience: Duration,
        stop: &Stop,
    ) -> Result<Browser, StartError> {
        let failed = |step, detail: String| StartError::Failed(BrowserFailure { step, detail });
        let profile = Profile::create(profiles)
            .map_err(|error| failed(Step::Start, format!("no folder for its profile: {error}")))?;
        let mut arguments: Vec<OsString> = vec![{
            let mut folder = OsString::from("--user-data-dir=");
            folder.push(profile.data());
            folder
        }];
        arguments.extend(FLAGS.iter().chain(network).map(OsString::from));
        let (child, wire) = pipes::spawn(program, arguments)
            .map_err(|error| failed(Step::Start, error.to_string()))?;
        let child = Arc::new(Mutex::new(child));
        // Joined right after the start: what the browser starts from then
        // on belongs to the job too. What it started before is looked for
        // when it ends.
        #[cfg(windows)]
        let job = kill_on_close(&lock(&child));
        #[cfg(windows)]
        let job = match job {
            Some(job) => Some(job),
            None => {
                let mut child = lock(&child);
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(Step::Start, "no job object to hold it".to_owned()));
            }
        };
        watch(&child, &wire);
        let answer = wire.call(None, "Browser.getVersion", json!({}), patience, stop);
        let ended = (answer == Err(CallError::Gone))
            .then(|| wait(&child, Duration::from_secs(2)))
            .flatten();
        let mut browser = Browser {
            child,
            #[cfg(windows)]
            job,
            wire: Some(wire),
            profile,
            version: String::new(),
            agent: String::new(),
            stuck: false,
        };
        match answer {
            Ok(answer) => {
                let text = |name: &str| answer[name].as_str().unwrap_or_default().to_owned();
                browser.version = text("product");
                browser.agent = text("userAgent");
                Ok(browser)
            }
            Err(error) => {
                browser.stuck = true;
                Err(match (error, ended) {
                    (CallError::Stopped, _) => StartError::Stopped,
                    (_, Some(status)) => {
                        failed(Step::Start, format!("it ended at once ({status})"))
                    }
                    (error, None) => failed(Step::Control, error.to_string()),
                })
            }
        }
    }

    pub fn wire(&self) -> &Wire {
        self.wire
            .as_ref()
            .expect("kept until the browser is dropped")
    }

    /// Marks the browser as one not to wait for: it is ended, not asked.
    pub fn give_up(&mut self) {
        self.stuck = true;
        self.wire().hang_up();
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(wire) = self.wire.take() {
            if !self.stuck {
                let _ = wire.call(None, "Browser.close", json!({}), GOODBYE, &Stop::new(false));
                wait(&self.child, GOODBYE);
            }
            wire.hang_up();
        }
        {
            let mut child = lock(&self.child);
            let _ = child.kill();
            let _ = child.wait();
        }
        // Closing the job ends every process in it.
        #[cfg(windows)]
        drop(self.job.take());
        end_strays(&self.profile.data());
        // The profile goes with its field.
    }
}

/// Hangs up once the browser's process ended. Its end of the pipe would tell
/// as much, but on Windows a program Bardo happened to start in the same
/// moment may hold a copy of it.
fn watch(child: &Arc<Mutex<Child>>, wire: &Wire) {
    let (child, line) = (Arc::downgrade(child), wire.line());
    std::thread::spawn(move || {
        while let Some(child) = child.upgrade() {
            if !matches!(lock(&child).try_wait(), Ok(None)) {
                line.hang_up();
                return;
            }
            drop(child);
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

fn wait(child: &Mutex<Child>, limit: Duration) -> Option<std::process::ExitStatus> {
    let until = Instant::now() + limit;
    loop {
        match lock(child).try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            _ => return None,
        }
    }
}

#[cfg(windows)]
fn kill_on_close(child: &Child) -> Option<win32job::Job> {
    use std::os::windows::io::AsRawHandle as _;
    let mut info = win32job::ExtendedLimitInfo::new();
    info.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&info).ok()?;
    job.assign_process(child.as_raw_handle() as isize).ok()?;
    Some(job)
}

#[cfg(test)]
/// The processes whose command line names `folder`: a browser's own and
/// those of its helpers that keep something in its profile.
pub fn processes_of(folder: &Path) -> Vec<(u32, String)> {
    with_processes_of(folder, |_| {})
}

/// Ends what a browser started before it was in its job, if any is left.
pub(super) fn end_strays(folder: &Path) {
    with_processes_of(folder, |process| {
        process.kill();
    });
}

fn with_processes_of(folder: &Path, each: impl Fn(&sysinfo::Process)) -> Vec<(u32, String)> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let folder = folder.to_string_lossy();
    // The folder whole, itself or something in it, never one whose name
    // only begins the same.
    let named = |argument: &OsString| {
        let argument = argument.to_string_lossy();
        argument.match_indices(&*folder).any(|(at, _)| {
            let after = argument[at + folder.len()..].chars().next();
            after.is_none_or(|c| matches!(c, '/' | '\\' | '"' | ' '))
        })
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        ProcessRefreshKind::new().with_cmd(UpdateKind::Always),
    );
    let me = std::process::id();
    let mut found: Vec<_> = system
        .processes()
        .iter()
        .filter(|(id, process)| id.as_u32() != me && process.cmd().iter().any(named))
        .collect();
    // The browser itself before its helpers: on Windows each is ended by a
    // program of its own, one after the other, and a browser that outlives a
    // helper starts another.
    let helper = |argument: &OsString| argument.to_string_lossy().starts_with("--type=");
    found.sort_by_key(|(_, process)| process.cmd().iter().any(helper));
    found
        .into_iter()
        .map(|(id, process)| {
            each(process);
            (id.as_u32(), process.name().to_string_lossy().into_owned())
        })
        .collect()
}

/// A browser's empty profile: a folder of its own with the profile and a
/// lock file held while Bardo uses it, so that another Bardo on the same
/// computer never takes it for one left behind.
struct Profile {
    folder: PathBuf,
    lock: Option<File>,
}

const PREFIX: &str = "film-";
const LOCK: &str = "in-use";
const DATA: &str = "profile";

impl Profile {
    fn create(profiles: &Path) -> std::io::Result<Profile> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(profiles)?;
        let folder = loop {
            let count = COUNT.fetch_add(1, Ordering::Relaxed);
            let folder = profiles.join(format!("{PREFIX}{}-{count}", std::process::id()));
            match std::fs::create_dir(&folder) {
                Ok(()) => break folder,
                // One a killed Bardo of the same process id left.
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        };
        let mut profile = Profile { folder, lock: None };
        let made = File::create(profile.folder.join(LOCK)).and_then(|lock| {
            lock.lock()?;
            std::fs::create_dir(profile.data())?;
            Ok(lock)
        });
        match made {
            Ok(lock) => {
                profile.lock = Some(lock);
                Ok(profile)
            }
            Err(error) => Err(error),
        }
    }

    fn data(&self) -> PathBuf {
        self.folder.join(DATA)
    }
}

/// Removed on every way out, a browser that never started included.
impl Drop for Profile {
    fn drop(&mut self) {
        // The profile first, while it is still held as in use.
        let until = Instant::now() + RELEASE;
        let data = self.data();
        while std::fs::remove_dir_all(&data).is_err() && data.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.lock.take();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// How old a folder with no lock file has to be to count as left behind:
/// the time between making the folder and its lock is far shorter.
const UNLOCKED: Duration = Duration::from_secs(600);

/// Removes the profiles a Bardo that was killed left in `profiles`. Those
/// of a Bardo still running are held, and stay.
pub fn sweep(profiles: &Path) {
    let Ok(entries) = std::fs::read_dir(profiles) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX)
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        let folder = entry.path();
        let held = match File::open(folder.join(LOCK)) {
            Ok(lock) => {
                if lock.try_lock().is_err() {
                    continue;
                }
                Some(lock)
            }
            Err(_) => {
                let old = entry
                    .metadata()
                    .and_then(|data| data.modified())
                    .is_ok_and(|made| made.elapsed().is_ok_and(|age| age > UNLOCKED));
                if !old {
                    continue;
                }
                None
            }
        };
        // The profile's own folder, not the one around it: `film-7-1` also
        // begins the name of `film-7-10`. Held until it is gone.
        let data = folder.join(DATA);
        end_strays(&data);
        let _ = std::fs::remove_dir_all(&data);
        drop(held);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

/// Starting a program with two pipes it can speak the protocol through and
/// no other program can find. No unsafe code: on Windows the pipes are
/// made inheritable by `interprocess`, elsewhere the shell gives them the
/// numbers a browser expects.
#[cfg(windows)]
mod pipes {
    use super::*;
    use interprocess::os::windows::unnamed_pipe::CreationOptions;
    use std::os::windows::io::{AsHandle, AsRawHandle, OwnedHandle};

    pub fn spawn(program: &Path, arguments: Vec<OsString>) -> std::io::Result<(Child, Wire)> {
        let (our_writer, their_reader) = CreationOptions::new().inheritable(true).create()?;
        let (their_writer, our_reader) = CreationOptions::new().inheritable(true).create()?;
        // For the moment until the browser has started, a program another
        // thread of Bardo starts inherits them too (ffmpeg, a plan run):
        // one of Bardo's own choosing, which knows nothing of them.
        //
        // Bardo's own ends are kept as copies no child inherits.
        let writer = private(&our_writer)?;
        let reader = private(&our_reader)?;
        drop((our_writer, our_reader));
        let number = |handle: &dyn AsNumber| handle.number();
        let mut command = crate::ffmpeg::hidden(Command::new(program));
        let child = command
            .args(arguments)
            .arg("--remote-debugging-pipe")
            .arg(format!(
                "--remote-debugging-io-pipes={},{}",
                number(&their_reader),
                number(&their_writer)
            ))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        drop((their_reader, their_writer));
        Ok((child, Wire::open(File::from(writer), File::from(reader))))
    }

    fn private(end: &impl AsHandle) -> std::io::Result<OwnedHandle> {
        end.as_handle().try_clone_to_owned()
    }

    trait AsNumber {
        fn number(&self) -> usize;
    }

    impl<T: AsHandle> AsNumber for T {
        fn number(&self) -> usize {
            self.as_handle().as_raw_handle() as usize
        }
    }
}

#[cfg(not(windows))]
mod pipes {
    use super::*;

    pub fn spawn(program: &Path, arguments: Vec<OsString>) -> std::io::Result<(Child, Wire)> {
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("exec \"$0\" \"$@\" 3<&0 4>&1 </dev/null >/dev/null 2>&1")
            .arg(program)
            .args(arguments)
            .args(["--remote-debugging-pipe", "about:blank"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let writer = child.stdin.take().expect("stdin is piped");
        let reader = child.stdout.take().expect("stdout is piped");
        Ok((child, Wire::open(writer, reader)))
    }
}
