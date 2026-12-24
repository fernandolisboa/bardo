//! A highlight's piece (#708, `docs/spec/highlights.md`, *The cut of a
//! highlight*): the stretch of a source video a highlight's cut plays, kept
//! in the video's own folder with seconds to spare on each side, its sound
//! in a file beside it, and the words said in it.
//!
//! The picture and the sound start at the same moment, so one time says
//! where both are: the piece's own time, which its words are in too. Where
//! that moment falls in the source is measured when the piece is cut, not
//! assumed (ADR-0065).
//!
//! The voice file may be replaced by another with the same timing (cleaned,
//! changed, dubbed): the piece stays the one it was, and so does every cut
//! made on it.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::{
    Dub, PieceFaces, PieceVoice, PieceVoiceId, ProfileId, ReadWord, RepositoryError, SourceRange,
    VideoProjectId,
};

uuid_id!(
    /// Identifies a highlight's piece: a piece cut anew is another one, and
    /// leaves the cuts made on the one before behind.
    HighlightPieceId
);

/// What a piece keeps of the source on each side of its highlight, so the
/// user can lengthen either end without the source.
pub const PIECE_SPARE: Duration = Duration::from_secs(20);

/// A highlight's piece, in its video's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightPiece {
    pub id: HighlightPieceId,
    pub project: VideoProjectId,
    pub owner: ProfileId,
    /// The file with the picture, which has no sound.
    pub picture: String,
    /// The file with the voice, as long as the picture and starting with
    /// it.
    pub voice: String,
    /// The moment of the source the piece starts at, as measured.
    pub from: Duration,
    pub length: Duration,
    /// What the highlight is of the piece, in the piece's time: what its
    /// first cut plays.
    pub stretch: SourceRange,
    /// The words said in the piece, the spare seconds' too, in its time.
    pub words: Vec<ReadWord>,
    /// Where its strongest sentence is said, in the piece's time; none for
    /// a highlight marked by hand.
    pub strongest: Option<SourceRange>,
    /// Where the other sentences that carry the highlight are said (#717),
    /// in the piece's time.
    pub strong: Vec<SourceRange>,
    /// Where something other than speech was heard in it (laughter, say),
    /// in its time.
    pub sounds: Vec<SourceRange>,
    pub made_at: SystemTime,
    /// The dub its voice is, when it is one (#718): read with the piece,
    /// from the voice it plays.
    pub dub: Option<Dub>,
}

/// What to take of a source of `length` for a highlight at `stretch`: the
/// highlight and [`PIECE_SPARE`] on each side, as far as the source goes.
pub fn piece_range(stretch: SourceRange, length: Duration) -> SourceRange {
    SourceRange {
        start: stretch.start.saturating_sub(PIECE_SPARE),
        end: (stretch.end + PIECE_SPARE).min(length).max(stretch.end),
    }
}

/// `range` of the source in the time of a piece that starts `from` into it
/// and is `length` long: as much of it as the piece has.
pub fn in_piece(range: SourceRange, from: Duration, length: Duration) -> SourceRange {
    let moved = |time: Duration| time.saturating_sub(from).min(length);
    SourceRange {
        start: moved(range.start),
        end: moved(range.end),
    }
}

/// The `words` of the source said in a piece that starts `from` into it and
/// is `length` long, in the piece's time. A word its ends cut is left out:
/// half of it is no word to caption.
pub fn words_in_piece(words: &[ReadWord], from: Duration, length: Duration) -> Vec<ReadWord> {
    words
        .iter()
        .filter(|word| word.start >= from && word.end <= from + length)
        .map(|word| ReadWord {
            start: word.start - from,
            end: word.end - from,
            ..word.clone()
        })
        .collect()
}

impl HighlightPiece {
    /// When each word is said, in the piece's time: what cuts snap to and
    /// the music ducks under.
    pub fn word_times(&self) -> impl Iterator<Item = (Duration, Duration)> {
        self.words.iter().map(|word| (word.start, word.end))
    }

    /// The voice file it was cut with, which stays whatever voice it has:
    /// it is named as the picture is.
    pub fn first_voice(&self) -> String {
        let stem = self
            .picture
            .rsplit_once('.')
            .map_or(self.picture.as_str(), |(stem, _)| stem);
        format!("{stem}.flac")
    }

    /// The file a voice made for it goes in: named after the piece, so it
    /// goes with it.
    pub fn voice_file(&self, voice: PieceVoiceId) -> String {
        let first = self.first_voice();
        let stem = first.strip_suffix(".flac").unwrap_or(&first);
        format!("{stem}-voice-{voice}.flac")
    }
}

/// Persistence port for the pieces of highlights: one to a video.
pub trait HighlightPieceRepository: Send + Sync {
    /// The piece the video `project` is cut from, if it is a highlight.
    fn highlight_piece(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightPiece>, RepositoryError>;

    /// Makes `piece` its video's, in place of any other, words and all. The
    /// same piece saved again, with another voice say, is still itself.
    fn save_highlight_piece(&self, piece: &HighlightPiece) -> Result<(), RepositoryError>;

    /// The shots and faces found in the piece `piece` (#710), if it was
    /// looked at.
    fn piece_faces(&self, piece: HighlightPieceId) -> Result<Option<PieceFaces>, RepositoryError>;

    /// Keeps what was found in a piece, in place of what was before.
    fn save_piece_faces(&self, faces: &PieceFaces) -> Result<(), RepositoryError>;

    /// The voices made for the piece (#714), the first made first.
    fn piece_voices(&self, piece: HighlightPieceId) -> Result<Vec<PieceVoice>, RepositoryError>;

    /// Keeps a voice made for a piece and has the piece play it, in place
    /// of `replaced` when it is that one carried further. `false`, and
    /// nothing kept, when the piece is not there any more.
    fn add_piece_voice(
        &self,
        voice: &PieceVoice,
        replaced: Option<PieceVoiceId>,
    ) -> Result<bool, RepositoryError>;

    /// Has the piece play `file`, one of its voices or the one it was cut
    /// with.
    fn use_piece_voice(&self, piece: HighlightPieceId, file: &str) -> Result<(), RepositoryError>;
}

impl<T: HighlightPieceRepository + ?Sized> HighlightPieceRepository for Arc<T> {
    fn highlight_piece(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightPiece>, RepositoryError> {
        (**self).highlight_piece(project)
    }

    fn save_highlight_piece(&self, piece: &HighlightPiece) -> Result<(), RepositoryError> {
        (**self).save_highlight_piece(piece)
    }

    fn piece_faces(&self, piece: HighlightPieceId) -> Result<Option<PieceFaces>, RepositoryError> {
        (**self).piece_faces(piece)
    }

    fn save_piece_faces(&self, faces: &PieceFaces) -> Result<(), RepositoryError> {
        (**self).save_piece_faces(faces)
    }

    fn piece_voices(&self, piece: HighlightPieceId) -> Result<Vec<PieceVoice>, RepositoryError> {
        (**self).piece_voices(piece)
    }

    fn add_piece_voice(
        &self,
        voice: &PieceVoice,
        replaced: Option<PieceVoiceId>,
    ) -> Result<bool, RepositoryError> {
        (**self).add_piece_voice(voice, replaced)
    }

    fn use_piece_voice(&self, piece: HighlightPieceId, file: &str) -> Result<(), RepositoryError> {
        (**self).use_piece_voice(piece, file)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn range(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: ms(start),
            end: ms(end),
        }
    }

    pub(crate) fn word(text: &str, start: u64, end: u64) -> ReadWord {
        ReadWord {
            text: text.into(),
            start: ms(start),
            end: ms(end),
            speaker: None,
        }
    }

    #[test]
    fn a_piece_has_seconds_to_spare_where_the_source_does() {
        let source = ms(100_000);
        assert_eq!(
            piece_range(range(30_000, 60_000), source),
            range(10_000, 80_000)
        );
        assert_eq!(piece_range(range(5_000, 95_000), source), range(0, 100_000));
        // A source read as a hair shorter than its last word.
        assert_eq!(
            piece_range(range(50_000, 100_200), source),
            range(30_000, 100_200)
        );
    }

    #[test]
    fn what_the_source_has_is_found_in_the_piece() {
        // Cut from the keyframe at 8.3 s, not from the 10 s asked.
        let (from, length) = (ms(8_300), ms(71_700));
        assert_eq!(
            in_piece(range(30_000, 60_000), from, length),
            range(21_700, 51_700)
        );
        assert_eq!(
            in_piece(range(1_000, 99_000), from, length),
            range(0, 71_700)
        );

        let said = [
            word("before", 7_000, 7_400),
            word("cut", 8_200, 8_600),
            word("first", 8_600, 9_000),
            word("last", 79_500, 80_000),
            word("over", 79_900, 80_100),
        ];
        assert_eq!(
            words_in_piece(&said, from, length),
            [word("first", 300, 700), word("last", 71_200, 71_700)]
        );
    }
}
