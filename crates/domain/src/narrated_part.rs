//! What a narrator says before a highlight or after it (#715,
//! `docs/spec/highlights.md`, *The channel's own part*): one or two
//! sentences of the channel's own, over the picture of the highlight.
//!
//! The text comes first and waits for the user: it is written by a model or
//! by hand, and only read aloud once they say so. What is read is another
//! file of the video, made under a new name each time, so a cut knows when
//! what it plays was read again.
//!
//! What a model writes says nothing the highlight does not say, or is worded
//! as the channel's view. Bardo checks what a check can tell ([`unfounded`])
//! and shows the user the rest.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::sentence_end::ends_sentence;
use crate::{
    ContentLanguage, PersonaId, ProfileId, ReadWord, RepositoryError, VideoProjectId, VoiceRef,
};

/// The longest text of a part, in characters: two full sentences.
pub const PART_TEXT_LIMIT: usize = 320;

/// Which end of the highlight a part is read at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartPlace {
    Opening,
    Closing,
}

impl PartPlace {
    pub const ALL: [PartPlace; 2] = [PartPlace::Opening, PartPlace::Closing];

    pub fn code(self) -> &'static str {
        match self {
            PartPlace::Opening => "opening",
            PartPlace::Closing => "closing",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.code() == code)
    }
}

/// What the text does for who watches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// Who speaks and what about.
    #[default]
    Context,
    /// A question the highlight answers, or leaves.
    Question,
    /// What the channel makes of it.
    View,
}

impl PartKind {
    pub const ALL: [PartKind; 3] = [PartKind::Context, PartKind::Question, PartKind::View];

    pub fn code(self) -> &'static str {
        match self {
            PartKind::Context => "context",
            PartKind::Question => "question",
            PartKind::View => "view",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// What the highlight's picture does while the narrator speaks. Its sound is
/// silent in all of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PartBackdrop {
    /// One frame of it, held.
    #[default]
    Held,
    /// The same frame, blurred.
    Blurred,
    /// It plays on without its sound.
    Muted,
}

impl PartBackdrop {
    pub const ALL: [PartBackdrop; 3] = [
        PartBackdrop::Held,
        PartBackdrop::Blurred,
        PartBackdrop::Muted,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PartBackdrop::Held => "held",
            PartBackdrop::Blurred => "blurred",
            PartBackdrop::Muted => "muted",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|backdrop| backdrop.code() == code)
            .unwrap_or_default()
    }
}

/// Where what a part says comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartBasis {
    /// The user wrote it, or changed it.
    #[default]
    Own,
    /// The highlight says it, in these sentences of its.
    Said(Vec<String>),
    /// It is the channel's view, and worded so.
    View,
    /// It names these, which the highlight does not say.
    Unfounded(Vec<String>),
}

impl PartBasis {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a basis becomes JSON")
    }

    pub fn from_json(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// Whether the text may be read aloud with nobody having looked at it.
    pub fn holds(&self) -> bool {
        !matches!(self, PartBasis::Unfounded(_))
    }
}

/// A part as it was read aloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPart {
    /// Its file in the video's folder.
    pub file: String,
    /// What was read.
    pub text: String,
    /// Who read it.
    pub narrator: String,
    pub voice: VoiceRef,
    /// The model that read it.
    pub model: String,
    /// Whether who watches could take the voice for a person's.
    pub realistic: bool,
    pub length: Duration,
    /// Its words, in the file's time.
    pub words: Vec<ReadWord>,
    pub read_at: SystemTime,
}

/// What a narrator says at one end of a highlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarratedPart {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub place: PartPlace,
    pub kind: PartKind,
    pub backdrop: PartBackdrop,
    /// Who reads it; `None` for the video's own narrator.
    pub narrator: Option<PersonaId>,
    /// What it says, or will; empty until it is written.
    pub text: String,
    pub basis: PartBasis,
    /// It goes on to be read as soon as it is written, where it says
    /// nothing the highlight does not.
    pub straight_on: bool,
    pub read: Option<ReadPart>,
}

/// How far a part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartStanding {
    ToWrite,
    /// Written, and not read aloud as it is now.
    ToRead,
    Read,
}

impl NarratedPart {
    pub fn new(project: VideoProjectId, owner: ProfileId, place: PartPlace) -> Self {
        Self {
            project,
            owner,
            place,
            kind: PartKind::default(),
            backdrop: PartBackdrop::default(),
            narrator: None,
            text: String::new(),
            basis: PartBasis::Own,
            straight_on: false,
            read: None,
        }
    }

    pub fn standing(&self) -> PartStanding {
        match &self.read {
            _ if self.text.is_empty() => PartStanding::ToWrite,
            Some(read) if read.text == self.text => PartStanding::Read,
            _ => PartStanding::ToRead,
        }
    }

    /// Whether it waits for the user: written, and either they are to see
    /// it first or it says something the highlight does not.
    pub fn waits(&self) -> bool {
        self.standing() == PartStanding::ToRead && !(self.straight_on && self.basis.holds())
    }

    /// A new file for it to be read into.
    pub fn new_file(place: PartPlace) -> String {
        format!("narrated-{}-{}.mp3", place.code(), uuid::Uuid::new_v4())
    }
}

/// `text` as a part keeps it: one line; `None` when nothing is left or it is
/// too long.
pub fn part_text(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let speaks = text.chars().any(char::is_alphanumeric);
    (speaks && text.chars().count() <= PART_TEXT_LIMIT).then_some(text)
}

/// A word as it is looked up: lowercase, only its letters and digits, with
/// what follows an apostrophe left out.
fn looked_up(word: &str) -> String {
    let word = word
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let stem = match word.split_once(['\'', '’']) {
        // *Maria's* is *Maria*, and *l'Oréal* is *Oréal*.
        Some((before, after)) if before.chars().count() <= 2 => after,
        Some((before, _)) => before,
        None => &word,
    };
    stem.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The numbers and the names in `text` that are nowhere in `known`: the
/// words of the highlight, its title, its credit, the channel's name. What a
/// number or a name says is a fact, and one the highlight does not have
/// cannot come from it. The first word of a sentence says nothing by its
/// capital, and no word does in German.
pub fn unfounded(text: &str, known: &[&str], language: ContentLanguage) -> Vec<String> {
    let known: HashSet<String> = known
        .iter()
        .flat_map(|text| text.split(|c: char| c.is_whitespace() || c == '-' || c == '/'))
        .map(looked_up)
        .filter(|word| !word.is_empty())
        .collect();
    let mut missing: Vec<String> = Vec::new();
    let mut starts = true;
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .collect();
    for (index, word) in words.iter().enumerate() {
        let form = looked_up(word);
        if form.is_empty() {
            continue;
        }
        let number = form.chars().any(char::is_numeric);
        let core = word.trim_start_matches(|c: char| !c.is_alphanumeric());
        // *I* and *I'm* are no names.
        let named = core.chars().next().is_some_and(char::is_uppercase)
            && form.chars().count() > 1
            && !(language == ContentLanguage::English && core.starts_with("I'"));
        let name = named && !starts && language != ContentLanguage::German;
        let shown = word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
        if (number || name) && !known.contains(&form) && !missing.contains(&shown) {
            missing.push(shown);
        }
        let word = |index: usize| words.get(index).copied();
        let before = index.checked_sub(1).and_then(word);
        starts = ends_sentence(before, words[index], word(index + 1))
            || words[index]
                .trim_end_matches(['"', '\'', '”', '’', '»', ')', ']'])
                .ends_with(':');
    }
    missing
}

/// Persistence port for the narrated parts of highlights: one to each end of
/// a video.
pub trait NarratedPartRepository: Send + Sync {
    /// The parts of `project`, the opening first.
    fn narrated_parts(&self, project: VideoProjectId)
    -> Result<Vec<NarratedPart>, RepositoryError>;

    /// Keeps `part` in place of the one at its end of the video. `false`,
    /// and nothing kept, when the video is gone.
    fn save_narrated_part(&self, part: &NarratedPart) -> Result<bool, RepositoryError>;

    /// Forgets the part at that end.
    fn remove_narrated_part(
        &self,
        project: VideoProjectId,
        place: PartPlace,
    ) -> Result<(), RepositoryError>;
}

impl<T: NarratedPartRepository + ?Sized> NarratedPartRepository for Arc<T> {
    fn narrated_parts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<NarratedPart>, RepositoryError> {
        (**self).narrated_parts(project)
    }

    fn save_narrated_part(&self, part: &NarratedPart) -> Result<bool, RepositoryError> {
        (**self).save_narrated_part(part)
    }

    fn remove_narrated_part(
        &self,
        project: VideoProjectId,
        place: PartPlace,
    ) -> Result<(), RepositoryError> {
        (**self).remove_narrated_part(project, place)
    }
}

/// What is asked of the narrator when a highlight is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartChoice {
    pub opening: Option<PartKind>,
    pub closing: Option<PartKind>,
    pub backdrop: PartBackdrop,
    /// Who reads; `None` for the channel's narrator.
    pub narrator: Option<PersonaId>,
    /// Whether what is written is read with nobody having looked at it.
    pub straight_on: bool,
}

impl PartChoice {
    pub fn at(&self, place: PartPlace) -> Option<PartKind> {
        match place {
            PartPlace::Opening => self.opening,
            PartPlace::Closing => self.closing,
        }
    }

    pub fn set(&mut self, place: PartPlace, kind: Option<PartKind>) {
        match place {
            PartPlace::Opening => self.opening = kind,
            PartPlace::Closing => self.closing = kind,
        }
    }

    /// Whether anything is asked.
    pub fn any(&self) -> bool {
        self.opening.is_some() || self.closing.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "They told me nobody would read it. In 2009 I sent the book to Clara \
                        and she called me back in twenty minutes.";

    fn missing(text: &str) -> Vec<String> {
        unfounded(
            text,
            &[SAID, "The phone call", "Night Talks"],
            ContentLanguage::English,
        )
    }

    #[test]
    fn a_name_or_a_number_the_highlight_does_not_say_is_found() {
        assert!(missing("What do you do when nobody will read your book? Clara did.").is_empty());
        assert!(missing("Clara's call came back in 2009.").is_empty());
        assert!(missing("On Night Talks, I'd say this is the best part.").is_empty());
        assert_eq!(
            missing("In 2011, the writer Paul Auster sold 40,000 copies in Paris."),
            ["2011", "Paul", "Auster", "40,000", "Paris"]
        );
        // The start of a sentence has a capital whatever the word is.
        assert!(missing("Rejection hurts. Persistence pays.").is_empty());
        // Every noun has one in German, where only numbers tell.
        assert_eq!(
            unfounded(
                "Ein Buch, das niemand las: 14 Verlage.",
                &[SAID],
                ContentLanguage::German
            ),
            ["14"]
        );
    }

    #[test]
    fn a_text_is_one_line_with_something_to_say() {
        assert_eq!(part_text("  One\n line. ").as_deref(), Some("One line."));
        assert_eq!(part_text(" … "), None);
        assert_eq!(part_text(&"a".repeat(PART_TEXT_LIMIT + 1)), None);
    }

    #[test]
    fn a_part_waits_unless_it_goes_straight_on_and_holds() {
        let mut part =
            NarratedPart::new(VideoProjectId::new(), ProfileId::new(), PartPlace::Opening);
        assert_eq!(part.standing(), PartStanding::ToWrite);
        assert!(!part.waits());
        part.text = "Who reads a first book?".into();
        assert_eq!(part.standing(), PartStanding::ToRead);
        assert!(part.waits());
        part.straight_on = true;
        assert!(!part.waits());
        part.basis = PartBasis::Unfounded(vec!["Paris".into()]);
        assert!(part.waits(), "it says what the highlight does not");
        assert_eq!(PartBasis::from_json(&part.basis.to_json()), part.basis);
    }
}
