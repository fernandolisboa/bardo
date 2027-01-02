//! Custom scenes (#741, docs/spec/custom-scenes.md, ADR-0066): a scene a
//! text model writes as one page, filmed by a browser on the computer.
//! What a scene keeps of it: its subject, the version in use, the one that
//! waits for review, the attempt that did not come out right, and the
//! writing under way. The writing itself is [`crate::CodeWriting`], which
//! knows nothing of pages.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    AspectRatio, CodeAuthor, CodeChange, CodeFault, CodeFinding, CodeWriting, ContentLanguage,
    DossierEntryId, GraphicsColours, JobId, SceneCode, SceneKind, SceneWords, TypePair,
};

mod numbers;
#[cfg(test)]
mod tests;

pub use numbers::{NumberOrigin, PageNumber, check_page_numbers, no_origin};

/// The format custom scenes are stored in.
pub const CUSTOM_SCENE_FORMAT: u64 = 1;
/// The version of the page contract this Bardo writes pages under.
pub const PAGE_CONTRACT: u32 = 1;
/// The most characters of what a custom scene must show.
pub const MAX_SUBJECT: usize = 1_000;
/// The most characters of a change note.
pub const MAX_CHANGE_NOTE: usize = 1_000;

/// What a custom scene must show: some text, trimmed, within
/// [`MAX_SUBJECT`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneSubject(String);

/// A subject or a change note that says nothing, or too much.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SubjectError {
    #[error("it says nothing")]
    Empty,
    #[error("it is longer than {0} characters")]
    TooLong(usize),
}

impl SceneSubject {
    pub fn new(text: &str) -> Result<Self, SubjectError> {
        written(text, MAX_SUBJECT).map(Self)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the user asks to change in a scene, in their own words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChangeNote(String);

impl ChangeNote {
    pub fn new(text: &str) -> Result<Self, SubjectError> {
        written(text, MAX_CHANGE_NOTE).map(Self)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn written(text: &str, most: usize) -> Result<String, SubjectError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(SubjectError::Empty);
    }
    if text.chars().count() > most {
        return Err(SubjectError::TooLong(most));
    }
    Ok(text.to_owned())
}

/// One word variable of a page (`--wN`): the word of the scene it waits
/// for, by its place and its folded text, so a word that changed is
/// noticed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSlot {
    pub slot: u32,
    pub at: usize,
    pub word: String,
}

/// A page's map of slots: which word each variable waits for. It never
/// moves by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotMap {
    slots: Vec<PageSlot>,
    /// A version's copy whose slots moved to the words at the same place:
    /// the user has yet to say that they are right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unsettled: bool,
}

impl SlotMap {
    /// The variables a page being written may read: one for each word of
    /// the scene, and those of the page it starts from, pointed at the
    /// words now in their places.
    pub fn offered(words: &SceneWords, base: Option<&SlotMap>) -> Self {
        let mut slots: BTreeMap<u32, PageSlot> = words
            .words()
            .iter()
            .enumerate()
            .filter_map(|(at, word)| {
                let slot = u32::try_from(at).ok()?;
                Some((
                    slot,
                    PageSlot {
                        slot,
                        at,
                        word: word.word.clone(),
                    },
                ))
            })
            .collect();
        if let Some(base) = base {
            slots.extend(
                base.on_the_words_now(words)
                    .slots
                    .into_iter()
                    .map(|slot| (slot.slot, slot)),
            );
        }
        Self {
            slots: slots.into_values().collect(),
            unsettled: false,
        }
    }

    /// The map of a page that reads `used`, out of what it was offered.
    pub fn of_page(&self, used: &BTreeSet<u32>) -> Self {
        Self {
            slots: self
                .slots
                .iter()
                .filter(|slot| used.contains(&slot.slot))
                .cloned()
                .collect(),
            unsettled: false,
        }
    }

    pub fn slots(&self) -> &[PageSlot] {
        &self.slots
    }

    /// The variables it maps.
    pub fn numbers(&self) -> BTreeSet<u32> {
        self.slots.iter().map(|slot| slot.slot).collect()
    }

    /// Whether every slot still waits for the word it was written on.
    pub fn holds(&self, words: &SceneWords) -> bool {
        !self.unsettled
            && self.slots.iter().all(|slot| {
                words
                    .words()
                    .get(slot.at)
                    .is_some_and(|word| word.word == slot.word)
                    || (words.is_empty() && slot.word.is_empty())
            })
    }

    /// When each slot's word starts, from the scene's start: `None` while
    /// a word changed.
    pub fn times(&self, words: &SceneWords) -> Option<BTreeMap<u32, Duration>> {
        self.holds(words).then(|| {
            self.slots
                .iter()
                .map(|slot| {
                    let start = words
                        .words()
                        .get(slot.at)
                        .map_or(Duration::ZERO, |word| word.start);
                    (slot.slot, start)
                })
                .collect()
        })
    }

    /// *Film it with the new words*: each slot on the word now in its
    /// place, the last word for a place past the end.
    pub fn on_the_words_now(&self, words: &SceneWords) -> Self {
        self.mapped(words, |at| at)
    }

    /// The map in a version's narration, each slot moved to the word at
    /// the same place as a cue is ([`crate::Cue::moved`]); the user is
    /// asked before it films.
    pub fn moved(&self, from: usize, to: &SceneWords) -> Self {
        let (n, m) = (from.max(1), to.len());
        let moved = self.mapped(to, |at| (2 * at.min(n - 1) * m + n) / (2 * n));
        Self {
            // The same words in their places are what it was written on.
            unsettled: self.unsettled || moved.slots != self.slots,
            ..moved
        }
    }

    fn mapped(&self, words: &SceneWords, place: impl Fn(usize) -> usize) -> Self {
        Self {
            slots: self
                .slots
                .iter()
                .map(|slot| {
                    let at = place(slot.at).min(words.len().saturating_sub(1));
                    PageSlot {
                        slot: slot.slot,
                        at,
                        word: words
                            .words()
                            .get(at)
                            .map_or_else(String::new, |word| word.word.clone()),
                    }
                })
                .collect(),
            unsettled: false,
        }
    }
}

/// The clip a browser filmed from a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilmedClip {
    /// The file's name in the project folder.
    pub file: String,
    /// What it was made from ([`page_fingerprint`]), or what the user
    /// kept it for.
    pub fingerprint: String,
    pub length_ms: u64,
    /// The browser that filmed it, by name and version.
    pub browser: String,
}

impl FilmedClip {
    pub fn length(&self) -> Duration {
        Duration::from_millis(self.length_ms)
    }

    /// A moment of it where what it draws has arrived: the frame that
    /// stands for it.
    pub fn settled_at(&self) -> Duration {
        self.length() * 4 / 5
    }
}

/// Why a page could not be filmed again, for what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotFilmed {
    /// The fingerprint it was asked for: another is tried afresh.
    pub fingerprint: String,
    pub why: NotFilmedWhy,
    /// What the filmer said, in English.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotFilmedWhy {
    /// No browser on this computer passes.
    NoBrowser,
    /// Bardo's reading no longer passes the page, or it cannot be drawn
    /// or takes too long on this computer.
    Page,
    /// The clip's file could not be written.
    Files,
}

/// What the outcome of a writing is known by: its page, or the attempt it
/// left. What a run ahead left unseen names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingMade {
    pub id: Uuid,
    /// The job it ended in.
    pub job: Uuid,
    pub at_ms: u64,
}

impl WritingMade {
    pub fn new(job: JobId, at: SystemTime) -> Self {
        let at = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        Self {
            id: Uuid::new_v4(),
            job: job.as_uuid(),
            at_ms: u64::try_from(at.as_millis()).unwrap_or(u64::MAX),
        }
    }

    pub fn job(&self) -> JobId {
        self.job.into()
    }

    pub fn at(&self) -> SystemTime {
        // A record from a package may say anything.
        UNIX_EPOCH
            .checked_add(Duration::from_millis(self.at_ms))
            .unwrap_or(UNIX_EPOCH)
    }
}

/// A page a model wrote for a scene, with everything kept with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageVersion {
    /// The page as the model wrote it. It is read again every time before
    /// a browser gets it.
    pub page: String,
    /// The version of the contract it was written under.
    pub contract: u32,
    /// The frame it was laid out for, by its code: never the video's
    /// present one.
    pub shape: String,
    /// The typefaces it was written for, by their pair's code.
    pub faces: String,
    /// The language its texts are in, by its code.
    pub language: String,
    pub slots: SlotMap,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<PageNumber>,
    pub writer: Option<CodeAuthor>,
    pub checker: Option<CodeAuthor>,
    #[serde(default)]
    pub corrections: u8,
    /// What the free checks still find.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<CodeFinding>,
    /// The change note it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<FilmedClip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_filmed: Option<NotFilmed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<WritingMade>,
    /// The frames it was accepted on, for a scene code whose clip waits for
    /// the user: its preview until then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<AttemptFrame>,
    /// It came in a package or a backup and the user has yet to have it run
    /// on this computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_outside: bool,
}

impl PageVersion {
    /// Every file of the project folder it holds.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let clip = self.clip.iter().map(|clip| clip.file.as_str());
        clip.chain(self.frames.iter().map(|frame| frame.file.as_str()))
    }

    /// The page and its numbers, as a change starts from them.
    pub fn code(&self) -> SceneCode {
        SceneCode {
            text: self.page.clone(),
            beside: PageNumber::to_json(&self.numbers),
        }
    }

    pub fn aspect(&self) -> AspectRatio {
        self.shape.parse().unwrap_or(AspectRatio::Vertical)
    }

    pub fn type_pair(&self) -> TypePair {
        TypePair::from_code(&self.faces).unwrap_or_default()
    }

    pub fn language(&self) -> Option<ContentLanguage> {
        ContentLanguage::ALL
            .into_iter()
            .find(|language| language.code() == self.language)
    }

    /// What its clip must be made from now: `None` while the words it
    /// waits for changed.
    pub fn wanted_fingerprint(&self, wants: &PageWants<'_>) -> Option<String> {
        let times = self.slots.times(wants.words)?;
        Some(page_fingerprint(
            &self.page,
            wants.colours,
            self.aspect(),
            &self.slots,
            &times,
            wants.length,
        ))
    }
}

/// What a scene wants its page filmed with now.
#[derive(Debug, Clone, Copy)]
pub struct PageWants<'a> {
    pub words: &'a SceneWords,
    pub colours: &'a GraphicsColours,
    pub length: Duration,
}

/// The fingerprint of a filmed clip: the page as stored, the colours of
/// the video's graphics, the frame the page was laid out for, its map of
/// slots with when their words are said, and the scene's length. Typefaces,
/// corners and line weight are not in it: the page was laid out for the
/// faces it names.
pub fn page_fingerprint(
    page: &str,
    colours: &GraphicsColours,
    aspect: AspectRatio,
    slots: &SlotMap,
    times: &BTreeMap<u32, Duration>,
    length: Duration,
) -> String {
    let slots: Vec<String> = slots
        .slots
        .iter()
        .map(|slot| {
            let time = times.get(&slot.slot).map_or(0, Duration::as_millis);
            format!("{}:{}:{time}", slot.slot, slot.at)
        })
        .collect();
    crate::composition::fingerprint_of(&[
        page.to_owned(),
        colours.ground.to_string(),
        colours
            .ground_end
            .map_or_else(String::new, |end| end.to_string()),
        colours.ink.to_string(),
        colours.accent.to_string(),
        colours.muted.to_string(),
        aspect.code().to_owned(),
        slots.join(","),
        length.as_millis().to_string(),
    ])
}

/// A frame of an attempt, kept in the project folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptFrame {
    pub file: String,
    pub at_ms: u64,
}

/// A writing that did not come out right (*This did not come out right*).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// The last page, when it could be drawn, with no clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Box<PageVersion>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<AttemptFrame>,
    /// What is wrong with it, one sentence each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faults: Vec<CodeFault>,
    /// The model's reason, when it said that it cannot be done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cannot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made: Option<WritingMade>,
}

/// What a change keeps of the page it starts from, beside its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeBase {
    /// The frame it was laid out for, by its code.
    shape: String,
    pub slots: SlotMap,
}

impl ChangeBase {
    pub fn aspect(&self) -> AspectRatio {
        self.shape.parse().unwrap_or(AspectRatio::Vertical)
    }
}

/// Everything a scene keeps of its custom scene. Kept while the scene is
/// another kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomScene {
    format: u64,
    subject: String,
    /// The kind the scene was before, by its code.
    former: String,
    /// The planner proposed it and nobody touched it since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    proposed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_use: Option<PageVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    waiting: Option<PageVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt: Option<Attempt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    writing: Option<CodeWriting>,
    /// How the page that writing changes was laid out: that page may be
    /// replaced or let go while the writing is stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<ChangeBase>,
    /// The writing under way replaces nothing and was not a change: its
    /// version is used as soon as it is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    first: bool,
}

/// Where a custom scene stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CustomState {
    /// It has a subject and no page.
    ToWrite,
    /// A writing ended before its verdict and no job runs it.
    Stopped,
    /// Its page has no clip, or one made from something else.
    ToFilm,
    /// The words its page waits for are no longer the ones it was written
    /// on.
    WordsChanged,
    /// A newer version waits beside the one in use.
    Review,
    Ready,
    /// Written by a newer Bardo: its clip plays, and nothing is edited.
    Newer,
}

impl CustomState {
    /// Whether the Scenes stage and the render wait for it, by what the
    /// state says of the scene itself: a change that was stopped holds
    /// nothing, since its clip stays in the cut.
    pub fn holds(self, has_page: bool) -> bool {
        match self {
            Self::ToWrite | Self::ToFilm | Self::WordsChanged => true,
            Self::Stopped => !has_page,
            Self::Review | Self::Ready | Self::Newer => false,
        }
    }
}

impl CustomScene {
    /// A scene that must show `subject` and was `former` before.
    pub fn new(subject: &SceneSubject, former: SceneKind) -> Self {
        Self {
            format: CUSTOM_SCENE_FORMAT,
            subject: subject.0.clone(),
            former: former.code().to_owned(),
            proposed: false,
            in_use: None,
            waiting: None,
            attempt: None,
            writing: None,
            base: None,
            first: false,
        }
    }

    /// One the planner proposed: drawn if it does not come out right.
    pub fn proposed(subject: &SceneSubject) -> Self {
        Self {
            proposed: true,
            ..Self::new(subject, SceneKind::Drawn)
        }
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }

    pub fn set_subject(&mut self, subject: &SceneSubject) {
        if self.subject != subject.0 {
            self.subject.clone_from(&subject.0);
            self.proposed = false;
        }
    }

    /// The kind to go back to.
    pub fn former(&self) -> SceneKind {
        SceneKind::from_code(&self.former)
            .filter(|kind| *kind != SceneKind::Custom)
            .unwrap_or_default()
    }

    pub(crate) fn came_from(&mut self, kind: SceneKind) {
        if kind != SceneKind::Custom {
            kind.code().clone_into(&mut self.former);
        }
    }

    /// Whether planning again loses nobody's work and nothing paid for.
    pub fn is_only_proposed(&self) -> bool {
        self.proposed && !self.was_paid()
    }

    /// Whether anything of it was paid for.
    pub fn was_paid(&self) -> bool {
        self.in_use.is_some()
            || self.waiting.is_some()
            || self.attempt.is_some()
            || self
                .writing
                .as_ref()
                .is_some_and(|writing| writing.answered() > 0 || writing.lost_an_answer())
    }

    /// The version the scene shows.
    pub fn in_use(&self) -> Option<&PageVersion> {
        self.in_use.as_ref()
    }

    /// The version that waits for *Use new* or *Keep current*.
    pub fn waiting(&self) -> Option<&PageVersion> {
        self.waiting.as_ref()
    }

    pub fn attempt(&self) -> Option<&Attempt> {
        self.attempt.as_ref()
    }

    /// The writing under way or stopped.
    pub fn writing(&self) -> Option<&CodeWriting> {
        self.writing.as_ref()
    }

    /// What the writing that stopped was asked to show, when the scene must
    /// show something else since: *Go on* keeps to it.
    pub fn former_subject(&self) -> Option<&str> {
        let asked = self.writing.as_ref()?.subject();
        (asked != self.subject).then_some(asked)
    }

    /// Whether writing the scene starts over in place of going on with what
    /// stopped: its words changed. A change goes on, since it is of the
    /// page it started from.
    pub fn starts_over(&self) -> bool {
        self.former_subject().is_some()
            && self
                .writing
                .as_ref()
                .is_some_and(|writing| writing.change().is_none())
    }

    /// The clip that plays in the cut.
    pub fn clip(&self) -> Option<&FilmedClip> {
        self.in_use.as_ref()?.clip.as_ref()
    }

    /// Where it stands, for what the scene wants now. A writing whose job
    /// runs reads as the job.
    pub fn state(&self, wants: &PageWants<'_>) -> CustomState {
        let Some(used) = &self.in_use else {
            return match self.writing {
                Some(_) => CustomState::Stopped,
                None => CustomState::ToWrite,
            };
        };
        match used.wanted_fingerprint(wants) {
            None => CustomState::WordsChanged,
            Some(wanted)
                if used
                    .clip
                    .as_ref()
                    .is_none_or(|clip| clip.fingerprint != wanted) =>
            {
                CustomState::ToFilm
            }
            Some(_) if self.writing.is_some() => CustomState::Stopped,
            Some(_) if self.waiting.is_some() => CustomState::Review,
            Some(_) => CustomState::Ready,
        }
    }

    /// Starts a writing from the subject alone. The first version of a
    /// scene is used as soon as it is made, and every later one waits.
    pub fn write(&mut self) {
        self.first = self.in_use.is_none();
        self.writing = Some(CodeWriting::new(&self.subject));
        self.base = None;
        self.proposed = false;
    }

    /// Starts a writing that changes `of` as `note` asks. Its result waits
    /// for review. `None` when there is no such page, or when it came from
    /// outside and may not run yet.
    pub fn change(&mut self, of: ChangeOf, note: &ChangeNote) -> Option<()> {
        self.change_from(of, note, PageVersion::code)
    }

    /// [`Self::change`], of a version whose code `code` gives.
    pub(crate) fn change_from(
        &mut self,
        of: ChangeOf,
        note: &ChangeNote,
        code: impl FnOnce(&PageVersion) -> SceneCode,
    ) -> Option<()> {
        let version = self.version(of).filter(|version| !version.from_outside)?;
        let base = code(version);
        let laid_out = ChangeBase {
            shape: version.shape.clone(),
            slots: version.slots.clone(),
        };
        self.base = Some(laid_out);
        self.first = false;
        self.writing = Some(CodeWriting::changing(
            &self.subject,
            CodeChange {
                note: note.0.clone(),
                base,
            },
        ));
        Some(())
    }

    /// Where what waits on it stands while the scene is another kind: a
    /// change that stopped, or one to review. `None` with neither.
    pub fn aside(&self) -> Option<CustomState> {
        match (&self.writing, &self.waiting) {
            (Some(_), _) => Some(CustomState::Stopped),
            (None, Some(_)) => Some(CustomState::Review),
            (None, None) => None,
        }
    }

    /// The version a change starts from.
    pub fn version(&self, of: ChangeOf) -> Option<&PageVersion> {
        match of {
            ChangeOf::InUse => self.in_use.as_ref(),
            ChangeOf::Waiting => self.waiting.as_ref(),
            ChangeOf::Attempt => self.attempt.as_ref()?.page.as_deref(),
        }
    }

    /// The page a writing under way starts from, when it changes one.
    pub fn base(&self) -> Option<&ChangeBase> {
        self.base.as_ref()
    }

    /// The writing, for the job that runs it and for *Go on*.
    pub fn writing_mut(&mut self) -> Option<&mut CodeWriting> {
        self.writing.as_mut()
    }

    pub fn set_writing(&mut self, writing: CodeWriting) {
        self.writing = Some(writing);
    }

    /// *Discard the change*, or the end of a writing taken in: the record
    /// goes.
    pub fn drop_writing(&mut self) -> Option<CodeWriting> {
        self.first = false;
        self.base = None;
        self.writing.take()
    }

    /// Takes in the version a writing made, with its clip. The first one
    /// is used at once; another waits for review, in the place of one that
    /// waited. Returns whether it is in use and the files that go.
    pub fn came_right(&mut self, version: PageVersion) -> (bool, Vec<String>) {
        let used = self.first && self.in_use.is_none();
        self.drop_writing();
        // An attempt is let go by what came right.
        let mut gone = self.discard_attempt();
        let replaced = match used {
            true => self.in_use.replace(version),
            false => self.waiting.replace(version),
        };
        gone.extend(clip_file(replaced));
        (used, gone)
    }

    /// Takes in what a writing that did not come out right left. Returns
    /// the files that go: those of an earlier attempt.
    pub fn came_wrong(&mut self, attempt: Attempt) -> Vec<String> {
        self.drop_writing();
        let gone = self.discard_attempt();
        self.attempt = Some(attempt);
        gone
    }

    /// Whether the scene has a page of its own to stay custom with.
    pub fn has_page(&self) -> bool {
        self.in_use.is_some()
    }

    /// *Use new*. Returns the files that go; `None` with nothing waiting.
    pub fn use_waiting(&mut self) -> Option<Vec<String>> {
        let waiting = self.waiting.take()?;
        Some(clip_file(self.in_use.replace(waiting)).collect())
    }

    /// *Keep current*. Returns the files that go; `None` with nothing
    /// waiting.
    pub fn keep_current(&mut self) -> Option<Vec<String>> {
        let waiting = self.waiting.take()?;
        Some(clip_file(Some(waiting)).collect())
    }

    /// *Use it anyway*: the attempt's page is the one in use, and its clip
    /// is made. Returns the files that go; `None` when the attempt left no
    /// page.
    pub fn use_attempt(&mut self) -> Option<Vec<String>> {
        let page = self.attempt.as_ref()?.page.clone()?;
        let mut gone = self.discard_attempt();
        gone.extend(clip_file(self.in_use.replace(*page)));
        Some(gone)
    }

    /// *Discard*, an attempt. Returns the files that go.
    pub fn discard_attempt(&mut self) -> Vec<String> {
        self.attempt.take().map_or_else(Vec::new, |attempt| {
            attempt.frames.into_iter().map(|frame| frame.file).collect()
        })
    }

    /// Puts `version` in use, whatever it replaces, which comes back.
    pub(crate) fn put_in_use(&mut self, version: PageVersion) -> Option<PageVersion> {
        self.in_use.replace(version)
    }

    pub(crate) fn take_waiting(&mut self) -> Option<PageVersion> {
        self.waiting.take()
    }

    /// Has `version` wait for review, unless one waits already.
    pub(crate) fn wait_behind(&mut self, version: PageVersion) {
        self.waiting.get_or_insert(version);
    }

    pub(crate) fn take_attempt(&mut self) -> Option<Attempt> {
        self.attempt.take()
    }

    /// As it comes out of a package or a backup: no page of it ran on this
    /// computer, and a writing that would run one before the user said so is
    /// let go.
    pub(crate) fn brought_from_outside(mut self) -> Self {
        for version in self.versions_mut() {
            version.from_outside = true;
        }
        let holds_code =
            |writing: &CodeWriting| writing.code().is_some() || writing.change().is_some();
        if self.writing.as_ref().is_some_and(holds_code) {
            self.drop_writing();
        }
        self
    }

    /// The version in use, for a clip filmed again.
    pub fn in_use_mut(&mut self) -> Option<&mut PageVersion> {
        self.in_use.as_mut()
    }

    /// Makes `clip` the clip of the version in use, whose page is `page`.
    /// Returns the file that goes: the clip replaced, or `clip`'s own when
    /// the scene shows another page by now.
    pub fn add_clip(
        &mut self,
        page: &str,
        clip: FilmedClip,
        findings: Vec<CodeFinding>,
    ) -> Option<String> {
        let Some(used) = self.in_use.as_mut().filter(|used| used.page == page) else {
            return Some(clip.file);
        };
        used.not_filmed = None;
        used.findings = findings;
        let file = clip.file.clone();
        used.clip
            .replace(clip)
            .map(|old| old.file)
            .filter(|old| *old != file)
    }

    /// *Keep this clip*: the clip is taken as it is for what the scene
    /// wants now, until something changes again. Returns whether it had
    /// one to keep.
    pub fn keep_clip(&mut self, wants: &PageWants<'_>) -> bool {
        let Some(used) = &mut self.in_use else {
            return false;
        };
        let Some(wanted) = used.wanted_fingerprint(wants) else {
            return false;
        };
        let Some(clip) = &mut used.clip else {
            return false;
        };
        clip.fingerprint = wanted;
        used.not_filmed = None;
        true
    }

    /// *Film it with the new words*.
    pub fn film_with_new_words(&mut self, words: &SceneWords) -> bool {
        let Some(used) = &mut self.in_use else {
            return false;
        };
        let slots = used.slots.on_the_words_now(words);
        if slots == used.slots {
            return false;
        }
        used.slots = slots;
        true
    }

    /// The page in use with each slot moved to the word at the same place
    /// of a version's narration.
    pub fn moved(mut self, from: usize, to: &SceneWords) -> Self {
        if let Some(version) = &mut self.in_use {
            version.slots = version.slots.moved(from, to);
        }
        self
    }

    /// What a version of the video takes with it (ADR-0023): the subject
    /// and the page in use, its entries renamed to their copies. Its clip
    /// is filmed again on the version's narration; a writing under way, a
    /// version that waits and an attempt stay with the video they were
    /// made for. In another language nothing of it films before the user
    /// looked at its words, even a page that waits for none.
    pub fn for_a_version(
        self,
        entries: &HashMap<DossierEntryId, DossierEntryId>,
        other_language: bool,
    ) -> Self {
        Self {
            waiting: None,
            attempt: None,
            writing: None,
            base: None,
            first: false,
            in_use: self.in_use.map(|version| PageVersion {
                clip: None,
                not_filmed: None,
                slots: SlotMap {
                    unsettled: version.slots.unsettled || other_language,
                    ..version.slots
                },
                ..version
            }),
            ..self
        }
        .with_entries(entries)
    }

    /// Its numbers' entries renamed by `entries`; one not copied names
    /// none.
    pub fn with_entries(mut self, entries: &HashMap<DossierEntryId, DossierEntryId>) -> Self {
        for version in self.versions_mut() {
            for number in &mut version.numbers {
                number.rename_entry(entries);
            }
        }
        self
    }

    /// What of it a writing left: the pages it has, and the attempt.
    pub fn made(&self) -> impl Iterator<Item = &WritingMade> {
        (self.in_use.iter().chain(&self.waiting))
            .filter_map(|version| version.made.as_ref())
            .chain(
                self.attempt
                    .iter()
                    .filter_map(|attempt| attempt.made.as_ref()),
            )
    }

    fn versions_mut(&mut self) -> impl Iterator<Item = &mut PageVersion> {
        self.in_use.iter_mut().chain(&mut self.waiting).chain(
            self.attempt
                .iter_mut()
                .filter_map(|attempt| attempt.page.as_deref_mut()),
        )
    }

    /// Every file of the project folder it holds.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.in_use
            .iter()
            .chain(&self.waiting)
            .flat_map(PageVersion::files)
            .chain(
                self.attempt
                    .iter()
                    .flat_map(|attempt| &attempt.frames)
                    .map(|frame| frame.file.as_str()),
            )
    }

    /// As the scene stores it.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a custom scene serializes")
    }
}

/// The page a change starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeOf {
    InUse,
    Waiting,
    Attempt,
}

fn clip_file(version: Option<PageVersion>) -> impl Iterator<Item = String> {
    version
        .and_then(|version| version.clip)
        .map(|clip| clip.file)
        .into_iter()
}

/// A custom scene as the scene stores it, whether or not this Bardo reads
/// it. What it cannot read is kept to the byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredCustomScene {
    Readable(Box<CustomScene>),
    /// Of a newer format or contract (*Made by a newer Bardo*), or not
    /// readable: its clip plays, and there is nothing to edit.
    Newer {
        text: String,
        clip: Option<FilmedClip>,
        files: Vec<String>,
    },
}

impl StoredCustomScene {
    /// Reads `text` as it was stored. Nothing is rewritten, whatever it
    /// holds.
    pub fn read(text: String) -> Self {
        if let Ok(scene) = serde_json::from_str::<CustomScene>(&text)
            && scene.format <= CUSTOM_SCENE_FORMAT
            && scene
                .in_use
                .iter()
                .chain(&scene.waiting)
                .all(|version| version.contract <= PAGE_CONTRACT)
            && scene.files().all(names_a_file)
        {
            return Self::Readable(Box::new(scene));
        }
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let clip = value
            .pointer("/in_use/clip")
            .and_then(|clip| serde_json::from_value::<FilmedClip>(clip.clone()).ok())
            .filter(|clip| names_a_file(&clip.file));
        let mut files = Vec::new();
        files_in(&value, &mut files);
        Self::Newer { text, clip, files }
    }

    pub fn of(scene: CustomScene) -> Self {
        Self::Readable(Box::new(scene))
    }

    pub fn text(&self) -> String {
        match self {
            Self::Readable(scene) => scene.to_json(),
            Self::Newer { text, .. } => text.clone(),
        }
    }

    pub fn scene(&self) -> Option<&CustomScene> {
        match self {
            Self::Readable(scene) => Some(scene),
            Self::Newer { .. } => None,
        }
    }

    pub fn scene_mut(&mut self) -> Option<&mut CustomScene> {
        match self {
            Self::Readable(scene) => Some(scene),
            Self::Newer { .. } => None,
        }
    }

    /// The clip that plays in the cut.
    pub fn clip(&self) -> Option<&FilmedClip> {
        match self {
            Self::Readable(scene) => scene.clip(),
            Self::Newer { clip, .. } => clip.as_ref(),
        }
    }

    pub fn files(&self) -> Box<dyn Iterator<Item = &str> + '_> {
        match self {
            Self::Readable(scene) => Box::new(scene.files()),
            Self::Newer { files, .. } => Box::new(files.iter().map(String::as_str)),
        }
    }

    /// The scene changed by `change`; one this Bardo cannot read is copied
    /// untouched.
    pub fn map(self, change: impl FnOnce(CustomScene) -> CustomScene) -> Self {
        match self {
            Self::Readable(scene) => Self::of(change(*scene)),
            newer => newer,
        }
    }
}

/// Whether `name` is one of a folder's own files, never a path: a record
/// that came in a package is read like any other text from outside.
pub(crate) fn names_a_file(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.contains("..")
}

/// The names under a `file` key anywhere in `value`: what a newer Bardo's
/// scene holds has to travel and go with it.
pub(crate) fn files_in(value: &Value, files: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match value.as_str().filter(|_| key == "file") {
                    Some(name) if names_a_file(name) => files.push(name.to_owned()),
                    Some(_) => {}
                    None => files_in(value, files),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| files_in(item, files)),
        _ => {}
    }
}
