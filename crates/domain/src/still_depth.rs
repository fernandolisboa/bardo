//! A still's depth as a motion with depth reads it (#480, ADR-0019): a gray
//! picture of the still's own shape, white where it is nearest.
//!
//! The depth model's map is stretched between its far and near ends,
//! leaving out the last hundredth at each, then two filters make it fit to
//! move a picture by: what is near grows a little past its edges, so an
//! object is moved whole instead of drawn twice, and a blur spreads each
//! step of depth over a few pixels, so the picture stretches there instead
//! of tearing (docs/spikes/depth-motion.md).

use crate::DepthMap;

/// How far what is near grows, in pixels of the model's map.
const GROWN: usize = 6;

/// The blur's sigma, in the same pixels.
const BLURRED: f32 = 2.0;

/// The long side of the picture.
const LONG_SIDE: u32 = 512;

/// A still's depth, a byte a pixel, row by row: 0 is the farthest, 255 the
/// nearest.
#[derive(Clone, PartialEq, Eq)]
pub struct StillDepth {
    pub width: u32,
    pub height: u32,
    pub near: Vec<u8>,
}

impl std::fmt::Debug for StillDepth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StillDepth")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl StillDepth {
    /// The depth of a still of `still` pixels, `map` being the model's for
    /// the whole of it, whatever the map's shape. `None` for a map or a
    /// still with nothing in it.
    pub fn of(map: &DepthMap, still: (u32, u32)) -> Option<StillDepth> {
        let (across, down) = (map.width as usize, map.height as usize);
        if across == 0 || down == 0 || map.data.len() != across * down {
            return None;
        }
        if still.0 == 0 || still.1 == 0 {
            return None;
        }
        let near = normalized(&map.data);
        let near = along(&near, across, down, nearest_around);
        let near = along(&near, across, down, blurred);
        let long = f64::from(still.0.max(still.1));
        let side = |side: u32| {
            ((f64::from(side) * f64::from(LONG_SIDE) / long).round() as u32).clamp(2, LONG_SIDE)
        };
        let (width, height) = (side(still.0), side(still.1));
        let at = |x: u32, y: u32| {
            // The middle of the pixel, in the map's pixels.
            let place = |at: u32, of: u32, size: usize| {
                ((at as f32 + 0.5) / of as f32 * size as f32 - 0.5).clamp(0.0, (size - 1) as f32)
            };
            let (x, y) = (place(x, width, across), place(y, height, down));
            let (left, top) = (x as usize, y as usize);
            let (right, bottom) = ((left + 1).min(across - 1), (top + 1).min(down - 1));
            let (aside, below) = (x.fract(), y.fract());
            let row = |y: usize| {
                near[y * across + left] * (1.0 - aside) + near[y * across + right] * aside
            };
            row(top) * (1.0 - below) + row(bottom) * below
        };
        let near = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| (at(x, y) * 255.0).round() as u8)
            .collect();
        Some(StillDepth {
            width,
            height,
            near,
        })
    }
}

/// `data` between 0.0 at its 1st percentile and 1.0 at its 99th. A picture
/// with no depth is all near: it then moves as a still without depth does.
fn normalized(data: &[f32]) -> Vec<f32> {
    let mut sorted: Vec<f32> = data.iter().copied().filter(|d| d.is_finite()).collect();
    sorted.sort_by(f32::total_cmp);
    let share = |share: f32| {
        let last = sorted.len().saturating_sub(1);
        sorted.get((last as f32 * share).round() as usize).copied()
    };
    let (Some(far), Some(near)) = (share(0.01), share(0.99)) else {
        return vec![1.0; data.len()];
    };
    let span = near - far;
    if span <= f32::EPSILON * near.abs().max(1.0) {
        return vec![1.0; data.len()];
    }
    data.iter()
        .map(|&d| {
            if d.is_finite() {
                ((d - far) / span).clamp(0.0, 1.0)
            } else {
                1.0
            }
        })
        .collect()
}

/// `picture` filtered line by line, first across and then down: `filter`
/// gives a line's value at a place.
fn along(
    picture: &[f32],
    width: usize,
    height: usize,
    filter: fn(&[f32], usize) -> f32,
) -> Vec<f32> {
    let mut across = Vec::with_capacity(picture.len());
    for row in picture.chunks(width) {
        across.extend((0..width).map(|x| filter(row, x)));
    }
    let mut both = vec![0.0; picture.len()];
    for x in 0..width {
        let column: Vec<f32> = (0..height).map(|y| across[y * width + x]).collect();
        for y in 0..height {
            both[y * width + x] = filter(&column, y);
        }
    }
    both
}

fn nearest_around(line: &[f32], at: usize) -> f32 {
    let end = (at + GROWN + 1).min(line.len());
    line[at.saturating_sub(GROWN)..end]
        .iter()
        .copied()
        .fold(0.0, f32::max)
}

fn blurred(line: &[f32], at: usize) -> f32 {
    let reach = (BLURRED * 3.0).ceil() as isize;
    let last = line.len() as isize - 1;
    let (sum, weights) = (-reach..=reach).fold((0.0, 0.0), |(sum, weights), offset| {
        let weight = (-(offset * offset) as f32 / (2.0 * BLURRED * BLURRED)).exp();
        let value = line[(at as isize + offset).clamp(0, last) as usize];
        (sum + weight * value, weights + weight)
    });
    sum / weights
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A near square in the middle of something far, in a 100 × 50 map.
    fn square() -> DepthMap {
        let near = |x: usize, y: usize| (40..60).contains(&x) && (15..35).contains(&y);
        DepthMap {
            width: 100,
            height: 50,
            data: (0..50)
                .flat_map(|y| (0..100).map(move |x| if near(x, y) { 7.0 } else { 2.0 }))
                .collect(),
        }
    }

    #[test]
    fn what_is_near_is_white_a_little_past_its_edges_which_are_soft() {
        let depth = StillDepth::of(&square(), (1000, 500)).unwrap();
        assert_eq!((depth.width, depth.height), (512, 256));
        // In the map's pixels.
        let at = |x: f32, y: f32| depth.near[(y * 5.12) as usize * 512 + (x * 5.12) as usize];
        assert_eq!(at(50.0, 25.0), 255);
        assert_eq!(at(5.0, 25.0), 0);
        // 6 pixels wider on each side, and half way there at the edge.
        assert!(at(38.0, 25.0) > 230, "{}", at(38.0, 25.0));
        assert!((100..156).contains(&at(34.0, 25.0)), "{}", at(34.0, 25.0));
        assert!(at(29.0, 25.0) < 10);
    }

    #[test]
    fn it_takes_the_stills_shape_whatever_the_maps() {
        let tall = StillDepth::of(&square(), (900, 1600)).unwrap();
        assert_eq!((tall.width, tall.height), (288, 512));
        assert_eq!(tall.near.len(), 288 * 512);
        assert_eq!(tall.near[256 * 288 + 144], 255, "the middle stays near");
    }

    #[test]
    fn a_picture_with_no_depth_is_all_near() {
        let flat = DepthMap {
            width: 4,
            height: 4,
            data: vec![3.0; 16],
        };
        let depth = StillDepth::of(&flat, (64, 64)).unwrap();
        assert!(depth.near.iter().all(|&near| near == 255));
        assert_eq!(
            StillDepth::of(
                &DepthMap {
                    width: 0,
                    height: 0,
                    data: Vec::new()
                },
                (64, 64)
            ),
            None
        );
        assert_eq!(StillDepth::of(&flat, (0, 64)), None);
    }
}
