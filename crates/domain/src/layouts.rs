//! More than one window over a highlight's picture, and a nearer one (#717,
//! `docs/spec/highlights.md`, *Options*, *Frame*): two people one above the
//! other, a camera above the screen it lies on, and a step closer while a
//! strong line is said.
//!
//! What a shot shows is worked out from its faces and its camera
//! ([`PieceFaces::proposal`]) unless the user picked something for it
//! ([`crate::ShotWindow`]), and a clip whose picture changes on the way is
//! told as stretches, each with one ([`Timeline::framed`]). Preview and
//! render are both made of those, so they cannot differ.

use std::ops::Range;
use std::time::Duration;

use crate::following::{median, spliced, way_after};
use crate::{
    AspectRatio, CROP_STEPS, CropPosition, FollowedFace, Framing, PictureSize, PieceFaces, Region,
    ShotWindow, SourceRange, Timeline, WindowPoint, crop_window, frame_at, frame_time, min_length,
    position_on,
};

/// How many steps a window's size has: this many is the largest window of
/// its shape the picture holds.
pub const WINDOW_STEPS: u16 = 1_000;
/// The smallest a window may be: under it a picture is enlarged beyond
/// what it has to show.
pub const SMALLEST_WINDOW: u16 = 80;

/// How large the window is that shows the picture 1.15 times closer.
pub const CLOSER_SIZE: u16 = 870;

/// How many times its face's height a person's window is tall: head and
/// shoulders.
const PERSON_TALL: f32 = 2.8;
/// The least it is, however near the next person sits.
const PERSON_LEAST: f32 = 1.7;
/// The least it is where a side of the picture is near: smaller, the person
/// would be in the middle, but it would be all face.
const PERSON_NEAR_SIDE: f32 = 2.1;
/// How far under the face the middle of its window is, in heights of the
/// face.
const UNDER_FACE: f32 = 0.18;

/// A shot shorter than this keeps one window where two people are in it: a
/// frame in two takes a moment to read.
const TWO_FROM: Duration = Duration::from_secs(3);
/// Two people are as large as each other when neither face is this many
/// times the other.
const ALIKE: f32 = 1.9;
/// The least height of a face, in shares of the picture, that fills half a
/// frame.
const LEAST_PERSON: f32 = 0.07;

/// How large the camera around a face is taken to be where its sides were
/// not found, in heights of the face.
const GUESSED: (f32, f32) = (3.4, 2.2);

/// What the upper window has of the frame's height, in hundredths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Split(u8);

impl Split {
    pub const HALF: Split = Split(50);
    pub const LEAST: u8 = 25;
    pub const MOST: u8 = 75;
    /// How far one step moves it.
    pub const STEP: u8 = 5;

    pub fn new(percent: u8) -> Split {
        Split(percent.clamp(Split::LEAST, Split::MOST))
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    /// The shapes of the windows above and below it in a 9:16 frame, as
    /// width and height.
    pub fn shapes(self) -> [(u32, u32); 2] {
        let of = |percent: u32| (9 * 100, 16 * percent);
        [of(u32::from(self.0)), of(100 - u32::from(self.0))]
    }
}

/// What two windows are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TwoKind {
    /// Two people, one above the other.
    People,
    /// The camera of a stream or a lesson, and its screen.
    Camera,
}

/// What one of two windows shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    /// This face of the shot, by its number from the left.
    Face(usize),
    /// The camera over the picture.
    Camera,
    /// As much of the picture as the window takes, clear of the camera.
    Screen,
    /// All of the picture, over a blur of itself.
    Whole,
    /// Placed by hand: `size` of the largest window, in [`WINDOW_STEPS`].
    At { position: CropPosition, size: u16 },
}

/// Two windows of a shot, one above the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TwoWindows {
    pub kind: TwoKind,
    pub top: Pane,
    pub bottom: Pane,
    pub split: Split,
}

impl TwoWindows {
    pub const CAMERA: TwoWindows = TwoWindows {
        kind: TwoKind::Camera,
        top: Pane::Camera,
        bottom: Pane::Screen,
        split: Split(40),
    };

    pub fn people(top: usize, bottom: usize) -> TwoWindows {
        TwoWindows {
            kind: TwoKind::People,
            top: Pane::Face(top),
            bottom: Pane::Face(bottom),
            split: Split::HALF,
        }
    }

    /// The same two the other way up.
    pub fn swapped(self) -> TwoWindows {
        TwoWindows {
            top: self.bottom,
            bottom: self.top,
            split: Split::new(100 - self.split.0),
            ..self
        }
    }

    /// Whether what is written over the two goes at the foot of the upper
    /// one, and not over the top of the lower: where it hides no face. Under
    /// a head and shoulders there is room; a face fills a camera, so there
    /// it is the side the screen is on.
    pub fn text_above(&self) -> bool {
        match self.kind {
            TwoKind::People => true,
            TwoKind::Camera => self.top == Pane::Screen || self.bottom == Pane::Camera,
        }
    }

    pub fn pane(&self, upper: bool) -> Pane {
        if upper { self.top } else { self.bottom }
    }

    pub fn with_pane(self, upper: bool, pane: Pane) -> TwoWindows {
        match upper {
            true => TwoWindows { top: pane, ..self },
            false => TwoWindows {
                bottom: pane,
                ..self
            },
        }
    }
}

/// A window of one size on its way over the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowWay {
    /// Of the largest window of its shape, in [`WINDOW_STEPS`].
    pub size: u16,
    pub path: Vec<WindowPoint>,
}

/// What a window of a frame shows for a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneView {
    Whole,
    Window(WindowWay),
}

/// How a stretch of a highlight's piece fills its frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FramedPicture {
    /// As the clip is framed.
    Set(Framing),
    /// The window of the frame's shape on its way.
    Follow(Vec<WindowPoint>),
    /// The same, closer.
    Close(WindowWay),
    /// The clip's own framing of a part of the picture, in the picture's
    /// shape.
    Near {
        size: u16,
        position: CropPosition,
        framing: Framing,
    },
    Two {
        split: Split,
        top: PaneView,
        bottom: PaneView,
        /// [`TwoWindows::text_above`].
        text_above: bool,
    },
}

impl FramedPicture {
    /// This as its first frame has it, standing still.
    fn held(mut self) -> FramedPicture {
        let still = |view: &mut PaneView| {
            if let PaneView::Window(way) = view {
                way.path.truncate(1);
            }
        };
        match &mut self {
            FramedPicture::Follow(path) | FramedPicture::Close(WindowWay { path, .. }) => {
                path.truncate(1);
            }
            FramedPicture::Two { top, bottom, .. } => {
                still(top);
                still(bottom);
            }
            FramedPicture::Set(_) | FramedPicture::Near { .. } => {}
        }
        self
    }
}

/// A part of a clip with one [`FramedPicture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramedStretch {
    /// In the piece's time.
    pub start: Duration,
    /// In whole frames; those of a clip add up to it.
    pub duration: Duration,
    pub picture: FramedPicture,
}

/// The share of `picture`, across and down, that a window of `shape` takes
/// at `size`.
pub fn window_share(picture: PictureSize, shape: (u32, u32), size: u16) -> (f32, f32) {
    let ratio = |(width, height): (u32, u32)| f64::from(width.max(1)) / f64::from(height.max(1));
    let (whole, window) = (ratio((picture.width, picture.height)), ratio(shape));
    let (across, down) = if whole >= window {
        (window / whole, 1.0)
    } else {
        (1.0, whole / window)
    };
    let size = f64::from(size.min(WINDOW_STEPS)) / f64::from(WINDOW_STEPS);
    ((across * size) as f32, (down * size) as f32)
}

/// The position of a window that takes `share` of the picture, its middle
/// as near `x`, `y` as the picture's edges let it.
pub fn window_centred((across, down): (f32, f32), x: f32, y: f32) -> CropPosition {
    let axis = |middle: f32, size: f32| {
        let room = 1.0 - size;
        if room <= 0.0005 {
            return CROP_STEPS / 2;
        }
        let share = ((middle - size / 2.0) / room).clamp(0.0, 1.0);
        (share * f32::from(CROP_STEPS)).round() as u16
    };
    CropPosition::new(axis(x, across), axis(y, down))
}

/// The window that takes `share` of the picture at `position`.
pub fn window_region((across, down): (f32, f32), position: CropPosition) -> Region {
    let (x, y) = position.fractions();
    Region {
        x: x * (1.0 - across) + across / 2.0,
        y: y * (1.0 - down) + down / 2.0,
        width: across,
        height: down,
    }
}

/// `way`, of windows that take `share` of the picture, a step closer to
/// `face`, which stays where it is in the frame; to the middle without one,
/// or with one out of the window.
fn closer(way: &WindowWay, share: (f32, f32), face: Option<Region>, at: Duration) -> WindowWay {
    let near = f32::from(CLOSER_SIZE) / f32::from(WINDOW_STEPS);
    let within = position_on(&way.path, at)
        .zip(face)
        .map(|(position, face)| {
            let window = window_region(share, position);
            let of = |point: f32, middle: f32, size: f32| (point - middle) / size + 0.5;
            (
                of(face.x, window.x, window.width),
                of(face.y, window.y, window.height),
            )
        })
        .filter(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y))
        .unwrap_or((0.5, 0.5));
    let small = (share.0 * near, share.1 * near);
    let path = way
        .path
        .iter()
        .map(|point| {
            let window = window_region(share, point.position);
            let place = |middle: f32, size: f32, within: f32| {
                middle - size / 2.0 + size * (within * (1.0 - near) + near / 2.0)
            };
            WindowPoint {
                at: point.at,
                position: window_centred(
                    small,
                    place(window.x, window.width, within.0),
                    place(window.y, window.height, within.1),
                ),
            }
        })
        .collect();
    WindowWay {
        size: (f32::from(way.size) * near).round() as u16,
        path,
    }
}

impl PieceFaces {
    /// The shots that are one shot of the picture with shot number `shot`:
    /// where the word passes from one to another in it, each turn is a shot
    /// with a window of its own (#710), but two windows show both.
    pub fn picture_shot(&self, shot: usize) -> Range<usize> {
        let one = |before: usize| {
            let (a, b) = (&self.shots[before], &self.shots[before + 1]);
            // The faces of two turns share the points beside their border.
            a.range.end == b.range.start
                && a.faces.len() == b.faces.len()
                && a.faces.iter().zip(&b.faces).any(|(a, b)| {
                    a.points
                        .iter()
                        .rev()
                        .take(2)
                        .any(|point| b.points.iter().take(2).any(|other| other == point))
                })
        };
        if shot >= self.shots.len() {
            return shot..shot;
        }
        let mut turns = shot..shot + 1;
        while turns.start > 0 && one(turns.start - 1) {
            turns.start -= 1;
        }
        while turns.end < self.shots.len() && one(turns.end - 1) {
            turns.end += 1;
        }
        turns
    }

    fn range_of(&self, turns: &Range<usize>) -> SourceRange {
        SourceRange {
            start: self.shots[turns.start].range.start,
            end: self.shots[turns.end - 1].range.end,
        }
    }

    /// Face number `face` over all of `turns`.
    fn face_over(&self, turns: &Range<usize>, face: usize) -> Option<FollowedFace> {
        let mut points: Vec<_> = self.shots[turns.clone()]
            .iter()
            .filter_map(|shot| shot.faces.get(face))
            .flat_map(|face| face.points.iter().copied())
            .collect();
        points.sort_by_key(|point| point.at);
        points.dedup_by_key(|point| point.at);
        (!points.is_empty()).then_some(FollowedFace { points })
    }

    /// The two windows Bardo would show shot number `shot` in: its camera
    /// and its screen, or the two people in it. None where one window does.
    pub fn proposal(&self, shot: usize) -> Option<TwoWindows> {
        let camera = self.shots.get(shot)?.camera.is_some();
        if camera && !self.is_a_call(shot) {
            return Some(TwoWindows::CAMERA);
        }
        let turns = self.picture_shot(shot);
        if self.range_of(&turns).length() < TWO_FROM || self.shots[shot].faces.len() != 2 {
            return None;
        }
        let one = self.face_over(&turns, 0)?.usual()?;
        let other = self.face_over(&turns, 1)?.usual()?;
        let (small, large) = (one.height.min(other.height), one.height.max(other.height));
        let window = crop_window(self.picture, AspectRatio::Vertical, CropPosition::CENTER);
        let together = (other.x + other.width / 2.0) - (one.x - one.width / 2.0)
            <= window.width as f32 / self.picture.width.max(1) as f32;
        (small >= LEAST_PERSON && large <= small * ALIKE && !together)
            .then(|| TwoWindows::people(0, 1))
    }

    /// Whether what was taken for the camera of shot number `shot` is one of
    /// the two frames of a call: somebody as large is in the other. Over a
    /// screen, nobody is.
    fn is_a_call(&self, shot: usize) -> bool {
        let faces: Vec<Region> = (self.shots[shot].faces.iter())
            .filter_map(FollowedFace::usual)
            .collect();
        let (Some(camera), [one, other]) = (self.shots[shot].camera, &faces[..]) else {
            return false;
        };
        let inside = |face: &Region| {
            (face.x - camera.x).abs() < camera.width / 2.0
                && (face.y - camera.y).abs() < camera.height / 2.0
        };
        let (small, large) = (one.height.min(other.height), one.height.max(other.height));
        inside(one) != inside(other) && large <= small * ALIKE
    }

    /// The two windows shot number `shot` shows: those the user picked, or,
    /// where `proposed`, those of [`PieceFaces::proposal`] while they picked
    /// nothing.
    pub fn two_in(
        &self,
        shot: usize,
        pick: Option<ShotWindow>,
        proposed: bool,
    ) -> Option<TwoWindows> {
        match pick {
            Some(ShotWindow::Two(two)) => Some(two),
            Some(_) => None,
            None => proposed.then(|| self.proposal(shot)).flatten(),
        }
    }

    /// Two windows of `kind` for shot number `shot`, whatever is in it: what
    /// the user starts from.
    pub fn two_of(&self, shot: usize, kind: TwoKind) -> TwoWindows {
        match kind {
            TwoKind::Camera => TwoWindows::CAMERA,
            TwoKind::People => {
                let faces = self.shots.get(shot).map_or(0, |shot| shot.faces.len());
                // Someone alone, or nobody: a window beside theirs, to place.
                let beside = |x: u16| Pane::At {
                    position: CropPosition::new(x, 500),
                    size: 500,
                };
                let of = |face: usize| match face < faces {
                    true => Pane::Face(face),
                    false => beside(if face == 0 { 100 } else { 900 }),
                };
                TwoWindows {
                    kind,
                    top: of(0),
                    bottom: of(faces.saturating_sub(1).max(1)),
                    split: Split::HALF,
                }
            }
        }
    }

    /// The camera over shot number `shot`: the one found, or the place
    /// around a face where one would be.
    fn camera_or_guess(&self, shot: usize) -> Region {
        if let Some(camera) = self.shots[shot].camera {
            return camera;
        }
        // The smallest face is the one in a camera.
        let face = (self.shots[shot].faces.iter())
            .filter_map(FollowedFace::usual)
            .min_by(|a, b| a.height.total_cmp(&b.height));
        let shape = self.picture.height as f32 / self.picture.width.max(1) as f32;
        let (x, y, width, height) = match face {
            Some(face) => (
                face.x,
                face.y + face.height * 0.25,
                (face.height * GUESSED.0 * shape).min(1.0),
                (face.height * GUESSED.1).min(1.0),
            ),
            None => (1.0, 1.0, 0.25, 0.25),
        };
        Region {
            x: x.clamp(width / 2.0, 1.0 - width / 2.0),
            y: y.clamp(height / 2.0, 1.0 - height / 2.0),
            width,
            height,
        }
    }

    /// Where the person in `camera` usually is, over every shot that has it,
    /// so the window stays as what is behind the camera changes.
    fn in_camera(&self, camera: Region, shot: usize) -> Option<(f32, f32)> {
        let inside = |face: &Region| {
            (face.x - camera.x).abs() < camera.width / 2.0
                && (face.y - camera.y).abs() < camera.height / 2.0
        };
        let faces: Vec<Region> = self
            .shots
            .iter()
            .enumerate()
            .filter(|(index, one)| *index == shot || one.camera == Some(camera))
            .flat_map(|(_, shot)| &shot.faces)
            .filter_map(FollowedFace::usual)
            .filter(inside)
            .collect();
        (!faces.is_empty()).then(|| {
            (
                median(faces.iter().map(|face| face.x).collect()),
                median(faces.iter().map(|face| face.y).collect()),
            )
        })
    }

    /// What `pane` shows of shot number `shot`, in a window of `shape`.
    pub fn pane_view(&self, shot: usize, pane: Pane, shape: (u32, u32)) -> PaneView {
        let picture = self.picture;
        let turns = self.picture_shot(shot);
        let range = self.range_of(&turns);
        let still = |size: u16, position: CropPosition| {
            PaneView::Window(WindowWay {
                size,
                path: vec![WindowPoint {
                    at: range.start,
                    position,
                }],
            })
        };
        let largest = window_share(picture, shape, WINDOW_STEPS);
        match pane {
            Pane::Whole => PaneView::Whole,
            Pane::At { position, size } => {
                still(size.clamp(SMALLEST_WINDOW, WINDOW_STEPS), position)
            }
            Pane::Camera => {
                let camera = self.camera_or_guess(shot);
                let share = (camera.width / largest.0)
                    .min(camera.height / largest.1)
                    .min(1.0);
                // Rounded down: the window stays within the camera.
                let size = ((share * f32::from(WINDOW_STEPS)) as u16).max(SMALLEST_WINDOW);
                let window = window_share(picture, shape, size);
                let (x, y) = self.in_camera(camera, shot).unwrap_or((camera.x, camera.y));
                let within = |middle: f32, camera: f32, whole: f32, size: f32| {
                    let room = ((whole - size) / 2.0).max(0.0);
                    middle.clamp(camera - room, camera + room)
                };
                still(
                    size,
                    window_centred(
                        window,
                        within(x, camera.x, camera.width, window.0),
                        within(y, camera.y, camera.height, window.1),
                    ),
                )
            }
            Pane::Screen => {
                let mut x = 0.5;
                if let Some(camera) = self.shots[shot].camera {
                    let half = largest.0 / 2.0;
                    let (left, right) =
                        (camera.x - camera.width / 2.0, camera.x + camera.width / 2.0);
                    // To the side, as far as it takes to leave the camera
                    // out, where that is possible.
                    if left < x + half && right > x - half {
                        let before = (left - half >= half).then_some(left - half);
                        let after = (right + half <= 1.0 - half).then_some(right + half);
                        x = match (before, after) {
                            (Some(before), Some(after)) if x - before > after - x => after,
                            (Some(before), _) => before,
                            (None, Some(after)) => after,
                            (None, None) => x,
                        };
                    }
                }
                still(WINDOW_STEPS, window_centred(largest, x, 0.5))
            }
            Pane::Face(number) => {
                let Some((face, usual)) = self
                    .face_over(&turns, number)
                    .and_then(|face| face.usual().map(|usual| (face, usual)))
                else {
                    return still(WINDOW_STEPS, CropPosition::CENTER);
                };
                // As wide as leaves the next person out.
                let beside = (0..self.shots[shot].faces.len())
                    .filter(|other| *other != number)
                    .filter_map(|other| self.face_over(&turns, other)?.usual())
                    .map(|other| (other.x - usual.x).abs() - other.width / 2.0)
                    .fold(f32::MAX, f32::min)
                    .max(0.0);
                let centred = usual.x.min(1.0 - usual.x) * 2.0 / largest.0;
                let tall = (usual.height * PERSON_TALL / largest.1)
                    .min(beside * 2.0 / largest.0)
                    // The person in the middle, not to a side with room
                    // beside them.
                    .min(centred.max(usual.height * PERSON_NEAR_SIDE / largest.1))
                    .max(usual.height * PERSON_LEAST / largest.1);
                let size =
                    ((tall * f32::from(WINDOW_STEPS)) as u16).clamp(SMALLEST_WINDOW, WINDOW_STEPS);
                let window = window_share(picture, shape, size);
                let lower = usual.height * UNDER_FACE;
                PaneView::Window(WindowWay {
                    size,
                    path: way_after(&face, range, window, |x, y| {
                        window_centred(window, x, y + lower)
                    }),
                })
            }
        }
    }

    /// Shot number `shot` in `two`, over all of its picture shot; a step
    /// closer to who speaks where `near`.
    fn two_views(&self, shot: usize, two: &TwoWindows, near: bool) -> [PaneView; 2] {
        let at = self.shots[shot].range.start + self.shots[shot].range.length() / 2;
        let [top, bottom] = two.split.shapes();
        [(two.top, top), (two.bottom, bottom)].map(|(pane, shape)| {
            let view = self.pane_view(shot, pane, shape);
            let face = match pane {
                Pane::Face(face) if self.shots[shot].speaking == Some(face) => {
                    self.shots[shot].faces[face].region_at(at)
                }
                Pane::Camera => {
                    let camera = self.camera_or_guess(shot);
                    let (x, y) = self.in_camera(camera, shot).unwrap_or((camera.x, camera.y));
                    Some(Region { x, y, ..camera })
                }
                _ => return view,
            };
            match view {
                PaneView::Window(way) if near => {
                    let share = window_share(self.picture, shape, way.size);
                    PaneView::Window(closer(&way, share, face, at))
                }
                view => view,
            }
        })
    }

    /// The face the one window of shot number `shot` is on, halfway into it.
    fn led_to(&self, shot: usize, pick: Option<ShotWindow>) -> Option<Region> {
        let one = &self.shots[shot];
        let face = match pick {
            Some(ShotWindow::Face(face)) if face < one.faces.len() => Some(face),
            _ => one.led_by(),
        };
        one.faces
            .get(face?)?
            .region_at(one.range.start + one.range.length() / 2)
    }
}

/// What is the same all through a stretch.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Set(Framing),
    Follow,
    Close(Framing),
    Near(Framing, CropPosition),
    /// The first turn of the picture shot, whom it is closer to, and the
    /// windows.
    Two(usize, Option<usize>, TwoWindows),
}

impl Timeline {
    /// Whether shots are shown in two windows where the user picked nothing.
    pub(crate) fn proposes_two(&self) -> bool {
        self.touches().two_windows
    }

    /// The windows shot number `shot` of `faces` is shown in, if two.
    pub fn two_in(&self, faces: &PieceFaces, shot: usize) -> Option<TwoWindows> {
        let starts = faces.shots.get(shot)?.range.start;
        faces.two_in(
            shot,
            self.windows().get(&starts).copied(),
            self.proposes_two(),
        )
    }

    /// Video item `index`, a stretch of the piece, as a frame of `aspect`
    /// shows it: one part after the other, each with one picture. A
    /// transition keeps the picture of its side all through.
    pub fn framed(
        &self,
        index: usize,
        aspect: AspectRatio,
        faces: &PieceFaces,
    ) -> Vec<FramedStretch> {
        let Some(item) = self.video().get(index) else {
            return Vec::new();
        };
        let framing = item.framing_in(aspect);
        let opens = item.source_start();
        if self.holds_still(index) {
            // One frame, looked at from where the window is on it.
            let shown = self.shown_at(faces, opens, framing, false);
            let picture = self.picture_of(faces, shown, opens, opens + min_length());
            return vec![FramedStretch {
                start: opens,
                duration: item.duration,
                picture: picture.held(),
            }];
        }
        let into = self.transition_into(index);
        let out = (index + 1 < self.video().len())
            .then(|| self.transition_into(index + 1))
            .flatten();
        let (before, head) = into.map_or((Duration::ZERO, 0), |t| {
            (t.cut - t.start, frame_at(t.end - t.cut))
        });
        let (after, tail) = out.map_or((Duration::ZERO, 0), |t| {
            (t.end - t.cut, frame_at(t.cut - t.start))
        });
        let frames = frame_at(item.duration).max(1);
        let near = self.close_ranges(item);
        let first_frame = |time: Duration| {
            let into = time.saturating_sub(opens);
            let frame = frame_at(into);
            frame + u64::from(frame_time(frame) + Duration::from_nanos(1) < into)
        };
        let marks = near
            .iter()
            .flat_map(|range| [range.start, range.end])
            .chain(faces.shots.iter().map(|shot| shot.range.start));
        let mut cuts: Vec<u64> = marks
            .filter(|time| *time > opens)
            .map(first_frame)
            .map(|frame| frame.clamp(head, frames.saturating_sub(tail).max(head)))
            .filter(|frame| *frame > 0 && *frame < frames)
            .chain([0, frames])
            .collect();
        cuts.sort_unstable();
        cuts.dedup();

        let shown = |from: u64, to: u64| {
            let middle = opens + (frame_time(from) + frame_time(to)) / 2;
            let is_near = (near.iter()).any(|r| r.start <= middle && middle < r.end);
            self.shown_at(faces, middle, framing, is_near)
        };
        let mut parts: Vec<(u64, u64, Shown)> = Vec::new();
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let shown = shown(from, to);
            match parts.last_mut() {
                Some(last) if last.2 == shown => last.1 = to,
                _ => parts.push((from, to, shown)),
            }
        }
        let last = parts.len().saturating_sub(1);
        let mut stretches: Vec<FramedStretch> = Vec::new();
        for (number, (from, to, shown)) in parts.into_iter().enumerate() {
            let start = opens + frame_time(from);
            let end = match to == frames {
                true => opens + item.duration,
                false => opens + frame_time(to),
            };
            // What a transition shows past the clip's ends.
            let first = match number {
                0 => start.saturating_sub(before),
                _ => start,
            };
            let until = if number == last { end + after } else { end };
            let picture = self.picture_of(faces, shown, first, until);
            if let (
                Some(FramedStretch {
                    duration,
                    picture:
                        FramedPicture::Two {
                            split,
                            top,
                            bottom,
                            text_above,
                        },
                    ..
                }),
                FramedPicture::Two {
                    split: other,
                    top: upper,
                    bottom: lower,
                    text_above: above,
                },
            ) = (stretches.last_mut(), &picture)
                && split == other
                && text_above == above
                && stand_still(top, upper)
                && stand_still(bottom, lower)
            {
                *duration += end - start;
                continue;
            }
            stretches.push(FramedStretch {
                start,
                duration: end - start,
                picture,
            });
        }
        stretches
    }

    /// What a frame of the piece at `at` shows, in a clip framed so.
    fn shown_at(&self, faces: &PieceFaces, at: Duration, framing: Framing, near: bool) -> Shown {
        if faces.shots.is_empty() {
            return match framing {
                Framing::Follow => Shown::Follow,
                framing => Shown::Set(framing),
            };
        }
        let shot = faces.shot_at(at);
        let two = (framing == Framing::Follow)
            .then(|| self.two_in(faces, shot))
            .flatten();
        if let Some(two) = two {
            let speaks = faces.shots[shot].speaking;
            let nearer = |pane: Pane| match pane {
                Pane::Camera => true,
                Pane::Face(face) => speaks == Some(face),
                Pane::Screen | Pane::Whole | Pane::At { .. } => false,
            };
            let closer_to = (near && (nearer(two.top) || nearer(two.bottom))).then_some(shot);
            return Shown::Two(faces.picture_shot(shot).start, closer_to, two);
        }
        match (framing, near) {
            (Framing::Follow, false) => Shown::Follow,
            (framing, false) => Shown::Set(framing),
            (Framing::Follow | Framing::Crop(_), true) => Shown::Close(framing),
            (Framing::Fit | Framing::Blur, true) => {
                let pick = self.windows().get(&faces.shots[shot].range.start).copied();
                let face = faces.led_to(shot, pick);
                let position = face.map_or(CropPosition::CENTER, |face| {
                    let step =
                        |place: f32| (place.clamp(0.0, 1.0) * f32::from(CROP_STEPS)).round() as u16;
                    CropPosition::new(step(face.x), step(face.y))
                });
                Shown::Near(framing, position)
            }
        }
    }

    fn picture_of(
        &self,
        faces: &PieceFaces,
        shown: Shown,
        start: Duration,
        end: Duration,
    ) -> FramedPicture {
        match shown {
            Shown::Set(framing) => FramedPicture::Set(framing),
            Shown::Follow => FramedPicture::Follow(faces.window_path(
                start,
                end,
                self.windows(),
                AspectRatio::Vertical,
            )),
            Shown::Near(framing, position) => FramedPicture::Near {
                size: CLOSER_SIZE,
                position,
                framing,
            },
            Shown::Close(framing) => {
                let share = window_share(faces.picture, (9, 16), WINDOW_STEPS);
                let path = spliced(faces.shots_in(start, end).map(|shot| {
                    let range = faces.shots[shot].range;
                    let pick = self.windows().get(&range.start).copied();
                    let path = match framing {
                        Framing::Crop(position) => vec![WindowPoint {
                            at: range.start,
                            position,
                        }],
                        _ => faces.window_in(shot, pick, AspectRatio::Vertical),
                    };
                    let way = WindowWay {
                        size: WINDOW_STEPS,
                        path,
                    };
                    let half = range.start + range.length() / 2;
                    let near = closer(&way, share, faces.led_to(shot, pick), half);
                    (range.start.max(start), range.end.min(end), near.path)
                }));
                FramedPicture::Close(WindowWay {
                    size: CLOSER_SIZE,
                    path,
                })
            }
            Shown::Two(turn, near, two) => {
                let shot = near.unwrap_or(turn);
                let [top, bottom] = faces.two_views(shot, &two, near.is_some());
                let part = |view: PaneView| match view {
                    PaneView::Window(way) => PaneView::Window(WindowWay {
                        size: way.size,
                        path: spliced([(start, end, way.path)].into_iter()),
                    }),
                    PaneView::Whole => PaneView::Whole,
                };
                FramedPicture::Two {
                    split: two.split,
                    top: part(top),
                    bottom: part(bottom),
                    text_above: two.text_above(),
                }
            }
        }
    }
}

/// Whether two views are one window that stands still.
fn stand_still(one: &PaneView, other: &PaneView) -> bool {
    match (one, other) {
        (PaneView::Whole, PaneView::Whole) => true,
        (PaneView::Window(one), PaneView::Window(other)) => {
            one.size == other.size
                && matches!((&one.path[..], &other.path[..]),
                    ([a], [b]) if a.position == b.position)
        }
        _ => false,
    }
}
