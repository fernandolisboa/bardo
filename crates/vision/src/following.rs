//! Every face of a video, each with a track of its own (#710). The take
//! analysis follows one performer and has a person mask to find a small
//! face around; an interview has several people, often small and far apart,
//! so here the detector also looks at parts of the picture, now and then,
//! and between those looks each face is followed by its own landmarks.

use std::time::Duration;

use bardo_domain::{FaceFollower, Region, RgbFrame, SeenFace, VisionError};

use crate::face::{FaceNets, Rect, rect_of, region_of};

/// How often new faces are looked for.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// Two boxes that cover this share of their union are one face.
const SAME_FACE: f32 = 0.25;

/// The mesh points the mouth is read from: the inside of the upper and the
/// lower lip, and the face from the forehead to the chin.
const UPPER_LIP: usize = 13;
const LOWER_LIP: usize = 14;
const FOREHEAD: usize = 10;
const CHIN: usize = 152;

struct Track {
    number: u32,
    /// Where the next picture is looked at, while the face is in sight.
    next: Option<Rect>,
    /// Where it was seen last.
    region: Region,
}

pub(crate) struct OnnxFaceFollower {
    nets: FaceNets,
    /// The faces of the shot, those lost from sight too: one who turns away
    /// and back is the same person where they were.
    tracks: Vec<Track>,
    numbered: u32,
    looked: Option<Duration>,
}

impl OnnxFaceFollower {
    pub(crate) fn new(nets: FaceNets) -> OnnxFaceFollower {
        OnnxFaceFollower {
            nets,
            tracks: Vec::new(),
            numbered: 0,
            looked: None,
        }
    }

    /// The face in `rect`, where it is one: what is seen of it, but for its
    /// number, and where to look for it in the next picture.
    fn read(
        &mut self,
        frame: &RgbFrame,
        rect: &Rect,
    ) -> Result<Option<(SeenFace, Rect)>, VisionError> {
        let Some(mesh) = self.nets.landmarks_in(frame, rect)? else {
            return Ok(None);
        };
        let region = bounds(&mesh.landmarks);
        let inside = |middle: f32| (0.0..=1.0).contains(&middle);
        if !inside(region.x) || !inside(region.y) || region.height < 0.01 {
            return Ok(None);
        }
        let size = (frame.width as f32, frame.height as f32);
        let face = SeenFace {
            track: 0,
            region,
            mouth: mouth(&mesh.landmarks, size),
        };
        let next = FaceNets::rect_from_landmarks(&mesh.landmarks, frame.width, frame.height);
        Ok(Some((face, next)))
    }
}

impl FaceFollower for OnnxFaceFollower {
    fn follow(&mut self, frame: &RgbFrame, at: Duration) -> Result<Vec<SeenFace>, VisionError> {
        let mut seen: Vec<SeenFace> = Vec::new();
        let mut lost = false;
        for index in 0..self.tracks.len() {
            let Some(rect) = self.tracks[index].next.take() else {
                continue;
            };
            let read = self.read(frame, &rect)?;
            // Two tracks that end on one face: the older keeps it.
            let read = read.filter(|(face, _)| !is_among(&face.region, &seen));
            match read {
                Some((face, next)) => {
                    let track = &mut self.tracks[index];
                    track.next = Some(next);
                    track.region = face.region;
                    seen.push(SeenFace {
                        track: track.number,
                        ..face
                    });
                }
                None => lost = true,
            }
        }
        let due = self
            .looked
            .is_none_or(|looked| at.saturating_sub(looked) >= LOOK_EVERY);
        if !due && !lost {
            return Ok(seen);
        }
        self.looked = Some(at);
        let mut found = Vec::new();
        for part in parts(frame.width, frame.height) {
            found.extend(self.nets.detect_rect(frame, &rect_of(&part))?);
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        for detection in found {
            if is_among(&region_of(&detection), &seen) {
                continue;
            }
            let rect = FaceNets::rect_from_detection(&detection, frame.width, frame.height);
            let Some((face, next)) = self.read(frame, &rect)? else {
                continue;
            };
            if is_among(&face.region, &seen) {
                continue;
            }
            let back = self
                .tracks
                .iter()
                .position(|track| track.next.is_none() && is_near(&track.region, &face.region));
            let index = back.unwrap_or_else(|| {
                self.numbered += 1;
                self.tracks.push(Track {
                    number: self.numbered,
                    next: None,
                    region: face.region,
                });
                self.tracks.len() - 1
            });
            let track = &mut self.tracks[index];
            track.next = Some(next);
            track.region = face.region;
            seen.push(SeenFace {
                track: track.number,
                ..face
            });
        }
        Ok(seen)
    }

    fn new_shot(&mut self) {
        self.tracks.clear();
        self.looked = None;
    }
}

fn is_among(region: &Region, seen: &[SeenFace]) -> bool {
    seen.iter()
        .any(|face| face.region.overlap(region) > SAME_FACE)
}

/// Whether a face now at `now` may be the one last seen at `last`: less
/// than a face away, and about as large.
fn is_near(last: &Region, now: &Region) -> bool {
    let ratio = now.height / last.height.max(f32::EPSILON);
    (now.x - last.x).abs() < last.width
        && (now.y - last.y).abs() < last.height
        && (0.6..1.7).contains(&ratio)
}

/// Where the detector looks, since it only finds a face that is a good part
/// of what it is shown: the whole picture, squares as tall as it (or as
/// wide, if it is taller), and smaller squares for people far away.
fn parts(width: u32, height: u32) -> Vec<Region> {
    let mut parts = vec![Region {
        x: 0.5,
        y: 0.5,
        width: 1.0,
        height: 1.0,
    }];
    let (w, h) = (width as f32, height as f32);
    let short = w.min(h);
    for share in [1.0, 0.55] {
        let side = short * share;
        // Overlapping by a third, so that no face is cut by them all.
        let along = |length: f32| -> Vec<f32> {
            let count = ((length - side) / (side * 0.67)).ceil().max(0.0) as usize + 1;
            (0..count)
                .map(|index| {
                    let way = if count > 1 {
                        index as f32 / (count - 1) as f32
                    } else {
                        0.5
                    };
                    (side / 2.0 + (length - side) * way) / length
                })
                .collect()
        };
        for y in along(h) {
            for x in along(w) {
                parts.push(Region {
                    x,
                    y,
                    width: side / w,
                    height: side / h,
                });
            }
        }
    }
    parts
}

fn bounds(points: &[[f32; 3]]) -> Region {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y, _] in points {
        x0 = x0.min(*x);
        x1 = x1.max(*x);
        y0 = y0.min(*y);
        y1 = y1.max(*y);
    }
    Region {
        x: (x0 + x1) / 2.0,
        y: (y0 + y1) / 2.0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// How far apart the lips are, in heights of the face.
fn mouth(points: &[[f32; 3]], (width, height): (f32, f32)) -> f32 {
    let apart = |a: usize, b: usize| {
        let (a, b) = (points[a], points[b]);
        ((a[0] - b[0]) * width).hypot((a[1] - b[1]) * height)
    };
    let face = apart(FOREHEAD, CHIN);
    if face > 0.0 {
        apart(UPPER_LIP, LOWER_LIP) / face
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_detector_looks_everywhere_at_both_sizes() {
        for (width, height) in [(1_280, 720), (720, 1_280), (640, 640)] {
            let parts = parts(width, height);
            assert!(parts.len() < 25, "{}", parts.len());
            // A small face anywhere is whole in one of the smaller squares.
            let face = 0.1 * width.min(height) as f32;
            for step in 0..=20 {
                for down in 0..=20 {
                    let x =
                        (face / 2.0 + (width as f32 - face) * step as f32 / 20.0) / width as f32;
                    let y =
                        (face / 2.0 + (height as f32 - face) * down as f32 / 20.0) / height as f32;
                    let holds = |part: &Region| {
                        (part.x - x).abs() * width as f32 + face / 2.0
                            <= part.width * width as f32 / 2.0 + 0.5
                            && (part.y - y).abs() * height as f32 + face / 2.0
                                <= part.height * height as f32 / 2.0 + 0.5
                            && part.width * width as f32 <= 0.6 * width.min(height) as f32
                    };
                    assert!(parts.iter().any(holds), "{width}x{height}: {x} {y}");
                }
            }
        }
    }

    #[test]
    fn someone_who_comes_back_near_where_they_were_is_the_same() {
        let at = |x: f32, height: f32| Region {
            x,
            y: 0.4,
            width: 0.1,
            height,
        };
        assert!(is_near(&at(0.3, 0.2), &at(0.35, 0.22)));
        assert!(!is_near(&at(0.3, 0.2), &at(0.5, 0.2)), "another seat");
        assert!(!is_near(&at(0.3, 0.2), &at(0.3, 0.5)), "much nearer");
    }
}
