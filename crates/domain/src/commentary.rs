//! Excerpts for commentary or criticism (#479, docs/spec/dossier.md
//! *Excerpts for commentary*, ADR-0068): a stretch of someone else's
//! footage on the cut because the narration comments on it, that names the
//! sentences that do and what it is for.
//!
//! An excerpt belongs to the video and outlives any one cut: it keeps its
//! file, its stretches, its purpose, its ties and the way it was placed.
//! Bardo keeps what the user says of it and judges nothing.
//!
//! What it does on the cut is in `crate::commentary_cut`, and what is
//! measured of it in `crate::commentary_measures`.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::narration::key;
use crate::{
    ExcerptSound, MediaAssetId, Narration, RepositoryError, SourceRange, Timeline, VideoProjectId,
    min_length, sentences,
};

uuid_id!(
    /// Identifies one commentary excerpt.
    CommentaryExcerptId
);

/// The most characters the user's own words on an excerpt's purpose hold.
pub const PURPOSE_WORDS_MAX: usize = 300;

/// What an excerpt is for, as the user picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PurposeKind {
    /// What is being criticised.
    Criticised,
    /// An illustration of the argument.
    Illustration,
    /// A historical sequence.
    Historical,
    /// Another, in the user's own words.
    Another,
}

impl PurposeKind {
    pub const ALL: [PurposeKind; 4] = [
        PurposeKind::Criticised,
        PurposeKind::Illustration,
        PurposeKind::Historical,
        PurposeKind::Another,
    ];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            PurposeKind::Criticised => "criticised",
            PurposeKind::Illustration => "illustration",
            PurposeKind::Historical => "historical",
            PurposeKind::Another => "another",
        }
    }

    pub fn from_code(code: &str) -> Option<PurposeKind> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// What an excerpt is for: one of the kinds and the user's own words, both
/// left for later if they like.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Purpose {
    pub kind: Option<PurposeKind>,
    /// On one line, at most [`PURPOSE_WORDS_MAX`] characters.
    words: String,
}

impl Purpose {
    /// The purpose as typed, its words on one line; `None` when they are too
    /// long.
    pub fn new(kind: Option<PurposeKind>, words: &str) -> Option<Purpose> {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        (words.chars().count() <= PURPOSE_WORDS_MAX).then_some(Purpose { kind, words })
    }

    pub fn words(&self) -> &str {
        &self.words
    }

    /// Whether it says what the excerpt is for. *Another* alone does not.
    pub fn is_said(&self) -> bool {
        !self.words.is_empty() || !matches!(self.kind, None | Some(PurposeKind::Another))
    }
}

/// How an excerpt goes on the cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Placing {
    /// Over the pictures, under the voice, which goes on.
    #[default]
    OverVoice,
    /// The voice stops for it.
    InPause,
}

impl Placing {
    pub const ALL: [Placing; 2] = [Placing::OverVoice, Placing::InPause];

    /// Stable name stored in the database.
    pub fn code(self) -> &'static str {
        match self {
            Placing::OverVoice => "over-voice",
            Placing::InPause => "in-pause",
        }
    }

    pub fn from_code(code: &str) -> Option<Placing> {
        Self::ALL.into_iter().find(|placing| placing.code() == code)
    }
}

/// A sentence the user says comments on an excerpt. It holds on to the
/// words: in another narration it is the sentence that says the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TiedSentence {
    pub text: String,
    /// Its place among the narration's sentences when it was tied.
    pub place: usize,
}

/// A sentence of the narration that the cut plays, whole or in part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpokenSentence {
    /// Its place among the narration's sentences.
    pub place: usize,
    pub text: String,
    /// Where on the cut it starts being heard.
    pub at: Duration,
    /// Where on the cut it stops.
    pub until: Duration,
}

impl SpokenSentence {
    pub fn tie(&self) -> TiedSentence {
        TiedSentence {
            text: self.text.clone(),
            place: self.place,
        }
    }
}

/// The sentences of `narration` that `timeline` plays, in their order.
pub fn spoken_sentences(timeline: &Timeline, narration: &Narration) -> Vec<SpokenSentence> {
    let words: Vec<(Duration, Duration)> = narration
        .words()
        .map(|(_, timing)| (timing.start, timing.end))
        .collect();
    sentences(narration)
        .into_iter()
        .enumerate()
        .filter_map(|(place, sentence)| {
            let mut heard = timeline.speech(words[sentence.words].iter().copied());
            // A cut goes on the nearest frame, which may leave a sliver of a
            // word on the other side of it.
            if heard.iter().any(is_heard) {
                heard.retain(is_heard);
            }
            Some(SpokenSentence {
                place,
                text: one_line(&narration.text.as_str()[sentence.text]),
                at: heard.first()?.0,
                until: heard.iter().map(|stretch| stretch.1).max()?,
            })
        })
        .collect()
}

/// Whether a stretch of speech is long enough to be more than the sliver a
/// cut on a frame leaves of a word.
fn is_heard(&(start, end): &(Duration, Duration)) -> bool {
    end.saturating_sub(start) > min_length() / 2
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What `tie` is among `spoken`: the sentence with the same words, whatever
/// their case, accents, punctuation and spaces, the nearest to its place
/// when several have them. `None` when the tie is lost.
pub fn held<'a>(tie: &TiedSentence, spoken: &'a [SpokenSentence]) -> Option<&'a SpokenSentence> {
    let words = said(&tie.text);
    spoken
        .iter()
        .filter(|sentence| said(&sentence.text) == words)
        .min_by_key(|sentence| sentence.place.abs_diff(tie.place))
}

/// `tie`, made when the full stop of `Dr.` ended a sentence (#1050), as the
/// sentence of `text` that has its words now. `None` when `text` did not
/// have it, or has it as it was.
pub fn moved_tie(text: &str, tie: &TiedSentence) -> Option<TiedSentence> {
    let words = crate::spoken_words(text);
    let read = |span: Range<usize>| &text[words[span.start].start..words[span.end - 1].end];
    let wanted = said(&tie.text);
    let (place, _) = crate::scene::spans_at_every_stop(text, &words)
        .into_iter()
        .enumerate()
        .filter(|(_, span)| said(read(span.clone())) == wanted)
        .min_by_key(|(place, _)| place.abs_diff(tie.place))?;
    let place = *crate::moved_sentences(text).get(place)?;
    let span = crate::scene::sentence_spans(text, &words)
        .get(place)?
        .clone();
    let moved = TiedSentence {
        text: one_line(read(span)),
        place,
    };
    (moved != *tie).then_some(moved)
}

/// The words of `text` as they are compared: letters and digits alone.
fn said(text: &str) -> String {
    text.split_whitespace().map(key).collect()
}

/// A stretch of footage declared as commentary or criticism.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentaryExcerpt {
    pub id: CommentaryExcerptId,
    pub project: VideoProjectId,
    /// The declared import it is of.
    pub asset: MediaAssetId,
    /// What it plays of the file, in order: as it was picked, then as the
    /// last cut that played it had it.
    pub stretches: Vec<SourceRange>,
    pub purpose: Purpose,
    pub ties: Vec<TiedSentence>,
    /// How it was last placed.
    pub placing: Placing,
    /// What it sounds like (#752): as it was placed, then as the last cut
    /// that played it had it.
    pub sound: ExcerptSound,
    pub created_at: SystemTime,
}

impl CommentaryExcerpt {
    /// An excerpt of `asset` just picked, with nothing said of it yet.
    pub fn picked(
        project: VideoProjectId,
        asset: MediaAssetId,
        stretch: SourceRange,
        placing: Placing,
        now: SystemTime,
    ) -> CommentaryExcerpt {
        CommentaryExcerpt {
            id: CommentaryExcerptId::new(),
            project,
            asset,
            stretches: vec![stretch],
            purpose: Purpose::default(),
            ties: Vec::new(),
            placing,
            sound: ExcerptSound::placed(placing),
            created_at: now,
        }
    }

    /// This excerpt for `project`'s copy of the file, `asset`: what a
    /// version in another language starts with. `ties` are its own, since
    /// it speaks other words.
    pub fn copied(
        &self,
        project: VideoProjectId,
        asset: MediaAssetId,
        ties: Vec<TiedSentence>,
    ) -> CommentaryExcerpt {
        CommentaryExcerpt {
            id: CommentaryExcerptId::new(),
            project,
            asset,
            ties,
            ..self.clone()
        }
    }

    /// Its ties among `spoken`: the sentences held, in the order they are
    /// spoken and each once, and the words of those lost.
    pub fn ties_among(&self, spoken: &[SpokenSentence]) -> (Vec<SpokenSentence>, Vec<String>) {
        let mut kept: Vec<SpokenSentence> = Vec::new();
        let mut lost = Vec::new();
        for tie in &self.ties {
            match held(tie, spoken) {
                Some(sentence) if kept.contains(sentence) => {}
                Some(sentence) => kept.push(sentence.clone()),
                None => lost.push(tie.text.clone()),
            }
        }
        kept.sort_by_key(|sentence| (sentence.at, sentence.place));
        (kept, lost)
    }
}

/// Persistence port for commentary excerpts. What an excerpt plays is also
/// written by saving a cut that plays it.
pub trait CommentaryExcerptRepository: Send + Sync {
    /// The project's excerpts, the oldest first.
    fn commentary_excerpts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<CommentaryExcerpt>, RepositoryError>;

    /// Keeps `excerpts`, new or changed; all or none.
    fn save_commentary_excerpts(
        &self,
        excerpts: &[CommentaryExcerpt],
    ) -> Result<(), RepositoryError>;

    /// Forgets an excerpt; the project's saved cut must not play it.
    fn remove_commentary_excerpt(&self, id: CommentaryExcerptId) -> Result<(), RepositoryError>;
}

impl<T: CommentaryExcerptRepository + ?Sized> CommentaryExcerptRepository for Arc<T> {
    fn commentary_excerpts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<CommentaryExcerpt>, RepositoryError> {
        (**self).commentary_excerpts(project)
    }

    fn save_commentary_excerpts(
        &self,
        excerpts: &[CommentaryExcerpt],
    ) -> Result<(), RepositoryError> {
        (**self).save_commentary_excerpts(excerpts)
    }

    fn remove_commentary_excerpt(&self, id: CommentaryExcerptId) -> Result<(), RepositoryError> {
        (**self).remove_commentary_excerpt(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spoken(place: usize, text: &str) -> SpokenSentence {
        SpokenSentence {
            place,
            text: text.into(),
            at: Duration::from_secs(place as u64),
            until: Duration::from_secs(place as u64 + 1),
        }
    }

    fn tie(place: usize, text: &str) -> TiedSentence {
        TiedSentence {
            text: text.into(),
            place,
        }
    }

    #[test]
    fn a_tie_finds_the_same_words_nearest_to_its_place() {
        let said = [
            spoken(0, "It is a shadow."),
            spoken(3, "É só uma SOMBRA!"),
            spoken(4, "It is a shadow."),
        ];
        assert_eq!(held(&tie(1, "it is  a shadow"), &said), Some(&said[0]));
        assert_eq!(held(&tie(9, "It is a shadow…"), &said), Some(&said[2]));
        assert_eq!(held(&tie(0, "e so uma sombra"), &said), Some(&said[1]));
        assert_eq!(held(&tie(0, "It is a shade."), &said), None);
    }

    #[test]
    fn ties_say_which_hold_and_which_are_lost() {
        let mut excerpt = CommentaryExcerpt::picked(
            VideoProjectId::new(),
            MediaAssetId::new(),
            SourceRange {
                start: Duration::ZERO,
                end: Duration::from_secs(9),
            },
            Placing::default(),
            SystemTime::UNIX_EPOCH,
        );
        excerpt.ties = vec![tie(4, "Third."), tie(9, "Gone."), tie(0, "First.")];
        let said = [spoken(0, "First."), spoken(4, "Third.")];
        let (held, lost) = excerpt.ties_among(&said);
        assert_eq!(held, said);
        assert_eq!(lost, ["Gone."]);
    }

    #[test]
    fn a_purpose_is_said_by_its_kind_or_its_words() {
        let purpose = |kind, words| Purpose::new(kind, words).unwrap();
        assert!(!purpose(None, " ").is_said());
        assert!(!purpose(Some(PurposeKind::Another), "").is_said());
        assert!(purpose(Some(PurposeKind::Historical), "").is_said());
        assert!(purpose(Some(PurposeKind::Another), "a\n joke").is_said());
        assert_eq!(purpose(None, "a\n joke ").words(), "a joke");
        assert!(Purpose::new(None, &"x".repeat(301)).is_none());
        for kind in PurposeKind::ALL {
            assert_eq!(PurposeKind::from_code(kind.code()), Some(kind));
        }
        for placing in Placing::ALL {
            assert_eq!(Placing::from_code(placing.code()), Some(placing));
        }
    }
}
