//! What is heard of commentary excerpts themselves (#752,
//! docs/spec/dossier.md *Its own sound*).
//!
//! An excerpt's sound belongs to its clips: each carries whether it is
//! played and how loud, so whatever is done to a clip, or undone, is done
//! to what it sounds like. Every clip of an excerpt carries the same. The
//! mix holds one level for all of them, with mute ([`ExcerptMix`]).

use std::time::Duration;

use crate::{
    CommentaryExcerptId, Decibels, Edit, EditError, GAIN_RANGE, Placing, Timeline, VideoItem,
    VideoSource, nearest_frame,
};

/// How long an excerpt's sound takes to come in and to go out: too short to
/// hear, long enough that its ends make no click.
pub const EXCERPT_FADE: Duration = Duration::from_millis(5);

/// Whether an excerpt plays its own sound, and how loud beside the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ExcerptSound {
    pub on: bool,
    pub gain: Decibels,
}

impl ExcerptSound {
    /// What an excerpt placed so starts with: nobody speaks in a pause, and
    /// over the voice two would speak at once.
    pub fn placed(placing: Placing) -> ExcerptSound {
        ExcerptSound {
            on: placing == Placing::InPause,
            gain: Decibels::ZERO,
        }
    }
}

/// Every excerpt's sound in the mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ExcerptMix {
    pub gain: Decibels,
    pub muted: bool,
}

/// A stretch of a file on the basis of commentary that the cut plays aloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeardExcerpt {
    /// The file in the project folder.
    pub file: String,
    /// Where in the file it starts.
    pub start: Duration,
    /// Where it starts on the timeline.
    pub at: Duration,
    pub duration: Duration,
    /// Its own level, beside the mix's.
    pub gain: Decibels,
    /// How long it takes to come in, and to go out.
    pub fade: Duration,
}

impl HeardExcerpt {
    pub fn end(&self) -> Duration {
        self.at + self.duration
    }
}

impl Timeline {
    /// This timeline knowing which of the files on the basis of commentary
    /// have a sound.
    pub fn with_sounding(mut self, files: Vec<String>) -> Timeline {
        self.sounding = files;
        self
    }

    /// The files on the basis of commentary that have a sound.
    pub fn sounding(&self) -> &[String] {
        &self.sounding
    }

    /// What the clips of excerpt `id` sound like; `None` when the cut plays
    /// none.
    pub fn excerpt_sound(&self, id: CommentaryExcerptId) -> Option<ExcerptSound> {
        (self.video.iter())
            .find(|item| self.excerpt_of(item) == Some(id))
            .map(|item| item.sound)
    }

    /// How long into `item` its own sound plays, when it is an excerpt that
    /// plays it: a clip held past the end of its file is silent there.
    fn sounds_for(&self, item: &VideoItem) -> Option<Duration> {
        self.excerpt_of(item).filter(|_| item.sound.on)?;
        let VideoSource::Clip { file, length, .. } = &item.source else {
            return None;
        };
        let sounds = item.duration.min(length.saturating_sub(item.start));
        (self.sounding.contains(file) && !sounds.is_zero()).then_some(sounds)
    }

    /// Whether the excerpt video item `index` plays is heard: it plays its
    /// sound, and the mix lets it through.
    pub fn is_heard(&self, index: usize) -> bool {
        self.mix.hears_excerpts()
            && (self.video.get(index)).is_some_and(|item| self.sounds_for(item).is_some())
    }

    /// What the excerpts sound like on the cut, whatever the mix does with
    /// it. Clips that play on from each other are one, so a split is not
    /// heard.
    pub fn excerpt_sounds(&self) -> Vec<HeardExcerpt> {
        let mut heard: Vec<HeardExcerpt> = Vec::new();
        for item in &self.video {
            let (Some(duration), Some(file)) = (self.sounds_for(item), item.source.file()) else {
                continue;
            };
            match heard.last_mut() {
                Some(last)
                    if last.file == file
                        && last.gain == item.sound.gain
                        && nearest_frame(last.end()) == nearest_frame(item.at)
                        && nearest_frame(last.start + last.duration)
                            == nearest_frame(item.start) =>
                {
                    last.duration = (item.at + duration).saturating_sub(last.at);
                }
                _ => heard.push(HeardExcerpt {
                    file: file.to_owned(),
                    start: item.start,
                    at: item.at,
                    duration,
                    gain: item.sound.gain,
                    fade: EXCERPT_FADE,
                }),
            }
        }
        for item in &mut heard {
            item.fade = item.fade.min(item.duration / 2);
        }
        heard
    }

    /// Sets what every clip of excerpt `excerpt` sounds like.
    pub(crate) fn set_excerpt_sound(
        &mut self,
        excerpt: CommentaryExcerptId,
        sound: ExcerptSound,
    ) -> Result<Edit, EditError> {
        let before = self.excerpt_sound(excerpt).ok_or(EditError::NoSuchItem)?;
        let sound = ExcerptSound {
            gain: sound.gain.clamp(GAIN_RANGE.0, GAIN_RANGE.1),
            ..sound
        };
        if before == sound {
            return Err(EditError::NoChange);
        }
        for item in &mut self.video {
            if item.excerpt == Some(excerpt) {
                item.sound = sound;
            }
        }
        Ok(Edit::SetExcerptSound {
            excerpt,
            sound: before,
        })
    }

    pub(crate) fn set_excerpt_mix(&mut self, mix: ExcerptMix) -> Result<Edit, EditError> {
        let mix = ExcerptMix {
            gain: mix.gain.clamp(GAIN_RANGE.0, GAIN_RANGE.1),
            ..mix
        };
        if self.mix.excerpts == mix {
            return Err(EditError::NoChange);
        }
        let before = std::mem::replace(&mut self.mix.excerpts, mix);
        Ok(Edit::SetExcerptMix(before))
    }
}
