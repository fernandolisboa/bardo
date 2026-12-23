//! The words a highlight leaves out or covers (#713,
//! `docs/spec/highlights.md`, *Text and rhythm*): lists the user keeps, and
//! where their words are in what is said and in what is written.
//!
//! A **filler** is taken out of the cut. Some are only ever a sound (*um*,
//! *né*) and go wherever they are said; every other entry (*like*, *tipo*)
//! is also a word with a meaning, so it goes only where it stands apart:
//! between commas or silences.
//!
//! A **masked** word stays in the cut, covered. An entry may be a phrase,
//! and one that ends in `*` covers every word that starts so. Accents
//! count, capitals do not.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use crate::{ContentLanguage, ProfileId, ReadWord, RepositoryError};

/// The longest an entry of a list is, in characters.
pub const LIST_WORD_LIMIT: usize = 60;
/// The most entries a list has.
pub const WORD_LIST_LIMIT: usize = 300;

/// A silence this long sets a word apart, as a comma does.
const APART: Duration = Duration::from_millis(200);

/// Which list of words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WordList {
    /// The words covered in any video, whatever it is spoken in.
    Masked,
    /// The fillers of a language.
    Fillers(ContentLanguage),
}

impl WordList {
    pub fn all() -> impl Iterator<Item = WordList> {
        std::iter::once(WordList::Masked)
            .chain(ContentLanguage::ALL.into_iter().map(WordList::Fillers))
    }

    pub fn code(self) -> String {
        match self {
            WordList::Masked => "masked".to_owned(),
            WordList::Fillers(language) => format!("fillers-{language}"),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::all().find(|list| list.code() == code)
    }

    /// What the list holds until the user changes it.
    pub fn first(self) -> Vec<String> {
        let words: &[&str] = match self {
            WordList::Masked => &[],
            WordList::Fillers(ContentLanguage::English) => &[
                "um", "uh", "uhm", "erm", "er", "hm", "hmm", "you know", "I mean", "like",
            ],
            WordList::Fillers(ContentLanguage::Portuguese) => &[
                "né",
                "hã",
                "ãh",
                "ahn",
                "hum",
                "hm",
                "hmm",
                "uhm",
                "ahm",
                "tipo",
                "tipo assim",
                "sabe",
            ],
            WordList::Fillers(ContentLanguage::Spanish) => {
                &["eh", "em", "ehm", "mm", "hm", "hmm", "este", "o sea"]
            }
            WordList::Fillers(ContentLanguage::German) => {
                &["äh", "ähm", "öh", "öhm", "hm", "hmm", "ne", "halt"]
            }
            WordList::Fillers(ContentLanguage::French) => &[
                "euh", "heu", "hum", "hm", "hmm", "genre", "tu vois", "du coup",
            ],
        };
        words.iter().map(|word| (*word).to_owned()).collect()
    }
}

/// The fillers of `language` that are nothing but a sound.
fn sounds(language: ContentLanguage) -> &'static [&'static str] {
    match language {
        ContentLanguage::English => &["um", "uh", "uhm", "erm", "er", "hm", "hmm"],
        ContentLanguage::Portuguese => &["né", "hã", "ãh", "ahn", "hum", "hm", "hmm", "uhm", "ahm"],
        ContentLanguage::Spanish => &["eh", "em", "ehm", "mm", "hm", "hmm"],
        ContentLanguage::German => &["äh", "ähm", "öh", "öhm", "hm", "hmm"],
        ContentLanguage::French => &["euh", "heu", "hum", "hm", "hmm"],
    }
}

/// The entries of a list as typed: one to a line or parted by commas,
/// trimmed, each once whatever its capitals, none too long.
pub fn listed_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for entry in text.split([',', ';', '\n']) {
        let entry = entry.split_whitespace().collect::<Vec<_>>().join(" ");
        let same = |word: &String| word.to_lowercase() == entry.to_lowercase();
        if entry.chars().any(char::is_alphanumeric)
            && entry.chars().count() <= LIST_WORD_LIMIT
            && !words.iter().any(same)
            && words.len() < WORD_LIST_LIMIT
        {
            words.push(entry);
        }
    }
    words
}

/// `word` as fillers are told by: lowercase, with no marks around it, and a
/// letter held long (*ummm*) once.
pub(crate) fn filler_form(word: &str) -> String {
    let word = word
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let letters: Vec<char> = word.chars().collect();
    letters
        .chunk_by(|a, b| a == b)
        .flat_map(|run| &run[..if run.len() > 2 { 1 } else { run.len() }])
        .collect()
}

/// Which of `words`, in the order they are said, are fillers of `list`.
pub(crate) fn fillers(words: &[ReadWord], list: &[String], language: ContentLanguage) -> Vec<bool> {
    let mut filler = vec![false; words.len()];
    if list.is_empty() {
        return filler;
    }
    let forms: Vec<String> = words.iter().map(|word| filler_form(&word.text)).collect();
    let mut entries: Vec<(Vec<String>, bool)> = list
        .iter()
        .map(|entry| {
            let parts: Vec<String> = entry
                .split_whitespace()
                .map(filler_form)
                .filter(|part| !part.is_empty())
                .collect();
            let anywhere = sounds(language).contains(&parts.join(" ").as_str());
            (parts, anywhere)
        })
        .filter(|(parts, _)| !parts.is_empty())
        .collect();
    // The longest first: *tipo assim* before *tipo*.
    entries.sort_by_key(|(parts, _)| std::cmp::Reverse(parts.len()));
    let marked = |word: &ReadWord| {
        word.text
            .trim_end()
            .ends_with([',', '.', '?', '!', '…', ';', ':', '-', '–', '—'])
    };
    let mut index = 0;
    while index < words.len() {
        let found = entries.iter().find(|(parts, anywhere)| {
            let end = index + parts.len();
            if forms.get(index..end) != Some(&parts[..]) {
                return false;
            }
            let quiet = |before: &ReadWord, after: &ReadWord| {
                marked(before) || after.start.saturating_sub(before.end) >= APART
            };
            let before = index == 0 || filler[index - 1] || quiet(&words[index - 1], &words[index]);
            let after = end == words.len() || quiet(&words[end - 1], &words[end]);
            *anywhere || (before && after)
        });
        let length = found.map_or(0, |(parts, _)| parts.len());
        filler[index..index + length].fill(true);
        index += length.max(1);
    }
    filler
}

/// The words of `text` by their bytes, as masked ones are told: letters and
/// digits with the apostrophes among them. An address and an account's name
/// are no words: covering a letter of one would lead elsewhere.
fn plain_words(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for token in text.split_whitespace() {
        let bare = token.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '@');
        if token.contains("://") || bare.starts_with("www.") || bare.starts_with('@') {
            continue;
        }
        let from = token.as_ptr() as usize - text.as_ptr() as usize;
        let mut start = None;
        let mut chars = token.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let combining = ('\u{0300}'..='\u{036f}').contains(&c);
            let inside = matches!(c, '\'' | '’')
                && start.is_some()
                && chars.peek().is_some_and(|(_, next)| next.is_alphanumeric());
            if c.is_alphanumeric() || combining || inside {
                start.get_or_insert(at);
            } else if let Some(start) = start.take() {
                words.push(from + start..from + at);
            }
        }
        if let Some(start) = start {
            words.push(from + start..from + token.len());
        }
    }
    words
}

/// The words of `text` that `masked` covers, by their bytes.
fn covered(text: &str, masked: &[String]) -> Vec<Range<usize>> {
    if masked.is_empty() {
        return Vec::new();
    }
    let words = plain_words(text);
    let lower: Vec<String> = words
        .iter()
        .map(|word| text[word.clone()].to_lowercase())
        .collect();
    let mut hit = vec![false; words.len()];
    for entry in masked {
        let starts = entry.trim_end().ends_with('*');
        let parts: Vec<String> = plain_words(entry)
            .into_iter()
            .map(|part| entry[part].to_lowercase())
            .collect();
        let Some((last, first)) = parts.split_last() else {
            continue;
        };
        for at in 0..(words.len() + 1).saturating_sub(parts.len()) {
            let end = at + first.len();
            let same = lower[at..end] == *first
                && if starts {
                    lower[end].starts_with(last.as_str())
                } else {
                    lower[end] == *last
                };
            if same {
                hit[at..=end].fill(true);
            }
        }
    }
    words
        .into_iter()
        .zip(hit)
        .filter_map(|(word, hit)| hit.then_some(word))
        .collect()
}

/// `text` with the words `masked` covers down to their first letter:
/// *m\*\*\*\**. It has as many words as before.
pub fn mask_text(text: &str, masked: &[String]) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut from = 0;
    for word in covered(text, masked) {
        shown.push_str(&text[from..word.start]);
        for (index, c) in text[word.clone()].chars().enumerate() {
            shown.push(if index == 0 { c } else { '*' });
        }
        from = word.end;
    }
    shown.push_str(&text[from..]);
    shown
}

/// Which of `words`, in the order they are said, `masked` covers.
pub(crate) fn masked_words(words: &[ReadWord], masked: &[String]) -> Vec<bool> {
    let mut text = String::new();
    let mut places = Vec::with_capacity(words.len());
    for word in words {
        let start = text.len();
        text.push_str(&word.text);
        places.push(start..text.len());
        text.push(' ');
    }
    let covered = covered(&text, masked);
    places
        .into_iter()
        .map(|place| {
            covered
                .iter()
                .any(|word| word.start < place.end && place.start < word.end)
        })
        .collect()
}

/// Persistence port for the user's lists of words.
pub trait WordListRepository: Send + Sync {
    /// `list` as the user left it; `None` while it is as it came.
    fn word_list(
        &self,
        owner: ProfileId,
        list: WordList,
    ) -> Result<Option<Vec<String>>, RepositoryError>;

    /// Keeps `words` as `list`; `None` puts it back as it came.
    fn save_word_list(
        &self,
        owner: ProfileId,
        list: WordList,
        words: Option<&[String]>,
    ) -> Result<(), RepositoryError>;
}

impl<T: WordListRepository + ?Sized> WordListRepository for Arc<T> {
    fn word_list(
        &self,
        owner: ProfileId,
        list: WordList,
    ) -> Result<Option<Vec<String>>, RepositoryError> {
        (**self).word_list(owner, list)
    }

    fn save_word_list(
        &self,
        owner: ProfileId,
        list: WordList,
        words: Option<&[String]>,
    ) -> Result<(), RepositoryError> {
        (**self).save_word_list(owner, list, words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight_piece::tests::word;

    fn list(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// `text` said at two words a second with no silence between them; each
    /// `_` is half a second of it.
    fn said(text: &str) -> Vec<ReadWord> {
        text.split_whitespace()
            .enumerate()
            .filter(|(_, text)| *text != "_")
            .map(|(index, text)| word(text, 500 * index as u64, 500 * (index as u64 + 1)))
            .collect()
    }

    fn left_out(text: &str, language: ContentLanguage) -> String {
        let words = said(text);
        let list = WordList::Fillers(language).first();
        let filler = fillers(&words, &list, language);
        words
            .iter()
            .zip(filler)
            .filter_map(|(word, filler)| filler.then_some(word.text.as_str()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_sound_goes_anywhere_and_a_word_only_where_it_stands_apart() {
        use ContentLanguage::*;
        assert_eq!(left_out("So Ummm, I uh went", English), "Ummm, uh");
        assert_eq!(
            left_out("I like it, you know, a lot", English),
            "you know,",
            "a verb is no filler"
        );
        assert_eq!(left_out("It was, like, huge", English), "like,");
        assert_eq!(left_out("It was _ like _ huge", English), "like");
        assert_eq!(left_out("Do you know him", English), "");
        assert_eq!(
            left_out(
                "Um dia, tipo assim, foi legal né? Um tipo de coisa",
                Portuguese
            ),
            "tipo assim, né?",
            "one day, and a kind of thing, are said"
        );
        assert_eq!(
            left_out("Tipo, um, sabe? eu fui", Portuguese),
            "Tipo, sabe?"
        );
        // One after another: the second needs no comma before it.
        assert_eq!(left_out("Um like, yes", English), "Um like,");
        assert_eq!(left_out("", English), "");
    }

    #[test]
    fn every_language_has_fillers_and_its_sounds_are_among_them() {
        for language in ContentLanguage::ALL {
            let first = WordList::Fillers(language).first();
            for sound in sounds(language) {
                assert!(first.iter().any(|word| word == sound), "{sound}");
                assert_eq!(filler_form(sound), *sound);
            }
        }
        for list in WordList::all() {
            assert_eq!(WordList::from_code(&list.code()), Some(list));
        }
        assert_eq!(WordList::from_code("fillers-xx"), None);
    }

    #[test]
    fn a_masked_word_keeps_its_first_letter_and_what_is_around_it() {
        let masked = list(&["damn", "porra", "son of a gun", "merd*", "cocô"]);
        assert_eq!(
            mask_text("Damn! That's a d-damn #porra.", &masked),
            "D***! That's a d-d*** #p****."
        );
        assert_eq!(
            mask_text("Son of a  gun, son of", &masked),
            "S** o* a  g**, son of"
        );
        assert_eq!(mask_text("Merdão, emerda", &masked), "M*****, emerda");
        assert_eq!(mask_text("coco e cocô", &masked), "coco e c***");
        assert_eq!(
            mask_text(
                "https://x.com/damn www.damn.com @damn (@damn) damn",
                &masked
            ),
            "https://x.com/damn www.damn.com @damn (@damn) d***"
        );
        assert_eq!(mask_text("nothing", &[]), "nothing");
        assert_eq!(
            mask_text("nothing * here", &list(&["*", " "])),
            "nothing * here"
        );
    }

    #[test]
    fn a_phrase_is_covered_across_the_words_it_is_said_in() {
        let masked = list(&["son of a gun", "damn"]);
        let words = said("You son of a gun, damn-it all");
        assert_eq!(
            masked_words(&words, &masked),
            [false, true, true, true, true, true, false]
        );
        assert_eq!(masked_words(&words, &[]), [false; 7]);
    }

    #[test]
    fn a_list_is_read_as_typed() {
        assert_eq!(
            listed_words(" um,  you   know\nUM; \n,…, né "),
            ["um", "you know", "né"]
        );
        assert!(listed_words(&"a".repeat(LIST_WORD_LIMIT + 1)).is_empty());
    }
}
