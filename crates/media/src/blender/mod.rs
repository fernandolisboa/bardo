//! Draws a 3D scene with the Blender the user installed (#734, ADR-0067,
//! `docs/spec/3d-scenes.md`).
//!
//! A scene's script is a program, and hostile. Blender only ever runs behind
//! a wall ([`wall`]): in a sandbox with no network, out of reach of the
//! user's files and screen, with a folder of its own ([`room`]) and limits of
//! time, memory and disk. Two runs draw a scene. The *build* runs the script
//! and saves what it built; the *draw* opens that with every script off, in a
//! clean scene of Bardo's. What either leaves is read as hostile too
//! ([`results`]). There is no way to draw without the wall.

mod drawing;
mod finding;
mod results;
mod room;
#[cfg(test)]
mod tests;
mod trial;
mod wall;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::Duration;

pub use drawing::{Drawn, SinkMaker, Still, Stills};
pub use finding::{BlenderProgram, Version, found};
pub use results::Refused;
pub use trial::{DeviceTrial, Fault, Passed, Timed, Trial, TrialStep};

use crate::ffmpeg::{MediaError, Monitor};

/// What Cycles draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Device {
    Optix,
    Cuda,
    Hip,
    OneApi,
    Processor,
}

impl Device {
    /// In the order an automatic choice takes them.
    pub const ALL: [Device; 5] = [
        Device::Optix,
        Device::Cuda,
        Device::Hip,
        Device::OneApi,
        Device::Processor,
    ];

    /// As Blender names it.
    pub fn code(self) -> &'static str {
        match self {
            Device::Optix => "OPTIX",
            Device::Cuda => "CUDA",
            Device::Hip => "HIP",
            Device::OneApi => "ONEAPI",
            Device::Processor => "CPU",
        }
    }

    pub fn from_code(code: &str) -> Option<Device> {
        Device::ALL.into_iter().find(|device| device.code() == code)
    }

    /// As its maker writes it; the processor has no such name.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Device::Optix => Some("OptiX"),
            Device::Cuda => Some("CUDA"),
            Device::Hip => Some("HIP"),
            Device::OneApi => Some("oneAPI"),
            Device::Processor => None,
        }
    }
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("processor"))
    }
}

/// A device, and from where its test reached it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DrawsWith {
    pub device: Device,
    /// Drawing out of reach of the user's screen. Where a card is not reached
    /// from there, the draw alone goes without; the build never does.
    pub apart: bool,
}

/// A scene to draw: a script and what it may read.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    pub script: &'a str,
    /// Files put in the folder the script knows as `FILES`, by plain names
    /// of Bardo's own.
    pub files: &'a [(&'a str, &'a [u8])],
    pub size: (u32, u32),
    pub frames: u32,
    pub fps: u32,
    pub samples: u32,
}

/// How long the parts of a run may take. The defaults are the spec's; tests
/// shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// Starting and saying what is there.
    pub start: Duration,
    pub build: Duration,
    /// Each frame of a preview.
    pub still: Duration,
    /// The first frame of a clip, with Blender's start in it.
    pub first_on_a_card: Duration,
    pub first_on_the_processor: Duration,
    /// A frame may take ten times the slowest one before it, and never less
    /// than this.
    pub least: Duration,
    /// How long after the hostile script something may still knock.
    pub knock: Duration,
}

impl Default for Patience {
    fn default() -> Patience {
        Patience {
            start: Duration::from_secs(120),
            build: Duration::from_secs(120),
            still: Duration::from_secs(5 * 60),
            first_on_a_card: Duration::from_secs(10 * 60),
            first_on_the_processor: Duration::from_secs(2 * 60 * 60),
            least: Duration::from_secs(60),
            knock: Duration::from_secs(10),
        }
    }
}

/// Why this Blender does not draw on this computer: not a scene's fault.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("Blender {0} is not one Bardo draws with")]
    Unsupported(Version),
    /// Its folder has not all that its installer puts there.
    #[error("the Python that comes with Blender is not in its folder")]
    NotWhole,
    /// Bardo changes no permission of a folder it did not make.
    #[error("the wall cannot read Blender's folder; install Blender with its installer")]
    Closed,
    #[error("Blender did not start: {0}")]
    DidNotStart(String),
    /// Another program made the window station of this session.
    #[error("another program's window station lets no sandbox in")]
    StationClosed,
    #[error("the user's screen could be reached, so nothing was run")]
    ScreenInReach,
    #[error("the wall did not stand: {0}")]
    Wall(String),
    #[error("Blender finds no {0} here")]
    NoDevice(Device),
    #[error("Blender does not draw here: {0}")]
    DoesNotDraw(String),
    #[error("the disk is full")]
    DiskFull,
}

/// Why a scene cannot be drawn: its script's fault.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SceneFault {
    #[error("the script failed:\n{0}")]
    Script(String),
    #[error("the script did not finish in {} s", .0.as_secs())]
    TooLong(Duration),
    #[error("the scene has no camera")]
    NoCamera,
    #[error("a camera is of a kind that is not allowed")]
    OtherCamera,
    #[error("a shader has code of its own, which is not allowed")]
    OwnShader,
    #[error("the scene writes too much")]
    TooMuch,
    #[error("what the scene left is not taken: {0}")]
    Refused(#[from] Refused),
    #[error("frame {0} took too long to draw")]
    TooSlow(u32),
    #[error("Blender ended while drawing frame {0}:\n{1}")]
    EndsBlender(u32, String),
}

/// Why nothing was drawn. [`DrawError::CannotBeDrawn`] and
/// [`DrawError::CannotRun`] are a maker's two failures: the first is the
/// scene's fault, the second is not.
#[derive(Debug, thiserror::Error)]
pub enum DrawError {
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    CannotBeDrawn(#[from] SceneFault),
    #[error(transparent)]
    CannotRun(#[from] Failure),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("Bardo's own files: {0}")]
    Files(#[from] std::io::Error),
}

/// Runs the user's Blender, one run at a time.
pub struct Blenders {
    rooms: PathBuf,
    patience: Patience,
    /// Held while something is drawn or tested.
    busy: Mutex<()>,
}

impl Blenders {
    /// Whose runs have their folders in `rooms`, a folder of its own.
    pub fn new(rooms: PathBuf) -> Blenders {
        Blenders::with_patience(rooms, Patience::default())
    }

    #[doc(hidden)]
    pub fn with_patience(rooms: PathBuf, patience: Patience) -> Blenders {
        Blenders {
            rooms,
            patience,
            busy: Mutex::new(()),
        }
    }

    /// Removes what a Bardo that was killed left: folders of runs, and on
    /// Windows their containers. Those of a Bardo still running stay. It can
    /// take seconds when there is something to remove.
    pub fn sweep(&self) {
        room::sweep(&self.rooms);
    }

    fn bench<'a>(&'a self, blender: &'a BlenderProgram, monitor: &'a dyn Monitor) -> Bench<'a> {
        Bench {
            rooms: &self.rooms,
            patience: &self.patience,
            blender,
            monitor,
        }
    }

    /// Waits for the run before this one to end.
    fn turn(&self, monitor: &dyn Monitor) -> Result<MutexGuard<'_, ()>, DrawError> {
        loop {
            match self.busy.try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(turn)) => return Ok(turn.into_inner()),
                Err(TryLockError::WouldBlock) if monitor.should_stop() => {
                    return Err(DrawError::Cancelled);
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}

/// One Blender at work, and who may stop it.
struct Bench<'a> {
    rooms: &'a Path,
    patience: &'a Patience,
    blender: &'a BlenderProgram,
    monitor: &'a dyn Monitor,
}

/// What a test of a Blender was made with: one that passed is tested again
/// when this is another. Blender's program, Windows, the drivers of the
/// graphics cards, and Bardo's own wall and test.
pub fn fingerprint(blender: &BlenderProgram) -> String {
    let program = std::fs::metadata(&blender.path)
        .and_then(|held| Ok((held.len(), held.modified()?)))
        .map(|(length, at)| {
            let at = at
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            format!("{length} bytes of {at}")
        })
        .unwrap_or_default();
    format!(
        "{program}; {}; {}; {}",
        system(),
        drivers().join(", "),
        own_version()
    )
}

/// Another when an update of Bardo changed the wall or what tests it.
fn own_version() -> String {
    use sha2::Digest as _;
    let mut held = sha2::Sha256::new();
    for part in [
        wall::WALL,
        drawing::RUNNER,
        trial::HOSTILE,
        trial::MAP,
        include_str!("wall.rs"),
    ] {
        held.update(part);
    }
    held.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The system's name and version, with the updates it has.
fn system() -> String {
    #[cfg(windows)]
    {
        // `ver` alone tells the update too: Microsoft Windows [Version
        // 10.0.26300.8000].
        let windows = std::env::var_os("SystemRoot").unwrap_or_default();
        let program = Path::new(&windows).join("System32").join("cmd.exe");
        crate::ffmpeg::hidden(std::process::Command::new(program))
            .args(["/d", "/c", "ver"])
            .stdin(std::process::Stdio::null())
            .output()
            .map(|said| windows_of(&String::from_utf8_lossy(&said.stdout)))
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    sysinfo::System::long_os_version().unwrap_or_default()
}

/// Windows by the numbers `ver` says: the words around them are in the
/// language of the system, written in its own letters.
#[cfg(any(windows, test))]
fn windows_of(said: &str) -> String {
    let numbers = said
        .split(|letter: char| !letter.is_ascii_digit() && letter != '.')
        .find(|part| part.contains('.') && part.starts_with(|letter: char| letter.is_ascii_digit()))
        .unwrap_or_default();
    format!("Windows {numbers}").trim_end().to_owned()
}

/// Each graphics card with its driver's version.
fn drivers() -> Vec<String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let mut drivers: Vec<String> =
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::PRIMARY))
            .iter()
            .map(wgpu::Adapter::get_info)
            .filter(|card| card.device_type != wgpu::DeviceType::Cpu)
            .map(|card| {
                format!("{} {} {}", card.name, card.driver, card.driver_info)
                    .trim()
                    .to_owned()
            })
            .collect();
    drivers.sort();
    drivers.dedup();
    drivers
}

/// A name of Bardo's own for a file in a run's folder.
fn is_plain_name(name: &str) -> bool {
    !name.starts_with('.')
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}
