//! Researching a dossier (#436, docs/spec/dossier.md, ADR-0055): how far a
//! run goes, which focus each of its passes takes, the questions and media
//! terms its planning call leaves on the dossier, and how the entries its
//! writing call wrote are taken in. Bardo, not the model, decides what an
//! entry's sources are worth: a fact or a myth that names no page the run
//! read is dropped, and nothing a model wrote replaces what the dossier
//! holds.

use std::time::SystemTime;

use super::{
    Dossier, DossierEntry, DossierEntryId, DossierError, EntryDraft, EntryKind, EntryOrigin,
    EntrySource, EntryState, MAX_DOSSIER_ENTRIES, Mark, name_words,
};
use crate::PageRead;
use crate::product_sheet::page_key;

/// The longest a question may be, in characters.
pub const QUESTION_MAX: usize = 200;

/// How many questions a dossier holds, researched ones included.
pub const MAX_DOSSIER_QUESTIONS: usize = 30;

/// How many questions one planning call may add.
pub const PLANNED_QUESTIONS: usize = 5;

/// How many media terms one planning call may add.
pub const PLANNED_TERMS: usize = 12;

/// How many media terms a dossier holds.
pub const MAX_MEDIA_TERMS: usize = 60;

/// The longest a media term may be, in characters.
pub const MEDIA_TERM_MAX: usize = 80;

/// The longest what a media term should show may be, in characters.
pub const MEDIA_TERM_SHOWS_MAX: usize = 200;

/// The longest instruction a run may be given, in characters.
pub const FOCUS_INSTRUCTION_MAX: usize = 300;

/// How far a research goes, in passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ResearchDepth {
    /// One pass.
    Quick,
    /// Three passes.
    #[default]
    Full,
    /// Six passes.
    Exhaustive,
}

impl ResearchDepth {
    pub const ALL: [ResearchDepth; 3] = [
        ResearchDepth::Quick,
        ResearchDepth::Full,
        ResearchDepth::Exhaustive,
    ];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            ResearchDepth::Quick => "quick",
            ResearchDepth::Full => "full",
            ResearchDepth::Exhaustive => "exhaustive",
        }
    }

    /// The depth `code` names; `None` for a code this version does not
    /// know.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|depth| depth.code() == code)
    }

    /// The depth `code` names, or the default.
    pub fn from_code_or_default(code: &str) -> Self {
        Self::from_code(code).unwrap_or_default()
    }

    /// How many passes a run of this depth makes at most.
    pub fn passes(self) -> usize {
        match self {
            ResearchDepth::Quick => 1,
            ResearchDepth::Full => 3,
            ResearchDepth::Exhaustive => 6,
        }
    }
}

/// What one pass researches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    /// The instruction the run was given.
    Instruction,
    /// The topic as a whole.
    Overview,
    /// The legends, rumours and disputed claims of the topic.
    Legends,
    /// One of the dossier's questions, by its text.
    Question(String),
}

impl Focus {
    /// Stable code of its kind, used in a job's checkpoint.
    pub fn code(&self) -> &'static str {
        match self {
            Focus::Instruction => "instruction",
            Focus::Overview => "overview",
            Focus::Legends => "legends",
            Focus::Question(_) => "question",
        }
    }

    /// The focus a code and, for a question, its text name.
    pub fn from_code(code: &str, question: Option<&str>) -> Option<Self> {
        Some(match code {
            "instruction" => Focus::Instruction,
            "overview" => Focus::Overview,
            "legends" => Focus::Legends,
            "question" => Focus::Question(question?.to_owned()),
            _ => return None,
        })
    }

    fn is(&self, other: &Focus) -> bool {
        match (self, other) {
            (Focus::Question(a), Focus::Question(b)) => entry_key(a) == entry_key(b),
            _ => self == other,
        }
    }
}

/// The focus of a run's next pass, after the passes it made took `taken`:
/// the instruction first when the run has one, else the overview; then the
/// overview if no pass took it, the legends when the video uses myths, and
/// the dossier's `open` questions in order. `None` when no focus is left:
/// the run writes from the passes it made.
pub fn next_focus(
    taken: &[Focus],
    instruction: bool,
    legends: bool,
    open: &[&str],
) -> Option<Focus> {
    let took = |focus: &Focus| taken.iter().any(|done| done.is(focus));
    if taken.is_empty() {
        return Some(if instruction {
            Focus::Instruction
        } else {
            Focus::Overview
        });
    }
    if !took(&Focus::Overview) {
        return Some(Focus::Overview);
    }
    if legends && !took(&Focus::Legends) {
        return Some(Focus::Legends);
    }
    open.iter()
        .map(|question| Focus::Question((*question).to_owned()))
        .find(|focus| !took(focus))
}

/// Something a research left unclear, disputed or worth a closer look.
/// Later passes take open questions in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierQuestion {
    pub text: String,
    /// A pass researched it.
    pub done: bool,
}

/// What a dossier asks the media banks for: a short search term in
/// English, with what it should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTerm {
    pub term: String,
    pub shows: String,
}

/// An entry as a writing call answered it, before Bardo takes it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenEntry {
    pub mark: Mark,
    pub kind: EntryKind,
    pub name: Option<String>,
    pub when: Option<String>,
    pub text: String,
    /// The addresses the answer says it came from.
    pub sources: Vec<String>,
}

/// What taking a writing call's entries in did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TakenIn {
    /// Added, waiting for the user.
    pub added: usize,
    /// Already on the dossier, in whatever state: not added again.
    pub known: usize,
    /// Left out: a fact or a myth that named no page the run read, a mark
    /// the video does not use, or an entry that breaks an entry's rules.
    pub dropped: usize,
    /// Left out because the dossier was full.
    pub over: usize,
}

/// What two entries are compared on: their letters and digits, ignoring
/// case, accents, spaces and punctuation.
pub fn entry_key(text: &str) -> String {
    name_words(text).concat()
}

/// The top-level domains a word without a scheme or a path is taken for
/// an address with. A word like `Node.js` or `e.g.` stays.
const ADDRESS_ENDINGS: &[&str] = &[
    "com", "org", "net", "edu", "gov", "mil", "int", "info", "io", "co", "app", "dev", "biz",
    "wiki", "news", "me", "tv", "fm", "ly", "ai", "site", "online", "xyz", "top", "blog", "tech",
    "store", "shop", "art", "club", "space", "live", "media", "link", "page", "museum", "us", "uk",
    "de", "fr", "es", "it", "nl", "pt", "br", "jp", "cn", "ru", "in", "au", "ca", "mx", "ar", "ch",
    "se", "no", "pl", "eu", "kr",
];

/// Whether `word` reads as a web address: with a scheme, starting with
/// `www.` or `localhost`, an IPv4 address, a host followed by a path, a
/// query, a fragment or a port, or a host ending in a common top-level
/// domain. Punctuation around it or inside it (brackets, quotes, guillemets,
/// an ellipsis, a comma before the next word, a full stop of any script, a
/// possessive `'s`) does not hide it, and neither does a protocol-relative
/// `//` or a user name before an `@` with a path after the host.
fn is_address_word(word: &str) -> bool {
    word.split(|c: char| {
        !(c.is_alphanumeric()
            || matches!(
                c,
                '.' | '/'
                    | ':'
                    | '?'
                    | '#'
                    | '@'
                    | '-'
                    | '_'
                    | '~'
                    | '%'
                    | '='
                    | '&'
                    | '+'
                    | '\''
                    | '’'
            ))
    })
    .any(is_address_part)
}

/// [`is_address_word`] for one run of characters an address may hold.
fn is_address_part(part: &str) -> bool {
    let lower = part.to_lowercase();
    let lower = lower
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '/');
    let lower = lower
        .strip_suffix("'s")
        .or_else(|| lower.strip_suffix("’s"))
        .unwrap_or(lower);
    if lower.contains(":/") || lower.starts_with("www.") {
        return true;
    }
    if lower == "localhost" || lower.starts_with("localhost:") || lower.starts_with("localhost/") {
        return true;
    }
    // A user name before the host hides nothing when a path, a port, a
    // query or a fragment follows; an e-mail address alone stays.
    let lower = match lower.split_once('@') {
        Some((user, rest)) if !user.contains('/') && rest.contains(['/', ':', '?', '#']) => rest,
        _ => lower,
    };
    let (host, has_more) = match lower.find(['/', '?', '#', ':']) {
        Some(at) => (&lower[..at], true),
        None => (lower, false),
    };
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() == 4
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 3 && part.chars().all(|c| c.is_ascii_digit())
        })
    {
        return true;
    }
    let Some((name, ending)) = host.rsplit_once('.') else {
        return false;
    };
    let host_like = !name.is_empty()
        && !host.contains('@')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '.')
        && (2..=24).contains(&ending.len())
        && ending.chars().all(|c| c.is_ascii_alphabetic());
    host_like && (has_more || ADDRESS_ENDINGS.contains(&ending))
}

/// Whether `text` names the page at `url`: one of its words, set apart by
/// spaces, brackets or quotes and with the punctuation after it aside, is
/// that address as pages are matched (scheme, `www.`, fragment and a last
/// slash aside). A longer address that only starts with `url` does not
/// name it.
pub fn names_address(text: &str, url: &str) -> bool {
    let key = page_key(url);
    if key.is_empty() {
        return false;
    }
    text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '<' | '>' | '"' | '\'' | '[' | ']' | '{' | '}' | '`' | '|'
            )
            || matches!(c, '“' | '”' | '‘' | '’' | '«' | '»')
    })
    .map(bare_address)
    .filter(|word| word.contains('.') && word.contains('/'))
    .any(|word| page_key(word) == key)
}

/// `word` without the punctuation and the brackets a sentence put around
/// an address. A bracket that closes one the address opened is its own
/// (`https://doi.org/10.1016/0012-821x(94)90186-4`).
fn bare_address(word: &str) -> &str {
    let mut word = word.trim_start_matches('(');
    loop {
        let trimmed = word.trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_']);
        let opened = trimmed.matches('(').count();
        let closed = trimmed.matches(')').count();
        let trimmed = if closed > opened {
            trimmed.strip_suffix(')').unwrap_or(trimmed)
        } else {
            trimmed
        };
        if trimmed.len() == word.len() {
            return word;
        }
        word = trimmed;
    }
}

/// `text` with every web address taken out, on one line: an address in a
/// pass's prompt is one the provider may fetch.
pub fn take_out_web_addresses(text: &str) -> String {
    text.split_whitespace()
        .filter(|word| !is_address_word(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A question as the dossier keeps it: addresses out, on one line, within
/// its length.
fn checked_question(text: &str) -> Result<String, DossierError> {
    let text = take_out_web_addresses(text);
    if text.is_empty() {
        return Err(DossierError::QuestionEmpty);
    }
    if text.chars().count() > QUESTION_MAX {
        return Err(DossierError::QuestionTooLong);
    }
    Ok(text)
}

/// A media term the user typed, and what it shows, web addresses out.
fn checked_term(term: &str, shows: &str) -> Result<MediaTerm, DossierError> {
    let term = take_out_web_addresses(term);
    let shows = take_out_web_addresses(shows);
    if entry_key(&term).is_empty() {
        return Err(DossierError::TermEmpty);
    }
    if term.chars().count() > MEDIA_TERM_MAX || shows.chars().count() > MEDIA_TERM_SHOWS_MAX {
        return Err(DossierError::TermTooLong);
    }
    Ok(MediaTerm { term, shows })
}

impl Dossier {
    /// Adds a media term the user typed, last.
    pub fn add_media_term(&mut self, term: &str, shows: &str) -> Result<(), DossierError> {
        let term = checked_term(term, shows)?;
        if self.media_terms.len() >= MAX_MEDIA_TERMS {
            return Err(DossierError::TermsFull);
        }
        let key = entry_key(&term.term);
        if self
            .media_terms
            .iter()
            .any(|held| entry_key(&held.term) == key)
        {
            return Err(DossierError::TermKnown);
        }
        self.media_terms.push(term);
        Ok(())
    }

    /// Changes a media term and what it shows.
    pub fn edit_media_term(
        &mut self,
        index: usize,
        term: &str,
        shows: &str,
    ) -> Result<(), DossierError> {
        let term = checked_term(term, shows)?;
        if index >= self.media_terms.len() {
            return Err(DossierError::TermNotFound);
        }
        let key = entry_key(&term.term);
        if self
            .media_terms
            .iter()
            .enumerate()
            .any(|(at, held)| at != index && entry_key(&held.term) == key)
        {
            return Err(DossierError::TermKnown);
        }
        self.media_terms[index] = term;
        Ok(())
    }

    pub fn remove_media_term(&mut self, index: usize) -> Result<(), DossierError> {
        if index >= self.media_terms.len() {
            return Err(DossierError::TermNotFound);
        }
        self.media_terms.remove(index);
        Ok(())
    }

    /// The questions, in the order later passes take them.
    pub fn questions(&self) -> &[DossierQuestion] {
        &self.questions
    }

    /// The questions no pass took yet, in order.
    pub fn open_questions(&self) -> Vec<&str> {
        self.questions
            .iter()
            .filter(|question| !question.done)
            .map(|question| question.text.as_str())
            .collect()
    }

    /// The media terms, in the order they were added.
    pub fn media_terms(&self) -> &[MediaTerm] {
        &self.media_terms
    }

    /// Adds a question the user typed, last.
    pub fn add_question(&mut self, text: &str) -> Result<(), DossierError> {
        let text = checked_question(text)?;
        if self.questions.len() >= MAX_DOSSIER_QUESTIONS {
            return Err(DossierError::QuestionsFull);
        }
        self.questions.push(DossierQuestion { text, done: false });
        Ok(())
    }

    /// Changes a question's text: it is open again, for a later pass.
    pub fn edit_question(&mut self, index: usize, text: &str) -> Result<(), DossierError> {
        let text = checked_question(text)?;
        let question = self
            .questions
            .get_mut(index)
            .ok_or(DossierError::QuestionNotFound)?;
        question.text = text;
        question.done = false;
        Ok(())
    }

    /// Moves a question to `to`: earlier ones are researched first.
    pub fn move_question(&mut self, index: usize, to: usize) -> Result<(), DossierError> {
        if index >= self.questions.len() || to >= self.questions.len() {
            return Err(DossierError::QuestionNotFound);
        }
        let question = self.questions.remove(index);
        self.questions.insert(to, question);
        Ok(())
    }

    pub fn remove_question(&mut self, index: usize) -> Result<(), DossierError> {
        if index >= self.questions.len() {
            return Err(DossierError::QuestionNotFound);
        }
        self.questions.remove(index);
        Ok(())
    }

    /// Marks the first open question that reads as `text` as researched.
    /// Returns whether one did.
    pub fn mark_question_done(&mut self, text: &str) -> bool {
        let key = entry_key(text);
        match self
            .questions
            .iter_mut()
            .find(|question| !question.done && entry_key(&question.text) == key)
        {
            Some(question) => {
                question.done = true;
                true
            }
            None => false,
        }
    }

    /// Takes a planning call's answer in: its first questions and media
    /// terms, web addresses out, each added once and within the dossier's
    /// room. Taking the same answer in twice adds nothing. Returns how many
    /// questions and terms were added.
    pub fn take_planned(
        &mut self,
        questions: &[String],
        terms: &[(String, String)],
    ) -> (usize, usize) {
        let mut added = (0, 0);
        for question in questions.iter().take(PLANNED_QUESTIONS) {
            let Ok(text) = checked_question(question) else {
                continue;
            };
            let key = entry_key(&text);
            if key.is_empty()
                || self.questions.len() >= MAX_DOSSIER_QUESTIONS
                || self
                    .questions
                    .iter()
                    .any(|held| entry_key(&held.text) == key)
            {
                continue;
            }
            self.questions.push(DossierQuestion { text, done: false });
            added.0 += 1;
        }
        for (term, shows) in terms.iter().take(PLANNED_TERMS) {
            let term = take_out_web_addresses(term);
            let shows = take_out_web_addresses(shows);
            let key = entry_key(&term);
            if key.is_empty()
                || term.chars().count() > MEDIA_TERM_MAX
                || shows.chars().count() > MEDIA_TERM_SHOWS_MAX
                || self.media_terms.len() >= MAX_MEDIA_TERMS
                || self
                    .media_terms
                    .iter()
                    .any(|held| entry_key(&held.term) == key)
            {
                continue;
            }
            self.media_terms.push(MediaTerm { term, shows });
            added.1 += 1;
        }
        added
    }

    /// Takes a writing call's entries in, every one waiting for the user.
    /// A fact or a myth keeps only the sources that are pages the run read
    /// (`pages`) and is dropped with none; fiction keeps none. An entry
    /// that reads as one the dossier holds, in any state, or as the text
    /// one arrived with, is not added again, so a rejected entry stays
    /// rejected and an edited one is not brought back. Pages the notes
    /// only cite from a search are dated `now`.
    pub fn take_written(
        &mut self,
        written: Vec<WrittenEntry>,
        pages: &[PageRead],
        now: SystemTime,
    ) -> TakenIn {
        let mut taken = TakenIn::default();
        for entry in written {
            if !self.marks.uses(entry.mark) {
                taken.dropped += 1;
                continue;
            }
            let draft = EntryDraft {
                mark: entry.mark,
                kind: entry.kind,
                name: entry.name.unwrap_or_default(),
                when: entry.when.unwrap_or_default(),
                text: entry.text,
                address: String::new(),
            };
            let Ok(fields) = draft.check() else {
                taken.dropped += 1;
                continue;
            };
            let mut sources: Vec<EntrySource> = Vec::new();
            if fields.mark != Mark::Fiction {
                for address in &entry.sources {
                    let key = page_key(address);
                    let Some(page) = pages.iter().find(|page| page_key(&page.url) == key) else {
                        continue;
                    };
                    if sources.iter().any(|held| held.address == page.url) {
                        continue;
                    }
                    sources.push(EntrySource {
                        address: page.url.clone(),
                        title: page.title.clone(),
                        read_at: Some(page.read_at.unwrap_or(now)),
                    });
                }
                if sources.is_empty() {
                    taken.dropped += 1;
                    continue;
                }
            }
            let key = entry_key(&fields.text);
            if self
                .entries
                .iter()
                .any(|held| entry_key(&held.text) == key || entry_key(&held.arrived) == key)
            {
                taken.known += 1;
                continue;
            }
            if self.kept() >= MAX_DOSSIER_ENTRIES {
                taken.over += 1;
                continue;
            }
            let added = self.add_suggested(DossierEntry {
                id: DossierEntryId::new(),
                mark: fields.mark,
                kind: fields.kind,
                name: fields.name,
                when: fields.when,
                text: fields.text.clone(),
                arrived: fields.text,
                origin: EntryOrigin::Model,
                state: EntryState::Suggested,
                sources,
                world_item: None,
                added_at: now,
                changed_at: now,
            });
            match added {
                Ok(()) => taken.added += 1,
                Err(_) => taken.over += 1,
            }
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn notes_name_an_address_only_as_a_whole_word() {
        use super::names_address;
        let url = "https://pmc.ncbi.nlm.nih.gov/articles/PMC123";
        assert!(names_address(&format!("The crater is dated ({url})."), url));
        assert!(names_address(
            "See https://PMC.ncbi.nlm.nih.gov/articles/PMC123/, then.",
            url
        ));
        assert!(names_address(
            "[source](http://www.pmc.ncbi.nlm.nih.gov/articles/PMC123#abstract)",
            url
        ));
        // A longer address, another page, or no address at all.
        assert!(!names_address(
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234",
            url
        ));
        assert!(!names_address(
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC123/figure",
            url
        ));
        assert!(!names_address("PMC123 is the paper.", url));
        // Brackets an address holds are its own; those around it are not.
        let doi = "https://doi.org/10.1016/0012-821x(94)90186-4";
        assert!(names_address(&format!("Dated there ({doi})."), doi));
        assert!(names_address(&format!("See “{doi}”, [paper]({doi})"), doi));
        assert!(!names_address("https://doi.org/10.1016/0012-821x", doi));
        assert!(!names_address(&format!("{url}(1)"), url));
        assert!(!names_address("anything", ""));
    }

    use std::time::Duration;

    use super::*;
    use crate::{EntryDraft, Marks, VideoProjectId};

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn dossier(marks: &[Mark]) -> Dossier {
        Dossier::new(VideoProjectId::new(), Marks::of(marks), at(0)).unwrap()
    }

    fn page(url: &str) -> PageRead {
        PageRead {
            url: url.to_owned(),
            title: format!("Title of {url}"),
            read_at: Some(at(5)),
        }
    }

    fn written(mark: Mark, text: &str, sources: &[&str]) -> WrittenEntry {
        WrittenEntry {
            mark,
            kind: EntryKind::Point,
            name: None,
            when: None,
            text: text.to_owned(),
            sources: sources.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn each_depth_makes_its_passes() {
        let passes: Vec<usize> = ResearchDepth::ALL.iter().map(|d| d.passes()).collect();
        assert_eq!(passes, [1, 3, 6]);
        assert_eq!(ResearchDepth::default(), ResearchDepth::Full);
        for depth in ResearchDepth::ALL {
            assert_eq!(ResearchDepth::from_code(depth.code()), Some(depth));
        }
        assert_eq!(
            ResearchDepth::from_code_or_default("bottomless"),
            ResearchDepth::Full
        );
    }

    #[test]
    fn passes_take_the_instruction_the_overview_the_legends_then_the_questions() {
        let questions = ["Who drew the cover?", "Why was it delayed?"];
        let mut taken = Vec::new();
        let mut order = Vec::new();
        while let Some(focus) = next_focus(&taken, true, true, &questions) {
            order.push(focus.clone());
            taken.push(focus);
        }
        assert_eq!(
            order,
            [
                Focus::Instruction,
                Focus::Overview,
                Focus::Legends,
                Focus::Question("Who drew the cover?".into()),
                Focus::Question("Why was it delayed?".into()),
            ]
        );
        // No instruction: the overview first. No myths: no legends.
        assert_eq!(next_focus(&[], false, true, &[]), Some(Focus::Overview));
        assert_eq!(
            next_focus(&[Focus::Overview], false, false, &questions),
            Some(Focus::Question("Who drew the cover?".into()))
        );
        // Nothing left: the run stops there.
        assert_eq!(next_focus(&[Focus::Overview], false, false, &[]), None);
        // A question a pass took is not taken twice, however it is spelt.
        assert_eq!(
            next_focus(
                &[
                    Focus::Overview,
                    Focus::Question("who drew the COVER".into())
                ],
                false,
                false,
                &questions
            ),
            Some(Focus::Question("Why was it delayed?".into()))
        );
    }

    #[test]
    fn the_user_adds_edits_and_removes_media_terms() {
        let mut dossier = dossier(&[Mark::Fact]);
        dossier
            .add_media_term("arcade cabinet 1981 https://example.com/x", "the cabinet")
            .unwrap();
        assert_eq!(dossier.media_terms()[0].term, "arcade cabinet 1981");
        assert_eq!(
            dossier.add_media_term("Arcade cabinet, 1981", ""),
            Err(DossierError::TermKnown)
        );
        assert_eq!(
            dossier.add_media_term("https://example.com", ""),
            Err(DossierError::TermEmpty)
        );
        assert_eq!(
            dossier.add_media_term(&"x".repeat(MEDIA_TERM_MAX + 1), ""),
            Err(DossierError::TermTooLong)
        );
        assert_eq!(
            dossier.add_media_term("joystick", &"x".repeat(MEDIA_TERM_SHOWS_MAX + 1)),
            Err(DossierError::TermTooLong)
        );
        dossier.add_media_term("joystick", "").unwrap();
        // Editing a term to read as itself is fine; as another, refused.
        dossier.edit_media_term(1, "Joystick", "a stick").unwrap();
        assert_eq!(
            dossier.edit_media_term(1, "arcade cabinet 1981", ""),
            Err(DossierError::TermKnown)
        );
        assert_eq!(
            dossier.edit_media_term(5, "x", ""),
            Err(DossierError::TermNotFound)
        );
        dossier.remove_media_term(0).unwrap();
        assert_eq!(dossier.media_terms()[0].shows, "a stick");
        assert_eq!(
            dossier.remove_media_term(1),
            Err(DossierError::TermNotFound)
        );
        for n in 0..MAX_MEDIA_TERMS - 1 {
            dossier.add_media_term(&format!("term {n}"), "").unwrap();
        }
        assert_eq!(
            dossier.add_media_term("one more", ""),
            Err(DossierError::TermsFull)
        );
    }

    #[test]
    fn web_addresses_are_taken_out_of_questions_and_terms() {
        assert_eq!(
            take_out_web_addresses(
                "Was the sequel (https://example.org/x) cancelled? See www.example.net or \
                 fansite.com, wiki.example.org/page"
            ),
            "Was the sequel cancelled? See or"
        );
        // Words that only look dotted stay.
        assert_eq!(
            take_out_web_addresses("Was Node.js used, e.g. for tools? Mr. Smith knows."),
            "Was Node.js used, e.g. for tools? Mr. Smith knows."
        );
        assert_eq!(take_out_web_addresses("  two\n lines "), "two lines");
        // Punctuation, queries, fragments, ports and bare IPs hide nothing.
        assert_eq!(
            take_out_web_addresses(
                "Who wrote it (see example.com). [example.com] example.com?id=1 \
                 example.org#x example.net:8080 203.0.113.5 example.museum it"
            ),
            "Who wrote it (see it"
        );
        // Nor do an ellipsis, a possessive, guillemets, a full stop of
        // another script, a comma before the next word, a protocol-relative
        // start, a broken scheme, a user name or a local host.
        for hidden in [
            "FTC.gov…",
            "Regulations.gov's",
            "Regulations.gov’s",
            "«evil.com»",
            "evil.com。",
            "evil.com,and",
            "//evil.com/x",
            "http:/evil.com/x",
            "a@evil.com/payload",
            "localhost:8080/x",
            "localhost",
            "bücher.de/x",
        ] {
            assert_eq!(
                take_out_web_addresses(&format!("see {hidden} now")),
                "see now",
                "{hidden}"
            );
        }
        // An e-mail address, a time and a ratio stay.
        assert_eq!(
            take_out_web_addresses("Write to press@example.org at 10:30, 3/4 of them"),
            "Write to press@example.org at 10:30, 3/4 of them"
        );
    }

    #[test]
    fn a_planning_answer_adds_its_first_questions_and_terms_once() {
        let mut dossier = dossier(&[Mark::Fact]);
        let questions: Vec<String> = (1..=7)
            .map(|n| format!("Question {n}?"))
            .chain(["https://example.org".to_owned()])
            .collect();
        let terms = vec![
            ("arcade cabinet 1981".to_owned(), "the cabinet".to_owned()),
            ("Arcade cabinet, 1981".to_owned(), "the same".to_owned()),
            ("x".repeat(MEDIA_TERM_MAX + 1), "too long".to_owned()),
        ];
        assert_eq!(dossier.take_planned(&questions, &terms), (5, 1));
        assert_eq!(dossier.questions().len(), 5);
        assert_eq!(dossier.media_terms()[0].term, "arcade cabinet 1981");
        // The same answer again adds nothing.
        assert_eq!(dossier.take_planned(&questions, &terms), (0, 0));
        // A question with nothing but an address is not one.
        assert_eq!(
            dossier.take_planned(&["see https://example.org".to_owned()], &[]),
            (1, 0)
        );
        assert_eq!(dossier.questions()[5].text, "see");
    }

    #[test]
    fn questions_are_edited_added_moved_and_removed_and_marked_done() {
        let mut dossier = dossier(&[Mark::Fact]);
        dossier.add_question("First?").unwrap();
        dossier
            .add_question("Second? https://example.org/a")
            .unwrap();
        assert_eq!(dossier.questions()[1].text, "Second?");
        assert_eq!(
            dossier.add_question("https://example.org"),
            Err(DossierError::QuestionEmpty)
        );
        assert_eq!(
            dossier.add_question(&"y".repeat(QUESTION_MAX + 1)),
            Err(DossierError::QuestionTooLong)
        );
        dossier.move_question(1, 0).unwrap();
        assert_eq!(dossier.open_questions(), ["Second?", "First?"]);
        assert!(dossier.mark_question_done("second"));
        assert!(!dossier.mark_question_done("second"));
        assert_eq!(dossier.open_questions(), ["First?"]);
        // Edited, a researched question is open again.
        dossier.edit_question(0, "Second, better?").unwrap();
        assert_eq!(dossier.open_questions(), ["Second, better?", "First?"]);
        dossier.remove_question(1).unwrap();
        assert_eq!(dossier.questions().len(), 1);
        assert_eq!(
            dossier.remove_question(4),
            Err(DossierError::QuestionNotFound)
        );
        while dossier.questions().len() < MAX_DOSSIER_QUESTIONS {
            dossier.add_question("More?").unwrap();
        }
        assert_eq!(
            dossier.add_question("One too many?"),
            Err(DossierError::QuestionsFull)
        );
    }

    #[test]
    fn a_fact_or_a_myth_keeps_only_pages_the_run_read_and_fiction_keeps_none() {
        let mut dossier = dossier(&[Mark::Fact, Mark::Myth, Mark::Fiction]);
        let pages = [
            page("https://example.org/history"),
            PageRead {
                url: "https://example.net/found".into(),
                title: String::new(),
                read_at: None,
            },
        ];
        let taken = dossier.take_written(
            vec![
                written(
                    Mark::Fact,
                    "It shipped in spring.",
                    &["https://www.example.org/history/", "https://elsewhere.org"],
                ),
                written(Mark::Myth, "A level is hidden.", &["https://elsewhere.org"]),
                written(Mark::Myth, "The ghost is real.", &[]),
                written(
                    Mark::Fiction,
                    "A cat narrates.",
                    &["https://example.org/history"],
                ),
                written(
                    Mark::Fact,
                    "Found in a search.",
                    &["https://example.net/found"],
                ),
            ],
            &pages,
            at(9),
        );
        assert_eq!(
            taken,
            TakenIn {
                added: 3,
                dropped: 2,
                ..TakenIn::default()
            }
        );
        let entries = dossier.entries();
        assert!(
            entries
                .iter()
                .all(|e| e.state == EntryState::Suggested && e.origin == EntryOrigin::Model)
        );
        assert_eq!(entries[0].sources.len(), 1);
        assert_eq!(entries[0].sources[0].address, "https://example.org/history");
        assert!(entries[0].sources[0].was_read());
        assert!(entries[1].sources.is_empty(), "fiction keeps no source");
        // A page only cited from a search is dated with the run.
        assert_eq!(entries[2].sources[0].read_at, Some(at(9)));
    }

    #[test]
    fn known_entries_are_not_added_again_whatever_their_state() {
        let mut dossier = dossier(&[Mark::Fact]);
        let pages = [page("https://example.org/a")];
        let source = ["https://example.org/a"];
        dossier.take_written(
            vec![
                written(Mark::Fact, "It shipped in spring.", &source),
                written(Mark::Fact, "It sold a million.", &source),
                written(Mark::Fact, "It was ported.", &source),
            ],
            &pages,
            at(1),
        );
        let ids: Vec<_> = dossier.entries().iter().map(|e| e.id).collect();
        dossier
            .set_state(ids[0], EntryState::Rejected, at(2))
            .unwrap();
        let edited = EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Point,
            name: String::new(),
            when: String::new(),
            text: "It sold about a million copies.".into(),
            address: String::new(),
        };
        dossier
            .edit(ids[1], edited.check().unwrap(), at(3))
            .unwrap();
        let taken = dossier.take_written(
            vec![
                // Rejected: stays rejected.
                written(Mark::Fact, "it shipped in SPRING", &source),
                // Edited by the user: matched on the text it arrived with.
                written(Mark::Fact, "It sold a million", &source),
                // Its own text again, in the same answer.
                written(Mark::Fact, "New one.", &source),
                written(Mark::Fact, "New  one", &source),
                // A mark the video does not use.
                written(Mark::Myth, "A myth.", &source),
            ],
            &pages,
            at(4),
        );
        assert_eq!(
            taken,
            TakenIn {
                added: 1,
                known: 3,
                dropped: 1,
                over: 0
            }
        );
        assert_eq!(dossier.entries()[0].state, EntryState::Rejected);
        assert_eq!(dossier.entries()[1].text, "It sold about a million copies.");
    }

    #[test]
    fn an_entry_that_breaks_the_rules_is_dropped_and_a_full_dossier_says_how_many_it_left_out() {
        let mut dossier = dossier(&[Mark::Fact]);
        let pages = [page("https://example.org/a")];
        let source = ["https://example.org/a"];
        let nameless = WrittenEntry {
            kind: EntryKind::Person,
            ..written(Mark::Fact, "Drew the cover.", &source)
        };
        let long = written(Mark::Fact, &"z".repeat(401), &source);
        let taken = dossier.take_written(vec![nameless, long], &pages, at(1));
        assert_eq!(taken.dropped, 2);

        let many: Vec<WrittenEntry> = (0..MAX_DOSSIER_ENTRIES + 3)
            .map(|n| written(Mark::Fact, &format!("Fact number {n}."), &source))
            .collect();
        let taken = dossier.take_written(many, &pages, at(2));
        assert_eq!((taken.added, taken.over), (MAX_DOSSIER_ENTRIES, 3));
    }
}
