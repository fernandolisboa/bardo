//! A video's dossier (#435, docs/spec/dossier.md, ADR-0055): what Bardo and
//! the user know about a video's topic before its script. Each **entry** is
//! a **fact**, a **myth** or **fiction**, of one kind (an event, a person, a
//! place, a work, a thing or a point), and waits for the user while a model
//! wrote it. Only confirmed entries reach a prompt; the people a dossier
//! holds as fact or myth are **real people**, never named in a prompt for a
//! model that draws or animates.

use std::fmt;
use std::str::FromStr;
use std::time::SystemTime;

use crate::{CheckedScript, RepositoryError, VideoProjectId, WorldItemId, WorldKind};

mod bible;
mod check;
mod research;
mod review;

pub use bible::{BIBLE_ENTRIES_MAX, BibleEntry};
pub use check::{
    CheckedEntry, DossierCheck, DossierCheckAnswerError, DossierFlag, DossierStatement,
    StatementFrame, checked_entries_text, dossier_check_schema, dossier_statements,
};

pub use research::{
    DossierQuestion, FOCUS_INSTRUCTION_MAX, Focus, MAX_DOSSIER_QUESTIONS, MAX_MEDIA_TERMS,
    MEDIA_TERM_MAX, MEDIA_TERM_SHOWS_MAX, MediaTerm, PLANNED_QUESTIONS, PLANNED_TERMS,
    QUESTION_MAX, ResearchDepth, TakenIn, WrittenEntry, entry_key, names_address, next_focus,
    take_out_web_addresses,
};

pub use review::{
    EntriesReview, EntryFinding, EntryNote, EntryNotes, ReadEntry, entry_review_schema,
    read_entry_reviews,
};

uuid_id!(
    /// Identifies one entry of a dossier.
    DossierEntryId
);

/// How many entries a dossier holds, rejected ones aside.
pub const MAX_DOSSIER_ENTRIES: usize = 200;

/// The longest an entry's text may be, in characters.
pub const ENTRY_TEXT_MAX: usize = 400;

/// The longest an entry's name may be, in characters.
pub const ENTRY_NAME_MAX: usize = 80;

/// The longest an event's *when* may be, in characters.
pub const ENTRY_WHEN_MAX: usize = 60;

/// The longest address an entry's source may have, in characters.
pub const ENTRY_ADDRESS_MAX: usize = 2000;

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mark {
    /// True, with a page that says so.
    Fact,
    /// A legend, rumour or disputed claim that circulates.
    Myth,
    /// Invented for the video.
    Fiction,
}

impl Mark {
    pub const ALL: [Mark; 3] = [Mark::Fact, Mark::Myth, Mark::Fiction];

    /// Stable code, used in storage.
    pub fn code(self) -> &'static str {
        match self {
            Mark::Fact => "fact",
            Mark::Myth => "myth",
            Mark::Fiction => "fiction",
        }
    }

    /// The fixed English line a prompt reads above this mark's entries:
    /// how to use them.
    fn prompt_heading(self) -> &'static str {
        match self {
            Mark::Fact => "Facts: state these as fact",
            Mark::Myth => "Myths and legends: tell these as a legend or a claim, never as fact",
            Mark::Fiction => "Fiction: invented for this story; tell these as the story",
        }
    }
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown dossier code: {0}")]
pub struct UnknownDossierCode(pub String);

impl FromStr for Mark {
    type Err = UnknownDossierCode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Mark::ALL
            .into_iter()
            .find(|mark| mark.code() == s)
            .ok_or_else(|| UnknownDossierCode(s.to_owned()))
    }
}

/// The marks a video uses: at least one, any combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Marks {
    pub fact: bool,
    pub myth: bool,
    pub fiction: bool,
}

impl Marks {
    /// The marks in `marks`.
    pub fn of(marks: &[Mark]) -> Self {
        Mark::ALL.into_iter().fold(Marks::default(), |all, mark| {
            all.with(mark, marks.contains(&mark))
        })
    }

    pub fn uses(self, mark: Mark) -> bool {
        match mark {
            Mark::Fact => self.fact,
            Mark::Myth => self.myth,
            Mark::Fiction => self.fiction,
        }
    }

    pub fn with(mut self, mark: Mark, on: bool) -> Self {
        match mark {
            Mark::Fact => self.fact = on,
            Mark::Myth => self.myth = on,
            Mark::Fiction => self.fiction = on,
        }
        self
    }

    pub fn is_empty(self) -> bool {
        !(self.fact || self.myth || self.fiction)
    }

    /// The marks used, in order.
    pub fn marks(self) -> Vec<Mark> {
        Mark::ALL
            .into_iter()
            .filter(|mark| self.uses(*mark))
            .collect()
    }

    /// A video that uses facts and fiction together is dramatized.
    pub fn is_dramatized(self) -> bool {
        self.fact && self.fiction
    }

    /// The stored form: the codes joined by commas.
    pub fn codes(self) -> String {
        self.marks()
            .iter()
            .map(|mark| mark.code())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Reads the stored form; a code this version does not know is left
    /// out.
    pub fn from_codes(codes: &str) -> Self {
        let marks: Vec<Mark> = codes
            .split(',')
            .filter_map(|code| code.trim().parse().ok())
            .collect();
        Marks::of(&marks)
    }
}

/// What an entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EntryKind {
    /// Something that happened, with a *when*.
    Event,
    Person,
    Place,
    /// A game, a book, a film, a product.
    Work,
    Thing,
    /// Anything else worth saying.
    Point,
}

impl EntryKind {
    pub const ALL: [EntryKind; 6] = [
        EntryKind::Event,
        EntryKind::Person,
        EntryKind::Place,
        EntryKind::Work,
        EntryKind::Thing,
        EntryKind::Point,
    ];

    pub fn code(self) -> &'static str {
        match self {
            EntryKind::Event => "event",
            EntryKind::Person => "person",
            EntryKind::Place => "place",
            EntryKind::Work => "work",
            EntryKind::Thing => "thing",
            EntryKind::Point => "point",
        }
    }

    /// Whether an entry of this kind has a name: every kind but a point.
    pub fn has_name(self) -> bool {
        self != EntryKind::Point
    }

    /// Whether its name is required: a person's is.
    pub fn needs_name(self) -> bool {
        self == EntryKind::Person
    }

    /// Whether it has a *when*: an event does.
    pub fn has_when(self) -> bool {
        self == EntryKind::Event
    }

    /// Its name in a prompt line.
    fn prompt_name(self) -> &'static str {
        match self {
            EntryKind::Event => "Event",
            EntryKind::Person => "Person",
            EntryKind::Place => "Place",
            EntryKind::Work => "Work",
            EntryKind::Thing => "Thing",
            EntryKind::Point => "Point",
        }
    }
}

impl FromStr for EntryKind {
    type Err = UnknownDossierCode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EntryKind::ALL
            .into_iter()
            .find(|kind| kind.code() == s)
            .ok_or_else(|| UnknownDossierCode(s.to_owned()))
    }
}

/// Where an entry stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryState {
    /// The only state that reaches a prompt.
    Confirmed,
    /// Written by a model; waits for the user.
    Suggested,
    /// Kept, so a later run does not bring it back as new.
    Rejected,
}

impl EntryState {
    pub const ALL: [EntryState; 3] = [
        EntryState::Confirmed,
        EntryState::Suggested,
        EntryState::Rejected,
    ];

    pub fn code(self) -> &'static str {
        match self {
            EntryState::Confirmed => "confirmed",
            EntryState::Suggested => "suggested",
            EntryState::Rejected => "rejected",
        }
    }
}

impl FromStr for EntryState {
    type Err = UnknownDossierCode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        EntryState::ALL
            .into_iter()
            .find(|state| state.code() == s)
            .ok_or_else(|| UnknownDossierCode(s.to_owned()))
    }
}

/// Who wrote an entry as it reads now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryOrigin {
    /// The user typed it, or edited what a model wrote.
    Typed,
    /// A model wrote it, and the user has not changed it.
    Model,
}

impl EntryOrigin {
    pub fn code(self) -> &'static str {
        match self {
            EntryOrigin::Typed => "typed",
            EntryOrigin::Model => "model",
        }
    }
}

impl FromStr for EntryOrigin {
    type Err = UnknownDossierCode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        [EntryOrigin::Typed, EntryOrigin::Model]
            .into_iter()
            .find(|origin| origin.code() == s)
            .ok_or_else(|| UnknownDossierCode(s.to_owned()))
    }
}

/// A page an entry came from. A page a research read has its title and
/// when it was read; an address the user pastes has neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySource {
    pub address: String,
    pub title: String,
    pub read_at: Option<SystemTime>,
}

impl EntrySource {
    /// An address the user pasted.
    pub fn typed(address: String) -> Self {
        Self {
            address,
            title: String::new(),
            read_at: None,
        }
    }

    /// Whether a research read it, rather than the user pasting it.
    pub fn was_read(&self) -> bool {
        self.read_at.is_some()
    }

    /// Whether it may be opened in the browser: `http` and `https` only.
    pub fn opens(&self) -> bool {
        is_web_address(&self.address)
    }
}

/// Whether `address` is an `http` or `https` address with a host.
pub fn is_web_address(address: &str) -> bool {
    let lower = address.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        !host.is_empty() && !address.chars().any(char::is_whitespace)
    })
}

/// What is wrong with a typed entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryFieldError {
    TextRequired,
    TextTooLong,
    NameRequired,
    NameTooLong,
    WhenTooLong,
    /// Not an `http` or `https` address, or too long.
    AddressInvalid,
}

impl EntryFieldError {
    pub const ALL: [EntryFieldError; 6] = [
        EntryFieldError::TextRequired,
        EntryFieldError::TextTooLong,
        EntryFieldError::NameRequired,
        EntryFieldError::NameTooLong,
        EntryFieldError::WhenTooLong,
        EntryFieldError::AddressInvalid,
    ];

    pub fn code(self) -> &'static str {
        match self {
            EntryFieldError::TextRequired => "text_required",
            EntryFieldError::TextTooLong => "text_too_long",
            EntryFieldError::NameRequired => "name_required",
            EntryFieldError::NameTooLong => "name_too_long",
            EntryFieldError::WhenTooLong => "when_too_long",
            EntryFieldError::AddressInvalid => "address_invalid",
        }
    }
}

/// An entry as the user types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDraft {
    pub mark: Mark,
    pub kind: EntryKind,
    pub name: String,
    pub when: String,
    pub text: String,
    /// The page it came from, pasted; may be empty.
    pub address: String,
}

/// A typed entry, checked: trimmed, with what its kind does not have left
/// out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryFields {
    pub mark: Mark,
    pub kind: EntryKind,
    pub name: Option<String>,
    pub when: Option<String>,
    pub text: String,
    pub address: Option<String>,
}

fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl EntryDraft {
    /// Checks the draft: every problem at once.
    pub fn check(&self) -> Result<EntryFields, Vec<EntryFieldError>> {
        let mut errors = Vec::new();
        let text = self.text.trim();
        if text.is_empty() {
            errors.push(EntryFieldError::TextRequired);
        } else if text.chars().count() > ENTRY_TEXT_MAX {
            errors.push(EntryFieldError::TextTooLong);
        }
        let name = filled(&self.name).filter(|_| self.kind.has_name());
        match &name {
            None if self.kind.needs_name() => errors.push(EntryFieldError::NameRequired),
            Some(name) if name.chars().count() > ENTRY_NAME_MAX => {
                errors.push(EntryFieldError::NameTooLong);
            }
            _ => {}
        }
        let when = filled(&self.when).filter(|_| self.kind.has_when());
        if when
            .as_ref()
            .is_some_and(|when| when.chars().count() > ENTRY_WHEN_MAX)
        {
            errors.push(EntryFieldError::WhenTooLong);
        }
        let address = filled(&self.address);
        if address.as_ref().is_some_and(|address| {
            address.chars().count() > ENTRY_ADDRESS_MAX || !is_web_address(address)
        }) {
            errors.push(EntryFieldError::AddressInvalid);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(EntryFields {
            mark: self.mark,
            kind: self.kind,
            name,
            when,
            text: text.to_owned(),
            address,
        })
    }

    /// The draft that edits `entry`: its fields, with the address the
    /// user pasted.
    pub fn of(entry: &DossierEntry) -> Self {
        Self {
            mark: entry.mark,
            kind: entry.kind,
            name: entry.name.clone().unwrap_or_default(),
            when: entry.when.clone().unwrap_or_default(),
            text: entry.text.clone(),
            address: entry
                .typed_source()
                .map(|source| source.address.clone())
                .unwrap_or_default(),
        }
    }
}

/// One line of a dossier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierEntry {
    pub id: DossierEntryId,
    pub mark: Mark,
    pub kind: EntryKind,
    pub name: Option<String>,
    pub when: Option<String>,
    pub text: String,
    /// The text it arrived with: a later run matches on it, so an entry
    /// the user edited is not brought back.
    pub arrived: String,
    pub origin: EntryOrigin,
    pub state: EntryState,
    /// The pages a research read for it, then the address the user
    /// pasted.
    pub sources: Vec<EntrySource>,
    /// The World character or place a fiction person or place was saved
    /// as (#437); `None` until it is.
    pub world_item: Option<WorldItemId>,
    pub added_at: SystemTime,
    pub changed_at: SystemTime,
}

impl DossierEntry {
    /// An entry the user typed: confirmed at once.
    pub fn typed(fields: EntryFields, now: SystemTime) -> Self {
        Self {
            id: DossierEntryId::new(),
            mark: fields.mark,
            kind: fields.kind,
            name: fields.name,
            when: fields.when,
            arrived: fields.text.clone(),
            text: fields.text,
            origin: EntryOrigin::Typed,
            state: EntryState::Confirmed,
            sources: fields.address.map(EntrySource::typed).into_iter().collect(),
            world_item: None,
            added_at: now,
            changed_at: now,
        }
    }

    /// What it may be saved to the World as (#437): a confirmed fiction
    /// person, as a character, or a confirmed fiction place, as a place,
    /// with a name the World takes (at most
    /// [`WorldItemDetails::MAX_NAME_CHARS`](crate::WorldItemDetails::MAX_NAME_CHARS)).
    /// A real person never is; an entry still waiting is confirmed first,
    /// as nothing a model wrote is used before the user confirms it.
    /// [`Dossier::world_kind_of`] also keeps out a fiction person who
    /// carries a real person's name.
    pub fn world_kind(&self) -> Option<WorldKind> {
        if self.mark != Mark::Fiction || self.state != EntryState::Confirmed {
            return None;
        }
        let name = self.name.as_ref()?;
        if name.chars().count() > crate::WorldItemDetails::MAX_NAME_CHARS {
            return None;
        }
        match self.kind {
            EntryKind::Person => Some(WorldKind::Character),
            EntryKind::Place => Some(WorldKind::Place),
            _ => None,
        }
    }

    /// Whether it asks to be checked against its source: a fact or a myth
    /// that holds a digit, in its text, name or *when*.
    pub fn checks_numbers(&self) -> bool {
        self.mark != Mark::Fiction
            && [Some(&self.text), self.name.as_ref(), self.when.as_ref()]
                .into_iter()
                .flatten()
                .any(|text| text.chars().any(|c| c.is_ascii_digit()))
    }

    /// Whether it is a real person: a person marked fact or myth, known by
    /// its name.
    pub fn is_real_person(&self) -> bool {
        self.kind == EntryKind::Person && self.mark != Mark::Fiction && self.name.is_some()
    }

    /// The address the user pasted, if any.
    pub fn typed_source(&self) -> Option<&EntrySource> {
        self.sources.iter().find(|source| !source.was_read())
    }

    /// Its line in a prompt.
    fn prompt_line(&self) -> String {
        let mut head = self.kind.prompt_name().to_owned();
        if let Some(name) = &self.name {
            head = format!("{head}, {name}");
        }
        if let Some(when) = &self.when {
            head = format!("{head} ({when})");
        }
        format!("- {head}: {}", self.text)
    }

    /// The entry on one line, as the checks read it: its mark, kind, name,
    /// *when* and text.
    pub fn check_line(&self) -> String {
        format!(
            "[{}] {}",
            self.mark.code(),
            self.prompt_line()
                .trim_start_matches("- ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        )
    }
}

/// Where an event falls, for its order: the first number in its *when*
/// (negative before the common era), then nothing.
fn when_order(when: Option<&str>) -> Option<i64> {
    let when = when?;
    let start = when.find(|c: char| c.is_ascii_digit())?;
    let digits: String = when[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .take(9)
        .collect();
    let number: i64 = digits.parse().ok()?;
    // The era right after the number: "300 BC", "300BC", "300 B.C.E.",
    // "300 a.C.", "300 a. C.", "300 a.e.c.".
    let mut words = when[start + digits.len()..].split_whitespace().map(|word| {
        word.chars()
            .filter(|c| *c != '.' && *c != ',')
            .flat_map(char::to_lowercase)
            .collect::<String>()
    });
    let first = words.next().unwrap_or_default();
    let eras = ["bc", "bce", "ac", "aec"];
    let before = eras.contains(&first.as_str())
        || (first.len() <= 2
            && words
                .next()
                .is_some_and(|second| eras.contains(&format!("{first}{second}").as_str())));
    Some(if before { -number } else { number })
}

/// What is wrong with a change to a dossier.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DossierError {
    #[error("a dossier uses at least one mark")]
    NoMarks,
    /// The mark cannot be switched off while entries hold it.
    #[error("entries are marked {0}")]
    MarkInUse(Mark),
    #[error("the dossier holds {MAX_DOSSIER_ENTRIES} entries")]
    Full,
    #[error("no such entry")]
    EntryNotFound,
    #[error("the entry is not valid")]
    Fields(Vec<EntryFieldError>),
    /// A question with nothing left once web addresses are taken out.
    #[error("a question needs text")]
    QuestionEmpty,
    #[error("a question holds at most {QUESTION_MAX} characters")]
    QuestionTooLong,
    #[error("the dossier holds {MAX_DOSSIER_QUESTIONS} questions")]
    QuestionsFull,
    #[error("no such question")]
    QuestionNotFound,
    /// A media term with nothing left once web addresses are taken out.
    #[error("a media term needs text")]
    TermEmpty,
    #[error(
        "a media term holds at most {MEDIA_TERM_MAX} characters, and what it shows {MEDIA_TERM_SHOWS_MAX}"
    )]
    TermTooLong,
    #[error("the dossier holds {MAX_MEDIA_TERMS} media terms")]
    TermsFull,
    /// The dossier holds a term that reads the same.
    #[error("the dossier holds that media term")]
    TermKnown,
    #[error("no such media term")]
    TermNotFound,
}

/// What *Confirm all waiting* did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConfirmedAll {
    pub confirmed: usize,
    /// Facts and myths that hold a digit, left for one by one.
    pub skipped: usize,
    /// Those with a serious open finding of the AI review, left for one by
    /// one, whether or not they hold a digit (#794).
    pub flagged: usize,
}

/// The template a dossier's confirmed entries are rendered for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DossierUse {
    Script,
    /// The scene plan, whose planner is also told how real people are
    /// shown.
    ScenePlan,
}

/// What the planner is told whenever the dossier holds a real person.
pub const REAL_PEOPLE_RULE: &str = "Real people are shown by role, era and setting, never by \
     name or likeness: no image prompt or motion prompt names a real person, and none describes \
     a real person's face. Bardo does not send a prompt that names one.";

/// What a dossier is: its marks and entries, for one video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dossier {
    pub project: VideoProjectId,
    marks: Marks,
    entries: Vec<DossierEntry>,
    /// What later passes research, in order (#436).
    questions: Vec<DossierQuestion>,
    /// What the media banks will be asked for (#436, used from #440).
    media_terms: Vec<MediaTerm>,
    pub created_at: SystemTime,
}

impl Dossier {
    /// A new dossier with `marks`.
    pub fn new(
        project: VideoProjectId,
        marks: Marks,
        now: SystemTime,
    ) -> Result<Self, DossierError> {
        if marks.is_empty() {
            return Err(DossierError::NoMarks);
        }
        Ok(Self {
            project,
            marks,
            entries: Vec::new(),
            questions: Vec::new(),
            media_terms: Vec::new(),
            created_at: now,
        })
    }

    /// A dossier as stored, entries in the order they were added.
    pub fn restore(
        project: VideoProjectId,
        marks: Marks,
        entries: Vec<DossierEntry>,
        created_at: SystemTime,
    ) -> Self {
        Self {
            project,
            marks,
            entries,
            questions: Vec::new(),
            media_terms: Vec::new(),
            created_at,
        }
    }

    /// The dossier with its questions and media terms as stored.
    pub fn with_research(
        mut self,
        questions: Vec<DossierQuestion>,
        media_terms: Vec<MediaTerm>,
    ) -> Self {
        self.questions = questions;
        self.media_terms = media_terms;
        self
    }

    pub fn marks(&self) -> Marks {
        self.marks
    }

    /// The entries, in the order they were added.
    pub fn entries(&self) -> &[DossierEntry] {
        &self.entries
    }

    pub fn entry(&self, id: DossierEntryId) -> Option<&DossierEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The entries as the dossier shows and sends them: by mark, then by
    /// kind, events in the order of their *when*, the rest as added.
    pub fn ordered(&self) -> Vec<&DossierEntry> {
        let mut entries: Vec<(usize, &DossierEntry)> = self.entries.iter().enumerate().collect();
        entries.sort_by_key(|(added, entry)| {
            let when = when_order(entry.when.as_deref());
            (
                entry.mark,
                entry.kind,
                when.is_none(),
                when.unwrap_or_default(),
                *added,
            )
        });
        entries.into_iter().map(|(_, entry)| entry).collect()
    }

    /// How many entries count towards the limit: all but rejected ones.
    pub fn kept(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.state != EntryState::Rejected)
            .count()
    }

    /// How many entries wait for the user.
    pub fn waiting(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.state == EntryState::Suggested)
            .count()
    }

    /// How many entries are confirmed.
    pub fn confirmed(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.state == EntryState::Confirmed)
            .count()
    }

    /// Changes the marks the video uses. At least one stays; a mark that
    /// entries other than rejected ones hold cannot be switched off.
    pub fn set_marks(&mut self, marks: Marks) -> Result<(), DossierError> {
        if marks.is_empty() {
            return Err(DossierError::NoMarks);
        }
        if let Some(held) = self
            .entries
            .iter()
            .find(|entry| entry.state != EntryState::Rejected && !marks.uses(entry.mark))
        {
            return Err(DossierError::MarkInUse(held.mark));
        }
        self.marks = marks;
        Ok(())
    }

    /// Adds an entry the user typed, confirmed. An entry of a mark the
    /// video does not use yet switches that mark on.
    pub fn add_typed(
        &mut self,
        fields: EntryFields,
        now: SystemTime,
    ) -> Result<DossierEntryId, DossierError> {
        if self.kept() >= MAX_DOSSIER_ENTRIES {
            return Err(DossierError::Full);
        }
        self.marks = self.marks.with(fields.mark, true);
        let entry = DossierEntry::typed(fields, now);
        let id = entry.id;
        self.entries.push(entry);
        Ok(id)
    }

    /// Adds an entry a model wrote, waiting for the user. Taking a run's
    /// answer in (#436) decides which ones arrive here.
    pub fn add_suggested(&mut self, entry: DossierEntry) -> Result<(), DossierError> {
        if self.kept() >= MAX_DOSSIER_ENTRIES {
            return Err(DossierError::Full);
        }
        self.entries.push(DossierEntry {
            state: EntryState::Suggested,
            origin: EntryOrigin::Model,
            arrived: entry.text.clone(),
            ..entry
        });
        Ok(())
    }

    fn entry_mut(&mut self, id: DossierEntryId) -> Result<&mut DossierEntry, DossierError> {
        self.entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or(DossierError::EntryNotFound)
    }

    /// Whether an entry now rejected may come back: only with room for it.
    fn room_for(&self, id: DossierEntryId) -> Result<(), DossierError> {
        let rejected =
            self.entry(id).ok_or(DossierError::EntryNotFound)?.state == EntryState::Rejected;
        if rejected && self.kept() >= MAX_DOSSIER_ENTRIES {
            return Err(DossierError::Full);
        }
        Ok(())
    }

    /// Edits an entry: it becomes the user's, confirmed. The pages a
    /// research read for it stay; the pasted address is replaced.
    pub fn edit(
        &mut self,
        id: DossierEntryId,
        fields: EntryFields,
        now: SystemTime,
    ) -> Result<(), DossierError> {
        self.room_for(id)?;
        self.marks = self.marks.with(fields.mark, true);
        let entry = self.entry_mut(id)?;
        // The link says the entry is that World item: an entry that is no
        // longer a fiction person or place of the same kind is not.
        if fields.mark != Mark::Fiction || fields.kind != entry.kind {
            entry.world_item = None;
        }
        entry.mark = fields.mark;
        entry.kind = fields.kind;
        entry.name = fields.name;
        entry.when = fields.when;
        entry.text = fields.text;
        entry.origin = EntryOrigin::Typed;
        entry.state = EntryState::Confirmed;
        entry.sources.retain(EntrySource::was_read);
        entry.sources.extend(fields.address.map(EntrySource::typed));
        entry.changed_at = now;
        Ok(())
    }

    /// Sets an entry's state.
    pub fn set_state(
        &mut self,
        id: DossierEntryId,
        state: EntryState,
        now: SystemTime,
    ) -> Result<(), DossierError> {
        if state != EntryState::Rejected {
            self.room_for(id)?;
        }
        let entry = self.entry_mut(id)?;
        if entry.state != state {
            entry.state = state;
            entry.changed_at = now;
        }
        // An entry brought back from rejected holds its mark again: the
        // mark may have been switched off meanwhile.
        if state != EntryState::Rejected {
            let mark = entry.mark;
            self.marks = self.marks.with(mark, true);
        }
        Ok(())
    }

    /// Links an entry to the World item it was saved as (#437).
    pub fn link_world_item(
        &mut self,
        id: DossierEntryId,
        item: Option<WorldItemId>,
    ) -> Result<(), DossierError> {
        self.entry_mut(id)?.world_item = item;
        Ok(())
    }

    /// Deletes an entry for good: a later run may bring it back.
    pub fn delete(&mut self, id: DossierEntryId) -> Result<(), DossierError> {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        if self.entries.len() == before {
            return Err(DossierError::EntryNotFound);
        }
        Ok(())
    }

    /// Confirms every waiting entry but the facts and myths that hold a
    /// digit and those `flagged`, which stay for one by one.
    pub fn confirm_all_waiting(
        &mut self,
        now: SystemTime,
        flagged: impl Fn(DossierEntryId) -> bool,
    ) -> ConfirmedAll {
        let mut done = ConfirmedAll::default();
        for entry in &mut self.entries {
            if entry.state != EntryState::Suggested {
                continue;
            }
            if flagged(entry.id) {
                done.flagged += 1;
            } else if entry.checks_numbers() {
                done.skipped += 1;
            } else {
                entry.state = EntryState::Confirmed;
                entry.changed_at = now;
                done.confirmed += 1;
            }
        }
        done
    }

    /// What the entry may be saved to the World as (#437): its
    /// [`DossierEntry::world_kind`], while its name holds none of the
    /// dossier's real people's names, so a character invented with a real
    /// person's name is never drawn as one.
    pub fn world_kind_of(&self, entry: DossierEntryId) -> Option<WorldKind> {
        let entry = self.entry(entry)?;
        let kind = entry.world_kind()?;
        let name = entry.name.as_deref()?;
        self.real_people().named_in(name).is_none().then_some(kind)
    }

    /// The names of its real people, rejected entries aside.
    pub fn real_people(&self) -> RealPeople {
        RealPeople::new(
            self.entries
                .iter()
                .filter(|entry| entry.state != EntryState::Rejected && entry.is_real_person())
                .filter_map(|entry| entry.name.clone())
                .collect(),
        )
    }

    /// The confirmed entries of `mark`, in order, under the fixed line
    /// that says how to use them; `None` when there are none.
    fn confirmed_group(&self, mark: Mark) -> Option<String> {
        let lines: Vec<String> = self
            .ordered()
            .into_iter()
            .filter(|entry| entry.mark == mark && entry.state == EntryState::Confirmed)
            .map(DossierEntry::prompt_line)
            .collect();
        (!lines.is_empty()).then(|| format!("{}:\n{}", mark.prompt_heading(), lines.join("\n")))
    }

    /// What `{{dossier}}` holds for `used`: the confirmed entries grouped
    /// by mark, each group under the fixed line that says how to use it;
    /// for the scene plan, the rule on real people first when the dossier
    /// holds one. `None` when there is nothing to say.
    pub fn prompt_text(&self, used: DossierUse) -> Option<String> {
        let mut parts: Vec<String> = Mark::ALL
            .into_iter()
            .filter_map(|mark| self.confirmed_group(mark))
            .collect();
        // Nothing confirmed: nothing at all, so a video sends what it
        // sent without a dossier.
        if parts.is_empty() {
            return None;
        }
        if used == DossierUse::ScenePlan && !self.real_people().is_empty() {
            parts.insert(0, REAL_PEOPLE_RULE.to_owned());
        }
        Some(parts.join("\n\n"))
    }
}

/// The base letters of Latin Extended-A (U+0100 to U+017F), in order:
/// what each letter is without its accent or stroke.
const LATIN_EXTENDED_A: &[u8; 128] = b"aaaaaaccccccccddddeeeeeeeeeegggggggghhhhiiiiiiiiiiiijjkkkllllllllllnnnnnnnnnoooooooorrrrrrssssssssttttttuuuuuuuuuuuuwwyyyzzzzzzs";

/// `c`, lowercase, as the plain letters a name is matched on: accents,
/// strokes and combining marks dropped (Kōji is koji, Wałęsa is walesa,
/// Straße is strasse), and anything else that is not a letter or a digit
/// a space.
fn fold_name_char(c: char, into: &mut String) {
    if ('\u{0300}'..='\u{036f}').contains(&c) {
        return;
    }
    let base = match c {
        '\u{0100}'..='\u{017f}' => char::from(LATIN_EXTENDED_A[c as usize - 0x100]),
        'ø' => 'o',
        'æ' => {
            into.push_str("ae");
            return;
        }
        'ß' => {
            into.push_str("ss");
            return;
        }
        'þ' => {
            into.push_str("th");
            return;
        }
        'ð' => 'd',
        'ș' => 's',
        'ț' => 't',
        other => crate::narration::fold_accent(other).unwrap_or(' '),
    };
    into.push(if base.is_alphanumeric() { base } else { ' ' });
}

/// The words of `text` for matching names: lowercase letters and digits,
/// accents dropped, split at everything else.
fn name_words(text: &str) -> Vec<String> {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        fold_name_char(c, &mut folded);
    }
    folded.split_whitespace().map(str::to_owned).collect()
}

/// The names of a dossier's real people, which no prompt for a model that
/// draws or animates may hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RealPeople {
    names: Vec<String>,
}

impl RealPeople {
    pub fn new(names: Vec<String>) -> Self {
        Self { names }
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The first real person `prompt` names, as whole words, ignoring case
    /// and accents.
    pub fn named_in(&self, prompt: &str) -> Option<&str> {
        if self.names.is_empty() {
            return None;
        }
        let words = name_words(prompt);
        self.names
            .iter()
            .find(|name| {
                let name = name_words(name);
                !name.is_empty() && words.windows(name.len()).any(|run| run == name.as_slice())
            })
            .map(String::as_str)
    }

    /// The first real person any of `prompts` names.
    pub fn named_in_any<'a>(&self, prompts: impl IntoIterator<Item = &'a str>) -> Option<&str> {
        prompts.into_iter().find_map(|prompt| self.named_in(prompt))
    }
}

/// Where dossiers are kept.
pub trait DossierRepository: Send + Sync {
    /// The video's dossier; `None` while it has none.
    fn dossier(&self, project: VideoProjectId) -> Result<Option<Dossier>, RepositoryError>;

    /// Saves the dossier whole: its marks and every entry.
    fn save_dossier(&self, dossier: &Dossier) -> Result<(), RepositoryError>;

    /// The dossier check of one of the video's scripts (#438): the
    /// current one or the one waiting for review; `None` until checked.
    fn dossier_check(
        &self,
        project: VideoProjectId,
        of: CheckedScript,
    ) -> Result<Option<DossierCheck>, RepositoryError>;

    /// Saves a check whole, in place of that script's earlier one.
    fn save_dossier_check(&self, check: &DossierCheck) -> Result<(), RepositoryError>;

    /// Drops the check of one of the video's scripts.
    fn drop_dossier_check(
        &self,
        project: VideoProjectId,
        of: CheckedScript,
    ) -> Result<(), RepositoryError>;

    /// Makes the check of the script waiting for review the current
    /// script's, once that script is accepted; the current script's
    /// earlier check goes.
    fn accept_dossier_check(&self, project: VideoProjectId) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn draft(mark: Mark, kind: EntryKind, name: &str, text: &str) -> EntryDraft {
        EntryDraft {
            mark,
            kind,
            name: name.to_owned(),
            when: String::new(),
            text: text.to_owned(),
            address: String::new(),
        }
    }

    fn fields(mark: Mark, kind: EntryKind, name: &str, text: &str) -> EntryFields {
        draft(mark, kind, name, text).check().unwrap()
    }

    fn facts() -> Dossier {
        Dossier::new(VideoProjectId::new(), Marks::of(&[Mark::Fact]), at(0)).unwrap()
    }

    fn suggested(mark: Mark, kind: EntryKind, name: Option<&str>, text: &str) -> DossierEntry {
        DossierEntry {
            id: DossierEntryId::new(),
            mark,
            kind,
            name: name.map(str::to_owned),
            when: None,
            text: text.to_owned(),
            arrived: String::new(),
            origin: EntryOrigin::Model,
            state: EntryState::Suggested,
            sources: vec![EntrySource {
                address: "https://example.org/history".to_owned(),
                title: "History".to_owned(),
                read_at: Some(at(1)),
            }],
            world_item: None,
            added_at: at(1),
            changed_at: at(1),
        }
    }

    #[test]
    fn marks_are_stored_as_codes_and_a_dossier_needs_one() {
        let marks = Marks::of(&[Mark::Fact, Mark::Fiction]);
        assert_eq!(marks.codes(), "fact,fiction");
        assert_eq!(Marks::from_codes("fact,fiction"), marks);
        assert_eq!(Marks::from_codes("fact,unknown"), Marks::of(&[Mark::Fact]));
        assert!(marks.is_dramatized());
        assert!(!Marks::of(&[Mark::Fact, Mark::Myth]).is_dramatized());
        assert_eq!(
            Dossier::new(VideoProjectId::new(), Marks::default(), at(0)),
            Err(DossierError::NoMarks)
        );
    }

    #[test]
    fn a_typed_entry_is_checked_and_keeps_only_what_its_kind_has() {
        let mut typed = draft(Mark::Fact, EntryKind::Point, "Ignored", "  A point.  ");
        typed.when = "1985".to_owned();
        let checked = typed.check().unwrap();
        assert_eq!(checked.text, "A point.");
        assert_eq!(checked.name, None);
        assert_eq!(checked.when, None);

        let person = draft(Mark::Fact, EntryKind::Person, " ", "Designed the game.");
        assert_eq!(person.check(), Err(vec![EntryFieldError::NameRequired]));

        let mut long = draft(
            Mark::Myth,
            EntryKind::Event,
            &"n".repeat(ENTRY_NAME_MAX + 1),
            &"é".repeat(ENTRY_TEXT_MAX + 1),
        );
        long.when = "w".repeat(ENTRY_WHEN_MAX + 1);
        long.address = "ftp://example.org".to_owned();
        assert_eq!(
            long.check(),
            Err(vec![
                EntryFieldError::TextTooLong,
                EntryFieldError::NameTooLong,
                EntryFieldError::WhenTooLong,
                EntryFieldError::AddressInvalid,
            ])
        );
        // Characters, not bytes.
        let accents = draft(
            Mark::Fact,
            EntryKind::Thing,
            "",
            &"é".repeat(ENTRY_TEXT_MAX),
        );
        assert!(accents.check().is_ok());
        assert_eq!(
            draft(Mark::Fact, EntryKind::Thing, "", " ").check(),
            Err(vec![EntryFieldError::TextRequired])
        );
    }

    #[test]
    fn only_web_addresses_open() {
        assert!(is_web_address("https://en.wikipedia.org/wiki/Mario"));
        assert!(is_web_address("HTTP://example.org"));
        for bad in [
            "javascript:alert(1)",
            "file:///C:/x",
            "https://",
            "example.org",
            "https://exa mple.org",
        ] {
            assert!(!is_web_address(bad), "{bad}");
        }
    }

    #[test]
    fn a_typed_entry_is_confirmed_at_once_and_switches_its_mark_on() {
        let mut dossier = facts();
        let id = dossier
            .add_typed(
                fields(Mark::Fiction, EntryKind::Place, "Mushroom Hall", "A hall."),
                at(2),
            )
            .unwrap();
        let entry = dossier.entry(id).unwrap();
        assert_eq!(entry.state, EntryState::Confirmed);
        assert_eq!(entry.origin, EntryOrigin::Typed);
        assert!(dossier.marks().fiction);
    }

    #[test]
    fn a_mark_in_use_cannot_be_switched_off_and_one_always_stays() {
        let mut dossier = facts();
        dossier
            .add_typed(fields(Mark::Fact, EntryKind::Point, "", "A point."), at(2))
            .unwrap();
        assert_eq!(
            dossier.set_marks(Marks::of(&[Mark::Myth])),
            Err(DossierError::MarkInUse(Mark::Fact))
        );
        assert_eq!(
            dossier.set_marks(Marks::default()),
            Err(DossierError::NoMarks)
        );
        // Rejected entries do not hold their mark.
        let id = dossier.entries()[0].id;
        dossier.set_state(id, EntryState::Rejected, at(3)).unwrap();
        dossier.set_marks(Marks::of(&[Mark::Myth])).unwrap();
        assert_eq!(dossier.marks(), Marks::of(&[Mark::Myth]));
    }

    #[test]
    fn editing_a_models_entry_makes_it_the_users_and_confirmed() {
        let mut dossier = facts();
        let entry = suggested(
            Mark::Fact,
            EntryKind::Work,
            Some("Game"),
            "Came out in 1985.",
        );
        let id = entry.id;
        dossier.add_suggested(entry).unwrap();
        let mut changed = draft(Mark::Fact, EntryKind::Work, "Game", "Came out in 1986.");
        changed.address = "https://example.org/mine".to_owned();
        dossier.edit(id, changed.check().unwrap(), at(5)).unwrap();
        let entry = dossier.entry(id).unwrap();
        assert_eq!(entry.state, EntryState::Confirmed);
        assert_eq!(entry.origin, EntryOrigin::Typed);
        assert_eq!(entry.text, "Came out in 1986.");
        // It keeps the text it arrived with, and the page it was read on.
        assert_eq!(entry.arrived, "Came out in 1985.");
        assert_eq!(entry.sources.len(), 2);
        assert!(entry.sources[0].was_read());
        assert_eq!(
            EntryDraft::of(entry).address,
            "https://example.org/mine".to_owned()
        );
        // Editing again replaces the pasted address and keeps the read one.
        dossier
            .edit(
                id,
                fields(Mark::Fact, EntryKind::Work, "Game", "Again."),
                at(6),
            )
            .unwrap();
        assert_eq!(dossier.entry(id).unwrap().sources.len(), 1);
    }

    #[test]
    fn confirm_all_waiting_skips_facts_and_myths_with_digits() {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth, Mark::Fiction]),
            at(0),
        )
        .unwrap();
        let entries = [
            suggested(
                Mark::Fact,
                EntryKind::Point,
                None,
                "Sold 40 million copies.",
            ),
            suggested(
                Mark::Myth,
                EntryKind::Point,
                None,
                "A cartridge holds 3 secrets.",
            ),
            suggested(
                Mark::Fiction,
                EntryKind::Point,
                None,
                "The 7 keys open the hall.",
            ),
            suggested(Mark::Fact, EntryKind::Point, None, "It is a platform game."),
            DossierEntry {
                when: Some("1985".to_owned()),
                ..suggested(Mark::Fact, EntryKind::Event, Some("Launch"), "It launched.")
            },
        ];
        for entry in entries {
            dossier.add_suggested(entry).unwrap();
        }
        let done = dossier.confirm_all_waiting(at(9), |_| false);
        assert_eq!(
            done,
            ConfirmedAll {
                confirmed: 2,
                skipped: 3,
                flagged: 0
            }
        );
        let states: Vec<EntryState> = dossier.entries().iter().map(|e| e.state).collect();
        assert_eq!(
            states,
            [
                EntryState::Suggested,
                EntryState::Suggested,
                EntryState::Confirmed,
                EntryState::Confirmed,
                EntryState::Suggested,
            ]
        );
    }

    #[test]
    fn a_dossier_holds_two_hundred_entries_rejected_ones_aside() {
        let mut dossier = facts();
        for n in 0..MAX_DOSSIER_ENTRIES {
            dossier
                .add_typed(
                    fields(Mark::Fact, EntryKind::Point, "", &format!("P{n}")),
                    at(1),
                )
                .unwrap();
        }
        let more = fields(Mark::Fact, EntryKind::Point, "", "One more.");
        assert_eq!(
            dossier.add_typed(more.clone(), at(2)),
            Err(DossierError::Full)
        );
        let first = dossier.entries()[0].id;
        dossier
            .set_state(first, EntryState::Rejected, at(3))
            .unwrap();
        dossier.add_typed(more, at(4)).unwrap();
        // The rejected one cannot come back while the dossier is full.
        assert_eq!(
            dossier.set_state(first, EntryState::Confirmed, at(5)),
            Err(DossierError::Full)
        );
        assert_eq!(
            dossier.edit(first, fields(Mark::Fact, EntryKind::Point, "", "X"), at(5)),
            Err(DossierError::Full)
        );
        assert!(
            dossier
                .add_suggested(suggested(Mark::Fact, EntryKind::Point, None, "S"))
                .is_err()
        );
    }

    #[test]
    fn deleting_takes_the_entry_out_for_good() {
        let mut dossier = facts();
        let id = dossier
            .add_typed(fields(Mark::Fact, EntryKind::Point, "", "A point."), at(1))
            .unwrap();
        dossier.delete(id).unwrap();
        assert!(dossier.entries().is_empty());
        assert_eq!(dossier.delete(id), Err(DossierError::EntryNotFound));
    }

    #[test]
    fn entries_are_ordered_by_mark_then_kind_and_events_by_when() {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth]),
            at(0),
        )
        .unwrap();
        let event = |when: &str, text: &str| {
            let mut typed = draft(Mark::Fact, EntryKind::Event, "", text);
            typed.when = when.to_owned();
            typed.check().unwrap()
        };
        for typed in [
            fields(Mark::Myth, EntryKind::Point, "", "A rumour."),
            fields(Mark::Fact, EntryKind::Person, "Ana", "A person."),
            event("the early days", "No year."),
            event("1990", "Later."),
            event("c. 1985", "Earlier."),
            event("300 BC", "Long before."),
        ] {
            dossier.add_typed(typed, at(1)).unwrap();
        }
        let texts: Vec<&str> = dossier.ordered().iter().map(|e| e.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Long before.",
                "Earlier.",
                "Later.",
                "No year.",
                "A person.",
                "A rumour."
            ]
        );
    }

    #[test]
    fn only_confirmed_entries_reach_a_prompt_under_their_marks_lines() {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth, Mark::Fiction]),
            at(0),
        )
        .unwrap();
        assert_eq!(dossier.prompt_text(DossierUse::Script), None);
        let mut launch = draft(Mark::Fact, EntryKind::Event, "Launch", "The game came out.");
        launch.when = "1985".to_owned();
        dossier.add_typed(launch.check().unwrap(), at(1)).unwrap();
        dossier
            .add_typed(
                fields(Mark::Myth, EntryKind::Thing, "Cartridge", "Hides a level."),
                at(1),
            )
            .unwrap();
        dossier
            .add_typed(
                fields(Mark::Fiction, EntryKind::Point, "", "Toads can fly."),
                at(1),
            )
            .unwrap();
        dossier
            .add_suggested(suggested(Mark::Fact, EntryKind::Point, None, "Waiting."))
            .unwrap();
        let rejected = suggested(Mark::Fact, EntryKind::Point, None, "Rejected.");
        let rejected_id = rejected.id;
        dossier.add_suggested(rejected).unwrap();
        dossier
            .set_state(rejected_id, EntryState::Rejected, at(2))
            .unwrap();
        assert_eq!(
            dossier.prompt_text(DossierUse::Script).unwrap(),
            "Facts: state these as fact:\n- Event, Launch (1985): The game came out.\n\n\
             Myths and legends: tell these as a legend or a claim, never as fact:\n\
             - Thing, Cartridge: Hides a level.\n\n\
             Fiction: invented for this story; tell these as the story:\n- Point: Toads can fly."
        );
        // No real person: the plan reads the same.
        assert_eq!(
            dossier.prompt_text(DossierUse::ScenePlan),
            dossier.prompt_text(DossierUse::Script)
        );
    }

    #[test]
    fn the_planner_is_told_how_real_people_are_shown() {
        let mut dossier = facts();
        // Waiting, so not in the entries sent, but a real person all the same.
        dossier
            .add_suggested(suggested(
                Mark::Fact,
                EntryKind::Person,
                Some("Ana Lima"),
                "Designer.",
            ))
            .unwrap();
        // Nothing confirmed: nothing is sent, the rule included.
        assert_eq!(dossier.prompt_text(DossierUse::Script), None);
        assert_eq!(dossier.prompt_text(DossierUse::ScenePlan), None);
        dossier
            .add_typed(
                fields(Mark::Fact, EntryKind::Place, "Kyoto", "Where it began."),
                at(1),
            )
            .unwrap();
        let plan = dossier.prompt_text(DossierUse::ScenePlan).unwrap();
        assert!(plan.starts_with(REAL_PEOPLE_RULE));
        assert!(plan.contains("Kyoto"));
        assert!(!plan.contains("Ana Lima"));
        assert!(
            !dossier
                .prompt_text(DossierUse::Script)
                .unwrap()
                .contains(REAL_PEOPLE_RULE)
        );
    }

    #[test]
    fn real_people_are_persons_marked_fact_or_myth_and_not_rejected() {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth, Mark::Fiction]),
            at(0),
        )
        .unwrap();
        for typed in [
            fields(Mark::Fact, EntryKind::Person, "Ada Harwick", "Designer."),
            fields(
                Mark::Myth,
                EntryKind::Person,
                "José Álvarez",
                "Said to have...",
            ),
            fields(
                Mark::Fiction,
                EntryKind::Person,
                "Captain Toad",
                "Invented.",
            ),
            fields(Mark::Fact, EntryKind::Place, "Kyoto", "A city."),
        ] {
            dossier.add_typed(typed, at(1)).unwrap();
        }
        let rejected = suggested(Mark::Fact, EntryKind::Person, Some("Rex Gone"), "No.");
        let rejected_id = rejected.id;
        dossier.add_suggested(rejected).unwrap();
        dossier
            .set_state(rejected_id, EntryState::Rejected, at(2))
            .unwrap();
        let people = dossier.real_people();
        assert_eq!(people.names(), ["Ada Harwick", "José Álvarez"]);
    }

    #[test]
    fn a_prompt_names_a_real_person_as_whole_words_ignoring_case_and_accents() {
        let people = RealPeople::new(vec!["Ada Harwick".to_owned(), "José Álvarez".to_owned()]);
        assert_eq!(
            people.named_in("A portrait of ADA  harwick's desk, 1985"),
            Some("Ada Harwick")
        );
        assert_eq!(
            people.named_in("jose alvarez at work"),
            Some("José Álvarez")
        );
        assert_eq!(
            people.named_in("Jose\u{301} A\u{301}lvarez smiles"),
            Some("José Álvarez")
        );
        let wider = RealPeople::new(vec!["Kōji Kondō".to_owned(), "Lech Wałęsa".to_owned()]);
        assert_eq!(wider.named_in("Koji Kondo at a piano"), Some("Kōji Kondō"));
        assert_eq!(wider.named_in("lech walesa speaks"), Some("Lech Wałęsa"));
        // A part of a name, or a longer word, is not the name.
        assert_eq!(people.named_in("Harwick's studio"), None);
        assert_eq!(people.named_in("AdaHarwick"), None);
        assert_eq!(people.named_in("a designer at his desk"), None);
        assert_eq!(
            people.named_in_any(["a desk", "Ada Harwick waves"]),
            Some("Ada Harwick")
        );
        assert_eq!(RealPeople::default().named_in("anything"), None);
    }

    #[test]
    fn numbers_ask_to_be_checked_on_facts_and_myths_only() {
        let fact = suggested(Mark::Fact, EntryKind::Point, None, "Sold 40 million.");
        assert!(fact.checks_numbers());
        let fiction = suggested(Mark::Fiction, EntryKind::Point, None, "7 keys.");
        assert!(!fiction.checks_numbers());
        let named = suggested(Mark::Myth, EntryKind::Work, Some("Game 2"), "A sequel.");
        assert!(named.checks_numbers());
        let plain = suggested(Mark::Fact, EntryKind::Point, None, "A platform game.");
        assert!(!plain.checks_numbers());
    }

    #[test]
    fn an_entry_brought_back_from_rejected_holds_its_mark_again() {
        let mut dossier = Dossier::new(
            VideoProjectId::new(),
            Marks::of(&[Mark::Fact, Mark::Myth]),
            at(0),
        )
        .unwrap();
        let id = dossier
            .add_typed(fields(Mark::Fact, EntryKind::Point, "", "A fact."), at(1))
            .unwrap();
        dossier.set_state(id, EntryState::Rejected, at(2)).unwrap();
        dossier.set_marks(Marks::of(&[Mark::Myth])).unwrap();
        dossier.set_state(id, EntryState::Confirmed, at(3)).unwrap();
        assert!(dossier.marks().uses(Mark::Fact));
        dossier
            .set_marks(dossier.marks().with(Mark::Fiction, true))
            .unwrap();
    }

    #[test]
    fn events_before_the_common_era_come_first() {
        assert_eq!(when_order(Some("300 BC")), Some(-300));
        assert_eq!(when_order(Some("300BC")), Some(-300));
        assert_eq!(when_order(Some("44 a. C.")), Some(-44));
        assert_eq!(when_order(Some("200 a.e.c.")), Some(-200));
        assert_eq!(when_order(Some("1990 across Europe")), Some(1990));
        assert_eq!(when_order(Some("August 1993")), Some(1993));
        assert_eq!(when_order(Some("no date")), None);
    }
}
