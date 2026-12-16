//! *Motion guide (C++)* (#623, ADR-0062): the reference engine
//! (cth9191/cpp-motion-guide, MIT) with Bardo's one fixed film
//! (`native/motion-guide/film_json.cpp`), built with MSVC in Windows CI by
//! `cargo xtask build-motion-guide` and shipped as a sidecar in the
//! [`INSTALLED_DIR`] folder beside `bardo.exe`.
//!
//! The folder holds two engines, one subfolder each: [`CppEngine::Direct3D11`]
//! (`film.exe`, the Direct3D 11 `Guide.dll`, `preview.hlsl`) and
//! [`CppEngine::Processor`] (`film.exe`, the processor's `Guide.dll`), each
//! with the Microsoft C++ runtime beside it. Bardo starts `film.exe` with
//! its own folder as the working directory (the Direct3D engine opens
//! `preview.hlsl` by a relative path), sends it the checked guide on
//! standard input and reads raw RGB frames from its standard output, as
//! the ffmpeg sidecar's streams are read (ADR-0007): a crash stays in the
//! child, and cancelling is killing it.
//!
//! The engine draws 1920 × 1080 only, as it is: any other size is refused
//! with that reason, and Bardo never draws the guide with the Rust renderer
//! instead by itself. Choosing the processor when Direct3D 11 cannot start
//! is a choice inside this one renderer, as the Rust renderer's own CPU
//! path is.

use std::io::{Read as _, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bardo_domain::{GuidePass, MotionGuide};

use crate::ffmpeg::{MediaError, Monitor};

/// The folder beside the Bardo executable that the installer fills.
pub const INSTALLED_DIR: &str = "motion-guide";

/// The environment variable naming a built engine folder.
/// `.cargo/config.toml` points it at `.motion-guide` for cargo runs, where
/// `cargo xtask build-motion-guide` leaves it.
pub const DIR_VARIABLE: &str = "BARDO_MOTION_GUIDE_DIR";

/// The only picture size the engine draws, as it is (`W`, `H` and the 1920
/// in the focal length are constants in the engine).
pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// How the film is told where the scene is; `-` is standard input.
pub const SCENE_VARIABLE: &str = "MOTION_GUIDE_SCENE";

/// How often a run checks [`Monitor::should_stop`] while the engine is
/// quiet.
const POLL: Duration = Duration::from_millis(100);

/// Frames read ahead of the sink at most: the engine keeps four in flight.
const AHEAD: usize = 4;

/// How long a film that has written every frame has to exit before it is
/// ended: its frames are all in, so the run counts as drawn.
const GRACE: Duration = Duration::from_secs(5);

/// What drew a guide.
// TODO(#622): shared with the Rust renderer's port in `motion_guide`; the
// slice that merges second keeps one copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideDevice {
    /// A graphics device, by the name the system gives it.
    Gpu(String),
    /// The processor.
    Cpu,
}

/// Why a guide was not drawn.
// TODO(#622): shared with the Rust renderer's port, as `GuideDevice`.
#[derive(Debug, thiserror::Error)]
pub enum GuideError {
    #[error("cancelled")]
    Cancelled,
    /// The renderer does not draw this size; the text says which it draws.
    #[error("{0}")]
    Size(String),
    /// The renderer is not on this computer.
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Renderer(String),
    #[error(transparent)]
    Media(#[from] MediaError),
}

/// One of the engine's two builds, each in a subfolder of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CppEngine {
    /// Direct3D 11, on the graphics card or on Windows' software device.
    Direct3D11,
    /// The engine's processor fallback (`cpu.cpp`).
    Processor,
}

impl CppEngine {
    /// In the order they are tried.
    pub const ALL: [CppEngine; 2] = [CppEngine::Direct3D11, CppEngine::Processor];

    /// The subfolder that holds this build.
    pub fn folder(self) -> &'static str {
        match self {
            CppEngine::Direct3D11 => "d3d11",
            CppEngine::Processor => "cpu",
        }
    }

    /// The files this build needs in its folder, the film first. On
    /// Windows the engine is a library beside the film; elsewhere (a
    /// development build of the processor engine with g++, as the spike
    /// did) it is linked into it.
    pub fn files(self) -> Vec<String> {
        let mut files = vec![format!("film{}", std::env::consts::EXE_SUFFIX)];
        if cfg!(windows) {
            files.push("Guide.dll".into());
        }
        if self == CppEngine::Direct3D11 {
            files.push("preview.hlsl".into());
        }
        files
    }
}

/// A located C++ engine: the folder and the builds it holds.
#[derive(Debug, Clone)]
pub struct CppGuide {
    dir: PathBuf,
    engines: Vec<CppEngine>,
}

impl CppGuide {
    /// Finds the engine in, by order: the folder [`DIR_VARIABLE`] names and
    /// the [`INSTALLED_DIR`] folder next to the running executable. Without
    /// one, the renderer reads as unavailable and Bardo goes on without it.
    pub fn locate() -> Result<CppGuide, GuideError> {
        let mut candidates = Vec::new();
        if let Some(dir) = std::env::var_os(DIR_VARIABLE) {
            candidates.push(PathBuf::from(dir));
        }
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join(INSTALLED_DIR)))
        {
            candidates.push(dir);
        }
        let mut tried = Vec::new();
        for dir in candidates {
            match CppGuide::in_dir(&dir) {
                Ok(found) => return Ok(found),
                Err(_) => tried.push(dir.display().to_string()),
            }
        }
        Err(unavailable(&tried))
    }

    /// The engine in `dir`: the builds whose files are all there.
    pub fn in_dir(dir: &Path) -> Result<CppGuide, GuideError> {
        // Absolute: the film starts in its own folder, so a relative path
        // would be read from there.
        let dir = &std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        let engines: Vec<CppEngine> = CppEngine::ALL
            .into_iter()
            .filter(|engine| {
                let folder = dir.join(engine.folder());
                engine
                    .files()
                    .iter()
                    .all(|name| folder.join(name).is_file())
            })
            .collect();
        if engines.is_empty() {
            return Err(unavailable(&[dir.display().to_string()]));
        }
        Ok(CppGuide {
            dir: dir.to_path_buf(),
            engines,
        })
    }

    /// The builds found, in the order they are tried.
    pub fn engines(&self) -> &[CppEngine] {
        &self.engines
    }

    /// The same engine with only `engine` to draw with (for checks of each
    /// build).
    pub fn only(mut self, engine: CppEngine) -> CppGuide {
        self.engines.retain(|e| *e == engine);
        self
    }

    /// Draws `frames` of `guide` in `pass` at `width` × `height` and hands
    /// each to `sink`, in order: RGB, three bytes a pixel, rows top to
    /// bottom. Direct3D 11 draws it; when that build cannot start (no
    /// usable device), the processor does. A run that fails after its
    /// first frame, or that the film refuses, is an error, never drawn
    /// again. The processor build draws the Rust CPU path's bytes; Direct3D
    /// 11 differs from them only on triangle edges (spike #606).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        guide: &MotionGuide,
        pass: GuidePass,
        width: u32,
        height: u32,
        frames: Range<u32>,
        monitor: &dyn Monitor,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), MediaError>,
    ) -> Result<GuideDevice, GuideError> {
        if (width, height) != (WIDTH, HEIGHT) {
            return Err(GuideError::Size(format!(
                "The C++ engine draws {WIDTH} × {HEIGHT} only; this guide is {width} × {height}."
            )));
        }
        if frames.is_empty() || frames.end > guide.frames() {
            return Err(GuideError::Renderer(format!(
                "frames {}..{} are not within the guide's {} frames",
                frames.start,
                frames.end,
                guide.frames()
            )));
        }
        let scene = guide.to_json();
        let mut failures = Vec::new();
        for &engine in &self.engines {
            match self.run(engine, &scene, pass, &frames, monitor, sink) {
                Ok(device) => return Ok(device),
                Err(Run::DidNotStart(why)) => {
                    failures.push(format!("{}: {why}", engine.folder()));
                }
                Err(Run::Failed(error)) => return Err(error),
            }
        }
        Err(GuideError::Renderer(format!(
            "the C++ engine could not start ({})",
            failures.join("; ")
        )))
    }

    fn run(
        &self,
        engine: CppEngine,
        scene: &str,
        pass: GuidePass,
        frames: &Range<u32>,
        monitor: &dyn Monitor,
        sink: &mut dyn FnMut(&[u8]) -> Result<(), MediaError>,
    ) -> Result<GuideDevice, Run> {
        let folder = self.dir.join(engine.folder());
        let program = folder.join(&engine.files()[0]);
        let count = frames.end - frames.start;
        let clean = u32::from(pass == GuidePass::Clean);
        let mut command = crate::ffmpeg::hidden(Command::new(&program));
        command
            .current_dir(&folder)
            .env(SCENE_VARIABLE, "-")
            .args([frames.start, count, pass.layer(), clean].map(|n| n.to_string()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = command
            .spawn()
            .map_err(|error| Run::DidNotStart(format!("could not start: {error}")))?;
        let mut child = crate::ffmpeg::ChildGuard(child);
        let stderr = crate::ffmpeg::collect_stderr(&mut child.0);

        // The film reads the whole scene before it draws: a thread writes
        // it, so a film that never reads cannot stall Bardo.
        let mut stdin = child.0.stdin.take().expect("stdin is piped");
        let text = scene.as_bytes().to_vec();
        thread::spawn(move || {
            let _ = stdin.write_all(&text);
        });

        let frame_bytes = (WIDTH * HEIGHT * 3) as usize;
        let (sender, received) = mpsc::sync_channel::<Vec<u8>>(AHEAD);
        let mut stdout = child.0.stdout.take().expect("stdout is piped");
        thread::spawn(move || {
            loop {
                let mut frame = vec![0u8; frame_bytes];
                if stdout.read_exact(&mut frame).is_err() || sender.send(frame).is_err() {
                    break;
                }
            }
        });

        let mut drawn = 0u32;
        loop {
            if monitor.should_stop() {
                return Err(Run::Failed(GuideError::Cancelled));
            }
            match received.recv_timeout(POLL) {
                Ok(frame) => {
                    sink(&frame).map_err(|error| Run::Failed(error.into()))?;
                    drawn += 1;
                    monitor.progress(drawn as f32 / count as f32);
                    if drawn == count {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        // A film that hangs after its frames is still cancelled, and one
        // that wrote them all is ended after a grace period.
        let waiting = std::time::Instant::now();
        let status = loop {
            match child.0.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if monitor.should_stop() => {
                    return Err(Run::Failed(GuideError::Cancelled));
                }
                Ok(None) if drawn == count && waiting.elapsed() > GRACE => break None,
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(error) => return Err(Run::Failed(MediaError::Io(error).into())),
            }
        };
        let Some(status) = status else {
            // ChildGuard ends it; its frames are all in.
            return Ok(device(engine, ""));
        };
        let log = stderr.join().unwrap_or_default();
        let tail = crate::ffmpeg::last_lines(&log, 5);
        if drawn == count && status.success() {
            return Ok(device(engine, &log));
        }
        let why = if tail.is_empty() {
            format!("{status}")
        } else {
            format!("{status}: {tail}")
        };
        // The film's own refusals (1: a frame or its range, 2: the scene)
        // would come again from the other build: only a failure to start
        // the engine (3: Direct3D setup, or the program not loading) lets
        // the processor draw instead.
        let refused = matches!(status.code(), Some(1 | 2));
        if drawn == 0 && !refused {
            Err(Run::DidNotStart(why))
        } else if drawn == 0 {
            Err(Run::Failed(GuideError::Renderer(format!(
                "the C++ engine refused the guide ({why})"
            ))))
        } else {
            Err(Run::Failed(GuideError::Renderer(format!(
                "the C++ engine stopped after {drawn} of {count} frames ({why})"
            ))))
        }
    }
}

/// How one build's run ended, when it did not draw every frame.
enum Run {
    /// No frame came: the next build may draw instead.
    DidNotStart(String),
    Failed(GuideError),
}

fn unavailable(tried: &[String]) -> GuideError {
    GuideError::Unavailable(format!(
        "The C++ engine is not installed (looked in {}).",
        tried.join(", ")
    ))
}

/// What drew the frames: the engine prints "Hardware adapter: <name>" on
/// stderr when it starts.
fn device(engine: CppEngine, log: &str) -> GuideDevice {
    match engine {
        CppEngine::Processor => GuideDevice::Cpu,
        CppEngine::Direct3D11 => GuideDevice::Gpu(
            log.lines()
                .find_map(|line| line.trim().strip_prefix("Hardware adapter: "))
                .map(str::to_owned)
                .unwrap_or_else(|| "Direct3D 11".to_owned()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_is_named_from_the_engines_log() {
        assert_eq!(
            device(
                CppEngine::Direct3D11,
                "Hardware adapter: Microsoft Basic Render Driver\nShot 1\n"
            ),
            GuideDevice::Gpu("Microsoft Basic Render Driver".into())
        );
        assert_eq!(
            device(CppEngine::Direct3D11, ""),
            GuideDevice::Gpu("Direct3D 11".into())
        );
        assert_eq!(
            device(
                CppEngine::Processor,
                "Hardware adapter: CPU (C++ software renderer, 4 workers)"
            ),
            GuideDevice::Cpu
        );
    }

    #[test]
    fn each_build_needs_its_files() {
        let d3d = CppEngine::Direct3D11.files();
        assert!(d3d[0].starts_with("film"));
        assert!(d3d.contains(&"preview.hlsl".to_string()));
        assert!(
            !CppEngine::Processor
                .files()
                .contains(&"preview.hlsl".to_string())
        );
        assert_eq!(
            CppEngine::Direct3D11
                .files()
                .contains(&"Guide.dll".to_string()),
            cfg!(windows)
        );
    }
}
