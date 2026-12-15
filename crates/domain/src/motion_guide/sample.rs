//! One frame of a guide as the reference engine's `film.hpp` samples it:
//! its triangles and its camera, built with the engine's own shapes
//! (`scene.hpp`), in the same order, so every renderer draws the same
//! bytes.

use super::{
    GuideEase, GuidePass, GuideShot, MAX_GUIDE_TRIANGLES, MotionGuide, MotionGuideError, ShapeKind,
};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct V {
    x: f64,
    y: f64,
    z: f64,
}

const fn v(x: f64, y: f64, z: f64) -> V {
    V { x, y, z }
}
const X: V = v(1.0, 0.0, 0.0);
pub(super) const Y: V = v(0.0, 1.0, 0.0);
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
    pub(super) fn from(a: [f64; 3]) -> V {
        v(a[0], a[1], a[2])
    }
    fn times(self, b: V) -> V {
        v(self.x * b.x, self.y * b.y, self.z * b.z)
    }
    fn dot(self, b: V) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    pub(super) fn cross(self, b: V) -> V {
        v(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    pub(super) fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub(super) fn unit(self) -> V {
        self * (1.0 / self.len().max(1e-10))
    }
    fn f32(self) -> [f32; 3] {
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
struct Basis {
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
struct Place {
    o: V,
    b: Basis,
}
impl Place {
    fn apply(&self, p: V) -> V {
        self.o + self.b.apply(p)
    }
    fn at(&self, p: V, r: &Basis) -> Place {
        Place {
            o: self.apply(p),
            b: self.b.then(r),
        }
    }
}

/// One triangle in the engine's layout (`api.hpp`, 44 bytes): corners in
/// metres, the colour word (`0xrrggbb`, bit 24 for unlit) and the group's
/// number.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GuideTriangle {
    pub a: [f32; 3],
    pub color: u32,
    pub b: [f32; 3],
    pub group: u32,
    pub c: [f32; 3],
}

/// The camera and world of one frame in the engine's layout (`api.hpp`,
/// 128 bytes), as its shaders read them.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameConstants {
    /// The camera's position; w the distance to its target.
    pub origin: [f32; 4],
    /// Where it looks; w the near plane.
    pub forward: [f32; 4],
    /// Its right; w the focal length in pixels.
    pub horizontal: [f32; 4],
    /// Its up; w the fog distance.
    pub vertical: [f32; 4],
    /// Towards the sun; w 1 when the shot casts shadows.
    pub sun: [f32; 4],
    /// The sky at the horizon; w the picture's width.
    pub low: [f32; 4],
    /// The sky overhead; w the picture's height.
    pub high: [f32; 4],
    pub layer: u32,
    /// Set by a renderer while it draws the shadow map.
    pub shadow: u32,
    pub pad: [u32; 2],
}

fn f4(p: V, w: f64) -> [f32; 4] {
    [p.x as f32, p.y as f32, p.z as f32, w as f32]
}

struct Builder {
    tris: Vec<GuideTriangle>,
    group: u32,
}

impl Builder {
    fn tri(&mut self, a: V, b: V, c: V, color: u32) {
        self.tris.push(GuideTriangle {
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
    fn boxed(&mut self, t: Place, whd: V, col: u32, top: V) {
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
            let th = 2.0 * pi * f64::from(i) / f64::from(n);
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
    fn ball(&mut self, t: Place, size: V, col: u32, n: u32) {
        let pi = std::f64::consts::PI;
        let n = n.clamp(4, 32) as usize;
        let half = n / 2;
        let mut ring = [V::default(); 33];
        for j in 0..=half {
            let a = pi * (j as f64 / half as f64 - 0.5);
            let mut prev = V::default();
            let mut last = V::default();
            for (i, slot) in ring.iter_mut().enumerate().take(n + 1) {
                let b = 2.0 * pi * i as f64 / n as f64;
                let p = t.apply(v(a.cos() * b.sin(), a.sin(), a.cos() * b.cos()).times(size));
                if i > 0 && j > 0 {
                    if j > 1 {
                        self.tri(prev, *slot, p, col);
                    }
                    if j < half {
                        self.tri(prev, p, last, col);
                    }
                }
                prev = *slot;
                *slot = p;
                last = p;
            }
        }
    }
}

fn ease(e: GuideEase, u: f64) -> f64 {
    match e {
        GuideEase::Linear => u,
        GuideEase::Smooth => u * u * (3.0 - 2.0 * u),
        GuideEase::Hold => 0.0,
    }
}

/// The two keys around `frame` and how far between them, eased.
pub(super) fn between<K>(
    keys: &[K],
    at: impl Fn(&K) -> u32,
    e: impl Fn(&K) -> GuideEase,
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
    let u = f64::from(frame - a) / f64::from(b - a);
    (k, k + 1, ease(e(&keys[k]), u))
}

/// The frame a shape's keys are read at: past its first key, a cycle wraps
/// the guide's frame back over the cycle's length.
pub(super) fn key_frame(first_key: u32, cycle: Option<u32>, frame: u32) -> u32 {
    match cycle {
        Some(c) if frame > first_key => first_key + (frame - first_key) % c,
        _ => frame,
    }
}

/// Where the camera of `shot` stands and looks at its frame `local`.
pub(super) fn aim(shot: &GuideShot, local: u32) -> (V, V) {
    let (ka, kb, t) = between(&shot.camera, |k| k.at, |k| k.ease, local);
    let (a, z) = (&shot.camera[ka], &shot.camera[kb]);
    (
        mixv(V::from(a.position), V::from(z.position), t),
        mixv(V::from(a.target), V::from(z.target), t),
    )
}

/// The most triangles one copy of a shape can make.
pub(super) fn triangles_of(kind: ShapeKind, detail: Option<u32>) -> usize {
    match kind {
        ShapeKind::Box => 12,
        ShapeKind::Ball => {
            let n = detail.unwrap_or(10).clamp(4, 32) as usize;
            2 * n * (n / 2 - 1)
        }
        // A side of two triangles a segment, and a cap at each end.
        ShapeKind::Tube => 4 * detail.unwrap_or(8) as usize,
    }
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

impl MotionGuide {
    /// The triangles and constants of guide frame `frame` for a picture
    /// `width` × `height`, as `film.hpp`'s `sample` makes them.
    pub fn sample(
        &self,
        frame: u32,
        pass: GuidePass,
        width: u32,
        height: u32,
    ) -> Result<(FrameConstants, Vec<GuideTriangle>), MotionGuideError> {
        if frame >= self.frames {
            return Err(super::rule(format!(
                "frame {frame} is past the guide's last frame {}",
                self.frames - 1
            )));
        }
        let (k, local) = self.shot_of(frame);
        let shot = &self.scene.shots[k];
        let world = &self.scene.world;
        let mut b = Builder {
            tris: Vec::with_capacity(30_000),
            group: 0,
        };
        let mut places: Vec<Place> = Vec::with_capacity(self.scene.shapes.len());
        for (i, s) in self.scene.shapes.iter().enumerate() {
            let read_at = key_frame(s.keys[0].at, s.cycle, frame);
            let (ka, kb, t) = between(&s.keys, |k| k.at, |k| k.ease, read_at);
            let (a, z) = (&s.keys[ka], &s.keys[kb]);
            let pos = lerp3(a.position, z.position, t);
            let rot = lerp3(a.rotation, z.rotation, t);
            let size = V::from(lerp3(self.sizes[i][ka], self.sizes[i][kb], t));
            let parent = self.parents[i].map(|p| places[p]).unwrap_or_default();
            let r = turn(rot);
            places.push(parent.at(V::from(pos), &r));
            if s.from.is_some_and(|a| frame < a) || s.until.is_some_and(|u| frame > u) {
                continue;
            }
            if pass == GuidePass::Clean && !s.group.in_clean_plate() {
                continue;
            }
            b.group = s.group.id();
            let col = self.colors[i];
            let (count, step) = match &s.repeat {
                Some(r) => (r.count, V::from(r.offset)),
                None => (1, V::default()),
            };
            for c in 0..count {
                let t = parent.at(V::from(pos) + step * f64::from(c), &r);
                match s.kind {
                    ShapeKind::Box => {
                        let top = s.taper.map_or(v(1.0, 1.0, 1.0), |t| v(t[0], 1.0, t[1]));
                        b.boxed(t, size, col, top);
                    }
                    ShapeKind::Ball => b.ball(t, size, col, s.detail.unwrap_or(10)),
                    ShapeKind::Tube => {
                        let ends = (
                            t.apply(v(0.0, -size.y / 2.0, 0.0)),
                            t.apply(v(0.0, size.y / 2.0, 0.0)),
                        );
                        b.tube(ends.0, ends.1, size.x, size.z, col, s.detail.unwrap_or(8));
                    }
                }
                if b.tris.len() > MAX_GUIDE_TRIANGLES {
                    return Err(super::rule(format!(
                        "frame {frame}: more than {MAX_GUIDE_TRIANGLES} triangles"
                    )));
                }
            }
        }
        // The camera, as film.hpp's sample.
        let (ka, kb, t) = between(&shot.camera, |k| k.at, |k| k.ease, local);
        let (a, z) = (&shot.camera[ka], &shot.camera[kb]);
        let (cam, look) = aim(shot, local);
        let lens = mix(a.lens, z.lens, t);
        let roll = mix(a.roll, z.roll, t).to_radians();
        let fog = shot.fog.unwrap_or(world.fog);
        let forward = (look - cam).unit();
        let mut right = forward.cross(Y).unit();
        let mut up = right.cross(forward);
        if right.len() <= 0.99 {
            return Err(super::rule(format!(
                "shots[{k}] ({}): at frame {local} the camera looks straight up or down",
                shot.name
            )));
        }
        right = right * roll.cos() + up * roll.sin();
        up = right.cross(forward);
        let sun = V::from(world.sun);
        let w = f64::from(width);
        let constants = FrameConstants {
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
            high: f4(V::from(world.sky_high), f64::from(height)),
            layer: pass.layer(),
            shadow: 0,
            pad: [0; 2],
        };
        Ok((constants, b.tris))
    }
}

#[cfg(test)]
pub(super) fn shape_counts() -> (usize, usize) {
    let mut b = Builder {
        tris: vec![],
        group: 0,
    };
    b.boxed(Place::default(), v(1.0, 1.0, 1.0), 0, v(1.0, 1.0, 1.0));
    let boxed = b.tris.len();
    b.tris.clear();
    b.ball(Place::default(), v(1.0, 1.0, 1.0), 0, 10);
    (boxed, b.tris.len())
}
