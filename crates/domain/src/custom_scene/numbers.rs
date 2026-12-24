//! *Numbers on screen* (docs/spec/custom-scenes.md): the numbers a page
//! shows, where its writer says each comes from, and what Bardo checks of
//! that, locally and with no model. It locks nothing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    ContentLanguage, Dossier, DossierEntryId, EntryState, Mark, NumberValue, ValueFlag,
    number_tokens,
};

/// Where a number on screen comes from, as the page's writer said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "from")]
pub enum NumberOrigin {
    /// The scene's narration.
    Narration,
    /// A dossier entry; `None` for one that is gone or was never there.
    Entry { id: Option<String> },
    /// An axis mark, a count or a step: listed as *Not from the script*.
    Scale,
}

/// A number a page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageNumber {
    /// As it stands on screen.
    pub number: String,
    #[serde(flatten)]
    pub origin: NumberOrigin,
}

impl PageNumber {
    pub fn to_json(numbers: &[PageNumber]) -> String {
        serde_json::to_string(numbers).expect("numbers serialize")
    }

    /// The numbers of [`PageNumber::to_json`]; none of a text that is not
    /// one.
    pub fn read(text: &str) -> Vec<PageNumber> {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// The entry it names.
    pub fn entry(&self) -> Option<DossierEntryId> {
        match &self.origin {
            NumberOrigin::Entry { id: Some(id) } => {
                id.parse::<uuid::Uuid>().ok().map(DossierEntryId::from)
            }
            _ => None,
        }
    }

    pub(super) fn rename_entry(&mut self, entries: &HashMap<DossierEntryId, DossierEntryId>) {
        let renamed = self
            .entry()
            .and_then(|id| entries.get(&id))
            .map(ToString::to_string);
        if let NumberOrigin::Entry { id } = &mut self.origin {
            *id = renamed;
        }
    }
}

/// The numbers on screen with no origin: not listed, said to come from the
/// narration that does not hold them, or from an entry that does not.
/// `shown` is every text of the page, in the `page`'s language;
/// `narration` is the scene's, in the `language` the video speaks and its
/// dossier is written in; `entry` gives the texts of a confirmed entry.
pub fn no_origin(
    shown: &[String],
    numbers: &[PageNumber],
    page: ContentLanguage,
    narration: &str,
    language: ContentLanguage,
    entry: impl Fn(DossierEntryId) -> Option<Vec<String>>,
) -> Vec<String> {
    let said = number_tokens(narration, language);
    let has_origin = |value: &NumberValue| {
        numbers.iter().any(|listed| {
            number_tokens(&listed.number, page).contains(value)
                && match &listed.origin {
                    NumberOrigin::Scale => true,
                    NumberOrigin::Narration => said.contains(value),
                    NumberOrigin::Entry { .. } => {
                        listed.entry().and_then(&entry).is_some_and(|texts| {
                            texts
                                .iter()
                                .any(|text| number_tokens(text, language).contains(value))
                        })
                    }
                }
        })
    };
    let mut missing: Vec<(NumberValue, String)> = Vec::new();
    for text in shown {
        for (value, written) in crate::composition::written_numbers(text, page) {
            if !has_origin(&value) && !missing.iter().any(|(seen, _)| *seen == value) {
                missing.push((value, written));
            }
        }
    }
    missing.into_iter().map(|(_, written)| written).collect()
}

/// The value check's flags on a page's numbers, by their place in
/// `numbers`: every one that is not *scale*, against a dossier that uses
/// *Real facts* and holds a confirmed entry ([`crate::check_values`]). The
/// `page` may be in another language than the video's.
pub fn check_page_numbers(
    numbers: &[PageNumber],
    page: ContentLanguage,
    dossier: &Dossier,
    language: ContentLanguage,
) -> Vec<(usize, ValueFlag)> {
    let checked = dossier.marks().fact
        && dossier
            .entries()
            .iter()
            .any(|entry| entry.state == EntryState::Confirmed);
    if !checked {
        return Vec::new();
    }
    numbers
        .iter()
        .enumerate()
        .filter(|(_, number)| number.origin != NumberOrigin::Scale)
        .filter_map(|(index, number)| {
            let entry = number
                .entry()
                .and_then(|id| dossier.entry(id))
                .filter(|entry| entry.state == EntryState::Confirmed);
            let flag = match entry {
                None => ValueFlag::Unbacked,
                Some(entry) => match entry.mark {
                    Mark::Fiction => return None,
                    Mark::Myth => ValueFlag::MythShownAsFact,
                    Mark::Fact => {
                        let held: Vec<NumberValue> = [Some(&entry.text), entry.when.as_ref()]
                            .into_iter()
                            .flatten()
                            .flat_map(|text| number_tokens(text, language))
                            .collect();
                        let stated = number_tokens(&number.number, page);
                        if !stated.is_empty() && stated.iter().all(|value| held.contains(value)) {
                            return None;
                        }
                        ValueFlag::NotInEntry
                    }
                },
            };
            Some((index, flag))
        })
        .collect()
}
