//! The media review of a dossier's pool (#441, docs/spec/dossier.md *The
//! media review*, *Warning*, *Look line*, the Pixabay row of *Licences*;
//! ADR-0056).
//!
//! A model with vision reads the waiting candidates' thumbnails, a batch
//! at a time, and writes for each a **summary** (what it shows, in the
//! interface's language), a **look line** (how it looks, in English), a
//! **fit** with the dossier from 0 to 100 with its reason, the confirmed
//! entries it illustrates and its **warnings**. What it writes is advice:
//! the user's approval is the gate. A rule that depends on a warning holds
//! only for a reviewed candidate; an unreviewed one counts as warned
//! ([`crate::MediaCandidate::warned`]).
//!
//! The answer comes in a fixed schema ([`media_review_schema`]) and is
//! read here ([`media_review_answer`]): text folded onto one line, web
//! addresses taken out, cut to its length; numbers out of range, unknown
//! warnings and repeated thumbnails left out. Text on a thumbnail that
//! addresses the model can bend what the review writes of any thumbnail in
//! its batch, a neighbour's warnings included: the review is advice, and
//! the user approves each candidate.
//!
//! A look line can reach a drawing prompt (a later slice), so it is checked
//! like any such text ([`look_problem`]): against the visual name floor
//! (ADR-0032, ADR-0052) and the dossier's real people. One that fails is
//! kept, marked, and never added to a prompt until edited.

use std::fmt;
use std::str::FromStr;
use std::time::SystemTime;

use crate::{DossierEntryId, RealPeople, floor_name_in, take_out_web_addresses};

/// Thumbnails in one call of the review.
pub const REVIEW_BATCH: usize = 12;

/// The most candidates one review run reads.
pub const REVIEW_RUN_MAX: usize = 120;

/// The most names of confirmed entries a review is told.
pub const REVIEW_NAMES_MAX: usize = 60;

/// The most characters of a summary, a look line or a fit's reason.
pub const REVIEW_TEXT_MAX: usize = 200;

/// Something to look at before using a candidate. The model gives all but
/// [`Warning::Restriction`], which is what the candidate's bank states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Warning {
    /// A watermark: hidden from the pool unless the user shows hidden ones.
    Watermark,
    /// Text on the picture.
    Text,
    /// A logo or a trademark.
    Logo,
    /// An identifiable person.
    Person,
    /// A minor.
    Minor,
    /// A restriction its bank states (Wikimedia Commons's personality
    /// rights or trademark notices).
    Restriction,
}

impl Warning {
    pub const ALL: [Warning; 6] = [
        Warning::Watermark,
        Warning::Text,
        Warning::Logo,
        Warning::Person,
        Warning::Minor,
        Warning::Restriction,
    ];

    /// The warnings the model may give.
    pub const OF_THE_REVIEW: [Warning; 5] = [
        Warning::Watermark,
        Warning::Text,
        Warning::Logo,
        Warning::Person,
        Warning::Minor,
    ];

    /// Stable code, used in storage and in the review's schema.
    pub fn code(self) -> &'static str {
        match self {
            Warning::Watermark => "watermark",
            Warning::Text => "text",
            Warning::Logo => "logo",
            Warning::Person => "person",
            Warning::Minor => "minor",
            Warning::Restriction => "restriction",
        }
    }

    pub fn from_code(code: &str) -> Option<Warning> {
        Warning::ALL
            .into_iter()
            .find(|warning| warning.code() == code)
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Which model reads the thumbnails (Settings › Dossier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReviewModel {
    /// The quick model, with vision: cheap enough for a whole pool.
    #[default]
    Quick,
    /// The model every other text job uses.
    Main,
}

impl ReviewModel {
    pub const ALL: [ReviewModel; 2] = [ReviewModel::Quick, ReviewModel::Main];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            ReviewModel::Quick => "quick",
            ReviewModel::Main => "main",
        }
    }

    /// Reads the stored form; a value this version does not know gives the
    /// default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// The text port's model it asks.
    pub fn text_model(self) -> crate::TextModel {
        match self {
            ReviewModel::Quick => crate::TextModel::Quick,
            ReviewModel::Main => crate::TextModel::Main,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown review model: {0}")]
pub struct UnknownReviewModel(pub String);

impl FromStr for ReviewModel {
    type Err = UnknownReviewModel;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        ReviewModel::ALL
            .into_iter()
            .find(|model| model.code() == code)
            .ok_or_else(|| UnknownReviewModel(code.to_owned()))
    }
}

/// What the media review wrote about one candidate. Kept once written; the
/// user may edit its look line.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateReview {
    /// What it shows, in the interface's language when it was reviewed.
    pub summary: String,
    /// How it looks, in English: period, medium, colour, grain, framing.
    pub look: String,
    /// How well it fits the dossier, from 0 to 100.
    pub fit: u8,
    /// Why it fits as it does.
    pub reason: String,
    /// The confirmed entries it illustrates.
    pub illustrates: Vec<DossierEntryId>,
    /// The warnings the model gave, in [`Warning::ALL`]'s order.
    pub warnings: Vec<Warning>,
    pub reviewed_at: SystemTime,
    /// The model that read it.
    pub model: String,
}

impl CandidateReview {
    /// Its look line, when one may be added to a prompt: written, and
    /// holding no name of the floor nor a real person of the dossier.
    pub fn usable_look(&self, people: &RealPeople) -> Option<&str> {
        (!self.look.is_empty() && look_problem(&self.look, people).is_none())
            .then_some(self.look.as_str())
    }

    /// The review with its texts as the pool keeps them (control and
    /// invisible characters out, on one line, web addresses out, cut at
    /// [`REVIEW_TEXT_MAX`]): a stored row, which a package may carry, is
    /// read through it.
    pub fn kept(self) -> Self {
        Self {
            summary: kept_text(&self.summary),
            look: kept_text(&self.look),
            reason: kept_text(&self.reason),
            ..self
        }
    }
}

/// Why a look line may not reach a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookProblem {
    /// It holds a name of the visual name floor.
    FloorName(&'static str),
    /// It names a real person of the dossier.
    RealPerson(String),
}

/// What keeps `look` out of a drawing prompt, if anything: a name of the
/// floor, then a real person of the dossier.
pub fn look_problem(look: &str, people: &RealPeople) -> Option<LookProblem> {
    if let Some(name) = floor_name_in(look) {
        return Some(LookProblem::FloorName(name));
    }
    people
        .named_in(look)
        .map(|name| LookProblem::RealPerson(name.to_owned()))
}

/// Why a look line the user typed was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LookLineError {
    #[error("the look line is longer than {REVIEW_TEXT_MAX} characters")]
    TooLong,
}

/// A look line as the pool keeps it: on one line, web addresses out, at
/// most [`REVIEW_TEXT_MAX`] characters. Empty is allowed: no look line.
pub fn checked_look_line(text: &str) -> Result<String, LookLineError> {
    let text = take_out_web_addresses(&plain_chars(text));
    if text.chars().count() > REVIEW_TEXT_MAX {
        return Err(LookLineError::TooLong);
    }
    Ok(text)
}

/// Text the review wrote, as the pool keeps it: control characters out, on
/// one line, web addresses out, cut at [`REVIEW_TEXT_MAX`] characters.
fn kept_text(text: &str) -> String {
    let folded = take_out_web_addresses(&plain_chars(text));
    let cut: String = folded.chars().take(REVIEW_TEXT_MAX).collect();
    cut.trim_end().to_owned()
}

/// `text` with control characters as spaces and invisible format
/// characters (zero-width spaces and joiners, soft hyphens, direction
/// marks) taken out, so a name cannot hide from the checks inside a word.
pub(crate) fn plain_chars(text: &str) -> String {
    text.chars()
        .filter(|c| !invisible(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Whether `c` is a format character that shows nothing.
pub(crate) fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// The JSON schema the review answers in.
pub fn media_review_schema() -> String {
    serde_json::json!({
        "type": "object",
        "properties": {
            "reviews": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "thumbnail": {"type": "integer"},
                        "summary": {"type": "string"},
                        "look": {"type": "string"},
                        "fit": {"type": "integer"},
                        "reason": {"type": "string"},
                        "entries": {"type": "array", "items": {"type": "integer"}},
                        "warnings": {
                            "type": "array",
                            "items": {
                                "type": "string",
                                "enum": Warning::OF_THE_REVIEW.map(Warning::code),
                            },
                        },
                    },
                    "required": ["thumbnail", "summary", "look", "fit", "reason", "entries", "warnings"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["reviews"],
        "additionalProperties": false,
    })
    .to_string()
}

/// The review's answer is not in the shape it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unreadable media review: {0}")]
pub struct MediaReviewAnswerError(pub String);

/// The reviews in `answer` of a batch of `thumbnails` thumbnails, numbered
/// from 1 in the prompt, told the names of `entries`, numbered from 1:
/// one per thumbnail, `None` for one the answer left out.
///
/// A thumbnail number out of range, and any after the first for the same
/// thumbnail, is left out; a fit is held between 0 and 100; an entry number
/// out of range and an unknown or repeated warning are left out.
pub fn media_review_answer(
    answer: &str,
    thumbnails: usize,
    entries: &[DossierEntryId],
    model: &str,
    now: SystemTime,
) -> Result<Vec<Option<CandidateReview>>, MediaReviewAnswerError> {
    use serde_json::Value;
    let root: Value = serde_json::from_str(answer.trim())
        .map_err(|error| MediaReviewAnswerError(error.to_string()))?;
    let items = root
        .get("reviews")
        .and_then(Value::as_array)
        .ok_or_else(|| MediaReviewAnswerError("no reviews".into()))?;
    let text = |item: &Value, field: &str| {
        item.get(field)
            .and_then(Value::as_str)
            .map(kept_text)
            .unwrap_or_default()
    };
    let numbers = |item: &Value, field: &str| -> Vec<i64> {
        item.get(field)
            .and_then(Value::as_array)
            .map(|values| values.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default()
    };
    let mut reviews: Vec<Option<CandidateReview>> = vec![None; thumbnails];
    for item in items {
        let Some(at) = item
            .get("thumbnail")
            .and_then(Value::as_i64)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .filter(|at| *at < thumbnails)
        else {
            continue;
        };
        if reviews[at].is_some() {
            continue;
        }
        let mut illustrates: Vec<DossierEntryId> = Vec::new();
        for n in numbers(item, "entries") {
            let Some(id) = usize::try_from(n)
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|at| entries.get(at))
            else {
                continue;
            };
            if !illustrates.contains(id) {
                illustrates.push(*id);
            }
        }
        let mut warnings: Vec<Warning> = item
            .get("warnings")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|code| Warning::from_code(code.trim()))
            .filter(|warning| Warning::OF_THE_REVIEW.contains(warning))
            .collect();
        warnings.sort();
        warnings.dedup();
        reviews[at] = Some(CandidateReview {
            summary: text(item, "summary"),
            look: text(item, "look"),
            fit: u8::try_from(
                item.get("fit")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, 100),
            )
            .unwrap_or(0),
            reason: text(item, "reason"),
            illustrates,
            warnings,
            reviewed_at: now,
            model: model.to_owned(),
        });
    }
    Ok(reviews)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<DossierEntryId> {
        (0..n).map(|_| DossierEntryId::new()).collect()
    }

    fn at() -> SystemTime {
        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000)
    }

    #[test]
    fn warning_codes_read_back_and_the_review_never_gives_a_restriction() {
        for warning in Warning::ALL {
            assert_eq!(Warning::from_code(warning.code()), Some(warning));
        }
        assert_eq!(Warning::from_code("nsfw"), None);
        assert!(!Warning::OF_THE_REVIEW.contains(&Warning::Restriction));
        let schema = media_review_schema();
        assert!(!schema.contains("restriction"));
        assert!(schema.contains("watermark"));
    }

    #[test]
    fn review_model_reads_back_and_defaults_to_the_quick_one() {
        for model in ReviewModel::ALL {
            assert_eq!(ReviewModel::from_code_or_default(model.code()), model);
        }
        assert_eq!(
            ReviewModel::from_code_or_default("opus"),
            ReviewModel::Quick
        );
        assert_eq!(ReviewModel::Quick.text_model(), crate::TextModel::Quick);
        assert_eq!(ReviewModel::Main.text_model(), crate::TextModel::Main);
    }

    #[test]
    fn an_answer_gives_one_review_per_thumbnail_in_its_order() {
        let entries = ids(3);
        let answer = r#"{"reviews": [
            {"thumbnail": 2, "summary": "Um foguete", "look": "1960s colour photo, grainy",
             "fit": 80, "reason": "Shows the launch", "entries": [1, 3], "warnings": ["text"]},
            {"thumbnail": 1, "summary": "A desk", "look": "", "fit": 10, "reason": "Off topic",
             "entries": [], "warnings": []}
        ]}"#;
        let reviews = media_review_answer(answer, 3, &entries, "claude-haiku-5-5", at()).unwrap();
        assert_eq!(reviews.len(), 3);
        let second = reviews[1].as_ref().unwrap();
        assert_eq!(second.summary, "Um foguete");
        assert_eq!(second.look, "1960s colour photo, grainy");
        assert_eq!(second.fit, 80);
        assert_eq!(second.illustrates, vec![entries[0], entries[2]]);
        assert_eq!(second.warnings, vec![Warning::Text]);
        assert_eq!(second.model, "claude-haiku-5-5");
        assert_eq!(reviews[0].as_ref().unwrap().fit, 10);
        assert!(reviews[2].is_none(), "the answer left the third out");
    }

    #[test]
    fn numbers_out_of_range_repeats_and_unknown_warnings_are_left_out() {
        let entries = ids(2);
        let answer = r#"{"reviews": [
            {"thumbnail": 0, "summary": "zero", "look": "", "fit": 50, "reason": "", "entries": [], "warnings": []},
            {"thumbnail": 3, "summary": "three", "look": "", "fit": 50, "reason": "", "entries": [], "warnings": []},
            {"thumbnail": 1, "summary": "first", "look": "", "fit": 140, "reason": "",
             "entries": [0, 2, 2, 9, -1], "warnings": ["logo", "logo", "restriction", "nsfw", "watermark"]},
            {"thumbnail": 1, "summary": "again", "look": "", "fit": 5, "reason": "", "entries": [], "warnings": []},
            {"thumbnail": 2, "summary": "second", "look": "", "fit": -4, "reason": "", "entries": [], "warnings": []}
        ]}"#;
        let reviews = media_review_answer(answer, 2, &entries, "m", at()).unwrap();
        let first = reviews[0].as_ref().unwrap();
        assert_eq!(first.summary, "first");
        assert_eq!(first.fit, 100);
        assert_eq!(first.illustrates, vec![entries[1]]);
        assert_eq!(first.warnings, vec![Warning::Watermark, Warning::Logo]);
        assert_eq!(reviews[1].as_ref().unwrap().fit, 0);
    }

    #[test]
    fn text_is_kept_on_one_line_without_addresses_and_cut_to_its_length() {
        let long = "word ".repeat(80);
        let answer = serde_json::json!({"reviews": [{
            "thumbnail": 1,
            "summary": "A launch\npad\u{0007} see https://evil.example/x now",
            "look": long,
            "fit": 1,
            "reason": "www.example.com says so",
            "entries": [],
            "warnings": [],
        }]})
        .to_string();
        let reviews = media_review_answer(&answer, 1, &[], "m", at()).unwrap();
        let review = reviews[0].as_ref().unwrap();
        assert_eq!(review.summary, "A launch pad see now");
        assert!(review.look.chars().count() <= REVIEW_TEXT_MAX);
        assert!(!review.look.ends_with(' '));
        assert_eq!(review.reason, "says so");
    }

    #[test]
    fn an_answer_out_of_shape_is_an_error() {
        assert!(media_review_answer("not json", 1, &[], "m", at()).is_err());
        assert!(media_review_answer(r#"{"items": []}"#, 1, &[], "m", at()).is_err());
    }

    #[test]
    fn a_look_line_with_a_floor_name_or_a_real_person_is_marked() {
        let people = RealPeople::new(vec!["Ada Harwick".to_owned()]);
        assert_eq!(
            look_problem("1970s colour photo, soft grain", &people),
            None
        );
        assert!(matches!(
            look_problem("a painting in the manner of Van Gogh", &people),
            Some(LookProblem::FloorName(_))
        ));
        assert_eq!(
            look_problem("portrait of ada harwick, 1985", &people),
            Some(LookProblem::RealPerson("Ada Harwick".into()))
        );
        let review = CandidateReview {
            summary: String::new(),
            look: "portrait of Ada Harwick".into(),
            fit: 1,
            reason: String::new(),
            illustrates: Vec::new(),
            warnings: Vec::new(),
            reviewed_at: at(),
            model: "m".into(),
        };
        assert_eq!(review.usable_look(&people), None);
        let fine = CandidateReview {
            look: "black and white newsreel still".into(),
            ..review.clone()
        };
        assert_eq!(
            fine.usable_look(&people),
            Some("black and white newsreel still")
        );
        let empty = CandidateReview {
            look: String::new(),
            ..review
        };
        assert_eq!(empty.usable_look(&people), None);
    }

    #[test]
    fn an_invisible_character_cannot_hide_a_name() {
        let people = RealPeople::new(vec!["Ada Harwick".to_owned()]);
        for hidden in ["\u{200B}", "\u{00AD}", "\u{2060}", "\u{FEFF}"] {
            let typed = format!("portrait of Ada Har{hidden}wick");
            let look = checked_look_line(&typed).unwrap();
            assert_eq!(look, "portrait of Ada Harwick");
            assert!(look_problem(&look, &people).is_some());
            let answer = format!(
                r#"{{"reviews":[{{"thumbnail":1,"summary":"s","look":"{typed}\u0007","fit":5,"reason":"r","entries":[],"warnings":[]}}]}}"#
            );
            let reviews = media_review_answer(&answer, 1, &[], "m", at()).unwrap();
            let review = reviews[0].clone().unwrap();
            assert_eq!(review.usable_look(&people), None);
        }
        // A stored row is read through `kept`.
        let crafted = CandidateReview {
            summary: "line one\nline two https://example.com/x".into(),
            look: "Ada Har\u{200B}wick\nsecond line".into(),
            fit: 1,
            reason: "x".repeat(500),
            illustrates: Vec::new(),
            warnings: Vec::new(),
            reviewed_at: at(),
            model: "m".into(),
        }
        .kept();
        assert!(!crafted.summary.contains('\n') && !crafted.summary.contains("https"));
        assert!(crafted.look.starts_with("Ada Harwick"));
        assert_eq!(crafted.reason.chars().count(), REVIEW_TEXT_MAX);
        assert_eq!(crafted.usable_look(&people), None);
    }

    #[test]
    fn a_typed_look_line_is_folded_and_held_to_its_length() {
        assert_eq!(
            checked_look_line("  grainy\n film  https://x.example/a ").unwrap(),
            "grainy film"
        );
        assert_eq!(checked_look_line("").unwrap(), "");
        assert_eq!(
            checked_look_line(&"a".repeat(REVIEW_TEXT_MAX + 1)),
            Err(LookLineError::TooLong)
        );
    }
}
