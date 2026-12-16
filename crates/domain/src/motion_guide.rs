//! Motion guides (docs/spec/motion-guides.md, ADR-0062): a silent greybox
//! clip of simple shapes that sets a scene's camera, lens, blocking and cut
//! timing, sent to a video model as a reference video.
//!
//! A text model writes the guide as JSON of the format
//! [`MOTION_GUIDE_FORMAT`]; Bardo reads it into the typed structs here,
//! checks it and draws it with a fixed renderer. Nothing a model writes is
//! ever compiled or run (ADR-0057). Every check names the field it refuses
//! (`shots[1] (Track).camera[0]: …`), so a second try can be asked with the
//! error.
//!
//! [`MotionGuide::sample`] turns one frame into the triangles and camera of
//! the reference engine (cth9191/cpp-motion-guide, MIT): the same shapes, in
//! the same order, with the same maths, in `f64` and stored as `f32`, so
//! the Rust renderer and the C++ engine draw the same bytes (spike #606,
//! `docs/spikes/motion-guides.md`).

mod sample;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub use sample::{FrameConstants, GuideTriangle};

/// The one format this Bardo reads.
pub const MOTION_GUIDE_FORMAT: &str = "bardo.motion-guide/1";

/// The largest guide accepted, in bytes of JSON.
pub const MAX_MOTION_GUIDE_BYTES: usize = 256 * 1024;

/// Ten minutes at 24 frames a second.
pub const MAX_GUIDE_FRAMES: u32 = 14_400;

/// The engine's cap on triangles in one frame.
pub const MAX_GUIDE_TRIANGLES: usize = 4_000_000;

/// The most shapes in one guide.
pub const MAX_GUIDE_SHAPES: usize = 2_000;

/// The instructions given to the text model that writes a guide.
pub const MOTION_GUIDE_PROMPT: &str = include_str!("motion_guide/prompt.md");

/// Why a guide was refused, worded for the model that wrote it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MotionGuideError {
    #[error("the guide is larger than {MAX_MOTION_GUIDE_BYTES} bytes")]
    TooLarge,
    /// The JSON could not be read into the format (an unknown field, a
    /// missing one, a wrong type), as serde words it.
    #[error("{0}")]
    Json(String),
    /// A rule of the format, naming the field that breaks it.
    #[error("{0}")]
    Rule(String),
}

fn rule(text: impl Into<String>) -> MotionGuideError {
    MotionGuideError::Rule(text.into())
}

macro_rules! ensure {
    ($cond:expr, $($arg:tt)+) => {
        let held: bool = $cond;
        if !held {
            return Err(rule(format!($($arg)+)));
        }
    };
}

/// The guide as the model wrote it, before its checks.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuideScene {
    pub format: String,
    pub fps: u32,
    #[serde(default)]
    pub world: GuideWorld,
    pub shots: Vec<GuideShot>,
    #[serde(default)]
    pub shapes: Vec<GuideShape>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct GuideWorld {
    /// Sky colour at the horizon, 0-255 per channel (values past the range
    /// bend the gradient, as the engine allows).
    pub sky_low: [f64; 3],
    pub sky_high: [f64; 3],
    /// Direction towards the sun.
    pub sun: [f64; 3],
    /// Distance in metres at which haze reaches half strength.
    pub fog: f64,
}

impl Default for GuideWorld {
    fn default() -> Self {
        Self {
            sky_low: [232.0, 225.0, 206.0],
            sky_high: [117.0, 133.0, 150.0],
            sun: [0.65, 0.83, 0.42],
            fog: 90.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuideShot {
    pub name: String,
    pub frames: u32,
    /// Keys at frames counted from the shot's first frame.
    pub camera: Vec<CameraKey>,
    #[serde(default = "yes")]
    pub shadows: bool,
    /// Overrides the world's fog for this shot.
    #[serde(default)]
    pub fog: Option<f64>,
}

fn yes() -> bool {
    true
}

/// How a key moves to the next one.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuideEase {
    #[default]
    Linear,
    Smooth,
    Hold,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CameraKey {
    pub at: u32,
    pub position: [f64; 3],
    pub target: [f64; 3],
    /// Focal length in millimetres on a 36 mm wide gate.
    pub lens: f64,
    /// Degrees; positive turns the picture clockwise.
    #[serde(default)]
    pub roll: f64,
    #[serde(default)]
    pub ease: GuideEase,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Box,
    Ball,
    Tube,
}

/// The engine's groups: they pick the ids pass's colours and what the clean
/// pass keeps.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShapeGroup {
    Ground,
    Set,
    Prop,
    Lead,
    Second,
    Crowd,
    Fx,
    Backdrop,
}

impl ShapeGroup {
    /// The engine's numbers (`scene.hpp`).
    pub fn id(self) -> u32 {
        match self {
            Self::Ground => 0,
            Self::Set => 1,
            Self::Prop => 2,
            Self::Lead => 4,
            Self::Second => 8,
            Self::Crowd => 9,
            Self::Fx => 10,
            Self::Backdrop => 11,
        }
    }

    /// What the clean pass keeps: the empty set.
    pub fn in_clean_plate(self) -> bool {
        matches!(self, Self::Ground | Self::Set | Self::Backdrop)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuideShape {
    pub name: String,
    pub kind: ShapeKind,
    pub group: ShapeGroup,
    /// `#rrggbb`.
    pub color: String,
    /// A flat colour the sun does not shade.
    #[serde(default)]
    pub unlit: bool,
    /// Segments around a ball or a tube.
    #[serde(default)]
    pub detail: Option<u32>,
    /// A box's top face scaled by [x, z]: [0, 0] makes a pyramid.
    #[serde(default)]
    pub taper: Option<[f64; 2]>,
    /// An earlier shape whose position and turn this one follows.
    #[serde(default)]
    pub parent: Option<String>,
    /// Scene frames, inclusive, outside which the shape is absent.
    #[serde(default)]
    pub from: Option<u32>,
    #[serde(default)]
    pub until: Option<u32>,
    /// Keys at scene frames, so action carries across cuts.
    pub keys: Vec<ShapeKey>,
    /// Frames after the first key over which the keys repeat: a walk or a
    /// spinning propeller written once. The last key usually repeats the
    /// first, at the first key's frame plus the cycle.
    #[serde(default)]
    pub cycle: Option<u32>,
    #[serde(default)]
    pub repeat: Option<ShapeRepeat>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeKey {
    pub at: u32,
    pub position: [f64; 3],
    /// Degrees about x, y and z, applied z first, then x, then y.
    #[serde(default)]
    pub rotation: [f64; 3],
    /// Metres: a box's width, height, depth; a ball's three radii; a tube's
    /// bottom radius, length, top radius. Kept from the key before when
    /// left out.
    #[serde(default)]
    pub size: Option<[f64; 3]>,
    #[serde(default)]
    pub ease: GuideEase,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeRepeat {
    pub count: u32,
    /// Added to the position for each copy, in the parent's space.
    pub offset: [f64; 3],
}

/// The five passes of the reference engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuidePass {
    /// Shaded, with sun shadows and haze: what a video model is sent.
    Guide,
    /// The guide without prop, lead, second, crowd and fx: the empty set.
    Clean,
    Wire,
    Depth,
    /// A flat colour per group.
    Ids,
}

impl GuidePass {
    pub const ALL: [Self; 5] = [Self::Guide, Self::Clean, Self::Wire, Self::Depth, Self::Ids];

    pub fn code(self) -> &'static str {
        match self {
            Self::Guide => "guide",
            Self::Clean => "clean",
            Self::Wire => "wire",
            Self::Depth => "depth",
            Self::Ids => "ids",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.code() == code)
    }

    /// The engine's layer number for the pass.
    pub fn layer(self) -> u32 {
        match self {
            Self::Guide | Self::Clean => 0,
            Self::Wire => 1,
            Self::Depth => 2,
            Self::Ids => 3,
        }
    }
}

/// A guide renderer (ADR-0062): each is switched on or off by the user,
/// and neither takes over from the other by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GuideRendererId {
    /// *Motion guide (Rust)*: Bardo's own port, any size.
    Rust,
    /// *Motion guide (C++)*: the reference engine as it is, 1920 × 1080.
    Cpp,
}

impl GuideRendererId {
    pub const ALL: [Self; 2] = [Self::Rust, Self::Cpp];

    /// The stable name stored and sent.
    pub fn code(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Cpp => "cpp",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.code() == code)
    }
}

/// A checked guide, ready to draw any frame of.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionGuide {
    scene: GuideScene,
    /// Per shape: its colour word (the unlit bit included), its parent's
    /// index and its size at each key.
    colors: Vec<u32>,
    parents: Vec<Option<usize>>,
    sizes: Vec<Vec<[f64; 3]>>,
    frames: u32,
}

impl MotionGuide {
    /// Reads and checks a guide written as JSON.
    pub fn parse(text: &str) -> Result<Self, MotionGuideError> {
        if text.len() > MAX_MOTION_GUIDE_BYTES {
            return Err(MotionGuideError::TooLarge);
        }
        let scene: GuideScene =
            serde_json::from_str(text).map_err(|e| MotionGuideError::Json(e.to_string()))?;
        Self::check(scene)
    }

    /// Checks a guide already read.
    pub fn check(scene: GuideScene) -> Result<Self, MotionGuideError> {
        ensure!(
            scene.format == MOTION_GUIDE_FORMAT,
            "format must be \"{MOTION_GUIDE_FORMAT}\""
        );
        ensure!((1..=120).contains(&scene.fps), "fps must be 1 to 120");
        ensure!(!scene.shots.is_empty(), "a guide has at least one shot");
        let w = &scene.world;
        ensure!(
            w.fog > 0.0 && w.fog.is_finite(),
            "world.fog must be above 0"
        );
        ensure!(
            finite(w.sky_low) && finite(w.sky_high) && finite(w.sun),
            "world: numbers must be finite"
        );
        ensure!(
            sample::V::from(w.sun).len() > 1e-6,
            "world.sun must not be zero"
        );
        let mut frames = 0u32;
        for (i, shot) in scene.shots.iter().enumerate() {
            let at = format!("shots[{i}] ({})", shot.name);
            ensure!(
                !shot.name.trim().is_empty() && !shot.name.contains(['\r', '\n', '\t']),
                "shots[{i}]: name must be one line of text"
            );
            ensure!(shot.frames >= 1, "{at}: frames must be at least 1");
            frames = frames
                .checked_add(shot.frames)
                .filter(|f| *f <= MAX_GUIDE_FRAMES)
                .ok_or_else(|| rule(format!("a guide is at most {MAX_GUIDE_FRAMES} frames")))?;
            ensure!(
                !shot.camera.is_empty(),
                "{at}: camera needs at least one key"
            );
            if let Some(f) = shot.fog {
                ensure!(f > 0.0 && f.is_finite(), "{at}: fog must be above 0");
            }
            let mut prev = None;
            for (k, key) in shot.camera.iter().enumerate() {
                let at = format!("{at}.camera[{k}]");
                ensure!(
                    key.at < shot.frames,
                    "{at}: at {} is past the shot's last frame {}",
                    key.at,
                    shot.frames - 1
                );
                ensure!(
                    prev.is_none_or(|p| key.at > p),
                    "{at}: keys must be in order of `at`, one per frame"
                );
                prev = Some(key.at);
                ensure!(
                    (8.0..=300.0).contains(&key.lens),
                    "{at}: lens must be 8 to 300 mm"
                );
                ensure!(
                    key.roll.is_finite() && key.roll.abs() <= 90.0,
                    "{at}: roll must be within ±90 degrees"
                );
                ensure!(
                    finite(key.position) && finite(key.target),
                    "{at}: numbers must be finite"
                );
                let d = sample::V::from(key.target) - sample::V::from(key.position);
                ensure!(d.len() > 1e-6, "{at}: target must differ from position");
                ensure!(
                    d.unit().cross(sample::Y).len() > 0.0175,
                    "{at}: the camera must not look within 1 degree of straight up or down"
                );
            }
            for local in 0..shot.frames {
                let (cam, look) = sample::aim(shot, local);
                let d = look - cam;
                ensure!(
                    d.len() > 1e-6 && d.unit().cross(sample::Y).len() > 0.0175,
                    "{at}: at frame {local}, between its camera keys, the camera looks within 1 degree of straight up or down, or at its own position"
                );
            }
        }
        ensure!(
            scene.shapes.len() <= MAX_GUIDE_SHAPES,
            "a guide has at most {MAX_GUIDE_SHAPES} shapes"
        );
        let mut names: HashMap<&str, usize> = HashMap::new();
        let mut triangles = 0usize;
        let mut colors = Vec::with_capacity(scene.shapes.len());
        let mut parents = Vec::with_capacity(scene.shapes.len());
        let mut sizes = Vec::with_capacity(scene.shapes.len());
        for (i, s) in scene.shapes.iter().enumerate() {
            let at = format!("shapes[{i}] ({})", s.name);
            ensure!(
                !s.name.trim().is_empty() && !s.name.contains(['\r', '\n', '\t']),
                "shapes[{i}]: name must be one line of text"
            );
            ensure!(
                !names.contains_key(s.name.as_str()),
                "{at}: names must be unique"
            );
            let mut color = parse_color(&s.color)
                .ok_or_else(|| rule(format!("{at}: a colour is #rrggbb, got {}", s.color)))?;
            if s.unlit {
                color |= 0x100_0000;
            }
            colors.push(color);
            let parent =
                match &s.parent {
                    None => None,
                    Some(p) => Some(*names.get(p.as_str()).ok_or_else(|| {
                        rule(format!("{at}: parent {p} must be an earlier shape"))
                    })?),
                };
            parents.push(parent);
            names.insert(&s.name, i);
            if let Some(d) = s.detail {
                ensure!((4..=32).contains(&d), "{at}: detail must be 4 to 32");
            }
            if let Some(t) = s.taper {
                ensure!(s.kind == ShapeKind::Box, "{at}: only a box has a taper");
                ensure!(
                    t.iter().all(|x| (0.0..=4.0).contains(x)),
                    "{at}: taper must be 0 to 4"
                );
            }
            for (field, value) in [("from", s.from), ("until", s.until)] {
                if let Some(v) = value {
                    ensure!(
                        v < frames,
                        "{at}: {field} {v} is past the guide's last frame {}",
                        frames - 1
                    );
                }
            }
            if let (Some(a), Some(b)) = (s.from, s.until) {
                ensure!(a <= b, "{at}: from must not be after until");
            }
            if let Some(r) = &s.repeat {
                ensure!(
                    (1..=500).contains(&r.count),
                    "{at}: repeat.count must be 1 to 500"
                );
                ensure!(finite(r.offset), "{at}: repeat.offset must be finite");
            }
            ensure!(!s.keys.is_empty(), "{at}: keys needs at least one key");
            let copies = s.repeat.as_ref().map_or(1, |r| r.count as usize);
            triangles += sample::triangles_of(s.kind, s.detail) * copies;
            ensure!(
                triangles <= MAX_GUIDE_TRIANGLES,
                "{at}: with this shape a frame could hold more than {MAX_GUIDE_TRIANGLES} triangles; use fewer shapes, copies or less detail"
            );
            if let Some(c) = s.cycle {
                ensure!(
                    (2..=MAX_GUIDE_FRAMES).contains(&c),
                    "{at}: cycle must be 2 to {MAX_GUIDE_FRAMES} frames"
                );
                let span = s.keys[s.keys.len() - 1].at.saturating_sub(s.keys[0].at);
                ensure!(
                    span <= c,
                    "{at}: a cycle of {c} frames holds keys {c} frames apart at most, these span {span}"
                );
            }
            let mut prev = None;
            let mut size = None;
            let mut own = Vec::with_capacity(s.keys.len());
            for (k, key) in s.keys.iter().enumerate() {
                let at = format!("{at}.keys[{k}]");
                ensure!(
                    prev.is_none_or(|p| key.at > p),
                    "{at}: keys must be in order of `at`, one per frame"
                );
                ensure!(
                    key.at < frames,
                    "{at}: at {} is past the guide's last frame {}",
                    key.at,
                    frames - 1
                );
                prev = Some(key.at);
                ensure!(
                    finite(key.position) && finite(key.rotation),
                    "{at}: numbers must be finite"
                );
                if let Some(z) = key.size {
                    ensure!(
                        z.iter()
                            .all(|x| x.is_finite() && *x >= 0.0 && *x <= 10_000.0),
                        "{at}: size must be 0 to 10000 m"
                    );
                    size = Some(z);
                }
                own.push(size.ok_or_else(|| rule(format!("{at}: the first key needs a size")))?);
            }
            sizes.push(own);
        }
        Ok(Self {
            scene,
            colors,
            parents,
            sizes,
            frames,
        })
    }

    /// The guide as JSON of [`MOTION_GUIDE_FORMAT`]: what the C++
    /// engine's film reads (#623). It reads back as this same guide (with
    /// its defaults written out, so it can be longer than the text the
    /// model wrote). Left-out values are written as `null`, which both
    /// readers take as left out.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.scene).expect("a guide's fields are plain data")
    }

    /// The guide as written.
    pub fn scene(&self) -> &GuideScene {
        &self.scene
    }

    /// Frames in the whole guide.
    pub fn frames(&self) -> u32 {
        self.frames
    }

    pub fn fps(&self) -> u32 {
        self.scene.fps
    }

    /// The guide's length in milliseconds, rounded down.
    pub fn duration_ms(&self) -> u64 {
        u64::from(self.frames) * 1000 / u64::from(self.scene.fps)
    }

    /// Which shot holds guide frame `frame`, and the frame within it.
    /// A frame past the end belongs to the last shot.
    pub fn shot_of(&self, frame: u32) -> (usize, u32) {
        let mut local = frame;
        let last = self.scene.shots.len() - 1;
        for (k, shot) in self.scene.shots.iter().enumerate() {
            if local < shot.frames || k == last {
                return (k, local.min(shot.frames - 1));
            }
            local -= shot.frames;
        }
        (last, 0)
    }

    /// The first frame of each shot, in order: where the contact sheet
    /// takes its pictures from.
    pub fn shot_starts(&self) -> Vec<u32> {
        let mut at = 0;
        self.scene
            .shots
            .iter()
            .map(|s| {
                let start = at;
                at += s.frames;
                start
            })
            .collect()
    }
}

/// `#rrggbb` as `0xrrggbb`.
pub fn parse_color(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn finite(a: [f64; 3]) -> bool {
    a.iter().all(|x| x.is_finite())
}
