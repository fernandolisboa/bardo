//! Miniatures (docs/spec/interface-styles.md, *Miniatures*): the small
//! copy of a picture that stands for a video or a scene wherever it is
//! listed. Made here, in pure Rust, so a list never decodes a picture at
//! its full size.

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Rgb, RgbImage};

/// The box a miniature fits in, in pixels: the largest slot any interface
/// style draws (384 × 216, a featured video) at the largest interface size
/// (125%) on a display scaled to 150%.
pub const MINIATURE_BOX: (u32, u32) = (720, 405);

/// How good the miniature's JPEG is, out of 100.
const QUALITY: u8 = 82;

/// What shows through a picture's transparent parts: a middle gray, at
/// home on a light ground and on a dark one.
const UNDER: [u8; 3] = [128, 128, 128];

/// Why a picture has no miniature.
#[derive(Debug, thiserror::Error)]
pub enum MiniatureError {
    #[error("the picture could not be read: {0}")]
    Read(#[from] std::io::Error),
    #[error("the picture could not be decoded or encoded: {0}")]
    Picture(#[from] image::ImageError),
}

/// The picture at `source` as a JPEG that fits [`MINIATURE_BOX`], whole:
/// scaled down keeping its shape, never cropped and never enlarged.
pub fn miniature(source: &Path) -> Result<Vec<u8>, MiniatureError> {
    let picture = ImageReader::open(source)?.with_guessed_format()?.decode()?;
    encode(&fitted(picture, MINIATURE_BOX))
}

/// The picture `bytes` hold as a JPEG no longer than `longest` pixels on
/// its longest side, whole and never enlarged: what a model with vision is
/// sent of it.
pub fn bounded_jpeg(bytes: &[u8], longest: u32) -> Result<Vec<u8>, MiniatureError> {
    encode(&fitted(image::load_from_memory(bytes)?, (longest, longest)))
}

/// `picture` scaled down to fit `fit`, on [`UNDER`] where it is
/// transparent.
fn fitted(picture: DynamicImage, fit: (u32, u32)) -> RgbImage {
    let small = if picture.width() > fit.0 || picture.height() > fit.1 {
        picture.resize(fit.0, fit.1, FilterType::Triangle)
    } else {
        picture
    };
    let small = small.to_rgba8();
    let mut flat = RgbImage::new(small.width(), small.height());
    for (x, y, pixel) in small.enumerate_pixels() {
        let alpha = u16::from(pixel[3]);
        let mix = |over: u8, under: u8| {
            ((u16::from(over) * alpha + u16::from(under) * (255 - alpha) + 127) / 255) as u8
        };
        flat.put_pixel(
            x,
            y,
            Rgb([
                mix(pixel[0], UNDER[0]),
                mix(pixel[1], UNDER[1]),
                mix(pixel[2], UNDER[2]),
            ]),
        );
    }
    flat
}

fn encode(picture: &RgbImage) -> Result<Vec<u8>, MiniatureError> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), QUALITY).encode_image(picture)?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn saved(width: u32, height: u32, pixel: Rgba<u8>) -> (std::path::PathBuf, TempDir) {
        let dir = TempDir::new();
        let path = dir.0.join("picture.png");
        RgbaImage::from_pixel(width, height, pixel)
            .save(&path)
            .unwrap();
        (path, dir)
    }

    /// A folder of its own under the system's, removed when dropped.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "bardo-miniature-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn size(jpeg: &[u8]) -> (u32, u32) {
        let picture = image::load_from_memory(jpeg).unwrap();
        (picture.width(), picture.height())
    }

    #[test]
    fn an_upright_picture_is_scaled_whole_into_the_box() {
        let (path, _dir) = saved(1080, 1920, Rgba([200, 40, 40, 255]));
        let jpeg = miniature(&path).unwrap();
        // 9:16 inside 720 × 405: the height decides, nothing is cropped.
        assert_eq!(size(&jpeg), (228, 405));
    }

    #[test]
    fn a_wide_picture_fills_the_box() {
        let (path, _dir) = saved(1920, 1080, Rgba([40, 40, 200, 255]));
        assert_eq!(size(&miniature(&path).unwrap()), (720, 405));
    }

    #[test]
    fn a_small_picture_is_never_enlarged() {
        let (path, _dir) = saved(120, 90, Rgba([40, 200, 40, 255]));
        assert_eq!(size(&miniature(&path).unwrap()), (120, 90));
    }

    #[test]
    fn a_transparent_picture_sits_on_the_middle_gray() {
        let (path, _dir) = saved(64, 64, Rgba([255, 0, 0, 0]));
        let jpeg = miniature(&path).unwrap();
        let pixel = image::load_from_memory(&jpeg).unwrap().to_rgb8()[(32, 32)];
        for channel in pixel.0 {
            assert!(channel.abs_diff(128) <= 3, "{pixel:?}");
        }
    }

    #[test]
    fn a_bounded_picture_keeps_its_shape_under_the_longest_side() {
        for ((width, height), expected) in [
            ((1920, 1080), (1024, 576)),
            ((1080, 1920), (576, 1024)),
            ((640, 360), (640, 360)),
        ] {
            let (path, _dir) = saved(width, height, Rgba([40, 40, 200, 255]));
            let jpeg = bounded_jpeg(&std::fs::read(path).unwrap(), 1024).unwrap();
            assert_eq!(size(&jpeg), expected);
        }
        assert!(bounded_jpeg(b"not a picture", 1024).is_err());
    }

    #[test]
    fn a_file_that_is_no_picture_has_no_miniature() {
        let dir = TempDir::new();
        let path = dir.0.join("picture.png");
        std::fs::write(&path, b"not a picture").unwrap();
        assert!(miniature(&path).is_err());
        assert!(miniature(&dir.0.join("missing.png")).is_err());
    }
}
