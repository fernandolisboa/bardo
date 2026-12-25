//! A posed character's pictures on a composed scene (#825,
//! docs/spec/posed-characters.md § *On screen*): the backdrop, the pose of
//! the moment and its mouth, scaled and put in place once for a clip.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    FrameShape, Mouth, MouthPatch, MouthStep, PosePictures, PosedCharacter, SceneTrack,
    ShownPicture, Stand, nearest_mouth,
};
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use tiny_skia::{IntSize, Pixmap};

use super::display::{Area, Op};
use super::raster::RenderError;

/// How wide a mouth patch fades into the pose at its edge, in the
/// picture's pixels.
const SOFT_EDGE: u32 = 8;

/// How much of the figure's height is let under the frame's edge, so that
/// a pose set right by a few pixels never shows where its drawing ends.
const BELOW: f32 = 0.02;

/// Where a character stands in a frame, in the frame's pixels: how tall it
/// is from the head's top to the frame's bottom, and where its middle is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Place {
    size: (f32, f32),
    height: f32,
    /// Whether the texts are beside it, not above it.
    beside: bool,
    /// How wide the column of its texts is, where the room is not split in
    /// halves.
    column: Option<f32>,
}

impl Place {
    pub(super) fn of(shape: FrameShape) -> Place {
        let (width, height) = shape.size();
        let unit = width.min(height) as f32 / 1080.0;
        let (tall, beside, column) = match shape {
            FrameShape::Vertical => (1280.0, false, None),
            FrameShape::Portrait => (920.0, false, None),
            FrameShape::Landscape => (970.0, true, None),
            FrameShape::Square => (820.0, true, Some(500.0)),
        };
        Place {
            size: (width as f32, height as f32),
            height: tall * unit,
            beside,
            column: column.map(|column: f32| column * unit),
        }
    }

    /// Where the figure's middle is across. In a tall frame its texts are
    /// above it, so it stands in the middle whatever its side.
    fn middle(&self, stand: Option<Stand>) -> f32 {
        let (width, _) = self.size;
        match stand {
            Some(Stand::Left) if self.beside => width * 0.25,
            Some(Stand::Right) if self.beside => width * 0.75,
            _ => width * 0.5,
        }
    }

    /// The part of `room` its texts are laid in.
    pub(super) fn texts(&self, room: Area, stand: Stand) -> Area {
        let (width, height) = self.size;
        if !self.beside {
            let head = height - self.height - 24.0 * width.min(height) / 1080.0;
            return Area {
                height: head.min(room.bottom()) - room.y,
                ..room
            };
        }
        let (left, right) = match (self.column, stand) {
            (Some(column), Stand::Left) => (room.right() - column, room.right()),
            (Some(column), Stand::Right) => (room.x, room.x + column),
            (None, Stand::Left) => (width / 2.0, room.right()),
            (None, Stand::Right) => (room.x, width / 2.0),
        };
        let (left, right) = (left.max(room.x), right.min(room.right()));
        Area {
            x: left,
            width: right - left,
            ..room
        }
    }
}

/// What a character's scene shows behind its texts, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pictures: Arc<Vec<Pixmap>>,
    /// Where each picture's top left corner goes.
    places: Vec<(i32, i32)>,
    backdrop: Option<usize>,
    /// Which picture of the character shows from each moment on, the first
    /// from zero.
    shows: Vec<(Duration, usize)>,
}

/// A picture a character's scene shows that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the picture {file} cannot be read: {reason}")]
pub struct BadPicture {
    pub file: String,
    pub reason: String,
}

impl Figure {
    /// The pictures of `track` in a frame of `shape`: `character` says how
    /// it stands, `texts` whether the scene has any, `mouth` which mouth
    /// shows when, and `read` gives a picture's bytes. Only what the clip
    /// shows is read and made.
    pub fn new(
        character: &PosedCharacter,
        track: &SceneTrack,
        texts: bool,
        shape: FrameShape,
        mouth: &[MouthStep],
        read: &dyn Fn(&ShownPicture) -> Result<Vec<u8>, String>,
    ) -> Result<Figure, RenderError> {
        let place = Place::of(shape);
        let open = |picture: &ShownPicture| -> Result<RgbaImage, RenderError> {
            read(picture)
                .and_then(|bytes| crate::product_shot::read(&bytes).map_err(|e| e.to_string()))
                .map_err(|reason| {
                    RenderError::Picture(BadPicture {
                        file: picture.file.clone(),
                        reason,
                    })
                })
        };
        let mut pictures = Vec::new();
        let mut places = Vec::new();
        let backdrop = match &track.pictures.backdrop {
            None => None,
            Some(picture) => {
                pictures.push(cover(open(picture)?, shape.size())?);
                places.push((0, 0));
                Some(0)
            }
        };
        let middle = place.middle(texts.then_some(character.stand));
        let mut made: HashMap<(usize, Option<Mouth>), usize> = HashMap::new();
        let mut opened: HashMap<usize, RgbaImage> = HashMap::new();
        let mut shows: Vec<(Duration, usize)> = Vec::new();
        for (at, pose, wanted) in moments(track, mouth) {
            let shown = &track.pictures.poses[pose].1;
            let mouth = wanted.and_then(|wanted| {
                nearest_mouth(wanted, |mouth| {
                    shown.mouths.iter().any(|(m, ..)| *m == mouth)
                })
            });
            let index = match made.get(&(pose, mouth)) {
                Some(index) => *index,
                None => {
                    let mut picture = match opened.entry(pose) {
                        Entry::Occupied(before) => before.get().clone(),
                        Entry::Vacant(first) => first.insert(open(&shown.picture)?).clone(),
                    };
                    if let Some((_, patch, edit)) =
                        shown.mouths.iter().find(|(m, ..)| Some(*m) == mouth)
                    {
                        lay_mouth(&mut picture, &open(edit)?, patch);
                    }
                    let (pixmap, corner) = stood(picture, shown, character.flip, &place, middle)?;
                    pictures.push(pixmap);
                    places.push(corner);
                    made.insert((pose, mouth), pictures.len() - 1);
                    pictures.len() - 1
                }
            };
            if shows.last().is_none_or(|(_, last)| *last != index) {
                shows.push((at, index));
            }
        }
        Ok(Figure {
            pictures: Arc::new(pictures),
            places,
            backdrop,
            shows,
        })
    }

    pub(super) fn pictures(&self) -> Arc<Vec<Pixmap>> {
        self.pictures.clone()
    }

    /// Adds what shows at `t` to `ops`.
    pub(super) fn draw(&self, t: Duration, ops: &mut Vec<Op>) {
        let now = self
            .shows
            .iter()
            .rev()
            .find(|(at, _)| *at <= t)
            .map(|(_, index)| *index);
        for picture in self.backdrop.into_iter().chain(now) {
            let (x, y) = self.places[picture];
            ops.push(Op::Picture { picture, x, y });
        }
    }
}

/// Every moment the picture may change: the pose's place among the
/// track's pictures and the mouth asked for. A mouth moves only with a
/// voice.
fn moments(track: &SceneTrack, mouth: &[MouthStep]) -> Vec<(Duration, usize, Option<Mouth>)> {
    let mouth = if track.voice.is_some() { mouth } else { &[] };
    let mut times: Vec<Duration> = track
        .poses
        .iter()
        .map(|pose| pose.at)
        .chain(mouth.iter().map(|step| step.at))
        .collect();
    times.sort_unstable();
    times.dedup();
    times
        .into_iter()
        .filter_map(|at| {
            let shown = track.poses.iter().rev().find(|pose| pose.at <= at)?;
            let pose = track
                .pictures
                .poses
                .iter()
                .position(|(key, _)| *key == shown.pose)?;
            let step = mouth.iter().rev().find(|step| step.at <= at);
            Some((at, pose, step.and_then(|step| step.mouth)))
        })
        .collect()
}

/// Lays the mouth of `edit` over `pose` where it was found, fading into
/// the pose at the patch's edge so no seam shows. Both are mixed by their
/// alpha, so a see-through pixel gives no colour. An edit of another size
/// is laid at the same place, as far as it goes.
fn lay_mouth(pose: &mut RgbaImage, edit: &RgbaImage, patch: &MouthPatch) {
    let right = patch
        .x
        .saturating_add(patch.width)
        .min(pose.width())
        .min(edit.width());
    let bottom = patch
        .y
        .saturating_add(patch.height)
        .min(pose.height())
        .min(edit.height());
    for y in patch.y..bottom {
        for x in patch.x..right {
            let edge = (x - patch.x)
                .min(y - patch.y)
                .min(right - 1 - x)
                .min(bottom - 1 - y)
                .min(SOFT_EDGE);
            let over = premultiplied(edit.get_pixel(x, y));
            let under = premultiplied(pose.get_pixel(x, y));
            let mixed: [u32; 4] =
                std::array::from_fn(|c| over[c] * edge + under[c] * (SOFT_EDGE - edge));
            let alpha = mixed[3];
            let whole = 255 * SOFT_EDGE;
            let colour = |c: usize| match alpha {
                0 => 0,
                _ => ((mixed[c] * 255 + alpha / 2) / alpha).min(255) as u8,
            };
            let rgba = [
                colour(0),
                colour(1),
                colour(2),
                ((alpha + whole / 2) / whole) as u8,
            ];
            pose.put_pixel(x, y, Rgba(rgba));
        }
    }
}

/// A pixel's colours times its alpha, each up to 255 × 255, and the alpha
/// on the same scale.
fn premultiplied(pixel: &Rgba<u8>) -> [u32; 4] {
    let alpha = u32::from(pixel[3]);
    [
        u32::from(pixel[0]) * alpha,
        u32::from(pixel[1]) * alpha,
        u32::from(pixel[2]) * alpha,
        255 * alpha,
    ]
}

/// `picture` over the whole of a frame `size` large, cropped at its
/// centre.
fn cover(picture: RgbaImage, size: (u32, u32)) -> Result<Pixmap, RenderError> {
    let (width, height) = picture.dimensions();
    // The part of the picture with the frame's shape.
    let (across, down) = (
        u64::from(width) * u64::from(size.1),
        u64::from(height) * u64::from(size.0),
    );
    let (crop_width, crop_height) = match across > down {
        true => ((down / u64::from(size.1)) as u32, height),
        false => (width, (across / u64::from(size.0)) as u32),
    };
    let (crop_width, crop_height) = (crop_width.max(1), crop_height.max(1));
    let part = imageops::crop_imm(
        &picture,
        (width - crop_width) / 2,
        (height - crop_height) / 2,
        crop_width,
        crop_height,
    )
    .to_image();
    pixmap(scaled(part, size))
}

/// A pose made as tall as its place asks, its head's middle on `middle`,
/// mirrored if `flip`, cut to what the frame shows of it. Gives where the
/// top left corner of what is left goes.
fn stood(
    picture: RgbaImage,
    shown: &PosePictures,
    flip: bool,
    place: &Place,
    middle: f32,
) -> Result<(Pixmap, (i32, i32)), RenderError> {
    let stand = shown.stand;
    let picture = match flip {
        true => imageops::flip_horizontal(&picture),
        false => picture,
    };
    let head = match flip {
        true => picture.width() as i32 - stand.head_middle,
        false => stand.head_middle,
    };
    let tall = (stand.bottom - stand.head_top).max(1) as f32;
    let scale = place.height * (1.0 + BELOW) / tall;
    let side = |length: u32| ((length as f32 * scale).round() as u32).max(1);
    let x = (middle - head as f32 * scale).round() as i32;
    let y = (place.size.1 - place.height - stand.head_top as f32 * scale).round() as i32;
    let size = (side(picture.width()), side(picture.height()));
    if size.0 > MAX_SCALED || size.1 > MAX_SCALED {
        return Err(RenderError::Size);
    }
    let picture = scaled(picture, size);
    // What lies in the frame and holds something.
    let (width, height) = (place.size.0 as i32, place.size.1 as i32);
    let mut seen: Option<(u32, u32, u32, u32)> = None;
    for (px, py, pixel) in picture.enumerate_pixels() {
        let (at_x, at_y) = (px as i32 + x, py as i32 + y);
        if pixel[3] > 0 && (0..width).contains(&at_x) && (0..height).contains(&at_y) {
            let (left, top, right, bottom) = seen.unwrap_or((px, py, px, py));
            seen = Some((left.min(px), top.min(py), right.max(px), bottom.max(py)));
        }
    }
    let (left, top, right, bottom) = seen.unwrap_or((0, 0, 0, 0));
    let part =
        imageops::crop_imm(&picture, left, top, right - left + 1, bottom - top + 1).to_image();
    Ok((pixmap(part)?, (x + left as i32, y + top as i32)))
}

/// The longest side a pose may be scaled to: a figure measured as a few
/// pixels tall asks for a picture no computer holds.
const MAX_SCALED: u32 = 6_000;

/// `picture` at `size`, its colours times their alpha: what see-through
/// pixels hide never reaches an edge. The filter is a polynomial, so every
/// machine makes the same pixels.
fn scaled(mut picture: RgbaImage, size: (u32, u32)) -> RgbaImage {
    for pixel in picture.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for c in 0..3 {
            pixel[c] = ((u32::from(pixel[c]) * alpha + 127) / 255) as u8;
        }
    }
    let mut picture = match picture.dimensions() == size {
        true => picture,
        false => imageops::resize(&picture, size.0, size.1, FilterType::CatmullRom),
    };
    for pixel in picture.pixels_mut() {
        // The filter overshoots at an edge: a colour is never over its
        // alpha.
        for c in 0..3 {
            pixel[c] = pixel[c].min(pixel[3]);
        }
    }
    picture
}

/// `picture`, whose colours are times their alpha, as the renderer takes
/// it.
fn pixmap(picture: RgbaImage) -> Result<Pixmap, RenderError> {
    let (width, height) = picture.dimensions();
    IntSize::from_wh(width, height)
        .and_then(|size| Pixmap::from_vec(picture.into_raw(), size))
        .ok_or(RenderError::Size)
}
