//! The form of a composed scene (#473, docs/spec/composed-scenes.md §
//! *Where it lives*): a design and its fields as the user types them,
//! checked field by field as the domain checks them, and turned into a
//! [`Composition`] only when the whole of it validates. A form never
//! saves a refused composition: what it saves is read back by
//! [`Composition::from_value`], the way every other way in is.

use bardo_domain::{
    Body, Composition, CompositionError, Cue, Decimal, Design, DossierEntryId, PoseKey,
    PoseSheetId, ReferencePictureId, ShownPose, Stand, TextRefusal, composition_limits as limits,
    composition_text,
};
use serde_json::{Map, Value};

pub use kept::KeptDraft;

/// One item of a comparison, a ranked list or a timeline, as typed. Only
/// the fields its design reads are used: a comparison's `label` and
/// `value`, a list's `text`, a timeline's `when` and `text`. The others
/// are kept, so turning to another design and back loses nothing typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftItem {
    pub label: String,
    pub value: String,
    pub text: String,
    pub when: String,
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
}

/// What the form holds of a posed character beside its lines (#826). It
/// stays while another design shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterDraft {
    /// `None` until a character is picked.
    pub sheet: Option<PoseSheetId>,
    /// The first shows from the scene's start. Each of the others needs a
    /// word; one just added has none yet.
    pub poses: Vec<ShownPose>,
    /// Its mouth follows the voice.
    pub speaks: bool,
    pub stand: Stand,
    pub flip: bool,
    pub backdrop: Option<ReferencePictureId>,
}

impl Default for CharacterDraft {
    fn default() -> Self {
        Self {
            sheet: None,
            poses: vec![ShownPose {
                pose: PoseKey::Rest,
                cue: None,
            }],
            speaks: true,
            stand: Stand::default(),
            flip: false,
            backdrop: None,
        }
    }
}

impl CharacterDraft {
    /// The poses that wait for their word, by their place in the list.
    fn wordless(&self) -> Vec<usize> {
        (1..self.poses.len())
            .filter(|index| self.poses[*index].cue.is_none())
            .collect()
    }
}

/// A text field of the form, for its input and its error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DraftField {
    Title,
    Subtitle,
    Footnote,
    /// A key number's value.
    Value,
    Prefix,
    Unit,
    Caption,
    /// A quotation's text.
    Quotation,
    By,
    Role,
    ItemLabel(usize),
    ItemValue(usize),
    ItemText(usize),
    ItemWhen(usize),
}

/// What an element of the form enters on: a cue slot, in the design's
/// order (the title first; a quote's attribution after the quotation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CueSlot {
    Title,
    Subtitle,
    /// A key number, or a quotation.
    Main,
    /// A quote's attribution.
    By,
    Item(usize),
    /// A character's pose, by its place in the list: a track of its own,
    /// which the texts' cues neither hold back nor wait for.
    Pose(usize),
}

/// Where a value's dossier entry is kept on the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntrySlot {
    /// A key number's, or a quotation's.
    Main,
    Item(usize),
}

/// Why a field is refused, as the form says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldProblem {
    /// Empty, and the design needs it.
    Required,
    /// More characters than it holds.
    TooLong(usize),
    /// *This character cannot be drawn*.
    NotDrawable(char),
    /// A line break, an invisible character or too many marks on a
    /// letter: a field is one line as typed.
    NotOneLine,
    /// Not digits with at most one decimal mark.
    NotANumber,
}

/// Why the whole form is refused, once each field is fine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormProblem {
    /// Too few or too many items.
    Items { min: usize, max: usize },
    /// A cue before the cue of the element before it.
    CuesGoBack,
    /// Larger than a composition may be.
    TooLarge,
    /// No character was picked.
    NoCharacter,
}

/// What keeps the form from saving.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftErrors {
    pub fields: Vec<(DraftField, FieldProblem)>,
    /// The poses with no word to come in on, by their place in the list.
    pub poses: Vec<usize>,
    pub form: Option<FormProblem>,
}

impl DraftErrors {
    pub fn field(&self, field: DraftField) -> Option<FieldProblem> {
        self.fields
            .iter()
            .find(|(at, _)| *at == field)
            .map(|(_, problem)| *problem)
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.poses.is_empty() && self.form.is_none()
    }
}

/// A composed scene's form as the user fills it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedDraft {
    pub design: Design,
    pub title: String,
    pub title_cue: Option<Cue>,
    pub subtitle: String,
    pub subtitle_cue: Option<Cue>,
    pub footnote: String,
    /// A key number.
    pub value: String,
    pub prefix: String,
    /// A key number's unit, or a comparison's.
    pub unit: String,
    pub caption: String,
    /// Counts up from 0 (a key number); off for a year.
    pub count: bool,
    /// Grouped by the language's thousands separator (a key number, a
    /// comparison); off for a year or a code.
    pub grouping: bool,
    /// A key number's or a quotation's entry and cue.
    pub entry: Option<DossierEntryId>,
    pub cue: Option<Cue>,
    pub items: Vec<DraftItem>,
    pub numbered: bool,
    pub descending: bool,
    /// A quotation.
    pub quotation: String,
    pub by: String,
    pub role: String,
    pub by_cue: Option<Cue>,
    /// The decimal mark the video's language writes, as numbers are
    /// typed: the other mark is a thousands separator, refused.
    pub decimal: char,
    /// A posed character: who, its poses, its side and its place. Its lines
    /// are `items`.
    pub character: CharacterDraft,
}

impl ComposedDraft {
    /// An empty form of `design`, with as many items as it needs.
    pub fn new(design: Design) -> Self {
        Self {
            design: Design::Title,
            title: String::new(),
            title_cue: None,
            subtitle: String::new(),
            subtitle_cue: None,
            footnote: String::new(),
            value: String::new(),
            prefix: String::new(),
            unit: String::new(),
            caption: String::new(),
            count: true,
            grouping: true,
            entry: None,
            cue: None,
            items: Vec::new(),
            numbered: true,
            descending: false,
            quotation: String::new(),
            by: String::new(),
            role: String::new(),
            by_cue: None,
            decimal: '.',
            character: CharacterDraft::default(),
        }
        .with_design(design)
    }

    /// The form typing numbers with `decimal` (`.` or `,`), the mark the
    /// video's language writes: its numbers shown with that mark.
    pub fn with_decimal(mut self, decimal: char) -> Self {
        let shown = |value: &str| value.replace('.', &decimal.to_string());
        self.value = shown(&self.value);
        for item in &mut self.items {
            item.value = shown(&item.value);
        }
        self.decimal = decimal;
        self
    }

    /// The form as typed, whose numbers go from its decimal mark to
    /// `decimal`.
    pub fn typed_with(mut self, decimal: char) -> Self {
        if self.decimal != decimal {
            let from = self.decimal;
            let shown = |value: &str| value.replace(from, &decimal.to_string());
            self.value = shown(&self.value);
            for item in &mut self.items {
                item.value = shown(&item.value);
            }
            self.decimal = decimal;
        }
        self
    }

    /// The form of a saved composition.
    pub fn of(composition: &Composition) -> Self {
        let mut draft = Self::new(composition.design());
        draft.title = composition.title.clone().unwrap_or_default();
        draft.title_cue = composition.title_cue.clone();
        draft.footnote = composition.footnote.clone().unwrap_or_default();
        match &composition.body {
            Body::Title {
                subtitle,
                subtitle_cue,
            } => {
                draft.subtitle = subtitle.clone().unwrap_or_default();
                draft.subtitle_cue = subtitle_cue.clone();
            }
            Body::KeyNumber(number) => {
                draft.value = number.value.as_str().to_owned();
                draft.grouping = number.grouping;
                draft.prefix = number.prefix.clone().unwrap_or_default();
                draft.unit = number.unit.clone().unwrap_or_default();
                draft.caption = number.caption.clone().unwrap_or_default();
                draft.count = number.count;
                draft.entry = number.entry;
                draft.cue = number.cue.clone();
            }
            Body::Comparison {
                items,
                unit,
                grouping,
            } => {
                draft.unit = unit.clone().unwrap_or_default();
                draft.grouping = *grouping;
                draft.items = items
                    .iter()
                    .map(|bar| DraftItem {
                        label: bar.label.clone(),
                        value: bar.value.as_str().to_owned(),
                        entry: bar.entry,
                        cue: bar.cue.clone(),
                        ..DraftItem::default()
                    })
                    .collect();
            }
            Body::RankedList {
                items,
                numbered,
                descending,
            } => {
                draft.numbered = *numbered;
                draft.descending = *descending;
                draft.items = items
                    .iter()
                    .map(|line| DraftItem {
                        text: line.text.clone(),
                        entry: line.entry,
                        cue: line.cue.clone(),
                        ..DraftItem::default()
                    })
                    .collect();
            }
            Body::Timeline { items } => {
                draft.items = items
                    .iter()
                    .map(|event| DraftItem {
                        when: event.when.clone(),
                        text: event.text.clone(),
                        entry: event.entry,
                        cue: event.cue.clone(),
                        ..DraftItem::default()
                    })
                    .collect();
            }
            Body::Quote(quote) => {
                draft.quotation = quote.text.clone();
                draft.by = quote.by.clone();
                draft.role = quote.role.clone().unwrap_or_default();
                draft.entry = quote.entry;
                draft.cue = quote.cue.clone();
                draft.by_cue = quote.by_cue.clone();
            }
            Body::Character(character) => {
                draft.items = character
                    .lines
                    .iter()
                    .map(|line| DraftItem {
                        text: line.text.clone(),
                        entry: line.entry,
                        cue: line.cue.clone(),
                        ..DraftItem::default()
                    })
                    .collect();
                draft.character = CharacterDraft {
                    sheet: Some(character.sheet),
                    poses: character.poses.clone(),
                    speaks: character.speaks,
                    stand: character.stand,
                    flip: character.flip,
                    backdrop: character.backdrop,
                };
            }
        }
        draft
    }

    /// The form turned to `design`: what was typed stays, and the items
    /// are filled up to the fewest the design needs. Items nobody wrote go
    /// where the design takes fewer than there are.
    pub fn with_design(mut self, design: Design) -> Self {
        self.design = design;
        // No line is needed beside a character: those another design asked
        // for and nobody wrote go.
        if design == Design::Character {
            self.items.retain(|item| *item != DraftItem::default());
        }
        if let Some((min, max)) = item_limits(design) {
            while self.items.len() > max
                && let Some(blank) = self
                    .items
                    .iter()
                    .rposition(|item| *item == DraftItem::default())
            {
                self.items.remove(blank);
            }
            while self.items.len() < min {
                self.items.push(DraftItem::default());
            }
        }
        self
    }

    /// The fewest and most items of its design; `None` for a design
    /// without items.
    pub fn item_limits(&self) -> Option<(usize, usize)> {
        item_limits(self.design)
    }

    /// Whether another item may be added.
    pub fn can_add_item(&self) -> bool {
        self.item_limits()
            .is_some_and(|(_, max)| self.items.len() < max)
    }

    /// Whether item `index` may be removed.
    pub fn can_remove_item(&self) -> bool {
        self.item_limits()
            .is_some_and(|(min, _)| self.items.len() > min)
    }

    pub fn add_item(&mut self) {
        if self.can_add_item() {
            self.items.push(DraftItem::default());
        }
    }

    pub fn remove_item(&mut self, index: usize) {
        if self.can_remove_item() && index < self.items.len() {
            self.items.remove(index);
        }
    }

    /// Whether the character takes another pose.
    pub fn can_add_pose(&self) -> bool {
        self.character.poses.len() < limits::POSES.1
    }

    /// Adds `pose` after the others, and says where it is: it waits for its
    /// word.
    pub fn add_pose(&mut self, pose: PoseKey) -> Option<CueSlot> {
        self.can_add_pose().then(|| {
            self.character.poses.push(ShownPose { pose, cue: None });
            CueSlot::Pose(self.character.poses.len() - 1)
        })
    }

    /// Leaves a pose out. When it was the first, the next one takes its
    /// place and loses its cue; the last one stays.
    pub fn remove_pose(&mut self, index: usize) {
        let poses = &mut self.character.poses;
        if poses.len() > 1 && index < poses.len() {
            poses.remove(index);
            poses[0].cue = None;
        }
    }

    pub fn set_pose(&mut self, index: usize, pose: PoseKey) {
        if let Some(shown) = self.character.poses.get_mut(index) {
            shown.pose = pose;
        }
    }

    /// The items its design reads.
    pub fn shown_items(&self) -> &[DraftItem] {
        match self.item_limits() {
            Some(_) => &self.items,
            None => &[],
        }
    }

    /// Whether the design reads a title (a quote has none).
    pub fn has_title(&self) -> bool {
        self.design != Design::Quote
    }

    /// The text of `field`.
    pub fn text(&self, field: DraftField) -> &str {
        let item = |index: usize| self.items.get(index);
        match field {
            DraftField::Title => &self.title,
            DraftField::Subtitle => &self.subtitle,
            DraftField::Footnote => &self.footnote,
            DraftField::Value => &self.value,
            DraftField::Prefix => &self.prefix,
            DraftField::Unit => &self.unit,
            DraftField::Caption => &self.caption,
            DraftField::Quotation => &self.quotation,
            DraftField::By => &self.by,
            DraftField::Role => &self.role,
            DraftField::ItemLabel(i) => item(i).map_or("", |item| &item.label),
            DraftField::ItemValue(i) => item(i).map_or("", |item| &item.value),
            DraftField::ItemText(i) => item(i).map_or("", |item| &item.text),
            DraftField::ItemWhen(i) => item(i).map_or("", |item| &item.when),
        }
    }

    /// Sets the text of `field`.
    pub fn set_text(&mut self, field: DraftField, text: String) {
        let slot = match field {
            DraftField::Title => &mut self.title,
            DraftField::Subtitle => &mut self.subtitle,
            DraftField::Footnote => &mut self.footnote,
            DraftField::Value => &mut self.value,
            DraftField::Prefix => &mut self.prefix,
            DraftField::Unit => &mut self.unit,
            DraftField::Caption => &mut self.caption,
            DraftField::Quotation => &mut self.quotation,
            DraftField::By => &mut self.by,
            DraftField::Role => &mut self.role,
            DraftField::ItemLabel(i) => match self.items.get_mut(i) {
                Some(item) => &mut item.label,
                None => return,
            },
            DraftField::ItemValue(i) => match self.items.get_mut(i) {
                Some(item) => &mut item.value,
                None => return,
            },
            DraftField::ItemText(i) => match self.items.get_mut(i) {
                Some(item) => &mut item.text,
                None => return,
            },
            DraftField::ItemWhen(i) => match self.items.get_mut(i) {
                Some(item) => &mut item.when,
                None => return,
            },
        };
        *slot = text;
    }

    /// The text fields its design reads, in the form's order, with how
    /// many characters each holds and whether it must be filled in.
    pub fn fields(&self) -> Vec<(DraftField, usize, bool)> {
        let mut fields = Vec::new();
        if self.has_title() {
            fields.push((
                DraftField::Title,
                limits::TITLE,
                self.design == Design::Title,
            ));
        }
        match self.design {
            Design::Title => fields.push((DraftField::Subtitle, limits::SUBTITLE, false)),
            Design::KeyNumber => fields.extend([
                (DraftField::Value, 0, true),
                (DraftField::Prefix, limits::PREFIX, false),
                (DraftField::Unit, limits::KEY_UNIT, false),
                (DraftField::Caption, limits::CAPTION, false),
            ]),
            Design::Comparison => {
                fields.push((DraftField::Unit, limits::COMPARISON_UNIT, false));
                for index in 0..self.items.len() {
                    fields.push((DraftField::ItemLabel(index), limits::LABEL, true));
                    fields.push((DraftField::ItemValue(index), 0, true));
                }
            }
            Design::RankedList | Design::Character => {
                for index in 0..self.items.len() {
                    fields.push((DraftField::ItemText(index), limits::LINE, true));
                }
            }
            Design::Timeline => {
                for index in 0..self.items.len() {
                    fields.push((DraftField::ItemWhen(index), limits::WHEN, true));
                    fields.push((DraftField::ItemText(index), limits::EVENT, true));
                }
            }
            Design::Quote => fields.extend([
                (DraftField::Quotation, limits::QUOTATION, true),
                (DraftField::By, limits::BY, true),
                (DraftField::Role, limits::ROLE, false),
            ]),
        }
        fields.push((DraftField::Footnote, limits::FOOTNOTE, false));
        fields
    }

    /// The text fields its design reads that hold something, with it.
    pub fn filled(&self) -> Vec<(DraftField, &str)> {
        (self.fields().into_iter())
            .map(|(field, ..)| (field, self.text(field).trim()))
            .filter(|(_, text)| !text.is_empty())
            .collect()
    }

    /// The texts typed for designs other than the one picked, which
    /// `other` does not hold: no composition keeps them.
    pub fn filled_elsewhere(&self, other: &Self) -> Vec<(Design, DraftField, String)> {
        let read = self.fields().into_iter().map(|(field, ..)| field);
        let mut read: Vec<DraftField> = read.collect();
        let mut texts = Vec::new();
        for design in Design::ALL {
            let draft = Self {
                design,
                ..self.clone()
            };
            for (field, text) in draft.filled() {
                if !read.contains(&field) && text != other.text(field).trim() {
                    texts.push((design, field, text.to_owned()));
                    read.push(field);
                }
            }
        }
        texts
    }

    /// Whether the form holds more than `composition`, which it would be
    /// kept as: another one, or what was typed or picked for another design.
    pub fn holds_more_than(&self, composition: &Composition) -> bool {
        self.to_composition().ok().as_ref() != Some(composition)
            || !self.designs_elsewhere(composition).is_empty()
    }

    /// The designs, other than the one picked, that hold something typed or
    /// picked which `composition` does not keep.
    pub fn designs_elsewhere(&self, composition: &Composition) -> Vec<Design> {
        let stored = Self::of(composition).with_decimal(self.decimal);
        let filled = self.filled_elsewhere(&stored);
        let character = self.design != Design::Character && self.character != stored.character;
        (Design::ALL.into_iter())
            .filter(|design| {
                filled.iter().any(|(of, ..)| of == design)
                    || (character && *design == Design::Character)
            })
            .collect()
    }

    /// The cue slots its design has, in the design's order: what the
    /// cues may never go back along.
    pub fn cue_slots(&self) -> Vec<CueSlot> {
        let mut slots = Vec::new();
        if self.has_title() && !self.title.trim().is_empty() {
            slots.push(CueSlot::Title);
        }
        match self.design {
            Design::Title => {
                if !self.subtitle.trim().is_empty() {
                    slots.push(CueSlot::Subtitle);
                }
            }
            Design::KeyNumber => slots.push(CueSlot::Main),
            Design::Comparison | Design::RankedList | Design::Timeline => {
                slots.extend((0..self.items.len()).map(CueSlot::Item));
            }
            Design::Character => {
                slots.extend((0..self.items.len()).map(CueSlot::Item));
                slots.extend((1..self.character.poses.len()).map(CueSlot::Pose));
            }
            Design::Quote => slots.extend([CueSlot::Main, CueSlot::By]),
        }
        slots
    }

    pub fn cue(&self, slot: CueSlot) -> Option<&Cue> {
        match slot {
            CueSlot::Title => self.title_cue.as_ref(),
            CueSlot::Subtitle => self.subtitle_cue.as_ref(),
            CueSlot::Main => self.cue.as_ref(),
            CueSlot::By => self.by_cue.as_ref(),
            CueSlot::Item(index) => self.items.get(index).and_then(|item| item.cue.as_ref()),
            CueSlot::Pose(index) => {
                let pose = self.character.poses.get(index);
                pose.and_then(|pose| pose.cue.as_ref())
            }
        }
    }

    pub fn set_cue(&mut self, slot: CueSlot, cue: Option<Cue>) {
        match slot {
            CueSlot::Title => self.title_cue = cue,
            CueSlot::Subtitle => self.subtitle_cue = cue,
            CueSlot::Main => self.cue = cue,
            CueSlot::By => self.by_cue = cue,
            CueSlot::Item(index) => {
                if let Some(item) = self.items.get_mut(index) {
                    item.cue = cue;
                }
            }
            CueSlot::Pose(index) => {
                if let Some(pose) = self.character.poses.get_mut(index) {
                    pose.cue = cue;
                }
            }
        }
    }

    /// The words `slot`'s cue may be on, as indices of the scene's words
    /// (`0..words`): at or after the cue of each element before it, at or
    /// before the cue of each element after it, so cues never go back. A
    /// character's poses go by each other alone.
    pub fn cue_range(&self, slot: CueSlot, words: usize) -> std::ops::Range<usize> {
        let is_pose = |slot: &CueSlot| matches!(slot, CueSlot::Pose(_));
        let mut slots = self.cue_slots();
        slots.retain(|other| is_pose(other) == is_pose(&slot));
        let Some(at) = slots.iter().position(|other| *other == slot) else {
            return 0..0;
        };
        // A cue past the scene's words no longer holds: it bounds nothing.
        let floor = slots[..at]
            .iter()
            .filter_map(|other| self.cue(*other))
            .filter(|cue| cue.at < words)
            .map(|cue| cue.at)
            .max()
            .unwrap_or(0);
        let ceiling = slots[at + 1..]
            .iter()
            .filter_map(|other| self.cue(*other))
            .filter(|cue| cue.at < words)
            .map(|cue| cue.at + 1)
            .min()
            .unwrap_or(words);
        floor.min(words)..ceiling.min(words).max(floor.min(words))
    }

    /// The entry slots its design has: one per value that may name an
    /// entry.
    pub fn entry_slots(&self) -> Vec<EntrySlot> {
        match self.design {
            Design::Title => Vec::new(),
            Design::KeyNumber | Design::Quote => vec![EntrySlot::Main],
            Design::Comparison | Design::RankedList | Design::Timeline | Design::Character => {
                (0..self.items.len()).map(EntrySlot::Item).collect()
            }
        }
    }

    pub fn entry(&self, slot: EntrySlot) -> Option<DossierEntryId> {
        match slot {
            EntrySlot::Main => self.entry,
            EntrySlot::Item(index) => self.items.get(index).and_then(|item| item.entry),
        }
    }

    pub fn set_entry(&mut self, slot: EntrySlot, entry: Option<DossierEntryId>) {
        match slot {
            EntrySlot::Main => self.entry = entry,
            EntrySlot::Item(index) => {
                if let Some(item) = self.items.get_mut(index) {
                    item.entry = entry;
                }
            }
        }
    }

    /// What keeps the form from saving: each field as the domain reads it,
    /// then the whole. Empty when it saves.
    pub fn errors(&self) -> DraftErrors {
        match self.check() {
            Ok(_) => DraftErrors::default(),
            Err(errors) => errors,
        }
    }

    /// The composition the form holds, read back as every way in is
    /// read: never one the domain refuses.
    pub fn to_composition(&self) -> Result<Composition, DraftErrors> {
        self.check()
    }

    /// The composition to draw the preview from: a pose that still waits
    /// for its word is left out of it.
    pub fn preview_composition(&self) -> Option<Composition> {
        let mut draft = self.clone();
        draft.character.poses = (self.preview_poses().into_iter())
            .map(|index| self.character.poses[index].clone())
            .collect();
        draft.check().ok()
    }

    /// The places in the form's list of the poses the preview draws.
    pub fn preview_poses(&self) -> Vec<usize> {
        let wordless = self.character.wordless();
        (0..self.character.poses.len())
            .filter(|index| !wordless.contains(index))
            .collect()
    }

    fn check(&self) -> Result<Composition, DraftErrors> {
        let mut errors = DraftErrors::default();
        for (field, max, required) in self.fields() {
            let text = self.text(field);
            let problem = match field {
                DraftField::Value | DraftField::ItemValue(_) => number(text, self.decimal).err(),
                _ if text.trim().is_empty() => required.then_some(FieldProblem::Required),
                _ => composition_text(text, max)
                    .err()
                    .map(|refusal| match refusal {
                        TextRefusal::Empty => FieldProblem::Required,
                        TextRefusal::TooLong => FieldProblem::TooLong(max),
                        TextRefusal::NotDrawable(c) => FieldProblem::NotDrawable(c),
                        TextRefusal::LineBreak
                        | TextRefusal::Invisible
                        | TextRefusal::TooManyMarks => FieldProblem::NotOneLine,
                    }),
            };
            if let Some(problem) = problem {
                errors.fields.push((field, problem));
            }
        }
        if self.design == Design::Character {
            errors.poses = self.character.wordless();
            if self.character.sheet.is_none() {
                errors.form = Some(FormProblem::NoCharacter);
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Composition::from_value(&self.to_value()).map_err(|error| DraftErrors {
            form: Some(match error {
                CompositionError::Count { min, max, .. } => FormProblem::Items { min, max },
                CompositionError::CuesGoBack(_) => FormProblem::CuesGoBack,
                // Every other refusal is caught field by field above; one
                // left is the whole composition's size.
                _ => FormProblem::TooLarge,
            }),
            ..DraftErrors::default()
        })
    }

    /// The form as a composition's JSON: empty fields left out.
    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("format".into(), Value::from(self.design.format()));
        map.insert("design".into(), Value::from(self.design.code()));
        if self.has_title() {
            text(&mut map, "title", &self.title);
            if !self.title.trim().is_empty() {
                cue(&mut map, "title_cue", self.title_cue.as_ref());
            }
        }
        text(&mut map, "footnote", &self.footnote);
        let entry = |map: &mut Map<String, Value>, entry: Option<DossierEntryId>| {
            if let Some(entry) = entry {
                map.insert("entry".into(), Value::from(entry.to_string()));
            }
        };
        match self.design {
            Design::Title => {
                text(&mut map, "subtitle", &self.subtitle);
                if !self.subtitle.trim().is_empty() {
                    cue(&mut map, "subtitle_cue", self.subtitle_cue.as_ref());
                }
            }
            Design::KeyNumber => {
                map.insert(
                    "value".into(),
                    Value::from(plain(&self.value, self.decimal)),
                );
                flag(&mut map, "grouping", self.grouping, true);
                text(&mut map, "prefix", &self.prefix);
                text(&mut map, "unit", &self.unit);
                text(&mut map, "caption", &self.caption);
                flag(&mut map, "count", self.count, true);
                entry(&mut map, self.entry);
                cue(&mut map, "cue", self.cue.as_ref());
            }
            Design::Comparison => {
                text(&mut map, "unit", &self.unit);
                flag(&mut map, "grouping", self.grouping, true);
                let items = self.items.iter().map(|item| {
                    let mut bar = Map::new();
                    bar.insert("label".into(), Value::from(item.label.clone()));
                    bar.insert(
                        "value".into(),
                        Value::from(plain(&item.value, self.decimal)),
                    );
                    entry(&mut bar, item.entry);
                    cue(&mut bar, "cue", item.cue.as_ref());
                    Value::Object(bar)
                });
                map.insert("items".into(), Value::Array(items.collect()));
            }
            Design::RankedList => {
                let items = self.items.iter().map(|item| {
                    let mut line = Map::new();
                    line.insert("text".into(), Value::from(item.text.clone()));
                    entry(&mut line, item.entry);
                    cue(&mut line, "cue", item.cue.as_ref());
                    Value::Object(line)
                });
                map.insert("items".into(), Value::Array(items.collect()));
                flag(&mut map, "numbered", self.numbered, true);
                flag(&mut map, "descending", self.descending, false);
            }
            Design::Timeline => {
                let items = self.items.iter().map(|item| {
                    let mut event = Map::new();
                    event.insert("when".into(), Value::from(item.when.clone()));
                    event.insert("text".into(), Value::from(item.text.clone()));
                    entry(&mut event, item.entry);
                    cue(&mut event, "cue", item.cue.as_ref());
                    Value::Object(event)
                });
                map.insert("items".into(), Value::Array(items.collect()));
            }
            Design::Quote => {
                map.insert("text".into(), Value::from(self.quotation.clone()));
                map.insert("by".into(), Value::from(self.by.clone()));
                text(&mut map, "role", &self.role);
                entry(&mut map, self.entry);
                cue(&mut map, "cue", self.cue.as_ref());
                cue(&mut map, "by_cue", self.by_cue.as_ref());
            }
            Design::Character => {
                let CharacterDraft {
                    sheet,
                    poses,
                    speaks,
                    stand,
                    flip,
                    backdrop,
                } = &self.character;
                if let Some(sheet) = sheet {
                    map.insert("sheet".into(), Value::from(sheet.to_string()));
                }
                let poses = poses.iter().map(|shown| {
                    let mut pose = Map::new();
                    pose.insert("pose".into(), Value::from(shown.pose.code()));
                    cue(&mut pose, "cue", shown.cue.as_ref());
                    Value::Object(pose)
                });
                map.insert("poses".into(), Value::Array(poses.collect()));
                flag(&mut map, "speaks", *speaks, true);
                if *stand != Stand::default() {
                    map.insert("stand".into(), Value::from(stand.code()));
                }
                flag(&mut map, "flip", *flip, false);
                if let Some(backdrop) = backdrop {
                    map.insert("backdrop".into(), Value::from(backdrop.to_string()));
                }
                let lines = self.items.iter().map(|item| {
                    let mut line = Map::new();
                    line.insert("text".into(), Value::from(item.text.clone()));
                    entry(&mut line, item.entry);
                    cue(&mut line, "cue", item.cue.as_ref());
                    Value::Object(line)
                });
                map.insert("lines".into(), Value::Array(lines.collect()));
            }
        }
        Value::Object(map)
    }
}

fn item_limits(design: Design) -> Option<(usize, usize)> {
    match design {
        Design::Comparison => Some(limits::BARS),
        Design::RankedList => Some(limits::LINES),
        Design::Timeline => Some(limits::EVENTS),
        Design::Character => Some(limits::CHARACTER_LINES),
        Design::Title | Design::KeyNumber | Design::Quote => None,
    }
}

/// A number as typed, with `decimal` (the mark the video's language
/// writes), as a plain decimal: the one form the composition keeps. The
/// other mark is a thousands separator: kept, so the number is refused.
/// Nothing else changes: no grouping is taken out, no zero added.
fn plain(typed: &str, decimal: char) -> String {
    let typed = typed.trim();
    match decimal {
        ',' if typed.contains('.') => typed.replace('.', ","),
        ',' => typed.replacen(',', ".", 1),
        _ => typed.to_owned(),
    }
}

/// Whether `typed` is a number a composition keeps.
fn number(typed: &str, decimal: char) -> Result<Decimal, FieldProblem> {
    if typed.trim().is_empty() {
        return Err(FieldProblem::Required);
    }
    Decimal::parse(&plain(typed, decimal)).map_err(|_| FieldProblem::NotANumber)
}

fn text(map: &mut Map<String, Value>, key: &str, value: &str) {
    if !value.trim().is_empty() {
        map.insert(key.into(), Value::from(value));
    }
}

fn flag(map: &mut Map<String, Value>, key: &str, value: bool, default: bool) {
    if value != default {
        map.insert(key.into(), Value::from(value));
    }
}

fn cue(map: &mut Map<String, Value>, key: &str, cue: Option<&Cue>) {
    if let Some(cue) = cue {
        let mut object = Map::new();
        object.insert("at".into(), Value::from(cue.at as u64));
        object.insert("word".into(), Value::from(cue.word.as_str()));
        map.insert(key.into(), Value::Object(object));
    }
}

mod kept;
#[cfg(test)]
mod tests;
