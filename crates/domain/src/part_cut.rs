//! Narrated parts in a highlight's cut (#715, `docs/spec/highlights.md`,
//! *The channel's own part*): an opening or a closing is an item of the
//! picture track that shows the piece and is heard in the narrator's voice.
//!
//! It is as long as its reading and moves whole: nothing trims it or cuts it
//! in two. What it shows is never written down either, because it depends on
//! the clip beside it: an opening holds the first frame of the clip after
//! it, wherever that clip starts by now.
//!
//! A cut remembers which reading of each part it took. A part read again is
//! taken again, in the place of the one before; one the user took out of the
//! cut stays out until it is read again or put back.
//!
//! The words of a part have times of their own, far past any piece's
//! ([`slot`]): captions, snapping and ducking then find them as they find
//! the piece's, and never one in the place of the other.

use std::sync::Arc;
use std::time::Duration;

use crate::timeline::CutPiece;
use crate::{
    AudioItem, Captions, CutTracks, Edit, ExcerptSound, Framing, NarratedPart, PartBackdrop,
    PartPlace, Picture, ReadWord, Timeline, VideoItem, frame_at, frame_time, min_length,
};

/// How far apart the times of the piece and of each part are: longer than
/// any video.
const SLOT: Duration = Duration::from_secs(24 * 60 * 60);
/// What is left of silence after a part's last word, so the voices do not
/// run into each other.
const TAIL: Duration = Duration::from_millis(250);

/// Where the times of the part at `place` start.
fn slot(place: PartPlace) -> Duration {
    match place {
        PartPlace::Opening => SLOT,
        PartPlace::Closing => SLOT * 2,
    }
}

/// Where the last of the times ends.
const LAST: Duration = SLOT.saturating_mul(3);

/// What `time` is told from: zero for the piece's own times, the start of a
/// part's for one of them.
pub(crate) fn slot_of(time: Duration) -> Duration {
    if time >= SLOT * 2 {
        SLOT * 2
    } else if time >= SLOT {
        SLOT
    } else {
        Duration::ZERO
    }
}

/// What a cut needs of a part that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CutPart {
    pub place: PartPlace,
    pub file: String,
    pub length: Duration,
    pub backdrop: PartBackdrop,
    /// Its words, in the times of its slot.
    pub words: Arc<[ReadWord]>,
}

impl CutPart {
    fn of(part: &NarratedPart) -> Option<CutPart> {
        let read = part.read.as_ref()?;
        Some(CutPart {
            place: part.place,
            file: read.file.clone(),
            length: read.length,
            backdrop: part.backdrop,
            words: part.cut_words().into(),
        })
    }

    /// How long it takes in the cut: its reading and a breath, in whole
    /// frames.
    fn duration(&self) -> Duration {
        frame_time(frame_at(self.length + TAIL) + 1)
    }

    pub(crate) fn slot(&self) -> Duration {
        slot(self.place)
    }

    /// Its voice under `item`.
    pub(crate) fn voice(&self, item: &VideoItem) -> AudioItem {
        let start = self.slot();
        AudioItem {
            file: self.file.clone(),
            start,
            at: item.at,
            duration: item.duration.min(self.length),
            length: start + self.length,
            fade_in: Duration::ZERO,
            fade_out: Duration::ZERO,
        }
    }
}

impl NarratedPart {
    /// The words it was read in, in the times a cut knows them by.
    pub fn cut_words(&self) -> Vec<ReadWord> {
        let start = slot(self.place);
        self.read
            .iter()
            .flat_map(|read| &read.words)
            .map(|word| ReadWord {
                start: start + word.start,
                end: start + word.end,
                ..word.clone()
            })
            .collect()
    }
}

impl AudioItem {
    /// The narrated part it is of, if it is of one.
    pub fn narrated(&self) -> Option<PartPlace> {
        let from = slot_of(self.start);
        (!from.is_zero())
            .then(|| {
                PartPlace::ALL
                    .into_iter()
                    .find(|place| slot(*place) == from)
            })
            .flatten()
    }

    /// This item with its times those of its file, as it is played.
    pub fn in_its_file(&self) -> AudioItem {
        let slot = slot_of(self.start);
        AudioItem {
            start: self.start - slot,
            length: self.length - slot,
            ..self.clone()
        }
    }
}

impl CutPiece {
    pub(crate) fn part(&self, place: PartPlace) -> Option<&CutPart> {
        self.parts.iter().find(|part| part.place == place)
    }
}

impl VideoItem {
    /// The narrated part it is, if it is one.
    pub fn narrated(&self) -> Option<PartPlace> {
        match self.picture {
            Picture::Narrated(place) => Some(place),
            _ => None,
        }
    }

    /// Whether it shows the highlight's piece: a stretch of it, or a
    /// narrated part over it.
    pub fn shows_piece(&self) -> bool {
        self.is_piece() || self.narrated().is_some()
    }
}

impl Captions {
    /// The times caption `index` may have: from when to when, before what
    /// is beside it narrows them.
    pub(crate) fn bounds(&self, index: usize, piece: Option<&CutPiece>) -> (Duration, Duration) {
        let Some(piece) = piece else {
            return (Duration::ZERO, self.length);
        };
        let from = slot_of(self.lines[index].start);
        let part = piece.parts.iter().find(|part| part.slot() == from);
        let length = match part {
            Some(part) => part.length,
            None if from.is_zero() => piece.length,
            // The captions of a part the cut does not have.
            None => SLOT,
        };
        (from, from + length)
    }

    /// These with `lines` in place of those of the times from `slot` on.
    fn replace_slot(&mut self, slot: Duration, lines: Vec<crate::Caption>) {
        self.lines.retain(|line| slot_of(line.start) != slot);
        self.lines.extend(lines);
        self.lines.sort_by_key(|line| line.start);
    }
}

impl Timeline {
    /// This timeline, a new cut of a highlight, with its narrated `parts`.
    pub fn with_parts(mut self, parts: &[NarratedPart]) -> Timeline {
        self.take_parts(parts);
        self
    }

    /// Whether the cut plays the part at `place`.
    pub fn plays_part(&self, place: PartPlace) -> bool {
        self.part_index(place).is_some()
    }

    fn part_index(&self, place: PartPlace) -> Option<usize> {
        self.video
            .iter()
            .position(|item| item.narrated() == Some(place))
    }

    /// What the part at `place` does with the picture, for one the cut has.
    pub fn backdrop(&self, place: PartPlace) -> Option<PartBackdrop> {
        Some(self.piece.as_ref()?.part(place)?.backdrop)
    }

    /// The edit that takes the part at `place` out of the cut; what was put
    /// after it moves back with the clips. `None` when it is not in it.
    pub fn part_out(&self, place: PartPlace) -> Option<Edit> {
        let mut without = self.clone();
        without.take_out(place).then(|| without.as_tracks())
    }

    /// The edit that puts the part at `place` back where such a part goes.
    /// `None` when it was not read, or is in the cut.
    pub fn part_back(&self, place: PartPlace) -> Option<Edit> {
        let mut with = self.clone();
        (!self.plays_part(place) && with.put_in(place)).then(|| with.as_tracks())
    }

    /// The edit that gives a cut the tracks of this one.
    fn as_tracks(&self) -> Edit {
        Edit::Retouch {
            touches: Box::new(self.touches.clone()),
            tracks: Some(Box::new(CutTracks {
                video: self.video.clone(),
                music: self.music.clone(),
                sfx: self.sfx.clone(),
            })),
        }
    }

    /// How many items the cut starts with before its first clip: the
    /// opening.
    pub(crate) fn lead(&self) -> usize {
        self.video
            .iter()
            .take_while(|item| item.narrated().is_some())
            .count()
    }

    /// Gives the cut the readings of `parts`: one it has not taken goes in,
    /// in place of the reading before it, and a part that is no more goes.
    pub(crate) fn take_parts(&mut self, parts: &[NarratedPart]) {
        let Some(piece) = &mut self.piece else {
            return;
        };
        piece.parts = parts.iter().filter_map(CutPart::of).collect();
        let parts = piece.parts.clone();
        let words = parts.iter().flat_map(|part| part.words.iter());
        self.captions.spoken.retain(|(start, _)| *start < SLOT);
        self.captions
            .spoken
            .extend(words.map(|word| (word.start, word.end)));
        self.captions.length = if parts.is_empty() { piece.length } else { LAST };
        self.relayout();
        for place in PartPlace::ALL {
            let part = parts.iter().find(|part| part.place == place);
            let taken = (self.taken.iter())
                .find(|(at, _)| *at == place)
                .map(|(_, file)| file.as_str());
            if part.map(|part| part.file.as_str()) == taken {
                continue;
            }
            self.taken.retain(|(at, _)| *at != place);
            // It goes where the reading before it was, framed as that was.
            let before = self.part_index(place);
            let look = before.map(|index| self.video[index].clone());
            self.take_out(place);
            let Some(part) = part else {
                self.captions.replace_slot(slot(place), Vec::new());
                continue;
            };
            let words = part
                .words
                .iter()
                .map(|word| (word.text.as_str(), word.start, word.end))
                .collect();
            let made = Captions::from_parts(vec![words], slot(place) + part.length);
            self.captions.replace_slot(slot(place), made.lines);
            self.taken.push((place, part.file.clone()));
            self.put_at(
                place,
                before.unwrap_or(match place {
                    PartPlace::Opening => 0,
                    PartPlace::Closing => self.video.len(),
                }),
                look,
            );
        }
    }

    fn put_in(&mut self, place: PartPlace) -> bool {
        let index = match place {
            PartPlace::Opening => 0,
            PartPlace::Closing => self.video.len(),
        };
        self.put_at(place, index, None)
    }

    /// Puts the part at `place` in at `index`, looking as `look` or as the
    /// clip beside it.
    fn put_at(&mut self, place: PartPlace, index: usize, look: Option<VideoItem>) -> bool {
        let Some(piece) = &self.piece else {
            return false;
        };
        let Some(part) = piece.part(place) else {
            return false;
        };
        let beside = match place {
            PartPlace::Opening => self.video[index..].iter().find(|item| item.is_piece()),
            PartPlace::Closing => self.video[..index].iter().rfind(|item| item.is_piece()),
        };
        let item = look.unwrap_or_else(|| VideoItem {
            picture: Picture::Narrated(place),
            source: piece.source(),
            start: Duration::ZERO,
            at: Duration::ZERO,
            duration: Duration::ZERO,
            framing: beside.map_or(Framing::Follow, |item| item.framing),
            transition: None,
            motion: None,
            kept_as_is: beside.is_some_and(|item| item.kept_as_is),
            excerpt: None,
            sound: ExcerptSound::default(),
        });
        let item = VideoItem {
            duration: part.duration(),
            ..item
        };
        let end = self.end_of_all();
        let at = self
            .video
            .get(index)
            .map_or(self.video_end(), |item| item.at);
        self.video.insert(index, item);
        self.relayout();
        let by = self.video[index].duration;
        self.shift_sounds(at, |time| time + by);
        self.music_to_the_end(end);
        true
    }

    /// Takes the part at `place` out, closing up what comes after it.
    fn take_out(&mut self, place: PartPlace) -> bool {
        let Some(index) = self.part_index(place) else {
            return false;
        };
        let end = self.end_of_all();
        let item = self.video.remove(index);
        self.relayout();
        // What was put over the part itself starts with what comes next.
        self.shift_sounds(item.at, |time| {
            time.saturating_sub(item.duration).max(item.at)
        });
        self.music_to_the_end(end);
        true
    }

    fn end_of_all(&self) -> Duration {
        self.video_end() + self.end_card_time()
    }

    /// How many music items the cut starts with that play one track over
    /// and over: a soundtrack, which stays under all of it.
    fn soundtrack(&self) -> usize {
        let mut end = Duration::ZERO;
        let file = self.music.first().map(|item| item.file.as_str());
        self.music
            .iter()
            .take_while(|item| {
                let on = Some(item.file.as_str()) == file && item.at.abs_diff(end) < min_length();
                end = item.end();
                on
            })
            .count()
    }

    /// Moves the sounds that start at `from` or later, in their order and
    /// apart. A soundtrack stays.
    fn shift_sounds(&mut self, from: Duration, moved: impl Fn(Duration) -> Duration) {
        let stays = self.soundtrack();
        for (lane, stays) in [(&mut self.music, stays), (&mut self.sfx, 0)] {
            for index in stays..lane.len() {
                let floor = index
                    .checked_sub(1)
                    .map_or(Duration::ZERO, |before| lane[before].end());
                let item = &mut lane[index];
                if item.at >= from {
                    item.at = moved(item.at);
                }
                item.at = item.at.max(floor);
            }
        }
    }

    /// Has the music that ran to `end`, where the cut was over, run to where
    /// it is over now. A soundtrack alone on its track plays again as often
    /// as that takes, and ends as softly as it did.
    fn music_to_the_end(&mut self, end: Duration) {
        let alone = !self.music.is_empty() && self.soundtrack() == self.music.len();
        let last = self.music.last().cloned();
        self.follow_the_end(end);
        let now = self.end_of_all();
        let Some(last) = last.filter(|last| alone && last.end().abs_diff(end) <= min_length())
        else {
            return;
        };
        while let Some(plays) = self.music.last() {
            let at = plays.end();
            if at + min_length() > now {
                break;
            }
            let next = AudioItem {
                start: Duration::ZERO,
                at,
                duration: plays.length.min(now - at),
                fade_in: Duration::ZERO,
                ..plays.clone()
            };
            self.music.push(next);
        }
        let count = self.music.len();
        for (index, item) in self.music.iter_mut().enumerate() {
            item.fade_out = if index + 1 == count {
                last.fade_out
            } else {
                Duration::ZERO
            };
        }
    }

    /// Where in the piece each narrated part shows it, by the clips it is
    /// between now.
    pub(crate) fn place_parts(&mut self) {
        let Some(piece) = &self.piece else {
            return;
        };
        let starts: Vec<(usize, Duration)> = self
            .video
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let part = piece.part(item.narrated()?)?;
                let next = || self.video[index..].iter().find(|item| item.is_piece());
                let before = || self.video[..index].iter().rfind(|item| item.is_piece());
                let last = piece.length.saturating_sub(min_length());
                let muted = part.backdrop == PartBackdrop::Muted && piece.length > item.duration;
                // The moment it leads to, or goes on from.
                let (moment, leads) = match part.place {
                    PartPlace::Opening => match (next(), before()) {
                        (Some(clip), _) => (clip.start, true),
                        (None, Some(clip)) => (clip.start + clip.duration, false),
                        (None, None) => (piece.stretch.start, true),
                    },
                    PartPlace::Closing => match (before(), next()) {
                        (Some(clip), _) => (clip.start + clip.duration, false),
                        (None, Some(clip)) => (clip.start, true),
                        (None, None) => (piece.stretch.end, false),
                    },
                };
                let start = match (muted, leads) {
                    // It plays right up to the clip, or right on from it,
                    // as far as the piece goes.
                    (true, true) => moment.saturating_sub(item.duration),
                    (true, false) => moment.min(piece.length - item.duration),
                    (false, true) => moment,
                    (false, false) => moment.saturating_sub(min_length()),
                };
                Some((index, start.min(last)))
            })
            .collect();
        for (index, start) in starts {
            self.video[index].start = start;
        }
    }

    /// Whether the picture of video item `index` stands still though it is
    /// of a video: a narrated part over one frame.
    pub fn holds_still(&self, index: usize) -> bool {
        let part = self
            .video
            .get(index)
            .and_then(|item| self.piece.as_ref()?.part(item.narrated()?));
        part.is_some_and(|part| {
            part.backdrop != PartBackdrop::Muted
                || self
                    .piece
                    .as_ref()
                    .is_some_and(|piece| piece.length <= self.video[index].duration)
        })
    }

    /// Whether the picture of video item `index` is blurred.
    pub fn is_blurred(&self, index: usize) -> bool {
        self.video
            .get(index)
            .and_then(|item| self.piece.as_ref()?.part(item.narrated()?))
            .is_some_and(|part| part.backdrop == PartBackdrop::Blurred)
    }
}
