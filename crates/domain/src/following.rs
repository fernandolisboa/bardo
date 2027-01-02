//! Following who speaks (#710, `docs/spec/highlights.md`, *Options*,
//! *Frame*): where the faces of a highlight's piece are, which of them
//! speaks, and the window a vertical frame takes of each shot.
//!
//! The faces are looked for on the computer, once, when the piece is cut
//! ([`FaceFollower`], [`FacesSeen`]); what was found is kept with the piece
//! ([`PieceFaces`]). The windows are worked out from it every time a frame
//! is drawn, together with what the user picked per shot ([`ShotWindow`]),
//! so one analysis serves every frame shape.
//!
//! A shot here is a stretch with one window: a shot of the picture, or a
//! part of one where the word passes to another person for long enough.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::camera::{Edges, agreed};
use crate::layouts::TwoWindows;

use crate::{
    CropPosition, FrameShape, HighlightPieceId, PictureSize, ReadWord, Region, RgbFrame,
    SourceRange, VisionError, crop_window,
};

/// How many pictures a second faces are looked for in: enough to see a
/// mouth open and close between syllables.
pub const FOLLOWING_FPS: u32 = 12;

/// The longest side of those pictures, in pixels.
pub const FOLLOWING_SIDE: u32 = 1_280;

/// How often the sides of a camera are looked for in a shot (#717): they
/// stay, and what is around them has moved by then.
const EDGES_EVERY: Duration = Duration::from_millis(500);

/// How often a face's place is kept.
const POINT_EVERY: Duration = Duration::from_millis(250);

/// Someone who speaks for less than this inside another's turn does not
/// take the window: a "yes" is no reason to cut.
const SHORTEST_TURN: Duration = Duration::from_millis(1_800);

/// Where nobody knows who says each word, the words are taken in stretches
/// of at most this, broken where the voice pauses.
const LONGEST_PHRASE: Duration = Duration::from_millis(2_500);
const PHRASE_PAUSE: Duration = Duration::from_millis(450);

/// The faces kept of one shot, the most present first.
const MOST_FACES: usize = 6;

/// A face seen in less of a shot than this share is a passer-by, or a
/// mistake of the detector.
const LEAST_PRESENCE: f32 = 0.25;

/// A mouth that opens and closes less than this (in heights of its face,
/// per second) is not speaking.
const LEAST_MOVEMENT: f32 = 0.06;

/// How much more another mouth has to move for a phrase to pass to it.
const CLEARLY_MORE: f32 = 1.35;

/// The share of the window a face may wander in before the window follows
/// it: under it the window stands still.
const STILL_SHARE: f32 = 0.22;

/// How far from the middle of the window a face that moves about may get,
/// as a share of the window.
const LOOSE_SHARE: f32 = 0.10;

/// How gently a gliding window starts and stops.
const GLIDE: Duration = Duration::from_millis(500);

/// How often a gliding window's place is worked out.
const GLIDE_STEP: Duration = Duration::from_millis(100);

/// How far a gliding window may be from where it was worked out to be, in
/// steps of its range, so that a few points say its way.
const PATH_TOLERANCE: f32 = 4.0;

/// The most points a second a shot's way is said in, and how many even a
/// short one may have: a renderer works through all of a clip's for every
/// picture, and a highlight may be one shot of ten minutes.
const POINTS_A_SECOND: f32 = 2.0;
const FEWEST_POINTS: usize = 8;

/// One face in one of the pictures looked at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenFace {
    /// The follower's number for it, the same from picture to picture.
    pub track: u32,
    /// Where it is, in shares of the picture.
    pub region: Region,
    /// How open its mouth is, in heights of its face.
    pub mouth: f32,
}

/// Follows every face of a video, picture after picture, unlike
/// [`crate::FaceTracker`], which follows a take's performer alone.
pub trait FaceFollower {
    /// The faces in `frame`, seen at `at`.
    fn follow(&mut self, frame: &RgbFrame, at: Duration) -> Result<Vec<SeenFace>, VisionError>;

    /// A new shot starts: nobody is where they were.
    fn new_shot(&mut self);
}

/// Where a face is at one moment of the piece, in shares of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FacePoint {
    pub at: Duration,
    pub region: Region,
}

/// One face of a shot: where it is while the shot lasts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FollowedFace {
    /// In order of time, at least one.
    pub points: Vec<FacePoint>,
}

impl FollowedFace {
    /// Where the face is at `at`: between two points on the way from one to
    /// the other, and before the first or after the last, there.
    pub fn region_at(&self, at: Duration) -> Option<Region> {
        let after = self.points.partition_point(|point| point.at <= at);
        let Some(next) = self.points.get(after) else {
            return self.points.last().map(|point| point.region);
        };
        let Some(before) = after.checked_sub(1).map(|index| self.points[index]) else {
            return Some(next.region);
        };
        let way = (next.at - before.at).as_secs_f32();
        let share = if way > 0.0 {
            (at - before.at).as_secs_f32() / way
        } else {
            1.0
        };
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Some(Region {
            x: mix(before.region.x, next.region.x),
            y: mix(before.region.y, next.region.y),
            width: mix(before.region.width, next.region.width),
            height: mix(before.region.height, next.region.height),
        })
    }

    /// Where it usually is, and how large.
    pub(crate) fn usual(&self) -> Option<Region> {
        let of = |value: fn(&Region) -> f32| {
            median(
                self.points
                    .iter()
                    .map(|point| value(&point.region))
                    .collect(),
            )
        };
        (!self.points.is_empty()).then(|| Region {
            x: of(|region| region.x),
            y: of(|region| region.y),
            width: of(|region| region.width),
            height: of(|region| region.height),
        })
    }

    /// Its middle place across: what the faces of a shot are ordered by.
    fn middle(&self) -> f32 {
        median(self.points.iter().map(|point| point.region.x).collect())
    }
}

/// A stretch of the piece with one window.
#[derive(Debug, Clone, PartialEq)]
pub struct FollowedShot {
    /// In the piece's time.
    pub range: SourceRange,
    /// The faces in it, from left to right.
    pub faces: Vec<FollowedFace>,
    /// Which of them speaks, where a mouth is seen moving with the words.
    pub speaking: Option<usize>,
    /// The camera that lies over the picture, of a stream or a lesson
    /// (#717), where one was found.
    pub camera: Option<Region>,
}

impl FollowedShot {
    /// The face the window holds when the user picked nothing: the one who
    /// speaks, else the largest.
    pub fn led_by(&self) -> Option<usize> {
        self.speaking.or_else(|| {
            let size = |face: &FollowedFace| {
                median(
                    face.points
                        .iter()
                        .map(|point| point.region.height)
                        .collect(),
                )
            };
            (0..self.faces.len())
                .max_by(|a, b| size(&self.faces[*a]).total_cmp(&size(&self.faces[*b])))
        })
    }
}

/// What the user picked for one shot, in place of who speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShotWindow {
    /// This face of the shot, by its number from the left.
    Face(usize),
    /// A window that stands still here.
    At(CropPosition),
    /// One window on who speaks, where Bardo would show two (#717).
    Speaker,
    /// Two windows, one above the other (#717).
    Two(TwoWindows),
}

impl ShotWindow {
    /// The middle of the picture.
    pub const CENTERED: ShotWindow = ShotWindow::At(CropPosition::CENTER);
}

/// The user's picks, by when their shot starts in the piece, or the clip
/// where nobody had looked for its shots yet. A shot without one follows who
/// speaks. Not by its number: where the piece is looked at
/// again and a shot turns out to be several, a pick stays where it was made.
pub type ShotWindows = BTreeMap<Duration, ShotWindow>;

/// One place of a window on its way: it goes straight from one to the next,
/// and jumps where two are at the same moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPoint {
    /// In the piece's time.
    pub at: Duration,
    pub position: CropPosition,
}

/// The faces of one highlight's piece.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceFaces {
    pub piece: HighlightPieceId,
    /// The size of the piece's picture.
    pub picture: PictureSize,
    /// Whether faces were looked for. Without the models on the computer
    /// only the shots are known, and every window waits in the middle.
    pub looked: bool,
    /// The whole piece, one shot after the other, at least one.
    pub shots: Vec<FollowedShot>,
}

impl PieceFaces {
    /// A piece nobody has looked at: one shot, no faces, a window in the
    /// middle.
    pub fn unseen(piece: HighlightPieceId, picture: PictureSize, length: Duration) -> PieceFaces {
        PieceFaces {
            piece,
            picture,
            looked: false,
            shots: vec![FollowedShot {
                range: SourceRange {
                    start: Duration::ZERO,
                    end: length,
                },
                faces: Vec::new(),
                speaking: None,
                camera: None,
            }],
        }
    }

    /// Whether any face was found.
    pub fn any_face(&self) -> bool {
        self.shots.iter().any(|shot| !shot.faces.is_empty())
    }

    /// The number of the shot at `at` of the piece.
    pub fn shot_at(&self, at: Duration) -> usize {
        self.shots
            .partition_point(|shot| shot.range.start <= at)
            .saturating_sub(1)
    }

    /// The numbers of the shots a clip that plays `start` to `end` of the
    /// piece shows.
    pub fn shots_in(&self, start: Duration, end: Duration) -> std::ops::Range<usize> {
        let first = self.shot_at(start);
        let last = self.shot_at(end.saturating_sub(Duration::from_nanos(1)).max(start));
        first..(last + 1).min(self.shots.len())
    }

    /// What the user picked for shot number `shot`, and when in the piece
    /// they picked it. A pick made before the shots were known may lie
    /// inside the shot it is for.
    pub fn pick(&self, shot: usize, picks: &ShotWindows) -> Option<(Duration, ShotWindow)> {
        let range = self.shots.get(shot)?.range;
        picks
            .range(range.start..range.end.max(range.start))
            .next()
            .map(|(at, pick)| (*at, *pick))
    }

    /// The way of the window of `target`'s shape over the whole of shot
    /// number `shot`, as the user's `pick` or who speaks has it.
    pub fn window_in(
        &self,
        shot: usize,
        pick: Option<ShotWindow>,
        target: impl Into<FrameShape>,
    ) -> Vec<WindowPoint> {
        let Some(shot) = self.shots.get(shot) else {
            return Vec::new();
        };
        let still = |position| {
            vec![WindowPoint {
                at: shot.range.start,
                position,
            }]
        };
        let held = match pick {
            Some(ShotWindow::At(position)) => return still(position),
            Some(ShotWindow::Face(face)) if face < shot.faces.len() => Some(face),
            Some(ShotWindow::Face(_) | ShotWindow::Speaker | ShotWindow::Two(_)) | None => {
                shot.led_by()
            }
        };
        match held.and_then(|face| shot.faces.get(face)) {
            Some(face) if !face.points.is_empty() => {
                window_after(face, shot.range, self.picture, target.into())
            }
            _ => still(CropPosition::CENTER),
        }
    }

    /// The way of the window over a clip that plays `start` to `end` of the
    /// piece: one point if it stands still all along.
    pub fn window_path(
        &self,
        start: Duration,
        end: Duration,
        picks: &ShotWindows,
        target: impl Into<FrameShape>,
    ) -> Vec<WindowPoint> {
        let target = target.into();
        spliced(self.shots_in(start, end).map(|number| {
            let range = self.shots[number].range;
            let pick = self.pick(number, picks).map(|(_, pick)| pick);
            (
                range.start.max(start),
                range.end.min(end),
                self.window_in(number, pick, target),
            )
        }))
    }
}

/// One way out of the ways of windows of one size over stretches that
/// follow each other, each with where it starts and ends: one point if it
/// stands still all along.
pub(crate) fn spliced(
    stretches: impl Iterator<Item = (Duration, Duration, Vec<WindowPoint>)>,
) -> Vec<WindowPoint> {
    let mut path: Vec<WindowPoint> = Vec::new();
    for (from, to, whole) in stretches {
        let (Some(first), Some(last)) = (position_on(&whole, from), position_on(&whole, to)) else {
            continue;
        };
        // Where the window of the shot before is told to stay put until
        // this one starts, so that it jumps instead of gliding over.
        if let Some(before) = path.last().copied()
            && before.at < from
        {
            path.push(WindowPoint { at: from, ..before });
        }
        path.push(WindowPoint {
            at: from,
            position: first,
        });
        path.extend(
            whole
                .iter()
                .copied()
                .filter(|point| point.at > from && point.at < to),
        );
        if last != path.last().map_or(first, |point| point.position) {
            path.push(WindowPoint {
                at: to,
                position: last,
            });
        }
    }
    if let Some(first) = path.first().copied()
        && path.iter().all(|point| point.position == first.position)
    {
        path.truncate(1);
    }
    path
}

/// Where a window on `path` is at `at`; at a jump, where it lands.
pub fn position_on(path: &[WindowPoint], at: Duration) -> Option<CropPosition> {
    let after = path.partition_point(|point| point.at <= at);
    let Some(next) = path.get(after) else {
        return path.last().map(|point| point.position);
    };
    let Some(before) = after.checked_sub(1).map(|index| path[index]) else {
        return Some(next.position);
    };
    let share = (at - before.at).as_secs_f32() / (next.at - before.at).as_secs_f32();
    let mix =
        |a: u16, b: u16| (f32::from(a) + (f32::from(b) - f32::from(a)) * share).round() as u16;
    Some(CropPosition::new(
        mix(before.position.x(), next.position.x()),
        mix(before.position.y(), next.position.y()),
    ))
}

/// The way of a window of `target`'s shape that keeps `face` inside: still
/// while the face stays about where it is, gliding after it otherwise.
fn window_after(
    face: &FollowedFace,
    range: SourceRange,
    picture: PictureSize,
    target: FrameShape,
) -> Vec<WindowPoint> {
    let window = crop_window(picture, target, CropPosition::CENTER);
    let wide = window.width as f32 / picture.width.max(1) as f32;
    let high = window.height as f32 / picture.height.max(1) as f32;
    way_after(face, range, (wide, high), |x, y| {
        CropPosition::centered_on(picture, target, x, y)
    })
}

/// The way of a window that takes `wide` and `high` of the picture, placed
/// by `place` with its middle at a point of it, that keeps `face` inside.
pub(crate) fn way_after(
    face: &FollowedFace,
    range: SourceRange,
    (wide, high): (f32, f32),
    place: impl Fn(f32, f32) -> CropPosition,
) -> Vec<WindowPoint> {
    let mut times = Vec::new();
    let mut at = range.start;
    while at < range.end {
        times.push(at);
        at += GLIDE_STEP;
    }
    times.push(range.end);
    let places: Vec<Region> = times.iter().filter_map(|at| face.region_at(*at)).collect();
    let across = after_axis(
        &places.iter().map(|p| (p.x, p.width)).collect::<Vec<_>>(),
        wide,
    );
    let down = after_axis(
        &places.iter().map(|p| (p.y, p.height)).collect::<Vec<_>>(),
        high,
    );
    let points: Vec<WindowPoint> = times
        .iter()
        .zip(across.iter().zip(&down))
        .map(|(at, (x, y))| WindowPoint {
            at: *at,
            position: place(*x, *y),
        })
        .collect();
    simplified(&points)
}

/// The middle of a window `size` wide, step by step, that keeps a face
/// whose `(middle, size)` is given for each step.
fn after_axis(face: &[(f32, f32)], size: f32) -> Vec<f32> {
    let middles: Vec<f32> = face.iter().map(|(middle, _)| *middle).collect();
    let low = middles.iter().copied().fold(f32::MAX, f32::min);
    let high = middles.iter().copied().fold(f32::MIN, f32::max);
    if high - low <= size * STILL_SHARE {
        // Its usual place, unless that leaves it out at one of its ends.
        let usual = median(middles);
        let loose = size * STILL_SHARE / 2.0;
        return vec![usual.clamp(high - loose, (low + loose).max(high - loose)); face.len()];
    }
    // The least movement that keeps the face near the middle, then eased.
    let loose = size * LOOSE_SHARE;
    let mut lazy = Vec::with_capacity(middles.len());
    let mut held = middles[0];
    for middle in &middles {
        held = held.clamp(middle - loose, middle + loose);
        lazy.push(held);
    }
    let reach = (GLIDE.as_secs_f32() / GLIDE_STEP.as_secs_f32()).round() as i64;
    let sigma = reach as f32 / 2.0;
    let last = lazy.len() as i64 - 1;
    (0..=last)
        .map(|step| {
            let (mut sum, mut weights) = (0.0, 0.0);
            for by in -reach..=reach {
                let weight = (-(by as f32 / sigma).powi(2) / 2.0).exp();
                sum += lazy[(step + by).clamp(0, last) as usize] * weight;
                weights += weight;
            }
            let (middle, face) = face[step as usize];
            let room = ((size - face) / 2.0).max(0.0);
            (sum / weights).clamp(middle - room, middle + room)
        })
        .collect()
}

/// `points` with those left out that a straight way between the others
/// passes close by (Ramer, Douglas and Peucker), at most
/// [`POINTS_A_SECOND`].
fn simplified(points: &[WindowPoint]) -> Vec<WindowPoint> {
    let mut tolerance = PATH_TOLERANCE;
    let length = match points {
        [first, .., last] => last.at.saturating_sub(first.at),
        _ => return points.to_vec(),
    };
    let most = ((length.as_secs_f32() * POINTS_A_SECOND) as usize).max(FEWEST_POINTS);
    loop {
        let mut keep = vec![false; points.len()];
        if let Some(last) = points.len().checked_sub(1) {
            keep[0] = true;
            keep[last] = true;
            let mut open = vec![(0, last)];
            while let Some((from, to)) = open.pop() {
                let ends = [points[from], points[to]];
                let far = (from + 1..to)
                    .filter_map(|index| {
                        let on = position_on(&ends, points[index].at)?;
                        let at = points[index].position;
                        let off = (f32::from(on.x()) - f32::from(at.x()))
                            .abs()
                            .max((f32::from(on.y()) - f32::from(at.y())).abs());
                        Some((index, off))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((index, off)) = far
                    && off > tolerance
                {
                    keep[index] = true;
                    open.push((from, index));
                    open.push((index, to));
                }
            }
        }
        let mut kept: Vec<WindowPoint> = points
            .iter()
            .zip(&keep)
            .filter(|(_, keep)| **keep)
            .map(|(point, _)| *point)
            .collect();
        if kept
            .iter()
            .all(|point| point.position == points[0].position)
        {
            kept.truncate(1);
        }
        if kept.len() <= most {
            return kept;
        }
        tolerance *= 1.5;
    }
}

pub(crate) fn median(mut values: Vec<f32>) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// One face seen through one shot of the picture.
#[derive(Debug, Clone, Default)]
struct Track {
    number: u32,
    seen: Vec<(Duration, Region, f32)>,
}

impl Track {
    /// How much its mouth opens and closes between two moments, in heights
    /// of the face per second; `None` where it is not seen.
    fn movement(&self, start: Duration, end: Duration) -> Option<f32> {
        let (mut moved, mut time) = (0.0, 0.0);
        for pair in self.seen.windows(2) {
            let ((before, _, was), (at, _, is)) = (pair[0], pair[1]);
            let step = (at - before).as_secs_f32();
            // A face lost for a while says nothing of its mouth.
            if before < start || at > end || step > 0.5 {
                continue;
            }
            moved += (is - was).abs();
            time += step;
        }
        (time > 0.0).then_some(moved / time)
    }

    fn kept(&self) -> FollowedFace {
        let mut points: Vec<FacePoint> = Vec::new();
        let mut from = 0;
        while from < self.seen.len() {
            let start = self.seen[from].0;
            let to = from
                + self.seen[from..]
                    .iter()
                    .take_while(|(at, ..)| *at < start + POINT_EVERY)
                    .count();
            let some = &self.seen[from..to];
            let of = |value: fn(&Region) -> f32| {
                median(some.iter().map(|(_, region, _)| value(region)).collect())
            };
            points.push(FacePoint {
                at: some[some.len() / 2].0,
                region: Region {
                    x: of(|r| r.x),
                    y: of(|r| r.y),
                    width: of(|r| r.width),
                    height: of(|r| r.height),
                },
            });
            from = to;
        }
        FollowedFace { points }
    }
}

/// Gathers what a [`FaceFollower`] sees of a piece, shot after shot, and
/// says who speaks in each.
#[derive(Debug)]
pub struct FacesSeen {
    length: Duration,
    /// When a new shot of the picture starts, in order.
    changes: Vec<Duration>,
    /// Per shot of the picture, the faces seen in it.
    tracks: Vec<Vec<Track>>,
    current: Option<usize>,
    /// The edges of the shot being looked at, and when they were taken last.
    edges: Edges,
    edged: Option<Duration>,
    /// Per shot of the picture, the camera found over it.
    cameras: Vec<Option<Region>>,
}

impl FacesSeen {
    /// Of a piece `length` long whose picture changes shot at `changes`.
    pub fn new(length: Duration, changes: &[Duration]) -> FacesSeen {
        let mut changes: Vec<Duration> = changes
            .iter()
            .copied()
            .filter(|at| !at.is_zero() && *at < length)
            .collect();
        changes.sort();
        changes.dedup();
        FacesSeen {
            length,
            tracks: vec![Vec::new(); changes.len() + 1],
            cameras: vec![None; changes.len() + 1],
            changes,
            current: None,
            edges: Edges::default(),
            edged: None,
        }
    }

    /// Whether a picture taken at `at` is of another shot than the one
    /// before it. A picture a sample away from a change may be of either
    /// side, since pictures are taken at the nearest frame; it counts as
    /// what follows.
    pub fn starts_shot(&mut self, at: Duration) -> bool {
        let half = Duration::from_secs(1) / (2 * FOLLOWING_FPS);
        let shot = self.changes.partition_point(|change| *change <= at + half);
        let new = self.current != Some(shot);
        if new {
            self.end_shot();
        }
        self.current = Some(shot);
        new
    }

    /// Takes in the picture at `at` itself, for the camera that may lie
    /// over it.
    pub fn look(&mut self, frame: &RgbFrame, at: Duration) {
        let due = (self.edged).is_none_or(|edged| at.saturating_sub(edged) >= EDGES_EVERY);
        if due {
            self.edges.add(frame);
            self.edged = Some(at);
        }
    }

    /// Looks for the camera of the shot that ends, around the faces seen in
    /// it.
    fn end_shot(&mut self) {
        let edges = std::mem::take(&mut self.edges);
        self.edged = None;
        let Some(shot) = self.current else {
            return;
        };
        let mut tracks: Vec<&Track> = self.tracks[shot].iter().collect();
        tracks.sort_by_key(|track| std::cmp::Reverse(track.seen.len()));
        self.cameras[shot] = tracks
            .into_iter()
            .take(MOST_FACES)
            .filter(|track| track.seen.len() >= FOLLOWING_FPS as usize / 2)
            .find_map(|track| edges.around(&track.kept().usual()?));
    }

    /// Keeps the `faces` of the picture at `at`.
    pub fn saw(&mut self, at: Duration, faces: &[SeenFace]) {
        let shot = self.current.unwrap_or_default();
        for face in faces {
            let tracks = &mut self.tracks[shot];
            let index = tracks
                .iter()
                .position(|track| track.number == face.track)
                .unwrap_or_else(|| {
                    tracks.push(Track {
                        number: face.track,
                        seen: Vec::new(),
                    });
                    tracks.len() - 1
                });
            tracks[index].seen.push((at, face.region, face.mouth));
        }
    }

    /// Shot number `index` of the picture.
    fn range(&self, index: usize) -> SourceRange {
        SourceRange {
            start: index
                .checked_sub(1)
                .map_or(Duration::ZERO, |before| self.changes[before]),
            end: self.changes.get(index).copied().unwrap_or(self.length),
        }
    }

    /// The piece's faces and who speaks, against the `words` said in it.
    pub fn finish(
        mut self,
        piece: HighlightPieceId,
        picture: PictureSize,
        words: &[ReadWord],
    ) -> PieceFaces {
        self.end_shot();
        let (mut found, mut inside) = (Vec::new(), Vec::new());
        for index in 0..self.tracks.len() {
            let range = self.range(index);
            let tracks = present(self.tracks[index].clone(), range);
            found.push((self.cameras[index], range.length().as_secs_f32()));
            inside.push(
                (tracks.iter())
                    .filter_map(|track| track.kept().usual())
                    .collect(),
            );
        }
        let cameras = agreed(&found, &inside);
        let mut shots = Vec::new();
        for (index, camera) in cameras.into_iter().enumerate() {
            let range = self.range(index);
            let tracks = present(std::mem::take(&mut self.tracks[index]), range);
            let words: Vec<&ReadWord> = words
                .iter()
                .filter(|word| word.start < range.end && word.end > range.start)
                .collect();
            let faces: Vec<FollowedFace> = tracks.iter().map(Track::kept).collect();
            for (range, speaking) in turns(&tracks, &faces, range, &words, picture) {
                shots.push(FollowedShot {
                    range,
                    faces: faces.iter().map(|face| within(face, range)).collect(),
                    speaking,
                    camera,
                });
            }
        }
        PieceFaces {
            piece,
            picture,
            looked: true,
            shots,
        }
    }
}

/// The part of `face` that says where it is in `range`: its points there
/// and one on each side.
fn within(face: &FollowedFace, range: SourceRange) -> FollowedFace {
    let first = face
        .points
        .partition_point(|point| point.at <= range.start)
        .saturating_sub(1);
    let last = (face.points.partition_point(|point| point.at < range.end) + 1)
        .min(face.points.len())
        .max(first + 1);
    FollowedFace {
        points: face.points[first.min(last)..last].to_vec(),
    }
}

/// The faces that are in a good part of the shot, from left to right.
fn present(tracks: Vec<Track>, range: SourceRange) -> Vec<Track> {
    let looked = range.length().as_secs_f32() * FOLLOWING_FPS as f32;
    let least = (looked * LEAST_PRESENCE).max(1.0);
    let mut tracks: Vec<Track> = tracks
        .into_iter()
        .filter(|track| track.seen.len() as f32 >= least)
        .collect();
    tracks.sort_by_key(|track| std::cmp::Reverse(track.seen.len()));
    tracks.truncate(MOST_FACES);
    tracks.sort_by(|a, b| a.kept().middle().total_cmp(&b.kept().middle()));
    tracks
}

/// `range` in stretches, each with the face that speaks in it.
fn turns(
    tracks: &[Track],
    faces: &[FollowedFace],
    range: SourceRange,
    words: &[&ReadWord],
    picture: PictureSize,
) -> Vec<(SourceRange, Option<usize>)> {
    let said = if tracks.is_empty() || words.is_empty() {
        Vec::new()
    } else if words.iter().all(|word| word.speaker.is_some()) {
        by_speaker(tracks, words)
    } else {
        by_phrase(tracks, words)
    };
    // One after the other with the same face are one turn; what nobody is
    // seen saying goes with the turn before it.
    let mut turns: Vec<(Duration, Duration, usize)> = Vec::new();
    for (start, end, face) in said {
        // A word may begin before the shot, or end after it.
        let (start, end) = (start.max(range.start), end.min(range.end));
        match (turns.last_mut(), face) {
            (Some(last), None) => last.1 = end,
            (Some(last), Some(face)) if last.2 == face => last.1 = end,
            (_, Some(face)) => turns.push((start, end, face)),
            (None, None) => {}
        }
    }
    // Short ones go, the shortest first, their neighbours closing over.
    while turns.len() > 1 {
        let length = |turn: &(Duration, Duration, usize)| turn.1.saturating_sub(turn.0);
        let Some(shortest) = (0..turns.len()).min_by_key(|index| length(&turns[*index])) else {
            break;
        };
        if length(&turns[shortest]) >= SHORTEST_TURN {
            break;
        }
        turns.remove(shortest);
        turns.dedup_by(|next, before| {
            let same = next.2 == before.2;
            if same {
                before.1 = next.1;
            }
            same
        });
    }
    let whole = |face| vec![(range, face)];
    let Some(first) = turns.first().copied() else {
        return whole(None);
    };
    if turns.len() == 1 || one_window_holds(faces, &turns, picture) {
        let most = (0..faces.len()).max_by_key(|face| {
            turns
                .iter()
                .filter(|turn| turn.2 == *face)
                .map(|turn| turn.1.saturating_sub(turn.0))
                .sum::<Duration>()
        });
        return whole(most.or(Some(first.2)));
    }
    (0..turns.len())
        .map(|index| {
            let start = if index == 0 {
                range.start
            } else {
                turns[index].0
            };
            let end = turns.get(index + 1).map_or(range.end, |next| next.0);
            (SourceRange { start, end }, Some(turns[index].2))
        })
        // Two who begin at once, the later one's words the longer.
        .filter(|(range, _)| range.start < range.end)
        .collect()
}

/// Whether everyone who takes a turn is so close together that one vertical
/// window holds them all: to jump between them would only shake the
/// picture.
fn one_window_holds(
    faces: &[FollowedFace],
    turns: &[(Duration, Duration, usize)],
    picture: PictureSize,
) -> bool {
    let window = crop_window(picture, FrameShape::Vertical, CropPosition::CENTER);
    let wide = window.width as f32 / picture.width.max(1) as f32;
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for (_, _, face) in turns {
        for point in &faces[*face].points {
            left = left.min(point.region.x - point.region.width / 2.0);
            right = right.max(point.region.x + point.region.width / 2.0);
        }
    }
    right - left <= wide
}

type Said = (Duration, Duration, Option<usize>);

/// Turns by who the words say speaks: each voice goes to the face whose
/// mouth moves most while it is heard, one face to one voice.
fn by_speaker(tracks: &[Track], words: &[&ReadWord]) -> Vec<Said> {
    let mut spoken: Vec<(Duration, Duration, u32)> = Vec::new();
    for word in words {
        let speaker = word.speaker.unwrap_or_default();
        match spoken.last_mut() {
            Some(last) if last.2 == speaker => last.1 = last.1.max(word.end),
            _ => spoken.push((word.start, word.end, speaker)),
        }
    }
    // How much each face's mouth moves while each voice is heard, the
    // longer turns counting for more.
    let mut pairs: Vec<(u32, usize, f32)> = Vec::new();
    for (start, end, speaker) in &spoken {
        let time = end.saturating_sub(*start).as_secs_f32();
        for (face, track) in tracks.iter().enumerate() {
            let moved = track
                .movement(*start, *end)
                .filter(|moved| *moved >= LEAST_MOVEMENT)
                .unwrap_or_default();
            match pairs.iter_mut().find(|p| p.0 == *speaker && p.1 == face) {
                Some(pair) => pair.2 += moved * time,
                None => pairs.push((*speaker, face, moved * time)),
            }
        }
    }
    // A mouth that moves with everyone (one who chews, or laughs) counts
    // by how much more it moves with this voice than with the others.
    let of_face = |face: usize| -> f32 {
        pairs
            .iter()
            .filter(|pair| pair.1 == face)
            .map(|pair| pair.2)
            .sum()
    };
    let mut ranked: Vec<(u32, usize, f32)> = pairs
        .iter()
        .filter(|pair| pair.2 > 0.0)
        .map(|pair| (pair.0, pair.1, pair.2 * pair.2 / of_face(pair.1)))
        .collect();
    ranked.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut faces: BTreeMap<u32, usize> = BTreeMap::new();
    for (speaker, face, _) in ranked {
        if !faces.contains_key(&speaker) && !faces.values().any(|taken| *taken == face) {
            faces.insert(speaker, face);
        }
    }
    spoken
        .into_iter()
        .map(|(start, end, speaker)| (start, end, faces.get(&speaker).copied()))
        .collect()
}

/// Turns by the mouths alone: phrase after phrase, the face whose mouth
/// moves most, which has to be clearly more than the one before's.
fn by_phrase(tracks: &[Track], words: &[&ReadWord]) -> Vec<Said> {
    let mut phrases: Vec<(Duration, Duration)> = Vec::new();
    for word in words {
        match phrases.last_mut() {
            Some(last)
                if word.start.saturating_sub(last.1) < PHRASE_PAUSE
                    && word.end.saturating_sub(last.0) <= LONGEST_PHRASE =>
            {
                last.1 = last.1.max(word.end);
            }
            _ => phrases.push((word.start, word.end)),
        }
    }
    let mut held: Option<usize> = None;
    phrases
        .into_iter()
        .map(|(start, end)| {
            let moved = |face: usize| tracks[face].movement(start, end).unwrap_or_default();
            let most = (0..tracks.len())
                .max_by(|a, b| moved(*a).total_cmp(&moved(*b)))
                .filter(|face| moved(*face) >= LEAST_MOVEMENT);
            let face = match (most, held) {
                (Some(most), Some(held)) if moved(most) < moved(held) * CLEARLY_MORE => Some(held),
                (most, _) => most,
            };
            held = face.or(held);
            (start, end, face)
        })
        .collect()
}
