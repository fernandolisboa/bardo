//! Mouth shapes as patches. An edit of a pose ("the same picture, the mouth
//! open") comes back redrawn all over by a little, so swapping whole
//! pictures would make the character shimmer. The mouth is where the edit
//! differs most from the pose: that box is kept as a patch, laid over the
//! pose with a soft edge, and the rest of the edit is thrown away.

use std::collections::VecDeque;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// Half the side of the box blur that turns pixel differences into regions.
const BLUR: usize = 12;
/// Room kept around the region found, and the width of the patch's soft edge.
const PAD: u32 = 10;
const FEATHER: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What an edit changed, measured on colors multiplied by their alpha.
#[derive(Debug, Serialize)]
pub struct Found {
    pub mouth: Rect,
    /// The mean difference outside the mouth, of 255.
    pub drift_mean: f32,
    /// Pixels outside the mouth that differ by more than 96 of 255: the
    /// eyes and brows an edit also moved.
    pub drift_pixels: usize,
}

/// The largest difference of any color channel, per pixel.
fn difference(base: &RgbaImage, edit: &RgbaImage) -> Vec<f32> {
    base.pixels()
        .zip(edit.pixels())
        .map(|(a, b)| {
            (0..3)
                .map(|c| {
                    let a = f32::from(a[c]) * f32::from(a[3]) / 255.0;
                    let b = f32::from(b[c]) * f32::from(b[3]) / 255.0;
                    (a - b).abs()
                })
                .fold(0.0, f32::max)
        })
        .collect()
}

/// A box blur by a summed-area table.
fn blur(values: &[f32], width: usize, height: usize) -> Vec<f32> {
    let mut sums = vec![0.0f64; (width + 1) * (height + 1)];
    for y in 0..height {
        let mut row = 0.0;
        for x in 0..width {
            row += f64::from(values[y * width + x]);
            sums[(y + 1) * (width + 1) + x + 1] = sums[y * (width + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0.0; values.len()];
    for y in 0..height {
        let (top, bottom) = (y.saturating_sub(BLUR), (y + BLUR + 1).min(height));
        for x in 0..width {
            let (left, right) = (x.saturating_sub(BLUR), (x + BLUR + 1).min(width));
            let sum = sums[bottom * (width + 1) + right]
                - sums[top * (width + 1) + right]
                - sums[bottom * (width + 1) + left]
                + sums[top * (width + 1) + left];
            out[y * width + x] = (sum / ((bottom - top) * (right - left)) as f64) as f32;
        }
    }
    out
}

/// Where the edit differs most from the pose, and how much it drifted
/// everywhere else.
pub fn find(base: &RgbaImage, edit: &RgbaImage) -> Result<Found> {
    ensure!(
        base.dimensions() == edit.dimensions(),
        "the edit is not the pose's size"
    );
    let (width, height) = (base.width() as usize, base.height() as usize);
    let raw = difference(base, edit);
    let soft = blur(&raw, width, height);
    let (peak_at, peak) = soft
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .context("an empty picture")?;
    ensure!(peak > 6.0, "the edit changed nothing to speak of");
    let floor = (peak * 0.25).max(6.0);
    // Grow from the peak over everything that changed with it.
    let mut seen = vec![false; soft.len()];
    let mut queue = VecDeque::from([(peak_at % width, peak_at / width)]);
    seen[peak_at] = true;
    let (mut left, mut top) = (peak_at % width, peak_at / width);
    let (mut right, mut bottom) = (left, top);
    while let Some((x, y)) = queue.pop_front() {
        (left, right) = (left.min(x), right.max(x));
        (top, bottom) = (top.min(y), bottom.max(y));
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                continue;
            }
            let at = ny as usize * width + nx as usize;
            if !seen[at] && soft[at] > floor {
                seen[at] = true;
                queue.push_back((nx as usize, ny as usize));
            }
        }
    }
    let pad = PAD as usize;
    let (left, top) = (left.saturating_sub(pad), top.saturating_sub(pad));
    let (right, bottom) = ((right + pad + 1).min(width), (bottom + pad + 1).min(height));
    let inside = |x: usize, y: usize| x >= left && x < right && y >= top && y < bottom;
    let (mut sum, mut pixels) = (0.0f64, 0);
    for (at, value) in raw.iter().enumerate() {
        if !inside(at % width, at / width) {
            sum += f64::from(*value);
            pixels += usize::from(*value > 96.0);
        }
    }
    Ok(Found {
        mouth: Rect {
            x: left as u32,
            y: top as u32,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        },
        drift_mean: (sum / raw.len() as f64) as f32,
        drift_pixels: pixels,
    })
}

/// The edit's mouth, cut to `mouth`.
pub fn patch(edit: &RgbaImage, mouth: Rect) -> RgbaImage {
    image::imageops::crop_imm(edit, mouth.x, mouth.y, mouth.width, mouth.height).to_image()
}

/// Lays a patch over a pose where it was cut from, fading into the pose
/// over the patch's last few pixels so no seam shows.
pub fn lay(pose: &mut RgbaImage, patch: &RgbaImage, mouth: Rect) {
    for (x, y, pixel) in patch.enumerate_pixels() {
        let edge = x.min(y).min(mouth.width - 1 - x).min(mouth.height - 1 - y);
        let keep = (edge as f32 / FEATHER as f32).min(1.0);
        let under = pose.get_pixel_mut(mouth.x + x, mouth.y + y);
        for c in 0..4 {
            under[c] =
                (f32::from(pixel[c]) * keep + f32::from(under[c]) * (1.0 - keep)).round() as u8;
        }
    }
}

#[derive(Debug, Serialize)]
struct Line {
    pose: String,
    shape: String,
    #[serde(flatten)]
    found: Found,
}

/// Cuts the mouth patches of every `mouth-<pose>-<shape>.png` beside its
/// `pose-<pose>.png` in `folder`, into `out`, with a `mouths.json`.
pub fn run(folder: &Path, out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let mut lines = Vec::new();
    let mut names: Vec<String> = fs::read_dir(folder)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| {
            name.starts_with("mouth-") && name.ends_with(".png") && name != "mouth-strip.png"
        })
        .collect();
    names.sort();
    for name in names {
        let stem = name.trim_start_matches("mouth-").trim_end_matches(".png");
        let (pose, shape) = stem.rsplit_once('-').context("a mouth with no shape")?;
        let base = image::open(folder.join(format!("pose-{pose}.png")))?.to_rgba8();
        let edit = image::open(folder.join(&name))?.to_rgba8();
        let found = find(&base, &edit)?;
        patch(&edit, found.mouth).save(out.join(format!("mouth-{pose}-{shape}.png")))?;
        println!(
            "{name}: mouth {}x{} at {},{}; outside it mean {:.2}, {} pixels over 96",
            found.mouth.width,
            found.mouth.height,
            found.mouth.x,
            found.mouth.y,
            found.drift_mean,
            found.drift_pixels
        );
        lines.push(Line {
            pose: pose.to_owned(),
            shape: shape.to_owned(),
            found,
        });
    }
    fs::write(
        out.join("mouths.json"),
        serde_json::to_string_pretty(&lines)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn pose() -> RgbaImage {
        RgbaImage::from_fn(200, 240, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255])
        })
    }

    #[test]
    fn the_mouth_is_found_where_the_edit_differs_most() {
        let base = pose();
        let mut edit = base.clone();
        for pixel in edit.pixels_mut() {
            pixel[2] = 93; // a faint redraw everywhere
        }
        for y in 150..170 {
            for x in 80..120 {
                edit.put_pixel(x, y, Rgba([20, 0, 0, 255]));
            }
        }
        let found = find(&base, &edit).unwrap();
        let mouth = found.mouth;
        assert!(mouth.x <= 80 && mouth.x + mouth.width >= 120, "{mouth:?}");
        assert!(mouth.y <= 150 && mouth.y + mouth.height >= 170, "{mouth:?}");
        assert!(mouth.width < 100 && mouth.height < 80, "{mouth:?}");
        assert_eq!(found.drift_pixels, 0);
        assert!(found.drift_mean > 2.0 && found.drift_mean < 4.0);
    }

    #[test]
    fn a_patch_fades_at_its_edge_and_leaves_the_rest_of_the_pose_alone() {
        let base = pose();
        let mut edit = base.clone();
        for pixel in edit.pixels_mut() {
            *pixel = Rgba([250, 250, 250, 255]);
        }
        let mouth = Rect {
            x: 60,
            y: 100,
            width: 80,
            height: 60,
        };
        let cut = patch(&edit, mouth);
        let mut laid = base.clone();
        lay(&mut laid, &cut, mouth);
        assert_eq!(laid.get_pixel(10, 10), base.get_pixel(10, 10));
        assert_eq!(laid.get_pixel(60, 130), base.get_pixel(60, 130));
        assert_eq!(laid.get_pixel(100, 130), &Rgba([250, 250, 250, 255]));
    }

    #[test]
    fn an_edit_of_another_size_is_refused() {
        assert!(find(&pose(), &RgbaImage::new(10, 10)).is_err());
    }
}
