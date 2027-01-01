//! A relief map made ready to draw: the colours of its ground, its flat
//! preview, and the plain arrays its script reads. Every place in them was
//! worked out here; the script only puts them in Blender's hands.

use bardo_domain::{
    CameraPath, GROUND_SHARE, Graphics, GroundGrid, MapColours, ReliefMap, Rgb, SCENE_UNITS,
    THREE_D_FPS,
};
use image::RgbImage;
use std::sync::OnceLock;
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Bardo's script for a relief map.
pub const SCRIPT: &str = include_str!("relief.py");

/// The points a route is laid on the ground with.
const ROUTE_POINTS: usize = 400;

/// When what the map draws starts and ends, from the clip's start in
/// seconds: the route's two words, then the water's; `None` for one with no
/// word, or whose word is gone.
pub type DrawnTimes = [Option<f64>; 4];

/// The steps dryness is looked up at along a side.
const DRY_STEPS: usize = 160;

/// The files the script reads, by name.
pub type Files = Vec<(&'static str, Vec<u8>)>;

/// A colour in linear light.
pub(super) type Light = [f32; 3];

pub(super) fn light(Rgb(red, green, blue): Rgb) -> Light {
    [red, green, blue].map(|part| {
        let part = f32::from(part) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn on_screen(light: Light) -> [u8; 3] {
    light.map(|part| {
        let part = part.clamp(0.0, 1.0);
        let part = if part <= 0.003_130_8 {
            part * 12.92
        } else {
            1.055 * part.powf(1.0 / 2.4) - 0.055
        };
        (part * 255.0).round() as u8
    })
}

fn mix(from: Light, to: Light, share: f32) -> Light {
    let share = share.clamp(0.0, 1.0);
    [0, 1, 2].map(|part| from[part] + (to[part] - from[part]) * share)
}

/// From 0 at `from` to 1 at `to`, with soft ends.
fn step(from: f32, to: f32, value: f32) -> f32 {
    let share = ((value - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// The colour at a share of a ramp.
fn ramp(colours: &[Light], share: f32) -> Light {
    let place = share.clamp(0.0, 1.0) * (colours.len() - 1) as f32;
    let left = (place as usize).min(colours.len() - 2);
    mix(colours[left], colours[left + 1], place - left as f32)
}

/// What a map is painted with.
struct Paints {
    /// The lowest ground to the highest.
    land: Vec<Light>,
    /// The same where it is dry.
    dry: Vec<Light>,
    /// Steep ground; none where the map is not of nature's colours.
    rock: Option<Light>,
    snow: Light,
    shallow: Light,
    deep: Light,
    /// The water that rises.
    rising: Light,
    route: Light,
}

impl Paints {
    fn of(map: &ReliefMap, graphics: &Graphics) -> Self {
        match map.colours {
            MapColours::Natural => Self {
                land: [
                    Rgb(104, 128, 78),
                    Rgb(134, 142, 92),
                    Rgb(158, 138, 98),
                    Rgb(134, 110, 86),
                    Rgb(138, 130, 124),
                ]
                .map(light)
                .to_vec(),
                dry: [
                    Rgb(204, 172, 124),
                    Rgb(192, 146, 100),
                    Rgb(176, 122, 84),
                    Rgb(148, 104, 78),
                    Rgb(140, 122, 110),
                ]
                .map(light)
                .to_vec(),
                rock: Some(light(Rgb(118, 100, 86))),
                // Any lighter, and the sun burns it to a white with no shape.
                snow: light(Rgb(190, 197, 208)),
                shallow: light(Rgb(66, 132, 146)),
                deep: light(Rgb(18, 52, 88)),
                rising: light(Rgb(58, 128, 158)),
                route: light(Rgb(236, 84, 44)),
            },
            MapColours::Channel => {
                let colours = &graphics.colours;
                let [ground, ink, accent, muted] =
                    [colours.ground, colours.ink, colours.accent, colours.muted].map(light);
                let land = vec![
                    mix(ground, muted, 0.45),
                    mix(ground, muted, 0.8),
                    mix(muted, ink, 0.3),
                    mix(muted, ink, 0.75),
                ];
                Self {
                    dry: land.clone(),
                    snow: land[3],
                    land,
                    rock: None,
                    shallow: mix(ground, muted, 0.12),
                    deep: ground,
                    rising: mix(ground, accent, 0.45),
                    route: accent,
                }
            }
        }
    }
}

/// How dry the land is, from 0 to 1: a picture of the world of half a degree
/// a pixel, made from Natural Earth (public domain).
struct Dryness(image::GrayImage);

impl Dryness {
    fn get() -> &'static Dryness {
        static DRY: OnceLock<Dryness> = OnceLock::new();
        DRY.get_or_init(|| {
            let dry = image::load_from_memory_with_format(
                include_bytes!("dry.png"),
                image::ImageFormat::Png,
            );
            Dryness(dry.expect("Bardo's own picture").to_luma8())
        })
    }

    fn at(&self, (latitude, longitude): (f64, f64)) -> f32 {
        let (width, height) = (i64::from(self.0.width()), i64::from(self.0.height()));
        let x = (longitude + 180.0) / 360.0 * width as f64 - 0.5;
        let y = (90.0 - latitude) / 180.0 * height as f64 - 0.5;
        let pixel = |x: i64, y: i64| {
            let (x, y) = (x.rem_euclid(width), y.clamp(0, height - 1));
            f32::from(self.0.get_pixel(x as u32, y as u32).0[0]) / 255.0
        };
        let (left, top) = (x.floor() as i64, y.floor() as i64);
        let (right, below) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
        let upper = pixel(left, top) * (1.0 - right) + pixel(left + 1, top) * right;
        let lower = pixel(left, top + 1) * (1.0 - right) + pixel(left + 1, top + 1) * right;
        upper * (1.0 - below) + lower * below
    }
}

/// Where snow stays all year, in metres.
fn snow_line(latitude: f64) -> f32 {
    (5_600.0 - (latitude.abs() - 25.0).max(0.0) * 96.0).max(150.0) as f32
}

/// The colour of every point of `grid` in linear light, and how rough it is.
fn painted(map: &ReliefMap, grid: &GroundGrid, paints: &Paints) -> Vec<[f32; 4]> {
    let side = grid.side();
    let (low, high) = grid.range();
    let range = (high - low).max(1.0);
    let apart = (f64::from(map.width_km) * GROUND_SHARE * 1_000.0 / (side - 1) as f64) as f32;
    let snow_line = snow_line(map.centre.at.latitude());
    // Dryness changes so slowly that a coarse grid of it does.
    let half = f64::from(map.width_km) * GROUND_SHARE / 2.0;
    let dryness: Vec<f32> = (0..=DRY_STEPS)
        .flat_map(|down| (0..=DRY_STEPS).map(move |across| (across, down)))
        .map(|(across, down)| {
            let share = |step: usize| step as f64 / DRY_STEPS as f64 * 2.0 - 1.0;
            let place = map
                .centre
                .at
                .from_here(share(across) * half, -share(down) * half);
            // No land is all green.
            0.15 + 0.75 * Dryness::get().at(place)
        })
        .collect();
    let dry_at = |x: usize, y: usize| {
        let step = |at: usize| (at * DRY_STEPS + (side - 1) / 2) / (side - 1);
        dryness[step(y) * (DRY_STEPS + 1) + step(x)]
    };
    // How far down the deep sea begins, for the depths there are here.
    let depth = grid
        .heights()
        .iter()
        .zip(grid.sea())
        .filter(|(_, sea)| **sea)
        .fold(0.0_f32, |deepest, (height, _)| deepest.max(-height))
        .clamp(60.0, 3_000.0);
    (0..side * side)
        .map(|at| {
            if grid.sea()[at] {
                let down = (grid.level() - grid.heights()[at]).max(0.0) / depth;
                let [red, green, blue] =
                    mix(paints.shallow, paints.deep, 1.0 - (-down * 4.0).exp());
                return [red, green, blue, 0.45];
            }
            let height = grid.top(at);
            let slope = slope(grid, at, apart);
            let share = (height - low) / range;
            let colour = match paints.rock {
                None => ramp(&paints.land, share),
                Some(rock) => {
                    // As high as it is on Earth, and as high as it is here.
                    let relief = (range / 1_500.0).min(1.0);
                    let share =
                        height.max(0.0) / 3_600.0 * (1.0 - relief * 0.6) + share * relief * 0.6;
                    // Heights change colour along a ragged line.
                    let share = share + ragged(at % side, at / side) * 0.05;
                    let land = mix(
                        ramp(&paints.land, share),
                        ramp(&paints.dry, share),
                        dry_at(at % side, at / side),
                    );
                    let land = mix(land, rock, step(0.45, 1.1, slope) * 0.75);
                    let ragged = ragged(at % side, at / side) * 260.0;
                    let snow = step(snow_line - 250.0, snow_line + 350.0, height + ragged)
                        * (1.0 - step(0.8, 1.7, slope));
                    mix(land, paints.snow, snow)
                }
            };
            [colour[0], colour[1], colour[2], 0.95]
        })
        .collect()
}

/// How steep the ground is at a point: metres up for each metre across.
fn slope(grid: &GroundGrid, at: usize, apart: f32) -> f32 {
    let (across, down) = falls(grid, at, apart);
    across.hypot(down)
}

/// How much the ground rises to the east and to the south at a point.
fn falls(grid: &GroundGrid, at: usize, apart: f32) -> (f32, f32) {
    let side = grid.side();
    let (x, y) = (at % side, at / side);
    let near = |from: usize, to: usize, steps: usize| {
        (grid.top(to) - grid.top(from)) / (apart * steps.max(1) as f32)
    };
    let (left, right) = (x.saturating_sub(1), (x + 1).min(side - 1));
    let (above, below) = (y.saturating_sub(1), (y + 1).min(side - 1));
    (
        near(y * side + left, y * side + right, right - left),
        near(above * side + x, below * side + x, below - above),
    )
}

/// The same unevenness for the same point each time, from −1 to 1.
fn ragged(x: usize, y: usize) -> f32 {
    let wave = |scale: f32, turn: f32| {
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        (x * turn.cos() + y * turn.sin() + (x * 0.7 - y * 0.9).sin()).sin()
    };
    (wave(17.0, 0.4) + wave(9.0, 1.9) + wave(4.3, 2.8)) / 3.0
}

/// A metre of height in the scene.
fn metre(map: &ReliefMap) -> f64 {
    f64::from(map.height) * SCENE_UNITS / (f64::from(map.width_km) * 1_000.0)
}

/// When what has two words starts and ends: with no first word at the
/// clip's start, with no second one some seconds after the first.
fn between(from: Option<f64>, to: Option<f64>, length: f64) -> (f64, f64) {
    let from = from.unwrap_or(0.4).clamp(0.0, (length - 0.5).max(0.0));
    let to = to
        .filter(|to| *to > from + 0.2)
        .unwrap_or_else(|| (from + 4.0).min((length - 0.4).max(from + 0.5)));
    (from, to)
}

/// Everything the script reads for `frames` frames of `size`.
pub fn files(
    map: &ReliefMap,
    grid: &GroundGrid,
    graphics: &Graphics,
    size: (u32, u32),
    frames: u32,
    times: DrawnTimes,
) -> Files {
    let paints = Paints::of(map, graphics);
    let metre = metre(map);
    let plain = |numbers: &mut dyn Iterator<Item = f32>| -> Vec<u8> {
        numbers.flat_map(f32::to_le_bytes).collect()
    };
    let count = grid.heights().len();
    let heights = plain(&mut (0..count).map(|at| (f64::from(grid.top(at)) * metre) as f32));
    let colours = plain(&mut painted(map, grid, &paints).into_iter().flatten());
    let path = CameraPath::of(map, grid, size, frames);
    let camera = plain(&mut path.poses().iter().flat_map(|pose| {
        let [x, y, z] = pose.at;
        // Blender's camera looks down with no turn, and its turns go the
        // other way round than a compass.
        let turned = std::f64::consts::FRAC_PI_2 - pose.pitch;
        [x, y, z, turned, 0.0, -pose.azimuth].map(|number| number as f32)
    }));

    let length = f64::from(frames) / f64::from(THREE_D_FPS);
    let frame = |seconds: f64| 1.0 + seconds * f64::from(THREE_D_FPS);
    let [route_from, route_to, water_from, water_to] = times;
    let mut meta = serde_json::json!({
        "side": grid.side(),
        "span": SCENE_UNITS * GROUND_SHARE,
    });
    let mut files = vec![
        ("heights.bin", heights),
        ("colours.bin", colours),
        ("camera.bin", camera),
    ];
    if map.route.is_some() {
        let (from, to) = between(route_from, route_to, length);
        meta["route"] = serde_json::json!({
            "colour": paints.route,
            "from": frame(from),
            "to": frame(to),
        });
        files.push((
            "route.bin",
            plain(
                &mut route(map, grid)
                    .into_iter()
                    .flatten()
                    .map(|number| number as f32),
            ),
        ));
    }
    if let Some(water) = &map.water {
        let (from, to) = between(water_from, water_to, length);
        let level = f64::from(grid.level());
        // It comes up from under the lowest dry ground, so that nothing is
        // under water before its word.
        let lowest = (0..count)
            .filter(|at| !grid.sea()[*at])
            .map(|at| f64::from(grid.top(at)))
            .fold(level, f64::min);
        let under = SCENE_UNITS * 0.001;
        meta["water"] = serde_json::json!({
            "colour": paints.rising,
            "from": frame(from),
            "to": frame(to),
            "low": lowest * metre - under,
            "high": (level + f64::from(water.metres)) * metre,
        });
    }
    files.push(("map.json", meta.to_string().into_bytes()));
    files
}

/// The route laid on the ground, in the scene's places.
fn route(map: &ReliefMap, grid: &GroundGrid) -> Vec<[f64; 3]> {
    let Some(route) = &map.route else {
        return Vec::new();
    };
    let places: Vec<(f64, f64)> = route
        .points
        .iter()
        .map(|point| map.centre.at.to(*point))
        .collect();
    let lengths: Vec<f64> = places
        .windows(2)
        .map(|two| (two[1].0 - two[0].0).hypot(two[1].1 - two[0].1))
        .collect();
    let whole: f64 = lengths.iter().sum::<f64>().max(1e-9);
    let mut points = Vec::with_capacity(ROUTE_POINTS + places.len());
    for (two, length) in places.windows(2).zip(&lengths) {
        let steps = ((length / whole * ROUTE_POINTS as f64) as usize).max(1);
        points.extend((0..steps).map(|step| {
            let share = step as f64 / steps as f64;
            (
                two[0].0 + (two[1].0 - two[0].0) * share,
                two[0].1 + (two[1].1 - two[0].1) * share,
            )
        }));
    }
    points.extend(places.last());
    let side = f64::from(map.width_km) * GROUND_SHARE;
    let heights: Vec<f64> = (points.iter())
        .map(|(east, north)| f64::from(grid.surface(0.5 + east / side, 0.5 - north / side)))
        .collect();
    // It goes over what is rough, and never under the ground.
    let over = near(&heights, |near| {
        near.iter().copied().fold(f64::MIN, f64::max)
    });
    let smooth = near(&over, |near| near.iter().sum::<f64>() / near.len() as f64);
    (points.into_iter().zip(smooth))
        .map(|((east, north), height)| {
            let unit = SCENE_UNITS / f64::from(map.width_km);
            [
                east * unit,
                north * unit,
                height * metre(map) + SCENE_UNITS * 0.004,
            ]
        })
        .collect()
}

/// What `of` makes of each number with those close to it.
fn near(numbers: &[f64], of: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    const REACH: usize = 7;
    (0..numbers.len())
        .map(|at| of(&numbers[at.saturating_sub(REACH)..(at + REACH + 1).min(numbers.len())]))
        .collect()
}

/// The map from straight above with no Blender: the square of its width
/// around the centre, `side` pixels wide, lit from the north west, with its
/// route and with the water where it ends.
pub fn preview(map: &ReliefMap, grid: &GroundGrid, graphics: &Graphics, side: u32) -> RgbImage {
    let paints = Paints::of(map, graphics);
    let points = grid.side();
    let colours = painted(map, grid, &paints);
    let apart = (f64::from(map.width_km) * GROUND_SHARE * 1_000.0 / (points - 1) as f64) as f32;
    let rise = map
        .water
        .as_ref()
        .map(|water| grid.level() + f32::from(water.metres));
    // From the north west, 45° up, in metres east, north and up.
    let sun = [-0.5_f32, 0.5, std::f32::consts::FRAC_1_SQRT_2];
    let drawn = f32::from(map.height);
    let lit: Vec<Light> = (0..points * points)
        .map(|at| {
            let [red, green, blue, _] = colours[at];
            let flooded = rise.is_some_and(|rise| grid.sea()[at] || grid.top(at) <= rise);
            if flooded {
                return paints.rising;
            }
            if grid.sea()[at] {
                return [red, green, blue];
            }
            let (east, south) = falls(grid, at, apart);
            let normal = [-east * drawn, south * drawn, 1.0];
            let long = normal.iter().map(|part| part * part).sum::<f32>().sqrt();
            let shine = normal
                .iter()
                .zip(sun)
                .map(|(a, b)| a * b)
                .sum::<f32>()
                .max(0.0)
                / long;
            let shade = 0.4 + shine * 1.15;
            [red * shade, green * shade, blue * shade]
        })
        .collect();
    let share = 1.0 / GROUND_SHARE;
    let place = |pixel: u32| {
        let across = (f64::from(pixel) + 0.5) / f64::from(side);
        (0.5 + (across - 0.5) * share) * (points - 1) as f64
    };
    let picture = RgbImage::from_fn(side, side, |x, y| {
        let (x, y) = (place(x), place(y));
        let (left, top) = ((x as usize).min(points - 2), (y as usize).min(points - 2));
        let (right, below) = ((x - left as f64) as f32, (y - top as f64) as f32);
        let at = |x: usize, y: usize| lit[y * points + x];
        let upper = mix(at(left, top), at(left + 1, top), right);
        let lower = mix(at(left, top + 1), at(left + 1, top + 1), right);
        image::Rgb(on_screen(mix(upper, lower, below)))
    });
    with_route(picture, map, on_screen(paints.route))
}

fn with_route(mut picture: RgbImage, map: &ReliefMap, [red, green, blue]: [u8; 3]) -> RgbImage {
    let side = picture.width();
    let line = map.route.as_ref().and_then(|route| {
        let mut path = PathBuilder::new();
        for (index, point) in route.points.iter().enumerate() {
            let (x, y) = preview_place(map, *point);
            let (x, y) = (x as f32 * side as f32, y as f32 * side as f32);
            match index {
                0 => path.move_to(x, y),
                _ => path.line_to(x, y),
            }
        }
        path.finish()
    });
    let (Some(line), Some(mut over)) = (line, Pixmap::new(side, side)) else {
        return picture;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, 255);
    let stroke = Stroke {
        width: side as f32 / 110.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    over.stroke_path(&line, &paint, &stroke, Transform::identity(), None);
    for (pixel, over) in picture.pixels_mut().zip(over.pixels()) {
        let clear = 255 - u32::from(over.alpha());
        let over = [over.red(), over.green(), over.blue()];
        for (part, over) in pixel.0.iter_mut().zip(over) {
            *part = (u32::from(over) + u32::from(*part) * clear / 255).min(255) as u8;
        }
    }
    picture
}

/// Where a point falls on the preview, from its left and its top edge as
/// shares of its side; outside 0 to 1 past it.
pub fn preview_place(map: &ReliefMap, point: bardo_domain::GeoPoint) -> (f64, f64) {
    let (east, north) = map.centre.at.to(point);
    let width = f64::from(map.width_km);
    (0.5 + east / width, 0.5 - north / width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_domain::{GeoPoint, MapCentre, MapRise, MapRoute};

    fn map() -> ReliefMap {
        let at = GeoPoint::new(45.0, 10.0).unwrap();
        ReliefMap::around(MapCentre { name: None, at }, 100)
    }

    /// A slope up to the east, with sea on its lowest part.
    fn grid() -> GroundGrid {
        let side = 41;
        let heights: Vec<f32> = (0..side * side)
            .map(|at| (at % side) as f32 * 50.0 - 500.0)
            .collect();
        let sea = heights.iter().map(|height| *height <= 0.0).collect();
        GroundGrid::new(side, heights, sea, 0.0).unwrap()
    }

    fn numbers(files: &Files, name: &str) -> Vec<f32> {
        let bytes = &files.iter().find(|file| file.0 == name).unwrap().1;
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| f32::from_le_bytes(*four))
            .collect()
    }

    fn meta(files: &Files) -> serde_json::Value {
        serde_json::from_slice(&files.iter().find(|file| file.0 == "map.json").unwrap().1).unwrap()
    }

    #[test]
    fn the_script_gets_plain_arrays_of_their_sizes() {
        let (map, grid) = (map(), grid());
        let graphics = Graphics::default();
        let made = files(&map, &grid, &graphics, (1920, 1080), 90, [None; 4]);
        let heights = numbers(&made, "heights.bin");
        assert_eq!(heights.len(), 41 * 41);
        // The sea is flat, and a height is drawn as many times as asked.
        assert_eq!(heights[0], 0.0);
        let top = 1_500.0 * f32::from(map.height) * 10.0 / 100_000.0;
        assert!((heights[40] - top).abs() < 1e-4);
        assert_eq!(numbers(&made, "colours.bin").len(), 41 * 41 * 4);
        assert_eq!(numbers(&made, "camera.bin").len(), 90 * 6);
        assert!(made.iter().all(|file| file.0 != "route.bin"));
        assert!(meta(&made).get("water").is_none());
    }

    #[test]
    fn what_is_drawn_waits_for_its_words() {
        let mut map = map();
        let point = |longitude: f64| GeoPoint::new(45.0, longitude).unwrap();
        map.route = Some(MapRoute {
            points: vec![point(9.8), point(10.2)],
            from: None,
            to: None,
        });
        map.water = Some(MapRise {
            metres: 60,
            shown: false,
            from: None,
            to: None,
            entry: None,
        });
        let times = [Some(1.0), Some(3.0), Some(2.0), Some(1.0)];
        let made = files(
            &map,
            &grid(),
            &Graphics::default(),
            (1080, 1920),
            180,
            times,
        );
        let meta = meta(&made);
        assert_eq!(
            (meta["route"]["from"].as_f64(), meta["route"]["to"].as_f64()),
            (Some(31.0), Some(91.0))
        );
        // A last word said before the first is no end.
        assert_eq!(meta["water"]["from"], 61.0);
        assert!(meta["water"]["to"].as_f64().unwrap() > 61.0);
        assert!(meta["water"]["low"].as_f64().unwrap() < 0.0);
        let route = numbers(&made, "route.bin");
        assert!(route.len() > 1_000 && route.len() % 3 == 0);
        assert!(route[0] < 0.0 && route[route.len() - 3] > 0.0);
    }

    #[test]
    fn the_preview_shows_the_square_of_its_width() {
        let mut map = map();
        let graphics = Graphics::default();
        let dry = preview(&map, &grid(), &graphics, 64);
        // Sea to the west, land to the east.
        let blue = |pixel: &image::Rgb<u8>| pixel.0[2] > pixel.0[0];
        assert!(!blue(dry.get_pixel(60, 32)));
        map.water = Some(MapRise {
            metres: 700,
            shown: false,
            from: None,
            to: None,
            entry: None,
        });
        let wet = preview(&map, &grid(), &graphics, 64);
        assert!(blue(wet.get_pixel(60, 32)) || wet != dry);
        let (x, y) = preview_place(&map, GeoPoint::new(45.0, 10.0).unwrap());
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
    }
}
