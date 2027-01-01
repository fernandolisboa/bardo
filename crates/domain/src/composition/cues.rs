//! Cues (docs/spec/composed-scenes.md § *Cues*): the word of a scene's
//! narration an element enters on, turned into a time by the narration's
//! word timings when the clip is made.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::WordTimings;
use crate::narration::key;

/// The most characters a cue's folded word keeps.
pub const MAX_CUE_WORD: usize = 40;

/// A word as a cue keeps it: lower case, accents and punctuation dropped,
/// at most [`MAX_CUE_WORD`] characters.
pub fn fold_word(word: &str) -> String {
    key(word).chars().take(MAX_CUE_WORD).collect()
}

/// The word of the scene's narration an element enters on: its index in
/// the scene's words, from 0, and the word as it was when the cue was set,
/// folded, so a cue that lands on another word is noticed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub at: usize,
    pub word: String,
}

impl Cue {
    /// A cue on word `at` of `words`; `None` past the last word.
    pub fn on(words: &SceneWords, at: usize) -> Option<Self> {
        words.0.get(at).map(|word| Self {
            at,
            word: word.word.clone(),
        })
    }

    /// Whether it still points at its word: the scene's word at its index
    /// still folds to its text. A cue that does not acts as none and asks
    /// to be picked again; it never moves to another word by itself.
    pub fn holds(&self, words: &SceneWords) -> bool {
        words
            .0
            .get(self.at)
            .is_some_and(|word| word.word == self.word)
    }

    /// When its word starts, from the scene's start, while it holds.
    pub fn time(&self, words: &SceneWords) -> Option<Duration> {
        self.holds(words).then(|| words.0[self.at].start)
    }

    /// The cue moved to the word at the same place of a version's
    /// narration (docs/spec/composed-scenes.md § *What travels*): word
    /// *k* of *n* becomes word *round(k·m/n)* of *m*, and takes that word's
    /// text. `None` when the version's scene has no word.
    pub fn moved(&self, from: usize, to: &SceneWords) -> Option<Self> {
        let m = to.len();
        if m == 0 {
            return None;
        }
        let n = from.max(1);
        let k = self.at.min(n - 1);
        // round(k·m/n), half up, on whole numbers; the last word at most.
        let at = ((2 * k * m + n) / (2 * n)).min(m - 1);
        Self::on(to, at)
    }
}

/// One word of a scene: folded, and when it starts from the scene's start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneWord {
    pub word: String,
    pub start: Duration,
}

/// A scene's words: the narration's words whose start lies in the scene's
/// time, in order, each folded, with when it starts from the scene's start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SceneWords(Vec<SceneWord>);

impl SceneWords {
    /// The words of `narration` (the text `timings` were made for) whose
    /// start lies in `start..end`.
    pub fn of(narration: &str, timings: &WordTimings, start: Duration, end: Duration) -> Self {
        Self(
            timings
                .as_slice()
                .iter()
                .filter(|timing| timing.start >= start && timing.start < end)
                .filter_map(|timing| {
                    let word = fold_word(narration.get(timing.text.clone())?);
                    Some(SceneWord {
                        word,
                        start: timing.start - start,
                    })
                })
                .collect(),
        )
    }

    pub fn new(words: Vec<SceneWord>) -> Self {
        Self(words)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn words(&self) -> &[SceneWord] {
        &self.0
    }

    /// The words of `narration` whose start lies in `start..end` as they
    /// are said, unfolded: what a form shows to pick a cue on. Word *k*
    /// here is word *k* of [`SceneWords::of`].
    pub fn said(
        narration: &str,
        timings: &WordTimings,
        start: Duration,
        end: Duration,
    ) -> Vec<String> {
        timings
            .as_slice()
            .iter()
            .filter(|timing| timing.start >= start && timing.start < end)
            .filter_map(|timing| narration.get(timing.text.clone()).map(str::to_owned))
            .collect()
    }
}

/// When the last of `entrances` has settled, from the scene's start: zero
/// when every element is in place from the first frame.
pub fn settled_at(entrances: &[Entrance]) -> Duration {
    entrances
        .iter()
        .map(|entrance| match entrance {
            Entrance::At { time, motion } => *time + motion.length(),
            Entrance::Settled => Duration::ZERO,
        })
        .max()
        .unwrap_or(Duration::ZERO)
}

/// How an element moves in: it slides or fades in, or it counts up or
/// grows (a key number that counts, a comparison's bar and its number).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementMotion {
    Entrance,
    Count,
}

impl ElementMotion {
    /// How long it moves.
    pub fn length(self) -> Duration {
        match self {
            ElementMotion::Entrance => ENTRANCE,
            ElementMotion::Count => COUNT,
        }
    }
}

/// How long an element takes to enter (ease-out cubic).
pub const ENTRANCE: Duration = Duration::from_millis(450);
/// How long a bar grows and a number counts.
pub const COUNT: Duration = Duration::from_millis(800);
/// How far apart elements with no cue enter, in the design's order.
pub const UNCUED_STEP: Duration = Duration::from_millis(150);
/// How long before the scene's end every element has settled.
pub const SETTLE: Duration = Duration::from_millis(300);

/// When one element enters, from the scene's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entrance {
    /// It starts moving at this time and settles `motion`'s length later.
    At {
        time: Duration,
        motion: ElementMotion,
    },
    /// The scene is too short for it to move and settle in time: it is in
    /// place from the first frame.
    Settled,
}

/// When each element of a composition enters, in the design's order, for
/// a scene `length` long whose words are `words`. A cue that holds is its
/// word's start; an element with none (or one that no longer holds)
/// enters with the scene, the uncued ones [`UNCUED_STEP`] apart. The late
/// cue rule then moves an entrance earlier, so that every element settles
/// [`SETTLE`] before the scene's end (never before its start), and a scene
/// too short for that shows the element settled: a number on screen is
/// never cut while counting.
pub fn entrances(
    elements: &[(Option<&Cue>, ElementMotion)],
    words: &SceneWords,
    length: Duration,
) -> Vec<Entrance> {
    let mut uncued = Duration::ZERO;
    elements
        .iter()
        .map(|(cue, motion)| {
            let wanted = match cue.and_then(|cue| cue.time(words)) {
                Some(time) => time,
                None => {
                    let time = uncued;
                    uncued += UNCUED_STEP;
                    time
                }
            };
            match length.checked_sub(motion.length() + SETTLE) {
                Some(latest) => Entrance::At {
                    time: wanted.min(latest),
                    motion: *motion,
                },
                None => Entrance::Settled,
            }
        })
        .collect()
}
