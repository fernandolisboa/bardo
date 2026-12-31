//! The composition of a composed scene (docs/spec/composed-scenes.md,
//! ADR-0057): what Bardo draws on the computer instead of asking a model
//! for a picture. A composition is JSON of a format version with a
//! **design** and that design's fields, read into the typed structs here
//! on every way in (the form, the planner's answer, a project package, a
//! backup, a version). Anything that breaks a rule refuses the whole
//! composition: nothing is cut, rounded or guessed.

mod character;
mod cues;
mod drawable;
mod numbers;
mod planned;
mod value_check;

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::{DossierEntryId, PoseKey, PoseSheetId, ReferencePictureId};

pub use character::{
    LEAST_POSE, LEVELS_PER_SECOND, MOUTH_STEPS_PER_SECOND, MouthStep, PoseAt, PosedCharacter,
    ShownPose, SpokenWord, Stand, mouth_is_apart, mouth_steps, nearest_mouth, poses_left_out,
    poses_on_screen, syllables,
};
pub use cues::{
    COUNT, Cue, ENTRANCE, ElementMotion, Entrance, MAX_CUE_WORD, SETTLE, SceneWord, SceneWords,
    UNCUED_STEP, entrances, fold_word, settled_at,
};
pub use drawable::{DRAWABLE_SIGNS, TextRefusal, composition_text, drawable_set, is_drawable};
pub(crate) use numbers::written_numbers;
pub use numbers::{Decimal, NotDecimal, NumberMarks, NumberValue, holds_digit, number_tokens};
pub use planned::{
    PlannedCharacter, PlannedEntry, PlannedRefusal, PlannedSource, planned_composition,
};
pub(crate) use value_check::check_shown_values;
pub use value_check::{ValueFlag, ValueFlagged, check_values, quotation_in};

/// The newest composition format this Bardo reads. Every new design, and
/// every new field of an existing design, raises it; every older format
/// stays readable for good.
pub const COMPOSITION_FORMAT: u64 = 2;

/// The most bytes a stored composition holds.
pub const MAX_COMPOSITION_BYTES: usize = 16 * 1024;

/// Design codes no composition of format 1 may name. `character` came with
/// format 2, which is for it alone (#825). `free` is never given a meaning,
/// in any format: the scene it was kept for is a kind of its own, a custom
/// scene (ADR-0066).
pub const RESERVED_DESIGNS: [&str; 2] = ["character", "free"];

/// One of the fixed catalog of ways to show a composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Design {
    /// A chapter opening or a turn in the story.
    Title,
    /// One number, counting up.
    KeyNumber,
    /// Two to six bars of one unit.
    Comparison,
    /// One to seven lines.
    RankedList,
    /// Two to eight events, in the order given.
    Timeline,
    /// A quotation and who said it.
    Quote,
    /// A posed character of the World, with a title and a few lines
    /// (docs/spec/posed-characters.md).
    Character,
}

impl Design {
    pub const ALL: [Design; 7] = [
        Design::Title,
        Design::KeyNumber,
        Design::Comparison,
        Design::RankedList,
        Design::Timeline,
        Design::Quote,
        Design::Character,
    ];

    /// The designs drawn from their fields alone, with no picture of the
    /// World: those of format 1.
    pub const PLAIN: [Design; 6] = [
        Design::Title,
        Design::KeyNumber,
        Design::Comparison,
        Design::RankedList,
        Design::Timeline,
        Design::Quote,
    ];

    /// The composition format it is written in. A design keeps the format
    /// it was made in, so an older Bardo goes on reading the ones it knows.
    pub fn format(self) -> u64 {
        match self {
            Design::Character => 2,
            _ => 1,
        }
    }

    /// Stable code, stored in the composition and asked of the planner.
    pub fn code(self) -> &'static str {
        match self {
            Design::Title => "title",
            Design::KeyNumber => "key_number",
            Design::Comparison => "comparison",
            Design::RankedList => "ranked_list",
            Design::Timeline => "timeline",
            Design::Quote => "quote",
            Design::Character => "character",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|design| design.code() == code)
    }
}

/// The most characters each text field holds (docs/spec/composed-scenes.md
/// § *The designs*).
pub mod limits {
    pub const TITLE: usize = 60;
    pub const SUBTITLE: usize = 80;
    pub const FOOTNOTE: usize = 80;
    pub const PREFIX: usize = 6;
    pub const KEY_UNIT: usize = 24;
    pub const CAPTION: usize = 80;
    pub const LABEL: usize = 24;
    pub const COMPARISON_UNIT: usize = 16;
    pub const LINE: usize = 48;
    pub const WHEN: usize = 16;
    pub const EVENT: usize = 40;
    pub const QUOTATION: usize = 220;
    pub const BY: usize = 60;
    pub const ROLE: usize = 60;
    /// Bars of a comparison.
    pub const BARS: (usize, usize) = (2, 6);
    /// Lines of a ranked list.
    pub const LINES: (usize, usize) = (1, 7);
    /// Events of a timeline.
    pub const EVENTS: (usize, usize) = (2, 8);
    /// Poses of a character's scene.
    pub const POSES: (usize, usize) = (1, 6);
    /// Lines beside a character.
    pub const CHARACTER_LINES: (usize, usize) = (0, 3);
}

/// What a composed scene shows: its design's fields, and the title and
/// footnote every design but a quote may have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composition {
    pub title: Option<String>,
    pub title_cue: Option<Cue>,
    pub footnote: Option<String>,
    pub body: Body,
}

/// A design and the fields it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// The composition's `title` is required.
    Title {
        subtitle: Option<String>,
        subtitle_cue: Option<Cue>,
    },
    KeyNumber(KeyNumber),
    Comparison {
        items: Vec<Bar>,
        unit: Option<String>,
        grouping: bool,
    },
    RankedList {
        items: Vec<Line>,
        numbered: bool,
        descending: bool,
    },
    Timeline {
        items: Vec<Event>,
    },
    Quote(Quotation),
    Character(PosedCharacter),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyNumber {
    pub value: Decimal,
    pub grouping: bool,
    pub prefix: Option<String>,
    pub unit: Option<String>,
    pub caption: Option<String>,
    /// Counts up from 0; off for a year.
    pub count: bool,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub label: String,
    pub value: Decimal,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Free text, as a dossier event's *when*: never sorted.
    pub when: String,
    pub text: String,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quotation {
    pub text: String,
    pub by: String,
    pub role: Option<String>,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
    pub by_cue: Option<Cue>,
}

/// Why a composition is refused, whole. `field` names where, as
/// `items[1].label`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompositionError {
    #[error("the composition is larger than {MAX_COMPOSITION_BYTES} bytes")]
    TooLarge,
    #[error("the composition is not a JSON object")]
    NotAnObject,
    /// A format this Bardo does not read yet: kept as stored, never
    /// rewritten (*Made by a newer Bardo*).
    #[error("the composition is of format {0}, newer than this Bardo reads")]
    Newer(u64),
    #[error("the composition has no format this Bardo knows")]
    BadFormat,
    #[error("unknown design {0:?}")]
    UnknownDesign(String),
    /// A code kept for a design of a later format.
    #[error("design {0:?} is not available in this format")]
    ReservedDesign(String),
    #[error("unknown field {0}")]
    UnknownKey(String),
    #[error("missing field {0}")]
    Missing(String),
    #[error("field {0} has the wrong type")]
    WrongType(String),
    #[error("field {field}: {refusal:?}")]
    Text { field: String, refusal: TextRefusal },
    #[error("field {0} is not a plain decimal")]
    NotDecimal(String),
    #[error("field {field} holds {min} to {max} items")]
    Count {
        field: String,
        min: usize,
        max: usize,
    },
    /// Bars of different units are not comparable: one unit for every bar.
    #[error("a comparison has one unit for every bar")]
    UnitPerBar,
    #[error("field {0} is not a cue")]
    BadCue(String),
    /// An element's cue is before the cue of the element before it.
    #[error("cue {0} goes back")]
    CuesGoBack(String),
    #[error("field {0} is not a pose's key")]
    BadPose(String),
    /// The first pose shows from the scene's start.
    #[error("the first pose has no cue")]
    FirstPoseCue,
}

/// A composition as stored with its scene: its text, never rewritten,
/// and what reading it gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredComposition {
    /// Read: the scene shows it, and its form edits it.
    Readable {
        text: String,
        composition: Box<Composition>,
    },
    /// Of a format newer than this Bardo reads: *Made by a newer Bardo*.
    /// The scene keeps the clip it has and offers nothing to edit.
    Newer { text: String, format: u64 },
    /// Of a known format, but it does not validate: *Cannot be read*.
    Unreadable { text: String },
}

impl StoredComposition {
    /// Reads `text` as it was stored. Nothing is rewritten, whatever it
    /// holds.
    pub fn read(text: String) -> Self {
        match Composition::read(&text) {
            Ok(composition) => Self::Readable {
                text,
                composition: Box::new(composition),
            },
            Err(CompositionError::Newer(format)) => Self::Newer { text, format },
            Err(_) => Self::Unreadable { text },
        }
    }

    /// A composition made here, stored as its canonical text.
    pub fn of(composition: Composition) -> Self {
        Self::Readable {
            text: composition.to_json(),
            composition: Box::new(composition),
        }
    }

    /// The text as stored.
    pub fn text(&self) -> &str {
        match self {
            Self::Readable { text, .. } | Self::Newer { text, .. } | Self::Unreadable { text } => {
                text
            }
        }
    }

    pub fn composition(&self) -> Option<&Composition> {
        match self {
            Self::Readable { composition, .. } => Some(composition.as_ref()),
            Self::Newer { .. } | Self::Unreadable { .. } => None,
        }
    }

    /// Whether a newer Bardo made it.
    pub fn is_newer(&self) -> bool {
        matches!(self, Self::Newer { .. })
    }

    /// The composition with its entries renamed by `entries` (a version's
    /// or a package's copied dossier); an entry not copied backs nothing.
    /// One this Bardo cannot read is copied untouched.
    pub fn with_entries(self, entries: &HashMap<DossierEntryId, DossierEntryId>) -> Self {
        match self {
            Self::Readable { composition, .. } => Self::of(composition.with_entries(entries)),
            other => other,
        }
    }
}

/// A value of a composition: a field that states something about the
/// world, the only fields the value check reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueField<'a> {
    /// A key number's or a bar's number.
    Number(&'a Decimal),
    /// A timeline event's *when*.
    When(&'a str),
    /// A list line's or an event's text, when it holds a digit.
    Text(&'a str),
    /// A quotation's text.
    Quotation(&'a str),
}

/// A value and the entry it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompositionValue<'a> {
    pub field: ValueField<'a>,
    pub entry: Option<DossierEntryId>,
}

impl Composition {
    /// Reads `text`, refusing it whole on any broken rule.
    pub fn read(text: &str) -> Result<Self, CompositionError> {
        if text.len() > MAX_COMPOSITION_BYTES {
            return Err(CompositionError::TooLarge);
        }
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| CompositionError::NotAnObject)?;
        Self::from_value(&value)
    }

    /// Reads a JSON value, as the planner's answer gives one.
    pub fn from_value(value: &serde_json::Value) -> Result<Self, CompositionError> {
        let Value::Object(map) = value else {
            return Err(CompositionError::NotAnObject);
        };
        let format = match map.get("format") {
            None => return Err(CompositionError::Missing("format".into())),
            Some(format) => format.as_u64().ok_or(CompositionError::BadFormat)?,
        };
        if format > COMPOSITION_FORMAT {
            return Err(CompositionError::Newer(format));
        }
        if format == 0 {
            return Err(CompositionError::BadFormat);
        }
        let mut fields = Fields::new(map, "");
        fields.take("format");
        let code = fields.string("design")?;
        let design = match Design::from_code(&code) {
            Some(design) if design.format() == format => design,
            Some(_) => return Err(CompositionError::ReservedDesign(code)),
            None if RESERVED_DESIGNS.contains(&code.as_str()) => {
                return Err(CompositionError::ReservedDesign(code));
            }
            None => return Err(CompositionError::UnknownDesign(code)),
        };
        let (title, title_cue) = match design {
            Design::Quote => (None, None),
            Design::Title => (
                Some(fields.text("title", limits::TITLE)?),
                fields.cue("title_cue")?,
            ),
            _ => (
                fields.optional_text("title", limits::TITLE)?,
                fields.cue("title_cue")?,
            ),
        };
        // A cue enters an element: none without the text it would enter.
        if title.is_none() && title_cue.is_some() {
            return Err(CompositionError::Missing("title".into()));
        }
        let footnote = fields.optional_text("footnote", limits::FOOTNOTE)?;
        let body = match design {
            Design::Title => {
                let subtitle = fields.optional_text("subtitle", limits::SUBTITLE)?;
                let subtitle_cue = fields.cue("subtitle_cue")?;
                if subtitle.is_none() && subtitle_cue.is_some() {
                    return Err(CompositionError::Missing("subtitle".into()));
                }
                Body::Title {
                    subtitle,
                    subtitle_cue,
                }
            }
            Design::KeyNumber => Body::KeyNumber(KeyNumber {
                value: fields.decimal("value")?,
                grouping: fields.flag("grouping", true)?,
                prefix: fields.optional_text("prefix", limits::PREFIX)?,
                unit: fields.optional_text("unit", limits::KEY_UNIT)?,
                caption: fields.optional_text("caption", limits::CAPTION)?,
                count: fields.flag("count", true)?,
                entry: fields.entry("entry")?,
                cue: fields.cue("cue")?,
            }),
            Design::Comparison => Body::Comparison {
                items: fields.items("items", limits::BARS, |item| {
                    if item.map.contains_key("unit") {
                        return Err(CompositionError::UnitPerBar);
                    }
                    Ok(Bar {
                        label: item.text("label", limits::LABEL)?,
                        value: item.decimal("value")?,
                        entry: item.entry("entry")?,
                        cue: item.cue("cue")?,
                    })
                })?,
                unit: fields.optional_text("unit", limits::COMPARISON_UNIT)?,
                grouping: fields.flag("grouping", true)?,
            },
            Design::RankedList => Body::RankedList {
                items: fields.items("items", limits::LINES, read_line)?,
                numbered: fields.flag("numbered", true)?,
                descending: fields.flag("descending", false)?,
            },
            Design::Timeline => Body::Timeline {
                items: fields.items("items", limits::EVENTS, |item| {
                    Ok(Event {
                        when: item.text("when", limits::WHEN)?,
                        text: item.text("text", limits::EVENT)?,
                        entry: item.entry("entry")?,
                        cue: item.cue("cue")?,
                    })
                })?,
            },
            Design::Quote => Body::Quote(Quotation {
                text: fields.text("text", limits::QUOTATION)?,
                by: fields.text("by", limits::BY)?,
                role: fields.optional_text("role", limits::ROLE)?,
                entry: fields.entry("entry")?,
                cue: fields.cue("cue")?,
                by_cue: fields.cue("by_cue")?,
            }),
            Design::Character => Body::Character(PosedCharacter {
                sheet: PoseSheetId::from(fields.id("sheet")?),
                poses: read_poses(&mut fields)?,
                speaks: fields.flag("speaks", true)?,
                stand: match fields.map.contains_key("stand") {
                    true => Stand::from_code(&fields.string("stand")?)
                        .ok_or_else(|| CompositionError::WrongType("stand".into()))?,
                    false => Stand::default(),
                },
                flip: fields.flag("flip", false)?,
                backdrop: match fields.map.contains_key("backdrop") {
                    true => Some(ReferencePictureId::from(fields.id("backdrop")?)),
                    false => None,
                },
                lines: match fields.map.contains_key("lines") {
                    true => fields.items("lines", limits::CHARACTER_LINES, read_line)?,
                    false => Vec::new(),
                },
            }),
        };
        fields.done()?;
        let composition = Self {
            title,
            title_cue,
            footnote,
            body,
        };
        composition.check_cue_order()?;
        Ok(composition)
    }

    pub fn design(&self) -> Design {
        match &self.body {
            Body::Title { .. } => Design::Title,
            Body::KeyNumber(_) => Design::KeyNumber,
            Body::Comparison { .. } => Design::Comparison,
            Body::RankedList { .. } => Design::RankedList,
            Body::Timeline { .. } => Design::Timeline,
            Body::Quote(_) => Design::Quote,
            Body::Character(_) => Design::Character,
        }
    }

    /// Its elements' cues and motions, in the design's order: the title
    /// first, then the design's elements; a quote's attribution after the
    /// quotation. What [`entrances`] times. A character's poses are a track
    /// of their own ([`PosedCharacter::poses`]).
    pub fn elements(&self) -> Vec<(Option<&Cue>, ElementMotion)> {
        let mut elements = Vec::new();
        if self.title.is_some() {
            elements.push((self.title_cue.as_ref(), ElementMotion::Entrance));
        }
        match &self.body {
            Body::Title {
                subtitle,
                subtitle_cue,
            } => {
                if subtitle.is_some() {
                    elements.push((subtitle_cue.as_ref(), ElementMotion::Entrance));
                }
            }
            Body::KeyNumber(number) => elements.push((
                number.cue.as_ref(),
                if number.count {
                    ElementMotion::Count
                } else {
                    ElementMotion::Entrance
                },
            )),
            Body::Comparison { items, .. } => {
                elements.extend(
                    items
                        .iter()
                        .map(|bar| (bar.cue.as_ref(), ElementMotion::Count)),
                );
            }
            Body::RankedList { items, .. } => {
                elements.extend(
                    items
                        .iter()
                        .map(|line| (line.cue.as_ref(), ElementMotion::Entrance)),
                );
            }
            Body::Timeline { items } => {
                elements.extend(
                    items
                        .iter()
                        .map(|event| (event.cue.as_ref(), ElementMotion::Entrance)),
                );
            }
            Body::Quote(quote) => {
                elements.push((quote.cue.as_ref(), ElementMotion::Entrance));
                elements.push((quote.by_cue.as_ref(), ElementMotion::Entrance));
            }
            Body::Character(character) => {
                elements.extend(
                    character
                        .lines
                        .iter()
                        .map(|line| (line.cue.as_ref(), ElementMotion::Entrance)),
                );
            }
        }
        elements
    }

    /// The posed character it shows, when that is its design.
    pub fn character(&self) -> Option<&PosedCharacter> {
        match &self.body {
            Body::Character(character) => Some(character),
            _ => None,
        }
    }

    /// Whether anything in it enters on a word: an element, or a pose.
    pub fn has_cues(&self) -> bool {
        self.elements().iter().any(|(cue, _)| cue.is_some())
            || self
                .character()
                .is_some_and(|character| character.poses.iter().any(|pose| pose.cue.is_some()))
    }

    /// Cues never go back: each is at or after the cue of the element
    /// before it, in the design's order. A character's poses keep an order
    /// of their own.
    fn check_cue_order(&self) -> Result<(), CompositionError> {
        let in_order = |name: &str, cues: Vec<Option<&Cue>>| {
            let mut last: Option<usize> = None;
            for (index, cue) in cues.into_iter().enumerate() {
                if let Some(cue) = cue {
                    if last.is_some_and(|last| cue.at < last) {
                        return Err(CompositionError::CuesGoBack(format!("{name} {index}")));
                    }
                    last = Some(cue.at);
                }
            }
            Ok(())
        };
        in_order(
            "element",
            self.elements().into_iter().map(|(cue, _)| cue).collect(),
        )?;
        match self.character() {
            Some(character) => in_order(
                "pose",
                character
                    .poses
                    .iter()
                    .map(|pose| pose.cue.as_ref())
                    .collect(),
            ),
            None => Ok(()),
        }
    }

    /// Its values, in the design's order (docs/spec/composed-scenes.md §
    /// *Values*): key numbers and bars, a list line or event text holding
    /// a digit, a timeline's *when*, a quotation. Every other field is
    /// presentation and names no entry.
    pub fn values(&self) -> Vec<CompositionValue<'_>> {
        match &self.body {
            Body::Title { .. } => Vec::new(),
            Body::KeyNumber(number) => vec![CompositionValue {
                field: ValueField::Number(&number.value),
                entry: number.entry,
            }],
            Body::Comparison { items, .. } => items
                .iter()
                .map(|bar| CompositionValue {
                    field: ValueField::Number(&bar.value),
                    entry: bar.entry,
                })
                .collect(),
            Body::RankedList { items, .. }
            | Body::Character(PosedCharacter { lines: items, .. }) => items
                .iter()
                .filter(|line| holds_digit(&line.text))
                .map(|line| CompositionValue {
                    field: ValueField::Text(&line.text),
                    entry: line.entry,
                })
                .collect(),
            Body::Timeline { items } => items
                .iter()
                .flat_map(|event| {
                    let when = CompositionValue {
                        field: ValueField::When(&event.when),
                        entry: event.entry,
                    };
                    let text = holds_digit(&event.text).then_some(CompositionValue {
                        field: ValueField::Text(&event.text),
                        entry: event.entry,
                    });
                    std::iter::once(when).chain(text)
                })
                .collect(),
            Body::Quote(quote) => vec![CompositionValue {
                field: ValueField::Quotation(&quote.text),
                entry: quote.entry,
            }],
        }
    }

    /// Which item each of [`Composition::values`] belongs to, in the same
    /// order: `None` for a key number's value or a quotation, the item's
    /// index for a bar, a list line or an event (an event may have two).
    pub fn value_items(&self) -> Vec<Option<usize>> {
        match &self.body {
            Body::Title { .. } => Vec::new(),
            Body::KeyNumber(_) | Body::Quote(_) => vec![None],
            Body::Comparison { items, .. } => (0..items.len()).map(Some).collect(),
            Body::RankedList { items, .. }
            | Body::Character(PosedCharacter { lines: items, .. }) => items
                .iter()
                .enumerate()
                .filter(|(_, line)| holds_digit(&line.text))
                .map(|(index, _)| Some(index))
                .collect(),
            Body::Timeline { items } => items
                .iter()
                .enumerate()
                .flat_map(|(index, event)| {
                    let text = holds_digit(&event.text).then_some(Some(index));
                    std::iter::once(Some(index)).chain(text)
                })
                .collect(),
        }
    }

    /// The composition with each entry renamed by `entries`; one that is
    /// not there backs nothing.
    pub fn with_entries(mut self, entries: &HashMap<DossierEntryId, DossierEntryId>) -> Self {
        let rename = |entry: &mut Option<DossierEntryId>| {
            *entry = entry.and_then(|id| entries.get(&id).copied());
        };
        match &mut self.body {
            Body::Title { .. } => {}
            Body::KeyNumber(number) => rename(&mut number.entry),
            Body::Comparison { items, .. } => items.iter_mut().for_each(|b| rename(&mut b.entry)),
            Body::RankedList { items, .. }
            | Body::Character(PosedCharacter { lines: items, .. }) => {
                items.iter_mut().for_each(|l| rename(&mut l.entry));
            }
            Body::Timeline { items } => items.iter_mut().for_each(|e| rename(&mut e.entry)),
            Body::Quote(quote) => rename(&mut quote.entry),
        }
        self
    }

    /// The composition with every cue moved to the word at the same place
    /// of a version's scene (`from` words before, `to` now): see
    /// [`Cue::moved`]. Their order holds, since the mapping never goes
    /// back. Of a character's poses that land on one word only the last
    /// stays, and one with no word left to land on goes.
    pub fn with_cues_moved(mut self, from: usize, to: &SceneWords) -> Self {
        let mut cues: Vec<&mut Option<Cue>> = vec![&mut self.title_cue];
        match &mut self.body {
            Body::Title { subtitle_cue, .. } => cues.push(subtitle_cue),
            Body::KeyNumber(number) => cues.push(&mut number.cue),
            Body::Comparison { items, .. } => cues.extend(items.iter_mut().map(|b| &mut b.cue)),
            Body::RankedList { items, .. } => cues.extend(items.iter_mut().map(|l| &mut l.cue)),
            Body::Character(character) => {
                character.move_pose_cues(from, to);
                cues.extend(character.lines.iter_mut().map(|l| &mut l.cue));
            }
            Body::Timeline { items } => cues.extend(items.iter_mut().map(|e| &mut e.cue)),
            Body::Quote(quote) => {
                cues.push(&mut quote.cue);
                cues.push(&mut quote.by_cue);
            }
        }
        for cue in cues {
            *cue = cue.as_ref().and_then(|cue| cue.moved(from, to));
        }
        self
    }

    /// Its canonical JSON: keys in order, defaults left out. What is
    /// stored for a composition made here.
    pub fn to_json(&self) -> String {
        let mut map = Map::new();
        map.insert("format".into(), Value::from(self.design().format()));
        map.insert("design".into(), Value::from(self.design().code()));
        put_text(&mut map, "title", self.title.as_deref());
        put_cue(&mut map, "title_cue", self.title_cue.as_ref());
        put_text(&mut map, "footnote", self.footnote.as_deref());
        match &self.body {
            Body::Title {
                subtitle,
                subtitle_cue,
            } => {
                put_text(&mut map, "subtitle", subtitle.as_deref());
                put_cue(&mut map, "subtitle_cue", subtitle_cue.as_ref());
            }
            Body::KeyNumber(number) => {
                map.insert("value".into(), Value::from(number.value.as_str()));
                put_flag(&mut map, "grouping", number.grouping, true);
                put_text(&mut map, "prefix", number.prefix.as_deref());
                put_text(&mut map, "unit", number.unit.as_deref());
                put_text(&mut map, "caption", number.caption.as_deref());
                put_flag(&mut map, "count", number.count, true);
                put_entry(&mut map, number.entry);
                put_cue(&mut map, "cue", number.cue.as_ref());
            }
            Body::Comparison {
                items,
                unit,
                grouping,
            } => {
                let items = items.iter().map(|bar| {
                    let mut item = Map::new();
                    item.insert("label".into(), Value::from(bar.label.as_str()));
                    item.insert("value".into(), Value::from(bar.value.as_str()));
                    put_entry(&mut item, bar.entry);
                    put_cue(&mut item, "cue", bar.cue.as_ref());
                    Value::Object(item)
                });
                map.insert("items".into(), Value::Array(items.collect()));
                put_text(&mut map, "unit", unit.as_deref());
                put_flag(&mut map, "grouping", *grouping, true);
            }
            Body::RankedList {
                items,
                numbered,
                descending,
            } => {
                map.insert("items".into(), lines_json(items));
                put_flag(&mut map, "numbered", *numbered, true);
                put_flag(&mut map, "descending", *descending, false);
            }
            Body::Timeline { items } => {
                let items = items.iter().map(|event| {
                    let mut item = Map::new();
                    item.insert("when".into(), Value::from(event.when.as_str()));
                    item.insert("text".into(), Value::from(event.text.as_str()));
                    put_entry(&mut item, event.entry);
                    put_cue(&mut item, "cue", event.cue.as_ref());
                    Value::Object(item)
                });
                map.insert("items".into(), Value::Array(items.collect()));
            }
            Body::Quote(quote) => {
                map.insert("text".into(), Value::from(quote.text.as_str()));
                map.insert("by".into(), Value::from(quote.by.as_str()));
                put_text(&mut map, "role", quote.role.as_deref());
                put_entry(&mut map, quote.entry);
                put_cue(&mut map, "cue", quote.cue.as_ref());
                put_cue(&mut map, "by_cue", quote.by_cue.as_ref());
            }
            Body::Character(character) => {
                map.insert("sheet".into(), Value::from(character.sheet.to_string()));
                let poses = character.poses.iter().map(|shown| {
                    let mut item = Map::new();
                    item.insert("pose".into(), Value::from(shown.pose.code()));
                    put_cue(&mut item, "cue", shown.cue.as_ref());
                    Value::Object(item)
                });
                map.insert("poses".into(), Value::Array(poses.collect()));
                put_flag(&mut map, "speaks", character.speaks, true);
                if character.stand != Stand::default() {
                    map.insert("stand".into(), Value::from(character.stand.code()));
                }
                put_flag(&mut map, "flip", character.flip, false);
                if let Some(backdrop) = character.backdrop {
                    map.insert("backdrop".into(), Value::from(backdrop.to_string()));
                }
                if !character.lines.is_empty() {
                    map.insert("lines".into(), lines_json(&character.lines));
                }
            }
        }
        Value::Object(map).to_string()
    }
}

/// The fingerprint of a composed clip (docs/spec/composed-scenes.md §
/// *Drawing and the clip*): a hash of the composition as stored, the
/// graphics the video reads, the frame's shape, the video's language
/// (how it writes numbers), the elements' entrances in milliseconds and
/// the scene's length. A scene whose clip was made for another
/// fingerprint reads *To compose*. Bardo's own version is not in it: an
/// update never makes a clip stale by itself. A posed character's clip
/// adds its `track`: the pictures it shows and what moves its mouth. No
/// other design has one, and theirs reads as it always did.
pub fn composed_fingerprint(
    composition: &str,
    graphics: &crate::Graphics,
    aspect: crate::AspectRatio,
    language: crate::ContentLanguage,
    entrances: &[Entrance],
    length: std::time::Duration,
    track: Option<&crate::SceneTrack>,
) -> String {
    let timing: Vec<String> = entrances
        .iter()
        .map(|entrance| match entrance {
            Entrance::At { time, motion } => format!(
                "{}{}",
                time.as_millis(),
                match motion {
                    ElementMotion::Entrance => "e",
                    ElementMotion::Count => "c",
                }
            ),
            Entrance::Settled => "s".to_owned(),
        })
        .collect();
    let mut fields = vec![
        composition.to_owned(),
        graphics.code(),
        aspect.code().to_owned(),
        language.code().to_owned(),
        timing.join(","),
        length.as_millis().to_string(),
    ];
    fields.extend(track.map(crate::SceneTrack::code));
    fingerprint_of(&fields)
}

/// FNV-1a over `fields`, each closed by a zero byte: sixteen hex digits.
pub(crate) fn fingerprint_of(fields: &[String]) -> String {
    let hash = fields
        .iter()
        .flat_map(|field| field.bytes().chain(std::iter::once(0)))
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// A line of a list, or beside a character.
fn read_line(item: &mut Fields<'_>) -> Result<Line, CompositionError> {
    Ok(Line {
        text: item.text("text", limits::LINE)?,
        entry: item.entry("entry")?,
        cue: item.cue("cue")?,
    })
}

fn lines_json(lines: &[Line]) -> Value {
    lines
        .iter()
        .map(|line| {
            let mut item = Map::new();
            item.insert("text".into(), Value::from(line.text.as_str()));
            put_entry(&mut item, line.entry);
            put_cue(&mut item, "cue", line.cue.as_ref());
            Value::Object(item)
        })
        .collect()
}

/// The poses of a character's scene: the first shows from the scene's
/// start, and each of the others on a word.
fn read_poses(fields: &mut Fields<'_>) -> Result<Vec<ShownPose>, CompositionError> {
    let poses = fields.items("poses", limits::POSES, |item| {
        let pose = PoseKey::from_code(&item.string("pose")?)
            .ok_or_else(|| CompositionError::BadPose(item.name("pose")))?;
        Ok(ShownPose {
            pose,
            cue: item.cue("cue")?,
        })
    })?;
    for (index, shown) in poses.iter().enumerate() {
        match (index, &shown.cue) {
            (0, Some(_)) => return Err(CompositionError::FirstPoseCue),
            (1.., None) => {
                return Err(CompositionError::Missing(format!("poses[{index}].cue")));
            }
            _ => {}
        }
    }
    Ok(poses)
}

fn put_text(map: &mut Map<String, Value>, key: &str, text: Option<&str>) {
    if let Some(text) = text {
        map.insert(key.into(), Value::from(text));
    }
}

fn put_flag(map: &mut Map<String, Value>, key: &str, flag: bool, default: bool) {
    if flag != default {
        map.insert(key.into(), Value::from(flag));
    }
}

fn put_entry(map: &mut Map<String, Value>, entry: Option<DossierEntryId>) {
    if let Some(entry) = entry {
        map.insert("entry".into(), Value::from(entry.to_string()));
    }
}

fn put_cue(map: &mut Map<String, Value>, key: &str, cue: Option<&Cue>) {
    if let Some(cue) = cue {
        let mut object = Map::new();
        object.insert("at".into(), Value::from(cue.at as u64));
        object.insert("word".into(), Value::from(cue.word.as_str()));
        map.insert(key.into(), Value::Object(object));
    }
}

/// The fields of one JSON object being read: each field is taken once,
/// and whatever is left at the end is an unknown key.
struct Fields<'a> {
    map: &'a Map<String, Value>,
    path: String,
    taken: Vec<&'static str>,
}

impl<'a> Fields<'a> {
    fn new(map: &'a Map<String, Value>, path: &str) -> Self {
        Self {
            map,
            path: path.to_owned(),
            taken: Vec::new(),
        }
    }

    fn name(&self, key: &str) -> String {
        format!("{}{key}", self.path)
    }

    fn take(&mut self, key: &'static str) -> Option<&'a Value> {
        self.taken.push(key);
        self.map.get(key)
    }

    fn done(self) -> Result<(), CompositionError> {
        match self
            .map
            .keys()
            .find(|key| !self.taken.contains(&key.as_str()))
        {
            Some(key) => Err(CompositionError::UnknownKey(self.name(key))),
            None => Ok(()),
        }
    }

    fn string(&mut self, key: &'static str) -> Result<String, CompositionError> {
        match self.take(key) {
            None => Err(CompositionError::Missing(self.name(key))),
            Some(Value::String(text)) => Ok(text.clone()),
            Some(_) => Err(CompositionError::WrongType(self.name(key))),
        }
    }

    fn text(&mut self, key: &'static str, max: usize) -> Result<String, CompositionError> {
        let text = self.string(key)?;
        composition_text(&text, max).map_err(|refusal| CompositionError::Text {
            field: self.name(key),
            refusal,
        })
    }

    fn optional_text(
        &mut self,
        key: &'static str,
        max: usize,
    ) -> Result<Option<String>, CompositionError> {
        match self.map.contains_key(key) {
            true => self.text(key, max).map(Some),
            false => {
                self.taken.push(key);
                Ok(None)
            }
        }
    }

    fn decimal(&mut self, key: &'static str) -> Result<Decimal, CompositionError> {
        let text = self.string(key)?;
        Decimal::parse(&text).map_err(|_| CompositionError::NotDecimal(self.name(key)))
    }

    fn flag(&mut self, key: &'static str, default: bool) -> Result<bool, CompositionError> {
        match self.take(key) {
            None => Ok(default),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(_) => Err(CompositionError::WrongType(self.name(key))),
        }
    }

    fn entry(&mut self, key: &'static str) -> Result<Option<DossierEntryId>, CompositionError> {
        match self.map.contains_key(key) {
            true => Ok(Some(DossierEntryId::from(self.id(key)?))),
            false => {
                self.taken.push(key);
                Ok(None)
            }
        }
    }

    /// An id, only in the plain lowercase form: a package renames an id
    /// where its text appears whole in that form (ADR-0048).
    fn id(&mut self, key: &'static str) -> Result<uuid::Uuid, CompositionError> {
        let id = self.string(key)?;
        uuid::Uuid::parse_str(&id)
            .ok()
            .filter(|parsed| parsed.hyphenated().to_string() == id)
            .ok_or_else(|| CompositionError::WrongType(self.name(key)))
    }

    fn cue(&mut self, key: &'static str) -> Result<Option<Cue>, CompositionError> {
        let Some(value) = self.take(key) else {
            return Ok(None);
        };
        let Value::Object(map) = value else {
            return Err(CompositionError::WrongType(self.name(key)));
        };
        let mut cue = Fields::new(map, &format!("{}.", self.name(key)));
        let at = match cue.take("at") {
            None => return Err(CompositionError::Missing(cue.name("at"))),
            Some(at) => at
                .as_u64()
                .and_then(|at| usize::try_from(at).ok())
                .filter(|at| *at <= u32::MAX as usize)
                .ok_or_else(|| CompositionError::WrongType(cue.name("at")))?,
        };
        let word = cue.string("word")?;
        cue.done()?;
        // A cue's word is kept folded: anything else was not set here.
        if word.is_empty() || fold_word(&word) != word {
            return Err(CompositionError::BadCue(self.name(key)));
        }
        Ok(Some(Cue { at, word }))
    }

    fn items<T>(
        &mut self,
        key: &'static str,
        (min, max): (usize, usize),
        mut read: impl FnMut(&mut Fields<'a>) -> Result<T, CompositionError>,
    ) -> Result<Vec<T>, CompositionError> {
        let name = self.name(key);
        let items = match self.take(key) {
            None => return Err(CompositionError::Missing(name)),
            Some(Value::Array(items)) => items,
            Some(_) => return Err(CompositionError::WrongType(name)),
        };
        if items.len() < min || items.len() > max {
            return Err(CompositionError::Count {
                field: name,
                min,
                max,
            });
        }
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let Value::Object(map) = item else {
                    return Err(CompositionError::WrongType(format!("{name}[{index}]")));
                };
                let mut fields = Fields::new(map, &format!("{name}[{index}]."));
                let value = read(&mut fields)?;
                fields.done()?;
                Ok(value)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
