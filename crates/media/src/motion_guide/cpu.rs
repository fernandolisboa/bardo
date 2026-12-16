//! The processor path of the Rust guide renderer: a port of the reference
//! engine's `cpu.cpp` (through spike #606), with the picture size a
//! parameter instead of fixed at 1920 × 1080. Its bytes are the C++
//! engine's on the spike's scenes.

use bardo_domain::{FrameConstants as Constants, GuideTriangle as Triangle};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct V {
    x: f64,
    y: f64,
    z: f64,
}

const fn v(x: f64, y: f64, z: f64) -> V {
    V { x, y, z }
}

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
    fn dot(self, b: V) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    fn cross(self, b: V) -> V {
        v(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
}

fn vec(p: [f32; 3]) -> V {
    v(p[0] as f64, p[1] as f64, p[2] as f64)
}
fn vec4(p: [f32; 4]) -> V {
    v(p[0] as f64, p[1] as f64, p[2] as f64)
}
fn sat(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}
fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = sat((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: V, b: V, t: f64) -> V {
    a + (b - a) * t
}
/// Flat object labels, the same palette as the GPU ids pass.
fn matte(g: u32) -> V {
    match g {
        0 | 11 => v(0.0, 0.0, 0.0),
        1 => v(26.0, 38.0, 51.0),
        2 | 3 => v(219.0, 71.0, 43.0),
        4..=7 => v(255.0, 203.0, 108.0),
        8 => v(41.0, 217.0, 212.0),
        9 => v(46.0, 120.0, 189.0),
        10 | 14 => v(130.0, 76.0, 163.0),
        12 => v(82.0, 148.0, 171.0),
        _ => v(240.0, 117.0, 33.0),
    }
}
fn channel(x: f64) -> u8 {
    // C++ casts a double in 0..255 to unsigned char by truncation.
    x.clamp(0.0, 255.0) as u8
}

pub(super) struct Raster {
    width: usize,
    height: usize,
    cam: Constants,
    eye: V,
    right: V,
    up: V,
    forward: V,
    sun: V,
    sky: V,
    horizon: V,
    inv_depth: Vec<f32>,
    pub(super) rgb: Vec<u8>,
}

impl Raster {
    pub(super) fn new(width: u32, height: u32) -> Raster {
        let (w, h) = (width as usize, height as usize);
        Raster {
            width: w,
            height: h,
            cam: Constants::default(),
            eye: V::default(),
            right: V::default(),
            up: V::default(),
            forward: V::default(),
            sun: V::default(),
            sky: V::default(),
            horizon: V::default(),
            inv_depth: vec![0.0; w * h],
            rgb: vec![0; w * h * 3],
        }
    }

    fn put(&mut self, i: usize, c: V) {
        let p = &mut self.rgb[3 * i..3 * i + 3];
        p[0] = channel(c.x);
        p[1] = channel(c.y);
        p[2] = channel(c.z);
    }

    fn clear(&mut self) {
        self.inv_depth.fill(0.0);
        if self.cam.layer >= 2 {
            self.rgb.fill(0);
            return;
        }
        let (w, h) = (self.width, self.height);
        let fw = self.cam.horizontal[3] as f64;
        for y in 0..h {
            let a = self.forward.y + self.up.y * (h as f64 * 0.5 - y as f64) / fw;
            let dx = self.right.y / fw;
            if self.cam.layer == 1 || dx == 0.0 {
                let row = if self.cam.layer == 1 {
                    v(11.0, 16.0, 21.0)
                } else {
                    mix(self.horizon, self.sky, sat(a * 1.8))
                };
                for x in 0..w {
                    self.put(y * w + x, row);
                }
            } else {
                for x in 0..w {
                    let c = mix(
                        self.horizon,
                        self.sky,
                        sat((a + dx * (x as f64 - w as f64 * 0.5)) * 1.8),
                    );
                    self.put(y * w + x, c);
                }
            }
        }
    }

    fn camera(&self, world: V) -> V {
        let p = world - self.eye;
        v(p.dot(self.right), p.dot(self.up), p.dot(self.forward))
    }
    fn project(&self, p: V) -> V {
        let f = self.cam.horizontal[3] as f64 / p.z;
        v(
            self.width as f64 * 0.5 + f * p.x,
            self.height as f64 * 0.5 - f * p.y,
            1.0 / p.z,
        )
    }

    // The reference's own signature, kept so the port reads beside it.
    #[allow(clippy::too_many_arguments)]
    fn triangle(
        &mut self,
        a: V,
        b: V,
        c: V,
        color: V,
        g: u32,
        split_a: bool,
        split_c: bool,
        behind_eye: bool,
    ) {
        let (a, b, c) = (self.project(a), self.project(b), self.project(c));
        let (e, f) = (b - a, c - a);
        let det = e.x * f.y - e.y * f.x;
        if !det.is_finite() || det.abs() < 1e-10 {
            return;
        }
        let (wm, hm) = (self.width as f64 - 1.0, self.height as f64 - 1.0);
        let left = 0f64.max(a.x.min(b.x).min(c.x));
        let top = 0f64.max(a.y.min(b.y).min(c.y));
        let rightmost = wm.min(a.x.max(b.x).max(c.x));
        let bottom = hm.min(a.y.max(b.y).max(c.y));
        if left > rightmost || top > bottom {
            return;
        }
        let (x0, x1) = (left.ceil() as i64, rightmost as i64);
        let (y0, y1) = (top.ceil() as i64, bottom as i64);
        let (ux, uy, vx, vy) = (f.y / det, -f.x / det, -e.y / det, e.x / det);
        let du = 1e-6f64.max(ux.abs() + uy.abs());
        let dv = 1e-6f64.max(vx.abs() + vy.abs());
        let dw = 1e-6f64.max((ux + vx).abs() + (uy + vy).abs());
        let actor = (2..=9).contains(&g);
        let ink = mix(
            v(0.025, 0.049, 0.059),
            v(0.063, 0.109, 0.125),
            sat(color.x / 235.0),
        ) * 255.0;
        let line = if actor {
            mix(matte(g), v(0.93, 0.96, 1.0) * 255.0, 0.47)
        } else {
            v(0.28, 0.46, 0.53) * 255.0
        };
        let layer = self.cam.layer;
        let fog = self.cam.vertical[3] as f64;
        let neutral = self.cam.origin[3] as f64;
        for y in y0..=y1 {
            let mut u = ux * (x0 as f64 - a.x) + uy * (y as f64 - a.y);
            let mut w = vx * (x0 as f64 - a.x) + vy * (y as f64 - a.y);
            for x in x0..=x1 {
                let (uu, vv) = (u, w);
                u += ux;
                w += vx;
                if uu < -1e-9 || vv < -1e-9 || uu + vv > 1.000000001 {
                    continue;
                }
                let i = y as usize * self.width + x as usize;
                let inv = (a.z + e.z * uu + f.z * vv) as f32;
                if inv <= self.inv_depth[i] || inv.is_nan() {
                    continue;
                }
                self.inv_depth[i] = inv;
                let inv = inv as f64;
                match layer {
                    0 => {
                        let mut m = 1.0 / (1.0 + fog * inv);
                        m = m * m * (2.0 - m);
                        if g == 0 {
                            m = sat(m * 1.7);
                        }
                        self.put(i, mix(color, self.horizon, m));
                    }
                    1 => {
                        let mut distance = (1.0 - uu - vv) / dw;
                        if !split_a {
                            distance = distance.min(uu / du);
                        }
                        if !split_c {
                            distance = distance.min(vv / dv);
                        }
                        if behind_eye {
                            distance = 0.0;
                        }
                        let fade = 1.0 - 0.94 * smooth(1.5, 6.0, 1.0 / (inv * neutral));
                        let weight =
                            (1.0 - smooth(0.10, if actor { 1.15 } else { 0.72 }, distance)) * fade;
                        let c = mix(ink, line, weight * if actor { 0.87 } else { 0.58 })
                            + v(0.5, 0.5, 0.5);
                        self.put(i, c);
                    }
                    2 => {
                        let k = 255.0 / (1.0 + (1.0 / (1.07 * neutral * inv)).powf(2.4));
                        self.put(i, v(k + 0.5, k + 0.5, k + 0.5));
                    }
                    _ => self.put(i, matte(g)),
                }
            }
        }
    }

    fn draw(&mut self, t: &Triangle, shadow: bool) {
        let (mut a, mut b, mut c) = (vec(t.a), vec(t.b), vec(t.c));
        let mut group = t.group;
        let near = self.cam.forward[3] as f64;
        let color;
        if shadow {
            if group <= 1 || group == 10 || group == 11 || group == 13 || a.y > 9.0 || a.y < 0.015 {
                return;
            }
            let sun = self.sun;
            let cast = |p: V| p - sun * (p.y / sun.y) + v(0.0, 0.004, 0.0);
            a = self.camera(cast(a));
            b = self.camera(cast(b));
            c = self.camera(cast(c));
            if a.z.min(b.z).min(c.z) < near {
                return;
            }
            color = v(74.0, 73.0, 76.0);
            group = 0;
        } else {
            let mut k = v(
                ((t.color >> 16) & 255) as f64,
                ((t.color >> 8) & 255) as f64,
                (t.color & 255) as f64,
            );
            if t.color < 0x100_0000 && self.cam.layer < 2 {
                let mut n = (b - a).cross(c - a);
                let s = if n.dot(a - self.eye) > 0.0 { -1.0 } else { 1.0 };
                n = n * (s / 1e-10f64.max(n.dot(n).sqrt()));
                k = k * (0.52 + 0.14 * n.y + 0.47 * 0f64.max(n.dot(self.sun))) + v(3.0, 5.0, 8.0);
            }
            color = k;
            a = self.camera(a);
            b = self.camera(b);
            c = self.camera(c);
        }
        if a.z >= near && b.z >= near && c.z >= near {
            self.triangle(a, b, c, color, group, false, false, false);
            return;
        }
        // Clip in camera space before the perspective divide.
        let mut points = [V::default(); 4];
        let mut count = 0;
        let mut prev = c;
        for p in [a, b, c] {
            if (prev.z >= near) != (p.z >= near) {
                points[count] = mix(prev, p, (near - prev.z) / (p.z - prev.z));
                count += 1;
            }
            if p.z >= near {
                points[count] = p;
                count += 1;
            }
            prev = p;
        }
        let behind = a.z.min(b.z).min(c.z) <= 0.0;
        for k in 2..count {
            self.triangle(
                points[0],
                points[k - 1],
                points[k],
                color,
                group,
                k + 1 < count,
                k > 2,
                behind,
            );
        }
    }

    pub(super) fn frame(&mut self, cam: &Constants, tris: &[Triangle]) {
        self.cam = *cam;
        self.eye = vec4(cam.origin);
        self.right = vec4(cam.horizontal);
        self.up = vec4(cam.vertical);
        self.forward = vec4(cam.forward);
        self.sun = vec4(cam.sun);
        self.horizon = vec4(cam.low);
        self.sky = vec4(cam.high);
        self.clear();
        if cam.layer == 0 && cam.sun[3] > 0.0 {
            for t in tris {
                self.draw(t, true);
            }
        }
        for t in tris {
            self.draw(t, false);
        }
    }
}
