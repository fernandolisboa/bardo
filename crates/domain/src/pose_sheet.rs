//! Pose sheets (#823, `docs/spec/posed-characters.md`, ADR-0072): a World
//! character drawn once as a small set of poses, some with a few mouth
//! shapes, in one look. Composed scenes show them; nothing here is a
//! reference for a picture or clip model, as a reference picture is.
//!
//! The **first pose** (at rest) is drawn alone and every other pose from
//! it, never from another, so nothing drifts step by step; a **mouth** is
//! an edit of one kept pose. Every picture waits for the user before
//! anything is drawn from it.
//!
//! Pictures are numbered within their sheet, and a picture names the one
//! it was drawn from by that number: a copy of the character keeps the
//! numbers, so its pictures still say what they came from.

use std::fmt;
use std::time::SystemTime;

use crate::{
    ImageModelRef, JobId, Look, Provider, RepositoryError, VisualStyle, WorldItemId, floor_name_in,
};

uuid_id!(
    /// Identifies a character's pose sheet.
    PoseSheetId
);

uuid_id!(
    /// Identifies one picture of a pose sheet.
    PosePictureId
);

/// The most poses one sheet holds, the first one counted.
pub const MAX_POSES: usize = 12;

/// The size a pose is asked for: 3:4, tall, at 1K.
pub const POSE_SIZE: (u32, u32) = (864, 1_152);

/// What a pose is called in a composition. Never used again for another
/// pose of the same sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PoseKey {
    /// The first pose, which every other is drawn from.
    Rest,
    Explain,
    Point,
    Think,
    Surprise,
    Doubt,
    /// One the user described, by its number in the sheet (from 1).
    Own(u32),
}

impl PoseKey {
    /// Bardo's own poses.
    pub const LISTED: [PoseKey; 6] = [
        PoseKey::Rest,
        PoseKey::Explain,
        PoseKey::Point,
        PoseKey::Think,
        PoseKey::Surprise,
        PoseKey::Doubt,
    ];

    /// What the second step offers: drawn once the first pose is kept.
    pub const STARTING: [PoseKey; 3] = [PoseKey::Explain, PoseKey::Point, PoseKey::Think];

    /// The poses the third step offers mouths for.
    pub const SPEAKING: [PoseKey; 3] = [PoseKey::Rest, PoseKey::Explain, PoseKey::Point];

    /// The code it is stored and named under: `rest`, `own-2`.
    pub fn code(self) -> String {
        match self {
            PoseKey::Rest => "rest".into(),
            PoseKey::Explain => "explain".into(),
            PoseKey::Point => "point".into(),
            PoseKey::Think => "think".into(),
            PoseKey::Surprise => "surprise".into(),
            PoseKey::Doubt => "doubt".into(),
            PoseKey::Own(number) => format!("own-{number}"),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        if let Some(number) = code.strip_prefix("own-") {
            // One spelling per key: no sign, no leading zero.
            let own: u32 = number.parse().ok()?;
            return (own > 0 && own.to_string() == number).then_some(PoseKey::Own(own));
        }
        Self::LISTED.into_iter().find(|key| key.code() == code)
    }

    /// What Bardo asks one of its own poses to do; `None` for the user's.
    pub fn gesture(self) -> Option<&'static str> {
        Some(match self {
            PoseKey::Rest => {
                "Standing relaxed with both arms at the sides, a calm friendly look, mouth closed."
            }
            PoseKey::Explain => {
                "Explaining something: the right hand raised to chest height, palm open and up, \
                 eyebrows slightly raised, mouth closed in a slight smile."
            }
            PoseKey::Point => {
                "Pointing with the left arm stretched out to the side at something outside the \
                 picture, head turned a little toward it, mouth closed."
            }
            PoseKey::Think => {
                "Thinking: one hand on the chin, eyes looking up to one side, mouth closed."
            }
            PoseKey::Surprise => {
                "Surprised: both hands raised with open palms, eyes wide, eyebrows high, mouth \
                 closed tight."
            }
            PoseKey::Doubt => {
                "Doubtful: arms crossed over the chest, one eyebrow raised, head tilted a \
                 little, mouth closed and pulled to one side."
            }
            PoseKey::Own(_) => return None,
        })
    }

    /// Whether its head may turn away from the viewer, where a mouth was
    /// never tried: the button that draws one says so.
    pub fn turns_away(self) -> bool {
        matches!(self, PoseKey::Think | PoseKey::Doubt | PoseKey::Own(_))
    }
}

impl fmt::Display for PoseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code())
    }
}

/// An open shape of a pose's mouth; the closed one is the pose itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mouth {
    Small,
    Wide,
    Round,
}

impl Mouth {
    pub const ALL: [Mouth; 3] = [Mouth::Small, Mouth::Wide, Mouth::Round];

    /// The shapes the third step offers.
    pub const STARTING: [Mouth; 2] = [Mouth::Small, Mouth::Wide];

    pub fn code(self) -> &'static str {
        match self {
            Mouth::Small => "small",
            Mouth::Wide => "wide",
            Mouth::Round => "round",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mouth| mouth.code() == code)
    }

    fn shape(self) -> &'static str {
        match self {
            Mouth::Small => "the mouth a little open, as in the middle of a word",
            Mouth::Wide => "the mouth wide open, as on a loud \"ah\"",
            Mouth::Round => "the lips rounded into a small \"oh\"",
        }
    }
}

/// A place in a sheet: a pose, or one of its mouths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PoseSlot {
    pub pose: PoseKey,
    /// `None` for the pose itself.
    pub mouth: Option<Mouth>,
}

impl PoseSlot {
    /// The first pose.
    pub const FIRST: PoseSlot = PoseSlot::pose(PoseKey::Rest);

    pub const fn pose(pose: PoseKey) -> Self {
        Self { pose, mouth: None }
    }

    pub const fn mouth(pose: PoseKey, mouth: Mouth) -> Self {
        Self {
            pose,
            mouth: Some(mouth),
        }
    }

    /// The place its picture is drawn from: a mouth's pose, a pose's
    /// first pose, nothing for the first pose itself.
    pub fn drawn_from(self) -> Option<PoseSlot> {
        match (self.pose, self.mouth) {
            (pose, Some(_)) => Some(PoseSlot::pose(pose)),
            (PoseKey::Rest, None) => None,
            (_, None) => Some(PoseSlot::FIRST),
        }
    }

    /// The pictures the second step offers.
    pub fn second_step() -> Vec<PoseSlot> {
        PoseKey::STARTING.map(PoseSlot::pose).to_vec()
    }

    /// The pictures the third step offers.
    pub fn third_step() -> Vec<PoseSlot> {
        PoseKey::SPEAKING
            .into_iter()
            .flat_map(|pose| Mouth::STARTING.map(|mouth| PoseSlot::mouth(pose, mouth)))
            .collect()
    }
}

/// Why a pose of the user's own was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum OwnPoseError {
    #[error("the name is empty")]
    NameRequired,
    #[error("the name is too long")]
    NameTooLong,
    #[error("the gesture is empty")]
    GestureRequired,
    #[error("the gesture is too long")]
    GestureTooLong,
    /// The gesture, or the name, holds this name of the name floor.
    #[error("it holds a name of the name floor: {0}")]
    HoldsName(&'static str),
}

/// A pose the user described: its name on screen and its gesture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPose {
    number: u32,
    name: String,
    gesture: String,
}

impl OwnPose {
    /// In characters.
    pub const MAX_NAME_CHARS: usize = 40;
    /// In characters.
    pub const MAX_GESTURE_CHARS: usize = 300;

    /// Pose `number` of its sheet, each text made one line.
    pub fn new(number: u32, name: &str, gesture: &str) -> Result<Self, OwnPoseError> {
        let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, gesture) = (one_line(name), one_line(gesture));
        if name.is_empty() {
            return Err(OwnPoseError::NameRequired);
        }
        if name.chars().count() > Self::MAX_NAME_CHARS {
            return Err(OwnPoseError::NameTooLong);
        }
        if gesture.is_empty() {
            return Err(OwnPoseError::GestureRequired);
        }
        if gesture.chars().count() > Self::MAX_GESTURE_CHARS {
            return Err(OwnPoseError::GestureTooLong);
        }
        if let Some(held) = floor_name_in(&gesture).or_else(|| floor_name_in(&name)) {
            return Err(OwnPoseError::HoldsName(held));
        }
        Ok(Self {
            number,
            name,
            gesture,
        })
    }

    /// A stored pose, as it was saved: a name the floor gained since does
    /// not take a drawn pose away.
    pub fn restore(number: u32, name: String, gesture: String) -> Self {
        Self {
            number,
            name,
            gesture,
        }
    }

    pub fn key(&self) -> PoseKey {
        PoseKey::Own(self.number)
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn gesture(&self) -> &str {
        &self.gesture
    }
}

/// Where the figure stands in its picture, in pixels: what is under an
/// alpha of 16 counts as empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FigureMeasure {
    /// The picture's own size.
    pub width: u32,
    pub height: u32,
    /// The first row of the head.
    pub head_top: u32,
    /// The middle column of the head.
    pub head_middle: u32,
    pub head_width: u32,
    /// The row under the figure's last one.
    pub bottom: u32,
}

/// The part of a mouth's picture that is laid over its pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouthPatch {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What comparing a mouth's picture with its pose found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouthFound {
    /// Where the mouth is; `None` when nothing changed.
    pub patch: Option<MouthPatch>,
    /// What changed is not one patch in the head's part of the picture.
    pub doubtful: bool,
}

/// How far a pose is moved when it is shown, so its head sits where the
/// first pose's does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PoseShift {
    pub right: i32,
    pub down: i32,
}

impl FigureMeasure {
    /// How much a pose may differ from the first one, as a share of the
    /// picture's height or width.
    pub const TOLERANCE: f64 = 0.02;

    /// How far this figure is moved to stand where `first` does.
    pub fn shift_to(&self, first: &FigureMeasure) -> PoseShift {
        PoseShift {
            right: signed(first.head_middle) - signed(self.head_middle),
            down: signed(first.head_top) - signed(self.head_top),
        }
    }

    /// Whether this figure is the size and in the place of `first`, within
    /// the tolerance.
    pub fn matches(&self, first: &FigureMeasure) -> bool {
        let near = |a: u32, b: u32, side: u32| {
            f64::from(a.abs_diff(b)) <= f64::from(side) * Self::TOLERANCE
        };
        (self.width, self.height) == (first.width, first.height)
            && near(self.head_top, first.head_top, first.height)
            && near(self.bottom, first.bottom, first.height)
            && near(self.head_middle, first.head_middle, first.width)
            && near(self.head_width, first.head_width, first.width)
    }
}

fn signed(pixels: u32) -> i32 {
    i32::try_from(pixels).unwrap_or(i32::MAX)
}

/// A drawn picture of a sheet, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseDrawing {
    /// The file's name in the owner's world folder.
    pub file: String,
    pub provider: Provider,
    pub model: String,
    /// The whole prompt it was drawn from.
    pub prompt: String,
    /// The number of the picture it was drawn from; `None` for a first
    /// pose.
    pub from: Option<u32>,
    pub measure: FigureMeasure,
    /// For a mouth only.
    pub mouth: Option<MouthFound>,
}

/// What became of a picture that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoseState {
    /// The user kept it.
    Kept(PoseDrawing),
    /// It waits for the user.
    Waiting(PoseDrawing),
    /// The provider would not draw it, with what it said.
    Refused(String),
    /// Its answer was lost: it may have been drawn and charged.
    Lost(String),
}

/// One picture of a sheet: a pose or a mouth, drawn or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosePicture {
    pub id: PosePictureId,
    /// Its number in the sheet, higher than that of any picture there
    /// when it was asked for.
    pub number: u32,
    pub slot: PoseSlot,
    pub state: PoseState,
    /// When it was drawn, refused or lost.
    pub at: SystemTime,
    /// The job that asked for it; jobs may be cleaned up.
    pub job: Option<JobId>,
}

impl PosePicture {
    pub fn drawing(&self) -> Option<&PoseDrawing> {
        match &self.state {
            PoseState::Kept(drawing) | PoseState::Waiting(drawing) => Some(drawing),
            PoseState::Refused(_) | PoseState::Lost(_) => None,
        }
    }

    pub fn is_kept(&self) -> bool {
        matches!(self.state, PoseState::Kept(_))
    }

    pub fn is_waiting(&self) -> bool {
        matches!(self.state, PoseState::Waiting(_))
    }

    /// Refused, or its answer lost.
    pub fn is_missing(&self) -> bool {
        self.drawing().is_none()
    }
}

/// Why something of a sheet cannot be drawn, kept or added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum PoseSheetError {
    #[error("the first pose was not kept yet")]
    NoFirstPose,
    #[error("the pose {0} was not kept yet")]
    PoseNotKept(PoseKey),
    #[error("the sheet has no pose {0}")]
    UnknownPose(PoseKey),
    #[error("a sheet holds at most {MAX_POSES} poses")]
    TooManyPoses,
    /// The first pose goes only with its sheet.
    #[error("the first pose cannot be removed alone")]
    FirstPose,
    #[error(transparent)]
    Own(#[from] OwnPoseError),
}

/// A character's poses in one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseSheet {
    pub id: PoseSheetId,
    pub character: WorldItemId,
    /// Its number among the character's sheets, from 1.
    pub number: u32,
    pub look: Look,
    /// The user's own poses, by number.
    pub own: Vec<OwnPose>,
    /// How many own poses it ever had: a key is never used again.
    pub own_ever: u32,
    pub created_at: SystemTime,
    /// By number.
    pub pictures: Vec<PosePicture>,
}

impl PoseSheet {
    pub fn new(character: WorldItemId, number: u32, look: Look, now: SystemTime) -> Self {
        Self {
            id: PoseSheetId::new(),
            character,
            number,
            look,
            own: Vec::new(),
            own_ever: 0,
            created_at: now,
            pictures: Vec::new(),
        }
    }

    pub fn picture(&self, id: PosePictureId) -> Option<&PosePicture> {
        self.pictures.iter().find(|picture| picture.id == id)
    }

    /// The kept picture of `slot`.
    pub fn kept(&self, slot: PoseSlot) -> Option<&PosePicture> {
        self.pictures
            .iter()
            .find(|picture| picture.slot == slot && picture.is_kept())
    }

    /// The picture of `slot` that waits for the user.
    pub fn waiting(&self, slot: PoseSlot) -> Option<&PosePicture> {
        self.pictures
            .iter()
            .find(|picture| picture.slot == slot && picture.is_waiting())
    }

    /// The kept first pose.
    pub fn first(&self) -> Option<&PosePicture> {
        self.kept(PoseSlot::FIRST)
    }

    /// The model every later picture is drawn with: the kept first
    /// pose's, since another would draw another face.
    pub fn model(&self) -> Option<ImageModelRef> {
        let first = self.first()?.drawing()?;
        ImageModelRef::new(first.provider, &first.model).ok()
    }

    /// The number a new picture takes.
    pub fn next_number(&self) -> u32 {
        self.pictures
            .iter()
            .map(|picture| picture.number)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// The poses it has, drawn or only described, the first one first.
    pub fn poses(&self) -> Vec<PoseKey> {
        let mut poses: Vec<PoseKey> = self
            .pictures
            .iter()
            .map(|picture| picture.slot.pose)
            .chain(self.own.iter().map(OwnPose::key))
            .collect();
        poses.sort_unstable();
        poses.dedup();
        poses
    }

    pub fn own_pose(&self, key: PoseKey) -> Option<&OwnPose> {
        self.own.iter().find(|own| own.key() == key)
    }

    /// What the pose is asked to do.
    pub fn gesture(&self, key: PoseKey) -> Option<&str> {
        key.gesture()
            .or_else(|| self.own_pose(key).map(OwnPose::gesture))
    }

    /// The kept picture `slot` is drawn from (`None` for the first pose),
    /// or why it cannot be drawn yet.
    pub fn source(&self, slot: PoseSlot) -> Result<Option<&PosePicture>, PoseSheetError> {
        if self.gesture(slot.pose).is_none() {
            return Err(PoseSheetError::UnknownPose(slot.pose));
        }
        let Some(from) = slot.drawn_from() else {
            return Ok(None);
        };
        self.kept(from).map(Some).ok_or(match from {
            PoseSlot::FIRST => PoseSheetError::NoFirstPose,
            from => PoseSheetError::PoseNotKept(from.pose),
        })
    }

    /// Whether every one of `slots` may be drawn now: what each is drawn
    /// from is kept, and the sheet has room for their poses.
    pub fn can_draw(&self, slots: &[PoseSlot]) -> Result<(), PoseSheetError> {
        let mut poses = self.poses();
        for slot in slots {
            self.source(*slot)?;
            if !poses.contains(&slot.pose) {
                poses.push(slot.pose);
            }
        }
        match poses.len() > MAX_POSES {
            true => Err(PoseSheetError::TooManyPoses),
            false => Ok(()),
        }
    }

    /// Those of `slots` with no picture kept or waiting: what starting a
    /// step again draws.
    pub fn not_there(&self, slots: &[PoseSlot]) -> Vec<PoseSlot> {
        slots
            .iter()
            .copied()
            .filter(|slot| self.kept(*slot).is_none() && self.waiting(*slot).is_none())
            .collect()
    }

    /// Describes one more pose of the user's own, under a key never used
    /// before.
    pub fn describe_pose(&mut self, name: &str, gesture: &str) -> Result<PoseKey, PoseSheetError> {
        let own = OwnPose::new(self.own_ever + 1, name, gesture)?;
        // Counted with the first pose, drawn yet or not.
        let mut poses = self.poses();
        poses.retain(|pose| *pose != PoseKey::Rest);
        if poses.len() + 2 > MAX_POSES {
            return Err(PoseSheetError::TooManyPoses);
        }
        self.own_ever += 1;
        let key = own.key();
        self.own.push(own);
        Ok(key)
    }

    /// What keeping the waiting picture `id` takes out of the sheet: the
    /// one kept before in its place, what was refused or lost there, and
    /// with an old pose its mouths, which are patches of that exact
    /// picture. `None` when no such picture waits.
    pub fn dropped_by_keeping(&self, id: PosePictureId) -> Option<Vec<&PosePicture>> {
        let waiting = self.picture(id).filter(|picture| picture.is_waiting())?;
        let replaces_pose = waiting.slot.mouth.is_none() && self.kept(waiting.slot).is_some();
        Some(
            self.pictures
                .iter()
                .filter(|other| other.id != id)
                .filter(|other| {
                    other.slot == waiting.slot
                        || (replaces_pose
                            && other.slot.pose == waiting.slot.pose
                            && other.slot.mouth.is_some())
                })
                .collect(),
        )
    }

    /// The sheet as it is once `picture`, drawn for one of its places, is
    /// in use there: in place of the one kept before, whose mouths go with
    /// it when it was a pose.
    pub fn with_in_use(mut self, picture: &PosePicture) -> Self {
        let Some(drawing) = picture.drawing().cloned() else {
            return self;
        };
        let replaces_pose = picture.slot.mouth.is_none() && self.kept(picture.slot).is_some();
        self.pictures.retain(|other| {
            other.slot != picture.slot
                && !(replaces_pose
                    && other.slot.pose == picture.slot.pose
                    && other.slot.mouth.is_some())
        });
        self.pictures.push(PosePicture {
            state: PoseState::Kept(drawing),
            ..picture.clone()
        });
        self
    }

    /// What removing `pose` takes out: its pictures and its mouths.
    pub fn dropped_by_removing(&self, pose: PoseKey) -> Result<Vec<&PosePicture>, PoseSheetError> {
        if pose == PoseKey::Rest {
            return Err(PoseSheetError::FirstPose);
        }
        if !self.poses().contains(&pose) {
            return Err(PoseSheetError::UnknownPose(pose));
        }
        Ok(self
            .pictures
            .iter()
            .filter(|picture| picture.slot.pose == pose)
            .collect())
    }

    /// Whether `picture` is a pose drawn from a first pose other than the
    /// one kept now (*Drawn from an older first pose*).
    pub fn older_first_pose(&self, picture: &PosePicture) -> bool {
        let (Some(first), Some(drawing)) = (self.first(), picture.drawing()) else {
            return false;
        };
        picture.slot.drawn_from() == Some(PoseSlot::FIRST)
            && picture.slot.mouth.is_none()
            && drawing.from != Some(first.number)
    }

    /// Whether the character reads otherwise than when its first pose was
    /// drawn (*Drawn from an older description*).
    pub fn older_description(&self, appearance: &str) -> bool {
        self.first()
            .and_then(PosePicture::drawing)
            .is_some_and(|first| {
                !first
                    .prompt
                    .contains(&format!("\n{}\n", figure_only(appearance)))
            })
    }

    /// Whether `picture` is a pose that does not stand as the first one
    /// does (*Not the same size as the first pose*).
    pub fn not_the_same_size(&self, picture: &PosePicture) -> bool {
        let (Some(first), Some(drawing)) = (
            self.first().and_then(PosePicture::drawing),
            picture.drawing(),
        ) else {
            return false;
        };
        picture.slot.mouth.is_none()
            && picture.slot != PoseSlot::FIRST
            && !drawing.measure.matches(&first.measure)
    }
}

/// How every pose is framed: Bardo's, and the same for each, so poses
/// come back in the same place. It says nothing of what is behind the
/// figure: the provider's page warns that naming a ground leaves fringes.
const FRAMING: &str = "One character alone, shown from the knees up, centered, facing the viewer, \
     the head near the top of the picture with a little room above it. Nothing else in the \
     picture: no props beyond what the character holds, no text, no border.";

/// The words of a drawing prompt that name what is behind a figure.
const GROUND_WORDS: [&str; 7] = [
    "background",
    "backgrounds",
    "backdrop",
    "backdrops",
    "fundo",
    "fundos",
    "scenery",
];

/// The words that lead from a figure to what is behind it: *a fox on a
/// white background* loses what follows *a fox*, and *a red scarf and a
/// white background* only the background.
const LEADS_TO_GROUND: [&str; 16] = [
    "on", "against", "over", "with", "in", "before", "and", "sobre", "contra", "com", "em", "num",
    "numa", "no", "diante", "e",
];

/// The words that go on about the ground just named: *a background of
/// mountains*.
const GOES_ON: [&str; 10] = [
    "of", "with", "in", "is", "and", "de", "com", "em", "e", "the",
];

/// `text` without what it says is behind the figure: notes and
/// descriptions are written for whole scenes, and a pose is drawn on
/// nothing. A clause that is all about it goes whole.
pub fn figure_words(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut cut = false;
    for clause in text.split_inclusive([',', ';', '.', '\n']) {
        let Some((before, after)) = around_the_ground(clause) else {
            kept.push_str(clause);
            continue;
        };
        cut = true;
        let end = clause.chars().last().filter(|c| ",;.\n".contains(*c));
        let (before, after) = (before.trim_end(), after.trim());
        if before.trim().is_empty() && after.is_empty() {
            // The clause before it now ends the sentence.
            if let Some(end @ ('.' | '\n')) = end {
                kept.truncate(kept.trim_end_matches([',', ';', ' ']).len());
                if !kept.is_empty() && !kept.ends_with(['.', '\n']) {
                    kept.push(end);
                }
            }
        } else {
            kept.push_str(before);
            if !after.is_empty() {
                if !kept.is_empty() && !kept.ends_with([' ', '\n']) {
                    kept.push(' ');
                }
                kept.push_str(after);
            }
            kept.extend(end);
        }
    }
    match cut {
        true => kept.trim().trim_end_matches([',', ';']).to_owned(),
        false => kept,
    }
}

/// [`figure_words`] of a text that says what is drawn, a description or a
/// gesture: one that would be left with nothing is taken as it is, since
/// drawing no one in particular would be paid for all the same.
fn figure_only(text: &str) -> String {
    let words = figure_words(text);
    match words.trim().is_empty() {
        true => text.to_owned(),
        false => words,
    }
}

/// What `clause` says before and after it names what is behind the
/// figure; `None` when it does not name it.
fn around_the_ground(clause: &str) -> Option<(&str, &str)> {
    let mut leads_at = 0;
    let mut at = 0;
    for word in clause.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let plain = word
            .trim_end_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if GROUND_WORDS.contains(&plain.as_str()) {
            let after = clause[at + word.len()..].trim_end_matches([',', ';', '.', '\n']);
            return Some((&clause[..leads_at], on_the_figure(after)));
        }
        if LEADS_TO_GROUND.contains(&plain.as_str()) {
            leads_at = at;
        }
        at += word.len();
    }
    None
}

/// `after`, the rest of a clause that named the ground, when it is about
/// the figure again (*white background portrait of a woman*) and not more
/// of the ground (*background of mountains*, *background fully blurred*).
fn on_the_figure(after: &str) -> &str {
    let mut words = after.split_whitespace();
    let first = words.next().unwrap_or_default().to_lowercase();
    let more_of_it = GOES_ON.contains(&first.as_str());
    match !more_of_it && words.count() >= 2 && around_the_ground(after).is_none() {
        true => after,
        false => "",
    }
}

/// How a figure alone is drawn in `style`: the style's text without the
/// ground some of them name.
fn figure_style(style: VisualStyle) -> String {
    match style {
        VisualStyle::Manga => "Manga illustration: black ink line art, screentone shading, \
             hatching, high contrast, no color, no panels or speech bubbles."
            .into(),
        VisualStyle::ComicBook => "Comic book illustration: bold inked outlines, halftone dot \
             shading, strong saturated colors, no panels, speech bubbles or captions."
            .into(),
        VisualStyle::PencilSketch => "Pencil sketch: graphite line drawing, cross-hatched \
             shading, visible construction lines, monochrome."
            .into(),
        VisualStyle::InkDrawing => "Ink drawing: black pen and brush, confident lines of varied \
             weight, stippling and hatching for tone, no color."
            .into(),
        VisualStyle::Isometric => "Isometric illustration: tidy simplified details, clean \
             geometric shapes, soft even light."
            .into(),
        VisualStyle::ClayStopMotion => "Clay stop-motion figure: handmade modeling clay, \
             visible fingerprints and tool marks, soft studio lighting."
            .into(),
        VisualStyle::Chalkboard => "Chalk drawing: white and colored chalk lines, hand-drawn, \
             smudges and chalk dust inside the figure, no writing, numbers or diagrams, no \
             photographic elements."
            .into(),
        style => figure_words(style.prompt()),
    }
}

/// The lines that say how the figure is drawn in `look`.
fn look_line(look: &Look) -> Option<String> {
    let line = match look {
        Look::Style(style) => figure_style(*style),
        Look::Learned(learned) => figure_words(learned.line()),
        Look::Notes { notes, .. } => {
            let notes = figure_words(notes);
            match notes.trim().is_empty() {
                true => return None,
                false => format!("Draw it in the look of these aesthetic notes: {notes}"),
            }
        }
    };
    (!line.trim().is_empty()).then_some(line)
}

impl PoseSheet {
    /// The whole prompt the picture of `slot` is drawn from, for a
    /// character that reads `appearance`. `portrait`: the first pose is
    /// sent with the character's portrait. `None` for a pose the sheet
    /// does not have.
    pub fn prompt(&self, slot: PoseSlot, appearance: &str, portrait: bool) -> Option<String> {
        if let Some(mouth) = slot.mouth {
            return Some(format!(
                "This exact picture again, unchanged in every detail, with the same pose, size \
                 and position, except for the mouth: {}. Change nothing else.",
                mouth.shape()
            ));
        }
        let gesture = figure_only(self.gesture(slot.pose)?);
        let opening = match (slot, portrait) {
            (PoseSlot::FIRST, false) => gesture,
            (PoseSlot::FIRST, true) => format!(
                "The attached picture shows the character's face. Draw the same person, with \
                 the same face, hair and colors, in this pose: {gesture}"
            ),
            _ => format!(
                "The attached picture shows the character. Draw the same character again, with \
                 the same face, proportions, clothes, colors and drawing style, at the same \
                 size and from the same distance, in a new pose: {gesture}"
            ),
        };
        let lines = [
            Some(opening),
            look_line(&self.look),
            Some(figure_only(appearance)),
            Some(FRAMING.to_owned()),
        ];
        Some(lines.into_iter().flatten().collect::<Vec<_>>().join("\n"))
    }
}

/// The pose sheets of the world's characters.
pub trait PoseSheetRepository: Send + Sync {
    /// The character's sheets, with their pictures, by number.
    fn pose_sheets(&self, character: WorldItemId) -> Result<Vec<PoseSheet>, RepositoryError>;

    /// Adds the sheet with everything it holds.
    fn add_pose_sheet(&self, sheet: &PoseSheet) -> Result<(), RepositoryError>;

    /// Saves the sheet's own poses and how many it ever had.
    fn save_own_poses(&self, sheet: &PoseSheet) -> Result<(), RepositoryError>;

    /// Adds a picture to `sheet` and returns the files of those it takes
    /// the place of: at the same place of the sheet, what waits when it
    /// waits too, and what was refused or lost. One refused leaves what
    /// waits, and what is kept always stays.
    fn save_pose_picture(
        &self,
        sheet: &PoseSheet,
        picture: &PosePicture,
    ) -> Result<Vec<String>, RepositoryError>;

    /// Keeps the waiting picture and removes `dropped`, both or neither.
    fn keep_pose_picture(
        &self,
        picture: PosePictureId,
        dropped: &[PosePictureId],
    ) -> Result<(), RepositoryError>;

    /// Removes these pictures, all or none.
    fn remove_pose_pictures(&self, pictures: &[PosePictureId]) -> Result<(), RepositoryError>;

    /// Removes the sheet with its pictures.
    fn remove_pose_sheet(&self, sheet: PoseSheetId) -> Result<(), RepositoryError>;
}

#[cfg(test)]
#[path = "pose_sheet_tests.rs"]
mod tests;
