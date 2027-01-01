//! What a still's depth (#480) is read from and kept as, in pure Rust: the
//! whole still as RGB, and the depth as a gray PNG the render's graph
//! reads (`ffmpeg::VideoClip::depth`).

use std::path::Path;

use bardo_domain::{RgbFrame, StillDepth};
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, ImageReader};

use crate::ffmpeg::MediaError;

/// The longest side the depth model is given, in pixels: it works on far
/// less.
const LONGEST: u32 = 1_280;

fn failed(error: image::ImageError) -> MediaError {
    match error {
        image::ImageError::IoError(error) => MediaError::Io(error),
        error => MediaError::Parse(error.to_string()),
    }
}

/// The still at `path`, whole and as it lies in its file, no longer than
/// [`LONGEST`] on its longer side.
pub fn whole_still(path: &Path) -> Result<RgbFrame, MediaError> {
    let still = ImageReader::open(path)?
        .with_guessed_format()?
        .decode()
        .map_err(failed)?;
    let still = if still.width().max(still.height()) > LONGEST {
        still.resize(LONGEST, LONGEST, FilterType::Triangle)
    } else {
        still
    };
    let still = still.to_rgb8();
    Ok(RgbFrame {
        width: still.width(),
        height: still.height(),
        rgb: still.into_raw(),
    })
}

/// A picture as a PNG file's bytes.
pub fn frame_png(picture: &RgbFrame) -> Result<Vec<u8>, MediaError> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &picture.rgb,
            picture.width,
            picture.height,
            ExtendedColorType::Rgb8,
        )
        .map_err(failed)?;
    Ok(png)
}

/// `depth` as a gray PNG.
pub fn depth_png(depth: &StillDepth) -> Result<Vec<u8>, MediaError> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &depth.near,
            depth.width,
            depth.height,
            ExtendedColorType::L8,
        )
        .map_err(failed)?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_still_is_read_smaller_and_a_depth_comes_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let large = dir.path().join("large.png");
        image::RgbImage::from_pixel(1600, 2560, image::Rgb([9, 90, 200]))
            .save(&large)
            .unwrap();
        let frame = whole_still(&large).unwrap();
        assert_eq!((frame.width, frame.height), (800, 1280));
        assert_eq!(frame.rgb[..3], [9, 90, 200]);

        let depth = StillDepth {
            width: 3,
            height: 2,
            near: vec![0, 50, 100, 150, 200, 255],
        };
        let read = image::load_from_memory(&depth_png(&depth).unwrap()).unwrap();
        assert_eq!(read.color(), image::ColorType::L8);
        assert_eq!(read.to_luma8().into_raw(), depth.near);

        std::fs::write(&large, b"not a picture").unwrap();
        assert!(whole_still(&large).is_err());
    }
}
