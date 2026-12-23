//! A photo into what the cutout model takes, and its mask into a cutout
//! (#300, ADR-0070): the photo with an alpha channel. Its colors are the
//! photo's own, never mixed with anything.

use bardo_domain::{CUTOUT_MAX_SIDE, CutoutMask, CutoutPhoto, ShotError, cutout_shrink};
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{
    DynamicImage, ExtendedColorType, ImageBuffer, ImageEncoder, Luma, RgbImage, Rgba, RgbaImage,
};

use super::{SCALING, read};

/// An alpha under this (of 255) is nothing: a haze the model leaves over
/// a plain background, which would only show as a faint box.
const LEAST_ALPHA: u8 = 8;
/// The same, of a mask's own 0 to 1.
const SHOWS: f32 = LEAST_ALPHA as f32 / 255.0;

/// The photo in `image`, upright and stretched to `size`: the model takes
/// it out of its own shape, as it was trained.
pub(super) fn photo(image: &[u8], (width, height): (u32, u32)) -> Result<CutoutPhoto, ShotError> {
    let photo = DynamicImage::ImageRgba8(read(image)?).into_rgb8();
    let small = imageops::resize(&photo, width, height, FilterType::Triangle);
    Ok(CutoutPhoto {
        width: width as usize,
        height: height as usize,
        rgb: small.into_raw(),
    })
}

/// The product in `image` as `mask` finds it, as a PNG file's bytes.
pub(super) fn cut_out(image: &[u8], mask: &CutoutMask) -> Result<Option<Vec<u8>>, ShotError> {
    let photo = limited(DynamicImage::ImageRgba8(read(image)?).into_rgb8());
    let alpha = photo_alpha(mask, photo.width(), photo.height());
    let Some(cut) = cropped(&photo, &alpha) else {
        return Ok(None);
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Default, PngFilter::Adaptive)
        .write_image(
            cut.as_raw(),
            cut.width(),
            cut.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|error| ShotError::Failed(error.to_string()))?;
    Ok(Some(png))
}

/// The photo with no side over [`CUTOUT_MAX_SIDE`].
fn limited(photo: RgbImage) -> RgbImage {
    let longer = photo.width().max(photo.height());
    if longer <= CUTOUT_MAX_SIDE {
        return photo;
    }
    let scale = f64::from(CUTOUT_MAX_SIDE) / f64::from(longer);
    let side = |pixels: u32| ((f64::from(pixels) * scale).round() as u32).max(1);
    imageops::resize(&photo, side(photo.width()), side(photo.height()), SCALING)
}

/// The mask at the photo's size, its edge moved in, in 8 bits.
fn photo_alpha(mask: &CutoutMask, width: u32, height: u32) -> Vec<u8> {
    let small: ImageBuffer<Luma<f32>, &[f32]> =
        ImageBuffer::from_raw(mask.width() as u32, mask.height() as u32, mask.alpha())
            .expect("a mask holds as many values as it says");
    let full = imageops::resize(&small, width, height, FilterType::Triangle).into_raw();
    let (width, height) = (width as usize, height as usize);
    let shrink = cutout_shrink(width.max(height) as u32) as usize;
    moved_in(&full, width, height, shrink)
        .into_iter()
        .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
        .map(|value| if value < LEAST_ALPHA { 0 } else { value })
        .collect()
}

/// `alpha` with its edge moved `by` pixels in. What is so thin that this
/// would leave nothing of it, as a cable or a strap, stays as it was.
fn moved_in(alpha: &[f32], width: usize, height: usize, by: usize) -> Vec<f32> {
    let moved = around(alpha, width, height, by, f32::min);
    // Grown back a pixel further, it covers all there was but what went
    // whole.
    let back = around(&moved, width, height, by + 1, f32::max);
    let mut thin: Vec<bool> = alpha
        .iter()
        .zip(&back)
        .map(|(&was, &back)| was > SHOWS && back < was * 0.5)
        .collect();
    drop(back);
    // A corner loses its tip too: left alone it would float beside the
    // product, so only what is long enough to be a part of it stays.
    drop_specks(&mut thin, width, 3 * by);
    // A thin part starts where the grown body ends, short of the body's
    // new edge: what lies between them stays too, so they hold together.
    let thin: Vec<f32> = thin.into_iter().map(f32::from).collect();
    let joined = around(&thin, width, height, by + 1, f32::max);
    alpha
        .iter()
        .zip(&moved)
        .zip(&joined)
        .map(|((&was, &moved), &joined)| if joined > 0.0 { was } else { moved })
        .collect()
}

/// Takes out of `marked` each patch, joined at a side or a corner, that
/// is no more than `least` pixels across both ways.
fn drop_specks(marked: &mut [bool], width: usize, least: usize) {
    let height = marked.len() / width;
    let mut seen = vec![false; marked.len()];
    let mut patch = Vec::new();
    for start in 0..marked.len() {
        if !marked[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        patch.clear();
        patch.push(start);
        let (mut left, mut right) = (start % width, start % width);
        let (mut top, mut bottom) = (start / width, start / width);
        let mut next = 0;
        while let Some(&at) = patch.get(next) {
            next += 1;
            let (x, y) = (at % width, at / width);
            (left, right) = (left.min(x), right.max(x));
            (top, bottom) = (top.min(y), bottom.max(y));
            for near_y in y.saturating_sub(1)..(y + 2).min(height) {
                for near_x in x.saturating_sub(1)..(x + 2).min(width) {
                    let near = near_y * width + near_x;
                    if marked[near] && !seen[near] {
                        seen[near] = true;
                        patch.push(near);
                    }
                }
            }
        }
        if (right - left).max(bottom - top) < least {
            for &at in &patch {
                marked[at] = false;
            }
        }
    }
}

/// Each value replaced by what `pick` leaves of those within `by` pixels
/// of it, across and then down.
fn around(
    values: &[f32],
    width: usize,
    height: usize,
    by: usize,
    pick: fn(f32, f32) -> f32,
) -> Vec<f32> {
    let mut across = vec![0.0; values.len()];
    for (row, out) in values
        .chunks_exact(width)
        .zip(across.chunks_exact_mut(width))
    {
        for (x, out) in out.iter_mut().enumerate() {
            let near = &row[x.saturating_sub(by)..(x + by + 1).min(width)];
            *out = near.iter().copied().fold(row[x], pick);
        }
    }
    let mut down = across.clone();
    for (y, out) in down.chunks_exact_mut(width).enumerate() {
        for near in y.saturating_sub(by)..(y + by + 1).min(height) {
            for (out, &value) in out.iter_mut().zip(&across[near * width..]) {
                *out = pick(*out, value);
            }
        }
    }
    down
}

/// The photo's pixels under `alpha`, no larger than what shows. `None`
/// when nothing does.
fn cropped(photo: &RgbImage, alpha: &[u8]) -> Option<RgbaImage> {
    let width = photo.width() as usize;
    let rows = || alpha.chunks_exact(width);
    let shows = |row: &[u8]| row.iter().any(|&value| value > 0);
    let top = rows().position(shows)?;
    let bottom = rows().rposition(shows)?;
    let left = rows()
        .filter_map(|row| row.iter().position(|&value| value > 0))
        .min()?;
    let right = rows()
        .filter_map(|row| row.iter().rposition(|&value| value > 0))
        .max()?;
    Some(RgbaImage::from_fn(
        (right - left + 1) as u32,
        (bottom - top + 1) as u32,
        |x, y| {
            let (x, y) = (left + x as usize, top + y as usize);
            match alpha[y * width + x] {
                // No color is kept where none shows: the file is smaller,
                // and holds nothing the user did not choose to show.
                0 => Rgba([0; 4]),
                shown => {
                    let [red, green, blue] = photo.get_pixel(x as u32, y as u32).0;
                    Rgba([red, green, blue, shown])
                }
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use bardo_domain::{
        BackdropPaint, FrameShape, ProductLayout, ProductPicture, ShotColor, ShotComposer,
        ShotLayout, ShotPlacement, ShotRecipe,
    };
    use image::codecs::jpeg::JpegEncoder;
    use image::{ImageDecoder, ImageReader, Rgb};

    use super::super::ProductShots;
    use super::*;

    /// A photo with no two neighbors alike.
    fn pattern(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            let mixed = x.wrapping_mul(31) ^ y.wrapping_mul(17) ^ (x * y);
            Rgb([(x % 256) as u8, (y % 256) as u8, (mixed % 256) as u8])
        })
    }

    fn png(picture: &RgbImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(
                picture.as_raw(),
                picture.width(),
                picture.height(),
                ExtendedColorType::Rgb8,
            )
            .unwrap();
        bytes
    }

    /// A 64 × 64 mask, full inside this box (left, top, right, bottom).
    fn mask((left, top, right, bottom): (usize, usize, usize, usize)) -> CutoutMask {
        let alpha = (0..64 * 64)
            .map(|at| {
                let (x, y) = (at % 64, at / 64);
                f32::from(x >= left && x < right && y >= top && y < bottom)
            })
            .collect();
        CutoutMask::new(64, 64, alpha).unwrap()
    }

    fn opened(png: &[u8]) -> RgbaImage {
        image::load_from_memory(png).unwrap().into_rgba8()
    }

    /// Where the cutout's first pixel that shows whole is in the photo,
    /// by comparing colors: the pattern repeats none nearby.
    fn assert_same_pixels(cut: &RgbaImage, photo: &RgbImage, left: u32, top: u32) {
        let mut whole = 0;
        for (x, y, pixel) in cut.enumerate_pixels() {
            if pixel[3] == 0 {
                assert_eq!(pixel.0, [0; 4]);
                continue;
            }
            whole += 1;
            let [red, green, blue, _] = pixel.0;
            assert_eq!(
                [red, green, blue],
                photo.get_pixel(left + x, top + y).0,
                "at {x}, {y}"
            );
        }
        assert!(whole * 10 > cut.width() * cut.height() * 9);
    }

    #[test]
    fn the_cutouts_colors_are_the_photos_own() {
        let photo = pattern(640, 960);
        let file = png(&photo);
        let before = file.clone();
        // Inside x 160..480 and y 240..720 of the photo.
        let cut = cut_out(&file, &mask((16, 16, 48, 48))).unwrap().unwrap();
        assert_eq!(file, before);
        let picture = ProductPicture::cutout(cut.clone()).unwrap();
        assert!(picture.see_through());
        let cut = opened(&cut);
        // The mask's edge is soft over the ten pixels a point of it covers
        // here, and moved in by one: what shows ends about there.
        assert!((318..=332).contains(&cut.width()), "{}", cut.width());
        assert!((478..=496).contains(&cut.height()), "{}", cut.height());
        let (left, top) = (320 - cut.width() / 2, 480 - cut.height() / 2);
        assert_same_pixels(&cut, &photo, left, top);
    }

    #[test]
    fn a_large_photo_is_limited_and_a_small_one_is_not() {
        let large = cut_out(&png(&pattern(3000, 1500)), &mask((0, 0, 64, 64)))
            .unwrap()
            .unwrap();
        let large = opened(&large);
        assert_eq!(large.dimensions(), (2048, 1024));
        let small = cut_out(&png(&pattern(700, 600)), &mask((0, 0, 64, 64)))
            .unwrap()
            .unwrap();
        assert_eq!(opened(&small).dimensions(), (700, 600));
    }

    #[test]
    fn a_mask_with_nothing_in_it_makes_no_cutout() {
        let photo = png(&pattern(600, 600));
        assert_eq!(cut_out(&photo, &mask((0, 0, 0, 0))), Ok(None));
        let haze = CutoutMask::new(4, 4, vec![0.02; 16]).unwrap();
        assert_eq!(cut_out(&photo, &haze), Ok(None));
        assert!(matches!(
            cut_out(b"no picture", &haze),
            Err(ShotError::Unreadable(_))
        ));
    }

    #[test]
    fn the_edge_moves_in_and_a_cable_stays() {
        // A block, and a line three pixels wide leaving it.
        let (width, height) = (80, 40);
        let alpha: Vec<f32> = (0..width * height)
            .map(|at| {
                let (x, y) = (at % width, at / width);
                f32::from((x < 40 && (5..35).contains(&y)) || (19..22).contains(&y))
            })
            .collect();
        let moved = moved_in(&alpha, width, height, 2);
        let at = |x: usize, y: usize| moved[y * width + x];
        assert_eq!((at(20, 5), at(20, 6), at(20, 7)), (0.0, 0.0, 1.0));
        assert_eq!((at(20, 32), at(20, 33)), (1.0, 0.0));
        assert_eq!((at(37, 10), at(38, 10)), (1.0, 0.0));
        for y in 19..22 {
            for x in 0..width {
                assert_eq!(at(x, y), 1.0, "the cable at {x}, {y}");
            }
        }
        assert_eq!((at(60, 18), at(60, 22)), (0.0, 0.0));
    }

    #[test]
    fn a_pointed_corner_leaves_no_speck_beside_the_product() {
        // A square standing on its corner.
        let side = 120_usize;
        let alpha: Vec<f32> = (0..side * side)
            .map(|at| {
                let (x, y) = (at % side, at / side);
                f32::from(x.abs_diff(60) + y.abs_diff(60) <= 45)
            })
            .collect();
        for by in 1..=3 {
            let moved = moved_in(&alpha, side, side, by);
            let row = |y: usize| {
                moved[y * side..][..side]
                    .iter()
                    .filter(|a| **a > 0.0)
                    .count()
            };
            let shown: Vec<bool> = (0..side).map(|y| row(y) > 0).collect();
            let first = shown.iter().position(|shows| *shows).unwrap();
            let last = shown.iter().rposition(|shows| *shows).unwrap();
            assert!(
                shown[first..=last].iter().all(|shows| *shows),
                "in one piece"
            );
            assert!(
                first > 15 && last < 105,
                "the tips moved in: {first} to {last}"
            );
        }
    }

    #[test]
    fn a_photo_is_stretched_to_what_the_model_takes() {
        let photo = RgbImage::from_fn(800, 600, |x, _| Rgb([if x < 400 { 250 } else { 10 }; 3]));
        let taken = super::photo(&png(&photo), (8, 4)).unwrap();
        assert_eq!((taken.width, taken.height), (8, 4));
        assert_eq!(taken.rgb.len(), 8 * 4 * 3);
        assert_eq!((taken.rgb[0], taken.rgb[7 * 3]), (250, 10));
    }

    /// A JPEG of `picture` whose EXIF says to turn it a quarter to the
    /// right to stand upright.
    fn lying_jpeg(picture: &RgbImage) -> Vec<u8> {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(picture)
            .unwrap();
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
        // Orientation (0x0112), one short: 6.
        exif.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
        let mut file = jpeg[..2].to_vec();
        file.extend([0xFF, 0xE1]);
        file.extend((exif.len() as u16 + 2).to_be_bytes());
        file.extend(exif);
        file.extend(&jpeg[2..]);
        file
    }

    #[test]
    fn a_photo_taken_on_its_side_is_cut_upright() {
        // Lying: its left half is red. Upright, a quarter to the right,
        // the red half is on top.
        let lying = RgbImage::from_fn(900, 600, |x, _| {
            Rgb(if x < 450 {
                [230, 20, 20]
            } else {
                [20, 20, 230]
            })
        });
        let file = lying_jpeg(&lying);
        let mut decoder = ImageReader::new(std::io::Cursor::new(&file))
            .with_guessed_format()
            .unwrap()
            .into_decoder()
            .unwrap();
        assert_eq!(
            decoder.orientation().unwrap(),
            image::metadata::Orientation::Rotate90
        );
        let taken = super::photo(&file, (6, 6)).unwrap();
        assert!(taken.rgb[0] > 200, "the top is red");
        assert!(taken.rgb[(5 * 6) * 3] < 60, "the bottom is not");
        // The top half of the upright photo, by the mask.
        let cut = opened(&cut_out(&file, &mask((16, 4, 48, 28))).unwrap().unwrap());
        assert!((295..=315).contains(&cut.width()), "{}", cut.width());
        let middle = cut.get_pixel(cut.width() / 2, cut.height() / 2);
        assert!(middle[0] > 200 && middle[2] < 60 && middle[3] == 255);
    }

    #[test]
    fn a_cutout_stands_on_the_backdrop_of_a_product_shot() {
        let photo = RgbImage::from_pixel(1000, 1000, Rgb([200, 40, 40]));
        let cut = cut_out(&png(&photo), &mask((16, 16, 48, 48)))
            .unwrap()
            .unwrap();
        let green = ShotColor([10, 200, 10]);
        let recipe = ShotRecipe {
            shape: FrameShape::Square,
            layout: ProductLayout::Cutout,
            placement: ShotPlacement::Center,
            backdrop: BackdropPaint::Plain {
                from: green,
                to: green,
                direction: Default::default(),
            },
        };
        let shot = opened(&ProductShots.compose(&cut, &recipe).unwrap().png);
        let size = opened(&cut).dimensions();
        let place = ShotLayout::of(
            FrameShape::Square,
            size,
            ProductLayout::Cutout,
            ShotPlacement::Center,
        )
        .card;
        // It fills its place: nothing of the photo around it is left.
        let near = shot.get_pixel(place.x + 12, place.y + place.height / 2);
        assert_eq!(near.0[..3], [200, 40, 40]);
        let outside = shot.get_pixel(place.x - 12, place.y + place.height / 2);
        assert!(outside[1] > 100 && outside[0] < 20);
    }
}
