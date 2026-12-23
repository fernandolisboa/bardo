//! A product cut out of its photo on the computer (#300, ADR-0070). A
//! local model gives a mask of the photo; the cutout is the photo's own
//! pixels with that mask as their alpha. A mask says little about whether
//! the cutout is right, so nothing is decided here: the rule below only
//! finds the gross failures, for which the card is chosen beforehand, and
//! a person always looks and picks.

use std::path::Path;
use std::time::SystemTime;

use crate::{JobId, ProductId, ProductImageId, ProductPicture};

/// The longest side of a cutout, in pixels: a larger photo is scaled down
/// to it first. A video frame's longer side is 1920.
pub const CUTOUT_MAX_SIDE: u32 = 2_048;

/// The largest cutout file: every pixel of the largest one, stored as it
/// is.
pub const CUTOUT_MAX_BYTES: u64 = 18_000_000;

/// Alpha from here on is the product.
const INSIDE: f32 = 0.5;

/// Between these an alpha is neither clearly in nor clearly out.
const UNSURE: (f32, f32) = (0.1, 0.9);

/// A piece smaller than this share of the picture is a speck, not a
/// piece.
const SPECK: f32 = 0.0005;

/// Under this share of the photo, next to nothing was found.
const LEAST_AREA: f32 = 0.02;

/// Over this share of the photo, the photo itself was taken.
const MOST_AREA: f32 = 0.90;

/// Over this share of the photo's outermost pixels, the product runs off
/// it, or what is behind it came along.
const MOST_BORDER: f32 = 0.05;

/// Over this much undecided for each part found, the model did not know.
const MOST_UNSURE: f32 = 0.25;

/// Two pieces are a product beside its lid. From this many on, it may be
/// things around it.
const MANY_PIECES: usize = 3;

/// A photo's longer side over this is the width its cutout's edge moves
/// in: two pixels at 1280, which dropped the line of old background on
/// the photos looked at.
const PHOTO_OVER_SHRINK: u32 = 700;

/// Why a cutout is probably wrong, as its mask alone tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CutoutDoubt {
    /// Next to nothing was found in the photo.
    NothingFound,
    /// Nearly the whole photo was taken for the product.
    WholePhoto,
    /// The product runs to the photo's edge, or something behind it does.
    RunsToEdge,
    /// Much of it is neither in nor out.
    Undecided,
    /// It is in three pieces or more.
    ManyPieces,
}

impl CutoutDoubt {
    pub const ALL: [CutoutDoubt; 5] = [
        CutoutDoubt::NothingFound,
        CutoutDoubt::WholePhoto,
        CutoutDoubt::RunsToEdge,
        CutoutDoubt::Undecided,
        CutoutDoubt::ManyPieces,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            CutoutDoubt::NothingFound => "nothing_found",
            CutoutDoubt::WholePhoto => "whole_photo",
            CutoutDoubt::RunsToEdge => "runs_to_edge",
            CutoutDoubt::Undecided => "undecided",
            CutoutDoubt::ManyPieces => "many_pieces",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|doubt| doubt.code() == code)
    }
}

/// What the model said of a photo: for each point of a grid laid over the
/// whole photo, how much of it is the product, 0 to 1.
#[derive(Clone, PartialEq)]
pub struct CutoutMask {
    width: usize,
    height: usize,
    alpha: Vec<f32>,
}

impl std::fmt::Debug for CutoutMask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CutoutMask")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// What the guard reads from a mask.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MaskReading {
    /// The share of the picture that is the product.
    area: f32,
    /// The undecided points over the product's.
    unsure_to_area: f32,
    /// The share of the outermost ring of points that is the product.
    border: f32,
    /// The product's pieces, corners touching counting as one, without
    /// the specks.
    pieces: usize,
}

impl CutoutMask {
    /// A mask of `width` × `height` points, row by row. `None` when the
    /// values are not as many, or one of them is not a number.
    pub fn new(width: usize, height: usize, mut alpha: Vec<f32>) -> Option<Self> {
        let whole = width > 0 && height > 0 && width.checked_mul(height) == Some(alpha.len());
        if !whole || alpha.iter().any(|value| !value.is_finite()) {
            return None;
        }
        for value in &mut alpha {
            *value = value.clamp(0.0, 1.0);
        }
        Some(Self {
            width,
            height,
            alpha,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The values, row by row.
    pub fn alpha(&self) -> &[f32] {
        &self.alpha
    }

    /// Why the cutout this mask makes is probably wrong: the guard that
    /// chooses the card beforehand. None of these is a promise that it is
    /// right.
    pub fn doubts(&self) -> Vec<CutoutDoubt> {
        let read = self.read();
        if read.area < LEAST_AREA {
            // The rest says nothing about a product that was not found.
            return vec![CutoutDoubt::NothingFound];
        }
        [
            (CutoutDoubt::WholePhoto, read.area > MOST_AREA),
            (CutoutDoubt::RunsToEdge, read.border > MOST_BORDER),
            (CutoutDoubt::Undecided, read.unsure_to_area > MOST_UNSURE),
            (CutoutDoubt::ManyPieces, read.pieces >= MANY_PIECES),
        ]
        .into_iter()
        .filter_map(|(doubt, found)| found.then_some(doubt))
        .collect()
    }

    fn inside(&self, at: usize) -> bool {
        self.alpha[at] >= INSIDE
    }

    fn read(&self) -> MaskReading {
        let points = self.alpha.len() as f32;
        let found = (0..self.alpha.len()).filter(|&at| self.inside(at)).count();
        let unsure = self
            .alpha
            .iter()
            .filter(|&&value| value > UNSURE.0 && value < UNSURE.1)
            .count();
        let (mut ring, mut ring_found) = (0usize, 0usize);
        for y in 0..self.height {
            for x in 0..self.width {
                if y == 0 || x == 0 || y + 1 == self.height || x + 1 == self.width {
                    ring += 1;
                    ring_found += usize::from(self.inside(y * self.width + x));
                }
            }
        }
        let speck = (SPECK * points).ceil() as usize;
        MaskReading {
            area: found as f32 / points,
            unsure_to_area: if found == 0 {
                0.0
            } else {
                unsure as f32 / found as f32
            },
            border: ring_found as f32 / ring as f32,
            pieces: self
                .piece_sizes()
                .into_iter()
                .filter(|&size| size >= speck)
                .count(),
        }
    }

    /// How many points each connected piece of the product has.
    fn piece_sizes(&self) -> Vec<usize> {
        let mut seen = vec![false; self.alpha.len()];
        let mut sizes = Vec::new();
        let mut waiting = Vec::new();
        for start in 0..self.alpha.len() {
            if seen[start] || !self.inside(start) {
                continue;
            }
            seen[start] = true;
            waiting.push(start);
            let mut size = 0;
            while let Some(at) = waiting.pop() {
                size += 1;
                let (x, y) = (at % self.width, at / self.width);
                for near_y in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                    for near_x in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                        let near = near_y * self.width + near_x;
                        if !seen[near] && self.inside(near) {
                            seen[near] = true;
                            waiting.push(near);
                        }
                    }
                }
            }
            sizes.push(size);
        }
        sizes
    }
}

/// How far a cutout's edge moves in, in pixels, for a photo whose longer
/// side is `longer`: the pixels at the edge are the photo's own, so they
/// still hold the color of what was behind the product.
pub fn cutout_shrink(longer: u32) -> u32 {
    ((longer + PHOTO_OVER_SHRINK / 2) / PHOTO_OVER_SHRINK).max(1)
}

/// A cutout waiting for the user to look at it and choose, or the card in
/// its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCutout {
    /// The photo it was cut from.
    pub image: ProductImageId,
    pub product: ProductId,
    /// The photo's own pixels, see-through outside the product.
    pub picture: ProductPicture,
    /// Why the card is chosen beforehand; none when nothing tells.
    pub doubts: Vec<CutoutDoubt>,
    /// The job that cut it: run again, it cuts nothing.
    pub job: Option<JobId>,
    pub made_at: SystemTime,
}

/// A [`PendingCutout`] without its picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingCutout {
    pub doubts: Vec<CutoutDoubt>,
    pub job: Option<JobId>,
    pub made_at: SystemTime,
}

impl WaitingCutout {
    /// Whether the cutout is what is chosen before the user says anything.
    pub fn suggested(&self) -> bool {
        self.doubts.is_empty()
    }
}

/// How one of a product's images stands as a cutout goes, read without
/// any picture: a screen may ask for it as often as it likes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutoutState {
    pub image: ProductImageId,
    /// The user's own photo, with nothing see-through and no cutout kept
    /// ([`crate::ProductImage::may_be_cut`]).
    pub may_be_cut: bool,
    /// A photo whose cutout is kept.
    pub kept: bool,
    pub waiting: Option<WaitingCutout>,
}

/// A photo as the model takes it: 8-bit red, green and blue, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutoutPhoto {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// The model file a cut needs, downloaded on first use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutoutModel {
    /// The file's name where Bardo keeps it.
    pub file: String,
    /// Where it is downloaded from: a release of Bardo's own repository.
    pub url: String,
    pub sha256: String,
    /// In bytes.
    pub size: u64,
    /// The width and height of the photo it takes, and of its mask.
    pub input: (u32, u32),
    /// Free memory a cut needs, in bytes.
    pub memory: u64,
}

/// Why a photo was not cut.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CutError {
    /// The model's file cannot be read as one.
    #[error("the cutout model does not load: {0}")]
    Model(String),
    #[error("the cutout model failed: {0}")]
    Failed(String),
}

/// Finds the product in a photo with a local model, on the processor.
pub trait ProductCutter: Send + Sync {
    /// The file it needs.
    fn model(&self) -> CutoutModel;

    /// How much memory is free now, in bytes.
    fn free_memory(&self) -> u64;

    /// The mask of `photo`, of the model's input size, with the model file
    /// at `model`. Blocking, for seconds: run it on a worker. The model is
    /// loaded for this photo and let go of before this returns.
    fn mask(&self, model: &Path, photo: &CutoutPhoto) -> Result<CutoutMask, CutError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 100;

    /// Left, top, right and bottom.
    type Edges = (usize, usize, usize, usize);

    /// A 100 × 100 mask with these boxes filled with a value.
    fn mask(boxes: &[(Edges, f32)]) -> CutoutMask {
        let mut alpha = vec![0.0; SIDE * SIDE];
        for &((left, top, right, bottom), value) in boxes {
            for y in top..bottom {
                alpha[y * SIDE + left..y * SIDE + right].fill(value);
            }
        }
        CutoutMask::new(SIDE, SIDE, alpha).unwrap()
    }

    #[test]
    fn a_product_whole_in_the_middle_leaves_no_doubt() {
        let mask = mask(&[((25, 25, 75, 75), 1.0)]);
        let read = mask.read();
        assert!((read.area - 0.25).abs() < 1e-6);
        assert_eq!((read.border, read.unsure_to_area), (0.0, 0.0));
        assert_eq!(read.pieces, 1);
        assert_eq!(mask.doubts(), []);
    }

    #[test]
    fn next_to_nothing_found_is_the_only_doubt_said() {
        assert_eq!(mask(&[]).doubts(), [CutoutDoubt::NothingFound]);
        // 1.96 % of the photo, with more undecided around it than found.
        let small = mask(&[((30, 30, 60, 60), 0.4), ((40, 40, 54, 54), 1.0)]);
        assert_eq!(small.doubts(), [CutoutDoubt::NothingFound]);
        assert_eq!(mask(&[((40, 40, 55, 55), 1.0)]).doubts(), []);
    }

    #[test]
    fn nearly_the_whole_photo_is_no_product() {
        let whole = mask(&[((1, 1, 99, 99), 1.0)]);
        assert_eq!(whole.doubts(), [CutoutDoubt::WholePhoto]);
        assert_eq!(mask(&[((3, 3, 97, 97), 1.0)]).doubts(), []);
    }

    #[test]
    fn a_product_cut_by_the_photos_edge_is_doubted() {
        // 20 of the 396 points of the ring are 5.05 %.
        let off = mask(&[((0, 40, 50, 60), 1.0)]);
        assert_eq!(off.doubts(), [CutoutDoubt::RunsToEdge]);
        assert_eq!(mask(&[((0, 40, 50, 59), 1.0)]).doubts(), []);
    }

    #[test]
    fn much_undecided_is_doubted() {
        // 800 undecided for 2,400 found, then 400 for 2,000.
        let glass = mask(&[((20, 20, 60, 60), 1.0), ((60, 20, 80, 60), 0.6)]);
        assert_eq!(glass.doubts(), [CutoutDoubt::Undecided]);
        let rim = mask(&[((20, 20, 60, 60), 1.0), ((60, 20, 70, 60), 0.6)]);
        assert_eq!(rim.doubts(), []);
    }

    #[test]
    fn three_pieces_are_doubted_and_two_are_not() {
        let two = [((10, 10, 40, 40), 1.0), ((60, 10, 90, 40), 1.0)];
        assert_eq!(mask(&two).doubts(), []);
        let three = [two[0], two[1], ((10, 60, 40, 90), 1.0)];
        assert_eq!(mask(&three).doubts(), [CutoutDoubt::ManyPieces]);
    }

    #[test]
    fn pieces_join_at_a_corner_and_specks_are_not_pieces() {
        let mask = mask(&[
            ((10, 10, 30, 30), 1.0),
            ((30, 30, 50, 50), 1.0),
            ((70, 70, 90, 90), 1.0),
            // Four points: under 0.05 % of 10,000, which is five.
            ((5, 95, 7, 97), 1.0),
        ]);
        assert_eq!(mask.read().pieces, 2);
    }

    #[test]
    fn every_doubt_there_is_is_said() {
        let bad = mask(&[
            ((0, 0, 100, 20), 1.0),
            ((0, 30, 100, 50), 1.0),
            ((0, 60, 100, 80), 0.7),
        ]);
        assert_eq!(
            bad.doubts(),
            [
                CutoutDoubt::RunsToEdge,
                CutoutDoubt::Undecided,
                CutoutDoubt::ManyPieces
            ]
        );
    }

    #[test]
    fn a_mask_is_whole_and_made_of_numbers() {
        assert!(CutoutMask::new(2, 2, vec![0.0; 3]).is_none());
        assert!(CutoutMask::new(0, 0, vec![]).is_none());
        assert!(CutoutMask::new(2, 1, vec![0.0, f32::NAN]).is_none());
        let past = CutoutMask::new(2, 1, vec![-0.2, 1.3]).unwrap();
        assert_eq!(past.alpha(), [0.0, 1.0]);
    }

    #[test]
    fn the_edge_moves_in_with_the_photos_size() {
        let at = [300, 600, 1280, CUTOUT_MAX_SIDE].map(cutout_shrink);
        assert_eq!(at, [1, 1, 2, 3]);
    }

    #[test]
    fn doubts_keep_their_names() {
        for doubt in CutoutDoubt::ALL {
            assert_eq!(CutoutDoubt::from_code(doubt.code()), Some(doubt));
        }
        assert_eq!(CutoutDoubt::from_code("other"), None);
    }
}
