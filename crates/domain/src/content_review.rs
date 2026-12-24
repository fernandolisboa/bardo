//! AI reviews of what was made for a video (#789, #790,
//! docs/spec/ai-reviews.md, ADR-0071): one more opinion, from the model
//! that does the AI checks, on a thing the user already has.
//!
//! A review reads one thing (a script, and later a picture, a clip, a scene
//! plan, a dossier, a narration, the post texts) and answers with findings.
//! It changes, locks and starts nothing: the user reads the findings,
//! mends what they agree with and dismisses the rest. It belongs to what it
//! read, so once that changes it is out of date, and reviewing again
//! replaces it.

use std::fmt;
use std::time::SystemTime;

use crate::{
    BridgeId, CheckedScript, DossierEntryId, GenerationId, HeardAt, JobId, Network,
    RepositoryError, ScenePlanId, VideoProjectId,
};

/// What a review reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewKind {
    Script,
    Pictures,
    Clips,
    ScenePlan,
    Dossier,
    Narration,
    PostTexts,
}

impl ReviewKind {
    pub const ALL: [ReviewKind; 7] = [
        ReviewKind::Script,
        ReviewKind::Pictures,
        ReviewKind::Clips,
        ReviewKind::ScenePlan,
        ReviewKind::Dossier,
        ReviewKind::Narration,
        ReviewKind::PostTexts,
    ];

    /// The reviews this version does, in the order a video is made: all of
    /// them.
    pub const BUILT: [ReviewKind; 7] = [
        ReviewKind::Script,
        ReviewKind::ScenePlan,
        ReviewKind::Pictures,
        ReviewKind::Clips,
        ReviewKind::Dossier,
        ReviewKind::Narration,
        ReviewKind::PostTexts,
    ];

    /// The stable code it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            ReviewKind::Script => "script",
            ReviewKind::Pictures => "pictures",
            ReviewKind::Clips => "clips",
            ReviewKind::ScenePlan => "scene_plan",
            ReviewKind::Dossier => "dossier",
            ReviewKind::Narration => "narration",
            ReviewKind::PostTexts => "post_texts",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Which reviews run by themselves, when the work they read ends: one
/// switch for each, on a channel or on a loose video. All off until the
/// user turns one on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ReviewSwitches([bool; 7]);

impl ReviewSwitches {
    pub fn is_on(self, kind: ReviewKind) -> bool {
        self.0[kind.index()]
    }

    #[must_use]
    pub fn with(mut self, kind: ReviewKind, on: bool) -> Self {
        self.0[kind.index()] = on;
        self
    }

    /// Those that are on, as saved: their codes, apart by commas.
    pub fn codes(self) -> String {
        ReviewKind::ALL
            .into_iter()
            .filter(|kind| self.is_on(*kind))
            .map(ReviewKind::code)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// The switches saved as `codes`. A code this version does not know is
    /// left off: nothing is paid for that nobody asked for.
    pub fn from_codes(codes: &str) -> Self {
        codes
            .split(',')
            .filter_map(ReviewKind::from_code)
            .fold(Self::default(), |switches, kind| switches.with(kind, true))
    }
}

/// What a video says of each review for itself: on, off, or nothing, and
/// then it follows its channel (or what a loose video holds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct OwnReviewSwitches([Option<bool>; 7]);

impl OwnReviewSwitches {
    pub fn get(self, kind: ReviewKind) -> Option<bool> {
        self.0[kind.index()]
    }

    #[must_use]
    pub fn with(mut self, kind: ReviewKind, on: Option<bool>) -> Self {
        self.0[kind.index()] = on;
        self
    }

    /// The switches in force over `followed`.
    pub fn over(self, followed: ReviewSwitches) -> ReviewSwitches {
        ReviewKind::ALL
            .into_iter()
            .fold(followed, |switches, kind| match self.get(kind) {
                Some(on) => switches.with(kind, on),
                None => switches,
            })
    }

    /// As saved: `script=on,clips=off`, empty for a video that follows in
    /// all of them.
    pub fn codes(self) -> String {
        ReviewKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let on = self.get(kind)?;
                Some(format!("{}={}", kind.code(), if on { "on" } else { "off" }))
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// The choices saved as `codes`; what does not read follows the
    /// channel.
    pub fn from_codes(codes: &str) -> Self {
        codes
            .split(',')
            .filter_map(|entry| {
                let (kind, on) = entry.split_once('=')?;
                let on = match on {
                    "on" => true,
                    "off" => false,
                    _ => return None,
                };
                Some((ReviewKind::from_code(kind)?, on))
            })
            .fold(Self::default(), |own, (kind, on)| own.with(kind, Some(on)))
    }
}

/// What a finding is about, from the fixed list of its review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FindingKind {
    /// The opening gives no reason to stay.
    Opening,
    /// A part is out of order, or the thread is lost.
    Order,
    /// The same thing is said again.
    Repetition,
    /// A stretch that drags.
    Drags,
    /// Hard to say, or to follow by ear.
    HardToSay,
    /// Something the title, the angle or the script promises is not kept.
    BrokenPromise,
    /// It stops short, or goes on once it is over.
    Ending,
    /// Wording that sounds made by a machine.
    MachineMade,
    /// A version: the meaning of the source is lost or changed.
    MeaningChanged,
    /// A version: an idiom carried over word by word.
    Idiom,
    /// A version: a unit, a name or a format left as the source had it.
    LeftAsWas,
    /// A picture, or the prompt of one, that does not show what its scene
    /// says.
    NotTheScene,
    /// A picture with the wrong number of people, limbs or things.
    WrongCount,
    /// A picture with a deformed face, hand or object.
    Deformed,
    /// A picture with broken or stray text.
    BrokenText,
    /// A picture with a watermark or a logo.
    Watermark,
    /// A character unlike the portrait the picture was drawn with.
    UnlikePortrait,
    /// A picture out of place for the time or the place of the story.
    OutOfPlace,
    /// A scene plan: two scenes in a row that would look the same.
    LooksAlike,
    /// A scene plan: a character or a place described in two ways.
    TwoWays,
    /// A scene plan: a prompt that asks for text, or for something a model
    /// that draws does badly.
    HardToDraw,
    /// A scene plan: a long stretch with one picture.
    LongStill,
    /// A clip where a face, a body or a thing is another one from one frame
    /// to the next.
    ChangesOnTheWay,
    /// A clip where things appear, vanish or merge.
    ComesAndGoes,
    /// A clip that moves otherwise than it was asked to.
    WrongMotion,
    /// A clip with a frame that breaks from the picture it started from.
    LeavesPicture,
    /// A dossier entry: the notes say less than it does, or something
    /// else.
    NotesDiffer,
    /// A dossier entry: no note holds it.
    NotInNotes,
    /// A dossier entry: a number, a date or a name is not the notes'.
    DetailDiffers,
    /// Two dossier entries that cannot both be so.
    Contradiction,
    /// A dossier entry marked as fact, which the notes tell as a legend, a
    /// rumour or a disputed claim.
    MythAsFact,
    /// A narration: words of the script nobody says.
    Skipped,
    /// A narration: a sentence that stops before its end.
    SentenceCut,
    /// A narration: words said twice.
    Repeated,
    /// A narration: words said as others.
    SaidOtherwise,
    /// A narration: words the script does not have.
    Added,
    /// A narration: a long silence inside a sentence.
    Silence,
    /// A post: the title and the thumbnail say the same thing.
    SameThing,
    /// A post: the first line, which the network shows before *more*, says
    /// nothing.
    WastedLine,
    /// A post: a tag that is not about the video.
    OffTopic,
    /// A post: a chapter named for something else than what is said there.
    WrongChapter,
    /// A post: it does not sound like the network it goes to.
    NetworkTone,
    /// A post: a slip in the language.
    LanguageSlip,
    /// A post: the thumbnail's text is hard to read small.
    HardToRead,
}

impl FindingKind {
    /// What the review of a script looks for.
    pub const SCRIPT: [FindingKind; 8] = [
        FindingKind::Opening,
        FindingKind::Order,
        FindingKind::Repetition,
        FindingKind::Drags,
        FindingKind::HardToSay,
        FindingKind::BrokenPromise,
        FindingKind::Ending,
        FindingKind::MachineMade,
    ];

    /// What the review of a version in another language looks for: what
    /// was lost on the way, before what any script is read for.
    pub const VERSION: [FindingKind; 11] = [
        FindingKind::MeaningChanged,
        FindingKind::Idiom,
        FindingKind::LeftAsWas,
        FindingKind::Opening,
        FindingKind::Order,
        FindingKind::Repetition,
        FindingKind::Drags,
        FindingKind::HardToSay,
        FindingKind::BrokenPromise,
        FindingKind::Ending,
        FindingKind::MachineMade,
    ];

    /// What the review of a scene plan looks for (#793).
    pub const PLAN: [FindingKind; 5] = [
        FindingKind::NotTheScene,
        FindingKind::LooksAlike,
        FindingKind::TwoWays,
        FindingKind::HardToDraw,
        FindingKind::LongStill,
    ];

    /// What the review of a scene's picture looks for (#791).
    pub const PICTURE: [FindingKind; 7] = [
        FindingKind::NotTheScene,
        FindingKind::WrongCount,
        FindingKind::Deformed,
        FindingKind::BrokenText,
        FindingKind::Watermark,
        FindingKind::UnlikePortrait,
        FindingKind::OutOfPlace,
    ];

    /// What the review of a clip looks for (#792).
    pub const CLIP: [FindingKind; 5] = [
        FindingKind::ChangesOnTheWay,
        FindingKind::ComesAndGoes,
        FindingKind::WrongMotion,
        FindingKind::LeavesPicture,
        FindingKind::BrokenText,
    ];

    /// Where a narration parts from its script (#795).
    pub const NARRATION: [FindingKind; 6] = [
        FindingKind::Skipped,
        FindingKind::SentenceCut,
        FindingKind::Repeated,
        FindingKind::SaidOtherwise,
        FindingKind::Added,
        FindingKind::Silence,
    ];

    /// What the review of a dossier's entries looks for (#794).
    pub const DOSSIER: [FindingKind; 5] = [
        FindingKind::NotInNotes,
        FindingKind::NotesDiffer,
        FindingKind::DetailDiffers,
        FindingKind::MythAsFact,
        FindingKind::Contradiction,
    ];

    /// What the review of the post texts looks for (#796).
    pub const POSTS: [FindingKind; 8] = [
        FindingKind::BrokenPromise,
        FindingKind::SameThing,
        FindingKind::WastedLine,
        FindingKind::OffTopic,
        FindingKind::WrongChapter,
        FindingKind::NetworkTone,
        FindingKind::LanguageSlip,
        FindingKind::HardToRead,
    ];

    /// Every kind, of every review.
    pub fn all() -> impl Iterator<Item = FindingKind> {
        // A version is looked at for all a script is.
        Self::VERSION
            .into_iter()
            .chain(Self::PICTURE)
            // A prompt can miss its scene as a picture does.
            .chain(
                Self::PLAN
                    .into_iter()
                    .filter(|kind| !Self::PICTURE.contains(kind)),
            )
            // Broken text is a picture's kind too.
            .chain(
                Self::CLIP
                    .into_iter()
                    .filter(|kind| !Self::PICTURE.contains(kind)),
            )
            .chain(Self::DOSSIER)
            .chain(Self::NARRATION)
            // Of the posts', a script can break its promise too.
            .chain(
                Self::POSTS
                    .into_iter()
                    .filter(|kind| *kind != FindingKind::BrokenPromise),
            )
    }

    /// Whether a finding of this kind on a scene plan holds a scene
    /// against another.
    pub(crate) fn holds_two_scenes(self) -> bool {
        matches!(self, FindingKind::LooksAlike | FindingKind::TwoWays)
    }

    /// The stable code it is stored and asked under.
    pub fn code(self) -> &'static str {
        match self {
            FindingKind::Opening => "opening",
            FindingKind::Order => "order",
            FindingKind::Repetition => "repetition",
            FindingKind::Drags => "drags",
            FindingKind::HardToSay => "hard_to_say",
            FindingKind::BrokenPromise => "broken_promise",
            FindingKind::Ending => "ending",
            FindingKind::MachineMade => "machine_made",
            FindingKind::MeaningChanged => "meaning_changed",
            FindingKind::Idiom => "idiom",
            FindingKind::LeftAsWas => "left_as_was",
            FindingKind::NotTheScene => "not_the_scene",
            FindingKind::WrongCount => "wrong_count",
            FindingKind::Deformed => "deformed",
            FindingKind::BrokenText => "broken_text",
            FindingKind::Watermark => "watermark",
            FindingKind::UnlikePortrait => "unlike_portrait",
            FindingKind::OutOfPlace => "out_of_place",
            FindingKind::LooksAlike => "looks_alike",
            FindingKind::TwoWays => "two_ways",
            FindingKind::HardToDraw => "hard_to_draw",
            FindingKind::LongStill => "long_still",
            FindingKind::ChangesOnTheWay => "changes_on_the_way",
            FindingKind::ComesAndGoes => "comes_and_goes",
            FindingKind::WrongMotion => "wrong_motion",
            FindingKind::LeavesPicture => "leaves_picture",
            FindingKind::NotesDiffer => "notes_differ",
            FindingKind::NotInNotes => "not_in_notes",
            FindingKind::DetailDiffers => "detail_differs",
            FindingKind::Contradiction => "contradiction",
            FindingKind::MythAsFact => "myth_as_fact",
            FindingKind::Skipped => "skipped",
            FindingKind::SentenceCut => "sentence_cut",
            FindingKind::Repeated => "repeated",
            FindingKind::SaidOtherwise => "said_otherwise",
            FindingKind::Added => "added",
            FindingKind::Silence => "silence",
            FindingKind::SameThing => "same_thing",
            FindingKind::WastedLine => "wasted_line",
            FindingKind::OffTopic => "off_topic",
            FindingKind::WrongChapter => "wrong_chapter",
            FindingKind::NetworkTone => "network_tone",
            FindingKind::LanguageSlip => "language_slip",
            FindingKind::HardToRead => "hard_to_read",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::all().find(|kind| kind.code() == code)
    }
}

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FindingWeight {
    /// Viewers would leave, misunderstand, or feel cheated.
    Serious,
    /// It would be better otherwise.
    Minor,
}

impl FindingWeight {
    pub const ALL: [FindingWeight; 2] = [FindingWeight::Serious, FindingWeight::Minor];

    pub fn code(self) -> &'static str {
        match self {
            FindingWeight::Serious => "serious",
            FindingWeight::Minor => "minor",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|weight| weight.code() == code)
    }
}

/// One thing a review found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Where, counted from 0: the sentence of a script, the field of a
    /// network's texts ([`PostField`]), the chapter, for a dossier entry
    /// which of those it was held against or, for a scene of a plan, the
    /// scene it was held against. `None` for a finding on
    /// the whole of it, or whose place does not exist.
    pub place: Option<usize>,
    /// `None` when the reviewer named none of its list.
    pub kind: Option<FindingKind>,
    pub weight: FindingWeight,
    /// What is wrong.
    pub what: String,
    /// Why it matters to who watches.
    pub why: String,
    /// What would mend it.
    pub mend: String,
    /// The user put it aside.
    pub dismissed: bool,
    /// What was heard there, for a narration's: its `what` is then the
    /// script's own words, and `why` and `mend` are empty.
    pub heard: Option<HeardAt>,
}

impl Finding {
    /// Each of its texts, in characters. The reviewer is asked for a
    /// sentence; a longer answer is cut.
    pub const MAX_TEXT_CHARS: usize = 600;
}

/// What a video keeps a review of: the kind of thing, and which one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReviewedThing {
    pub project: VideoProjectId,
    pub kind: ReviewKind,
    /// Which of the video's things of that kind: `current` or `pending`
    /// for its scripts, the generation that made it for a picture or a clip,
    /// the id of a bridge or of a dossier's entry, a plan's id and the
    /// place of a scene in it, a [`PostPart`] for its post texts. A review sent in batches keeps each thing's answer under a
    /// name of its own.
    pub name: String,
}

impl ReviewedThing {
    pub fn script(project: VideoProjectId, of: CheckedScript) -> Self {
        Self {
            project,
            kind: ReviewKind::Script,
            name: of.code().to_owned(),
        }
    }

    /// Scene `scene` of `plan`, counted from 0. Another plan has another
    /// id, so it starts with no review.
    pub fn scene(project: VideoProjectId, plan: ScenePlanId, scene: usize) -> Self {
        Self {
            project,
            kind: ReviewKind::ScenePlan,
            name: format!("{plan}:{scene}"),
        }
    }

    /// The picture `drawn` made. A picture never changes once it is drawn,
    /// so its generation names it wherever it goes: from waiting to in use,
    /// and never to the picture that takes its place.
    pub fn picture(project: VideoProjectId, drawn: GenerationId) -> Self {
        Self {
            project,
            kind: ReviewKind::Pictures,
            name: drawn.to_string(),
        }
    }

    /// The clip `made` made for a scene: as a picture, it never changes.
    pub fn clip(project: VideoProjectId, made: GenerationId) -> Self {
        Self {
            project,
            kind: ReviewKind::Clips,
            name: made.to_string(),
        }
    }

    /// A bridge over a cut, read as a clip.
    pub fn bridge(project: VideoProjectId, bridge: BridgeId) -> Self {
        Self {
            project,
            kind: ReviewKind::Clips,
            name: bridge.to_string(),
        }
    }

    /// One entry of the video's dossier.
    pub fn entry(project: VideoProjectId, entry: DossierEntryId) -> Self {
        Self {
            project,
            kind: ReviewKind::Dossier,
            name: entry.to_string(),
        }
    }

    /// One part of the video's post texts.
    pub fn post_part(project: VideoProjectId, part: PostPart) -> Self {
        Self {
            project,
            kind: ReviewKind::PostTexts,
            name: part.code().to_owned(),
        }
    }
}

/// One of the parts the review of a video's post texts keeps its findings
/// by (#796): each is out of date by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostPart {
    /// What nothing else places: a finding on all of them.
    Whole,
    /// A network's title, description and tags.
    Network(Network),
    /// The thumbnail's text, with its picture when one is saved.
    Thumbnail,
    Chapters,
}

impl PostPart {
    const WHOLE: &str = "all";
    const THUMBNAIL: &str = "thumbnail";
    const CHAPTERS: &str = "chapters";

    /// The name its review is kept under.
    pub fn code(self) -> &'static str {
        match self {
            PostPart::Whole => Self::WHOLE,
            PostPart::Network(network) => network.code(),
            PostPart::Thumbnail => Self::THUMBNAIL,
            PostPart::Chapters => Self::CHAPTERS,
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            Self::WHOLE => Some(PostPart::Whole),
            Self::THUMBNAIL => Some(PostPart::Thumbnail),
            Self::CHAPTERS => Some(PostPart::Chapters),
            code => code.parse().ok().map(PostPart::Network),
        }
    }
}

/// A field of a network's texts, as a finding's place counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PostField {
    Title,
    Description,
    Tags,
}

impl PostField {
    pub const ALL: [PostField; 3] = [PostField::Title, PostField::Description, PostField::Tags];

    pub fn place(self) -> usize {
        self as usize
    }

    pub fn at(place: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.place() == place)
    }
}

/// A review: what one thing read like to the model that does the AI
/// checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentReview {
    pub thing: ReviewedThing,
    /// What it read: a text whole, or the fingerprint of a file. The
    /// review is of this and of nothing that came after.
    pub subject: String,
    /// In the order of what it read; one on the whole of it goes first.
    pub findings: Vec<Finding>,
    pub reviewed_at: SystemTime,
    /// The model that reviewed it.
    pub model: String,
    /// The job that reviewed it, so a resumed job does not pay twice.
    pub job: Option<JobId>,
}

impl ContentReview {
    /// The most findings a review keeps, the serious ones first.
    pub const MAX_FINDINGS: usize = 40;

    /// Whether `subject` is what it read. Otherwise it is out of date.
    pub fn reads(&self, subject: &str) -> bool {
        self.subject == subject
    }

    /// The findings the user has not put aside, each with its number.
    pub fn open(&self) -> impl Iterator<Item = (usize, &Finding)> {
        self.findings
            .iter()
            .enumerate()
            .filter(|(_, finding)| !finding.dismissed)
    }

    /// Whether a finding the user has not put aside is serious.
    pub fn is_serious(&self) -> bool {
        self.open()
            .any(|(_, finding)| finding.weight == FindingWeight::Serious)
    }

    /// The sentence of the script it read, or the narration it heard read,
    /// that `finding` is about; `None` for a review of anything else.
    pub fn sentence_of(&self, finding: &Finding) -> Option<&str> {
        let text = match self.thing.kind {
            ReviewKind::Script => &self.subject,
            ReviewKind::Narration => crate::narration_check::subject_text(&self.subject),
            _ => return None,
        };
        crate::script::script_sentences(text)
            .get(finding.place?)
            .copied()
    }
}

/// The shape a reviewer answers in: each finding with its place (0 for the
/// whole), its kind out of `kinds`, its weight and its three texts. The
/// place is a script's `sentence`; see [`findings_schema_by`] for others.
pub fn findings_schema(kinds: &[FindingKind]) -> String {
    findings_schema_by(SENTENCE, kinds)
}

/// The field a script's finding names its place in.
const SENTENCE: &str = "sentence";

/// [`findings_schema`] for a review whose findings name their place in the
/// field `place`: a `picture` of several.
pub fn findings_schema_by(place: &str, kinds: &[FindingKind]) -> String {
    let kinds: Vec<&str> = kinds.iter().map(|kind| kind.code()).collect();
    serde_json::json!({
        "type": "object",
        "properties": {
            "findings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        place: {"type": "integer"},
                        "kind": {"type": "string", "enum": kinds},
                        "weight": {
                            "type": "string",
                            "enum": FindingWeight::ALL.map(FindingWeight::code),
                        },
                        "what": {"type": "string"},
                        "why": {"type": "string"},
                        "mend": {"type": "string"},
                    },
                    "required": [place, "kind", "weight", "what", "why", "mend"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["findings"],
        "additionalProperties": false,
    })
    .to_string()
}

/// The reviewer's answer is not in the shape it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unreadable review: {0}")]
pub struct ReviewAnswerError(pub String);

/// The list `name` of a reviewer's answer.
pub(crate) fn listed<'a>(
    root: &'a serde_json::Value,
    name: &str,
) -> Result<&'a Vec<serde_json::Value>, ReviewAnswerError> {
    root.get(name)
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| ReviewAnswerError(format!("no list of {name}")))
}

/// A number the prompt gave from 1, counted from 0; `None` for 0 and for
/// what is no such number.
pub(crate) fn number_in(value: Option<&serde_json::Value>) -> Option<usize> {
    usize::try_from(value?.as_i64()?).ok()?.checked_sub(1)
}

/// The finding `item` of an answer holds, with no place yet; `None` when it
/// says nothing. A kind off the list leaves it without one, and a weight
/// off the list makes it minor.
pub(crate) fn finding_in(item: &serde_json::Value) -> Result<Option<Finding>, ReviewAnswerError> {
    if !item.is_object() {
        return Err(ReviewAnswerError("a finding is not an object".to_owned()));
    }
    let field = |name: &str| item.get(name).and_then(serde_json::Value::as_str);
    let text = |name: &str| -> String {
        field(name)
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(Finding::MAX_TEXT_CHARS)
            .collect()
    };
    let (what, why, mend) = (text("what"), text("why"), text("mend"));
    if what.is_empty() && why.is_empty() && mend.is_empty() {
        return Ok(None);
    }
    Ok(Some(Finding {
        place: None,
        kind: field("kind").and_then(FindingKind::from_code),
        weight: field("weight")
            .and_then(FindingWeight::from_code)
            .unwrap_or(FindingWeight::Minor),
        what,
        why,
        mend,
        heard: None,
        dismissed: false,
    }))
}

/// The findings of the reviewer's `answer` about a thing of `places`
/// places (the sentences of a script).
///
/// A finding is never lost to a slip: one that names a place that does not
/// exist keeps its words and no place, and one whose kind or weight is off
/// the list keeps them without a kind, and as minor. One that says nothing
/// is left out. Past [`ContentReview::MAX_FINDINGS`] the serious ones stay.
pub fn review_findings(answer: &str, places: usize) -> Result<Vec<Finding>, ReviewAnswerError> {
    review_findings_by(SENTENCE, answer, places)
}

/// [`review_findings`] of an answer asked for with [`findings_schema_by`]
/// the same `place`.
pub fn review_findings_by(
    place: &str,
    answer: &str,
    places: usize,
) -> Result<Vec<Finding>, ReviewAnswerError> {
    let root: serde_json::Value =
        serde_json::from_str(answer).map_err(|error| ReviewAnswerError(error.to_string()))?;
    let mut findings = Vec::new();
    for item in listed(&root, "findings")? {
        let Some(finding) = finding_in(item)? else {
            continue;
        };
        findings.push(Finding {
            place: number_in(item.get(place)).filter(|index| *index < places),
            ..finding
        });
    }
    findings.sort_by_key(|finding| finding.place);
    Ok(most_serious(findings))
}

/// As many of `findings` as a review keeps, the serious ones first, in the
/// order they are in.
pub(crate) fn most_serious(findings: Vec<Finding>) -> Vec<Finding> {
    let mut placed: Vec<(usize, Finding)> = findings.into_iter().enumerate().collect();
    // Keeps the order among equals.
    placed.sort_by_key(|(_, finding)| finding.weight);
    placed.truncate(ContentReview::MAX_FINDINGS);
    placed.sort_by_key(|(place, _)| *place);
    placed.into_iter().map(|(_, finding)| finding).collect()
}

/// Why a review that was to run by itself did not start. Nothing was sent
/// or paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReviewHeld {
    /// It would pass the video's spend cap.
    Cap,
    /// It would reach a provider's budget.
    Budget,
    /// The model that does the AI checks has no price here.
    NoPrice,
    /// No key is saved for who does the AI checks.
    NoKey,
    /// Its provider offers the model of the AI checks no more.
    Gone,
}

impl ReviewHeld {
    pub const ALL: [ReviewHeld; 5] = [
        ReviewHeld::Cap,
        ReviewHeld::Budget,
        ReviewHeld::NoPrice,
        ReviewHeld::NoKey,
        ReviewHeld::Gone,
    ];

    pub fn code(self) -> &'static str {
        match self {
            ReviewHeld::Cap => "cap",
            ReviewHeld::Budget => "budget",
            ReviewHeld::NoPrice => "no_price",
            ReviewHeld::NoKey => "no_key",
            ReviewHeld::Gone => "gone",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.code() == code)
    }
}

impl fmt::Display for ReviewHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// A review that runs by itself once the work it reads ends: what the
/// switch asked for when that work was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueReview {
    /// The work it waits for.
    pub after: JobId,
    pub kind: ReviewKind,
    /// The video whose thing it reads. A version being made has none
    /// saved until its work ends.
    pub project: VideoProjectId,
    /// The user saw the estimate, with the review in it, and chose to go
    /// past a limit: the review does not stop at that limit.
    pub confirmed: bool,
    /// Why it did not start, once its time came.
    pub held: Option<ReviewHeld>,
}

/// Where reviews are kept.
pub trait ContentReviewRepository: Send + Sync {
    /// The reviews of a video, of every kind.
    fn reviews(&self, project: VideoProjectId) -> Result<Vec<ContentReview>, RepositoryError>;

    fn review(&self, thing: &ReviewedThing) -> Result<Option<ContentReview>, RepositoryError>;

    /// Saves a review in place of the thing's earlier one.
    fn save_review(&self, review: &ContentReview) -> Result<(), RepositoryError> {
        self.save_reviews(std::slice::from_ref(review))
    }

    /// Saves what one answer said of several things, each in place of the
    /// thing's earlier review: all of them, or none.
    fn save_reviews(&self, reviews: &[ContentReview]) -> Result<(), RepositoryError>;

    fn drop_review(&self, thing: &ReviewedThing) -> Result<(), RepositoryError>;

    /// Moves a thing's review to another name, in place of the one there:
    /// a new script was accepted.
    fn move_review(&self, from: &ReviewedThing, to: &str) -> Result<(), RepositoryError>;

    /// Puts finding `index` of the review made at `reviewed_at` aside, or
    /// back. Nothing changes when another review took its place.
    fn dismiss_finding(
        &self,
        thing: &ReviewedThing,
        reviewed_at: SystemTime,
        index: usize,
        dismissed: bool,
    ) -> Result<bool, RepositoryError>;

    /// The reviews that wait for their work to end, and those that did not
    /// start.
    fn due_reviews(&self) -> Result<Vec<DueReview>, RepositoryError>;

    /// Notes a review that is due once its work ends, or what became of
    /// it.
    fn save_due_review(&self, due: &DueReview) -> Result<(), RepositoryError>;

    fn drop_due_review(&self, after: JobId, kind: ReviewKind) -> Result<(), RepositoryError>;
}

#[cfg(test)]
#[path = "content_review_tests.rs"]
mod tests;
