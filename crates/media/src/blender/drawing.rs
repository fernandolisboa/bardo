//! Drawing a scene in its two runs, and a clip frame by frame: what is
//! accepted is kept, so that a drawing that was stopped goes on.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bardo_domain::RgbFrame;
use image::RgbImage;
use sha2::{Digest as _, Sha256};

use super::room::{Full, Room};
use super::wall::{self, Cut, Ended, Order};
use super::{
    Bench, BlenderProgram, Blenders, Device, DrawError, DrawsWith, Failure, Refused, Scene,
    SceneFault, is_plain_name, results,
};
use crate::ffmpeg::{FrameSink, MediaError, Monitor};

pub(super) const RUNNER: &str = include_str!("runner.py");

/// The most a saved scene may hold.
const MOST_SAVED: u64 = 1 << 30;

/// Two drawings of one frame by one device, a little apart: Cycles draws the
/// same noise each time, and cards round their own way.
const SAME_MEAN: f64 = 1.0;
const SAME_OFF: f64 = 0.002;

/// A frame drawn on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Still {
    pub frame: u32,
    pub picture: RgbFrame,
    pub took: Duration,
}

/// Frames drawn on their own.
#[derive(Debug, Clone, PartialEq)]
pub struct Stills {
    pub frames: Vec<Still>,
    /// What the script told while it built the scene ([`told`]).
    pub told: Vec<String>,
}

/// A clip drawn whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// What the middle one of the frames drawn now took; none when all were
    /// kept from before.
    pub frame: Option<Duration>,
    /// What the script told while it built the scene ([`told`]).
    pub told: Vec<String>,
}

/// What a script tells of what it built, one line each: `FACT ...`. It is
/// read as what a hostile file could have written.
fn told(ended: &Ended) -> Vec<String> {
    ended
        .log
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix("FACT "))
        .map(str::to_owned)
        .collect()
}

/// Which step of a scene a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Version,
    Devices,
    Build,
    Draw,
}

impl Part {
    fn word(self) -> &'static str {
        match self {
            Part::Version => "version",
            Part::Devices => "devices",
            Part::Build => "build",
            Part::Draw => "draw",
        }
    }
}

/// A scene a build saved, in Bardo's own copy.
pub(super) struct Saved {
    room: Room,
    pub ended: Ended,
}

impl Saved {
    fn path(&self) -> PathBuf {
        self.room.taken("scene.blend")
    }
}

/// How long each frame of a drawing may take.
#[derive(Debug, Clone, Copy)]
pub(super) enum Clock {
    Each(Duration),
    /// The first, then ten times the slowest, at least so much.
    Growing(Duration, Duration),
}

impl Clock {
    fn first(self) -> Duration {
        match self {
            Clock::Each(limit) | Clock::Growing(limit, _) => limit,
        }
    }

    fn after(self, slowest: Duration) -> Duration {
        match self {
            Clock::Each(limit) => limit,
            Clock::Growing(_, least) => (slowest * 10).max(least),
        }
    }
}

/// Why a drawing stopped.
pub(super) enum Broken {
    /// At this frame, which is worth another try.
    At(u32, SceneFault),
    For(DrawError),
}

impl<E: Into<DrawError>> From<E> for Broken {
    fn from(error: E) -> Broken {
        Broken::For(error.into())
    }
}

/// Takes a frame, with the seconds Blender says it took.
pub(super) type Take<'a> = &'a mut dyn FnMut(u32, RgbImage, Duration) -> Result<(), DrawError>;

/// Gives a clip its encoder.
pub type SinkMaker<'a> = &'a dyn Fn() -> Result<Box<dyn FrameSink>, MediaError>;

/// Whether Blender started at all, and where its script would not be able to
/// see. Only what is printed before a script can print is believed.
pub(super) fn started(ended: &Ended) -> Result<(), Failure> {
    if !ended.log.lines().any(|line| line.starts_with("READY ")) {
        return Err(if ended.said.station_open == Some(false) {
            Failure::StationClosed
        } else {
            Failure::DidNotStart(ended.tail())
        });
    }
    let first = ended
        .log
        .lines()
        .find(|line| line.starts_with("HELD ") || line.starts_with("SEEN the user's screen"));
    match first {
        Some(line) if line.starts_with("SEEN") => Err(Failure::ScreenInReach),
        _ => Ok(()),
    }
}

/// What the runner refused, if that is how the run ended.
fn refused(ended: &Ended) -> Option<SceneFault> {
    let why = ended
        .log
        .lines()
        .rev()
        .find_map(|line| line.trim_end().strip_prefix("REFUSED "))?;
    match why {
        "no camera" => Some(SceneFault::NoCamera),
        "a camera of another kind" => Some(SceneFault::OtherCamera),
        "a shader with code of its own" => Some(SceneFault::OwnShader),
        _ => None,
    }
}

/// What a scene leaves that cannot be counted is its fault as much as what
/// is too much.
fn full(full: Full) -> DrawError {
    match full {
        Full::Disk => Failure::DiskFull.into(),
        Full::Room | Full::Uncounted(_) => SceneFault::TooMuch.into(),
    }
}

impl Bench<'_> {
    /// One run of Blender behind the wall.
    pub(super) fn run<E>(
        &self,
        room: &Room,
        part: Part,
        apart: bool,
        pairs: &[(&str, String)],
        allowed: Duration,
        follow: &mut dyn FnMut(&str) -> Result<Option<Duration>, E>,
    ) -> Result<Ended, Cut<E>> {
        let mut words: Vec<String> = [
            "--background",
            "--factory-startup",
            "--offline-mode",
            "--disable-autoexec",
            "--python-exit-code",
            "3",
            "--python",
            &room.at("in/runner.py"),
            "--",
            &format!("step={}", part.word()),
            &format!("blind={}", u8::from(apart)),
        ]
        .map(str::to_owned)
        .to_vec();
        words.extend(pairs.iter().map(|(key, value)| format!("{key}={value}")));
        wall::run(
            &Order {
                blender: self.blender,
                words: &words,
                room,
                apart,
            },
            allowed,
            &|| self.monitor.should_stop(),
            follow,
        )
    }

    /// A room with Bardo's half in it, and `files`.
    pub(super) fn room(&self, files: &[(&str, &[u8])]) -> std::io::Result<Room> {
        let mut all = vec![("runner.py", RUNNER.as_bytes())];
        all.extend(files);
        Room::new(self.rooms, &all)
    }

    /// The build: runs the script, which only makes objects, and takes a copy
    /// of the scene it saved.
    pub(super) fn build(&self, scene: &Scene<'_>) -> Result<Saved, DrawError> {
        let names: Vec<String> = scene
            .files
            .iter()
            .map(|(name, _)| {
                debug_assert!(is_plain_name(name), "{name}");
                format!("files/{name}")
            })
            .collect();
        let mut files = vec![("scene.py", scene.script.as_bytes())];
        files.extend(
            names
                .iter()
                .zip(scene.files)
                .map(|(name, (_, bytes))| (name.as_str(), *bytes)),
        );
        let room = self.room(&files)?;
        let pairs = [
            ("scene", room.at("in/scene.py")),
            ("files", room.at("in/files")),
            ("built", room.at("out/scene.blend")),
            ("frames", scene.frames.to_string()),
            ("fps", scene.fps.to_string()),
        ];
        let allowed = self.patience.build;
        let ended = self
            .run::<DrawError>(
                &room,
                Part::Build,
                // Never where the screen can be seen: there is no way to ask
                // for it.
                true,
                &pairs,
                allowed,
                &mut |_| Ok(None),
            )
            .map_err(|cut| match cut {
                Cut::Stopped => DrawError::Cancelled,
                Cut::TimeUp => SceneFault::TooLong(allowed).into(),
                Cut::Full(why) => full(why),
                Cut::Failure(failure) => failure.into(),
                Cut::By(error) => error,
            })?;
        started(&ended)?;
        if !ended.went_well() {
            return Err(refused(&ended)
                .unwrap_or_else(|| SceneFault::Script(room.without_places(&ended.tail())))
                .into());
        }
        let saved = Saved { room, ended };
        results::copy(saved.room.held(), "scene.blend", MOST_SAVED, &saved.path())
            .map_err(SceneFault::from)?;
        results::done_with(saved.room.held(), "scene.blend");
        Ok(saved)
    }

    /// The draw: a second Blender opens what the build saved, with every
    /// script off, and draws `list` in its order.
    pub(super) fn draw(
        &self,
        with: DrawsWith,
        saved: &Saved,
        scene: &Scene<'_>,
        list: &[u32],
        clock: Clock,
        take: Take<'_>,
    ) -> Result<Ended, Broken> {
        // In a file: a command line on Windows has no room for a long clip's.
        let only: Vec<String> = list.iter().map(u32::to_string).collect();
        let room = self.room(&[("only.txt", only.join("\n").as_bytes())])?;
        std::fs::copy(saved.path(), room.at("in/scene.blend"))?;
        let pairs = [
            ("built", room.at("in/scene.blend")),
            ("out", room.at("out")),
            ("device", with.device.code().to_owned()),
            ("size", format!("{}x{}", scene.size.0, scene.size.1)),
            ("frames", scene.frames.to_string()),
            ("fps", scene.fps.to_string()),
            ("samples", scene.samples.to_string()),
            ("only", room.at("in/only.txt")),
        ];
        let mut next = 0;
        let (mut began, mut slowest) = (Instant::now(), Duration::ZERO);
        let done = self.run(
            &room,
            Part::Draw,
            with.apart,
            &pairs,
            clock.first(),
            &mut |line| {
                let Some(said) = line.strip_prefix("DREW ") else {
                    return Ok(None);
                };
                let (frame, seconds) = said.split_once(' ').unwrap_or((said, ""));
                let Some(expected) = list.get(next).filter(|n| n.to_string() == frame) else {
                    return Err(DrawError::from(Failure::DoesNotDraw(format!(
                        "it drew another frame: {line}"
                    ))));
                };
                slowest = slowest.max(began.elapsed());
                let name = format!("{expected:04}.png");
                let picture = results::read(room.held(), &name, results::most_of(scene.size))
                    .and_then(|bytes| results::picture(&bytes, scene.size))
                    .map_err(SceneFault::from)?;
                results::done_with(room.held(), &name);
                let took = seconds
                    .parse()
                    .ok()
                    .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                    .unwrap_or(slowest);
                take(*expected, picture, took)?;
                next += 1;
                began = Instant::now();
                Ok(Some(clock.after(slowest)))
            },
        );
        let at = list.get(next).copied();
        match (done, at) {
            // Every frame is there, however it ended after.
            (Ok(ended), None) => Ok(ended),
            (Ok(ended), Some(at)) => {
                started(&ended)?;
                if let Some(fault) = refused(&ended) {
                    return Err(fault.into());
                }
                if ended.log.lines().any(|line| line.starts_with("NO DEVICE ")) {
                    return Err(Failure::NoDevice(with.device).into());
                }
                Err(Broken::At(
                    at,
                    SceneFault::EndsBlender(at, room.without_places(&ended.tail())),
                ))
            }
            (Err(Cut::Stopped), _) => Err(DrawError::Cancelled.into()),
            (Err(Cut::TimeUp), Some(at)) => Err(Broken::At(at, SceneFault::TooSlow(at))),
            (Err(Cut::TimeUp), None) => {
                Err(Failure::DoesNotDraw("it did not end after its last frame".to_owned()).into())
            }
            (Err(Cut::Full(why)), _) => Err(full(why).into()),
            (Err(Cut::Failure(failure)), _) => Err(failure.into()),
            (Err(Cut::By(error)), _) => Err(error.into()),
        }
    }

    /// Draws `list`, a frame that failed once more in a new Blender. When it
    /// fails again the test map is drawn: if that comes, the scene is at
    /// fault, else Blender is.
    fn drawn(
        &self,
        with: DrawsWith,
        scene: &Scene<'_>,
        list: &[u32],
        clock: Clock,
        take: Take<'_>,
    ) -> Result<Vec<String>, DrawError> {
        let saved = self.build(scene)?;
        let (mut at, mut failed) = (0, None);
        loop {
            let mut done = 0;
            let drew = self.draw(
                with,
                &saved,
                scene,
                &list[at..],
                clock,
                &mut |frame, picture, took| {
                    take(frame, picture, took)?;
                    done += 1;
                    Ok(())
                },
            );
            at += done;
            match drew {
                Ok(_) => return Ok(told(&saved.ended)),
                Err(Broken::For(error)) => return Err(error),
                Err(Broken::At(frame, fault)) if failed == Some(frame) => {
                    return Err(match self.draws_the_map(with) {
                        Ok(_) => fault.into(),
                        Err(DrawError::CannotBeDrawn(why)) => {
                            Failure::DoesNotDraw(format!("nor the test map: {why}")).into()
                        }
                        Err(error) => error,
                    });
                }
                Err(Broken::At(frame, _)) => failed = Some(frame),
            }
        }
    }
}

impl Blenders {
    /// Frames of a scene, each with the time it took.
    pub fn stills(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        frames: &[u32],
        monitor: &dyn Monitor,
    ) -> Result<Stills, DrawError> {
        let _turn = self.turn(monitor)?;
        let mut stills = Vec::new();
        let clock = Clock::Each(self.patience.still);
        let told = self.bench(blender, monitor).drawn(
            with,
            scene,
            frames,
            clock,
            &mut |frame, picture, took| {
                let (width, height) = picture.dimensions();
                stills.push(Still {
                    frame,
                    picture: RgbFrame {
                        width,
                        height,
                        rgb: picture.into_raw(),
                    },
                    took,
                });
                monitor.progress(stills.len() as f32 / frames.len() as f32);
                Ok(())
            },
        )?;
        Ok(Stills {
            frames: stills,
            told,
        })
    }

    /// Draws a scene whole into the encoder `sink` makes. Each frame is kept
    /// in `kept`, a folder of its own, until the clip is made: a drawing
    /// that was stopped goes on from the last one, drawn again to see that
    /// this computer still draws the same; if not, it starts over.
    pub fn clip(
        &self,
        blender: &BlenderProgram,
        with: DrawsWith,
        scene: &Scene<'_>,
        kept: &Path,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Drawn, DrawError> {
        let _turn = self.turn(monitor)?;
        let kept = Kept::open(kept, scene)?;
        let first = match with.device {
            Device::Processor => self.patience.first_on_the_processor,
            _ => self.patience.first_on_a_card,
        };
        let clock = Clock::Growing(first, self.patience.least);
        let mut took = Vec::new();
        loop {
            let last = kept.last();
            monitor.progress(last as f32 / scene.frames as f32);
            if last == scene.frames {
                break;
            }
            let list: Vec<u32> = (last.max(1)..=scene.frames).collect();
            let mut differs = false;
            let drew = self.bench(blender, monitor).drawn(
                with,
                scene,
                &list,
                clock,
                &mut |frame, picture, time| {
                    if frame == last {
                        let (mean, off) = results::apart(&kept.frame(frame)?, &picture);
                        if mean > SAME_MEAN || off > SAME_OFF {
                            differs = true;
                            return Err(DrawError::Cancelled);
                        }
                    } else {
                        kept.keep(frame, &picture)?;
                        monitor.progress(frame as f32 / scene.frames as f32);
                    }
                    took.push(time);
                    Ok(())
                },
            );
            match drew {
                Err(DrawError::Cancelled) if differs => kept.start_over()?,
                Err(error) => return Err(error),
                Ok(told) => kept.tell(&told)?,
            }
        }
        let told = kept.told();
        let mut sink = sink()?;
        for frame in 1..=scene.frames {
            if monitor.should_stop() {
                return Err(DrawError::Cancelled);
            }
            sink.write(kept.frame(frame)?.as_raw())?;
        }
        sink.finish()?;
        kept.remove();
        took.sort_unstable();
        Ok(Drawn {
            frame: took.get(took.len() / 2).copied(),
            told,
        })
    }
}

/// The frames of a clip under way, in Bardo's own files.
struct Kept<'a> {
    folder: &'a Path,
    scene: &'a Scene<'a>,
}

const KEY: &str = "scene.txt";
const TOLD: &str = "told.txt";

impl<'a> Kept<'a> {
    /// Those kept for another scene, or drawn another way, are removed.
    fn open(folder: &'a Path, scene: &'a Scene<'a>) -> std::io::Result<Kept<'a>> {
        let kept = Kept { folder, scene };
        if std::fs::read_to_string(folder.join(KEY)).ok() != Some(kept.key()) {
            kept.start_over()?;
        }
        // A computer that lost its power can leave a frame half written: it
        // is taken away, and the drawing goes on from the one before.
        for frame in 1..=kept.last() {
            if kept.frame(frame).is_err() {
                break;
            }
        }
        Ok(kept)
    }

    /// Everything a frame comes from, but the computer.
    fn key(&self) -> String {
        let scene = self.scene;
        let mut hash = Sha256::new();
        let mut part = |bytes: &[u8]| {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        part(RUNNER.as_bytes());
        part(scene.script.as_bytes());
        for (name, bytes) in scene.files {
            part(name.as_bytes());
            part(bytes);
        }
        let (width, height) = scene.size;
        for number in [width, height, scene.frames, scene.fps, scene.samples] {
            part(&number.to_le_bytes());
        }
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn start_over(&self) -> std::io::Result<()> {
        if self.folder.exists() {
            std::fs::remove_dir_all(self.folder)?;
        }
        std::fs::create_dir_all(self.folder)?;
        std::fs::write(self.folder.join(KEY), self.key())
    }

    /// What the script told, for a drawing that goes on with every frame
    /// drawn before.
    fn tell(&self, told: &[String]) -> std::io::Result<()> {
        std::fs::write(self.folder.join(TOLD), told.join("\n"))
    }

    fn told(&self) -> Vec<String> {
        let told = std::fs::read_to_string(self.folder.join(TOLD)).unwrap_or_default();
        told.lines().map(str::to_owned).collect()
    }

    fn at(&self, frame: u32) -> PathBuf {
        self.folder.join(format!("{frame:04}.png"))
    }

    /// The last of the frames kept one after the other from the first.
    fn last(&self) -> u32 {
        (1..=self.scene.frames)
            .take_while(|frame| self.at(*frame).is_file())
            .last()
            .unwrap_or(0)
    }

    fn frame(&self, frame: u32) -> Result<RgbImage, DrawError> {
        let bytes = std::fs::read(self.at(frame))?;
        results::picture(&bytes, self.scene.size).map_err(|error: Refused| {
            // Bardo wrote it: something else changed it since.
            let _ = std::fs::remove_file(self.at(frame));
            DrawError::Files(std::io::Error::other(error))
        })
    }

    /// Whole or not at all.
    fn keep(&self, frame: u32, picture: &RgbImage) -> Result<(), DrawError> {
        let mut bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            &mut bytes,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        picture
            .write_with_encoder(encoder)
            .map_err(std::io::Error::other)?;
        let part = self.folder.join("part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(part, self.at(frame))?;
        Ok(())
    }

    fn remove(&self) {
        let _ = std::fs::remove_dir_all(self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(log: &str, open: Option<bool>) -> Ended {
        Ended {
            log: log.to_owned(),
            said: wall::Said {
                code: Some(1),
                station_open: open,
                ..wall::Said::default()
            },
        }
    }

    #[test]
    fn a_blender_that_does_not_start_is_told_from_a_closed_station() {
        assert!(matches!(
            started(&ended("Blender 5.2", Some(true))),
            Err(Failure::DidNotStart(_))
        ));
        assert_eq!(
            started(&ended("", Some(false))),
            Err(Failure::StationClosed)
        );
        // One that lets no container in and started all the same.
        assert_eq!(started(&ended("READY 5.2.6", Some(false))), Ok(()));
    }

    #[test]
    fn a_script_cannot_say_that_the_screen_was_in_reach() {
        let seen = "SEEN the user's screen can be reached from here";
        assert_eq!(
            started(&ended(&format!("READY 5.2.6\n{seen}"), None)),
            Err(Failure::ScreenInReach)
        );
        let held = format!("READY 5.2.6\nHELD away from the user's screen\n{seen}");
        assert_eq!(started(&ended(&held, None)), Ok(()));
    }

    #[test]
    fn a_frame_has_ten_times_the_slowest_and_never_too_little() {
        let clock = Clock::Growing(Duration::from_secs(600), Duration::from_secs(60));
        assert_eq!(clock.first(), Duration::from_secs(600));
        assert_eq!(clock.after(Duration::from_secs(1)), Duration::from_secs(60));
        assert_eq!(clock.after(Duration::from_secs(9)), Duration::from_secs(90));
    }

    #[test]
    fn frames_are_kept_for_one_scene_alone() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("kept");
        let scene = Scene {
            script: "pass",
            files: &[],
            size: (4, 2),
            frames: 5,
            fps: 30,
            samples: 1,
        };
        let kept = Kept::open(&folder, &scene).unwrap();
        assert_eq!(kept.last(), 0);
        let picture = RgbImage::from_pixel(4, 2, image::Rgb([1, 2, 3]));
        for frame in [1, 2, 4] {
            kept.keep(frame, &picture).unwrap();
        }
        let kept = Kept::open(&folder, &scene).unwrap();
        assert_eq!(kept.last(), 2, "4 has nothing before it");
        assert_eq!(kept.frame(2).unwrap(), picture);
        std::fs::write(folder.join("0002.png"), "cut").unwrap();
        assert!(kept.frame(2).is_err());
        assert_eq!(kept.last(), 1, "taken up from the one before");
        for other in [
            Scene {
                script: "pass ",
                ..scene
            },
            Scene {
                samples: 2,
                ..scene
            },
            Scene {
                files: &[("a", b"b")],
                ..scene
            },
        ] {
            kept.keep(1, &picture).unwrap();
            assert_eq!(Kept::open(&folder, &other).unwrap().last(), 0);
            Kept::open(&folder, &scene).unwrap();
        }
    }
}
