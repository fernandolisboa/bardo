//! The value check (docs/spec/composed-scenes.md § *The dossier tie*):
//! Bardo's own check of a composed scene's values against the video's
//! dossier, local and free, with no model. It locks nothing.

use crate::narration::{key, spoken_words};
use crate::{ContentLanguage, Dossier, EntryState, Mark};

use super::{Composition, CompositionValue as Value, ValueField, number_tokens};

/// What the value check says about one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueFlag {
    /// It names no entry, or one that is not confirmed or is gone.
    Unbacked,
    /// Its entry is a myth: a number or a date on screen has no way to
    /// say *legend*, and a quotation of a myth is a myth too.
    MythShownAsFact,
    /// A number its entry's text and *when* do not state, or a quotation
    /// that is not a run of its entry's text.
    NotInEntry,
}

/// A flagged value, by its position in [`Composition::values`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValueFlagged {
    pub value: usize,
    pub flag: ValueFlag,
}

/// The value check of `composition` against `dossier`, in a video made in
/// `language`. It runs only for a dossier that uses *Real facts* and holds
/// a confirmed entry; without one there is no check and nothing is
/// flagged. An entry marked fiction flags nothing.
pub fn check_values(
    composition: &Composition,
    dossier: &Dossier,
    language: ContentLanguage,
) -> Vec<ValueFlagged> {
    check_shown_values(composition.values(), dossier, language)
}

/// The same check of any list of values shown on screen: those of a 3D
/// scene too (#735).
pub(crate) fn check_shown_values(
    values: Vec<Value<'_>>,
    dossier: &Dossier,
    language: ContentLanguage,
) -> Vec<ValueFlagged> {
    let checked = dossier.marks().fact
        && dossier
            .entries()
            .iter()
            .any(|entry| entry.state == EntryState::Confirmed);
    if !checked {
        return Vec::new();
    }
    values
        .into_iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let entry = value
                .entry
                .and_then(|id| dossier.entry(id))
                .filter(|entry| entry.state == EntryState::Confirmed);
            let flag = match entry {
                None => Some(ValueFlag::Unbacked),
                Some(entry) => match entry.mark {
                    Mark::Fiction => None,
                    Mark::Myth => Some(ValueFlag::MythShownAsFact),
                    Mark::Fact => {
                        let source = [Some(entry.text.as_str()), entry.when.as_deref()];
                        (!in_entry(value.field, &source, language)).then_some(ValueFlag::NotInEntry)
                    }
                },
            };
            flag.map(|flag| ValueFlagged { value: index, flag })
        })
        .collect()
}

/// Whether a value is what its entry (its text and *when*) says.
fn in_entry(field: ValueField<'_>, source: &[Option<&str>], language: ContentLanguage) -> bool {
    let tokens: Vec<_> = source
        .iter()
        .flatten()
        .flat_map(|text| number_tokens(text, language))
        .collect();
    let numbers_in = |text: &str| {
        number_tokens(text, language)
            .iter()
            .all(|number| tokens.contains(number))
    };
    match field {
        ValueField::Number(number) => tokens.contains(&number.value()),
        // A text holding a digit states numbers: each must be the entry's.
        ValueField::Text(text) => numbers_in(text),
        // A *when* with a digit is held to its numbers; one without (*Late
        // Cretaceous*) to the entry's words.
        ValueField::When(when) => match super::holds_digit(when) {
            true => numbers_in(when),
            false => source.iter().flatten().any(|text| quotation_in(when, text)),
        },
        ValueField::Quotation(text) => source
            .first()
            .copied()
            .flatten()
            .is_some_and(|source| quotation_in(text, source)),
    }
}

/// Whether `quotation`, folded (case, accents, punctuation and quotes
/// dropped), is a run of the words of `source`, folded the same way.
pub fn quotation_in(quotation: &str, source: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        spoken_words(text)
            .into_iter()
            .map(|range| key(&text[range]))
            .filter(|word| !word.is_empty())
            .collect()
    };
    let quoted = words(quotation);
    let source = words(source);
    !quoted.is_empty()
        && source
            .windows(quoted.len())
            .any(|run| run == quoted.as_slice())
}
