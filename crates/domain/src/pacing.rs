//! The pacing check (#475): the stretches of a cut where the picture does
//! not change. A cut to another picture changes it, and so does a clip that
//! plays, a motion over a still, a transition and an element of a composed
//! scene coming in. What is left stands still, and past the limit Edit and
//! the render review list it with its time. It never blocks.
//!
//! Measured from the cut alone, with no model and no cost. Left out: a scene
//! with nothing to show, which other checks name, and end cards, which stand
//! still to be read.

use std::time::Duration;

use crate::{
    Entrance, Finish, Framing, Timeline, VideoFormat, VideoItem, VideoMeasures, VideoSource,
    frame_at,
};

/// How long one picture may stay unchanged before the check lists it, in
/// whole seconds. Bardo's rule of thumb until the user changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StillLimit(u8);

impl StillLimit {
    pub const MIN: u8 = 2;
    pub const MAX: u8 = 30;

    /// The nearest limit the form offers to `seconds`.
    pub fn new(seconds: i64) -> Self {
        Self(seconds.clamp(Self::MIN.into(), Self::MAX.into()) as u8)
    }

    pub fn seconds(self) -> u8 {
        self.0
    }

    pub fn duration(self) -> Duration {
        Duration::from_secs(self.0.into())
    }
}

/// The limit of each video format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StillLimits {
    pub short: StillLimit,
    pub long: StillLimit,
}

impl Default for StillLimits {
    fn default() -> Self {
        Self {
            short: StillLimit(5),
            long: StillLimit(10),
        }
    }
}

impl StillLimits {
    pub fn of(self, format: VideoFormat) -> StillLimit {
        match format {
            VideoFormat::Short => self.short,
            VideoFormat::Long => self.long,
        }
    }

    pub fn with(mut self, format: VideoFormat, limit: StillLimit) -> Self {
        match format {
            VideoFormat::Short => self.short = limit,
            VideoFormat::Long => self.long = limit,
        }
        self
    }
}

/// The limit a learned style gives: the median shot measured in its
/// reference videos, the middle one of several, within the limits a user
/// may set. `None` when none of them was measured, as a link never is.
pub fn style_still_limit<'a>(
    measures: impl IntoIterator<Item = &'a VideoMeasures>,
) -> Option<Duration> {
    let mut shots: Vec<Duration> = measures
        .into_iter()
        .map(|measures| measures.median_shot)
        .filter(|shot| !shot.is_zero())
        .collect();
    shots.sort_unstable();
    let middle = match shots.len() {
        0 => return None,
        n if n % 2 == 1 => shots[n / 2],
        n => (shots[n / 2 - 1] + shots[n / 2]) / 2,
    };
    Some(middle.clamp(
        Duration::from_secs(StillLimit::MIN.into()),
        Duration::from_secs(StillLimit::MAX.into()),
    ))
}

/// A stretch of the cut where the picture does not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StillStretch {
    /// Where it starts on the timeline.
    pub at: Duration,
    pub length: Duration,
}

impl StillStretch {
    pub fn end(&self) -> Duration {
        self.at + self.length
    }

    /// Whether the picture shown at `time` is one of it. Told by frames, as
    /// a playhead is: an element of a composed scene settles between two,
    /// and a playhead sent there stands on the first.
    pub fn holds(&self, time: Duration) -> bool {
        (frame_at(self.at)..frame_at(self.end())).contains(&frame_at(time))
    }
}

/// What stands still: two stretches of the same picture, one right after
/// the other, are one, as when a still is split in two.
#[derive(Debug, Clone, PartialEq)]
enum Held {
    Picture(String),
    /// A frame of a clip, by where it is in the clip.
    Frame {
        file: String,
        at: Duration,
        blurred: bool,
    },
    /// A composed clip once this many of its moves are over.
    Composed {
        file: String,
        moves: usize,
    },
}

/// One item's picture, standing still from `from` to `to` on the timeline.
struct Hold {
    from: Duration,
    to: Duration,
    held: Held,
    framing: Framing,
    finish: Finish,
}

impl Timeline {
    /// Every stretch longer than `limit`, to the tenth of a second, where
    /// the picture does not change, in order. `entrances` gives when the
    /// elements of a composed scene come in, by its index in the plan.
    pub fn still_stretches(
        &self,
        limit: Duration,
        entrances: impl Fn(usize) -> Option<Vec<Entrance>>,
    ) -> Vec<StillStretch> {
        let mut stretches: Vec<StillStretch> = Vec::new();
        let mut last: Option<Hold> = None;
        let mut keep = |hold: &Hold| {
            let length = hold.to - hold.from;
            if over(length, limit) {
                stretches.push(StillStretch {
                    at: hold.from,
                    length,
                });
            }
        };
        for index in 0..self.video().len() {
            for hold in self.holds(index, &entrances) {
                match &mut last {
                    Some(before)
                        if before.to == hold.from
                            && before.held == hold.held
                            && before.framing == hold.framing
                            && before.finish == hold.finish =>
                    {
                        before.to = hold.to;
                    }
                    _ => {
                        if let Some(before) = last.replace(hold) {
                            keep(&before);
                        }
                    }
                }
            }
        }
        if let Some(before) = &last {
            keep(before);
        }
        // Sound that outlasts the pictures plays over black.
        let black = self.video_end() + self.end_card_time();
        let left = self.duration().saturating_sub(black);
        if !self.video().is_empty() && over(left, limit) {
            stretches.push(StillStretch {
                at: black,
                length: left,
            });
        }
        stretches
    }

    /// Where video item `index` stands still, transitions left out.
    fn holds(
        &self,
        index: usize,
        entrances: &impl Fn(usize) -> Option<Vec<Entrance>>,
    ) -> Vec<Hold> {
        let item = &self.video()[index];
        // An ad's end card is there to be read.
        if item.scene().is_some() && item.scene() == self.card {
            return Vec::new();
        }
        let opens = self
            .transition_into(index)
            .map_or(item.at, |transition| transition.end);
        let closes = (index + 1 < self.video().len())
            .then(|| self.transition_into(index + 1))
            .flatten()
            .map_or(item.end(), |transition| transition.start);
        let blurred = self.is_blurred(index);
        let still = |held| vec![(Duration::ZERO, None, held)];
        // From when to when in the clip's own time; `None` to its end.
        let spans: Vec<(Duration, Option<Duration>, Held)> = match &item.source {
            VideoSource::Missing => Vec::new(),
            VideoSource::Still(_) if item.played_motion().is_some() => Vec::new(),
            VideoSource::Still(file) => still(Held::Picture(file.clone())),
            VideoSource::Clip { file, .. } if self.holds_still(index) => still(Held::Frame {
                file: file.clone(),
                at: item.start,
                blurred,
            }),
            VideoSource::Clip { file, length, .. } => {
                match item.scene().and_then(entrances) {
                    Some(entrances) => between_moves(&entrances)
                        .into_iter()
                        .map(|(from, to, moves)| {
                            let file = file.clone();
                            (from, to, Held::Composed { file, moves })
                        })
                        .collect(),
                    // A piece cut past the clip's end holds its last frame.
                    None => vec![(
                        *length,
                        None,
                        Held::Frame {
                            file: file.clone(),
                            at: *length,
                            blurred,
                        },
                    )],
                }
            }
        };
        let on_timeline = |time: Duration| (item.at + time).saturating_sub(starts_at(item));
        spans
            .into_iter()
            .map(|(from, to, held)| Hold {
                from: on_timeline(from).max(opens),
                to: to.map_or(closes, |to| on_timeline(to).min(closes)),
                held,
                framing: item.framing_in(self.aspect()),
                finish: self.clip_finish(index),
            })
            .filter(|hold| hold.from < hold.to)
            .collect()
    }
}

/// Whether `length` is over `limit` as both are shown, to the tenth of a
/// second: a stretch that reads the same as the limit is not listed.
fn over(length: Duration, limit: Duration) -> bool {
    let tenths = |length: Duration| (length.as_millis() + 50) / 100;
    tenths(length) > tenths(limit)
}

/// Where in its own time `item` starts; a still has none.
fn starts_at(item: &VideoItem) -> Duration {
    if item.has_source_time() {
        item.start
    } else {
        Duration::ZERO
    }
}

/// Where nothing moves in a composed clip: from when, to when (`None` to
/// its end), and how many moves came before.
fn between_moves(entrances: &[Entrance]) -> Vec<(Duration, Option<Duration>, usize)> {
    let mut moves: Vec<(Duration, Duration)> = entrances
        .iter()
        .filter_map(|entrance| match entrance {
            Entrance::At { time, motion } => Some((*time, *time + motion.length())),
            Entrance::Settled => None,
        })
        .collect();
    moves.sort_unstable();
    let mut still = Vec::new();
    let mut from = Duration::ZERO;
    for (index, (starts, settles)) in moves.iter().enumerate() {
        if *starts > from {
            still.push((from, Some(*starts), index));
        }
        from = from.max(*settles);
    }
    still.push((from, None, moves.len()));
    still
}
