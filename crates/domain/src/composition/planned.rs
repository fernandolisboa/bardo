//! The scene planner's composition taken in (docs/spec/composed-scenes.md
//! § *Proposed by the planner*). The planner writes phrases where a
//! composition has cues, and its request's numbers where one has entries;
//! Bardo looks both up, and holds every number and quotation to the
//! scene's narration or the confirmed entry it names. Whatever it cannot
//! show as written is refused whole, and the scene is drawn: nothing is
//! shortened, rounded or guessed.
//!
//! A posed character (docs/spec/posed-characters.md § *Proposed by the
//! planner*) is named by its number in the request as well: the sheet and
//! the place behind it are Bardo's to give, and how it stands is the
//! user's.

use serde_json::{Map, Value};

use crate::narration::spoken_words;
use crate::{ContentLanguage, DossierEntryId, PoseKey, PoseSheetId, ReferencePictureId};

use super::numbers::StatedNumbers;
use super::{
    Body, Composition, CompositionError, Cue, Design, PosedCharacter, SceneWords, fold_word,
    quotation_in,
};

/// A confirmed dossier entry the plan's request listed, as it is when the
/// answer is taken in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedEntry {
    pub id: DossierEntryId,
    pub text: String,
    pub when: Option<String>,
}

/// A posed character the plan's request listed, as it is when the answer
/// is taken in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedCharacter {
    pub sheet: PoseSheetId,
    /// The poses in use.
    pub poses: Vec<PoseKey>,
}

/// What a planned composition may take its numbers and quotations from.
#[derive(Debug, Clone, Copy)]
pub struct PlannedSource<'a> {
    /// What the scene says.
    pub narration: &'a str,
    /// Its words, which the cue phrases are looked up in.
    pub words: &'a SceneWords,
    pub language: ContentLanguage,
    /// The entries as the request numbered them, from 1; `None` for one
    /// that is gone or no longer confirmed, which backs nothing.
    pub entries: &'a [Option<PlannedEntry>],
    /// The posed characters as the request numbered them, from 1; `None`
    /// for one whose sheet is gone.
    pub characters: &'a [Option<PlannedCharacter>],
    /// The picture of the place the scene happens in, which stands behind
    /// a character.
    pub backdrop: Option<ReferencePictureId>,
}

/// Why a planned composition is not used: its scene is drawn.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlannedRefusal {
    #[error(transparent)]
    Composition(#[from] CompositionError),
    /// A number neither the narration nor the entry it names states.
    #[error("field {0} holds a number nothing it was taken from states")]
    Number(String),
    /// A quotation that is no run of the narration or of its entry.
    #[error("the quotation is not in the narration or its entry")]
    Quotation,
    /// A character the request did not list, or whose sheet is gone.
    #[error("the character is not one the request listed")]
    Character,
    /// A pose the character's sheet does not have in use.
    #[error("the character has no pose {0}")]
    Pose(String),
}

/// The keys an answer never writes: Bardo gives them, or the user.
const OURS: [&str; 10] = [
    "format",
    "title_cue",
    "subtitle_cue",
    "cue",
    "by_cue",
    "sheet",
    "speaks",
    "stand",
    "flip",
    "backdrop",
];

/// Reads the planner's `answer` for one scene.
pub fn planned_composition(
    answer: &Value,
    source: PlannedSource<'_>,
) -> Result<Composition, PlannedRefusal> {
    let Value::Object(answer) = answer else {
        return Err(CompositionError::NotAnObject.into());
    };
    let design = answer
        .get("design")
        .and_then(Value::as_str)
        .and_then(Design::from_code);
    let mut lookup = Lookup { source, next: 0 };
    let mut fields = plain_fields(answer)?;
    // In the order the elements enter: the title, the subtitle, then the
    // design's own.
    lookup.cue(answer, &mut fields, "title", "title_cue");
    lookup.cue(answer, &mut fields, "subtitle", "subtitle_cue");
    // A character's lines are the items of its scene.
    let list = match design {
        Some(Design::Character) => "lines",
        _ => "items",
    };
    if let Some(Value::Array(items)) = fields.remove(list) {
        let items = items
            .iter()
            .map(|item| {
                let Value::Object(item) = item else {
                    return Ok(item.clone());
                };
                let mut fields = plain_fields(item)?;
                lookup.element(item, &mut fields);
                Ok(Value::Object(fields))
            })
            .collect::<Result<Vec<_>, CompositionError>>()?;
        fields.insert(list.into(), Value::Array(items));
    } else if design != Some(Design::Character) {
        lookup.element(answer, &mut fields);
        lookup.cue(answer, &mut fields, "by", "by_cue");
    }
    if design == Some(Design::Character) {
        stand_character(answer, &mut fields, source)?;
    }
    let format = design.map_or(1, Design::format);
    fields.insert("format".into(), Value::from(format));
    let composition = Composition::from_value(&Value::Object(fields))?;
    hold_to_source(&composition, source)?;
    Ok(composition)
}

/// Puts the character `answer` numbers in `fields`: its sheet, its poses on
/// their words and the place behind it. The poses are a track of their own,
/// so their words are looked up from the scene's first. The first shows
/// from the start, whatever words it was given, and a later one whose words
/// are not said is left out.
fn stand_character(
    answer: &Map<String, Value>,
    fields: &mut Map<String, Value>,
    source: PlannedSource<'_>,
) -> Result<(), PlannedRefusal> {
    let character = fields
        .remove("character")
        .and_then(|number| listed(source.characters, &number))
        .ok_or(PlannedRefusal::Character)?;
    fields.insert("sheet".into(), Value::from(character.sheet.to_string()));
    let mut lookup = Lookup { source, next: 0 };
    let mut poses = Vec::new();
    for (index, item) in answer
        .get("poses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Value::Object(item) = item else {
            return Err(CompositionError::WrongType(format!("poses[{index}]")).into());
        };
        let mut shown = plain_fields(item)?;
        let code = item.get("pose").and_then(Value::as_str).unwrap_or_default();
        if !PoseKey::from_code(code).is_some_and(|pose| character.poses.contains(&pose)) {
            return Err(PlannedRefusal::Pose(code.to_owned()));
        }
        if index > 0 {
            lookup.cue_of(item, &mut shown, "cue");
            if !shown.contains_key("cue") {
                continue;
            }
        }
        poses.push(Value::Object(shown));
    }
    fields.insert("poses".into(), Value::Array(poses));
    if let Some(backdrop) = source.backdrop {
        fields.insert("backdrop".into(), Value::from(backdrop.to_string()));
    }
    Ok(())
}

/// What `number` names in a list the request numbered from 1.
fn listed<'a, T>(list: &'a [Option<T>], number: &Value) -> Option<&'a T> {
    let at = usize::try_from(number.as_u64()?).ok()?.checked_sub(1)?;
    list.get(at)?.as_ref()
}

/// `answer`'s fields without what it gives in its own way (the phrases and
/// the entry's number) and without the optional ones it left empty.
fn plain_fields(answer: &Map<String, Value>) -> Result<Map<String, Value>, CompositionError> {
    if let Some(key) = OURS.iter().find(|key| answer.contains_key(**key)) {
        return Err(CompositionError::UnknownKey((*key).to_owned()));
    }
    Ok(answer
        .iter()
        .filter(|(key, value)| {
            let empty = match value {
                Value::Null => true,
                Value::String(text) => text.trim().is_empty(),
                _ => false,
            };
            !empty && *key != "entry" && !PHRASES.iter().any(|(phrase, _)| phrase == key)
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect())
}

/// The fields that give a phrase, and the cue each becomes.
const PHRASES: [(&str, &str); 4] = [
    ("title_cue_words", "title_cue"),
    ("subtitle_cue_words", "subtitle_cue"),
    ("cue_words", "cue"),
    ("by_cue_words", "by_cue"),
];

/// Looks an answer's phrases and entry numbers up.
struct Lookup<'a> {
    source: PlannedSource<'a>,
    /// The word of the last cue found: cues never go back.
    next: usize,
}

impl Lookup<'_> {
    /// An element with an entry and a cue of its own.
    fn element(&mut self, answer: &Map<String, Value>, fields: &mut Map<String, Value>) {
        let entry = answer
            .get("entry")
            .and_then(|number| listed(self.source.entries, number))
            .map(|entry| entry.id.to_string());
        if let Some(id) = entry {
            fields.insert("entry".into(), Value::from(id));
        }
        self.cue_of(answer, fields, "cue");
    }

    /// The cue of a text that may be absent: none without its text.
    fn cue(
        &mut self,
        answer: &Map<String, Value>,
        fields: &mut Map<String, Value>,
        text: &str,
        cue: &str,
    ) {
        if fields.contains_key(text) {
            self.cue_of(answer, fields, cue);
        }
    }

    fn cue_of(&mut self, answer: &Map<String, Value>, fields: &mut Map<String, Value>, cue: &str) {
        let found = PHRASES
            .iter()
            .find(|(_, becomes)| *becomes == cue)
            .and_then(|(phrase, _)| answer.get(*phrase)?.as_str())
            .and_then(|phrase| self.find(phrase));
        if let Some(Cue { at, word }) = found {
            self.next = at;
            fields.insert(cue.into(), serde_json::json!({ "at": at, "word": word }));
        }
    }

    /// The first place at or after the last cue where `phrase` is said.
    fn find(&self, phrase: &str) -> Option<Cue> {
        let phrase: Vec<String> = spoken_words(phrase)
            .into_iter()
            .map(|range| fold_word(&phrase[range]))
            .filter(|word| !word.is_empty())
            .collect();
        if phrase.is_empty() {
            return None;
        }
        let words = self.source.words.words();
        let at = words
            .get(self.next..)?
            .windows(phrase.len())
            .position(|run| {
                run.iter()
                    .zip(&phrase)
                    .all(|(said, word)| said.word == *word)
            })?;
        Cue::on(self.source.words, self.next + at)
    }
}

/// Holds every number and quotation of `composition` to where it may come
/// from: a value and what is written around it to the narration or the
/// entry it names, every other text to the narration.
fn hold_to_source(
    composition: &Composition,
    source: PlannedSource<'_>,
) -> Result<(), PlannedRefusal> {
    let language = source.language;
    let said = StatedNumbers::of([source.narration], language);
    let entry_of = |id: Option<DossierEntryId>| {
        let id = id?;
        source.entries.iter().flatten().find(|entry| entry.id == id)
    };
    let backed = |id: Option<DossierEntryId>| {
        let entry = entry_of(id).into_iter();
        let texts = entry.flat_map(|entry| [Some(entry.text.as_str()), entry.when.as_deref()]);
        StatedNumbers::of(
            std::iter::once(source.narration).chain(texts.flatten()),
            language,
        )
    };
    let texts = |numbers: &StatedNumbers, texts: &[(&str, Option<&str>)]| {
        for (field, text) in texts {
            if text.is_some_and(|text| !numbers.hold(text)) {
                return Err(PlannedRefusal::Number((*field).to_owned()));
            }
        }
        Ok(())
    };
    let number = |numbers: &StatedNumbers, field: String, value: &super::Decimal| {
        numbers
            .state(value)
            .then_some(())
            .ok_or(PlannedRefusal::Number(field))
    };
    texts(
        &said,
        &[
            ("title", composition.title.as_deref()),
            ("footnote", composition.footnote.as_deref()),
        ],
    )?;
    match &composition.body {
        Body::Title { subtitle, .. } => texts(&said, &[("subtitle", subtitle.as_deref())]),
        Body::KeyNumber(key) => {
            let numbers = backed(key.entry);
            number(&numbers, "value".into(), &key.value)?;
            texts(
                &numbers,
                &[
                    ("prefix", key.prefix.as_deref()),
                    ("unit", key.unit.as_deref()),
                ],
            )?;
            texts(&said, &[("caption", key.caption.as_deref())])
        }
        Body::Comparison { items, unit, .. } => {
            texts(&said, &[("unit", unit.as_deref())])?;
            for (index, bar) in items.iter().enumerate() {
                number(
                    &backed(bar.entry),
                    format!("items[{index}].value"),
                    &bar.value,
                )?;
                texts(&said, &[("items.label", Some(&bar.label))])?;
            }
            Ok(())
        }
        Body::RankedList { items, .. } | Body::Character(PosedCharacter { lines: items, .. }) => {
            items.iter().try_for_each(|line| {
                texts(&backed(line.entry), &[("items.text", Some(&line.text))])
            })
        }
        Body::Timeline { items } => items.iter().try_for_each(|event| {
            texts(
                &backed(event.entry),
                &[
                    ("items.when", Some(&event.when)),
                    ("items.text", Some(&event.text)),
                ],
            )
        }),
        Body::Quote(quote) => {
            // The words and the digits come from the same text: folding a
            // quotation drops the marks inside a number (*24,9*, *249*).
            let quoted = std::iter::once(source.narration)
                .chain(entry_of(quote.entry).map(|entry| entry.text.as_str()))
                .any(|text| {
                    quotation_in(&quote.text, text)
                        && StatedNumbers::of([text], language).hold(&quote.text)
                });
            if !quoted {
                return Err(PlannedRefusal::Quotation);
            }
            texts(
                &backed(quote.entry),
                &[("by", Some(&quote.by)), ("role", quote.role.as_deref())],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::{Decimal, SceneWord, ValueField};
    use super::*;

    const EN: ContentLanguage = ContentLanguage::English;
    const PT: ContentLanguage = ContentLanguage::Portuguese;

    fn words(text: &str) -> SceneWords {
        SceneWords::new(
            spoken_words(text)
                .into_iter()
                .enumerate()
                .map(|(n, range)| SceneWord {
                    word: fold_word(&text[range]),
                    start: Duration::from_millis(n as u64 * 300),
                })
                .collect(),
        )
    }

    fn entry(text: &str, when: Option<&str>) -> Option<PlannedEntry> {
        Some(PlannedEntry {
            id: DossierEntryId::new(),
            text: text.into(),
            when: when.map(str::to_owned),
        })
    }

    fn take(
        language: ContentLanguage,
        narration: &str,
        entries: &[Option<PlannedEntry>],
        answer: Value,
    ) -> Result<Composition, PlannedRefusal> {
        planned_composition(
            &answer,
            PlannedSource {
                narration,
                words: &words(narration),
                language,
                entries,
                characters: &[],
                backdrop: None,
            },
        )
    }

    /// Two characters are listed, the second with its sheet gone.
    fn stand(
        narration: &str,
        backdrop: Option<ReferencePictureId>,
        answer: Value,
    ) -> Result<(Composition, PoseSheetId), PlannedRefusal> {
        let sheet = PoseSheetId::new();
        let rosa = PlannedCharacter {
            sheet,
            poses: vec![PoseKey::Rest, PoseKey::Explain, PoseKey::Own(2)],
        };
        planned_composition(
            &answer,
            PlannedSource {
                narration,
                words: &words(narration),
                language: EN,
                entries: &[entry("It weighed 722 kg.", None)],
                characters: &[Some(rosa), None],
                backdrop,
            },
        )
        .map(|read| (read, sheet))
    }

    fn character(poses: &[(&str, &str)]) -> Value {
        let poses: Vec<Value> = poses
            .iter()
            .map(|(pose, words)| json!({ "cue_words": words, "pose": pose }))
            .collect();
        json!({
            "design": "character", "character": 1, "poses": poses,
            "title": "", "title_cue_words": "", "lines": []
        })
    }

    const ASIDE: &str = "Why did it fade? The first reason is distance, the second is time.";

    #[test]
    fn a_planned_character_gets_its_sheet_its_cues_and_the_place_behind_it() {
        let place = ReferencePictureId::new();
        let mut answer = character(&[
            // The first shows from the start, whatever it says.
            ("explain", "the second"),
            ("rest", "The first reason"),
            // Not said: left out.
            ("explain", "the third"),
            ("own-2", "second"),
        ]);
        answer["title"] = json!("Why it faded");
        answer["title_cue_words"] = json!("fade");
        answer["lines"] = json!([
            { "text": "Distance", "cue_words": "distance", "entry": 0 },
            { "text": "722 kg", "cue_words": "", "entry": 1 }
        ]);
        let (read, sheet) = stand(ASIDE, Some(place), answer).unwrap();
        let shown = read.character().unwrap();
        assert_eq!(shown.sheet, sheet);
        assert_eq!(shown.backdrop, Some(place));
        assert!(shown.speaks && !shown.flip);
        assert_eq!(shown.stand, super::super::Stand::Left);
        let poses: Vec<_> = (shown.poses.iter())
            .map(|shown| (shown.pose, shown.cue.as_ref().map(|cue| cue.at)))
            .collect();
        assert_eq!(
            poses,
            [
                (PoseKey::Explain, None),
                (PoseKey::Rest, Some(4)),
                (PoseKey::Own(2), Some(10))
            ]
        );
        // The texts' words are a track of their own.
        assert_eq!(read.title_cue.as_ref().map(|cue| cue.at), Some(3));
        assert_eq!(shown.lines[0].cue.as_ref().map(|cue| cue.at), Some(8));
        assert!(shown.lines[0].entry.is_none() && shown.lines[1].entry.is_some());
        assert_eq!(Composition::read(&read.to_json()).unwrap(), read);

        let (alone, _) = stand(ASIDE, None, character(&[("rest", "")])).unwrap();
        assert_eq!(alone.character().unwrap().backdrop, None);
        assert_eq!((alone.title, alone.footnote), (None, None));
    }

    #[test]
    fn a_character_that_cannot_stand_as_written_is_refused_whole() {
        let refused = |answer| stand(ASIDE, None, answer).unwrap_err();
        let rest = || character(&[("rest", "")]);
        for number in [
            json!(0),
            json!(2),
            json!(3),
            json!(-1),
            json!("1"),
            json!(null),
        ] {
            assert_eq!(
                refused(with(rest(), "character", number)),
                PlannedRefusal::Character
            );
        }
        // Not in the sheet, or no pose at all, even where its words are
        // not said.
        for pose in ["think", "own-1", "own-02", "dance", ""] {
            assert_eq!(
                refused(character(&[("rest", ""), (pose, "nowhere")])),
                PlannedRefusal::Pose(pose.into())
            );
        }
        for poses in [json!([]), json!(null), json!("rest"), json!(["rest"])] {
            assert!(matches!(
                refused(with(rest(), "poses", poses)),
                PlannedRefusal::Composition(_)
            ));
        }
        let seven =
            ["fade", "first", "reason", "distance", "second", "time"].map(|word| ("explain", word));
        let seven: Vec<_> = [("rest", "")].into_iter().chain(seven).collect();
        assert!(matches!(
            refused(character(&seven)),
            PlannedRefusal::Composition(_)
        ));
        assert!(stand(ASIDE, None, character(&seven[..6])).is_ok());
        // A number nobody said, in the title or a line.
        assert_eq!(
            refused(with(rest(), "title", json!("In 1977"))),
            PlannedRefusal::Number("title".into())
        );
        for (text, entry) in [("In 1977", 1), ("722 kg", 0)] {
            let lines = json!([{ "text": text, "cue_words": "", "entry": entry }]);
            assert_eq!(
                refused(with(rest(), "lines", lines)),
                PlannedRefusal::Number("items.text".into())
            );
        }
        // What the user or Bardo decides is not the planner's to write.
        for ours in ["sheet", "flip", "stand", "speaks", "backdrop"] {
            assert_eq!(
                refused(with(rest(), ours, json!(true))),
                CompositionError::UnknownKey(ours.into()).into()
            );
        }
    }

    fn key_number(value: &str, entry: u64) -> Value {
        json!({
            "design": "key_number", "title": "", "title_cue_words": "", "footnote": "",
            "value": value, "grouping": true, "prefix": "", "unit": "", "caption": "",
            "count": true, "cue_words": "", "entry": entry
        })
    }

    fn with(mut value: Value, key: &str, field: Value) -> Value {
        value[key] = field;
        value
    }

    fn quote(text: &str, entry: u64) -> Value {
        json!({
            "design": "quote", "footnote": "", "text": text, "by": "Carl Sagan", "role": "",
            "cue_words": "", "by_cue_words": "", "entry": entry
        })
    }

    #[test]
    fn a_planned_comparison_gets_its_cues_and_entries() {
        let entries = [entry("Voyager 1 is 24.9 billion km away.", None), None];
        let said = "The first probe is 24.9 billion kilometers away, the second 20.8.";
        let read = take(
            EN,
            said,
            &entries,
            json!({
                "design": "comparison", "title": "How far they are", "title_cue_words": "",
                "footnote": "", "unit": "billion km", "grouping": true,
                "items": [
                    { "label": "First", "value": "24.9", "cue_words": "The First probe", "entry": 1 },
                    { "label": "Second", "value": "20.8", "cue_words": "the second", "entry": 9 }
                ]
            }),
        )
        .unwrap();
        let Body::Comparison { items, unit, .. } = &read.body else {
            panic!("{read:?}");
        };
        assert_eq!(unit.as_deref(), Some("billion km"));
        assert_eq!(items[0].entry, entries[0].as_ref().map(|entry| entry.id));
        assert_eq!(items[1].entry, None, "an entry not listed backs nothing");
        let cue = |cue: &Option<Cue>| cue.clone().map(|cue| (cue.at, cue.word));
        assert_eq!(cue(&items[0].cue), Some((0, "the".into())));
        assert_eq!(cue(&items[1].cue), Some((8, "the".into())));
        assert_eq!(read.title_cue, None);
        // What is stored is a composition like one made by hand.
        assert_eq!(Composition::read(&read.to_json()).unwrap(), read);
    }

    #[test]
    fn a_cue_phrase_is_looked_up_after_the_cue_before_it() {
        let list = |phrases: [&str; 3]| {
            let items: Vec<Value> = phrases
                .iter()
                .map(|phrase| json!({ "text": "Line", "cue_words": phrase, "entry": 0 }))
                .collect();
            let read = take(
                PT,
                "Primeiro a água, depois o fogo, depois a água.",
                &[],
                json!({
                    "design": "ranked_list", "title": "", "title_cue_words": "água",
                    "footnote": "", "numbered": true, "descending": false, "items": items
                }),
            )
            .unwrap();
            let Body::RankedList { items, .. } = read.body else {
                panic!();
            };
            items
                .into_iter()
                .map(|line| line.cue.map(|cue| cue.at))
                .collect::<Vec<_>>()
        };
        // Accents and case do not matter; the second *agua* is the later
        // one; the cue of a title that is not there is not looked up.
        assert_eq!(
            list(["AGUA", "fogo", "a agua"]),
            [Some(2), Some(5), Some(7)]
        );
        // One that is not said, or only said before, is no cue, and does
        // not move where the next is looked up.
        assert_eq!(list(["fogo", "primeiro", "água"]), [Some(5), None, Some(8)]);
        assert_eq!(list(["o vento", "", "fogo"]), [None, None, Some(5)]);
        assert_eq!(
            list(["depois o fogo agora", "...", "fogo"])[..2],
            [None, None]
        );
    }

    #[test]
    fn a_number_must_be_one_the_narration_or_its_entry_states() {
        let en = "In 1977 it was 2,490 km away; now it is 24.9 billion.";
        let pt = "Em 1977 estava a 2.490 km; agora está a 24,9 bilhões.";
        for (language, said) in [(EN, en), (PT, pt)] {
            for value in ["1977", "2490", "24.9", "24.90"] {
                take(language, said, &[], key_number(value, 0)).unwrap();
            }
            for value in ["9", "77", "249", "2.49", "25", "24", "1978"] {
                assert_eq!(
                    take(language, said, &[], key_number(value, 0)),
                    Err(PlannedRefusal::Number("value".into())),
                    "{value} in {said}"
                );
            }
        }
        // The other language's marks make another number.
        assert!(take(PT, "São 24.900 pessoas.", &[], key_number("24.9", 0)).is_err());
        assert!(take(PT, "São 24.900 pessoas.", &[], key_number("24900", 0)).is_ok());

        let entries = [entry("Pesa 722 kg.", Some("1977")), None];
        for value in ["722", "1977"] {
            take(PT, "Uma sonda.", &entries, key_number(value, 1)).unwrap();
            // Only by the entry it names.
            assert!(take(PT, "Uma sonda.", &entries, key_number(value, 0)).is_err());
            assert!(take(PT, "Uma sonda.", &entries, key_number(value, 2)).is_err());
        }
    }

    #[test]
    fn a_number_said_in_words_makes_a_drawn_scene() {
        assert!(take(EN, "Twenty-five people.", &[], key_number("25", 0)).is_err());
        assert!(take(PT, "Vinte e cinco pessoas.", &[], key_number("25", 0)).is_err());
    }

    #[test]
    fn every_other_text_holds_only_numbers_the_narration_says() {
        let entries = [entry("Lançada em 1977 com 722 kg.", None)];
        let said = "A sonda pesa 722 kg.";
        let plan = |field: &str, text: &str| {
            take(
                PT,
                said,
                &entries,
                with(key_number("722", 1), field, json!(text)),
            )
        };
        for field in ["title", "caption", "footnote"] {
            plan(field, "Os 722 kg da sonda").unwrap();
            // The entry states 1977, but the narration does not say it.
            assert_eq!(
                plan(field, "Desde 1977"),
                Err(PlannedRefusal::Number(field.into()))
            );
        }
        plan("unit", "kg em 1977").unwrap();
        assert!(plan("unit", "kg em 1978").is_err());

        let label = json!({
            "design": "comparison", "title": "", "title_cue_words": "", "footnote": "",
            "unit": "kg", "grouping": true,
            "items": [
                { "label": "Sonda 2", "value": "722", "cue_words": "", "entry": 0 },
                { "label": "Outra", "value": "722", "cue_words": "", "entry": 0 }
            ]
        });
        assert_eq!(
            take(PT, said, &[], label),
            Err(PlannedRefusal::Number("items.label".into()))
        );
    }

    #[test]
    fn digits_that_are_no_plain_number_must_stand_in_the_source_as_they_are() {
        let said = "The A320 flew 5½ hours at -5 degrees on version 10.5.2, area 10².";
        for text in [
            "An a320!",
            "5½ hours",
            "-5 degrees",
            "Version 10.5.2",
            "10²",
            "km²",
        ] {
            take(EN, said, &[], line(text)).unwrap_or_else(|e| panic!("{text}: {e}"));
        }
        for text in [
            "An A321",
            "5¼ hours",
            "+5 degrees",
            "Version 10.5.3",
            "10³",
            "A320neo",
        ] {
            assert!(take(EN, said, &[], line(text)).is_err(), "{text}");
        }
        assert!(take(EN, "At -5 degrees.", &[], key_number("5", 0)).is_err());
        // A range or a hyphen is no minus.
        take(EN, "From 1977-1979.", &[], key_number("1979", 0)).unwrap();
    }

    fn line(text: &str) -> Value {
        json!({
            "design": "ranked_list", "title": "", "title_cue_words": "", "footnote": "",
            "numbered": true, "descending": false,
            "items": [{ "text": text, "cue_words": "", "entry": 0 }]
        })
    }

    #[test]
    fn a_value_with_the_languages_thousands_mark_is_not_read_as_a_decimal() {
        let kept = |said: &str, value: &str| take(PT, said, &[], key_number(value, 0)).is_ok();
        // Two and two thousand in one sentence: *2.000* would show as two.
        assert!(!kept("Subiu de 2 para 2.000 pessoas.", "2.000"));
        assert!(kept("Subiu de 2 para 2.000 pessoas.", "2000"));
        assert!(kept("Subiu de 2 para 2.000 pessoas.", "2"));
        assert!(!kept("É 1 em cada 1.000.", "1.000"));
        // Three decimals the narration does write.
        assert!(kept("Mede 2,125 metros.", "2.125"));
        assert!(take(EN, "It is 2.125 m.", &[], key_number("2.125", 0)).is_ok());
    }

    #[test]
    fn digits_with_marks_between_them_are_one_number_only_when_grouped_as_one() {
        const FR: ContentLanguage = ContentLanguage::French;
        for (language, said, values) in [
            (EN, "Steps 1,2,3 are done.", ["123", "12"]),
            (EN, "In 1969,1972 they flew.", ["19691972", "19"]),
            (PT, "O iOS 17.4 chegou.", ["174", "17"]),
            (PT, "A versão 10.5.2 saiu.", ["1052", "10"]),
            (PT, "No dia 20.07.1969.", ["20071969", "20"]),
            (FR, "En 1977 24 sondes.", ["197724", "77"]),
            (EN, "It fell .5 percent.", ["5", "50"]),
            (EN, "It lost -$5 billion.", ["5", "50"]),
            (PT, "Perdeu -R$ 5 bilhões.", ["5", "50"]),
            (EN, "About 3/4 of them.", ["3", "4"]),
        ] {
            for value in values {
                assert!(
                    take(language, said, &[], key_number(value, 0)).is_err(),
                    "{value} in {said}"
                );
            }
        }
        for (language, said, value) in [
            (FR, "En 1977 24 sondes.", "1977"),
            (FR, "En 1977 24 sondes.", "24"),
            (FR, "Soit 12 345 678 km.", "12345678"),
            (EN, "It fell .5 percent.", "0.5"),
            (EN, "From $3 to US$5.", "5"),
            (EN, "On 20/07/1969.", "1969"),
            (EN, "It cost 1,234,567.5 dollars.", "1234567.5"),
        ] {
            take(language, said, &[], key_number(value, 0))
                .unwrap_or_else(|e| panic!("{value} in {said}: {e}"));
        }
        take(EN, "About 3/4 of them.", &[], line("3/4 of them")).unwrap();
        assert!(take(EN, "About 3/4 of them.", &[], line("3 of them")).is_err());
        assert!(take(EN, "A quiet place.", &[], line("Over ¹²³ people")).is_err());
    }

    #[test]
    fn a_name_with_digits_is_found_whatever_is_written_around_it() {
        for said in [
            "The A320's engine failed.",
            "The A320’s engine failed.",
            "They chose the A320—the best one.",
            "An A320/A321 pair.",
            "The (A320).",
        ] {
            take(EN, said, &[], line("The A320")).unwrap_or_else(|e| panic!("{said}: {e}"));
        }
        assert!(take(EN, "The A320-200.", &[], line("The A320")).is_err());
    }

    #[test]
    fn a_quotation_must_be_said_or_stand_in_its_entry() {
        let entries = [entry(
            "Ele disse: “Somos poeira das estrelas”, em 1980.",
            None,
        )];
        let said = "Sagan escreveu: \"o cosmos está dentro de nós\".";
        take(PT, said, &[], quote("O cosmos esta dentro de nós!", 0)).unwrap();
        let read = take(PT, said, &entries, quote("Somos poeira das estrelas", 1)).unwrap();
        assert!(matches!(
            read.values()[0].field,
            ValueField::Quotation("Somos poeira das estrelas")
        ));
        for (text, entry) in [
            ("Somos poeira das estrelas", 0),
            ("Somos feitos de estrelas", 1),
            ("O cosmos dentro de nós", 0),
        ] {
            assert_eq!(
                take(PT, said, &entries, quote(text, entry)),
                Err(PlannedRefusal::Quotation),
                "{text}"
            );
        }
        // Folded, *24.9* and *249* are the same word.
        let said = "He said it is 24.9 billion.";
        take(EN, said, &[], quote("it is 24.9 billion", 0)).unwrap();
        assert!(take(EN, said, &[], quote("it is 249 billion", 0)).is_err());
        // Who said it holds only numbers that are there.
        let by = with(
            quote("it is 24.9", 0),
            "role",
            json!("director of Apollo 11"),
        );
        assert_eq!(
            take(EN, said, &[], by),
            Err(PlannedRefusal::Number("role".into()))
        );
    }

    #[test]
    fn a_timeline_holds_each_event_to_its_own_entry() {
        let entries = [
            entry("Launched from Florida.", Some("Sep 1977")),
            entry("Passed Jupiter.", Some("1979")),
        ];
        let plan = |first: &str, second: u64| {
            take(
                EN,
                "A long trip.",
                &entries,
                json!({
                    "design": "timeline", "title": "", "title_cue_words": "", "footnote": "",
                    "items": [
                        { "when": first, "text": "Launch", "cue_words": "", "entry": 1 },
                        { "when": "1979", "text": "Jupiter", "cue_words": "", "entry": second }
                    ]
                }),
            )
        };
        plan("Sep 1977", 2).unwrap();
        plan("Long ago", 2).unwrap();
        assert!(plan("Sep 1978", 2).is_err());
        assert!(plan("Sep 1977", 1).is_err());
    }

    #[test]
    fn what_does_not_validate_is_refused_whole() {
        let refused = |answer: Value| match take(EN, "It is 25.", &[], answer) {
            Err(PlannedRefusal::Composition(error)) => error,
            other => panic!("{other:?}"),
        };
        assert_eq!(refused(json!("title")), CompositionError::NotAnObject);
        assert!(matches!(
            refused(with(key_number("25", 0), "design", json!("pie_chart"))),
            CompositionError::UnknownDesign(_)
        ));
        assert!(matches!(
            refused(with(key_number("25", 0), "design", json!("free"))),
            CompositionError::ReservedDesign(_)
        ));
        assert!(matches!(
            refused(with(key_number("25", 0), "colour", json!("red"))),
            CompositionError::UnknownKey(_)
        ));
        for ours in OURS {
            assert_eq!(
                refused(with(key_number("25", 0), ours, json!(1))),
                CompositionError::UnknownKey(ours.into())
            );
        }
        // Too long, and a value that is no plain decimal: never cut or read
        // another way.
        assert!(matches!(
            refused(with(key_number("25", 0), "caption", json!("a".repeat(81)))),
            CompositionError::Text { .. }
        ));
        for value in [json!("25%"), json!("")] {
            refused(with(key_number("25", 0), "value", value));
        }
        assert!(matches!(
            refused(with(key_number("25", 0), "value", json!(25))),
            CompositionError::WrongType(_) | CompositionError::NotDecimal(_)
        ));
        assert!(matches!(
            refused(json!({ "design": "ranked_list", "items": "none" })),
            CompositionError::Missing(_) | CompositionError::WrongType(_)
        ));
    }

    #[test]
    fn a_number_shows_as_it_was_written() {
        let read = take(EN, "It weighs 24.90 kg.", &[], key_number("24.90", 0)).unwrap();
        let Body::KeyNumber(key) = read.body else {
            panic!();
        };
        assert_eq!(key.value, Decimal::parse("24.90").unwrap());
        assert_eq!(key.value.as_str(), "24.90");
    }
}
