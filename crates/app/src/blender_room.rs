//! Where 3D scenes are drawn (#734, ADR-0067, docs/spec/3d-scenes.md
//! § *Blender on this computer*): the user's own Blender behind its wall,
//! one for the whole app, and what this computer knows of it. The choices
//! and the test that passed belong to the computer: they are kept in a file
//! of its own beside Bardo's data, never in the database, a backup, a
//! package or the settings file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_domain::{DrawFinish, Make};
use bardo_media::blender::{
    BlenderProgram, Blenders, Device, DeviceTrial, DrawError, Drawn, DrawsWith, Failure, Fault,
    Passed, Scene, SinkMaker, Stills, Timed, Trial, TrialStep,
};
use bardo_media::ffmpeg::Monitor;
use bardo_storage::DataHome;
use serde::{Deserialize, Serialize};

/// Whether the installed Bardo offers 3D scenes. Off until something can be
/// drawn (#735): turning it on is that slice's, with the line about the tab
/// on the guide's Settings page.
pub(crate) const THREE_D_IN_RELEASES: bool = false;

/// Whether this copy of Bardo offers 3D scenes: Settings › 3D scenes with
/// its guide page, its tour and its place in the catalog. A copy that was
/// built and not installed does.
pub fn three_d_offered() -> bool {
    offered(
        THREE_D_IN_RELEASES || cfg!(debug_assertions),
        bardo_storage::data_home(),
    )
}

fn offered(on: bool, home: DataHome) -> bool {
    on || home == DataHome::Development
}

/// Where Blender is downloaded.
pub const BLENDER_URL: &str = "https://www.blender.org/download/";

/// Runs the user's Blender: [`Blenders`], and a fake in tests.
pub trait BlenderRunner: Send + Sync {
    /// The Blenders where its installer puts them, the one to take first.
    fn found(&self) -> Vec<BlenderProgram>;

    /// The one at a path the user picked; `None` when nothing is there.
    fn at(&self, path: &Path) -> Option<BlenderProgram>;

    fn test(
        &self,
        blender: &BlenderProgram,
        step: &dyn Fn(TrialStep),
        monitor: &dyn Monitor,
    ) -> Option<Trial>;

    /// What a test was made with: Blender, Windows and the drivers.
    fn fingerprint(&self, blender: &BlenderProgram) -> String;

    /// Frames of `scene`, drawn on their own.
    fn stills(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        frames: &[u32],
        monitor: &dyn Monitor,
    ) -> Result<Stills, DrawError>;

    /// The whole of `scene` into `sink`, its frames kept in the folder
    /// `kept` until then.
    fn clip(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        kept: &Path,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Drawn, DrawError>;

    /// Removes what the runs of a Bardo that was killed left.
    fn sweep(&self);
}

impl BlenderRunner for Blenders {
    fn found(&self) -> Vec<BlenderProgram> {
        bardo_media::blender::found()
    }

    fn at(&self, path: &Path) -> Option<BlenderProgram> {
        path.is_file().then(|| BlenderProgram::at(path))
    }

    fn test(
        &self,
        blender: &BlenderProgram,
        step: &dyn Fn(TrialStep),
        monitor: &dyn Monitor,
    ) -> Option<Trial> {
        Blenders::test(self, blender, step, monitor)
    }

    fn fingerprint(&self, blender: &BlenderProgram) -> String {
        bardo_media::blender::fingerprint(blender)
    }

    fn stills(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        frames: &[u32],
        monitor: &dyn Monitor,
    ) -> Result<Stills, DrawError> {
        Blenders::stills(self, blender, with, scene, frames, monitor)
    }

    fn clip(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        kept: &Path,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Drawn, DrawError> {
        Blenders::clip(self, blender, with, scene, kept, sink, monitor)
    }

    fn sweep(&self) {
        Blenders::sweep(self);
    }
}

/// A device the test drew on, as it is kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptDevice {
    /// As Blender names it: `OPTIX`.
    device: String,
    #[serde(default)]
    cards: Vec<String>,
    /// Reached without a look at the user's screen.
    apart: bool,
    /// Seconds a frame of the test map took; `None` when it did not pass.
    #[serde(default)]
    frame: Option<f64>,
}

/// A test that passed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct KeptTest {
    version: String,
    fingerprint: String,
    devices: Vec<KeptDevice>,
    report: String,
}

/// What the computer keeps of its Blenders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// The one the user picked; `None` is *Automatic*, the newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chosen: Option<PathBuf>,
    /// The device the user picked; `None` is *Automatic*.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    /// The Blenders that passed, by where they are.
    #[serde(default)]
    passed: BTreeMap<PathBuf, KeptTest>,
    /// The seconds a frame of a 3D scene took the last time, by what drew it
    /// and what it was ([`Pace::key`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    paces: BTreeMap<String, f64>,
}

/// What a frame of a 3D scene takes as long as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pace {
    pub device: Device,
    pub make: Make,
    pub finish: DrawFinish,
}

impl Pace {
    fn key(self) -> String {
        let make = match self.make {
            Make::Map => "map",
            Make::Model => "model",
        };
        let finish = match self.finish {
            DrawFinish::Full => "full",
            DrawFinish::Quick => "quick",
        };
        format!("{} {make} {finish}", self.device.code())
    }

    /// What it is taken to be before one was drawn here, from what a frame
    /// of the test map took: a relief map at 1920 x 1080 took a card 18
    /// times as long, and a processor 35.
    fn guess(self, test: Duration) -> Duration {
        let whole = match self.device {
            Device::Processor => test * 35,
            _ => test * 18,
        };
        match self.finish {
            DrawFinish::Full => whole,
            // A sixteenth of the light, and the same scene to get ready.
            DrawFinish::Quick => (whole / 16).max(LEAST_FRAME),
        }
    }
}

/// No frame takes less, whatever is in it.
const LEAST_FRAME: Duration = Duration::from_millis(300);

/// How long the frames of a drawing that stopped wait for it to go on.
const FRAMES_WAIT: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// Why nothing is drawn with the Blender in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotReady {
    /// It did not pass its test, or something changed since.
    Test,
    /// The card that was picked did not pass.
    Card(Device),
}

/// What draws, once it is known to.
#[derive(Debug, Clone)]
pub(crate) struct Ready {
    program: BlenderProgram,
    pub with: DrawsWith,
    /// As Blender says it.
    pub version: String,
}

/// How the Blender in force stands.
#[derive(Debug, Clone, PartialEq)]
pub enum BlenderStanding {
    /// Bardo has not looked for one yet in this run.
    Looking,
    /// None is found, and none was picked.
    None,
    /// The one that was picked is not there any more.
    Gone,
    /// The one there is not one Bardo draws with.
    Unsupported,
    NotTested,
    /// At this step, or about to begin.
    Testing(Option<TrialStep>),
    Passed,
    /// It passed, and Blender, Windows or a driver changed since.
    Changed,
    Failed(TrialStep, Fault),
}

/// A device of the Blender in force that draws.
#[derive(Debug, Clone, PartialEq)]
pub struct BlenderDevice {
    pub device: Device,
    /// The cards' own names; none for the processor.
    pub cards: Vec<String>,
    /// What a frame of the test map took.
    pub frame: Duration,
    apart: bool,
}

/// A card, or the processor, on which the Blender in force did not draw the
/// test map right.
#[derive(Debug, Clone, PartialEq)]
pub struct BlenderDeviceFailed {
    pub device: Device,
    /// The cards' own names; none for the processor.
    pub cards: Vec<String>,
}

/// What this run of Bardo saw: never kept.
#[derive(Default)]
struct Seen {
    /// The Blenders found; `None` before the first look.
    found: Option<Vec<BlenderProgram>>,
    /// The one that was picked, as the last look saw it: `None` in it when
    /// it is not there.
    picked: Option<(PathBuf, Option<BlenderProgram>)>,
    looking: bool,
    /// What tests would be made with now, by Blender.
    fingerprints: BTreeMap<PathBuf, String>,
    /// The tests that did not pass, with their reports.
    failed: BTreeMap<PathBuf, (TrialStep, Fault, String)>,
    /// The Blender under test, and its step.
    testing: Option<(BlenderProgram, Option<TrialStep>)>,
}

/// The Blender of this computer. Clones share it.
#[derive(Clone)]
pub struct BlenderRoom {
    runner: Arc<dyn BlenderRunner>,
    kept: Arc<Mutex<Kept>>,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    /// Where it is kept; `None` keeps it for this run alone.
    file: Option<PathBuf>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl BlenderRoom {
    pub fn new(runner: Arc<dyn BlenderRunner>, file: Option<PathBuf>) -> Self {
        let kept = file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            runner,
            kept: Arc::new(Mutex::new(kept)),
            seen: Arc::default(),
            stop: Arc::default(),
            file,
        }
    }

    /// The Blender of this computer, with the folders of its runs and what
    /// is known of it in Bardo's local data folder. What the runs of a Bardo
    /// that was killed left is removed, on a thread of its own.
    pub fn live() -> Self {
        let local = bardo_storage::data_home().local().ok();
        let runs = local.as_ref().map_or_else(
            || std::env::temp_dir().join("bardo-blender"),
            |local| local.join("blender"),
        );
        let runner: Arc<dyn BlenderRunner> = Arc::new(Blenders::new(runs));
        let room = Self::new(runner, local.map(|local| local.join("blender.json")));
        let sweeper = room.clone();
        std::thread::spawn(move || {
            sweeper.runner.sweep();
            sweep_frames(&sweeper.frames());
            // One that passed offers 3D scenes as soon as it is known to be
            // the same.
            if !locked(&sweeper.kept).passed.is_empty() && sweeper.begin_look() {
                sweeper.look();
            }
        });
        room
    }

    /// A computer with no Blender, for tests.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        struct Nothing;
        impl BlenderRunner for Nothing {
            fn found(&self) -> Vec<BlenderProgram> {
                Vec::new()
            }
            fn at(&self, _: &Path) -> Option<BlenderProgram> {
                None
            }
            fn test(
                &self,
                _: &BlenderProgram,
                _: &dyn Fn(TrialStep),
                _: &dyn Monitor,
            ) -> Option<Trial> {
                None
            }
            fn fingerprint(&self, _: &BlenderProgram) -> String {
                String::new()
            }
            fn stills(
                &self,
                _: &BlenderProgram,
                _: DrawsWith,
                _: &Scene<'_>,
                _: &[u32],
                _: &dyn Monitor,
            ) -> Result<Stills, DrawError> {
                Err(Failure::Closed.into())
            }
            fn clip(
                &self,
                _: &BlenderProgram,
                _: DrawsWith,
                _: &Scene<'_>,
                _: &Path,
                _: SinkMaker<'_>,
                _: &dyn Monitor,
            ) -> Result<Drawn, DrawError> {
                Err(Failure::Closed.into())
            }
            fn sweep(&self) {}
        }
        Self::new(Arc::new(Nothing), None)
    }

    /// Changes what is kept, and writes it down when it changed.
    fn learn(&self, change: impl FnOnce(&mut Kept)) {
        let mut kept = locked(&self.kept);
        let before = kept.clone();
        change(&mut kept);
        if *kept == before {
            return;
        }
        let Some(file) = &self.file else {
            return;
        };
        let text = serde_json::to_string_pretty(&*kept).expect("what is known serializes");
        // What is lost with it is one test, which is free.
        if let Err(error) = std::fs::write(file, text) {
            tracing::warn!("could not keep what is known of Blender: {error}");
        }
    }

    /// The Blender the user picked; `None` is *Automatic*.
    pub fn chosen(&self) -> Option<PathBuf> {
        locked(&self.kept).chosen.clone()
    }

    /// Picks the Blender that draws, or *Automatic*: the newest found. The
    /// next look sees what is known of it.
    pub fn choose(&self, program: Option<PathBuf>) {
        let program = program.map(|path| BlenderProgram::program_of(&path));
        self.learn(|kept| kept.chosen = program);
    }

    /// Those where the installer puts them; empty before the first look.
    pub fn found(&self) -> Vec<BlenderProgram> {
        locked(&self.seen).found.clone().unwrap_or_default()
    }

    /// The Blender in force: the one under test while a test runs, whatever
    /// a look finds meanwhile, then the one picked or the first found, as the
    /// last look saw them. The disk is not read: a screen asks at each
    /// drawing.
    pub fn program(&self) -> Option<BlenderProgram> {
        let testing = locked(&self.seen).testing.clone();
        testing.map_or_else(|| self.picked_or_first(), |(program, _)| Some(program))
    }

    fn picked_or_first(&self) -> Option<BlenderProgram> {
        let Some(chosen) = self.chosen() else {
            return self.found().into_iter().next();
        };
        let seen = locked(&self.seen);
        Some(match &seen.picked {
            Some((path, Some(program))) if *path == chosen => program.clone(),
            _ => BlenderProgram {
                name: "Blender".to_owned(),
                path: chosen,
                version: None,
            },
        })
    }

    /// Takes the look for the caller, who runs [`Self::look`] next on a
    /// background thread; `false` while another one runs.
    pub fn begin_look(&self) -> bool {
        !std::mem::replace(&mut locked(&self.seen).looking, true)
    }

    /// Looks for Blender, and for what changed since the one in force
    /// passed. Reads the disk and asks the drivers: for a background thread.
    pub fn look(&self) {
        loop {
            let found = self.runner.found();
            let chosen = self.chosen();
            let picked = chosen
                .clone()
                .map(|path| (path.clone(), self.runner.at(&path)));
            {
                let mut seen = locked(&self.seen);
                (seen.found, seen.picked) = (Some(found), picked);
            }
            // Only where there is a test to hold it against.
            let program = self
                .picked_or_first()
                .filter(|program| locked(&self.kept).passed.contains_key(&program.path));
            let now = program.map(|program| (self.runner.fingerprint(&program), program.path));
            let mut seen = locked(&self.seen);
            if let Some((fingerprint, path)) = now {
                seen.fingerprints.insert(path, fingerprint);
            }
            // Another may have been picked meanwhile, whose own look was
            // refused because of this one.
            if self.chosen() == chosen {
                seen.looking = false;
                return;
            }
        }
    }

    /// How the Blender in force stands, for whoever offers what needs one.
    pub fn standing(&self) -> BlenderStanding {
        let program = self.program();
        let seen = locked(&self.seen);
        if let Some((_, step)) = &seen.testing {
            return BlenderStanding::Testing(*step);
        }
        let Some(program) = program else {
            return match seen.found {
                Some(_) => BlenderStanding::None,
                None => BlenderStanding::Looking,
            };
        };
        if let Some(chosen) = self.chosen() {
            match &seen.picked {
                Some((path, Some(_))) if *path == chosen => {}
                Some((path, None)) if *path == chosen => return BlenderStanding::Gone,
                _ => return BlenderStanding::Looking,
            }
        }
        if let Some((step, fault, _)) = seen.failed.get(&program.path) {
            return BlenderStanding::Failed(*step, fault.clone());
        }
        if let Some(test) = locked(&self.kept).passed.get(&program.path) {
            return match seen.fingerprints.get(&program.path) {
                None => BlenderStanding::Looking,
                Some(now) if *now == test.fingerprint => BlenderStanding::Passed,
                Some(_) => BlenderStanding::Changed,
            };
        }
        if program.is_unsupported() {
            return BlenderStanding::Unsupported;
        }
        BlenderStanding::NotTested
    }

    /// The version that passed, as Blender says it.
    pub fn version(&self) -> Option<String> {
        self.passed(|test| test.version.clone())
    }

    fn passed<T>(&self, read: impl FnOnce(&KeptTest) -> T) -> Option<T> {
        let program = self.program()?;
        locked(&self.kept).passed.get(&program.path).map(read)
    }

    /// The last test of the Blender in force, to send to someone.
    pub fn report(&self) -> Option<String> {
        let program = self.program()?;
        let failed = locked(&self.seen)
            .failed
            .get(&program.path)
            .map(|(_, _, report)| report.clone());
        failed.or_else(|| self.passed(|test| test.report.clone()))
    }

    /// The devices that passed with the Blender in force, in the order
    /// *Automatic* takes them.
    pub fn devices(&self) -> Vec<BlenderDevice> {
        self.passed(|test| {
            test.devices
                .iter()
                .filter_map(|kept| {
                    Some(BlenderDevice {
                        device: Device::from_code(&kept.device)?,
                        cards: kept.cards.clone(),
                        frame: Duration::try_from_secs_f64(kept.frame?).ok()?,
                        apart: kept.apart,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The cards, and the processor, the last test of the Blender in force
    /// found and could not draw on, though it passed on another.
    pub fn failed_devices(&self) -> Vec<BlenderDeviceFailed> {
        self.passed(|test| {
            test.devices
                .iter()
                .filter(|kept| kept.frame.is_none())
                .filter_map(|kept| {
                    Some(BlenderDeviceFailed {
                        device: Device::from_code(&kept.device)?,
                        cards: kept.cards.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// The device the user picked; `None` is *Automatic*.
    pub fn chosen_device(&self) -> Option<Device> {
        Device::from_code(locked(&self.kept).device.as_deref()?)
    }

    pub fn choose_device(&self, device: Option<Device>) {
        self.learn(|kept| kept.device = device.map(|device| device.code().to_owned()));
    }

    /// What draws: the device picked, or the first that passed. A card that
    /// was picked and did not pass is an error, never the processor in
    /// silence, which would turn minutes into hours. `Err(None)` asks for the
    /// test: none was passed, Blender, Windows, a driver or Bardo's own wall
    /// is another since, or nobody looked yet in this run ([`Self::look`]).
    pub fn draws_with(&self) -> Result<DrawsWith, Option<Device>> {
        let tested = self.program().is_some_and(|program| {
            let now = locked(&self.seen).fingerprints.get(&program.path).cloned();
            let kept = locked(&self.kept);
            let test = kept.passed.get(&program.path);
            now.is_some() && now.as_ref() == test.map(|test| &test.fingerprint)
        });
        if !tested {
            return Err(None);
        }
        let devices = self.devices();
        let device = match self.chosen_device() {
            Some(chosen) => devices
                .iter()
                .find(|one| one.device == chosen)
                .ok_or(Some(chosen))?,
            None => devices.first().ok_or(None)?,
        };
        Ok(DrawsWith {
            device: device.device,
            apart: device.apart,
        })
    }

    /// Whether a drawing may be asked for, for a screen: nothing is looked
    /// at. With a test that passed and no look yet in this run, the job
    /// looks: `None` is what it draws with then.
    pub fn may_draw(&self) -> Result<Option<Device>, NotReady> {
        match self.draws_with() {
            Ok(with) => Ok(Some(with.device)),
            Err(Some(card)) => Err(NotReady::Card(card)),
            Err(None) => match self.standing() {
                BlenderStanding::Looking if !self.devices().is_empty() => Ok(None),
                _ => Err(NotReady::Test),
            },
        }
    }

    /// The device that draws, as the last test left it: what a time is
    /// worked out for.
    fn likely_device(&self) -> Option<Device> {
        self.chosen_device()
            .or_else(|| Some(self.devices().first()?.device))
    }

    /// Whether a drawing asked for now would be made by a graphics card.
    pub(crate) fn draws_on_a_card(&self) -> bool {
        let device = match self.may_draw() {
            Ok(Some(device)) => Some(device),
            Ok(None) => self.likely_device(),
            Err(_) => None,
        };
        device.is_some_and(|device| device != Device::Processor)
    }

    /// How long `frames` of a scene take, as far as Bardo can tell. `None`
    /// with no test that passed.
    pub(crate) fn time_for(&self, make: Make, finish: DrawFinish, frames: u32) -> Option<Duration> {
        let device = self.likely_device()?;
        let frame = self.frame_time(Pace {
            device,
            make,
            finish,
        })?;
        Some(frame * frames)
    }

    /// What draws now. The first time in a run of Bardo it looks for
    /// Blender, which takes a moment: for a job.
    pub(crate) fn ready(&self) -> Result<Ready, NotReady> {
        if matches!(self.standing(), BlenderStanding::Looking) {
            // Another look may be at work, and its end is not waited for.
            self.look();
        }
        let with = self.draws_with().map_err(|card| match card {
            Some(card) => NotReady::Card(card),
            None => NotReady::Test,
        })?;
        Ok(Ready {
            program: self.program().ok_or(NotReady::Test)?,
            with,
            version: self.version().unwrap_or_default(),
        })
    }

    pub(crate) fn stills(
        &self,
        ready: &Ready,
        scene: &Scene<'_>,
        frames: &[u32],
        monitor: &dyn Monitor,
    ) -> Result<Stills, DrawError> {
        self.runner
            .stills(&ready.program, ready.with, scene, frames, monitor)
    }

    /// Draws the whole of `scene` into `sink`. What was drawn of it stays in
    /// a folder called `slot` when it stops, and it goes on from there.
    pub(crate) fn clip(
        &self,
        ready: &Ready,
        scene: &Scene<'_>,
        slot: &str,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Drawn, DrawError> {
        let kept = self.frames().join(slot);
        self.runner
            .clip(&ready.program, ready.with, scene, &kept, sink, monitor)
    }

    /// Where the frames of drawings under way are kept.
    fn frames(&self) -> PathBuf {
        let beside = self.file.as_ref().and_then(|file| file.parent());
        beside.map_or_else(std::env::temp_dir, Path::to_path_buf)
            .join("blender-frames")
    }

    /// What a frame at `pace` takes: as the last one here did, or a guess
    /// from the test. `None` with no test that passed.
    pub(crate) fn frame_time(&self, pace: Pace) -> Option<Duration> {
        let learned = locked(&self.kept).paces.get(&pace.key()).copied();
        if let Some(learned) = learned.and_then(|secs| Duration::try_from_secs_f64(secs).ok()) {
            return Some(learned);
        }
        let devices = self.devices();
        let tested = devices.iter().find(|one| one.device == pace.device)?;
        Some(pace.guess(tested.frame))
    }

    pub(crate) fn learn_pace(&self, pace: Pace, frame: Duration) {
        self.learn(|kept| {
            kept.paces.insert(pace.key(), frame.as_secs_f64());
        });
    }

    pub fn is_testing(&self) -> bool {
        locked(&self.seen).testing.is_some()
    }

    /// Takes the test of the Blender in force for the caller, who runs
    /// [`Self::test`] next on a background thread; `false` while one runs or
    /// with no Blender to test.
    pub fn begin_test(&self) -> bool {
        let Some(program) = self.program() else {
            return false;
        };
        let mut seen = locked(&self.seen);
        if seen.testing.is_some() {
            return false;
        }
        seen.testing = Some((program, None));
        self.stop.store(false, Ordering::Relaxed);
        true
    }

    /// Ends the test under way: what was known before it stays.
    pub fn stop_test(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Runs the test taken by [`Self::begin_test`]. It starts Blender several
    /// times: for a background thread.
    pub fn test(&self) {
        /// Said over however the test ends.
        struct Over<'a>(&'a BlenderRoom);
        impl Drop for Over<'_> {
            fn drop(&mut self) {
                locked(&self.0.seen).testing = None;
            }
        }
        struct Asked<'a>(&'a AtomicBool);
        impl Monitor for Asked<'_> {
            fn should_stop(&self) -> bool {
                self.0.load(Ordering::Relaxed)
            }
        }
        let Some((program, _)) = locked(&self.seen).testing.clone() else {
            return;
        };
        let _over = Over(self);
        // Before: what changes while it is tested was not tested.
        let fingerprint = self.runner.fingerprint(&program);
        let step = |step| {
            if let Some((_, at)) = &mut locked(&self.seen).testing {
                *at = Some(step);
            }
        };
        let Some(trial) = self.runner.test(&program, &step, &Asked(&self.stop)) else {
            return;
        };
        self.note(&program.path, fingerprint, trial);
    }

    fn note(&self, path: &Path, fingerprint: String, trial: Trial) {
        let Trial { outcome, report } = trial;
        match outcome {
            Ok(Passed { version, devices }) => {
                let devices = devices.into_iter().map(kept_device).collect();
                let test = KeptTest {
                    version,
                    fingerprint: fingerprint.clone(),
                    devices,
                    report,
                };
                self.learn(|kept| {
                    kept.passed.insert(path.to_owned(), test);
                });
                let mut seen = locked(&self.seen);
                seen.failed.remove(path);
                seen.fingerprints.insert(path.to_owned(), fingerprint);
            }
            Err((step, fault)) => {
                tracing::warn!("Blender did not pass its test: {report}");
                // Someone copied something meanwhile: that says nothing
                // about Blender, so what it passed before stands.
                if !matches!(fault, Fault::CopiedMeanwhile | Fault::NothingCopied) {
                    self.learn(|kept| {
                        kept.passed.remove(path);
                    });
                }
                let mut seen = locked(&self.seen);
                seen.failed.insert(path.to_owned(), (step, fault, report));
                seen.fingerprints.insert(path.to_owned(), fingerprint);
            }
        }
    }
}

/// Removes the frames of drawings nobody went on with.
fn sweep_frames(frames: &Path) {
    let Ok(folders) = std::fs::read_dir(frames) else {
        return;
    };
    for folder in folders.flatten() {
        let old = (folder.metadata().and_then(|about| about.modified()).ok())
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age > FRAMES_WAIT);
        if old && let Err(error) = std::fs::remove_dir_all(folder.path()) {
            tracing::warn!("could not remove the frames of an old drawing: {error}");
        }
    }
}

fn kept_device(trial: DeviceTrial) -> KeptDevice {
    let timed = trial.outcome.ok();
    KeptDevice {
        device: trial.device.code().to_owned(),
        cards: trial.cards,
        apart: timed.as_ref().is_some_and(|Timed { apart, .. }| *apart),
        frame: timed.map(|Timed { frame, .. }| frame.as_secs_f64()),
    }
}

impl crate::Bardo {
    /// The computer's Blender: a handle a background task may own.
    pub fn blender_room(&self) -> BlenderRoom {
        self.blender.clone()
    }
}

/// What a test that was not passed says to the user, and to do.
pub fn blender_fault(fault: &Fault) -> crate::Text {
    use crate::Text;
    match fault {
        Fault::Blender(failure) => match failure {
            Failure::Unsupported(_) => Text::BlenderFaultUnsupported,
            Failure::NotWhole | Failure::Closed => Text::BlenderFaultClosed,
            Failure::DidNotStart(_) => Text::BlenderFaultDidNotStart,
            Failure::StationClosed => Text::BlenderFaultStation,
            Failure::ScreenInReach => Text::BlenderFaultGotThrough,
            Failure::Wall(_) => Text::BlenderFaultWall,
            Failure::NoDevice(_) | Failure::DoesNotDraw(_) => Text::BlenderFaultDrawing,
            Failure::DiskFull => Text::BlenderFaultDisk,
        },
        Fault::GotThrough(_) => Text::BlenderFaultGotThrough,
        Fault::HalfWay(_) => Text::BlenderFaultHalfWay,
        Fault::CopiedMeanwhile => Text::BlenderFaultCopied,
        Fault::NothingCopied => Text::BlenderFaultNothingCopied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blenders that are not there, and what their tests say.
    struct Fake {
        found: Mutex<Vec<BlenderProgram>>,
        fingerprint: Mutex<String>,
        trial: Mutex<Option<Trial>>,
        seen: Mutex<Vec<BlenderStanding>>,
        room: Mutex<Option<BlenderRoom>>,
        gone: Mutex<bool>,
        /// Done once, while a look is at work.
        meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }

    impl BlenderRunner for Fake {
        fn at(&self, path: &Path) -> Option<BlenderProgram> {
            (!*locked(&self.gone)).then(|| BlenderProgram::at(path))
        }

        fn found(&self) -> Vec<BlenderProgram> {
            locked(&self.found).clone()
        }

        fn test(
            &self,
            _: &BlenderProgram,
            step: &dyn Fn(TrialStep),
            monitor: &dyn Monitor,
        ) -> Option<Trial> {
            let room = locked(&self.room).clone();
            for now in TrialStep::ALL {
                step(now);
                if let Some(room) = &room {
                    locked(&self.seen).push(room.standing());
                }
            }
            (!monitor.should_stop()).then(|| locked(&self.trial).clone())?
        }

        fn fingerprint(&self, _: &BlenderProgram) -> String {
            let meanwhile = locked(&self.meanwhile).take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
            locked(&self.fingerprint).clone()
        }

        fn stills(
            &self,
            _: &BlenderProgram,
            _: DrawsWith,
            _: &Scene<'_>,
            _: &[u32],
            _: &dyn Monitor,
        ) -> Result<Stills, DrawError> {
            Err(Failure::Closed.into())
        }
        fn clip(
            &self,
            _: &BlenderProgram,
            _: DrawsWith,
            _: &Scene<'_>,
            _: &Path,
            _: SinkMaker<'_>,
            _: &dyn Monitor,
        ) -> Result<Drawn, DrawError> {
            Err(Failure::Closed.into())
        }

        fn sweep(&self) {}
    }

    fn blender(name: &str) -> BlenderProgram {
        BlenderProgram::at(Path::new(&format!("/programs/{name}/blender")))
    }

    fn passed() -> Trial {
        let timed = |device, seconds| DeviceTrial {
            device,
            cards: Vec::new(),
            outcome: Ok(Timed {
                apart: device == Device::Processor,
                frame: Duration::from_secs(seconds),
            }),
        };
        Trial {
            outcome: Ok(Passed {
                version: "5.2.6 LTS".to_owned(),
                devices: vec![
                    DeviceTrial {
                        outcome: Err(Failure::NoDevice(Device::Optix)),
                        ..timed(Device::Optix, 1)
                    },
                    timed(Device::Cuda, 1),
                    timed(Device::Processor, 9),
                ],
            }),
            report: "all well".to_owned(),
        }
    }

    fn failed(fault: Fault) -> Trial {
        Trial {
            outcome: Err((TrialStep::Wall, fault)),
            report: "not well".to_owned(),
        }
    }

    fn room(file: Option<PathBuf>) -> (BlenderRoom, Arc<Fake>) {
        let fake = Arc::new(Fake {
            found: Mutex::new(vec![blender("new"), blender("old")]),
            fingerprint: Mutex::new("today".to_owned()),
            trial: Mutex::new(Some(passed())),
            seen: Mutex::default(),
            room: Mutex::default(),
            gone: Mutex::default(),
            meanwhile: Mutex::default(),
        });
        (BlenderRoom::new(Arc::clone(&fake) as _, file), fake)
    }

    fn look(room: &BlenderRoom) {
        assert!(room.begin_look());
        assert!(!room.begin_look(), "one at a time");
        room.look();
    }

    fn test(room: &BlenderRoom) {
        assert!(room.begin_test());
        assert!(!room.begin_test(), "one at a time");
        room.test();
    }

    #[test]
    fn an_installed_bardo_does_not_offer_it_yet() {
        assert!(!offered(THREE_D_IN_RELEASES, DataHome::Installed));
        assert!(offered(THREE_D_IN_RELEASES, DataHome::Development));
        assert!(offered(true, DataHome::Installed));
    }

    #[test]
    fn with_no_blender_there_is_nothing_to_test() {
        let (room, fake) = room(None);
        assert_eq!(room.standing(), BlenderStanding::Looking);
        locked(&fake.found).clear();
        look(&room);
        assert_eq!(room.standing(), BlenderStanding::None);
        assert!(!room.begin_test());
        assert_eq!(room.draws_with(), Err(None));
    }

    #[test]
    fn the_newest_is_tested_and_the_first_card_that_passed_draws() {
        let (room, fake) = room(None);
        look(&room);
        assert_eq!(room.program(), Some(blender("new")));
        assert_eq!(room.standing(), BlenderStanding::NotTested);
        *locked(&fake.room) = Some(room.clone());
        test(&room);
        assert_eq!(
            *locked(&fake.seen),
            TrialStep::ALL.map(|step| BlenderStanding::Testing(Some(step)))
        );
        assert_eq!(room.standing(), BlenderStanding::Passed);
        assert_eq!(room.version().as_deref(), Some("5.2.6 LTS"));
        assert_eq!(room.report().as_deref(), Some("all well"));
        let devices: Vec<Device> = room.devices().iter().map(|one| one.device).collect();
        assert_eq!(devices, [Device::Cuda, Device::Processor]);
        let failed: Vec<Device> = room.failed_devices().iter().map(|one| one.device).collect();
        assert_eq!(failed, [Device::Optix], "it is told, not dropped");
        let with = |device, apart| Ok(DrawsWith { device, apart });
        assert_eq!(room.draws_with(), with(Device::Cuda, false));
        room.choose_device(Some(Device::Processor));
        assert_eq!(room.draws_with(), with(Device::Processor, true));
        // Never the processor in silence.
        room.choose_device(Some(Device::Optix));
        assert_eq!(room.draws_with(), Err(Some(Device::Optix)));
    }

    #[test]
    fn a_test_is_kept_until_something_changes() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("blender.json");
        let (first, _) = room(Some(file.clone()));
        look(&first);
        test(&first);

        let (again, fake) = room(Some(file));
        assert_eq!(again.standing(), BlenderStanding::Looking);
        assert_eq!(again.draws_with(), Err(None), "nobody looked yet");
        look(&again);
        assert_eq!(again.standing(), BlenderStanding::Passed);
        assert!(again.draws_with().is_ok());
        assert_eq!(again.report().as_deref(), Some("all well"));
        *locked(&fake.fingerprint) = "a new driver".to_owned();
        look(&again);
        assert_eq!(again.standing(), BlenderStanding::Changed);
        assert_eq!(again.draws_with(), Err(None), "it asks for the test");
        test(&again);
        assert_eq!(again.standing(), BlenderStanding::Passed);
        // Another one is not known by it.
        again.choose(Some(blender("old").path));
        assert_eq!(again.standing(), BlenderStanding::Looking);
        look(&again);
        assert_eq!(again.standing(), BlenderStanding::NotTested);
        assert_eq!(again.report(), None);
    }

    #[test]
    fn one_picked_while_bardo_looks_is_looked_at_too() {
        let (room, fake) = room(None);
        look(&room);
        test(&room);
        room.choose(Some(blender("old").path));
        look(&room);
        test(&room);
        room.choose(None);
        let other = room.clone();
        locked(&room.seen).fingerprints.clear();
        *locked(&fake.meanwhile) = Some(Box::new(move || {
            other.choose(Some(blender("old").path));
            assert!(!other.begin_look(), "one is at work");
        }));
        look(&room);
        assert_eq!(room.program(), Some(blender("old")));
        assert_eq!(room.standing(), BlenderStanding::Passed);
        assert!(room.begin_look(), "it ended");
    }

    #[test]
    fn one_installed_during_a_test_does_not_take_the_place_of_the_one_tested() {
        let (room, fake) = room(None);
        look(&room);
        assert!(room.begin_test());
        locked(&fake.found).insert(0, blender("newer"));
        look(&room);
        assert_eq!(room.program(), Some(blender("new")), "it is under test");
        room.test();
        assert_eq!(room.program(), Some(blender("newer")));
        assert_eq!(room.standing(), BlenderStanding::NotTested);
        room.choose(Some(blender("new").path));
        look(&room);
        assert_eq!(room.standing(), BlenderStanding::Passed);
    }

    #[test]
    fn one_that_was_removed_is_told_as_gone() {
        let (room, fake) = room(None);
        room.choose(Some(blender("mine").path));
        look(&room);
        test(&room);
        *locked(&fake.gone) = true;
        look(&room);
        assert_eq!(room.standing(), BlenderStanding::Gone);
        room.choose(None);
        assert_eq!(room.standing(), BlenderStanding::NotTested);
    }

    #[test]
    fn a_failed_test_takes_a_passed_one_away_but_a_copy_does_not() {
        let (room, fake) = room(None);
        look(&room);
        test(&room);
        *locked(&fake.trial) = Some(failed(Fault::CopiedMeanwhile));
        test(&room);
        assert_eq!(
            room.standing(),
            BlenderStanding::Failed(TrialStep::Wall, Fault::CopiedMeanwhile)
        );
        assert_eq!(room.report().as_deref(), Some("not well"));
        assert!(room.draws_with().is_ok(), "it passed before");
        let out = Fault::GotThrough(vec!["read_file".to_owned()]);
        *locked(&fake.trial) = Some(failed(out.clone()));
        test(&room);
        assert_eq!(
            room.standing(),
            BlenderStanding::Failed(TrialStep::Wall, out)
        );
        assert_eq!(room.draws_with(), Err(None));
        *locked(&fake.trial) = Some(passed());
        test(&room);
        assert_eq!(room.standing(), BlenderStanding::Passed);
    }

    #[test]
    fn a_test_that_is_stopped_changes_nothing() {
        let (room, fake) = room(None);
        look(&room);
        test(&room);
        *locked(&fake.trial) = Some(failed(Fault::HalfWay(String::new())));
        assert!(room.begin_test());
        room.stop_test();
        room.test();
        assert_eq!(room.standing(), BlenderStanding::Passed);
        assert!(!room.is_testing());
    }
}
