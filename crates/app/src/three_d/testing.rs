//! A Blender and a tile service that are not there, for tests.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_banks::{ElevationTile, ElevationTiles};
use bardo_domain::{BankError, RgbFrame};
use bardo_media::blender::{
    BlenderProgram, Device, DeviceTrial, DrawError, Drawn, DrawsWith, Failure, Passed, Scene,
    SceneFault, SinkMaker, Still, Stills, Timed, Trial, TrialStep,
};
use bardo_media::ffmpeg::Monitor;

use crate::blender_room::{BlenderRoom, BlenderRunner};

/// A scene it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    pub files: BTreeSet<String>,
    pub size: (u32, u32),
    pub frames: u32,
    pub samples: u32,
    /// The whole clip, not a picture of it.
    pub clip: bool,
    /// The model's script, for a written scene, and what it was told.
    pub script: Option<String>,
    pub told: String,
}

/// A Blender in its place, which draws nothing but black.
#[derive(Default)]
pub(crate) struct FakeBlender {
    pub installed: AtomicBool,
    /// Its card did not pass the test.
    pub no_card: AtomicBool,
    pub asked: Mutex<Vec<Asked>>,
    /// Every drawing waits at its first frame while this is on.
    pub hold: AtomicBool,
    /// What the next drawings end with.
    pub fails: Mutex<Option<Failure>>,
    /// They end because of what is in the scene.
    pub cannot: AtomicBool,
    /// A written scene's frames are all black, as any other's.
    pub black: AtomicBool,
}

/// A picture of two colours, another at each `frame`.
fn moving(size: (u32, u32), frame: u32) -> RgbFrame {
    let edge = frame % size.0;
    let rgb = (0..size.1)
        .flat_map(|_| 0..size.0)
        .flat_map(|x| {
            if x < edge {
                [230, 200, 40]
            } else {
                [20, 30, 60]
            }
        })
        .collect();
    RgbFrame {
        width: size.0,
        height: size.1,
        rgb,
    }
}

impl FakeBlender {
    pub(crate) fn clips(&self) -> Vec<Asked> {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|asked| asked.clip).cloned().collect()
    }

    fn take(&self, scene: &Scene<'_>, clip: bool, monitor: &dyn Monitor) -> Result<(), DrawError> {
        let text = |name: &str| {
            let file = scene.files.iter().find(|(of, _)| *of == name);
            file.map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        };
        self.asked.lock().unwrap().push(Asked {
            script: text("script.py"),
            told: text("told.json").unwrap_or_default(),
            files: (scene.files.iter())
                .map(|(name, _)| (*name).to_owned())
                .collect(),
            size: scene.size,
            frames: scene.frames,
            samples: scene.samples,
            clip,
        });
        while self.hold.load(Ordering::SeqCst) && !monitor.should_stop() {
            std::thread::sleep(Duration::from_millis(1));
        }
        if monitor.should_stop() {
            return Err(DrawError::Cancelled);
        }
        if self.cannot.load(Ordering::SeqCst) {
            return Err(DrawError::CannotBeDrawn(SceneFault::NoCamera));
        }
        match self.fails.lock().unwrap().clone() {
            Some(failure) => Err(failure.into()),
            None => Ok(()),
        }
    }
}

/// What the script tells of a 3D model: a cube of a metre, hit in its middle.
fn told() -> Vec<String> {
    [
        "model 12 1000 1000 1000 2500",
        "hits 3 3",
        "row - - -",
        "row - 0,0,0 -",
        "row - - -",
    ]
    .map(str::to_owned)
    .to_vec()
}

impl BlenderRunner for FakeBlender {
    fn found(&self) -> Vec<BlenderProgram> {
        match self.installed.load(Ordering::SeqCst) {
            true => vec![BlenderProgram::at(Path::new("/programs/blender/blender"))],
            false => Vec::new(),
        }
    }

    fn at(&self, path: &Path) -> Option<BlenderProgram> {
        Some(BlenderProgram::at(path))
    }

    fn test(&self, _: &BlenderProgram, _: &dyn Fn(TrialStep), _: &dyn Monitor) -> Option<Trial> {
        let passed = |device, millis| DeviceTrial {
            device,
            cards: Vec::new(),
            outcome: Ok(Timed {
                apart: device == Device::Processor,
                frame: Duration::from_millis(millis),
            }),
        };
        let mut devices = vec![passed(Device::Optix, 100), passed(Device::Processor, 500)];
        if self.no_card.load(Ordering::SeqCst) {
            devices.remove(0);
        }
        Some(Trial {
            outcome: Ok(Passed {
                version: "5.2.6 LTS".to_owned(),
                devices,
            }),
            report: String::new(),
        })
    }

    fn fingerprint(&self, _: &BlenderProgram) -> String {
        "today".to_owned()
    }

    fn stills(
        &self,
        _: &BlenderProgram,
        _: DrawsWith,
        scene: &Scene<'_>,
        frames: &[u32],
        monitor: &dyn Monitor,
    ) -> Result<Stills, DrawError> {
        self.take(scene, false, monitor)?;
        let written = (scene.files.iter()).any(|(name, _)| *name == "script.py");
        let moves = written && !self.black.load(Ordering::SeqCst);
        Ok(Stills {
            frames: (frames.iter())
                .map(|frame| Still {
                    frame: *frame,
                    picture: match moves {
                        true => moving(scene.size, *frame),
                        false => RgbFrame::black(scene.size.0, scene.size.1),
                    },
                    took: Duration::from_millis(900),
                })
                .collect(),
            told: told(),
        })
    }

    fn clip(
        &self,
        _: &BlenderProgram,
        _: DrawsWith,
        scene: &Scene<'_>,
        _: &Path,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Drawn, DrawError> {
        self.take(scene, true, monitor)?;
        let mut sink = sink()?;
        sink.write(b"a whole frame")?;
        sink.finish()?;
        Ok(Drawn {
            frame: Some(Duration::from_secs(2)),
            told: told(),
        })
    }

    fn sweep(&self) {}
}

pub(crate) fn room(blender: &Arc<FakeBlender>) -> BlenderRoom {
    BlenderRoom::new(Arc::clone(blender) as _, None)
}

/// Terrain Tiles as they answer: flat land 100 m high.
#[derive(Default)]
pub(crate) struct FakeTiles {
    pub asked: Mutex<Vec<String>>,
    /// What a tile says of who measured it.
    pub surveys: Mutex<Option<String>>,
    /// What comes back is no tile.
    pub broken: AtomicBool,
    pub offline: AtomicBool,
}

impl ElevationTiles for FakeTiles {
    fn tile(&self, path: &str, _: u64) -> Result<ElevationTile, BankError> {
        self.asked.lock().unwrap().push(path.to_owned());
        if self.offline.load(Ordering::SeqCst) {
            return Err(BankError::Unreachable("no network".into()));
        }
        if self.broken.load(Ordering::SeqCst) {
            return Ok(ElevationTile {
                bytes: b"<html>not here</html>".to_vec(),
                surveys: None,
            });
        }
        // 32,768 is the sea: 128 and 100 are 100 m.
        let picture = RgbFrame {
            width: 256,
            height: 256,
            rgb: [128, 100, 0].repeat(256 * 256),
        };
        Ok(ElevationTile {
            bytes: bardo_media::frame_png(&picture).unwrap(),
            surveys: self.surveys.lock().unwrap().clone(),
        })
    }
}

/// For a test that asks for none.
pub(crate) fn no_tiles() -> Arc<dyn ElevationTiles> {
    Arc::new(FakeTiles {
        offline: true.into(),
        ..FakeTiles::default()
    })
}

/// A 3D model any reader of GLB opens: a mesh with nothing around it.
pub(crate) fn glb() -> Vec<u8> {
    let mut json = br#"{"asset":{"version":"2.0"},"meshes":[{"primitives":[{}]}]}"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2_u32.to_le_bytes());
    bytes.extend((20 + json.len() as u32).to_le_bytes());
    bytes.extend((json.len() as u32).to_le_bytes());
    bytes.extend(b"JSON");
    bytes.extend(json);
    bytes
}
