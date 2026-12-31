//! The still framed as Bardo frames it, and its depth.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use bardo_domain::{Device, RgbFrame};
use bardo_vision::{DepthKind, OnnxVision};
use image::{RgbImage, imageops};

/// The output frame for a still: vertical (1080 × 1920) when the still is
/// taller than wide, else horizontal (1920 × 1080), times `scale`.
pub fn output_size(still: &RgbImage, scale: f64) -> (u32, u32) {
    let (w, h) = if still.height() > still.width() {
        (1080.0, 1920.0)
    } else {
        (1920.0, 1080.0)
    };
    // Even, as yuv420p wants.
    let even = |v: f64| ((v * scale / 2.0).round() as u32) * 2;
    (even(w), even(h))
}

pub fn load(path: &Path) -> Result<RgbImage> {
    Ok(image::open(path)
        .with_context(|| format!("reading {}", path.display()))?
        .to_rgb8())
}

/// The still cropped about its middle to the frame's shape and drawn at
/// `width` × `height` (Bardo's `Framing::Crop { x: 0.5, y: 0.5 }`).
pub fn framed(still: &RgbImage, width: u32, height: u32) -> RgbImage {
    let (sw, sh) = (f64::from(still.width()), f64::from(still.height()));
    let shape = f64::from(width) / f64::from(height);
    let (cw, ch) = if sw / sh > shape {
        (sh * shape, sh)
    } else {
        (sw, sw / shape)
    };
    let (x, y) = ((sw - cw) / 2.0, (sh - ch) / 2.0);
    let crop = imageops::crop_imm(
        still,
        x.round() as u32,
        y.round() as u32,
        cw.round() as u32,
        ch.round() as u32,
    )
    .to_image();
    imageops::resize(&crop, width, height, imageops::FilterType::CatmullRom)
}

/// What the depth model said about a still.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DepthStats {
    /// The model's raw output (relative inverse depth, larger is nearer):
    /// its 1st and 99th percentiles and its median.
    pub raw_p01: f32,
    pub raw_p50: f32,
    pub raw_p99: f32,
    /// (p99 - p01) / p99: how much of the picture's depth range the model
    /// saw, 0 for a picture it reads as flat.
    pub spread: f32,
}

/// Depth at the model's size, 0 at the 1st percentile (far) and 1 at the
/// 99th (near).
pub struct Depth {
    pub width: usize,
    pub height: usize,
    pub near: Vec<f32>,
    /// Where the model ran.
    pub device: String,
    pub stats: DepthStats,
}

fn percentile(sorted: &[f32], p: f64) -> f32 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// Runs Depth Anything V2 Small, as `bardo-vision` ships it, on `frame`.
pub fn depth(vision: &OnnxVision, frame: &RgbImage) -> Result<Depth> {
    let vertical = frame.height() > frame.width();
    let mut estimator = vision
        .depth_of_kind(vertical, DepthKind::PerFrame)
        .map_err(|e| anyhow!("depth model: {e}"))?;
    let rgb = RgbFrame {
        width: frame.width(),
        height: frame.height(),
        rgb: frame.as_raw().clone(),
    };
    let map = estimator
        .push(&rgb)
        .map_err(|e| anyhow!("depth: {e}"))?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("the depth model gave no map"))?;
    let device = match estimator.device() {
        Device::Gpu => "graphics card".to_owned(),
        Device::Cpu { fallback: None } => "processor".to_owned(),
        Device::Cpu {
            fallback: Some(reason),
        } => format!("processor ({reason})"),
    };
    let mut sorted = map.data.clone();
    sorted.sort_by(f32::total_cmp);
    let (lo, mid, hi) = (
        percentile(&sorted, 0.01),
        percentile(&sorted, 0.5),
        percentile(&sorted, 0.99),
    );
    let span = (hi - lo).max(f32::EPSILON);
    let near = map
        .data
        .iter()
        .map(|&d| ((d - lo) / span).clamp(0.0, 1.0))
        .collect();
    Ok(Depth {
        width: map.width as usize,
        height: map.height as usize,
        near,
        device,
        stats: DepthStats {
            raw_p01: lo,
            raw_p50: mid,
            raw_p99: hi,
            spread: if hi > 0.0 { (hi - lo) / hi } else { 0.0 },
        },
    })
}

impl Depth {
    /// Bilinear depth at a point of a picture of `size` the map covers.
    pub fn at(&self, x: f64, y: f64, size: (f64, f64)) -> f32 {
        let fx = (x / size.0 * self.width as f64 - 0.5).clamp(0.0, (self.width - 1) as f64);
        let fy = (y / size.1 * self.height as f64 - 0.5).clamp(0.0, (self.height - 1) as f64);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
        let v = |x: usize, y: usize| self.near[y * self.width + x];
        let top = v(x0, y0) * (1.0 - tx) + v(x1, y0) * tx;
        let bottom = v(x0, y1) * (1.0 - tx) + v(x1, y1) * tx;
        top * (1.0 - ty) + bottom * ty
    }

    /// The map with every point as near as the nearest within `radius` of
    /// the model's pixels: a near object's edge then carries its own depth
    /// a little past the object, so where `displace` looks the depth up
    /// after the move (backward), the object is found whole instead of
    /// twice, and the far side stretches instead.
    pub fn dilated(&self, radius: usize) -> Depth {
        if radius == 0 {
            return Depth {
                near: self.near.clone(),
                stats: self.stats.clone(),
                device: self.device.clone(),
                ..*self
            };
        }
        let (w, h) = (self.width, self.height);
        let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
            let mut out = vec![0.0; src.len()];
            for y in 0..h {
                for x in 0..w {
                    let mut best = 0.0f32;
                    for o in 0..=2 * radius {
                        let (sx, sy) = if horizontal {
                            ((x + o).saturating_sub(radius).min(w - 1), y)
                        } else {
                            (x, (y + o).saturating_sub(radius).min(h - 1))
                        };
                        best = best.max(src[sy * w + sx]);
                    }
                    out[y * w + x] = best;
                }
            }
            out
        };
        Depth {
            near: pass(&pass(&self.near, true), false),
            stats: self.stats.clone(),
            device: self.device.clone(),
            ..*self
        }
    }

    /// The map blurred with a Gaussian of `sigma` of the model's pixels, so
    /// that depth changes over a few pixels at an object's edge instead of
    /// at once: the picture stretches there instead of tearing.
    pub fn blurred(&self, sigma: f64) -> Depth {
        if sigma <= 0.0 {
            return Depth {
                near: self.near.clone(),
                stats: self.stats.clone(),
                device: self.device.clone(),
                ..*self
            };
        }
        let radius = (sigma * 3.0).ceil() as isize;
        let kernel: Vec<f32> = (-radius..=radius)
            .map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32)
            .collect();
        let total: f32 = kernel.iter().sum();
        let (w, h) = (self.width as isize, self.height as isize);
        let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
            let mut out = vec![0.0; src.len()];
            for y in 0..h {
                for x in 0..w {
                    let mut acc = 0.0;
                    for (k, weight) in kernel.iter().enumerate() {
                        let o = k as isize - radius;
                        let (sx, sy) = if horizontal {
                            ((x + o).clamp(0, w - 1), y)
                        } else {
                            (x, (y + o).clamp(0, h - 1))
                        };
                        acc += weight * src[(sy * w + sx) as usize];
                    }
                    out[(y * w + x) as usize] = acc / total;
                }
            }
            out
        };
        let near = pass(&pass(&self.near, true), false);
        Depth {
            near,
            stats: self.stats.clone(),
            device: self.device.clone(),
            ..*self
        }
    }

    /// The map as an 8-bit picture of `width` × `height` (white is near).
    pub fn picture(&self, width: u32, height: u32) -> image::GrayImage {
        let size = (f64::from(width), f64::from(height));
        image::GrayImage::from_fn(width, height, |x, y| {
            let d = self.at(f64::from(x) + 0.5, f64::from(y) + 0.5, size);
            image::Luma([(d * 255.0).round() as u8])
        })
    }
}
