//! The ground of a map: the heights around its centre, on a plain grid that
//! Bardo made from elevation tiles and keeps with the scene, and whose
//! measurements they are.

use serde::{Deserialize, Serialize};

use super::{GeoPoint, ReliefMap, Survey};

/// How much more ground is fetched than the map is wide, so that no edge of
/// it comes into the frame.
pub const GROUND_SHARE: f64 = 2.4;

/// The square of ground a map is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundArea {
    pub centre: GeoPoint,
    pub width_km: u32,
}

impl GroundArea {
    pub fn of(map: &ReliefMap) -> Self {
        Self {
            centre: map.centre.at,
            width_km: map.width_km,
        }
    }

    /// The length of its side.
    pub fn side_km(&self) -> f64 {
        f64::from(self.width_km) * GROUND_SHARE
    }
}

/// The ground a scene keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ground {
    /// The file of its grid, in the project folder.
    pub file: String,
    pub area: GroundArea,
    /// Whose measurements it was made from ([`Survey::code`]).
    pub surveys: Vec<String>,
}

impl Ground {
    pub fn surveys(&self) -> Vec<Survey> {
        Survey::from_codes(&self.surveys)
    }
}

const MARK: &[u8; 8] = b"BARDOGR1";
/// The most points along a side of a grid.
const MOST: usize = 1_200;
/// No ground of the Earth is lower or higher than this, in metres.
const DEEPEST: f32 = -12_000.0;
const HIGHEST: f32 = 9_500.0;

/// A stored file that is no grid of heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a grid of heights")]
pub struct NotAGrid;

/// Heights in metres, on a square of points around a centre: the first row
/// is the northernmost, and each goes from west to east. Beside each height,
/// whether the sea stands on it today.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundGrid {
    side: usize,
    heights: Vec<f32>,
    sea: Vec<bool>,
    /// How high the sea stands: 0 but for the Caspian.
    level: f32,
}

impl GroundGrid {
    /// `None` for what is no square of heights of the Earth.
    pub fn new(side: usize, heights: Vec<f32>, sea: Vec<bool>, level: f32) -> Option<Self> {
        let whole = (2..=MOST).contains(&side)
            && heights.len() == side * side
            && sea.len() == heights.len()
            && (-100.0..=0.0).contains(&level)
            && heights
                .iter()
                .all(|height| (DEEPEST..=HIGHEST).contains(height));
        whole.then_some(Self {
            side,
            heights,
            sea,
            level,
        })
    }

    pub fn side(&self) -> usize {
        self.side
    }

    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    pub fn sea(&self) -> &[bool] {
        &self.sea
    }

    /// How high the sea stands, in metres.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// The ground at a point of the grid, or the sea's surface over it.
    pub fn top(&self, index: usize) -> f32 {
        let height = self.heights[index];
        if self.sea[index] {
            height.max(self.level)
        } else {
            height
        }
    }

    /// The lowest and the highest ground, where the sea counts as its
    /// surface.
    pub fn range(&self) -> (f32, f32) {
        (0..self.heights.len())
            .map(|index| self.top(index))
            .fold((f32::MAX, f32::MIN), |(low, high), height| {
                (low.min(height), high.max(height))
            })
    }

    /// The height at a place of the square, from its west edge and from its
    /// north one (0 to 1): what stands there, the sea's surface over the
    /// sea.
    pub fn surface(&self, across: f64, down: f64) -> f32 {
        let last = (self.side - 1) as f64;
        let (x, y) = (
            (across * last).clamp(0.0, last),
            (down * last).clamp(0.0, last),
        );
        let (left, top) = (
            (x as usize).min(self.side - 2),
            (y as usize).min(self.side - 2),
        );
        let (right, below) = (x - left as f64, y - top as f64);
        let at = |x: usize, y: usize| f64::from(self.top(y * self.side + x));
        let upper = at(left, top) * (1.0 - right) + at(left + 1, top) * right;
        let lower = at(left, top + 1) * (1.0 - right) + at(left + 1, top + 1) * right;
        (upper * (1.0 - below) + lower * below) as f32
    }

    /// As it is kept: two bytes a height, over the range they take.
    pub fn to_bytes(&self) -> Vec<u8> {
        let (low, high) = self
            .heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), height| {
                (low.min(*height), high.max(*height))
            });
        let step = ((high - low) / f32::from(u16::MAX)).max(1e-3);
        let mut bytes = Vec::with_capacity(24 + self.heights.len() * 2 + self.sea.len() / 8 + 1);
        bytes.extend(MARK);
        bytes.extend((self.side as u32).to_le_bytes());
        bytes.extend(low.to_le_bytes());
        bytes.extend(step.to_le_bytes());
        bytes.extend(self.level.to_le_bytes());
        for height in &self.heights {
            let share = ((height - low) / step).round().clamp(0.0, 65_535.0) as u16;
            bytes.extend(share.to_le_bytes());
        }
        for eight in self.sea.chunks(8) {
            bytes.push(
                eight
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (bit, sea)| byte | u8::from(*sea) << bit),
            );
        }
        bytes
    }

    /// Reads what [`Self::to_bytes`] wrote. A file that came in a package is
    /// read like any other from outside: refused whole when it is anything
    /// else.
    pub fn read(bytes: &[u8]) -> Result<Self, NotAGrid> {
        let (head, rest) = bytes.split_at_checked(24).ok_or(NotAGrid)?;
        let four = |at: usize| <[u8; 4]>::try_from(&head[at..at + 4]).expect("four bytes");
        let side = u32::from_le_bytes(four(8)) as usize;
        let [low, step, level] = [12, 16, 20].map(|at| f32::from_le_bytes(four(at)));
        let count = side
            .checked_mul(side)
            .filter(|_| &head[..8] == MARK && (2..=MOST).contains(&side))
            .ok_or(NotAGrid)?;
        if rest.len() != count * 2 + count.div_ceil(8) || !low.is_finite() || !step.is_finite() {
            return Err(NotAGrid);
        }
        let (heights, sea) = rest.split_at(count * 2);
        let heights = heights
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| {
                (low + step * f32::from(u16::from_le_bytes([two[0], two[1]])))
                    // The last step may round past the highest there is.
                    .min(HIGHEST)
            })
            .collect();
        let sea = (0..count)
            .map(|at| sea[at / 8] >> (at % 8) & 1 == 1)
            .collect();
        Self::new(side, heights, sea, level).ok_or(NotAGrid)
    }
}
