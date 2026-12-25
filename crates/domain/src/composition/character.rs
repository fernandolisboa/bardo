//! The design `character` (#825, docs/spec/posed-characters.md): a posed
//! character of the World with a title and a few lines. Its poses change
//! on words, a track of cues beside the texts', and its mouth follows the
//! narration.

use std::time::Duration;

use crate::{Mouth, PoseKey, PoseSheetId, ReferencePictureId, WordTimings};

use super::{Cue, Line, SceneWords};

/// What a character's scene shows beside its title and footnote. It names
/// a sheet and poses, never a file: whether they exist is asked when the
/// scene is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosedCharacter {
    pub sheet: PoseSheetId,
    /// The first shows from the scene's start and has no cue; each of the
    /// others has one.
    pub poses: Vec<ShownPose>,
    /// Off when the narrator is not this character: the mouth stays
    /// closed.
    pub speaks: bool,
    pub stand: Stand,
    /// Mirrored, in the whole scene.
    pub flip: bool,
    /// A place's reference picture; `None` for the graphics' ground.
    pub backdrop: Option<ReferencePictureId>,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPose {
    pub pose: PoseKey,
    pub cue: Option<Cue>,
}

/// The side a character stands on when its scene has a text. With none it
/// stands in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Stand {
    #[default]
    Left,
    Right,
}

impl Stand {
    pub fn code(self) -> &'static str {
        match self {
            Stand::Left => "left",
            Stand::Right => "right",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [Stand::Left, Stand::Right]
            .into_iter()
            .find(|stand| stand.code() == code)
    }
}

impl PosedCharacter {
    /// Moves the poses' cues to a version's scene: of two that land on one
    /// word the later stays, and one with no word to land on goes. The
    /// first shown keeps none.
    pub(super) fn move_pose_cues(&mut self, from: usize, to: &SceneWords) {
        let mut moved: Vec<ShownPose> = Vec::with_capacity(self.poses.len());
        for (index, mut shown) in std::mem::take(&mut self.poses).into_iter().enumerate() {
            if index > 0 {
                let Some(cue) = shown.cue.and_then(|cue| cue.moved(from, to)) else {
                    continue;
                };
                if moved
                    .last()
                    .and_then(|last| last.cue.as_ref())
                    .is_some_and(|last| last.at == cue.at)
                {
                    moved.pop();
                }
                shown.cue = Some(cue);
            }
            moved.push(shown);
        }
        self.poses = moved;
    }

    /// The poses with the one at `index` left out: when it was the first,
    /// the next takes its place and loses its cue. The last one stays.
    pub fn without_pose(mut self, index: usize) -> Self {
        if self.poses.len() > 1 && index < self.poses.len() {
            self.poses.remove(index);
            self.poses[0].cue = None;
        }
        self
    }
}

/// How long a pose stays on screen at least.
pub const LEAST_POSE: Duration = Duration::from_millis(500);

/// A pose on screen, from this moment of the scene until the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoseAt {
    pub at: Duration,
    pub pose: PoseKey,
}

/// What is on screen when, in a scene `length` long: each pose enters on
/// its word, after the one before it had its [`LEAST_POSE`], and one that
/// would have less than that before the scene ends is not shown. A cue
/// that no longer holds leaves the pose before it on screen.
pub fn poses_on_screen(
    character: &PosedCharacter,
    words: &SceneWords,
    length: Duration,
) -> Vec<PoseAt> {
    let mut shown: Vec<PoseAt> = Vec::with_capacity(character.poses.len());
    for pose in &character.poses {
        let Some(last) = shown.last() else {
            shown.push(PoseAt {
                at: Duration::ZERO,
                pose: pose.pose,
            });
            continue;
        };
        let Some(time) = pose.cue.as_ref().and_then(|cue| cue.time(words)) else {
            continue;
        };
        let at = time.max(last.at + LEAST_POSE);
        // The same pose again is no change of picture.
        if last.pose != pose.pose && at + LEAST_POSE <= length {
            shown.push(PoseAt {
                at,
                pose: pose.pose,
            });
        }
    }
    shown
}

/// A word as the narration says it, from the scene's start. One that began
/// before the scene starts at zero but is measured from its own start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpokenWord {
    pub text: String,
    /// In milliseconds from the scene's start; negative for a word that
    /// began before it.
    pub start: i64,
    pub end: i64,
}

impl SpokenWord {
    /// The words of `narration` heard in `start..end`, with their times.
    pub fn heard(
        narration: &str,
        timings: &WordTimings,
        start: Duration,
        end: Duration,
    ) -> Vec<Self> {
        let millis = |time: Duration| i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        timings
            .as_slice()
            .iter()
            .filter(|timing| timing.start < end && timing.end > start)
            .filter_map(|timing| {
                Some(Self {
                    text: narration.get(timing.text.clone())?.to_owned(),
                    start: millis(timing.start) - millis(start),
                    end: millis(timing.end) - millis(start),
                })
            })
            .collect()
    }
}

/// How many times a second the mouth may change, as drawn animation does:
/// faster reads as flicker.
pub const MOUTH_STEPS_PER_SECOND: u32 = 12;

/// How many levels of the narration's loudness there are in a second.
pub const LEVELS_PER_SECOND: u32 = 60;

/// The mouth from this moment of the scene until the next step; `None`
/// when it is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouthStep {
    pub at: Duration,
    pub mouth: Option<Mouth>,
}

/// The shapes a word opens the mouth into, one per group of vowels: `a`
/// wide, `o` and `u` rounded, the others a little open. A word written
/// with none (*hmm*, a number) opens it a little, once.
pub fn syllables(word: &str) -> Vec<Mouth> {
    let mut shapes = Vec::new();
    let mut in_group = false;
    for letter in word.chars().flat_map(char::to_lowercase) {
        let shape = match letter {
            'a' | 'á' | 'à' | 'â' | 'ã' | 'ä' => Some(Mouth::Wide),
            'o' | 'ó' | 'ô' | 'õ' | 'ö' | 'u' | 'ú' | 'ü' | 'ù' | 'û' | 'œ' => {
                Some(Mouth::Round)
            }
            'e' | 'é' | 'ê' | 'è' | 'ë' | 'i' | 'í' | 'ï' | 'î' | 'y' | 'æ' => {
                Some(Mouth::Small)
            }
            _ => None,
        };
        if let (Some(shape), false) = (shape, in_group) {
            shapes.push(shape);
        }
        in_group = shape.is_some();
    }
    if shapes.is_empty() {
        shapes.push(Mouth::Small);
    }
    shapes
}

/// The mouth `words` ask for at `at` milliseconds.
fn by_words(words: &[SpokenWord], at: f64) -> Option<Mouth> {
    let word = words
        .iter()
        .find(|word| at >= word.start as f64 && at < word.end as f64)?;
    let shapes = syllables(&word.text);
    let length = (word.end - word.start).max(1) as f64;
    let place = (at - word.start as f64) / length * shapes.len() as f64;
    let shape = shapes[(place as usize).min(shapes.len() - 1)];
    // Open for the vowel, half closed on the way to the next one.
    match (place.fract() < 0.6, shape) {
        (true, shape) => Some(shape),
        (false, Mouth::Small) => None,
        (false, _) => Some(Mouth::Small),
    }
}

/// The mouth through a scene `length` long, a step where it changes, the
/// first at zero. `levels` is the loudness of the narration from the
/// scene's start, [`LEVELS_PER_SECOND`] of them, each from 0 to 1 against
/// the loud end of the whole file. With no `words` (a narration that has
/// no timings) the loudness opens it alone.
pub fn mouth_steps(
    words: Option<&[SpokenWord]>,
    levels: &[f32],
    length: Duration,
) -> Vec<MouthStep> {
    let steps = (length.as_millis() * u128::from(MOUTH_STEPS_PER_SECOND)).div_ceil(1_000);
    let mut track: Vec<MouthStep> = Vec::new();
    for step in 0..u32::try_from(steps).unwrap_or(u32::MAX).max(1) {
        let middle = (f64::from(step) + 0.5) * 1_000.0 / f64::from(MOUTH_STEPS_PER_SECOND);
        // The loudest of the step, so a short syllable is not missed.
        let each = (LEVELS_PER_SECOND / MOUTH_STEPS_PER_SECOND) as usize;
        let level = levels
            .iter()
            .skip(step as usize * each)
            .take(each)
            .copied()
            .fold(0.0, f32::max);
        let mouth = match words {
            Some(words) => match by_words(words, middle) {
                Some(_) if level < 0.10 => None,
                Some(Mouth::Wide) if level < 0.45 => Some(Mouth::Small),
                mouth => mouth,
            },
            None if level < 0.12 => None,
            None if level < 0.5 => Some(Mouth::Small),
            None => Some(Mouth::Wide),
        };
        if track.last().is_none_or(|last| last.mouth != mouth) {
            track.push(MouthStep {
                at: Duration::from_secs_f64(f64::from(step) / f64::from(MOUTH_STEPS_PER_SECOND)),
                mouth,
            });
        }
    }
    track
}

/// The nearest shape among those a pose has: rounded and wide become a
/// little open, and a little open becomes closed.
pub fn nearest_mouth(wanted: Mouth, has: impl Fn(Mouth) -> bool) -> Option<Mouth> {
    [wanted, Mouth::Small].into_iter().find(|mouth| has(*mouth))
}
