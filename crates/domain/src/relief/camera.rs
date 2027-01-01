//! The camera of a map. Bardo places it for every frame and gives Blender
//! the places, so what falls where in a frame is known without a drawing.

use super::{GROUND_SHARE, GeoPoint, GroundGrid, MapCamera, ReliefMap};
use crate::{Cue, SceneWords, THREE_D_FPS};

/// How long the map's width is in the drawn scene, whose middle is the
/// centre: x to the east, y to the north, z up.
pub const SCENE_UNITS: f64 = 10.0;

/// Half the frame's longest side, at a distance of one: a 50 mm lens on a
/// sensor of 36 mm.
const HALF: f64 = 0.36;

/// How far from the camera the map's width fills the longest side.
const DISTANCE: f64 = SCENE_UNITS / (2.0 * HALF);

/// Where a camera is in one frame, and where it looks: its angles in
/// radians, `azimuth` clockwise from north and `pitch` down from the
/// horizon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub at: [f64; 3],
    pub azimuth: f64,
    pub pitch: f64,
}

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Pose {
    /// The camera that looks at `target` from `distance` away.
    pub fn looking_at(target: Vector, distance: f64, azimuth: f64, pitch: f64) -> Self {
        let ahead = Self {
            at: target,
            azimuth,
            pitch,
        }
        .ahead();
        Self {
            at: [0, 1, 2].map(|axis| target[axis] - ahead[axis] * distance),
            azimuth,
            pitch,
        }
    }

    fn ahead(&self) -> Vector {
        let (sin, cos) = self.azimuth.sin_cos();
        let (down, level) = self.pitch.sin_cos();
        [sin * level, cos * level, -down]
    }

    fn right(&self) -> Vector {
        let (sin, cos) = self.azimuth.sin_cos();
        [cos, -sin, 0.0]
    }

    fn up(&self) -> Vector {
        let (sin, cos) = self.azimuth.sin_cos();
        let (down, level) = self.pitch.sin_cos();
        [sin * down, cos * down, level]
    }

    /// Where `place` falls in a frame of `size`, from its left and its top
    /// edge as shares of its sides; outside 0 to 1 out of the frame. `None`
    /// behind the camera.
    pub fn sees(&self, place: Vector, size: (u32, u32)) -> Option<(f64, f64)> {
        let from = [0, 1, 2].map(|axis| place[axis] - self.at[axis]);
        let depth = dot(from, self.ahead());
        if depth <= 1e-6 {
            return None;
        }
        let (half_width, half_height) = frame_halves(size);
        Some((
            0.5 + dot(from, self.right()) / (depth * half_width * 2.0),
            0.5 - dot(from, self.up()) / (depth * half_height * 2.0),
        ))
    }

    /// Whether every corner of the frame looks at a level of `low` inside a
    /// square of `half` on each side of the middle.
    fn stays_inside(&self, size: (u32, u32), low: f64, half: f64) -> bool {
        let (wide, tall) = frame_halves(size);
        let (ahead, right, up) = (self.ahead(), self.right(), self.up());
        [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .iter()
            .all(|(x, y)| {
                let ray = [0, 1, 2]
                    .map(|axis| ahead[axis] + right[axis] * x * wide + up[axis] * y * tall);
                if ray[2] >= -1e-3 {
                    return false;
                }
                let far = (low - self.at[2]) / ray[2];
                (0..2).all(|axis| (self.at[axis] + ray[axis] * far).abs() <= half)
            })
    }
}

/// Half of each side of a frame, at a distance of one.
pub fn frame_halves((width, height): (u32, u32)) -> (f64, f64) {
    let longest = f64::from(width.max(height));
    (
        HALF * f64::from(width) / longest,
        HALF * f64::from(height) / longest,
    )
}

/// Where `point` of `map` is in the drawn scene: on the ground, or on the
/// sea.
pub fn scene_place(map: &ReliefMap, grid: &GroundGrid, point: GeoPoint) -> [f64; 3] {
    let (east, north) = map.centre.at.to(point);
    let unit = SCENE_UNITS / f64::from(map.width_km);
    let (x, y) = (east * unit, north * unit);
    [x, y, height_in_scene(map, grid, x, y)]
}

/// When the line of a route starts and ends, and the water, in seconds: on
/// its words, or after a moment and four seconds later.
pub fn drawn_between(from: Option<f64>, to: Option<f64>, length: f64) -> (f64, f64) {
    let from = from.unwrap_or(0.4).clamp(0.0, (length - 0.5).max(0.0));
    let to = to
        .filter(|to| *to > from + 0.2)
        .unwrap_or_else(|| (from + 4.0).min((length - 0.4).max(from + 0.5)));
    (from, to)
}

/// The places of a map its video does not show when they are due.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnseenPlaces {
    pub names: Vec<GeoPoint>,
    /// Points of the route.
    pub route: Vec<GeoPoint>,
}

/// The names of `map` that are out of the frame once they enter, and the
/// points of its route that are once the line gets to them: the camera looks
/// at less than the whole map, and moves.
pub fn unseen_places(
    map: &ReliefMap,
    grid: &GroundGrid,
    size: (u32, u32),
    frames: u32,
    words: &SceneWords,
) -> UnseenPlaces {
    const INSIDE: std::ops::RangeInclusive<f64> = 0.02..=0.98;
    /// The frames a place is in for it to be seen: half a second.
    const ENOUGH: usize = THREE_D_FPS as usize / 2;
    let fps = f64::from(THREE_D_FPS);
    let path = CameraPath::of(map, grid, size, frames);
    let time = |cue: Option<&Cue>| {
        let time = cue.and_then(|cue| cue.time(words));
        time.map(|time| time.as_secs_f64())
    };
    let unseen = |point: GeoPoint, due: f64| {
        let place = scene_place(map, grid, point);
        // One due as the video ends has what is left of it.
        let from = ((due * fps) as usize).min(path.poses().len().saturating_sub(1));
        let left = &path.poses()[from..];
        let seen = (left.iter())
            .filter_map(|pose| pose.sees(place, size))
            .filter(|(x, y)| INSIDE.contains(x) && INSIDE.contains(y))
            .count();
        seen < ENOUGH.min(left.len())
    };
    let names = (map.names.iter())
        .filter(|name| unseen(name.at, time(name.cue.as_ref()).unwrap_or_default()))
        .map(|name| name.at)
        .collect();
    let mut route = Vec::new();
    if let Some(line) = &map.route {
        let length = f64::from(frames) / fps;
        let (from, to) = drawn_between(time(line.from.as_ref()), time(line.to.as_ref()), length);
        let mut along = vec![0.0];
        for two in line.points.windows(2) {
            let (a, b) = (map.centre.at.to(two[0]), map.centre.at.to(two[1]));
            along.push(along[along.len() - 1] + (b.0 - a.0).hypot(b.1 - a.1));
        }
        let whole = along[along.len() - 1].max(1e-9);
        for (point, gone) in line.points.iter().zip(along) {
            // The line starts and ends at rest.
            let share = (0..=100)
                .map(|step| f64::from(step) / 100.0)
                .find(|share| eased(*share) >= gone / whole - 1e-9)
                .unwrap_or(1.0);
            if unseen(*point, between(from, to, share)) {
                route.push(*point);
            }
        }
    }
    UnseenPlaces { names, route }
}

/// How high the ground is at a place of the scene.
fn height_in_scene(map: &ReliefMap, grid: &GroundGrid, x: f64, y: f64) -> f64 {
    let side = SCENE_UNITS * GROUND_SHARE;
    f64::from(grid.surface(0.5 + x / side, 0.5 - y / side)) * metre(map)
}

/// A metre of height in the scene.
fn metre(map: &ReliefMap) -> f64 {
    f64::from(map.height) * SCENE_UNITS / (f64::from(map.width_km) * 1_000.0)
}

/// A camera's places, one for each frame.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraPath {
    poses: Vec<Pose>,
}

/// A move from 0 to 1 that starts and ends at rest.
fn eased(share: f64) -> f64 {
    share * share * (3.0 - 2.0 * share)
}

fn between(from: f64, to: f64, share: f64) -> f64 {
    from + (to - from) * share
}

impl CameraPath {
    pub fn poses(&self) -> &[Pose] {
        &self.poses
    }

    /// The path over `frames` frames of `size`. It never shows an edge of
    /// the ground: where the move would, the camera looks further down, and
    /// comes closer when that is not enough.
    pub fn of(map: &ReliefMap, grid: &GroundGrid, size: (u32, u32), frames: u32) -> Self {
        let (low, high) = grid.range();
        let (low, high) = (f64::from(low) * metre(map), f64::from(high) * metre(map));
        let half = SCENE_UNITS * GROUND_SHARE / 2.0 * 0.985;
        let targets = targets(map, grid, frames);
        let poses = |floor: f64, near: f64| -> Vec<Pose> {
            let moves: Vec<(f64, f64, f64)> = (0..frames)
                .map(|frame| {
                    let share = f64::from(frame) / f64::from(frames.saturating_sub(1).max(1));
                    shot(map, eased(share))
                })
                .collect();
            let flattest = moves.iter().map(|at| at.1).fold(90.0, f64::min);
            moves
                .into_iter()
                .zip(&targets)
                .map(|((azimuth, pitch, distance), target)| {
                    // The whole move is squeezed over the floor, so that it
                    // stays one move.
                    let pitch = match flattest < floor {
                        true => 90.0 - (90.0 - pitch) * (90.0 - floor) / (90.0 - flattest),
                        false => pitch,
                    };
                    let mut pose = Pose::looking_at(
                        *target,
                        distance * near * DISTANCE,
                        azimuth.to_radians(),
                        pitch.to_radians(),
                    );
                    // Never inside a mountain.
                    pose.at[2] = pose.at[2].max(high + SCENE_UNITS * 0.05);
                    pose
                })
                .collect()
        };
        let stays = |poses: &[Pose]| poses.iter().all(|pose| pose.stays_inside(size, low, half));
        for floor in (30..=90).step_by(2) {
            let tried = poses(f64::from(floor), 1.0);
            if stays(&tried) {
                return Self { poses: tried };
            }
        }
        let near = (4..20)
            .rev()
            .map(|step| f64::from(step) / 20.0)
            .find(|near| stays(&poses(90.0, *near)))
            .unwrap_or(0.2);
        Self {
            poses: poses(90.0, near),
        }
    }
}

/// The camera's azimuth and pitch in degrees, and how far it is as a share
/// of where the width fills the frame, at `share` of its move.
fn shot(map: &ReliefMap, share: f64) -> (f64, f64, f64) {
    match map.camera {
        MapCamera::FlyIn => (
            between(-10.0, 8.0, share),
            between(74.0, 42.0, share),
            between(1.5, 0.8, share),
        ),
        MapCamera::Orbit => (between(-38.0, 38.0, share), 42.0, 0.9),
        MapCamera::FollowRoute => (route_heading(map), 44.0, 0.62),
        MapCamera::Across => (
            between(0.0, 14.0, share),
            between(88.0, 36.0, share),
            between(1.15, 0.85, share),
        ),
    }
}

/// Where the route goes as a whole, in degrees from north.
fn route_heading(map: &ReliefMap) -> f64 {
    let ends = map
        .route
        .as_ref()
        .and_then(|route| Some((route.points.first()?, route.points.last()?)));
    ends.map_or(0.0, |(first, last)| {
        let (a, b) = (map.centre.at.to(*first), map.centre.at.to(*last));
        (b.0 - a.0).atan2(b.1 - a.1).to_degrees()
    })
}

/// What the camera looks at in each frame.
fn targets(map: &ReliefMap, grid: &GroundGrid, frames: u32) -> Vec<Vector> {
    let route = match (&map.camera, &map.route) {
        (MapCamera::FollowRoute, Some(route)) => route,
        _ => {
            let level = level_around(map, grid, 0.0, 0.0);
            return vec![[0.0, 0.0, level]; frames as usize];
        }
    };
    let unit = SCENE_UNITS / f64::from(map.width_km);
    let points: Vec<(f64, f64)> = route
        .points
        .iter()
        .map(|point| {
            let (east, north) = map.centre.at.to(*point);
            (east * unit, north * unit)
        })
        .collect();
    let lengths: Vec<f64> = points
        .windows(2)
        .map(|two| (two[1].0 - two[0].0).hypot(two[1].1 - two[0].1))
        .collect();
    let whole: f64 = lengths.iter().sum();
    let along = |share: f64| -> (f64, f64) {
        let mut left = whole * share.clamp(0.0, 1.0);
        for (two, length) in points.windows(2).zip(&lengths) {
            if left <= *length && *length > 0.0 {
                let share = left / length;
                return (
                    between(two[0].0, two[1].0, share),
                    between(two[0].1, two[1].1, share),
                );
            }
            left -= length;
        }
        *points.last().expect("a route has points")
    };
    (0..frames)
        .map(|frame| {
            let share = eased(f64::from(frame) / f64::from(frames.saturating_sub(1).max(1)));
            // The mean of the stretch around it: the camera cuts corners.
            let near: Vec<(f64, f64)> = (-6..=6)
                .map(|step| along(share + f64::from(step) * 0.02))
                .collect();
            let count = near.len() as f64;
            let (x, y) = near.iter().fold((0.0, 0.0), |(x, y), at| {
                (x + at.0 / count, y + at.1 / count)
            });
            [x, y, level_around(map, grid, x, y)]
        })
        .collect()
}

/// How high the ground is around a place, as a mean: a single peak does not
/// shake the camera.
fn level_around(map: &ReliefMap, grid: &GroundGrid, x: f64, y: f64) -> f64 {
    let steps = -4..=4;
    let near: Vec<f64> = steps
        .clone()
        .flat_map(|i| steps.clone().map(move |j| (f64::from(i), f64::from(j))))
        .map(|(i, j)| {
            let step = SCENE_UNITS * 0.05;
            height_in_scene(map, grid, x + i * step, y + j * step)
        })
        .collect();
    near.iter().sum::<f64>() / near.len() as f64
}
