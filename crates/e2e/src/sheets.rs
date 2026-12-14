//! `sheets <folder> <out>`: the design sheets of the interface styles
//! (#409), laid out from the screenshots of a walk for them
//! (`bardo --showcase <folder> --sheets`). [`bardo_app::Sheet::all`] says
//! which screenshot goes in which cell; each sheet is written as
//! `<out>/<style>/<name>.jpg`, the way `docs/design/styles/` keeps them.

use std::path::Path;

use anyhow::{Context as _, bail};
use bardo_app::Sheet;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};
use serde_json::{Value, json};

/// How wide a sheet is, margins included: about what a page shows whole.
const SHEET_WIDTH: u32 = 1960;
/// The margin around the cells and the gap between them.
const MARGIN: u32 = 16;
const GAP: u32 = 12;
/// A neutral grey that sets light and dark screens apart alike.
const GROUND: Rgb<u8> = Rgb([0x8E, 0x8E, 0x8A]);
const QUALITY: u8 = 72;

/// Where a cell of `sheet` lies on it, and its size: the cells keep the
/// screenshots' shape (`shot_width` × `shot_height`) and fill the
/// sheet's width.
pub fn cell_box(sheet: &Sheet, index: usize, shot_width: u32, shot_height: u32) -> [u32; 4] {
    let columns = sheet.columns.max(1) as u32;
    let width = (SHEET_WIDTH - 2 * MARGIN - (columns - 1) * GAP) / columns;
    let height = width * shot_height / shot_width.max(1);
    let (column, row) = (index as u32 % columns, index as u32 / columns);
    [
        MARGIN + column * (width + GAP),
        MARGIN + row * (height + GAP),
        width,
        height,
    ]
}

/// The size of the whole sheet.
pub fn sheet_size(sheet: &Sheet, shot_width: u32, shot_height: u32) -> (u32, u32) {
    let rows = sheet.rows().max(1) as u32;
    let [_, _, _, height] = cell_box(sheet, 0, shot_width, shot_height);
    (SHEET_WIDTH, 2 * MARGIN + rows * height + (rows - 1) * GAP)
}

/// Lays out every sheet from the screenshots in `folder` into `out`; a
/// missing screenshot stops it before anything is written.
pub fn sheets(folder: &Path, out: &Path) -> anyhow::Result<Value> {
    let sheets = Sheet::all();
    let missing: Vec<String> = sheets
        .iter()
        .flat_map(|sheet| sheet.cells.iter().flatten())
        .map(|shot| shot.name())
        .filter(|name| !folder.join(format!("{name}.png")).exists())
        .collect();
    if !missing.is_empty() {
        bail!(
            "{} screenshots missing, first {:?}",
            missing.len(),
            &missing[..missing.len().min(5)]
        );
    }
    let mut written = Vec::new();
    for sheet in &sheets {
        let first = sheet
            .cells
            .iter()
            .flatten()
            .next()
            .context("an empty sheet")?;
        let (shot_width, shot_height) = (first.size.width, first.size.height);
        let (width, height) = sheet_size(sheet, shot_width, shot_height);
        let mut canvas = RgbImage::from_pixel(width, height, GROUND);
        for (index, cell) in sheet.cells.iter().enumerate() {
            let Some(shot) = cell else { continue };
            let file = folder.join(format!("{}.png", shot.name()));
            let picture = image::open(&file)
                .with_context(|| format!("reading {}", file.display()))?
                .to_rgb8();
            let [x, y, w, h] = cell_box(sheet, index, shot_width, shot_height);
            let small = imageops::resize(&picture, w, h, FilterType::Lanczos3);
            imageops::replace(&mut canvas, &small, i64::from(x), i64::from(y));
        }
        let path = out.join(&sheet.file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file =
            std::fs::File::create(&path).with_context(|| format!("writing {}", path.display()))?;
        let mut encoder = JpegEncoder::new_with_quality(std::io::BufWriter::new(file), QUALITY);
        encoder.encode_image(&canvas)?;
        written.push(json!({ "file": sheet.file, "width": width, "height": height }));
    }
    Ok(json!({ "sheets": written }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_fill_the_width_and_never_overlap() {
        for sheet in Sheet::all() {
            let (width, height) = sheet_size(&sheet, 1000, 700);
            assert_eq!(width, SHEET_WIDTH);
            let boxes: Vec<_> = (0..sheet.cells.len())
                .map(|i| cell_box(&sheet, i, 1000, 700))
                .collect();
            for [x, y, w, h] in &boxes {
                assert!(x + w <= width - MARGIN + GAP, "{}", sheet.file);
                assert!(y + h <= height - MARGIN, "{}", sheet.file);
                // The screenshot's shape.
                assert!(
                    (*w as i64 * 700 - *h as i64 * 1000).abs() < 1000,
                    "{}",
                    sheet.file
                );
            }
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    let apart = a[0] + a[2] <= b[0]
                        || b[0] + b[2] <= a[0]
                        || a[1] + a[3] <= b[1]
                        || b[1] + b[3] <= a[1];
                    assert!(apart, "{}", sheet.file);
                }
            }
        }
    }

    #[test]
    fn a_missing_screenshot_writes_nothing() {
        let folder = std::env::temp_dir().join("bardo-sheets-empty");
        let out = std::env::temp_dir().join("bardo-sheets-out");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&folder).unwrap();
        let error = sheets(&folder, &out).unwrap_err().to_string();
        assert!(error.contains("missing"), "{error}");
        assert!(!out.exists());
    }
}
