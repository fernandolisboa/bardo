//! The JSON scene a text model writes, checked, and turned into the
//! triangles and camera constants of one frame. A port of the reference
//! engine's `scene.hpp` and `film.hpp`: same shapes, same order of
//! triangles, same camera maths, in `f64` and stored as `f32`.

use anyhow::{Context, Result, bail, ensure};
use bytemuck::{Pod, Zeroable};
use serde::Deserialize;
use std::collections::HashMap;

pub const FORMAT: &str = "bardo.motion-guide/1";
/// The engine's cap on triangles in one frame.
pub const MAX_TRIANGLES: usize = 4_000_000;
/// Ten minutes at 24 frames a second.
pub const MAX_FRAMES: u32 = 14_400;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub format: String,
    pub fps: u32,
    #[serde(default)]
    pub world: World,
    pub shots: Vec<Shot>,
    #[serde(default)]
    pub shapes: Vec<Shape>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct World {
    /// Sky colour at the horizon, 0-255 per channel (values past the
    /// range bend the gradient, as the engine allows).
    pub sky_low: [f64; 3],
    pub sky_high: [f64; 3],
    /// Direction towards the sun.
    pub sun: [f64; 3],
    /// Distance in metres at which haze reaches half strength.
    pub fog: f64,
}

impl Default for World {
    fn default() -> Self {
        Self {
            sky_low: [232.0, 225.0, 206.0],
            sky_high: [117.0, 133.0, 150.0],
            sun: [0.65, 0.83, 0.42],
            fog: 90.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub name: String,
    pub frames: u32,
    /// Keys at frames counted from the shot's first frame.
    pub camera: Vec<CameraKey>,
    #[serde(default = "yes")]
    pub shadows: bool,
    #[serde(default)]
    pub fog: Option<f64>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    #[default]
    Linear,
    Smooth,
    Hold,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraKey {
    pub at: u32,
    pub position: [f64; 3],
    pub target: [f64; 3],
    /// Focal length in millimetres on a 36 mm wide gate.
    pub lens: f64,
    /// Degrees, positive turns the picture clockwise.
    #[serde(default)]
    pub roll: f64,
    /// How the camera moves from this key to the next.
    #[serde(default)]
    pub ease: Ease,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Box,
    Ball,
    Tube,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Ground,
    Set,
    Prop,
    Lead,
    Second,
    Crowd,
    Fx,
    Backdrop,
}

impl Group {
    /// The engine's numbers (`scene.hpp`), which pick the ids colours.
    pub fn id(self) -> u32 {
        match self {
            Group::Ground => 0,
            Group::Set => 1,
            Group::Prop => 2,
            Group::Lead => 4,
            Group::Second => 8,
            Group::Crowd => 9,
            Group::Fx => 10,
            Group::Backdrop => 11,
        }
    }
    /// What the clean pass keeps: the empty set.
    pub fn in_clean_plate(self) -> bool {
        matches!(self, Group::Ground | Group::Set | Group::Backdrop)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub name: String,
    pub kind: Kind,
    pub group: Group,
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
    /// Film frames, inclusive, outside which the shape is absent.
    #[serde(default)]
    pub from: Option<u32>,
    #[serde(default)]
    pub until: Option<u32>,
    /// Keys at film frames, so action carries across cuts.
    pub keys: Vec<ShapeKey>,
    #[serde(default)]
    pub repeat: Option<Repeat>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeKey {
    pub at: u32,
    pub position: [f64; 3],
    /// Degrees about x, y and z, applied z first, then x, then y.
    #[serde(default)]
    pub rotation: [f64; 3],
    /// Metres: a box's width, height, depth; a ball's three radii; a
    /// tube's bottom radius, length, top radius. Kept from the key before
    /// when left out.
    #[serde(default)]
    pub size: Option<[f64; 3]>,
    #[serde(default)]
    pub ease: Ease,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    pub count: u32,
    /// Added to the position for each copy, in the parent's space.
    pub offset: [f64; 3],
}

/// The five passes of the reference engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Guide,
    Clean,
    Wire,
    Depth,
    Ids,
}

impl Pass {
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "guide" => Pass::Guide,
            "clean" => Pass::Clean,
            "wire" => Pass::Wire,
            "depth" => Pass::Depth,
            "ids" => Pass::Ids,
            _ => bail!("pass must be guide, clean, wire, depth or ids"),
        })
    }
    pub fn layer(self) -> u32 {
        match self {
            Pass::Guide | Pass::Clean => 0,
            Pass::Wire => 1,
            Pass::Depth => 2,
            Pass::Ids => 3,
        }
    }
}

// ---- Vector maths, as scene.hpp ----

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct V {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v(x: f64, y: f64, z: f64) -> V {
    V { x, y, z }
}
const X: V = v(1.0, 0.0, 0.0);
const Y: V = v(0.0, 1.0, 0.0);
const Z: V = v(0.0, 0.0, 1.0);

impl std::ops::Add for V {
    type Output = V;
    fn add(self, b: V) -> V {
        v(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}
impl std::ops::Sub for V {
    type Output = V;
    fn sub(self, b: V) -> V {
        v(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}
impl std::ops::Mul<f64> for V {
    type Output = V;
    fn mul(self, k: f64) -> V {
        v(self.x * k, self.y * k, self.z * k)
    }
}
impl V {
    pub fn from(a: [f64; 3]) -> V {
        v(a[0], a[1], a[2])
    }
    pub fn times(self, b: V) -> V {
        v(self.x * b.x, self.y * b.y, self.z * b.z)
    }
    pub fn dot(self, b: V) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    pub fn cross(self, b: V) -> V {
        v(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn unit(self) -> V {
        self * (1.0 / self.len().max(1e-10))
    }
    pub fn f32(self) -> [f32; 3] {
        [self.x as f32, self.y as f32, self.z as f32]
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn mixv(a: V, b: V, t: f64) -> V {
    a + (b - a) * t
}

#[derive(Debug, Clone, Copy)]
pub struct Basis {
    x: V,
    y: V,
    z: V,
}
impl Default for Basis {
    fn default() -> Self {
        Basis { x: X, y: Y, z: Z }
    }
}
impl Basis {
    fn apply(&self, p: V) -> V {
        self.x * p.x + self.y * p.y + self.z * p.z
    }
    fn then(&self, b: &Basis) -> Basis {
        Basis {
            x: self.apply(b.x),
            y: self.apply(b.y),
            z: self.apply(b.z),
        }
    }
}
fn rx(a: f64) -> Basis {
    Basis {
        x: X,
        y: v(0.0, a.cos(), a.sin()),
        z: v(0.0, -a.sin(), a.cos()),
    }
}
fn ry(a: f64) -> Basis {
    Basis {
        x: v(a.cos(), 0.0, -a.sin()),
        y: Y,
        z: v(a.sin(), 0.0, a.cos()),
    }
}
fn rz(a: f64) -> Basis {
    Basis {
        x: v(a.cos(), a.sin(), 0.0),
        y: v(-a.sin(), a.cos(), 0.0),
        z: Z,
    }
}
/// Degrees about x, y, z: z first, then x, then y (yaw on top).
fn turn(deg: [f64; 3]) -> Basis {
    let r = std::f64::consts::PI / 180.0;
    ry(deg[1] * r).then(&rx(deg[0] * r)).then(&rz(deg[2] * r))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Frame {
    o: V,
    b: Basis,
}
impl Frame {
    fn apply(&self, p: V) -> V {
        self.o + self.b.apply(p)
    }
    fn at(&self, p: V, r: &Basis) -> Frame {
        Frame {
            o: self.apply(p),
            b: self.b.then(r),
        }
    }
}

/// One triangle as the GPU reads it (`api.hpp`): 44 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct Triangle {
    pub a: [f32; 3],
    pub color: u32,
    pub b: [f32; 3],
    pub group: u32,
    pub c: [f32; 3],
}

/// The camera and world of one frame (`api.hpp`): 128 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default, PartialEq)]
pub struct Constants {
    pub origin: [f32; 4],
    pub forward: [f32; 4],
    pub horizontal: [f32; 4],
    pub vertical: [f32; 4],
    pub sun: [f32; 4],
    pub low: [f32; 4],
    pub high: [f32; 4],
    pub layer: u32,
    pub shadow: u32,
    pub pad: [u32; 2],
}

fn f4(p: V, w: f64) -> [f32; 4] {
    [p.x as f32, p.y as f32, p.z as f32, w as f32]
}

struct Builder {
    tris: Vec<Triangle>,
    group: u32,
}

impl Builder {
    fn tri(&mut self, a: V, b: V, c: V, color: u32) {
        self.tris.push(Triangle {
            a: a.f32(),
            color,
            b: b.f32(),
            group: self.group,
            c: c.f32(),
        });
    }
    fn quad(&mut self, a: V, b: V, c: V, d: V, k: u32) {
        self.tri(a, b, c, k);
        self.tri(a, c, d, k);
    }
    fn boxed(&mut self, t: Frame, whd: V, col: u32, top: V) {
        let mut pts = [V::default(); 8];
        for (i, p) in pts.iter_mut().enumerate() {
            let mut q = v(
                if i & 1 != 0 { 0.5 } else { -0.5 },
                if i & 2 != 0 { 0.5 } else { -0.5 },
                if i & 4 != 0 { 0.5 } else { -0.5 },
            )
            .times(whd);
            if i & 2 != 0 {
                q = q.times(top);
            }
            *p = t.apply(q);
        }
        for q in [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ] {
            self.quad(pts[q[0]], pts[q[1]], pts[q[2]], pts[q[3]], col);
        }
    }
    fn tube(&mut self, a: V, b: V, r: f64, s: f64, col: u32, n: u32) {
        let pi = std::f64::consts::PI;
        let u = (b - a).unit();
        let vv = (if u.x.abs() < 0.96 { X } else { Y }).cross(u).unit();
        let w = u.cross(vv);
        let mut prev = vv;
        for i in 1..=n {
            let th = 2.0 * pi * f64(i) / f64(n);
            let q = vv * th.cos() + w * th.sin();
            self.quad(a + prev * r, b + prev * s, b + q * s, a + q * r, col);
            if r > 0.0 {
                self.tri(a, a + prev * r, a + q * r, col);
            }
            if s > 0.0 {
                self.tri(b, b + q * s, b + prev * s, col);
            }
            prev = q;
        }
    }
    fn ball(&mut self, t: Frame, size: V, col: u32, n: u32) {
        let pi = std::f64::consts::PI;
        let n = n.clamp(4, 32) as usize;
        let half = n / 2;
        let mut ring = [V::default(); 33];
        for j in 0..=half {
            let a = pi * (j as f64 / half as f64 - 0.5);
            let mut prev = V::default();
            let mut last = V::default();
            for i in 0..=n {
                let b = 2.0 * pi * i as f64 / n as f64;
                let p = t.apply(v(a.cos() * b.sin(), a.sin(), a.cos() * b.cos()).times(size));
                if i > 0 && j > 0 {
                    if j > 1 {
                        self.tri(prev, ring[i], p, col);
                    }
                    if j < half {
                        self.tri(prev, p, last, col);
                    }
                }
                prev = ring[i];
                ring[i] = p;
                last = p;
            }
        }
    }
}

fn f64(i: u32) -> f64 {
    i as f64
}

fn ease(e: Ease, u: f64) -> f64 {
    match e {
        Ease::Linear => u,
        Ease::Smooth => u * u * (3.0 - 2.0 * u),
        Ease::Hold => 0.0,
    }
}

/// The two keys around `frame` and how far between them, eased.
fn between<K>(
    keys: &[K],
    at: impl Fn(&K) -> u32,
    e: impl Fn(&K) -> Ease,
    frame: u32,
) -> (usize, usize, f64) {
    let last = keys.len() - 1;
    if frame <= at(&keys[0]) {
        return (0, 0, 0.0);
    }
    if frame >= at(&keys[last]) {
        return (last, last, 0.0);
    }
    let mut k = 0;
    while at(&keys[k + 1]) <= frame {
        k += 1;
    }
    let (a, b) = (at(&keys[k]), at(&keys[k + 1]));
    let u = f64(frame - a) / f64(b - a);
    (k, k + 1, ease(e(&keys[k]), u))
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

pub fn parse_color(s: &str) -> Result<u32> {
    let hex = s.strip_prefix('#').context("a colour is #rrggbb")?;
    ensure!(hex.len() == 6, "a colour is #rrggbb, got {s}");
    u32::from_str_radix(hex, 16).with_context(|| format!("a colour is #rrggbb, got {s}"))
}

/// A checked scene, ready to draw any frame of.
pub struct Film {
    pub scene: Scene,
    /// Per shape: its colour word, its parent's index, and its sizes per key.
    colors: Vec<u32>,
    parents: Vec<Option<usize>>,
    sizes: Vec<Vec<[f64; 3]>>,
    pub frames: u32,
}

impl Film {
    pub fn load(path: &std::path::Path) -> Result<Film> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Film::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Film> {
        let scene: Scene = serde_json::from_str(text)?;
        Film::check(scene)
    }

    pub fn check(scene: Scene) -> Result<Film> {
        ensure!(scene.format == FORMAT, "format must be \"{FORMAT}\"");
        ensure!((1..=120).contains(&scene.fps), "fps must be 1 to 120");
        ensure!(!scene.shots.is_empty(), "a scene has at least one shot");
        let w = &scene.world;
        ensure!(
            w.fog > 0.0 && w.fog.is_finite(),
            "world.fog must be above 0"
        );
        ensure!(V::from(w.sun).len() > 1e-6, "world.sun must not be zero");
        let mut frames = 0u32;
        for (i, shot) in scene.shots.iter().enumerate() {
            let at = format!("shots[{i}] ({})", shot.name);
            ensure!(
                !shot.name.trim().is_empty() && !shot.name.contains(['\r', '\n', '\t']),
                "{at}: name"
            );
            ensure!(shot.frames >= 1, "{at}: frames must be at least 1");
            frames = frames.checked_add(shot.frames).context("too many frames")?;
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
                let d = V::from(key.target) - V::from(key.position);
                ensure!(d.len() > 1e-6, "{at}: target must differ from position");
                ensure!(
                    d.unit().cross(Y).len() > 0.0175,
                    "{at}: the camera must not look within 1 degree of straight up or down"
                );
                ensure!(
                    finite(key.position) && finite(key.target),
                    "{at}: numbers must be finite"
                );
            }
        }
        ensure!(
            frames <= MAX_FRAMES,
            "a scene is at most {MAX_FRAMES} frames"
        );
        let mut names: HashMap<&str, usize> = HashMap::new();
        let mut colors = vec![];
        let mut parents = vec![];
        let mut sizes = vec![];
        for (i, s) in scene.shapes.iter().enumerate() {
            let at = format!("shapes[{i}] ({})", s.name);
            ensure!(!s.name.is_empty(), "{at}: name");
            ensure!(
                !names.contains_key(s.name.as_str()),
                "{at}: names must be unique"
            );
            let mut color = parse_color(&s.color).with_context(|| at.clone())?;
            if s.unlit {
                color |= 0x100_0000;
            }
            colors.push(color);
            let parent = match &s.parent {
                None => None,
                Some(p) => Some(
                    *names
                        .get(p.as_str())
                        .with_context(|| format!("{at}: parent {p} must be an earlier shape"))?,
                ),
            };
            parents.push(parent);
            names.insert(&s.name, i);
            if let Some(d) = s.detail {
                ensure!((4..=32).contains(&d), "{at}: detail must be 4 to 32");
            }
            if let Some(t) = s.taper {
                ensure!(s.kind == Kind::Box, "{at}: only a box has a taper");
                ensure!(
                    t.iter().all(|x| (0.0..=4.0).contains(x)),
                    "{at}: taper must be 0 to 4"
                );
            }
            for (field, value) in [("from", s.from), ("until", s.until)] {
                if let Some(v) = value {
                    ensure!(
                        v < frames,
                        "{at}: {field} {v} is past the scene's last frame {}",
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
            let mut prev = None;
            let mut size = None;
            let mut own = vec![];
            for (k, key) in s.keys.iter().enumerate() {
                let at = format!("{at}.keys[{k}]");
                ensure!(
                    prev.is_none_or(|p| key.at > p),
                    "{at}: keys must be in order of `at`, one per frame"
                );
                ensure!(
                    key.at < frames,
                    "{at}: at {} is past the scene's last frame {}",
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
                own.push(size.with_context(|| format!("{at}: the first key needs a size"))?);
            }
            sizes.push(own);
        }
        Ok(Film {
            scene,
            colors,
            parents,
            sizes,
            frames,
        })
    }

    /// Which shot holds film frame `f`, and the frame within it.
    pub fn shot_of(&self, f: u32) -> (usize, u32) {
        let mut local = f;
        let mut k = 0;
        while local >= self.scene.shots[k].frames {
            local -= self.scene.shots[k].frames;
            k += 1;
        }
        (k, local)
    }

    /// The triangles and constants of film frame `f`, as `film.hpp`'s
    /// `sample` makes them, for a picture `width` × `height`.
    pub fn sample(
        &self,
        f: u32,
        pass: Pass,
        width: u32,
        height: u32,
    ) -> Result<(Constants, Vec<Triangle>)> {
        ensure!(f < self.frames, "frame {f} is past the film's end");
        let (k, local) = self.shot_of(f);
        let shot = &self.scene.shots[k];
        let world = &self.scene.world;
        let mut b = Builder {
            tris: Vec::with_capacity(30_000),
            group: 0,
        };
        let mut frames: Vec<Frame> = Vec::with_capacity(self.scene.shapes.len());
        for (i, s) in self.scene.shapes.iter().enumerate() {
            let (ka, kb, t) = between(&s.keys, |k| k.at, |k| k.ease, f);
            let (a, z) = (&s.keys[ka], &s.keys[kb]);
            let pos = lerp3(a.position, z.position, t);
            let rot = lerp3(a.rotation, z.rotation, t);
            let size = V::from(lerp3(self.sizes[i][ka], self.sizes[i][kb], t));
            let parent = self.parents[i].map(|p| frames[p]).unwrap_or_default();
            let r = turn(rot);
            frames.push(parent.at(V::from(pos), &r));
            if s.from.is_some_and(|a| f < a) || s.until.is_some_and(|u| f > u) {
                continue;
            }
            if pass == Pass::Clean && !s.group.in_clean_plate() {
                continue;
            }
            b.group = s.group.id();
            let col = self.colors[i];
            let (count, step) = match &s.repeat {
                Some(r) => (r.count, V::from(r.offset)),
                None => (1, V::default()),
            };
            for c in 0..count {
                let t = parent.at(V::from(pos) + step * f64(c), &r);
                match s.kind {
                    Kind::Box => {
                        let top = s.taper.map_or(v(1.0, 1.0, 1.0), |t| v(t[0], 1.0, t[1]));
                        b.boxed(t, size, col, top);
                    }
                    Kind::Ball => b.ball(t, size, col, s.detail.unwrap_or(10)),
                    Kind::Tube => {
                        let ends = (
                            t.apply(v(0.0, -size.y / 2.0, 0.0)),
                            t.apply(v(0.0, size.y / 2.0, 0.0)),
                        );
                        b.tube(ends.0, ends.1, size.x, size.z, col, s.detail.unwrap_or(8));
                    }
                }
            }
            ensure!(
                b.tris.len() <= MAX_TRIANGLES,
                "frame {f}: more than {MAX_TRIANGLES} triangles"
            );
        }
        // The camera, as film.hpp's sample.
        let (ka, kb, t) = between(&shot.camera, |k| k.at, |k| k.ease, local);
        let (a, z) = (&shot.camera[ka], &shot.camera[kb]);
        let cam = mixv(V::from(a.position), V::from(z.position), t);
        let look = mixv(V::from(a.target), V::from(z.target), t);
        let lens = mix(a.lens, z.lens, t);
        let roll = mix(a.roll, z.roll, t).to_radians();
        let fog = shot.fog.unwrap_or(world.fog);
        let forward = (look - cam).unit();
        let mut right = forward.cross(Y).unit();
        let mut up = right.cross(forward);
        ensure!(
            right.len() > 0.99,
            "frame {f}: avoid looking straight up or down"
        );
        right = right * roll.cos() + up * roll.sin();
        up = right.cross(forward);
        let sun = V::from(world.sun);
        let w = f64(width);
        let constants = Constants {
            origin: f4(cam, (look - cam).len()),
            forward: f4(forward, 0.035),
            horizontal: f4(right, lens * w / 36.0),
            vertical: f4(up, fog),
            sun: f4(
                sun.unit(),
                if shot.shadows && sun.y > 0.0001 {
                    1.0
                } else {
                    0.0
                },
            ),
            low: f4(V::from(world.sky_low), w),
            high: f4(V::from(world.sky_high), f64(height)),
            layer: pass.layer(),
            shadow: 0,
            pad: [0; 2],
        };
        Ok((constants, b.tris))
    }
}

fn finite(a: [f64; 3]) -> bool {
    a.iter().all(|x| x.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starter() -> &'static str {
        include_str!("../scenes/starter.json")
    }

    #[test]
    fn layouts_match_the_engine() {
        assert_eq!(std::mem::size_of::<Triangle>(), 44);
        assert_eq!(std::mem::size_of::<Constants>(), 128);
    }

    #[test]
    fn a_box_has_twelve_triangles_and_a_ball_of_ten_has_eighty() {
        let mut b = Builder {
            tris: vec![],
            group: 0,
        };
        b.boxed(Frame::default(), v(1.0, 1.0, 1.0), 0, v(1.0, 1.0, 1.0));
        assert_eq!(b.tris.len(), 12);
        b.tris.clear();
        b.ball(Frame::default(), v(1.0, 1.0, 1.0), 0, 10);
        // 5 rings of 10 segments, the two caps one triangle per segment.
        assert_eq!(b.tris.len(), 80);
    }

    #[test]
    fn the_starter_loads_and_has_the_reference_shots() {
        let film = Film::parse(starter()).unwrap();
        assert_eq!(film.frames, 96);
        assert_eq!(film.scene.shots[0].frames, 48);
        let (c, tris) = film.sample(0, Pass::Guide, 1920, 1080).unwrap();
        assert!(!tris.is_empty());
        assert_eq!(c.low[3], 1920.0);
        let (_, clean) = film.sample(0, Pass::Clean, 1920, 1080).unwrap();
        assert!(
            clean.len() < tris.len(),
            "the clean pass leaves the ball out"
        );
    }

    #[test]
    fn keys_ease_between_frames() {
        let keys = [
            (0u32, Ease::Linear),
            (10, Ease::Smooth),
            (20, Ease::Hold),
            (30, Ease::Linear),
        ];
        let at = |k: &(u32, Ease)| k.0;
        let e = |k: &(u32, Ease)| k.1;
        assert_eq!(between(&keys, at, e, 5), (0, 1, 0.5));
        assert_eq!(between(&keys, at, e, 15), (1, 2, 0.5));
        assert_eq!(between(&keys, at, e, 25), (2, 3, 0.0));
        assert_eq!(between(&keys, at, e, 40), (3, 3, 0.0));
        let (_, _, t) = between(&keys, at, e, 12);
        assert!((t - 0.104).abs() < 1e-9);
    }

    #[test]
    fn mistakes_a_model_makes_are_named() {
        let bad = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut j: serde_json::Value = serde_json::from_str(starter()).unwrap();
            edit(&mut j);
            Film::parse(&j.to_string())
                .err()
                .map(|e| format!("{e:#}"))
                .unwrap_or_default()
        };
        assert!(bad(&|j| j["format"] = "x".into()).contains("format"));
        assert!(bad(&|j| j["shots"][0]["camera"][0]["at"] = 999.into()).contains("past the shot"));
        assert!(bad(&|j| j["shapes"][0]["color"] = "red".into()).contains("#rrggbb"));
        assert!(bad(&|j| j["shapes"][0]["parent"] = "nobody".into()).contains("earlier shape"));
        assert!(bad(&|j| j["shapes"][0]["wobble"] = 1.into()).contains("unknown field"));
        assert!(
            bad(&|j| j["shapes"][0]["from"] = 3_000_000_000u64.into()).contains("past the scene")
        );
        assert!(
            bad(&|j| j["shapes"][2]["keys"][95]["at"] = 3_000_000_000u64.into())
                .contains("past the scene")
        );
        assert!(bad(&|j| j["shots"][0]["camera"][0]["target"] = serde_json::json!([-2.8, 99.0, 7.0001])).contains("straight up"));
    }
}
