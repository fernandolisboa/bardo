//! The ground of a relief map from elevation tiles: which tiles hold it,
//! each read as nothing but the picture it should be, and all of them made
//! into one plain grid of heights around the map's centre.

use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;

use bardo_domain::{GeoPoint, GroundArea, GroundGrid};

/// The points along a side of a ground.
const SIDE: usize = 1_100;
/// The most tiles a ground is made from.
pub const MOST_TILES: usize = 40;
/// The most bytes of a tile: a picture of 256 × 256 with no compression at
/// all.
pub const MOST_TILE_BYTES: usize = 256 * 256 * 3 + 4_096;
/// The finest tiles there are for the whole Earth.
const FINEST: u32 = 14;
const TILE: usize = 256;
/// Where a square map of the world ends.
const LAST_LATITUDE: f64 = 85.051_128_779_806_59;
/// How high the Caspian Sea stands.
const CASPIAN: f32 = -28.0;

/// One picture of heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tile {
    pub zoom: u32,
    pub x: u32,
    pub y: u32,
}

impl Tile {
    /// Its path on the service.
    pub fn path(self) -> String {
        format!("terrarium/{}/{}/{}.png", self.zoom, self.x, self.y)
    }
}

/// The heights of a tile, in metres, row by row from the north west.
#[derive(Debug, Clone, PartialEq)]
pub struct TileHeights(Vec<f32>);

/// Bytes that are no tile of heights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("it is not a picture of heights of 256 by 256")]
pub struct NotATile;

impl TileHeights {
    /// Reads a tile: a PNG of exactly 256 × 256 with 8 bits of red, green
    /// and blue. Anything else is refused before its pixels are read.
    pub fn read(bytes: &[u8]) -> Result<Self, NotATile> {
        use image::ImageDecoder as _;
        if bytes.len() > MOST_TILE_BYTES {
            return Err(NotATile);
        }
        let png = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes))
            .map_err(|_| NotATile)?;
        if png.dimensions() != (TILE as u32, TILE as u32)
            || png.color_type() != image::ColorType::Rgb8
            || png.original_color_type() != image::ExtendedColorType::Rgb8
        {
            return Err(NotATile);
        }
        let mut pixels = vec![0; TILE * TILE * 3];
        png.read_image(&mut pixels).map_err(|_| NotATile)?;
        let heights = pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|pixel| {
                let height =
                    f32::from(pixel[0]) * 256.0 + f32::from(pixel[1]) + f32::from(pixel[2]) / 256.0
                        - 32_768.0;
                // A hole in a survey, as some mark it, is no depth.
                if (-12_000.0..=9_500.0).contains(&height) {
                    height
                } else {
                    0.0
                }
            })
            .collect();
        Ok(Self(heights))
    }
}

/// The tiles a ground is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TilePlan {
    area: GroundArea,
    zoom: u32,
    /// In the world's pixels, counted on past the line where the days
    /// change.
    from: (i64, i64),
    to: (i64, i64),
}

/// Where a point is in the world's pixels at `zoom`, near `centre`.
fn pixel(zoom: u32, centre: f64, (latitude, longitude): (f64, f64)) -> (f64, f64) {
    let world = (TILE as f64) * f64::from(1_u32 << zoom);
    let turn = (longitude - centre + 180.0).rem_euclid(360.0) - 180.0;
    let latitude = latitude.clamp(-LAST_LATITUDE, LAST_LATITUDE).to_radians();
    let y = (1.0 - (latitude.tan() + 1.0 / latitude.cos()).ln() / std::f64::consts::PI) / 2.0;
    (
        (centre + turn + 180.0) / 360.0 * world - 0.5,
        (y * world - 0.5).clamp(0.0, world - 1.0),
    )
}

/// Every point of a square lattice of `side`, east and north of the centre.
fn lattice(area: GroundArea, side: usize) -> impl Iterator<Item = (f64, f64)> {
    let length = area.side_km();
    let step = length / (side - 1) as f64;
    (0..side * side).map(move |at| {
        (
            (at % side) as f64 * step - length / 2.0,
            length / 2.0 - (at / side) as f64 * step,
        )
    })
}

impl TilePlan {
    /// The finest tiles that hold `area` without being too many.
    pub fn of(area: GroundArea) -> Self {
        let at_zoom = |zoom: u32| {
            let centre = area.centre;
            let places = lattice(area, 65).map(|(east, north)| {
                pixel(zoom, centre.longitude(), centre.from_here(east, north))
            });
            let edges = places.fold(
                ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)),
                |(low, high), (x, y)| {
                    ((low.0.min(x), low.1.min(y)), (high.0.max(x), high.1.max(y)))
                },
            );
            let tile = TILE as i64;
            let last = i64::from(1_u32 << zoom) - 1;
            let whole = |at: f64, more: i64| (at.floor() as i64 + more).div_euclid(tile);
            Self {
                area,
                zoom,
                from: (whole(edges.0.0, -1), whole(edges.0.1, -1).clamp(0, last)),
                to: (whole(edges.1.0, 2), whole(edges.1.1, 2).clamp(0, last)),
            }
        };
        (0..=FINEST)
            .rev()
            .map(at_zoom)
            .find(|plan| plan.tiles().len() <= MOST_TILES)
            .expect("the whole Earth is one tile")
    }

    /// Each tile once.
    pub fn tiles(&self) -> Vec<Tile> {
        let mut tiles = Vec::new();
        for y in self.from.1..=self.to.1 {
            for x in self.from.0..=self.to.0 {
                let tile = self.tile(x, y);
                if !tiles.contains(&tile) {
                    tiles.push(tile);
                }
                if tiles.len() > MOST_TILES {
                    return tiles;
                }
            }
        }
        tiles
    }

    fn tile(&self, x: i64, y: i64) -> Tile {
        let across = i64::from(1_u32 << self.zoom);
        Tile {
            zoom: self.zoom,
            x: x.rem_euclid(across) as u32,
            y: y as u32,
        }
    }

    /// The ground, once every tile was read; `None` with one missing.
    pub fn ground(&self, tiles: &HashMap<Tile, TileHeights>) -> Option<GroundGrid> {
        self.ground_of(tiles, SIDE)
    }

    fn ground_of(&self, tiles: &HashMap<Tile, TileHeights>, side: usize) -> Option<GroundGrid> {
        let size = TILE as i64;
        let last_row = size * i64::from(1_u32 << self.zoom) - 1;
        let height = |x: i64, y: i64| -> Option<f64> {
            let y = y.min(last_row);
            let tile = tiles.get(&self.tile(x.div_euclid(size), y.div_euclid(size)))?;
            let at = y.rem_euclid(size) * size + x.rem_euclid(size);
            Some(f64::from(tile.0[at as usize]))
        };
        let centre = self.area.centre;
        let places: Vec<(f64, f64)> = lattice(self.area, side)
            .map(|(east, north)| centre.from_here(east, north))
            .collect();
        let heights = places
            .iter()
            .map(|place| {
                let (x, y) = pixel(self.zoom, centre.longitude(), *place);
                let (left, top) = (x.floor() as i64, y.floor() as i64);
                let (right, below) = (x - x.floor(), y - y.floor());
                let upper = height(left, top)? * (1.0 - right) + height(left + 1, top)? * right;
                let lower =
                    height(left, top + 1)? * (1.0 - right) + height(left + 1, top + 1)? * right;
                Some((upper * (1.0 - below) + lower * below) as f32)
            })
            .collect::<Option<Vec<f32>>>()?;
        let heights = without_spikes(side, heights, self.area.side_km() * 1_000.0);
        let (sea, level) = sea_of(side, &heights, &places);
        GroundGrid::new(side, heights, sea, level)
    }
}

/// The heights with no needle nor pit that no mountain has: a survey holds
/// some, where a radar saw a ship or a cloud. One is a point that stands out
/// from the middle one of those around it by more than any wall of rock.
fn without_spikes(side: usize, heights: Vec<f32>, length: f64) -> Vec<f32> {
    const REACH: usize = 3;
    if side <= REACH * 2 {
        return heights;
    }
    let apart = (length / (side - 1) as f64) as f32;
    let most = 1.6 * apart * REACH as f32 + 40.0;
    let mut kept = heights.clone();
    for y in 0..side {
        for x in 0..side {
            let at = y * side + x;
            let (left, right) = (x.saturating_sub(REACH), (x + REACH).min(side - 1));
            let (above, below) = (y.saturating_sub(REACH), (y + REACH).min(side - 1));
            let corners = [(left, y), (right, y), (x, above), (x, below)];
            let mean = corners
                .iter()
                .map(|(x, y)| heights[y * side + x] / 4.0)
                .sum::<f32>();
            if (heights[at] - mean).abs() < most / 2.0 {
                continue;
            }
            let mut near: Vec<f32> = (above..=below)
                .flat_map(|y| heights[y * side + left..=y * side + right].iter().copied())
                .collect();
            let middle = near.len() / 2;
            let (_, middle, _) = near.select_nth_unstable_by(middle, f32::total_cmp);
            if (heights[at] - *middle).abs() > most {
                kept[at] = *middle;
            }
        }
    }
    kept
}

/// Where the sea is, coarsely: a picture of the world of 0.05° a pixel, one
/// where there is sea. Made from Natural Earth (public domain).
struct SeaMask(image::GrayImage);

impl SeaMask {
    fn get() -> &'static SeaMask {
        static MASK: OnceLock<SeaMask> = OnceLock::new();
        MASK.get_or_init(|| {
            let mask = image::load_from_memory_with_format(
                include_bytes!("sea.png"),
                image::ImageFormat::Png,
            );
            SeaMask(mask.expect("Bardo's own picture").to_luma8())
        })
    }

    /// Whether there is no sea at a place nor close to it. Between the
    /// pixels it is worked out, so that no coast follows their corners.
    fn is_inland(&self, (latitude, longitude): (f64, f64)) -> bool {
        let (width, height) = (i64::from(self.0.width()), i64::from(self.0.height()));
        let x = (longitude + 180.0) / 360.0 * width as f64 - 0.5;
        let y = (90.0 - latitude) / 180.0 * height as f64 - 0.5;
        let (left, top) = (x.floor() as i64, y.floor() as i64);
        let near = (-1..=2).flat_map(|down| (-1..=2).map(move |across| (across, down)));
        let sea: f64 = near
            .map(|(across, down)| {
                let (column, row) = (left + across, top + down);
                let pixel = self.0.get_pixel(
                    column.rem_euclid(width) as u32,
                    row.clamp(0, height - 1) as u32,
                );
                let far = (column as f64 - x).hypot(row as f64 - y);
                f64::from(pixel.0[0]) / 255.0 * (1.0 - far / 1.8).max(0.0)
            })
            .sum();
        sea < 0.15
    }
}

fn is_by_the_caspian((latitude, longitude): (f64, f64)) -> bool {
    (36.0..=48.0).contains(&latitude) && (46.0..=55.5).contains(&longitude)
}

/// Which points the sea stands on, and how high it stands: what lies at or
/// under its level and is joined to it. Land under the level of the sea with
/// no way to it, a dyke's or the Dead Sea's, stays dry.
fn sea_of(side: usize, heights: &[f32], places: &[(f64, f64)]) -> (Vec<bool>, f32) {
    let mask = SeaMask::get();
    let level = |place: (f64, f64)| match is_by_the_caspian(place) {
        true => CASPIAN,
        false => 0.0,
    };
    let inland: Vec<bool> = places.iter().map(|place| mask.is_inland(*place)).collect();
    // Perfectly flat at the sea's own level: water, as surveys mark it, in a
    // bay too small for the coarse picture.
    let is_a_surface = |at: usize| {
        let near = [
            at.saturating_sub(1),
            (at + 1).min(heights.len() - 1),
            at.saturating_sub(side),
            (at + side).min(heights.len() - 1),
        ];
        heights[at].abs() < 0.01 && near.iter().all(|near| heights[*near].abs() < 0.01)
    };
    // Shallow ground inland is a polder, not an arm of the sea.
    let low: Vec<bool> = (0..heights.len())
        .map(|at| {
            let under = heights[at] - level(places[at]);
            under <= 0.0 && (!inland[at] || under <= -12.0 || is_a_surface(at))
        })
        .collect();
    let mut sea: Vec<bool> = (0..low.len()).map(|at| low[at] && !inland[at]).collect();
    let mut reached: VecDeque<usize> = (0..sea.len()).filter(|at| sea[*at]).collect();
    while let Some(at) = reached.pop_front() {
        let (x, y) = (at % side, at / side);
        let next = [
            (x > 0).then(|| at - 1),
            (x + 1 < side).then(|| at + 1),
            (y > 0).then(|| at - side),
            (y + 1 < side).then(|| at + side),
        ];
        for next in next.into_iter().flatten() {
            if low[next] && !sea[next] {
                sea[next] = true;
                reached.push_back(next);
            }
        }
    }
    let (all, caspian) = places
        .iter()
        .zip(&sea)
        .filter(|(_, sea)| **sea)
        .fold((0, 0), |(all, caspian), (place, _)| {
            (all + 1, caspian + usize::from(is_by_the_caspian(*place)))
        });
    let level = if caspian * 2 > all { CASPIAN } else { 0.0 };
    (sea, level)
}

/// A centre's own check, for the form: whether it is at sea.
pub fn is_at_sea(point: GeoPoint) -> bool {
    !SeaMask::get().is_inland((point.latitude(), point.longitude()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(latitude: f64, longitude: f64, width_km: u32) -> GroundArea {
        GroundArea {
            centre: GeoPoint::new(latitude, longitude).unwrap(),
            width_km,
        }
    }

    /// A tile whose heights are `of` its pixels in the world.
    fn tile(tile: Tile, of: &dyn Fn(f64, f64) -> f64) -> Vec<u8> {
        let world = (TILE as f64) * f64::from(1_u32 << tile.zoom);
        let picture = image::RgbImage::from_fn(TILE as u32, TILE as u32, |x, y| {
            let x = (f64::from(tile.x) * TILE as f64 + f64::from(x) + 0.5) / world;
            let y = (f64::from(tile.y) * TILE as f64 + f64::from(y) + 0.5) / world;
            let longitude = x * 360.0 - 180.0;
            let latitude = (std::f64::consts::PI * (1.0 - 2.0 * y))
                .sinh()
                .atan()
                .to_degrees();
            let whole = ((of(latitude, longitude) + 32_768.0) * 256.0) as u32;
            image::Rgb([(whole >> 16) as u8, (whole >> 8) as u8, whole as u8])
        });
        let mut bytes = Vec::new();
        picture
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    fn ground(area: GroundArea, of: &dyn Fn(f64, f64) -> f64) -> GroundGrid {
        let plan = TilePlan::of(area);
        let tiles = plan
            .tiles()
            .into_iter()
            .map(|at| (at, TileHeights::read(&tile(at, of)).unwrap()))
            .collect();
        plan.ground_of(&tiles, 61).unwrap()
    }

    #[test]
    fn every_place_is_held_by_few_tiles() {
        for (latitude, longitude, width) in [
            (36.1, -112.1, 60),
            (36.1, -112.1, 5),
            (-23.5, -46.6, 1_500),
            (0.0, 180.0, 300),
            (80.0, 20.0, 1_500),
            (-80.0, -179.9, 5),
        ] {
            let plan = TilePlan::of(area(latitude, longitude, width));
            let tiles = plan.tiles();
            assert!((1..=MOST_TILES).contains(&tiles.len()));
            let across = 1 << plan.zoom;
            assert!(tiles.iter().all(|tile| tile.x < across && tile.y < across));
            // Fine enough that a point of the ground is not a blot.
            if width == 60 {
                assert!(plan.zoom >= 10, "{}", plan.zoom);
            }
        }
    }

    #[test]
    fn heights_land_where_they_are() {
        // A slope to the east across the line where the days change.
        let turn = |longitude: f64| (longitude + 360.0).rem_euclid(360.0) - 180.0;
        let grid = ground(area(40.0, 180.0, 200), &|_, longitude| {
            2_000.0 + turn(longitude) * 100.0
        });
        let middle = grid.surface(0.5, 0.5);
        assert!((middle - 2_000.0).abs() < 2.0, "{middle}");
        assert!(grid.surface(0.9, 0.5) > middle + 100.0);
        assert!(grid.surface(0.1, 0.5) < middle - 100.0);
        // And north is up.
        let grid = ground(area(40.0, 10.0, 200), &|latitude, _| latitude * 50.0);
        assert!(grid.surface(0.5, 0.0) > grid.surface(0.5, 1.0));
    }

    #[test]
    fn a_needle_no_mountain_has_is_taken_away() {
        let side = 40;
        let mut heights: Vec<f32> = (0..side * side)
            .map(|at| (at % side) as f32 * 90.0)
            .collect();
        let slope = heights.clone();
        heights[20 * side + 20] = 6_000.0;
        heights[20 * side + 21] = -900.0;
        let kept = without_spikes(side, heights, 3_900.0);
        assert!((kept[20 * side + 20] - slope[20 * side + 20]).abs() < 300.0);
        assert!((kept[20 * side + 21] - slope[20 * side + 21]).abs() < 300.0);
        assert_eq!(kept[..side * 19], slope[..side * 19]);
    }

    #[test]
    fn the_sea_is_what_is_joined_to_it() {
        // The Dead Sea lies far under the level of the sea, and is dry.
        let grid = ground(area(31.5, 35.45, 40), &|_, _| -430.0);
        assert!(grid.sea().iter().all(|sea| !sea));
        // Off Rio, everything at or under it is sea.
        let grid = ground(area(-23.2, -43.2, 60), &|latitude, _| {
            if latitude > -23.0 { 200.0 } else { -40.0 }
        });
        assert!(grid.sea()[60 * 61 + 30] && !grid.sea()[30]);
        assert_eq!(grid.range(), (0.0, 200.0));
        // The Caspian stands lower.
        let grid = ground(area(42.0, 50.5, 100), &|_, _| -300.0);
        assert_eq!((grid.level(), grid.range().0), (-28.0, -28.0));
    }

    #[test]
    fn what_is_no_tile_is_refused() {
        let good = tile(
            Tile {
                zoom: 3,
                x: 2,
                y: 2,
            },
            &|_, _| 100.0,
        );
        let read = TileHeights::read(&good).unwrap();
        assert!(read.0.iter().all(|height| *height == 100.0));
        let encoded = |picture: image::DynamicImage, format| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut bytes, format).unwrap();
            bytes.into_inner()
        };
        use image::{DynamicImage, ImageFormat};
        for bad in [
            Vec::new(),
            b"<html>404</html>".to_vec(),
            good[..good.len() / 2].to_vec(),
            vec![0; MOST_TILE_BYTES + 1],
            encoded(DynamicImage::new_rgb8(512, 512), ImageFormat::Png),
            encoded(DynamicImage::new_rgba8(256, 256), ImageFormat::Png),
            encoded(DynamicImage::new_rgb16(256, 256), ImageFormat::Png),
            encoded(DynamicImage::new_luma8(256, 256), ImageFormat::Png),
            encoded(DynamicImage::new_rgb8(256, 256), ImageFormat::Jpeg),
        ] {
            assert_eq!(TileHeights::read(&bad), Err(NotATile));
        }
        // A tile that did not come leaves no ground.
        let plan = TilePlan::of(area(36.1, -112.1, 60));
        assert_eq!(plan.ground_of(&HashMap::new(), 61), None);
    }
}
