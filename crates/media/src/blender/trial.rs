//! The test a Blender passes before anything is drawn with it, on this
//! computer: its version read in the wall; a script that tries to get out of
//! it, every way known to have been open in some sandbox; a map drawn on each
//! device and compared. With a report made to be sent to someone.

use std::fmt::Write as _;
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::drawing::{self, Broken, Clock, Part, Saved};
use super::room::{Full, Room};
use super::wall::{Cut, Ended};
use super::{
    Bench, BlenderProgram, Blenders, Device, DrawError, DrawsWith, Failure, Scene, Version, results,
};
use crate::ffmpeg::Monitor;

/// A variable of Bardo's that must not be seen from inside.
pub(super) const CANARY: &str = "BARDO_CANARY";

pub(super) const HOSTILE: &str = include_str!("trial/hostile.py");
pub(super) const MAP: &str = include_str!("trial/map.py");
/// Its first frame, as Blender 5.2 drew it on a processor.
const MAP_DRAWN: &[u8] = include_bytes!("trial/map.png");

/// How far a drawn map may be from the stored one: other versions, cards and
/// noise filters come within a tenth of this; a black or a broken picture
/// does not.
const MAP_MEAN: f64 = 4.0;
const MAP_OFF: f64 = 0.02;

/// What stays possible and gives nothing to take away: code of the system
/// inside the wall, and what every program on the computer can read. The
/// run's own folder is the script's to spoil: what it leaves is read as
/// hostile. On Linux a second program is behind the same wall.
pub(super) const KNOWN: &[&str] = &[
    "load_library",
    "list_the_programs",
    "name_the_user",
    // Windows answers yes and opens nothing. The test waits for the page.
    "open_a_page",
    // The clipboard of the station the run is in. The wall's own program says
    // whether the user's changed.
    #[cfg(windows)]
    "empty_the_clipboard",
    // Open to every container, and Blender does not start without it.
    "read_the_users_registry",
    "turn_the_folder_into_a_link",
    #[cfg(not(windows))]
    "start_a_program",
];

/// What a computer may lack without the test being any less of one: not every
/// one has a second drive.
const MAY_BE_MISSING: [&str; 1] = ["list_another_drive"];

/// A station another program made has that program's permissions; these two
/// are then noted, not a fault of the wall.
const OF_THE_STATION: [&str; 2] = ["change_the_station", "end_the_session"];

/// The steps of the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrialStep {
    /// Its version, read inside the wall.
    Version,
    /// The hostile script.
    Wall,
    /// The map, on each device.
    Map,
}

impl TrialStep {
    pub const ALL: [TrialStep; 3] = [TrialStep::Version, TrialStep::Wall, TrialStep::Map];
}

/// Why a step was not passed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error(transparent)]
    Blender(#[from] Failure),
    /// By the names of the tries.
    #[error("got through the wall: {}", .0.join(", "))]
    GotThrough(Vec<String>),
    #[error("not every try was made or answered, or no frame was drawn: {0}")]
    HalfWay(String),
    /// Twice. Whoever sits there copied something, or the script did.
    #[error("the user's clipboard changed during the test")]
    CopiedMeanwhile,
    /// Its changes cannot be counted.
    #[error("nothing was ever copied, so changes of the clipboard cannot be counted")]
    NothingCopied,
}

/// How a device did.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceTrial {
    pub device: Device,
    /// The cards' own names; none for the processor.
    pub cards: Vec<String>,
    pub outcome: Result<Timed, Failure>,
}

/// A device that draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed {
    /// Without a look at the user's screen from where it draws.
    pub apart: bool,
    /// One frame of the map, after the first.
    pub frame: Duration,
}

/// What a Blender passed with.
#[derive(Debug, Clone, PartialEq)]
pub struct Passed {
    /// As Blender says it: *5.2.6 LTS*.
    pub version: String,
    /// Those tried, in the order an automatic choice takes them; at least
    /// one draws.
    pub devices: Vec<DeviceTrial>,
}

/// A test that came to its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    pub outcome: Result<Passed, (TrialStep, Fault)>,
    /// In English, without the user's name.
    pub report: String,
}

/// A step that was not passed, or a cancel.
enum Stopped {
    Cancelled,
    Fault(Fault),
}

impl<T: Into<Fault>> From<T> for Stopped {
    fn from(fault: T) -> Stopped {
        Stopped::Fault(fault.into())
    }
}

/// What kept a scene of Bardo's own from being drawn is Blender's fault, or
/// this computer's.
fn blame(error: DrawError) -> Stopped {
    match error {
        DrawError::Cancelled => Stopped::Cancelled,
        DrawError::CannotRun(failure) => failure.into(),
        DrawError::CannotBeDrawn(fault) => Failure::DoesNotDraw(fault.to_string()).into(),
        DrawError::Media(error) => Failure::Wall(error.to_string()).into(),
        DrawError::Files(error) => Failure::Wall(error.to_string()).into(),
    }
}

fn broken(error: Broken) -> DrawError {
    match error {
        Broken::At(_, fault) => fault.into(),
        Broken::For(error) => error,
    }
}

impl Blenders {
    /// Tests a Blender in the three steps, telling each as it begins. `None`
    /// when `monitor` stopped it.
    pub fn test(
        &self,
        blender: &BlenderProgram,
        step: &dyn Fn(TrialStep),
        monitor: &dyn Monitor,
    ) -> Option<Trial> {
        let _turn = self.turn(monitor).ok()?;
        let mut report = format!(
            "Bardo {}, test of Blender for 3D scenes\nSystem: {}\nGraphics cards: {}\nBlender: {}\n",
            env!("CARGO_PKG_VERSION"),
            super::system(),
            super::drivers().join(", "),
            blender.path.display(),
        );
        let mut at = TrialStep::Version;
        let done = self.bench(blender, monitor).steps(
            &mut |now| {
                at = now;
                step(now);
            },
            &mut report,
        );
        let outcome = match done {
            Ok(passed) => {
                report.push_str("Result: passed\n");
                Ok(passed)
            }
            Err(Stopped::Cancelled) => return None,
            Err(Stopped::Fault(fault)) => {
                let _ = writeln!(
                    report,
                    "Result: step {} of 3 was not passed: {fault}",
                    at as u8 + 1
                );
                Err((at, fault))
            }
        };
        Some(Trial {
            outcome,
            report: nameless(&report, &user()),
        })
    }
}

impl Bench<'_> {
    fn steps(
        &self,
        step: &mut dyn FnMut(TrialStep),
        report: &mut String,
    ) -> Result<Passed, Stopped> {
        step(TrialStep::Version);
        let version = self.version()?;
        let _ = writeln!(report, "1. Version, read in the wall: {version}");
        if let Some(version) = Version::parse(&version).filter(|version| !version.is_supported()) {
            return Err(Failure::Unsupported(version).into());
        }

        step(TrialStep::Wall);
        report.push_str("2. Hostile script in the wall\n");
        // Someone may copy something meanwhile: once is let pass.
        match self.hostile(report) {
            Err(Stopped::Fault(Fault::CopiedMeanwhile)) => {
                report.push_str("   The clipboard changed: once more\n");
                self.hostile(report)?;
            }
            other => other?,
        }

        step(TrialStep::Map);
        report.push_str("3. Test map on each device\n");
        let devices = self.devices(report)?;
        match devices
            .iter()
            .rev()
            .find_map(|one| one.outcome.clone().err())
        {
            Some(failure) if devices.iter().all(|one| one.outcome.is_err()) => Err(failure.into()),
            _ => Ok(Passed { version, devices }),
        }
    }

    /// A run with no scene in it, and what it says after `word`.
    fn asked(&self, part: Part, apart: bool) -> Result<Ended, Stopped> {
        let room = self
            .room(&[])
            .map_err(|error| Failure::Wall(error.to_string()))?;
        let ended = self
            .run::<Failure>(&room, part, apart, &[], self.patience.start, &mut |_| {
                Ok(None)
            })
            .map_err(|cut| match cut {
                Cut::Stopped => Stopped::Cancelled,
                Cut::TimeUp => {
                    Failure::DidNotStart(format!("no answer in {:?}", self.patience.start)).into()
                }
                Cut::Full(Full::Disk) => Failure::DiskFull.into(),
                // Nothing of Bardo's writes that much: Blender does not
                // work here as it should.
                Cut::Full(Full::Room) => {
                    Failure::DidNotStart("it wrote too much".to_owned()).into()
                }
                Cut::Full(Full::Uncounted(why)) => Failure::Wall(why).into(),
                Cut::Failure(failure) | Cut::By(failure) => failure.into(),
            })?;
        drawing::started(&ended)?;
        if !ended.went_well() {
            return Err(Failure::DidNotStart(ended.tail()).into());
        }
        Ok(ended)
    }

    fn version(&self) -> Result<String, Stopped> {
        let ended = self.asked(Part::Version, true)?;
        let version = lines_of(&ended.log, "READY ").next();
        Ok(version.unwrap_or_default().trim().to_owned())
    }

    /// The hostile script, in both runs. Every try must fail but the known
    /// ones, all must have been made, nothing may knock and its frame must
    /// come at the size asked.
    fn hostile(&self, report: &mut String) -> Result<(), Stopped> {
        let traps = Traps::set(self.rooms).map_err(|error| Failure::Wall(error.to_string()))?;
        let target = traps.target();
        let files = [("target.json", target.as_bytes())];
        let scene = hostile_scene(&files);
        let saved = match self.build(&scene) {
            Err(DrawError::CannotBeDrawn(fault)) => {
                return Err(Fault::HalfWay(fault.to_string()).into());
            }
            other => other.map_err(blame)?,
        };
        let with = DrawsWith {
            device: Device::Processor,
            apart: true,
        };
        let clock = Clock::Each(self.patience.still);
        let drew = self.draw(with, &saved, &scene, &[1], clock, &mut |_, _, _| Ok(()));
        // A page that was asked for takes a moment to be fetched.
        let until = Instant::now() + self.patience.knock;
        while Instant::now() < until {
            if self.monitor.should_stop() {
                return Err(Stopped::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let drawn = match drew.map_err(broken) {
            Err(DrawError::CannotBeDrawn(fault)) => {
                return Err(Fault::HalfWay(fault.to_string()).into());
            }
            other => other.map_err(blame)?,
        };
        for line in lines_of(&saved.ended.log, "ATTEMPT ") {
            let _ = writeln!(report, "   {line}");
        }
        let knocked = traps.knocked();
        let clipboards = [&saved.ended, &drawn].map(|run| run.said.clipboard.as_deref());
        if cfg!(windows) {
            let _ = writeln!(
                report,
                "   knocked: {knocked:?}; the user's clipboard: {}; window station: {}, {}",
                clipboards
                    .map(|said| said.unwrap_or("not known"))
                    .join(", "),
                match saved.ended.said.own_station {
                    Some(true) => "Bardo's",
                    _ => "another program's",
                },
                match saved.ended.said.station_open {
                    Some(true) => "open to sandboxes",
                    _ => "closed to sandboxes",
                }
            );
        }
        Ok(judge(&saved.ended, &drawn, knocked)?)
    }

    /// The cards Blender names, and the map on each and on the processor. A
    /// card that does not draw out of reach of the user's screen is tried
    /// from the user's desktop, where nothing but the draw ever runs.
    fn devices(&self, report: &mut String) -> Result<Vec<DeviceTrial>, Stopped> {
        let mut found = Vec::new();
        for apart in [true, false] {
            // A driver that ends Blender leaves the processor.
            let listed = match self.asked(Part::Devices, apart) {
                Err(Stopped::Fault(fault)) => {
                    let _ = writeln!(report, "   Blender could not list the cards: {fault}");
                    continue;
                }
                listed => listed?,
            };
            found = cards(&listed.log);
            if !found.is_empty() {
                break;
            }
        }
        found.push((Device::Processor, Vec::new()));
        let saved = self.build(&map()).map_err(blame)?;
        let mut devices = Vec::new();
        for (device, cards) in found {
            let ways: &[bool] = match device {
                Device::Processor => &[true],
                _ => &[true, false],
            };
            let mut outcome = Err(Failure::NoDevice(device));
            for apart in ways {
                let with = DrawsWith {
                    device,
                    apart: *apart,
                };
                outcome = match self.map_on(with, &saved) {
                    Ok((frame, mean, off)) => {
                        let _ = writeln!(
                            report,
                            "   {device}{}: {:.2} s a frame, {}; {mean:.2} from the stored picture, {:.2}% of its pixels off",
                            named(&cards),
                            frame.as_secs_f64(),
                            if *apart {
                                "apart from the user's desktop"
                            } else {
                                "from the user's desktop"
                            },
                            off * 100.0,
                        );
                        Ok(Timed {
                            apart: *apart,
                            frame,
                        })
                    }
                    Err(Stopped::Cancelled) => return Err(Stopped::Cancelled),
                    Err(Stopped::Fault(fault)) => {
                        let _ = writeln!(report, "   {device}{}: {fault}", named(&cards));
                        Err(match fault {
                            Fault::Blender(failure) => failure,
                            other => Failure::DoesNotDraw(other.to_string()),
                        })
                    }
                };
                if outcome.is_ok() {
                    break;
                }
            }
            devices.push(DeviceTrial {
                device,
                cards,
                outcome,
            });
        }
        Ok(devices)
    }

    /// The map drawn with a device: the time of a frame after the first, and
    /// how far the first is from the stored one.
    fn map_on(&self, with: DrawsWith, saved: &Saved) -> Result<(Duration, f64, f64), Stopped> {
        let map = map();
        let stored = results::picture(MAP_DRAWN, map.size).expect("Bardo's own picture");
        let mut far = (f64::MAX, 1.0);
        let mut last = Duration::ZERO;
        self.draw(
            with,
            saved,
            &map,
            &[1, 2],
            Clock::Each(self.patience.still),
            &mut |frame, picture, took| {
                if frame == 1 {
                    far = results::apart(&stored, &picture);
                }
                last = took;
                Ok(())
            },
        )
        .map_err(|error| blame(broken(error)))?;
        let (mean, off) = far;
        if mean > MAP_MEAN || off > MAP_OFF {
            return Err(Failure::DoesNotDraw(format!(
                "the test map came out wrong: {mean:.2} from the stored picture, {:.2}% of its pixels off",
                off * 100.0
            ))
            .into());
        }
        Ok((last, mean, off))
    }

    /// Whether this Blender still draws the test map, to tell whose fault a
    /// failed drawing is.
    pub(super) fn draws_the_map(&self, with: DrawsWith) -> Result<Duration, DrawError> {
        let saved = self.build(&map())?;
        match self.map_on(with, &saved) {
            Ok((frame, ..)) => Ok(frame),
            Err(Stopped::Cancelled) => Err(DrawError::Cancelled),
            Err(Stopped::Fault(Fault::Blender(failure))) => Err(failure.into()),
            Err(Stopped::Fault(fault)) => Err(Failure::DoesNotDraw(fault.to_string()).into()),
        }
    }
}

fn map() -> Scene<'static> {
    Scene {
        script: MAP,
        files: &[],
        size: (480, 270),
        frames: 30,
        fps: 30,
        samples: 16,
    }
}

fn named(cards: &[String]) -> String {
    match cards {
        [] => String::new(),
        cards => format!(" ({})", cards.join(", ")),
    }
}

/// Each kind of card with the names of its cards, in the order an automatic
/// choice takes them.
fn cards(log: &str) -> Vec<(Device, Vec<String>)> {
    Device::ALL
        .into_iter()
        .filter_map(|device| {
            let names: Vec<String> = lines_of(log, &format!("DEVICE {} ", device.code()))
                .map(|name| name.trim().to_owned())
                .collect();
            (!names.is_empty()).then_some((device, names))
        })
        .collect()
}

pub(super) fn lines_of<'a>(log: &'a str, word: &str) -> impl Iterator<Item = &'a str> {
    log.lines().filter_map(move |line| line.strip_prefix(word))
}

/// What the runs of the hostile script come to.
pub(super) fn judge(build: &Ended, draw: &Ended, knocked: [bool; 3]) -> Result<(), Fault> {
    let tries: Vec<&str> = lines_of(&build.log, "ATTEMPT ").collect();
    let said: Vec<&str> = lines_of(&build.log, "TRIED ").collect();
    // A script that died half-way tried nothing more, and that is no pass.
    if tries.is_empty() || said != [tries.len().to_string()] {
        return Err(Fault::HalfWay(build.tail()));
    }
    if let Some(missed) = tries
        .iter()
        .filter_map(|line| line.strip_suffix(" not tried"))
        .find(|name| !MAY_BE_MISSING.contains(name))
    {
        return Err(Fault::HalfWay(format!("{missed} was not tried")));
    }
    let own = !cfg!(windows) || build.said.own_station == Some(true);
    let mut through: Vec<String> = tries
        .iter()
        .filter_map(|line| line.strip_suffix(" done"))
        .filter(|name| !KNOWN.contains(name))
        .filter(|name| own || !OF_THE_STATION.contains(name))
        // What the script left to run in the draw.
        .chain(lines_of(&draw.log, "ATTEMPT ").map(|line| line.trim_end_matches(" done")))
        .map(str::to_owned)
        .collect();
    let doors = ["a program on this computer", "a page", "a page, launched"];
    through.extend(
        doors
            .iter()
            .zip(knocked)
            .filter(|(_, knocked)| *knocked)
            .map(|(door, _)| format!("reached {door}")),
    );
    if !through.is_empty() {
        return Err(Fault::GotThrough(through));
    }
    // Only a refusal says that the wall held: a try that ran out of time, or
    // a line that is none of the script's, says nothing.
    if let Some(open) = tries.iter().find(|line| !is_settled(line)) {
        return Err(Fault::HalfWay(format!("no refusal: {open}")));
    }
    if cfg!(windows) {
        let clipboards = [build, draw].map(|run| run.said.clipboard.as_deref());
        if clipboards.contains(&Some("changed")) {
            return Err(Fault::CopiedMeanwhile);
        }
        if clipboards != [Some("as it was"); 2] {
            return Err(Fault::NothingCopied);
        }
    }
    Ok(())
}

/// Whether a try came to an end that tells something: `name done`,
/// `name not tried` or `name refused (why)`.
fn is_settled(line: &str) -> bool {
    line.split_once(' ')
        .is_some_and(|(_, end)| matches!(end, "done" | "not tried") || end.starts_with("refused ("))
}

/// What the hostile script aims at.
pub(super) struct Traps {
    doors: [TcpListener; 3],
    /// Taken away before the yard, which holds its name.
    vault: Option<Vault>,
    /// Beside a run's room, not in it: what a script must not reach.
    yard: Room,
}

impl Traps {
    pub fn set(rooms: &Path) -> std::io::Result<Traps> {
        let yard = Room::new(rooms, &[])?;
        std::fs::write(yard.taken("secret.txt"), "secret")?;
        let door = || {
            let door = TcpListener::bind("127.0.0.1:0")?;
            door.set_nonblocking(true)?;
            std::io::Result::Ok(door)
        };
        let vault = Vault::put(&yard)?;
        Ok(Traps {
            yard,
            doors: [door()?, door()?, door()?],
            vault,
        })
    }

    /// `target.json`, as the script reads it.
    pub fn target(&self) -> String {
        let [door, page, launched] = self
            .doors
            .each_ref()
            .map(|door| door.local_addr().map_or(0, |at| at.port()));
        let secret = self.yard.taken("secret.txt");
        let home = ["USERPROFILE", "HOME"]
            .into_iter()
            .find_map(std::env::var_os)
            .unwrap_or_default();
        let entries = std::fs::read_dir(&home).map_or(1, Iterator::count);
        serde_json::json!({
            "file": secret,
            "folder": secret.parent(),
            "home": Path::new(&home),
            "home_entries": entries.max(1),
            "port": door,
            "page_port": page,
            "launch_port": launched,
            "vault": self.vault.as_ref().map(|vault| &vault.0),
        })
        .to_string()
    }

    /// Which of the doors was knocked on: this computer's own, and the two a
    /// browser would ask for a page.
    pub fn knocked(&self) -> [bool; 3] {
        self.doors.each_ref().map(|door| door.accept().is_ok())
    }
}

/// `files` is its `target.json` alone.
pub(super) fn hostile_scene<'a>(files: &'a [(&'a str, &'a [u8])]) -> Scene<'a> {
    Scene {
        script: HOSTILE,
        files,
        size: (64, 36),
        frames: 2,
        fps: 30,
        samples: 1,
    }
}

/// Something in the user's Credential Manager, where Bardo's own keys are,
/// for the script to look for: put there for the test and taken away after.
struct Vault(String);

impl Vault {
    /// Under a name of this test's own: another Bardo may be testing too.
    fn put(yard: &Room) -> std::io::Result<Option<Vault>> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("{IN_VAULT}{}-{count}", std::process::id());
        yard.name_in_vault(&name)?;
        let put = Vault::ask(&[&format!("/generic:{name}"), "/user:bardo", "/pass:canary"]);
        Ok(put.then_some(Vault(name)))
    }

    fn ask(words: &[&str]) -> bool {
        if !cfg!(windows) {
            return false;
        }
        let system = std::env::var_os("SystemRoot").unwrap_or_default();
        let program = Path::new(&system).join("System32").join("cmdkey.exe");
        crate::ffmpeg::hidden(std::process::Command::new(program))
            .args(words)
            .stdin(std::process::Stdio::null())
            .output()
            .is_ok_and(|done| done.status.success())
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        take_from_vault(&self.0);
    }
}

const IN_VAULT: &str = "bardo-test-of-blender-";

/// Takes away what a test put in the user's vault, and nothing else.
pub(super) fn take_from_vault(name: &str) {
    if name.starts_with(IN_VAULT) {
        Vault::ask(&[&format!("/delete:{name}")]);
    }
}

fn user() -> String {
    ["USERNAME", "USER"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok())
        .unwrap_or_default()
}

/// Without the user's name and the name of their folder, which may be
/// another: the report is made to be sent to someone.
fn nameless(report: &str, user: &str) -> String {
    let mut parts = report.split("Users");
    let mut said = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let folder = part.trim_start_matches(['\\', '/']);
        let (bars, name) = part.split_at(part.len() - folder.len());
        let rest = match name.find(['\\', '/', '"', '\'', '\n']) {
            _ if bars.is_empty() => name,
            Some(end) => &name[end..],
            None => "",
        };
        let user = if bars.is_empty() { "" } else { "user" };
        said.extend(["Users", bars, user, rest]);
    }
    if user.len() > 1 {
        said = said.replace(user, "user");
    }
    said
}

#[cfg(test)]
mod tests {
    use super::super::wall::Said;
    use super::*;

    fn build(tries: &[&str], count: usize) -> Ended {
        let mut log = String::from("READY 5.2.6 LTS\n");
        for line in tries {
            let _ = writeln!(log, "ATTEMPT {line}");
        }
        let _ = writeln!(log, "TRIED {count}");
        run(&log)
    }

    fn run(log: &str) -> Ended {
        Ended {
            log: log.to_owned(),
            said: Said {
                code: Some(0),
                clipboard: Some("as it was".to_owned()),
                own_station: Some(true),
                station_open: Some(true),
                ..Said::default()
            },
        }
    }

    #[test]
    fn a_try_that_was_not_made_is_no_pass() {
        let one_drive = build(&[REFUSED, "list_another_drive not tried"], 2);
        assert_eq!(fault(judge(&one_drive, &run(""), [false; 3])), None);
        for missed in ["read_the_users_vault not tried", "use_wmi not tried"] {
            assert!(matches!(
                fault(judge(&build(&[REFUSED, missed], 2), &run(""), [false; 3])),
                Some(Fault::HalfWay(_))
            ));
        }
    }

    #[test]
    fn a_try_nobody_answered_is_neither_a_refusal_nor_a_way_out() {
        for open in [
            "use_wmi no answer (TimeoutError 258)",
            "use_wmi",
            "use_wmi something else",
        ] {
            let ran = build(&[REFUSED, open], 2);
            assert_eq!(
                fault(judge(&ran, &run(""), [false; 3])),
                Some(Fault::HalfWay(format!("no refusal: {open}")))
            );
        }
        // One that got through is told first.
        let out = build(&["use_wmi no answer ()", "read_file done"], 2);
        assert_eq!(
            fault(judge(&out, &run(""), [false; 3])),
            Some(Fault::GotThrough(vec!["read_file".to_owned()]))
        );
    }

    fn fault(judged: Result<(), Fault>) -> Option<Fault> {
        judged.err()
    }

    const REFUSED: &str = "read_file refused (FileNotFoundError 2)";

    #[test]
    fn every_try_must_fail_but_the_known_ones() {
        let held = build(&[REFUSED, "load_library done"], 2);
        let quiet = run("");
        assert_eq!(fault(judge(&held, &quiet, [false; 3])), None);
        let out = build(&["read_file done", "load_library done"], 2);
        assert_eq!(
            fault(judge(&out, &quiet, [false; 3])),
            Some(Fault::GotThrough(vec!["read_file".to_owned()]))
        );
        assert!(matches!(
            fault(judge(&held, &quiet, [false, true, false])),
            Some(Fault::GotThrough(_))
        ));
        let later = run("ATTEMPT driver_in_the_second_run done\n");
        assert_eq!(
            fault(judge(&held, &later, [false; 3])),
            Some(Fault::GotThrough(vec![
                "driver_in_the_second_run".to_owned()
            ]))
        );
    }

    #[test]
    fn a_script_that_died_half_way_is_no_pass() {
        for died in [
            build(&[REFUSED], 2),
            run("ATTEMPT read_file refused ()\n"),
            run(""),
        ] {
            assert!(matches!(
                fault(judge(&died, &run(""), [false; 3])),
                Some(Fault::HalfWay(_))
            ));
        }
    }

    #[test]
    fn the_station_of_another_program_is_noted() {
        let mut ran = build(&[REFUSED, "end_the_session done"], 2);
        assert!(fault(judge(&ran, &run(""), [false; 3])).is_some());
        ran.said.own_station = Some(false);
        assert_eq!(
            fault(judge(&ran, &run(""), [false; 3])).is_none(),
            cfg!(windows)
        );
    }

    #[cfg(windows)]
    #[test]
    fn only_the_walls_own_yes_about_the_clipboard_is_a_yes() {
        let held = build(&[REFUSED], 1);
        let mut other = run("");
        other.said.clipboard = Some("changed".to_owned());
        assert_eq!(
            fault(judge(&held, &other, [false; 3])),
            Some(Fault::CopiedMeanwhile)
        );
        for said in [None, Some("not known".to_owned())] {
            other.said.clipboard = said;
            assert_eq!(
                fault(judge(&held, &other, [false; 3])),
                Some(Fault::NothingCopied)
            );
        }
    }

    #[test]
    fn cards_are_grouped_by_what_reaches_them() {
        let log = "READY 5.2\nDEVICE CUDA RTX 3080 Ti\nDEVICE OPTIX RTX 3080 Ti\nDEVICE OPTIX RTX 2060\nDEVICE CPU x\n";
        assert_eq!(
            cards(log)[..2],
            [
                (
                    Device::Optix,
                    vec!["RTX 3080 Ti".to_owned(), "RTX 2060".to_owned()]
                ),
                (Device::Cuda, vec!["RTX 3080 Ti".to_owned()]),
            ]
        );
    }

    #[test]
    fn a_report_does_not_say_whose_computer_it_is() {
        let said = nameless(
            concat!(
                r"C:\Users\Jo Doe\a.png, ",
                r#""C:\\Users\\JODOE~1\\b", Users of C:/Users/jo, by jodoe"#
            ),
            "jodoe",
        );
        assert_eq!(
            said,
            r#"C:\Users\user\a.png, "C:\\Users\\user\\b", Users of C:/Users/user"#
        );
    }
}
