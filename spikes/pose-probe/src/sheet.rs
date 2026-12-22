//! A whole sheet drawn in one request, cut into its figures: the separate
//! islands of the picture's alpha, in reading order.

use std::fs;
use std::path::Path;

use anyhow::{Result, ensure};
use image::RgbaImage;

use crate::mouth::Rect;

/// Google's note on its transparent pictures: empty areas can hold traces
/// of alpha up to about 5, so anything under 16 counts as empty.
const EMPTY: u8 = 16;

/// The figures of a sheet: every island of at least `least` pixels, rows
/// first (islands whose tops are within half a figure's height share a
/// row), then left to right.
pub fn figures(sheet: &RgbaImage, least: usize) -> Vec<Rect> {
    let (width, height) = (sheet.width() as usize, sheet.height() as usize);
    let solid: Vec<bool> = sheet.pixels().map(|pixel| pixel[3] >= EMPTY).collect();
    let mut seen = vec![false; solid.len()];
    let mut found = Vec::new();
    for start in 0..solid.len() {
        if !solid[start] || seen[start] {
            continue;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        let mut pixels = 0;
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(at) = stack.pop() {
            let (x, y) = (at % width, at / width);
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
            pixels += 1;
            let mut visit = |next: usize| {
                if solid[next] && !seen[next] {
                    seen[next] = true;
                    stack.push(next);
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < width {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - width);
            }
            if y + 1 < height {
                visit(at + width);
            }
        }
        if pixels >= least {
            found.push(Rect {
                x: left as u32,
                y: top as u32,
                width: (right - left + 1) as u32,
                height: (bottom - top + 1) as u32,
            });
        }
    }
    let tallest = found.iter().map(|rect| rect.height).max().unwrap_or(0);
    found.sort_by_key(|rect| ((rect.y + tallest / 4) / (tallest / 2).max(1), rect.x));
    found
}

/// Cuts `sheet` into `out/figure-<n>.png` and says how large each is.
pub fn run(sheet: &Path, out: &Path) -> Result<()> {
    let picture = image::open(sheet)?.to_rgba8();
    let least = (picture.width() as usize * picture.height() as usize) / 400;
    let figures = figures(&picture, least);
    ensure!(
        !figures.is_empty(),
        "the sheet has no transparent ground to cut along"
    );
    fs::create_dir_all(out)?;
    for (at, rect) in figures.iter().enumerate() {
        image::imageops::crop_imm(&picture, rect.x, rect.y, rect.width, rect.height)
            .to_image()
            .save(out.join(format!("figure-{}.png", at + 1)))?;
        println!(
            "figure {}: {}x{} at {},{}",
            at + 1,
            rect.width,
            rect.height,
            rect.x,
            rect.y
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn a_sheet_is_cut_into_its_islands_in_reading_order() {
        let mut sheet = RgbaImage::new(300, 200);
        let mut block = |x0: u32, y0: u32| {
            for y in y0..y0 + 60 {
                for x in x0..x0 + 40 {
                    sheet.put_pixel(x, y, Rgba([200, 0, 0, 255]));
                }
            }
        };
        block(220, 20);
        block(20, 14);
        block(120, 26);
        block(30, 120);
        sheet.put_pixel(290, 190, Rgba([0, 0, 0, 255])); // a speck
        sheet.put_pixel(150, 100, Rgba([0, 0, 0, 5])); // a trace of alpha
        let found = figures(&sheet, 100);
        let corners: Vec<(u32, u32)> = found.iter().map(|rect| (rect.x, rect.y)).collect();
        assert_eq!(corners, [(20, 14), (120, 26), (220, 20), (30, 120)]);
        assert!(
            found
                .iter()
                .all(|rect| rect.width == 40 && rect.height == 60)
        );
    }
}
