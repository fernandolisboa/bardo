//! The mesh warp: a grid over the large picture, each corner moved by its
//! own depth, each triangle drawn with tiny-skia from the picture by the
//! affine map that takes it there, farthest triangles first.

use anyhow::{Result, anyhow};
use image::RgbImage;
use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, SpreadMode, Transform,
};

use crate::picture::Depth;
use crate::warp::{Large, Parallax, Window, to_output};

pub struct Mesh {
    texture: Pixmap,
    large: Large,
    /// Grid corners in the large picture, row by row, with their depth.
    corners: Vec<((f64, f64), f64)>,
    /// Triangles as corner indices, farthest first.
    triangles: Vec<[usize; 3]>,
}

impl Mesh {
    /// A grid of cells `cell` pixels of the large picture across.
    pub fn new(large_picture: &RgbImage, depth: &Depth, cell: u32) -> Result<Mesh> {
        let (w, h) = large_picture.dimensions();
        let mut texture = Pixmap::new(w, h).ok_or_else(|| anyhow!("texture of {w}×{h}"))?;
        for (px, rgb) in texture
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(large_picture.as_raw().as_chunks::<3>().0)
        {
            *px = [rgb[0], rgb[1], rgb[2], 255];
        }
        let large = Large {
            width: f64::from(w),
            height: f64::from(h),
        };
        let steps = |len: u32| -> Vec<f64> {
            let n = len.div_ceil(cell);
            (0..=n).map(|i| f64::from((i * cell).min(len))).collect()
        };
        let (xs, ys) = (steps(w), steps(h));
        let mut corners = Vec::with_capacity(xs.len() * ys.len());
        for &y in &ys {
            for &x in &xs {
                let near = f64::from(depth.at(x, y, (large.width, large.height)));
                corners.push(((x, y), near));
            }
        }
        let row = xs.len();
        let mut triangles = Vec::new();
        for j in 0..ys.len() - 1 {
            for i in 0..row - 1 {
                let (a, b, c, d) = (
                    j * row + i,
                    j * row + i + 1,
                    (j + 1) * row + i,
                    (j + 1) * row + i + 1,
                );
                triangles.push([a, b, c]);
                triangles.push([b, d, c]);
            }
        }
        let mean = |t: &[usize; 3]| t.iter().map(|&k| corners[k].1).sum::<f64>();
        triangles.sort_by(|a, b| mean(a).total_cmp(&mean(b)));
        Ok(Mesh {
            texture,
            large,
            corners,
            triangles,
        })
    }

    pub fn triangles(&self) -> usize {
        self.triangles.len()
    }

    /// Draws the frame `progress` of the way through into `out`.
    pub fn draw(&self, parallax: &Parallax, progress: f64, out: &mut Pixmap) {
        out.fill(tiny_skia::Color::BLACK);
        let size = (out.width(), out.height());
        let window = Window::of(parallax.motion.view_at(progress), self.large);
        let placed: Vec<(f64, f64)> = self
            .corners
            .iter()
            .map(|&(p, near)| {
                to_output(
                    parallax.forward(p, near, progress, self.large),
                    window,
                    size,
                )
            })
            .collect();
        let (ow, oh) = (f64::from(size.0), f64::from(size.1));
        for t in &self.triangles {
            let d = [placed[t[0]], placed[t[1]], placed[t[2]]];
            let (min_x, max_x) = (
                d[0].0.min(d[1].0).min(d[2].0),
                d[0].0.max(d[1].0).max(d[2].0),
            );
            let (min_y, max_y) = (
                d[0].1.min(d[1].1).min(d[2].1),
                d[0].1.max(d[1].1).max(d[2].1),
            );
            if max_x < 0.0 || max_y < 0.0 || min_x > ow || min_y > oh {
                continue;
            }
            let s = [
                self.corners[t[0]].0,
                self.corners[t[1]].0,
                self.corners[t[2]].0,
            ];
            let Some(transform) = affine(s, d) else {
                continue;
            };
            let mut builder = PathBuilder::new();
            builder.move_to(d[0].0 as f32, d[0].1 as f32);
            builder.line_to(d[1].0 as f32, d[1].1 as f32);
            builder.line_to(d[2].0 as f32, d[2].1 as f32);
            builder.close();
            let Some(path) = builder.finish() else {
                continue;
            };
            let paint = Paint {
                shader: Pattern::new(
                    self.texture.as_ref(),
                    SpreadMode::Pad,
                    FilterQuality::Bilinear,
                    1.0,
                    transform,
                ),
                // Anti-aliased edges leave hairline seams between triangles.
                anti_alias: false,
                ..Paint::default()
            };
            out.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

/// The affine map taking triangle `s` onto triangle `d`.
fn affine(s: [(f64, f64); 3], d: [(f64, f64); 3]) -> Option<Transform> {
    let (a, b) = (
        (s[1].0 - s[0].0, s[1].1 - s[0].1),
        (s[2].0 - s[0].0, s[2].1 - s[0].1),
    );
    let det = a.0 * b.1 - b.0 * a.1;
    if det.abs() < 1e-9 {
        return None;
    }
    // Inverse of [a b] (columns).
    let inv = [[b.1 / det, -b.0 / det], [-a.1 / det, a.0 / det]];
    let (p, q) = (
        (d[1].0 - d[0].0, d[1].1 - d[0].1),
        (d[2].0 - d[0].0, d[2].1 - d[0].1),
    );
    // M = [p q] · inv.
    let m00 = p.0 * inv[0][0] + q.0 * inv[1][0];
    let m01 = p.0 * inv[0][1] + q.0 * inv[1][1];
    let m10 = p.1 * inv[0][0] + q.1 * inv[1][0];
    let m11 = p.1 * inv[0][1] + q.1 * inv[1][1];
    let tx = d[0].0 - (m00 * s[0].0 + m01 * s[0].1);
    let ty = d[0].1 - (m10 * s[0].0 + m11 * s[0].1);
    Some(Transform::from_row(
        m00 as f32, m10 as f32, m01 as f32, m11 as f32, tx as f32, ty as f32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_takes_each_corner_where_it_goes() {
        let s = [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)];
        let d = [(5.0, 7.0), (25.0, 9.0), (3.0, 27.0)];
        let t = affine(s, d).unwrap();
        for (from, to) in s.iter().zip(&d) {
            let mut p = [tiny_skia::Point::from_xy(from.0 as f32, from.1 as f32)];
            t.map_points(&mut p);
            assert!((f64::from(p[0].x) - to.0).abs() < 1e-3, "{p:?} {to:?}");
            assert!((f64::from(p[0].y) - to.1).abs() < 1e-3, "{p:?} {to:?}");
        }
    }
}
