//! Captions in another language (#718, `docs/spec/highlights.md`,
//! *Languages*): each line of a highlight's captions may hold the same thing
//! said in one other language, shown in its place or under it.
//!
//! A translation is made a sentence at a time, because a line is half a
//! sentence and half a sentence translates badly, and then shared out over
//! the lines of its sentence. A line keeps its share as it keeps its text:
//! with the times it has, so whatever moves, trims or removes the line does
//! the same to both, and no cut leaves a translation behind.
//!
//! What was translated is remembered by what it says ([`Translations`]), so
//! a sentence the cut gives up and takes back is not paid for again. What
//! the user typed is theirs: nothing made later writes over it.

use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::part_cut::slot_of;
use crate::sentence_end::ends_sentence;
use crate::{
    Caption, Captions, ContentLanguage, Edit, EditError, MAX_CAPTION_CHARS, ReadWord,
    RepositoryError, Timeline, VideoProjectId, caption_text,
};

/// A silence this long ends a sentence no mark ended.
const APART: Duration = Duration::from_millis(1_500);
/// The longest a sentence with no mark in it gets, in characters.
const SENTENCE_LIMIT: usize = 400;

/// What captions do with the other language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TranslationShown {
    /// Nothing: they say what is said.
    #[default]
    Off,
    /// It takes the place of what is said.
    Instead,
    /// It goes under what is said.
    Under,
}

impl TranslationShown {
    pub const ALL: [TranslationShown; 3] = [
        TranslationShown::Off,
        TranslationShown::Instead,
        TranslationShown::Under,
    ];

    pub fn code(self) -> &'static str {
        match self {
            TranslationShown::Off => "off",
            TranslationShown::Instead => "instead",
            TranslationShown::Under => "under",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|shown| shown.code() == code)
            .unwrap_or_default()
    }
}

/// The other language a highlight's captions are asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CaptionLanguage {
    pub shown: TranslationShown,
    pub language: ContentLanguage,
}

impl CaptionLanguage {
    /// The language it is translated into, when it is.
    pub fn target(&self) -> Option<ContentLanguage> {
        (self.shown != TranslationShown::Off).then_some(self.language)
    }
}

/// Something said, and the same in another language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslatedText {
    /// What was translated, covered words covered.
    pub source: String,
    pub text: String,
}

/// The other language of a cut's captions. What each line says in it is on
/// the line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptionTranslation {
    pub language: ContentLanguage,
    pub shown: TranslationShown,
    /// The opening line in it.
    pub opening: Option<TranslatedText>,
}

#[derive(Serialize, Deserialize)]
struct StoredTranslation {
    language: String,
    #[serde(default)]
    shown: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening: Option<TranslatedText>,
}

impl CaptionTranslation {
    pub fn choice(&self) -> CaptionLanguage {
        CaptionLanguage {
            shown: self.shown,
            language: self.language,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&StoredTranslation {
            language: self.language.code().to_owned(),
            shown: self.shown.code().to_owned(),
            opening: self.opening.clone(),
        })
        .expect("a translation becomes JSON")
    }

    /// The one stored as `json`; `None` for one that does not read.
    pub fn from_json(json: &str) -> Option<Self> {
        let stored: StoredTranslation = serde_json::from_str(json).ok()?;
        Some(Self {
            language: stored.language.parse().ok()?,
            shown: TranslationShown::from_code_or_default(&stored.shown),
            opening: stored.opening,
        })
    }
}

/// What captions hold of another language, all of it: how it is changed at
/// once, and undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslatedCaptions {
    pub(crate) translation: Option<CaptionTranslation>,
    /// What each line says in it, in order.
    pub(crate) texts: Vec<Option<String>>,
}

/// What was translated for a video into one language, the latest last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translations(pub Vec<TranslatedText>);

impl Translations {
    /// The latest translation of `source`.
    pub fn of(&self, source: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find(|made| made.source == source)
            .map(|made| made.text.as_str())
    }

    /// Whether `text` is as one of them was made.
    fn made(&self, text: &str) -> bool {
        self.0.iter().any(|made| same_words(&made.text, text))
    }
}

fn same_words(one: &str, other: &str) -> bool {
    one.split_whitespace().eq(other.split_whitespace())
}

/// What the captions of a cut are filled from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptionSources {
    pub made: Translations,
    /// The language the narrator speaks around the highlight: those lines
    /// need no translation into it.
    pub narrated: ContentLanguage,
    /// What each dub made into the language says, the latest last, in use or
    /// not: it is paid for, so its words stay the captions' when the voice
    /// goes back to the one filmed.
    pub dubs: Vec<Vec<ReadWord>>,
}

impl CaptionSources {
    /// Whether `text` is as it was made, and not typed.
    fn made(&self, text: &str) -> bool {
        let words: Vec<&str> = text.split_whitespace().collect();
        self.made.made(text)
            || (!words.is_empty()
                && (self.dubs.iter()).any(|dub| {
                    dub.windows(words.len())
                        .any(|said| said.iter().map(|word| &word.text).eq(words.iter()))
                }))
    }
}

/// Persistence port for what was translated of a video's captions.
pub trait CaptionTranslationRepository: Send + Sync {
    /// What was translated for `project` into `language`, the latest last.
    fn caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
    ) -> Result<Translations, RepositoryError>;

    /// Keeps `made` as the latest, all or none.
    fn add_caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
        made: &[TranslatedText],
    ) -> Result<(), RepositoryError>;
}

impl<T: CaptionTranslationRepository + ?Sized> CaptionTranslationRepository for std::sync::Arc<T> {
    fn caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
    ) -> Result<Translations, RepositoryError> {
        (**self).caption_translations(project, language)
    }

    fn add_caption_translations(
        &self,
        project: VideoProjectId,
        language: ContentLanguage,
        made: &[TranslatedText],
    ) -> Result<(), RepositoryError> {
        (**self).add_caption_translations(project, language, made)
    }
}

/// `lines` as the sentences they say, by index: up to the line a sentence
/// ends on, a long silence, or the end of what one voice says.
fn sentences(lines: &[Caption]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut chars = 0;
    for (index, line) in lines.iter().enumerate() {
        let length = line.text.chars().count() + 1;
        let goes_on = index
            .checked_sub(1)
            .map(|before| &lines[before])
            .is_some_and(|before| {
                let mut said = before.text.split(' ').rev();
                let (word, earlier) = (said.next().unwrap_or_default(), said.next());
                !ends_sentence(earlier, word, line.text.split(' ').next())
                    && line.start.saturating_sub(before.end) < APART
                    && slot_of(line.start) == slot_of(before.start)
                    && chars + length <= SENTENCE_LIMIT
            });
        match found.last_mut() {
            Some(last) if goes_on => {
                last.end = index + 1;
                chars += length;
            }
            _ => {
                found.push(index..index + 1);
                chars = length;
            }
        }
    }
    found
}

/// `text` on a line of captions: no longer than one is, cut after a word.
fn fitted(words: &[&str]) -> String {
    let mut text = String::new();
    for word in words {
        if text.chars().count() + 1 + word.chars().count() > MAX_CAPTION_CHARS {
            break;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    text
}

/// `text` shared out over lines, each getting about as much of it as it has
/// of the sentence (`weights`); cut between words, and rather after a mark
/// when one is near. Of a text shorter than its lines, the last get nothing.
fn shared_out(text: &str, weights: &[usize]) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let total: usize = weights.iter().sum::<usize>().max(1);
    let chars: usize = words.iter().map(|word| word.chars().count() + 1).sum();
    let mut shares = Vec::with_capacity(weights.len());
    let (mut from, mut taken, mut asked) = (0, 0, 0);
    for (index, weight) in weights.iter().enumerate() {
        asked += weight;
        // One word is left for each line after this one that has a share.
        let after = weights[index + 1..].iter().filter(|w| **w > 0).count();
        let last = (words.len().saturating_sub(after)).max((from + 1).min(words.len()));
        let mut to = from;
        if *weight > 0 {
            while to < last {
                let next = words[to].chars().count() + 1;
                // A word goes where most of it falls.
                if to > from && (taken + next / 2) * total > asked * chars {
                    break;
                }
                taken += next;
                to += 1;
            }
            if after == 0 {
                to = words.len();
            } else if to > from + 2
                && ends_with_mark(words[to - 2])
                && !ends_with_mark(words[to - 1])
            {
                to -= 1;
                taken -= words[to].chars().count() + 1;
            }
        }
        shares.push(fitted(&words[from..to]));
        from = to;
    }
    shares
}

fn ends_with_mark(word: &str) -> bool {
    word.ends_with([',', ';', ':', '.', '!', '?', '…', '–', '—'])
}

/// The words of `dub` said while each of `lines`, those of one sentence, is
/// up; `None` when the dub says nothing there.
fn dubbed(lines: &[Caption], next: Option<Duration>, dub: &[ReadWord]) -> Option<Vec<String>> {
    let first = lines.first()?.start;
    let end = next.unwrap_or(Duration::MAX);
    // What is said in a silence before the sentence starts goes with the
    // one before it, unless it is just before it.
    let early = first.saturating_sub(Duration::from_millis(250));
    let shares: Vec<Vec<&str>> = (0..lines.len())
        .map(|index| {
            let from = if index == 0 {
                early
            } else {
                lines[index].start
            };
            let to = lines.get(index + 1).map_or(end, |after| after.start);
            dub.iter()
                .filter(|word| {
                    let middle = word.start + word.end.saturating_sub(word.start) / 2;
                    from <= middle && middle < to
                })
                .map(|word| word.text.as_str())
                .collect()
        })
        .collect();
    (shares.iter().any(|words| !words.is_empty()))
        .then(|| shares.iter().map(|words| fitted(words)).collect())
}

impl Captions {
    /// The other language they have, shown or not.
    pub fn translation(&self) -> Option<&CaptionTranslation> {
        self.translation.as_ref()
    }

    /// The language they are shown in beside, or in place of, the one
    /// spoken.
    pub fn target(&self) -> Option<ContentLanguage> {
        self.translation.as_ref()?.choice().target()
    }

    /// Whether every line's translation can be kept.
    pub(crate) fn translations_hold(&self) -> bool {
        self.lines.iter().all(|line| {
            line.translation.as_ref().is_none_or(|text| {
                text.is_empty() || caption_text(text).as_deref() == Some(text.as_str())
            })
        })
    }

    fn translated(&self) -> TranslatedCaptions {
        TranslatedCaptions {
            translation: self.translation.clone(),
            texts: (self.lines.iter())
                .map(|line| line.translation.clone())
                .collect(),
        }
    }
}

/// How a sentence of the captions stands in the other language.
enum Standing {
    /// Its lines have what they are to have.
    Settled,
    /// These go on its lines.
    Fill(Vec<Option<String>>),
    /// This is to be translated.
    Waits(String),
}

impl Timeline {
    /// How the sentence of `lines` stands, filled from `sources`.
    fn standing(&self, lines: &Range<usize>, sources: &CaptionSources) -> Standing {
        let all = &self.captions.lines;
        let of = &all[lines.clone()];
        let whole: Vec<&str> = of.iter().map(|line| line.text.as_str()).collect();
        let source = self.touches.masked_text(&whole.join(" "));
        let has: Vec<Option<&str>> = of.iter().map(|line| line.translation.as_deref()).collect();
        let lacks = has.contains(&None);
        let joined = has.iter().flatten().copied().collect::<Vec<_>>().join(" ");
        let as_made = !lacks && sources.made(&joined);
        if !lacks && !as_made {
            return Standing::Settled;
        }
        let next = all
            .get(lines.end)
            .map(|line| line.start.saturating_sub(Duration::from_millis(250)));
        let dub = (self.piece.as_ref())
            .and_then(|piece| piece.dub.as_ref())
            .filter(|dub| {
                Some(dub.language) == self.captions.translation.as_ref().map(|t| t.language)
            })
            .and_then(|dub| dubbed(of, next, &dub.words));
        let shares = match (dub, sources.made.of(&source)) {
            (Some(shares), _) => shares,
            (None, Some(text)) => {
                let weights: Vec<usize> = of.iter().map(|line| self.weight(line)).collect();
                if as_made && same_words(text, &joined) {
                    return Standing::Settled;
                }
                shared_out(text, &weights)
            }
            (None, None) => {
                let kept = (sources.dubs.iter().rev()).find_map(|said| dubbed(of, next, said));
                match kept {
                    Some(shares) => shares,
                    None => return Standing::Waits(source),
                }
            }
        };
        if as_made && same_words(&shares.join(" "), &joined) {
            return Standing::Settled;
        }
        // What the user typed on a line of it stays.
        Standing::Fill(
            has.iter()
                .zip(shares)
                .map(|(has, share)| match has {
                    Some(text) if lacks => Some((*text).to_owned()),
                    _ => Some(share),
                })
                .collect(),
        )
    }

    /// How much of its sentence `line` is: nothing when all it says is left
    /// out of the cut as fillers.
    fn weight(&self, line: &Caption) -> usize {
        let filler = |word: &str| {
            let form = crate::word_list::filler_form(word);
            (self.touches.fillers.iter().flatten())
                .any(|listed| crate::word_list::filler_form(listed) == form)
        };
        if line.text.split(' ').all(filler) {
            0
        } else {
            line.text.chars().count()
        }
    }

    /// The sentences of the captions that are for translating: all but what
    /// the narrator says in the language already.
    fn sentences_to(&self, sources: &CaptionSources) -> Vec<Range<usize>> {
        let Some(translation) = &self.captions.translation else {
            return Vec::new();
        };
        let lines = &self.captions.lines;
        sentences(lines)
            .into_iter()
            .filter(|of| {
                translation.language != sources.narrated || slot_of(lines[of.start].start).is_zero()
            })
            .collect()
    }

    /// Fills what the captions lack of their other language from `sources`.
    /// What the user typed stays.
    pub fn take_translations(&mut self, sources: &CaptionSources) {
        for of in self.sentences_to(sources) {
            if let Standing::Fill(texts) = self.standing(&of, sources) {
                for (line, text) in self.captions.lines[of].iter_mut().zip(texts) {
                    line.translation = text;
                }
            }
        }
        let opening = self.opening_source();
        if let Some(translation) = &mut self.captions.translation {
            let has = translation.opening.as_ref().map(|made| &made.source);
            if has != opening.as_ref() {
                translation.opening = opening.and_then(|source| {
                    let text = sources.made.of(&source)?.to_owned();
                    Some(TranslatedText { source, text })
                });
            }
        }
    }

    /// The opening line as it is translated, when the cut shows one.
    fn opening_source(&self) -> Option<String> {
        self.opening_line_span()?;
        Some(self.touches.masked_text(self.touches.line.trim()))
    }

    /// The opening line, when it is still to be translated.
    fn opening_waiting(&self, sources: &CaptionSources) -> Option<String> {
        let translation = self.captions.translation.as_ref()?;
        // Under what is said there is no room for a second opening line.
        (translation.shown == TranslationShown::Instead)
            .then(|| self.opening_source())
            .flatten()
            .filter(|source| {
                translation.opening.as_ref().map(|made| &made.source) != Some(source)
                    && sources.made.of(source).is_none()
            })
    }

    /// Whether the opening line is all there is to translate.
    pub fn only_opening_waits(&self, sources: &CaptionSources) -> bool {
        (self.opening_waiting(sources)).is_some_and(|source| self.to_translate(sources) == [source])
    }

    /// What the opening line says in the other language while it shows in
    /// it: nothing yet when it is still to be translated. `None` when it
    /// shows as written.
    pub fn translated_opening(&self) -> Option<&str> {
        let translation = (self.captions.translation.as_ref())
            .filter(|translation| translation.shown == TranslationShown::Instead)?;
        let source = self.opening_source()?;
        let made = (translation.opening.as_ref()).filter(|made| made.source == source);
        Some(made.map_or("", |made| &made.text))
    }

    /// The edit that has the opening line say `text` in the other language;
    /// with none, what `sources` have for it. `None` when nothing changes.
    pub fn opening_in(&self, text: &str, sources: &CaptionSources) -> Option<Edit> {
        self.translated_opening()?;
        let source = self.opening_source()?;
        let mut other = self.clone();
        other.captions.translation.as_mut()?.opening = (!text.is_empty()).then(|| TranslatedText {
            source,
            text: text.to_owned(),
        });
        if text.is_empty() {
            other.take_translations(sources);
        }
        (other.captions.translation != self.captions.translation)
            .then(|| Edit::SetCaptionTranslation(Box::new(other.captions.translated())))
    }

    /// What the cut plays and shows that is still to be translated, each
    /// thing once, in order; covered words covered.
    pub fn to_translate(&self, sources: &CaptionSources) -> Vec<String> {
        if self.captions.target().is_none() {
            return Vec::new();
        }
        let mut texts: Vec<String> = self.opening_waiting(sources).into_iter().collect();
        let played: std::collections::HashSet<usize> = (self.caption_spans().iter())
            .map(|span| span.index)
            .collect();
        for of in self.sentences_to(sources) {
            if of.clone().any(|line| played.contains(&line))
                && let Standing::Waits(text) = self.standing(&of, sources)
                && !texts.contains(&text)
            {
                texts.push(text);
            }
        }
        texts
    }

    /// The edit that shows the captions as `choice` says, with what
    /// `sources` have of that language on their lines.
    pub fn captions_in(&self, choice: CaptionLanguage, sources: &CaptionSources) -> Edit {
        let mut other = self.clone();
        other.set_caption_language(choice);
        other.take_translations(sources);
        Edit::SetCaptionTranslation(Box::new(other.captions.translated()))
    }

    /// This timeline, a new cut, with its captions as `choice` says.
    pub fn with_caption_language(mut self, choice: CaptionLanguage) -> Timeline {
        self.set_caption_language(choice);
        self
    }

    fn set_caption_language(&mut self, choice: CaptionLanguage) {
        match &mut self.captions.translation {
            Some(translation) if translation.language == choice.language => {
                translation.shown = choice.shown;
            }
            // Nothing in another language is made by asking for none.
            _ if choice.shown == TranslationShown::Off => {
                self.captions.translation = None;
                self.clear_translations();
            }
            translation => {
                *translation = Some(CaptionTranslation {
                    language: choice.language,
                    shown: choice.shown,
                    opening: None,
                });
                self.clear_translations();
            }
        }
    }

    fn clear_translations(&mut self) {
        for line in &mut self.captions.lines {
            line.translation = None;
        }
    }

    /// Makes [`Edit::SetCaptionTranslation`].
    pub(crate) fn set_translation(&mut self, to: &TranslatedCaptions) -> Result<Edit, EditError> {
        let before = self.captions.translated();
        if before == *to {
            return Err(EditError::NoChange);
        }
        if to.texts.len() != before.texts.len() {
            return Err(EditError::NoSuchItem);
        }
        self.captions.translation = to.translation.clone();
        for (line, text) in self.captions.lines.iter_mut().zip(&to.texts) {
            line.translation.clone_from(text);
        }
        Ok(Edit::SetCaptionTranslation(Box::new(before)))
    }

    /// Makes [`Edit::SetTranslatedText`].
    pub(crate) fn set_translated_text(
        &mut self,
        index: usize,
        text: Option<&str>,
    ) -> Result<Edit, EditError> {
        self.check(crate::Track::Captions, index)?;
        let text = match text {
            // As a short translation leaves its last line.
            Some("") => Some(String::new()),
            Some(text) => Some(caption_text(text).ok_or(EditError::InvalidText)?),
            None => None,
        };
        let line = &mut self.captions.lines[index];
        if line.translation == text {
            return Err(EditError::NoChange);
        }
        let before = std::mem::replace(&mut line.translation, text);
        Ok(Edit::SetTranslatedText {
            index,
            text: before,
        })
    }

    /// The opening line as it is drawn: in the other language where the
    /// captions are.
    pub fn shown_opening_line(&self) -> String {
        let line = self.touches.masked_text(self.touches.line.trim());
        match &self.captions.translation {
            Some(CaptionTranslation {
                shown: TranslationShown::Instead,
                opening: Some(made),
                ..
            }) if made.source == line => self.touches.masked_text(&made.text),
            _ => line,
        }
    }
}

#[cfg(test)]
#[path = "caption_translation_tests.rs"]
mod tests;
