//! The footage map (#477): long footage a video holds, read as text. A
//! footage file's reading is the one the sources of highlights have
//! (`crate::Reading`, by the file's fingerprint), so a film read there is
//! read here too. The map cuts it into **moments** at the changes of shot
//! and the passages said, and a stretch of the file picked on it goes on
//! the cut with its in and out points.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use crate::{
    AssetSource, MediaAsset, MediaAssetId, MediaKind, Piece, ProfileId, ReadText, RepositoryError,
    SourceRange,
};

/// The shortest moment: a quick run of shots is one.
const SHORTEST: Duration = Duration::from_secs(1);

/// A stretch of footage between two changes of shot or passages, with what
/// is said in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootageMoment {
    pub stretch: SourceRange,
    /// Its words, as indexes into [`ReadText::words`].
    pub words: Range<usize>,
    /// What else is heard in it, as indexes into [`ReadText::sounds`].
    pub sounds: Range<usize>,
}

impl FootageMoment {
    /// The moment its picture is of: inside it, clear of the change of
    /// shot it starts at.
    pub fn picture_at(&self) -> Duration {
        self.stretch.start + (self.stretch.length() / 2).min(Duration::from_millis(500))
    }
}

/// The moments of `text`, what is read of `range`, in order and with no gap
/// between them. A change of shot always starts one, unless the last
/// started less than a second before; a passage starts one where no change
/// of shot is as near.
pub fn footage_moments(text: &ReadText, range: SourceRange) -> Vec<FootageMoment> {
    if range.start >= range.end {
        return Vec::new();
    }
    let room = |at: Duration| at >= range.start + SHORTEST && at + SHORTEST <= range.end;
    let mut starts = vec![range.start];
    for shot in text.shots.iter().copied().filter(|at| room(*at)) {
        if starts.last().is_some_and(|last| shot >= *last + SHORTEST) {
            starts.push(shot);
        }
    }
    let shots = starts.clone();
    for passage in &text.passages {
        // From its first word: a passage may open on a sound, or on a
        // change of shot, which has its own start.
        let said = passage.pieces.iter().find_map(|piece| match piece {
            Piece::Word(index) => Some(text.words[*index].start),
            Piece::Sound(_) | Piece::Shot(_) => None,
        });
        let Some(at) = said.filter(|at| room(*at)) else {
            continue;
        };
        let after = shots.partition_point(|shot| *shot <= at);
        let near = shots[after.saturating_sub(1)..]
            .iter()
            .take(2)
            .any(|shot| shot.abs_diff(at) < SHORTEST);
        if !near {
            starts.push(at);
        }
    }
    starts.sort_unstable();
    starts.dedup_by(|next, last| *next < *last + SHORTEST);
    let ends = starts.iter().skip(1).copied().chain([range.end]);
    let (mut word, mut sound) = (0, 0);
    starts
        .iter()
        .zip(ends)
        .map(|(start, end)| {
            // A word belongs where most of it is said.
            let words = word
                + text.words[word..]
                    .iter()
                    .take_while(|word| word.start + word.end.saturating_sub(word.start) / 2 < end)
                    .count();
            let sounds = sound
                + text.sounds[sound..]
                    .iter()
                    .take_while(|sound| sound.start < end)
                    .count();
            FootageMoment {
                stretch: SourceRange { start: *start, end },
                words: std::mem::replace(&mut word, words)..words,
                sounds: std::mem::replace(&mut sound, sounds)..sounds,
            }
        })
        .collect()
}

/// The moment that holds `at`: the last that started.
pub fn moment_at(moments: &[FootageMoment], at: Duration) -> Option<usize> {
    moments
        .partition_point(|moment| moment.stretch.start <= at)
        .checked_sub(1)
}

impl MediaAsset {
    /// Whether it has a footage map: footage the user brought in, their
    /// own or declared.
    pub fn is_mapped(&self) -> bool {
        self.kind == MediaKind::Video && self.source == AssetSource::Imported
    }
}

/// What identifies the file of footage a video holds, as last looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootageFile {
    pub asset: MediaAssetId,
    pub owner: ProfileId,
    /// Its reading goes by it.
    pub fingerprint: String,
    /// It has no sound.
    pub silent: bool,
}

/// Persistence port for footage files. While one is kept, so is the
/// reading of its file.
pub trait FootageRepository: Send + Sync {
    fn footage_file(&self, asset: MediaAssetId) -> Result<Option<FootageFile>, RepositoryError>;

    /// Keeps `file`, in place of what was known of its asset. An asset that
    /// is gone changes nothing, and gives `false`.
    fn save_footage_file(&self, file: &FootageFile) -> Result<bool, RepositoryError>;

    /// The mapped footage of `owner` nobody looked at yet.
    fn unseen_footage(&self, owner: ProfileId) -> Result<Vec<MediaAsset>, RepositoryError>;
}

impl<T: FootageRepository + ?Sized> FootageRepository for Arc<T> {
    fn footage_file(&self, asset: MediaAssetId) -> Result<Option<FootageFile>, RepositoryError> {
        (**self).footage_file(asset)
    }

    fn save_footage_file(&self, file: &FootageFile) -> Result<bool, RepositoryError> {
        (**self).save_footage_file(file)
    }

    fn unseen_footage(&self, owner: ProfileId) -> Result<Vec<MediaAsset>, RepositoryError> {
        (**self).unseen_footage(owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        HeardSound, Provider, ReadWord, Reading, ReadingPart, ReadingShots, TranscriptionExtras,
    };

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn whole(end: u64) -> SourceRange {
        SourceRange {
            start: Duration::ZERO,
            end: ms(end),
        }
    }

    /// What is read of `length` ms: words by when they start, each 400 ms
    /// long, and changes of shot.
    fn read(length: u64, words: &[(&str, u64)], shots: &[u64]) -> ReadText {
        Reading {
            parts: vec![ReadingPart {
                range: whole(length),
                provider: Provider::ElevenLabs,
                model: "scribe".into(),
                told: TranscriptionExtras::default(),
                words: words
                    .iter()
                    .map(|(text, at)| ReadWord {
                        text: (*text).into(),
                        start: ms(*at),
                        end: ms(at + 400),
                        speaker: None,
                    })
                    .collect(),
                sounds: vec![HeardSound {
                    text: "applause".into(),
                    start: ms(length - 500),
                    end: ms(length),
                }],
            }],
            shots: vec![ReadingShots {
                range: whole(length),
                changes: shots.iter().copied().map(ms).collect(),
            }],
            speakers: Vec::new(),
        }
        .text(whole(length))
    }

    fn shown(text: &ReadText, length: u64) -> Vec<(u128, u128, String)> {
        footage_moments(text, whole(length))
            .into_iter()
            .map(|moment| {
                let said: Vec<&str> = text.words[moment.words]
                    .iter()
                    .map(|word| word.text.as_str())
                    .collect();
                (
                    moment.stretch.start.as_millis(),
                    moment.stretch.end.as_millis(),
                    said.join(" "),
                )
            })
            .collect()
    }

    #[test]
    fn a_moment_starts_at_each_change_of_shot_and_each_passage() {
        let text = read(
            30_000,
            &[
                ("One", 200),
                ("two.", 700),
                ("Three", 15_000),
                ("four.", 19_900),
            ],
            &[10_000, 20_000],
        );
        assert_eq!(
            shown(&text, 30_000),
            [
                (0, 10_000, "One two.".into()),
                (10_000, 15_000, String::new()),
                // Said over the change, most of it after.
                (15_000, 20_000, "Three".into()),
                (20_000, 30_000, "four.".into()),
            ]
        );
        let last = footage_moments(&text, whole(30_000)).pop().unwrap();
        assert_eq!(last.sounds, 0..1);
    }

    #[test]
    fn a_quick_run_of_shots_is_one_moment_and_a_shot_wins_over_a_passage_beside_it() {
        let text = read(
            20_000,
            &[("Late.", 10_600)],
            &[400, 5_000, 5_300, 5_900, 6_200, 10_000, 19_500],
        );
        assert_eq!(
            shown(&text, 20_000),
            [
                (0, 5_000, String::new()),
                (5_000, 6_200, String::new()),
                (6_200, 10_000, String::new()),
                (10_000, 20_000, "Late.".into()),
            ]
        );
    }

    #[test]
    fn footage_with_nothing_read_is_one_moment_and_a_moment_is_found_by_time() {
        let all = footage_moments(&ReadText::default(), whole(8_000));
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].stretch, whole(8_000));
        assert_eq!(all[0].picture_at(), ms(500));
        assert!(footage_moments(&ReadText::default(), whole(0)).is_empty());

        let text = read(9_000, &[], &[3_000, 6_000]);
        let all = footage_moments(&text, whole(9_000));
        assert_eq!(moment_at(&all, ms(2_999)), Some(0));
        assert_eq!(moment_at(&all, ms(3_000)), Some(1));
        assert_eq!(moment_at(&all, ms(60_000)), Some(2));
        assert_eq!(moment_at(&[], ms(1)), None);
    }
}
