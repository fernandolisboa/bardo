//! The camera of a stream or a lesson (#717, `docs/spec/highlights.md`,
//! *Options*, *Frame*): the small picture of a person that lies over the
//! screen, found by its edges. What is under it changes and what is in it
//! moves, but its four sides stay where they are, so over a few seconds they
//! stand out of the picture as straight lines around a face.

use crate::{Region, RgbFrame};

/// The fewest pictures of a shot its edges are read from.
const FEWEST_PICTURES: u32 = 3;

/// The light, in steps of 255, two pixels beside each other differ by on
/// average for a line to run between them…
const LEAST_STEP: u32 = 9;
/// …and how much more than the pixels some way off on both sides of it.
const STANDS_OUT: f32 = 1.5;
/// In how many of the pictures it has to be there: what moves behind it
/// leaves a line of its own in one or two.
const STAYS: f32 = 0.5;
const BESIDE: usize = 6;

/// The share of a side that has to be seen as a line.
const LEAST_SIDE: f32 = 0.6;
/// The same, of the part of it beside the face, for it to be tried.
const LEAST_TRIED: f32 = 0.5;
/// How many lines are tried for each side, the picture's own edge aside.
const TRIED: usize = 6;
/// How much less of its sides may be seen of a smaller frame for it to be
/// taken for a larger one around it: a camera with a border has two.
const NEARLY: f32 = 0.1;

/// What a camera may be, in shares of the picture and of itself.
const AREA: std::ops::RangeInclusive<f32> = 0.008..=0.35;
const TALLEST: f32 = 0.75;
const WIDEST: f32 = 0.6;
const RATIO: std::ops::RangeInclusive<f32> = 0.55..=2.6;
/// How much of its height the face takes, at least.
const LEAST_FACE: f32 = 0.15;

/// The edges of a shot, added up picture after picture.
#[derive(Debug, Clone, Default)]
pub(crate) struct Edges {
    width: usize,
    height: usize,
    pictures: u32,
    /// How much the light steps from the left of each pixel to its right,
    /// and from above it to below it.
    across: Vec<Step>,
    down: Vec<Step>,
}

/// How the light steps at one pixel, over the pictures.
#[derive(Debug, Clone, Copy, Default)]
struct Step {
    total: u32,
    /// In how many of them it does so by [`LEAST_STEP`].
    times: u32,
}

impl Step {
    fn add(&mut self, before: u8, after: u8) {
        let step = u32::from(before.abs_diff(after));
        self.total += step;
        self.times += u32::from(step >= LEAST_STEP);
    }
}

/// One side of a frame: which way it runs.
#[derive(Clone, Copy, PartialEq)]
enum Runs {
    Down,
    Across,
}

impl Edges {
    pub(crate) fn add(&mut self, frame: &RgbFrame) {
        let (width, height) = (frame.width as usize, frame.height as usize);
        if width < 3 || height < 3 || frame.rgb.len() < width * height * 3 {
            return;
        }
        if (self.width, self.height) != (width, height) {
            *self = Edges {
                width,
                height,
                pictures: 0,
                across: vec![Step::default(); width * height],
                down: vec![Step::default(); width * height],
            };
        }
        let light: Vec<u8> = frame.rgb[..width * height * 3]
            .chunks(3)
            .map(|rgb| {
                let of = |index: usize| u32::from(rgb[index]);
                ((of(0) * 77 + of(1) * 150 + of(2) * 29) >> 8) as u8
            })
            .collect();
        for y in 1..height - 1 {
            let row = y * width;
            for x in 1..width - 1 {
                let at = row + x;
                self.across[at].add(light[at - 1], light[at + 1]);
                self.down[at].add(light[at - width], light[at + width]);
            }
        }
        self.pictures += 1;
    }

    /// Whether a line runs through the pixel `along` its way and `place`
    /// across it.
    fn on_line(&self, runs: Runs, place: usize, along: usize) -> bool {
        let (steps, most) = match runs {
            Runs::Down => (&self.across, self.width),
            Runs::Across => (&self.down, self.height),
        };
        let of = |place: usize| match runs {
            Runs::Down => steps[along * self.width + place],
            Runs::Across => steps[place * self.width + along],
        };
        let here = of(place);
        let beside =
            of(place.saturating_sub(BESIDE)).total + of((place + BESIDE).min(most - 1)).total;
        here.total >= LEAST_STEP * self.pictures
            && here.times as f32 >= self.pictures as f32 * STAYS
            && here.total as f32 >= beside as f32 / 2.0 * STANDS_OUT
    }

    /// The share of `from..to` along which a line runs at `place`, a pixel
    /// to either side counting as on it.
    fn seen(&self, runs: Runs, place: usize, (from, to): (usize, usize)) -> f32 {
        if to <= from {
            return 0.0;
        }
        let (first, last) = (place.saturating_sub(1).max(1), place + 1);
        let on = (from..to)
            .filter(|along| (first..=last).any(|place| self.on_line(runs, place, *along)))
            .count();
        on as f32 / (to - from) as f32
    }

    /// The places from `from` to `to` where a line runs beside the face,
    /// the clearest first, then the picture's own edge, `edge`.
    fn tried(
        &self,
        runs: Runs,
        (from, to): (usize, usize),
        beside: (usize, usize),
        edge: usize,
    ) -> Vec<(usize, bool)> {
        let mut lines: Vec<(usize, f32)> = (from..to)
            .map(|place| (place, self.seen(runs, place, beside)))
            .filter(|(_, seen)| *seen >= LEAST_TRIED)
            .collect();
        lines.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut kept: Vec<(usize, bool)> = Vec::new();
        for (place, _) in lines {
            if kept.len() == TRIED {
                break;
            }
            if kept.iter().all(|(other, _)| other.abs_diff(place) > 3) {
                kept.push((place, true));
            }
        }
        kept.push((edge, false));
        kept
    }

    /// The frame around `face`, if its sides are seen: the camera it is in.
    pub(crate) fn around(&self, face: &Region) -> Option<Region> {
        if self.pictures < FEWEST_PICTURES {
            return None;
        }
        let (wide, high) = (self.width as f32, self.height as f32);
        let within = |share: f32, size: usize| {
            ((share * size as f32).round().max(1.0) as usize).min(size - 2)
        };
        let (left, right) = (
            within(face.x - face.width / 2.0, self.width),
            within(face.x + face.width / 2.0, self.width),
        );
        let (top, bottom) = (
            within(face.y - face.height / 2.0, self.height),
            within(face.y + face.height / 2.0, self.height),
        );
        if right <= left || bottom <= top {
            return None;
        }
        let rows = (top, bottom);
        let columns = (left, right);
        let last = (self.width - 1, self.height - 1);
        let lefts = self.tried(Runs::Down, (2, left), rows, 0);
        let rights = self.tried(Runs::Down, (right, last.0 - 1), rows, last.0);
        let tops = self.tried(Runs::Across, (2, top), columns, 0);
        let bottoms = self.tried(Runs::Across, (bottom, last.1 - 1), columns, last.1);
        let mut found: Vec<(f32, f32, Region)> = Vec::new();
        for (x0, inner_left) in &lefts {
            for (x1, inner_right) in &rights {
                for (y0, inner_top) in &tops {
                    for (y1, inner_bottom) in &bottoms {
                        let inner = [*inner_left, *inner_right, *inner_top, *inner_bottom];
                        // One side alone is a picture split in two.
                        if inner.iter().filter(|inner| **inner).count() < 2 {
                            continue;
                        }
                        let width = (x1 - x0) as f32 / wide;
                        let height = (y1 - y0) as f32 / high;
                        let ratio = (x1 - x0) as f32 / (y1 - y0).max(1) as f32;
                        if !AREA.contains(&(width * height))
                            || height > TALLEST
                            || width > WIDEST
                            || !RATIO.contains(&ratio)
                            || face.height < height * LEAST_FACE
                        {
                            continue;
                        }
                        let (across, down) = ((*x0, *x1), (*y0, *y1));
                        let least = [
                            (inner[0], Runs::Down, *x0, down),
                            (inner[1], Runs::Down, *x1, down),
                            (inner[2], Runs::Across, *y0, across),
                            (inner[3], Runs::Across, *y1, across),
                        ]
                        .into_iter()
                        .filter(|(inner, ..)| *inner)
                        .map(|(_, runs, place, along)| self.seen(runs, place, along))
                        .fold(1.0, f32::min);
                        if least < LEAST_SIDE {
                            continue;
                        }
                        // A pixel or two in from its inner sides, where its
                        // own picture is for sure.
                        let by = |inner: bool| if inner { 2.0 } else { 0.0 };
                        let (x0, x1) = (
                            (*x0 as f32 + by(inner[0])) / wide,
                            (*x1 as f32 + 1.0 - by(inner[1])) / wide,
                        );
                        let (y0, y1) = (
                            (*y0 as f32 + by(inner[2])) / high,
                            (*y1 as f32 + 1.0 - by(inner[3])) / high,
                        );
                        found.push((
                            least,
                            width * height,
                            Region {
                                x: (x0 + x1) / 2.0,
                                y: (y0 + y1) / 2.0,
                                width: x1 - x0,
                                height: y1 - y0,
                            },
                        ));
                    }
                }
            }
        }
        let best = found.iter().map(|(least, ..)| *least).fold(0.0, f32::max);
        found
            .into_iter()
            .filter(|(least, ..)| *least >= best - NEARLY)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(.., region)| region)
    }
}

/// Whether `inner` lies in `outer`, but for a little.
pub(crate) fn lies_in(inner: &Region, outer: &Region) -> bool {
    (inner.x - outer.x).abs() + inner.width / 2.0 <= outer.width * 0.55
        && (inner.y - outer.y).abs() + inner.height / 2.0 <= outer.height * 0.6
}

/// The cameras of a piece's shots, each found in its shot alone and as long
/// as given, made to agree: one that stays in its place while what is behind
/// it changes is the same all along, and is there too in a shot too short,
/// or too dark, for it to be found. `faces` are those of each shot.
pub(crate) fn agreed(
    found: &[(Option<Region>, f32)],
    faces: &[Vec<Region>],
) -> Vec<Option<Region>> {
    const SAME: f32 = 0.7;
    let whole: f32 = found.iter().map(|(_, length)| length).sum();
    // The places a camera was found in, each with how long it was there.
    let mut places: Vec<(Region, f32, f32)> = Vec::new();
    for (camera, length) in found {
        let Some(camera) = camera else { continue };
        match (places.iter_mut()).find(|(place, ..)| place.overlap(camera) > SAME) {
            Some((place, longest, total)) => {
                if length > longest {
                    (*place, *longest) = (*camera, *length);
                }
                *total += length;
            }
            None => places.push((*camera, *length, *length)),
        }
    }
    let main = places.iter().max_by(|a, b| a.2.total_cmp(&b.2)).copied();
    found
        .iter()
        .zip(faces)
        .map(|((camera, _), faces)| match camera {
            Some(camera) => places
                .iter()
                .map(|(place, ..)| *place)
                .find(|place| place.overlap(camera) > SAME)
                .or(Some(*camera)),
            None => {
                let in_it = |place: &Region| faces.iter().any(|face| lies_in(face, place));
                if let Some((place, ..)) = places.iter().find(|(place, ..)| in_it(place)) {
                    return Some(*place);
                }
                // Nobody seen in it: still there, unless somebody is seen
                // large, in a picture of their own.
                main.filter(|(place, _, total)| {
                    *total * 2.0 >= whole
                        && faces.iter().all(|face| face.height < place.height * 0.9)
                })
                .map(|(place, ..)| place)
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A stream: a screen of moving stripes and noise with a camera at
    /// `camera` (left, top, width, height) in pixels of 640 × 360, in it a
    /// plain room and a person's head and shoulders that sway.
    pub(crate) fn stream(step: u32, camera: Option<(u32, u32, u32, u32)>) -> RgbFrame {
        let (width, height) = (640_u32, 360_u32);
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        let mut noise = 0x1234_5678_u32.wrapping_mul(step + 1);
        for y in 0..height {
            for x in 0..width {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let grain = (noise >> 28) as i32 - 8;
                let game = {
                    let stripe = ((x + step * 23) / 37 + (y + step * 11) / 29) % 5;
                    40 + stripe as i32 * 40
                };
                let light = match camera {
                    Some((left, top, wide, high))
                        if (left..left + wide).contains(&x) && (top..top + high).contains(&y) =>
                    {
                        let sway = ((step as f32 * 0.7).sin() * 3.0) as i32;
                        let across = x as i32 - (left + wide / 2) as i32 - sway;
                        let down = y as i32 - (top + high * 2 / 5) as i32;
                        let head = across * across * 2 + down * down < (high * high / 14) as i32;
                        let body = down > (high / 4) as i32 && across.abs() < (wide / 4) as i32;
                        match (head, body) {
                            (true, _) => 190,
                            (_, true) => 60,
                            _ => 120,
                        }
                    }
                    _ => game,
                };
                let light = (light + grain).clamp(0, 255) as u8;
                rgb.extend([light; 3]);
            }
        }
        RgbFrame { width, height, rgb }
    }

    /// The face of the person in the camera at `camera`.
    pub(crate) fn face_in((left, top, wide, high): (u32, u32, u32, u32)) -> Region {
        Region {
            x: (left + wide / 2) as f32 / 640.0,
            y: (top + high * 2 / 5) as f32 / 360.0,
            width: high as f32 * 0.35 / 640.0,
            height: high as f32 * 0.45 / 360.0,
        }
    }

    fn edges(camera: Option<(u32, u32, u32, u32)>) -> Edges {
        let mut edges = Edges::default();
        for step in 0..8 {
            edges.add(&stream(step, camera));
        }
        edges
    }

    #[test]
    fn a_camera_is_found_by_its_sides_wherever_it_lies() {
        for camera in [
            (16, 200, 192, 108),
            (440, 12, 160, 120),
            // In the corner: two of its sides are the picture's.
            (448, 252, 192, 108),
            (240, 130, 100, 150),
        ] {
            let found = edges(Some(camera)).around(&face_in(camera)).expect("found");
            let (left, top, wide, high) = camera;
            let sides = [
                (found.x - found.width / 2.0) * 640.0 - left as f32,
                (left + wide) as f32 - (found.x + found.width / 2.0) * 640.0,
                (found.y - found.height / 2.0) * 360.0 - top as f32,
                (top + high) as f32 - (found.y + found.height / 2.0) * 360.0,
            ];
            // Within it, and close to its sides.
            assert!(
                sides.iter().all(|by| (-0.6..=4.5).contains(by)),
                "{camera:?} {sides:?}"
            );
        }
    }

    #[test]
    fn a_person_in_the_picture_itself_has_no_camera_around() {
        let person = (100, 60, 300, 260);
        assert_eq!(edges(None).around(&face_in(person)), None);
        // Nor is one told from a picture or two.
        let camera = (16, 200, 192, 108);
        let mut few = Edges::default();
        few.add(&stream(0, Some(camera)));
        assert_eq!(few.around(&face_in(camera)), None);
    }

    #[test]
    fn a_camera_stays_the_same_while_what_is_behind_it_changes() {
        let region = |x: f32, height: f32| Region {
            x,
            y: 0.8,
            width: 0.3,
            height,
        };
        let face = |x: f32, height: f32| Region {
            x,
            y: 0.78,
            width: 0.06,
            height,
        };
        let (camera, nearly) = (region(0.15, 0.3), region(0.151, 0.301));
        let found = [
            (Some(camera), 9.0),
            (Some(nearly), 4.0),
            // Too short; nobody seen; somebody large.
            (None, 1.0),
            (None, 2.0),
            (None, 2.0),
        ];
        let faces = [
            vec![face(0.15, 0.12)],
            vec![face(0.15, 0.12)],
            vec![face(0.15, 0.12)],
            vec![],
            vec![face(0.5, 0.5)],
        ];
        let same = Some(camera);
        assert_eq!(agreed(&found, &faces), [same, same, same, same, None]);
        // Found for a moment only, it is not put where nobody is seen in it.
        let found = [(Some(camera), 1.0), (None, 9.0)];
        let faces = [vec![face(0.15, 0.12)], vec![]];
        assert_eq!(agreed(&found, &faces), [same, None]);
    }
}
