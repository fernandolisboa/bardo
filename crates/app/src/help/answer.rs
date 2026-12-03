//! What Bardo checks (docs/spec/ask-bardo.md, "What Bardo checks"): the
//! model's answer is read against what was sent for the question before
//! anything of it is shown.
//!
//! - A source must be a unit that was sent; others are dropped, and an
//!   answer left with none says the guide does not confirm it.
//! - A step's place must be one of the places sent, or the step loses its
//!   pointer; its anchor must be one of that place's, or the pointer
//!   lights nothing.
//! - A name in bold must occur in the units or among the names of the
//!   places and anchors sent, or it loses its bold and the answer says it
//!   names something the guide does not.
//! - Texts are plain text with bold: links and web addresses go. At most
//!   [`MAX_STEPS`] steps.
//! - A look names sections of the map not sent yet, at most
//!   [`MAX_LOOK_SECTIONS`] of them and [`MAX_LOOK_WORDS`] words; one with
//!   none left is *not covered*.

use serde::{Deserialize, Serialize};

use crate::guide::{GuideExcerpt, fold, plain_text};
use crate::help::request::{
    HelpCall, HelpSent, MAX_LOOK_SECTIONS, MAX_LOOK_WORDS, MAX_REPLY_CHARS, MAX_STEP_CHARS,
    MAX_STEPS, cut,
};
use crate::{Guide, TourAnchor, place_catalog::CatalogPlace};

/// How many of the units sent a *not covered* made from an empty look
/// gives as the nearest sections.
const NEAREST: usize = 3;

/// What kind of reply the model gave, after the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerKind {
    Answer,
    /// A question back: the request was unclear.
    Question,
    NotCovered,
    OutOfScope,
}

/// Where a step's *Show me* goes: a place sent, and one of its anchors,
/// or none (it opens the place and lights nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpPointer {
    pub place: CatalogPlace,
    pub anchor: Option<TourAnchor>,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpStep {
    /// Plain text with `**bold**` names.
    pub text: String,
    pub pointer: Option<HelpPointer>,
}

/// A checked reply to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpAnswer {
    pub kind: AnswerKind,
    /// Plain text with `**bold**` names.
    pub reply: String,
    pub steps: Vec<HelpStep>,
    /// Units sent, as `page#section` (or `page` for an introduction).
    pub sources: Vec<String>,
    /// An answer with no source left: the guide does not confirm it.
    pub unconfirmed: bool,
    /// A name was in bold that nothing sent has: it is shown plain.
    pub unknown_names: bool,
}

/// What the first call may ask for instead of answering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpReply {
    Answer(HelpAnswer),
    /// The sections to add for the second call, checked and within the
    /// limits.
    Look(Vec<GuideExcerpt>),
}

/// The model's answer is not in the shape it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unreadable help answer: {0}")]
pub struct HelpAnswerError(pub String);

#[derive(Deserialize)]
struct RawStep {
    text: String,
    #[serde(default)]
    place: String,
    #[serde(default)]
    anchor: String,
}

#[derive(Deserialize)]
struct RawAnswer {
    kind: String,
    #[serde(default)]
    reply: String,
    #[serde(default)]
    steps: Vec<RawStep>,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    look: Vec<String>,
}

/// Checks `answer`, the model's JSON for `call` of the question `sent`.
pub fn check_answer(
    guide: &Guide,
    sent: &HelpSent,
    call: HelpCall,
    answer: &str,
) -> Result<HelpReply, HelpAnswerError> {
    // The error names where, never what: the model's text may echo the
    // question, which is never logged (the failure's detail is).
    let raw: RawAnswer = serde_json::from_str(answer).map_err(|e| {
        HelpAnswerError(format!(
            "not the JSON asked for (line {}, column {})",
            e.line(),
            e.column()
        ))
    })?;
    let kind = match raw.kind.as_str() {
        "answer" => AnswerKind::Answer,
        "question" => AnswerKind::Question,
        "not_covered" => AnswerKind::NotCovered,
        "out_of_scope" => AnswerKind::OutOfScope,
        "look" => {
            // A look in the second call has no call left to take it.
            let looked = match call {
                HelpCall::First => checked_look(guide, sent, &raw.look),
                HelpCall::Second => Vec::new(),
            };
            if !looked.is_empty() {
                return Ok(HelpReply::Look(looked));
            }
            let nearest = nearest(sent);
            let mut checker = Names::new(sent);
            let reply = checker.text(&raw.reply, MAX_REPLY_CHARS);
            return Ok(HelpReply::Answer(HelpAnswer {
                kind: AnswerKind::NotCovered,
                reply,
                steps: Vec::new(),
                sources: nearest,
                unconfirmed: false,
                unknown_names: checker.unknown,
            }));
        }
        _ => return Err(HelpAnswerError("an unknown kind".to_owned())),
    };

    let mut sources: Vec<String> = Vec::new();
    for source in raw.sources {
        let source = source.trim().to_owned();
        if source.contains('#') && sent.was_sent(&source) && !sources.contains(&source) {
            sources.push(source);
        }
    }

    // Not covered names the nearest sections; when the model gave none
    // that were sent, the retrieval's best are the nearest.
    if kind == AnswerKind::NotCovered && sources.is_empty() {
        sources = nearest(sent);
    }

    let mut names = Names::new(sent);
    let reply = names.text(&raw.reply, MAX_REPLY_CHARS);
    // A question back, not covered and out of scope have no steps.
    let steps = match kind {
        AnswerKind::Answer => raw
            .steps
            .iter()
            .map(|step| HelpStep {
                text: names.text(&step.text, MAX_STEP_CHARS),
                pointer: pointer(sent, step.place.trim(), step.anchor.trim()),
            })
            .filter(|step| !step.text.is_empty())
            .take(MAX_STEPS)
            .collect(),
        _ => Vec::new(),
    };
    Ok(HelpReply::Answer(HelpAnswer {
        kind,
        unconfirmed: kind == AnswerKind::Answer && sources.is_empty(),
        reply,
        steps,
        sources,
        unknown_names: names.unknown,
    }))
}

/// The best sections sent: the nearest to a question the guide does not
/// answer.
fn nearest(sent: &HelpSent) -> Vec<String> {
    sent.units()
        .filter(|unit| unit.section.is_some())
        .take(NEAREST)
        .map(GuideExcerpt::source)
        .collect()
}

impl HelpAnswer {
    /// The answer as text: its lead, then its steps numbered, with bold
    /// names as written. What a follow-up sends as the earlier answer.
    pub fn as_text(&self) -> String {
        let mut out = self.reply.clone();
        for (number, step) in self.steps.iter().enumerate() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("{}. {}", number + 1, step.text));
        }
        out
    }
}

impl HelpAnswer {
    /// What *Copy* copies: the answer as plain text, its bold marks
    /// removed.
    pub fn as_plain_text(&self) -> String {
        self.as_text().replace("**", "")
    }
}

impl AnswerKind {
    /// Stable code, used in the saved answer.
    pub fn code(self) -> &'static str {
        match self {
            AnswerKind::Answer => "answer",
            AnswerKind::Question => "question",
            AnswerKind::NotCovered => "not_covered",
            AnswerKind::OutOfScope => "out_of_scope",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        [
            AnswerKind::Answer,
            AnswerKind::Question,
            AnswerKind::NotCovered,
            AnswerKind::OutOfScope,
        ]
        .into_iter()
        .find(|kind| kind.code() == code)
    }
}

/// A checked answer as it is saved: places and anchors by their codes, so
/// it reads back after an update.
#[derive(Serialize, Deserialize)]
struct SavedAnswer {
    kind: String,
    reply: String,
    steps: Vec<SavedStep>,
    sources: Vec<String>,
    #[serde(default)]
    unconfirmed: bool,
    #[serde(default)]
    unknown_names: bool,
}

#[derive(Serialize, Deserialize)]
struct SavedStep {
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<String>,
}

impl HelpAnswer {
    /// The answer in the form it is saved in.
    pub fn to_saved(&self) -> String {
        let saved = SavedAnswer {
            kind: self.kind.code().to_owned(),
            reply: self.reply.clone(),
            steps: self
                .steps
                .iter()
                .map(|step| SavedStep {
                    text: step.text.clone(),
                    place: step.pointer.map(|pointer| pointer.place.code()),
                    anchor: step
                        .pointer
                        .and_then(|pointer| pointer.anchor)
                        .map(TourAnchor::code),
                })
                .collect(),
            sources: self.sources.clone(),
            unconfirmed: self.unconfirmed,
            unknown_names: self.unknown_names,
        };
        serde_json::to_string(&saved).expect("a saved answer serializes")
    }

    /// An answer read back from its saved form. A step whose place this
    /// version no longer has keeps its text without a pointer, and one
    /// whose anchor the place no longer has points at the place alone.
    pub fn from_saved(saved: &str) -> Result<HelpAnswer, HelpAnswerError> {
        let saved: SavedAnswer =
            serde_json::from_str(saved).map_err(|e| HelpAnswerError(e.to_string()))?;
        let kind = AnswerKind::from_code(&saved.kind)
            .ok_or_else(|| HelpAnswerError(format!("unknown kind {:?}", saved.kind)))?;
        Ok(HelpAnswer {
            kind,
            reply: saved.reply,
            steps: saved
                .steps
                .into_iter()
                .map(|step| HelpStep {
                    pointer: step
                        .place
                        .as_deref()
                        .and_then(CatalogPlace::parse)
                        .map(|place| HelpPointer {
                            place,
                            anchor: step
                                .anchor
                                .as_deref()
                                .and_then(|code| place.anchor(code))
                                .map(|anchor| anchor.anchor),
                        }),
                    text: step.text,
                })
                .collect(),
            sources: saved.sources,
            unconfirmed: saved.unconfirmed,
            unknown_names: saved.unknown_names,
        })
    }
}

/// The step's pointer: only to a place sent, and only to that place's
/// anchor.
fn pointer(sent: &HelpSent, place: &str, anchor: &str) -> Option<HelpPointer> {
    let place = sent.sent_place(place)?.place;
    Some(HelpPointer {
        place,
        anchor: place.anchor(anchor).map(|anchor| anchor.anchor),
    })
}

/// The sections a look names that exist and were not sent, in its order,
/// within the second look's limits.
fn checked_look(guide: &Guide, sent: &HelpSent, look: &[String]) -> Vec<GuideExcerpt> {
    let mut out: Vec<GuideExcerpt> = Vec::new();
    let mut words = 0;
    for source in look {
        if out.len() == MAX_LOOK_SECTIONS {
            break;
        }
        let source = source.trim();
        let Some(unit) = guide.excerpt(source) else {
            continue;
        };
        if unit.section.is_none()
            || sent.was_sent(&unit.source())
            || out.iter().any(|known| known.source() == unit.source())
            || words + unit.words > MAX_LOOK_WORDS
        {
            continue;
        }
        words += unit.words;
        out.push(unit);
    }
    out
}

/// Checks the names in bold of the texts of one answer against what was
/// sent.
struct Names {
    /// Folded, one space between words: the units' words and the names
    /// of the places and anchors sent.
    known: String,
    unknown: bool,
}

/// Folded, with one space between words.
fn folded(text: &str) -> String {
    let folded: String = fold(text).into_iter().collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Names {
    fn new(sent: &HelpSent) -> Self {
        let mut known = String::new();
        for unit in sent.units() {
            known.push_str(&folded(&plain_text(&unit.markdown)));
            known.push('\n');
            known.push_str(&folded(&unit.page_title));
            known.push('\n');
            if let Some(title) = &unit.section_title {
                known.push_str(&folded(title));
                known.push('\n');
            }
        }
        for place in &sent.places {
            for part in place.name.split(" › ") {
                known.push_str(&folded(part));
                known.push('\n');
            }
            for (_, name) in &place.anchors {
                known.push_str(&folded(name));
                known.push('\n');
            }
        }
        Self {
            known,
            unknown: false,
        }
    }

    /// `text` as shown: links and web addresses removed, bold names
    /// nothing sent has made plain, on one paragraph, cut at `most`.
    fn text(&mut self, text: &str, most: usize) -> String {
        let plain = cut(&without_links(text), most);
        let mut out = String::new();
        let mut rest = plain.as_str();
        while let Some(start) = rest.find("**") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("**") else {
                break;
            };
            out.push_str(&rest[..start]);
            let name = &after[..end];
            let key = folded(name);
            if !key.is_empty() && holds_words(&self.known, &key) {
                out.push_str("**");
                out.push_str(name);
                out.push_str("**");
            } else {
                if !key.is_empty() {
                    self.unknown = true;
                }
                out.push_str(name);
            }
            rest = &after[end + 2..];
        }
        // A `**` with no pair (a name the cut split) is not bold.
        out.push_str(&rest.replace("**", ""));
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Whether `known` holds `key` as whole words: *Save* is not in
/// *unsaved*.
fn holds_words(known: &str, key: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    known.match_indices(key).any(|(at, _)| {
        !word(known[..at].chars().next_back()) && !word(known[at + key.len()..].chars().next())
    })
}

/// Whether `word` is a web address or a link: a scheme Bardo or a browser
/// would follow, `www.`, or a domain with a path, wherever it starts in
/// the word.
fn is_address(word: &str) -> bool {
    let lower = word.to_lowercase();
    if lower.contains("://") || lower.contains("www.") {
        return true;
    }
    let bare = lower.trim_start_matches(|c: char| !c.is_alphanumeric());
    let scheme = [
        "bardo:",
        "mailto:",
        "javascript:",
        "data:",
        "file:",
        "tel:",
        "vbscript:",
    ];
    if scheme
        .iter()
        .any(|scheme| bare.starts_with(scheme) || lower.contains(&format!(":{scheme}")))
    {
        return true;
    }
    // `evil.example/path`: a host with a dot, then a slash.
    bare.split_once('/').is_some_and(|(host, _)| {
        host.rsplit_once('.').is_some_and(|(name, tld)| {
            !name.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
        })
    })
}

/// `text` without links: a Markdown link keeps its text and loses its
/// target, and a word that holds a web address goes, whatever marks or
/// spaces surround it.
fn without_links(text: &str) -> String {
    let mut linkless = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == ']' && text[at + 1..].starts_with('(') {
            // `](target)`: drop the target, up to its closing parenthesis.
            for (_, skipped) in chars.by_ref() {
                if skipped == ')' {
                    break;
                }
            }
            continue;
        }
        if c == '[' {
            continue;
        }
        linkless.push(c);
    }
    linkless
        .split_whitespace()
        .filter(|word| !is_address(word))
        .collect::<Vec<_>>()
        .join(" ")
}
