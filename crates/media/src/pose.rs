//! A pose sheet's pictures (#823), read on the processor: where the figure
//! stands in each, and where the mouth is in an edit of a pose.
//!
//! An edit ("this exact picture again, the mouth open") comes back redrawn
//! all over by a little, so a character whose whole picture changed with
//! its mouth would shimmer. The mouth is where the edit differs most from
//! the pose: that rectangle is what is laid over the pose, and the rest of
//! the edit is never shown. The picture is kept whole, so a better way to
//! find the mouth never needs a new payment.

use std::collections::VecDeque;

use bardo_domain::{FigureMeasure, MouthFound, MouthPatch};
use image::imageops::FilterType;
use image::{ImageReader, Limits, RgbaImage};

/// An alpha under this counts as empty: Google's page tells of traces up
/// to 5 where nothing was drawn.
const SOLID: u8 = 16;

/// The widest and tallest picture read, in pixels, and the most memory
/// reading one may take.
const MAX_SIDE: u32 = 8_192;
const MAX_READ: u64 = 512 * 1024 * 1024;

/// A mean difference under this (of 255) is an edit that changed nothing
/// to speak of.
const LEAST_CHANGE: f32 = 6.0;
/// What changed at least this much of the strongest change, beside it, is
/// the same patch.
const SAME_PATCH: f32 = 0.25;
/// Another place that changed at least this much of the strongest one
/// makes two patches.
const SECOND_PATCH: f32 = 0.5;

/// How far in from a patch's edge the pose still shows through, in pixels
/// of the picture.
const SOFT_EDGE: f32 = 8.0;

/// Why a picture could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PoseError {
    #[error("the picture could not be read: {0}")]
    Unreadable(String),
    #[error("the picture is empty")]
    Empty,
}

/// Where the figure stands in the picture.
pub fn measure(picture: &[u8]) -> Result<FigureMeasure, PoseError> {
    stands(&read(picture)?).ok_or(PoseError::Empty)
}

/// Where the mouth is in `edit`, an edit of `pose`, and whether to look
/// closely at it: nothing changed, another place than the eyes did too,
/// or the place is not in the head's part of the picture.
pub fn find_mouth(pose: &[u8], edit: &[u8]) -> Result<MouthFound, PoseError> {
    let (pose, edit) = (read(pose)?, read(edit)?);
    let head = stands(&pose).ok_or(PoseError::Empty)?;
    Ok(mouth(&pose, &edit, &head))
}

/// A pose ready to show: blue, green, red and alpha of each pixel, the
/// alpha apart from the colors.
#[derive(Clone, PartialEq, Eq)]
pub struct PoseFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for PoseFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoseFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// `pose` as it is, then with the patch of each of `mouths` (an edit of
/// it, and where its mouth is) laid over it, none taller than `height`
/// pixels.
pub fn with_mouths(
    pose: &[u8],
    mouths: &[(Vec<u8>, MouthPatch)],
    height: u32,
) -> Result<Vec<PoseFrame>, PoseError> {
    let pose = read(pose)?;
    let mut frames = vec![frame(&pose, height)];
    for (edit, patch) in mouths {
        let mut shown = pose.clone();
        lay(&mut shown, &read(edit)?, *patch);
        frames.push(frame(&shown, height));
    }
    Ok(frames)
}

/// Lays `patch` of `edit` over `pose`, fading into it at its edge.
fn lay(pose: &mut RgbaImage, edit: &RgbaImage, patch: MouthPatch) {
    for y in 0..patch.height {
        for x in 0..patch.width {
            let edge = x.min(y).min(patch.width - 1 - x).min(patch.height - 1 - y);
            let share = (edge as f32 / SOFT_EDGE).min(1.0);
            let at = (patch.x + x, patch.y + y);
            let (Some(over), Some(under)) = (
                edit.get_pixel_checked(at.0, at.1),
                pose.get_pixel_mut_checked(at.0, at.1),
            ) else {
                continue;
            };
            // By alpha, so what is empty has no color to give.
            let (a, b) = (
                f32::from(over[3]) * share,
                f32::from(under[3]) * (1.0 - share),
            );
            if a + b > 0.0 {
                for c in 0..3 {
                    let mixed = f32::from(over[c]) * a + f32::from(under[c]) * b;
                    under[c] = (mixed / (a + b)).round() as u8;
                }
            }
            under[3] = (a + b).round() as u8;
        }
    }
}

fn frame(picture: &RgbaImage, height: u32) -> PoseFrame {
    let height = height.clamp(1, picture.height().max(1));
    let width = (u64::from(picture.width()) * u64::from(height)
        / u64::from(picture.height().max(1)))
    .max(1) as u32;
    // Made smaller by alpha too: a see-through pixel's color, whatever it
    // is, would leave a fringe.
    let mut by_alpha = picture.clone();
    for pixel in by_alpha.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for c in 0..3 {
            pixel[c] = ((u16::from(pixel[c]) * alpha + 127) / 255) as u8;
        }
    }
    let small = image::imageops::resize(&by_alpha, width, height, FilterType::Triangle);
    let bgra = small
        .pixels()
        .flat_map(|pixel| {
            let color = |c: usize| match u32::from(pixel[3]) {
                0 => 0,
                alpha => ((u32::from(pixel[c]) * 255 + alpha / 2) / alpha).min(255) as u8,
            };
            [color(2), color(1), color(0), pixel[3]]
        })
        .collect();
    PoseFrame {
        width,
        height,
        bgra,
    }
}

fn read(bytes: &[u8]) -> Result<RgbaImage, PoseError> {
    let unreadable = |error: String| PoseError::Unreadable(error);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_READ);
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| unreadable(error.to_string()))?;
    reader.limits(limits);
    let picture = reader
        .decode()
        .map_err(|error| unreadable(error.to_string()))?;
    Ok(picture.into_rgba8())
}

/// The figure's place; `None` for a picture with nothing on it. The head
/// is looked for in the middle third, where every pose is framed, so a
/// raised hand beside it is not taken for its top.
fn stands(picture: &RgbaImage) -> Option<FigureMeasure> {
    let (width, height) = picture.dimensions();
    let solid = |x: u32, y: u32| picture.get_pixel(x, y)[3] >= SOLID;
    let row_holds = |y: u32, from: u32, to: u32| (from..to).any(|x| solid(x, y));
    let (left, right) = (width / 3, (width * 2).div_ceil(3));
    let (left, right) = match (0..height).any(|y| row_holds(y, left, right)) {
        true => (left, right),
        false => (0, width),
    };
    let head_top = (0..height).find(|y| row_holds(*y, left, right))?;
    let bottom = (0..height).rev().find(|y| row_holds(*y, 0, width))? + 1;
    // The upper half of a head, above any shoulder.
    let rows = head_top..(head_top + (height / 10).max(1)).min(height);
    let widest = rows
        .filter_map(|y| widest_run(width, |x| solid(x, y), left, right))
        .max_by_key(|(from, to)| to - from)?;
    Some(FigureMeasure {
        width,
        height,
        head_top,
        head_middle: (widest.0 + widest.1) / 2,
        head_width: widest.1 - widest.0,
        bottom,
    })
}

/// The longest run of solid pixels of a row that touches `left..right`.
fn widest_run(
    width: u32,
    solid: impl Fn(u32) -> bool,
    left: u32,
    right: u32,
) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32)> = None;
    let mut x = 0;
    while x < width {
        if !solid(x) {
            x += 1;
            continue;
        }
        let from = x;
        while x < width && solid(x) {
            x += 1;
        }
        let longer = best.is_none_or(|(a, b)| x - from > b - a);
        if from < right && x > left && longer {
            best = Some((from, x));
        }
    }
    best
}

fn mouth(pose: &RgbaImage, edit: &RgbaImage, head: &FigureMeasure) -> MouthFound {
    const NOTHING: MouthFound = MouthFound {
        patch: None,
        doubtful: true,
    };
    if pose.dimensions() != edit.dimensions() {
        return NOTHING;
    }
    let (width, height) = (pose.width() as usize, pose.height() as usize);
    // Half the side of the blur and the room around the mouth, tuned at
    // 1,152 pixels tall.
    let reach = (height / 96).max(1);
    let room = (height / 115).max(1);
    let changed = blur(&difference(pose, edit), (width, height), reach);
    let Some((peak_at, peak)) = changed
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, peak)| *peak > LEAST_CHANGE)
    else {
        return NOTHING;
    };
    let floor = (peak * SAME_PATCH).max(LEAST_CHANGE);
    let mut seen = vec![false; changed.len()];
    let found = grow(&changed, (width, height), peak_at, floor, &mut seen);
    let (left, top) = (found.0.saturating_sub(room), found.1.saturating_sub(room));
    let (right, bottom) = (
        (found.2 + room + 1).min(width),
        (found.3 + room + 1).min(height),
    );
    let patch = MouthPatch {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    };
    // The eyes are drawn again with an open mouth as often as not, and the
    // patch leaves them out: they say nothing against it. What changed
    // below it does, since the patch may then be the eyes.
    let eyes = |at: usize| {
        let (column, row) = ((at % width) as u32, (at / width) as u32);
        column.abs_diff(head.head_middle) <= head.head_width / 2
            && (head.head_top..patch.y).contains(&row)
    };
    let second = changed
        .iter()
        .zip(&seen)
        .enumerate()
        .any(|(at, (change, seen))| !seen && *change > peak * SECOND_PATCH && !eyes(at));
    MouthFound {
        patch: Some(patch),
        doubtful: second || !at_the_head(&patch, head),
    }
}

/// Whether `patch` is in the head's part of the picture and no larger
/// than a head: the middle of it under the head, in the figure's upper
/// half (a drawn mouth is between a fifth and a third of the way down).
fn at_the_head(patch: &MouthPatch, head: &FigureMeasure) -> bool {
    let middle = patch.x + patch.width / 2;
    let row = patch.y + patch.height / 2;
    let half = head.head_width / 2;
    let figure = head.bottom.saturating_sub(head.head_top);
    middle.abs_diff(head.head_middle) <= half
        && row >= head.head_top
        && row <= head.head_top + figure / 2
        && patch.width <= head.head_width.max(1)
        && patch.height <= head.head_width.max(1)
}

/// The largest difference of any color channel, per pixel, each color
/// weighed by how solid it is.
fn difference(pose: &RgbaImage, edit: &RgbaImage) -> Vec<f32> {
    pose.pixels()
        .zip(edit.pixels())
        .map(|(a, b)| {
            (0..3)
                .map(|c| {
                    let a = u16::from(a[c]) * u16::from(a[3]);
                    let b = u16::from(b[c]) * u16::from(b[3]);
                    f32::from(a.abs_diff(b)) / 255.0
                })
                .fold(0.0, f32::max)
        })
        .collect()
}

/// A box blur of `reach` pixels each way, by a summed-area table.
fn blur(values: &[f32], (width, height): (usize, usize), reach: usize) -> Vec<f32> {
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
        let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(height));
        for x in 0..width {
            let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
            let sum = sums[bottom * (width + 1) + right]
                - sums[top * (width + 1) + right]
                - sums[bottom * (width + 1) + left]
                + sums[top * (width + 1) + left];
            out[y * width + x] = (sum / ((bottom - top) * (right - left)) as f64) as f32;
        }
    }
    out
}

/// The box (left, top, right, bottom, all inside) of what changed more
/// than `floor` and touches `start`, marked in `seen`.
fn grow(
    changed: &[f32],
    (width, height): (usize, usize),
    start: usize,
    floor: f32,
    seen: &mut [bool],
) -> (usize, usize, usize, usize) {
    let (x, y) = (start % width, start / width);
    let mut area = (x, y, x, y);
    let mut queue = VecDeque::from([(x, y)]);
    seen[start] = true;
    while let Some((x, y)) = queue.pop_front() {
        area = (area.0.min(x), area.1.min(y), area.2.max(x), area.3.max(y));
        let beside = [
            (x.checked_sub(1), Some(y)),
            (Some(x + 1).filter(|x| *x < width), Some(y)),
            (Some(x), y.checked_sub(1)),
            (Some(x), Some(y + 1).filter(|y| *y < height)),
        ];
        for (nx, ny) in beside.into_iter().filter_map(|(x, y)| Some((x?, y?))) {
            let at = ny * width + nx;
            if !seen[at] && changed[at] > floor {
                seen[at] = true;
                queue.push_back((nx, ny));
            }
        }
    }
    area
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{ImageFormat, Rgba};

    use super::*;

    const SKIN: Rgba<u8> = Rgba([230, 180, 150, 255]);
    const COAT: Rgba<u8> = Rgba([60, 80, 120, 255]);
    const DARK: Rgba<u8> = Rgba([90, 20, 20, 255]);

    fn block(picture: &mut RgbaImage, (x, y, w, h): (u32, u32, u32, u32), color: Rgba<u8>) {
        for y in y..(y + h).min(picture.height()) {
            for x in x..(x + w).min(picture.width()) {
                picture.put_pixel(x, y, color);
            }
        }
    }

    /// A figure at the size poses come in: a head 240 wide from row 60, a
    /// coat to the bottom edge, a closed mouth.
    fn figure() -> RgbaImage {
        let mut picture = RgbaImage::new(864, 1_152);
        block(&mut picture, (312, 60, 240, 300), SKIN);
        block(&mut picture, (232, 360, 400, 792), COAT);
        block(&mut picture, (400, 300, 64, 6), DARK);
        // Traces where nothing was drawn.
        block(&mut picture, (0, 0, 864, 20), Rgba([255, 255, 255, 5]));
        picture
    }

    fn png(picture: &RgbaImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    /// Every solid pixel a little off, as an edit redraws.
    fn redrawn(mut picture: RgbaImage) -> RgbaImage {
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            if pixel[3] == 255 {
                pixel[0] = pixel[0].saturating_add(((x + y) % 4) as u8);
            }
        }
        picture
    }

    fn find(edit: &RgbaImage) -> MouthFound {
        find_mouth(&png(&figure()), &png(edit)).unwrap()
    }

    #[test]
    fn a_figure_is_measured_by_what_is_solid() {
        let first = measure(&png(&figure())).unwrap();
        assert_eq!(
            first,
            FigureMeasure {
                width: 864,
                height: 1_152,
                head_top: 60,
                head_middle: 432,
                head_width: 240,
                bottom: 1_152,
            }
        );
        // A hand raised beside the head, above it, is not its top.
        let mut waving = figure();
        block(&mut waving, (100, 20, 60, 500), SKIN);
        assert_eq!(measure(&png(&waving)).unwrap(), first);
    }

    #[test]
    fn a_shifted_pose_is_measured_so_it_can_be_set_right() {
        let mut shifted = RgbaImage::new(864, 1_152);
        image::imageops::replace(&mut shifted, &figure(), 6, -4);
        let first = measure(&png(&figure())).unwrap();
        let pose = measure(&png(&shifted)).unwrap();
        assert!(pose.matches(&first));
        let shift = pose.shift_to(&first);
        assert_eq!((shift.right, shift.down), (-6, 4));
    }

    #[test]
    fn the_mouth_is_found_where_the_edit_changed() {
        let mut open = redrawn(figure());
        block(&mut open, (396, 285, 72, 50), DARK);
        let found = find(&open);
        assert!(!found.doubtful, "{found:?}");
        let patch = found.patch.unwrap();
        assert!(patch.x <= 396 && patch.x + patch.width >= 468, "{patch:?}");
        assert!(patch.y <= 285 && patch.y + patch.height >= 335, "{patch:?}");
        assert!(patch.width < 140 && patch.height < 120, "{patch:?}");
    }

    #[test]
    fn an_edit_that_changed_nothing_is_marked() {
        for same in [figure(), redrawn(figure())] {
            assert_eq!(
                find(&same),
                MouthFound {
                    patch: None,
                    doubtful: true
                }
            );
        }
    }

    #[test]
    fn an_edit_that_changed_everything_is_marked() {
        let mut other = figure();
        for pixel in other.pixels_mut() {
            if pixel[3] == 255 {
                *pixel = Rgba([255 - pixel[0], 255 - pixel[1], 255 - pixel[2], 255]);
            }
        }
        assert!(find(&other).doubtful);
        assert!(find(&RgbaImage::new(864, 1_152)).doubtful);
        // Nor does another size say where the mouth is.
        let small = image::imageops::thumbnail(&figure(), 432, 576);
        assert_eq!(find(&small).patch, None);
        assert!(find(&small).doubtful);
    }

    #[test]
    fn an_edit_that_changed_another_place_is_marked() {
        // A hand instead of the mouth.
        let mut hand = figure();
        block(&mut hand, (260, 900, 80, 80), DARK);
        assert!(find(&hand).doubtful);
        // The mouth, and as much somewhere else.
        let mut both = figure();
        block(&mut both, (396, 285, 72, 50), DARK);
        block(&mut both, (380, 700, 90, 90), SKIN);
        let found = find(&both);
        assert!(found.doubtful);
    }

    #[test]
    fn eyes_redrawn_with_the_mouth_are_not_marked_but_taken_for_it_they_are() {
        let mut both = figure();
        block(&mut both, (396, 285, 72, 50), DARK);
        for x in [350, 470] {
            block(&mut both, (x, 170, 40, 22), COAT);
        }
        let found = find(&both);
        assert!(!found.doubtful, "{found:?}");
        assert!(found.patch.unwrap().y > 200, "{found:?}");
        // The eyes changed the most, the mouth less: the patch is not it.
        let mut eyes = figure();
        block(&mut eyes, (396, 285, 72, 22), Rgba([110, 60, 60, 255]));
        block(&mut eyes, (350, 170, 60, 50), DARK);
        let found = find(&eyes);
        assert!(found.doubtful, "{found:?}");
    }

    #[test]
    fn what_is_no_picture_or_has_nothing_on_it_is_an_error() {
        assert!(matches!(
            measure(b"not a picture"),
            Err(PoseError::Unreadable(_))
        ));
        assert_eq!(
            measure(&png(&RgbaImage::new(30, 40))),
            Err(PoseError::Empty)
        );
    }

    /// The mouth shows whole in the middle of its patch, and nothing of
    /// the edit shows outside it, nor any color where nothing is drawn.
    #[test]
    fn a_mouth_is_laid_over_its_pose_and_only_there() {
        let pose = figure();
        let mut edit = figure();
        block(&mut edit, (390, 290, 84, 60), DARK);
        // Redrawn a little elsewhere, as an edit comes back.
        block(&mut edit, (232, 600, 400, 40), Rgba([70, 90, 130, 255]));
        let patch = find_mouth(&png(&pose), &png(&edit)).unwrap().patch.unwrap();
        let frames = with_mouths(&png(&pose), &[(png(&edit), patch)], 1_152).unwrap();
        let at = |frame: &PoseFrame, x: u32, y: u32| -> [u8; 4] {
            let start = ((y * frame.width + x) * 4) as usize;
            frame.bgra[start..start + 4].try_into().unwrap()
        };
        let [closed, open] = &frames[..] else {
            panic!("{frames:?}");
        };
        assert_eq!((closed.width, closed.height), (864, 1_152));
        assert_eq!(at(closed, 432, 320), [150, 180, 230, 255]);
        assert_eq!(at(open, 432, 320), [20, 20, 90, 255]);
        assert_eq!(at(open, 432, 620), at(closed, 432, 620), "the coat's own");
        assert_eq!(at(open, 5, 900), [0; 4]);

        let small = with_mouths(&png(&pose), &[], 288).unwrap();
        assert_eq!((small[0].width, small[0].height), (216, 288));
        assert_eq!(at(&small[0], 108, 200), [120, 80, 60, 255]);
    }
}
