//! What is measured of the excerpts for commentary a cut shows (#479,
//! docs/spec/dossier.md *Measures*, *Warnings*, *The record*).
//!
//! [`ShownExcerpts`] is everything the measures and the record need, read
//! from a cut and kept by its render, so what is said of a file already
//! made does not depend on the cut, the narration or the footage any more.
//! Nothing here blocks anything, and nothing says what a measure means.

use std::collections::HashSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    CommentaryExcerpt, CommentaryExcerptId, MediaAsset, MediaAssetId, MediaRights, Narration,
    NarrationId, SpokenSentence, Timeline, nearest_frame, spoken_sentences,
};

/// How near an excerpt the narration must speak to count as commentary.
pub const COMMENTARY_REACH: Duration = Duration::from_secs(10);
/// Words nearer than this are one stretch of speech: a breath is no
/// silence.
const BREATH: Duration = Duration::from_secs(1);

/// The limits an excerpt's measures are compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExcerptLimit {
    /// The longest an excerpt plays, in seconds.
    Length,
    /// The most of a file the cut shows, in percent.
    Share,
    /// The least commentary time, in percent of the excerpts' time.
    Commentary,
}

impl ExcerptLimit {
    pub const ALL: [ExcerptLimit; 3] = [
        ExcerptLimit::Length,
        ExcerptLimit::Share,
        ExcerptLimit::Commentary,
    ];

    /// Stable name, in the settings file and the texts.
    pub fn code(self) -> &'static str {
        match self {
            ExcerptLimit::Length => "length",
            ExcerptLimit::Share => "share",
            ExcerptLimit::Commentary => "commentary",
        }
    }

    /// The least, the most and the step between.
    pub fn range(self) -> (u16, u16, u16) {
        match self {
            ExcerptLimit::Length => (5, 120, 5),
            ExcerptLimit::Share => (5, 50, 5),
            ExcerptLimit::Commentary => (50, 300, 50),
        }
    }

    /// Bardo's rule of thumb: no network and no law gives a number.
    pub fn start(self) -> u16 {
        match self {
            ExcerptLimit::Length => 15,
            ExcerptLimit::Share => 10,
            ExcerptLimit::Commentary => 100,
        }
    }

    /// The value nearest `value` that a form can show.
    pub fn nearest(self, value: i64) -> u16 {
        let (least, most, step) = self.range();
        let (step, clamped) = (
            i64::from(step),
            value.clamp(i64::from(least), i64::from(most)),
        );
        let nearest = (clamped + step / 2) / step * step;
        u16::try_from(nearest).map_or(most, |value| value.clamp(least, most))
    }

    /// The values a form offers, lowest first.
    pub fn choices(self) -> impl Iterator<Item = u16> {
        let (least, most, step) = self.range();
        (least..=most).step_by(step.into())
    }
}

/// The user's limits for excerpts; `None` for no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExcerptLimits {
    length: Option<u16>,
    share: Option<u16>,
    commentary: Option<u16>,
}

impl Default for ExcerptLimits {
    fn default() -> Self {
        Self {
            length: Some(ExcerptLimit::Length.start()),
            share: Some(ExcerptLimit::Share.start()),
            commentary: Some(ExcerptLimit::Commentary.start()),
        }
    }
}

impl ExcerptLimits {
    pub fn get(&self, limit: ExcerptLimit) -> Option<u16> {
        match limit {
            ExcerptLimit::Length => self.length,
            ExcerptLimit::Share => self.share,
            ExcerptLimit::Commentary => self.commentary,
        }
    }

    /// These limits with `limit` at the value nearest `value`, or none.
    pub fn with(mut self, limit: ExcerptLimit, value: Option<i64>) -> ExcerptLimits {
        let value = value.map(|value| limit.nearest(value));
        match limit {
            ExcerptLimit::Length => self.length = value,
            ExcerptLimit::Share => self.share = value,
            ExcerptLimit::Commentary => self.commentary = value,
        }
        self
    }
}

/// A share as Bardo shows it: in whole percent, and in tenths under 1%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct ShownPercent {
    tenths: u64,
}

impl ShownPercent {
    pub fn of(part: Duration, whole: Duration) -> ShownPercent {
        let (part, whole) = (part.as_nanos(), whole.as_nanos());
        if part == 0 || whole == 0 {
            return ShownPercent::default();
        }
        let rounded = |scale: u128| (part * scale + whole / 2) / whole;
        let tenths = match rounded(1_000) {
            0 => 1,
            tenths if tenths < 10 => tenths,
            _ => rounded(100).max(1) * 10,
        };
        ShownPercent {
            tenths: u64::try_from(tenths).unwrap_or(u64::MAX),
        }
    }

    /// In percent.
    pub fn value(self) -> f64 {
        self.tenths as f64 / 10.0
    }

    /// The whole percent, when it is one.
    pub fn whole(self) -> Option<u64> {
        self.tenths.is_multiple_of(10).then_some(self.tenths / 10)
    }

    /// Whether it reads as more than `limit` percent.
    pub fn over(self, limit: u16) -> bool {
        self.tenths > u64::from(limit) * 10
    }
}

/// Whole seconds, rounded, as a length is shown.
fn shown_seconds(time: Duration) -> u64 {
    (time + Duration::from_millis(500)).as_secs()
}

/// Whether a length reads as more than `limit` seconds.
pub fn passes_length(time: Duration, limit: u16) -> bool {
    shown_seconds(time) > u64::from(limit)
}

/// A file on the basis of commentary that the cut shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownFile {
    #[serde(with = "id_text")]
    pub asset: MediaAssetId,
    /// Its name as the user imported it.
    pub name: String,
    #[serde(rename = "length_ns", with = "nanos")]
    pub length: Duration,
    /// The work as it read then.
    pub work: String,
}

/// One clip of an excerpt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownClip {
    /// Where on the video it starts.
    #[serde(rename = "at_ns", with = "nanos")]
    pub at: Duration,
    /// Where in the file.
    #[serde(rename = "from_ns", with = "nanos")]
    pub from: Duration,
    #[serde(rename = "duration_ns", with = "nanos")]
    pub duration: Duration,
    /// Whether its own sound is heard.
    #[serde(default)]
    pub heard: bool,
}

impl ShownClip {
    pub fn end(&self) -> Duration {
        self.at + self.duration
    }

    /// `clips` with those that play on from each other as one, as a split
    /// leaves them.
    pub fn joined(clips: &[ShownClip]) -> Vec<ShownClip> {
        let mut joined: Vec<ShownClip> = Vec::new();
        for clip in clips {
            match joined.last_mut() {
                Some(last)
                    if last.heard == clip.heard
                        && nearest_frame(last.end()) == nearest_frame(clip.at)
                        && nearest_frame(last.from + last.duration) == nearest_frame(clip.from) =>
                {
                    last.duration = clip.end().saturating_sub(last.at);
                }
                _ => joined.push(clip.clone()),
            }
        }
        joined
    }

    /// Where in a file `length` long it ends: one held past the end shows
    /// the file's last moment.
    pub fn until(&self, length: Duration) -> Duration {
        (self.from + self.duration).min(length.max(self.from))
    }
}

/// A sentence that commented on an excerpt when the file was rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptTie {
    pub text: String,
    #[serde(rename = "at_ns", with = "nanos")]
    pub at: Duration,
}

/// An excerpt the cut shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownExcerpt {
    #[serde(with = "id_text")]
    pub id: CommentaryExcerptId,
    #[serde(with = "id_text")]
    pub asset: MediaAssetId,
    pub clips: Vec<ShownClip>,
    /// The ties that held then.
    pub ties: Vec<KeptTie>,
}

impl ShownExcerpt {
    /// How long its clips play.
    pub fn length(&self) -> Duration {
        self.clips.iter().map(|clip| clip.duration).sum()
    }
}

/// A spoken sentence as a render keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KeptSentence {
    place: usize,
    text: String,
    #[serde(rename = "at_ns", with = "nanos")]
    at: Duration,
    #[serde(rename = "until_ns", with = "nanos")]
    until: Duration,
}

impl From<KeptSentence> for SpokenSentence {
    fn from(kept: KeptSentence) -> Self {
        Self {
            place: kept.place,
            text: kept.text,
            at: kept.at,
            until: kept.until,
        }
    }
}

impl From<SpokenSentence> for KeptSentence {
    fn from(spoken: SpokenSentence) -> Self {
        Self {
            place: spoken.place,
            text: spoken.text,
            at: spoken.at,
            until: spoken.until,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(rename = "picture_ns", with = "nanos")]
    picture: Duration,
    #[serde(rename = "commentary_ns", with = "nanos")]
    commentary: Duration,
    #[serde(with = "id_text")]
    narration: NarrationId,
    files: Vec<ShownFile>,
    excerpts: Vec<ShownExcerpt>,
    sentences: Vec<KeptSentence>,
}

/// The excerpts a cut shows, with all that the measures and the record
/// need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownExcerpts {
    /// The picture time: every item of the video track, no attribution card.
    pub picture: Duration,
    pub commentary: Duration,
    /// The narration it speaks.
    pub narration: NarrationId,
    pub files: Vec<ShownFile>,
    /// In the order they first show.
    pub excerpts: Vec<ShownExcerpt>,
    /// What the cut speaks.
    pub sentences: Vec<SpokenSentence>,
}

impl ShownExcerpts {
    /// What `timeline` shows; `None` when it plays no excerpt.
    pub fn of(
        timeline: &Timeline,
        narration: &Narration,
        excerpts: &[CommentaryExcerpt],
        assets: &[MediaAsset],
        rights: &MediaRights,
    ) -> Option<ShownExcerpts> {
        let ids = timeline.excerpts();
        if ids.is_empty() {
            return None;
        }
        let sentences = spoken_sentences(timeline, narration);
        let mut files: Vec<ShownFile> = Vec::new();
        let mut shown: Vec<ShownExcerpt> = Vec::new();
        for id in ids {
            let items: Vec<_> = (timeline.video().iter().enumerate())
                .filter(|(_, item)| timeline.excerpt_of(item) == Some(id))
                .collect();
            let Some(asset) = items
                .first()
                .and_then(|(_, item)| item.source.file())
                .and_then(|file| assets.iter().find(|asset| asset.file == file))
            else {
                continue;
            };
            if files.iter().all(|file| file.asset != asset.id) {
                let work = rights
                    .declarations
                    .iter()
                    .find(|declaration| declaration.asset == asset.id)
                    .map(|declaration| declaration.basis.detail().to_owned())
                    .unwrap_or_default();
                files.push(ShownFile {
                    asset: asset.id,
                    name: asset.name.clone(),
                    length: asset.duration,
                    work,
                });
            }
            let ties = excerpts
                .iter()
                .find(|excerpt| excerpt.id == id)
                .map(|excerpt| excerpt.ties_among(&sentences).0)
                .unwrap_or_default();
            shown.push(ShownExcerpt {
                id,
                asset: asset.id,
                clips: items
                    .iter()
                    .map(|&(index, item)| ShownClip {
                        at: item.at,
                        from: item.start,
                        duration: item.duration,
                        heard: timeline.is_heard(index),
                    })
                    .collect(),
                ties: ties
                    .into_iter()
                    .map(|sentence| KeptTie {
                        text: sentence.text,
                        at: sentence.at,
                    })
                    .collect(),
            });
        }
        let picture = timeline.video().iter().map(|item| item.duration).sum();
        let words = narration
            .words()
            .map(|(_, timing)| (timing.start, timing.end));
        let commentary = commentary_time(
            &timeline.speech(words),
            shown.iter().flat_map(|excerpt| &excerpt.clips),
            picture,
        );
        Some(ShownExcerpts {
            picture,
            commentary,
            narration: narration.id,
            files,
            excerpts: shown,
            sentences,
        })
    }

    /// As a render keeps it.
    pub fn to_json(&self) -> String {
        let this = self.clone();
        serde_json::to_string(&Stored {
            picture: this.picture,
            commentary: this.commentary,
            narration: this.narration,
            files: this.files,
            excerpts: this.excerpts,
            sentences: this.sentences.into_iter().map(KeptSentence::from).collect(),
        })
        .expect("the excerpts of a render become JSON")
    }

    /// What [`ShownExcerpts::to_json`] wrote; `None` when it does not read.
    pub fn from_json(json: &str) -> Option<ShownExcerpts> {
        let stored: Stored = serde_json::from_str(json).ok()?;
        Some(ShownExcerpts {
            picture: stored.picture,
            commentary: stored.commentary,
            narration: stored.narration,
            files: stored.files,
            excerpts: stored.excerpts,
            sentences: stored
                .sentences
                .into_iter()
                .map(SpokenSentence::from)
                .collect(),
        })
    }

    pub fn file(&self, asset: MediaAssetId) -> Option<&ShownFile> {
        self.files.iter().find(|file| file.asset == asset)
    }

    /// What is measured of them.
    pub fn measures(&self) -> ExcerptMeasures {
        let files = self
            .files
            .iter()
            .map(|file| {
                let shown = union(
                    self.excerpts
                        .iter()
                        .filter(|excerpt| excerpt.asset == file.asset)
                        .flat_map(|excerpt| &excerpt.clips)
                        .map(|clip| (clip.from, clip.until(file.length)))
                        .collect(),
                );
                FileMeasure {
                    asset: file.asset,
                    share: ShownPercent::of(total(&shown), file.length),
                }
            })
            .collect();
        let time = self.excerpts.iter().map(ShownExcerpt::length).sum();
        let works: HashSet<String> = self
            .files
            .iter()
            .map(|file| crate::narration::key(&file.work))
            .collect();
        ExcerptMeasures {
            count: self.excerpts.len(),
            works: works.len(),
            time,
            share: ShownPercent::of(time, self.picture),
            commentary: self.commentary,
            commentary_share: ShownPercent::of(self.commentary, self.picture),
            commentary_ratio: ShownPercent::of(self.commentary, time),
            files,
        }
    }

    /// Each excerpt with what is said of it now, `excerpts` being the
    /// video's and `narration` the one it has now. Under another narration
    /// than the one spoken, the sentences are the ones kept.
    pub fn readings<'a>(
        &'a self,
        excerpts: &'a [CommentaryExcerpt],
        narration: Option<NarrationId>,
    ) -> Vec<ExcerptReading<'a>> {
        let spoken = narration == Some(self.narration);
        self.excerpts
            .iter()
            .map(|shown| {
                let now = excerpts.iter().find(|excerpt| excerpt.id == shown.id);
                let (held, lost) = match now {
                    Some(excerpt) if spoken => {
                        let (held, lost) = excerpt.ties_among(&self.sentences);
                        let held = held
                            .into_iter()
                            .map(|sentence| KeptTie {
                                text: sentence.text,
                                at: sentence.at,
                            })
                            .collect();
                        (held, lost)
                    }
                    _ => (shown.ties.clone(), Vec::new()),
                };
                ExcerptReading {
                    shown,
                    now,
                    held,
                    lost,
                }
            })
            .collect()
    }

    /// What passes `limits` or was left unsaid, in the order of the
    /// excerpts, and then of the whole video.
    pub fn warnings(
        &self,
        readings: &[ExcerptReading<'_>],
        limits: &ExcerptLimits,
    ) -> Vec<ExcerptWarning> {
        let measures = self.measures();
        let mut warnings = Vec::new();
        let mut told: HashSet<MediaAssetId> = HashSet::new();
        for reading in readings {
            let id = reading.shown.id;
            if reading.held.is_empty() {
                warnings.push(if reading.lost.is_empty() {
                    ExcerptWarning::NoSentence(id)
                } else {
                    ExcerptWarning::SentenceChanged {
                        id,
                        was: reading.lost.clone(),
                    }
                });
            }
            // What was said of one forgotten since is not known any more.
            if reading.now.is_some_and(|now| !now.purpose.is_said()) {
                warnings.push(ExcerptWarning::NoPurpose(id));
            }
            if let Some(limit) = limits.get(ExcerptLimit::Length)
                && passes_length(reading.shown.length(), limit)
            {
                warnings.push(ExcerptWarning::TooLong { id, limit });
            }
            // The share is the file's: said once, at its first excerpt.
            if let Some(limit) = limits.get(ExcerptLimit::Share)
                && told.insert(reading.shown.asset)
                && measures
                    .file(reading.shown.asset)
                    .is_some_and(|file| file.share.over(limit))
            {
                warnings.push(ExcerptWarning::ShareOver { id, limit });
            }
        }
        if let Some(limit) = limits.get(ExcerptLimit::Commentary) {
            let percent = measures.commentary_ratio;
            if percent.tenths < u64::from(limit) * 10 {
                warnings.push(ExcerptWarning::LowCommentary { percent, limit });
            }
        }
        warnings
    }
}

/// How much of a file is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMeasure {
    pub asset: MediaAssetId,
    /// Each second once, of the file's length.
    pub share: ShownPercent,
}

/// The measures of a video's excerpts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptMeasures {
    pub count: usize,
    /// How many different works they come from.
    pub works: usize,
    /// The time their clips play, and its share of the video.
    pub time: Duration,
    pub share: ShownPercent,
    /// The commentary time, its share of the video and of the excerpts'
    /// time.
    pub commentary: Duration,
    pub commentary_share: ShownPercent,
    pub commentary_ratio: ShownPercent,
    pub files: Vec<FileMeasure>,
}

impl ExcerptMeasures {
    pub fn file(&self, asset: MediaAssetId) -> Option<&FileMeasure> {
        self.files.iter().find(|file| file.asset == asset)
    }
}

/// An excerpt a cut or a rendered file shows, with what is said of it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptReading<'a> {
    pub shown: &'a ShownExcerpt,
    /// The excerpt as the video has it; `None` once it was removed.
    pub now: Option<&'a CommentaryExcerpt>,
    /// The sentences that comment on it.
    pub held: Vec<KeptTie>,
    /// The words of the ties that found no sentence.
    pub lost: Vec<String>,
}

/// One thing said of the excerpts before a video goes out. None blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExcerptWarning {
    NoSentence(CommentaryExcerptId),
    /// It had sentences, and the cut plays none of them.
    SentenceChanged {
        id: CommentaryExcerptId,
        was: Vec<String>,
    },
    NoPurpose(CommentaryExcerptId),
    /// It plays longer than `limit` seconds.
    TooLong {
        id: CommentaryExcerptId,
        limit: u16,
    },
    /// More than `limit` percent of its file is shown.
    ShareOver {
        id: CommentaryExcerptId,
        limit: u16,
    },
    /// The commentary time is `percent` of the excerpts' time.
    LowCommentary {
        percent: ShownPercent,
        limit: u16,
    },
}

impl ExcerptWarning {
    /// The excerpt it is about; `None` for the whole video.
    pub fn excerpt(&self) -> Option<CommentaryExcerptId> {
        match self {
            ExcerptWarning::NoSentence(id)
            | ExcerptWarning::SentenceChanged { id, .. }
            | ExcerptWarning::NoPurpose(id)
            | ExcerptWarning::TooLong { id, .. }
            | ExcerptWarning::ShareOver { id, .. } => Some(*id),
            ExcerptWarning::LowCommentary { .. } => None,
        }
    }
}

/// How long the narration speaks (`speech`, in order) over one of `clips`
/// or near it, within the picture's time.
fn commentary_time<'a>(
    speech: &[(Duration, Duration)],
    clips: impl Iterator<Item = &'a ShownClip>,
    picture: Duration,
) -> Duration {
    let mut spoken: Vec<(Duration, Duration)> = Vec::new();
    for &(start, end) in speech {
        match spoken.last_mut() {
            Some(last) if start < last.1 + BREATH => last.1 = last.1.max(end),
            _ => spoken.push((start, end)),
        }
    }
    let near = union(
        clips
            .map(|clip| {
                (
                    clip.at.saturating_sub(COMMENTARY_REACH),
                    (clip.end() + COMMENTARY_REACH).min(picture),
                )
            })
            .collect(),
    );
    near.iter()
        .flat_map(|&(from, to)| {
            spoken
                .iter()
                .map(move |&(start, end)| end.min(to).saturating_sub(start.max(from)))
        })
        .sum()
}

/// `stretches` in order, those that meet or overlap made one.
fn union(mut stretches: Vec<(Duration, Duration)>) -> Vec<(Duration, Duration)> {
    stretches.sort_unstable();
    let mut merged: Vec<(Duration, Duration)> = Vec::new();
    for (start, end) in stretches {
        match merged.last_mut() {
            Some(last) if nearest_frame(start) <= nearest_frame(last.1) => {
                last.1 = last.1.max(end);
            }
            _ => merged.push((start, end)),
        }
    }
    merged
}

fn total(stretches: &[(Duration, Duration)]) -> Duration {
    stretches
        .iter()
        .map(|(start, end)| end.saturating_sub(*start))
        .sum()
}

/// Durations as whole nanoseconds.
mod nanos {
    use super::{Deserialize, Duration};

    pub fn serialize<S: serde::Serializer>(time: &Duration, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u64(u64::try_from(time.as_nanos()).unwrap_or(u64::MAX))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Duration, D::Error> {
        u64::deserialize(from).map(Duration::from_nanos)
    }
}

/// Ids as text, whole, so a project package finds and renews them.
mod id_text {
    use super::{Deserialize, Uuid};

    pub fn serialize<T: std::fmt::Display, S: serde::Serializer>(
        id: &T,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        to.collect_str(id)
    }

    pub fn deserialize<'de, T: From<Uuid>, D: serde::Deserializer<'de>>(
        from: D,
    ) -> Result<T, D::Error> {
        let text = String::deserialize(from)?;
        Uuid::parse_str(&text)
            .map(T::from)
            .map_err(serde::de::Error::custom)
    }
}
