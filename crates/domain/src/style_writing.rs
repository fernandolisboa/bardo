//! Writing a learned style from its analyses (#385,
//! `docs/spec/learned-styles.md`, ADR-0052 decisions 6, 7 and 15). A text
//! call reads every analysis of a style and answers in a fixed shape: the
//! six sections, the render line and the **suggested settings**. What it
//! writes is **pending text**: it waits for the user, section by section,
//! and reaches no prompt until accepted.
//!
//! The answer is read here: each field is cut at the style's limits,
//! quoted passages longer than eight words are dropped, and the render
//! line becomes one paragraph. The checks against the name floor and the
//! style's names are the style's own ([`crate::StyleNames`]).

use std::str::FromStr;
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::{
    CaptionHighlight, CaptionStyle, LearnedStyleText, MotionPattern, MotionStrength, Rgb,
    StyleField, StyleSection, TransitionKind, TypeKind, VideoFormat, drop_long_quotes,
};

/// The concrete choices a style points to, among the ones Bardo already
/// has, each with the line of the analyses it comes from. Applied only by
/// the user, from a channel's *Default style* or a video's *Style for
/// this video* (#390, [`crate::SuggestedSettings::applied_to`]).
/// Each is `None` when the style says nothing about it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SuggestedSettings {
    pub format: Option<VideoFormat>,
    pub caption_style: Option<CaptionStyle>,
    pub caption_highlight: Option<CaptionHighlight>,
    pub transition: Option<TransitionKind>,
    pub motion: Option<MotionPattern>,
    pub motion_strength: Option<MotionStrength>,
    /// The ground, ink and accent of the graphics (#504), and the kind of
    /// their type, as seen in the reference videos' on-screen text.
    pub ground: Option<Rgb>,
    pub ink: Option<Rgb>,
    pub accent: Option<Rgb>,
    pub type_kind: Option<TypeKind>,
    /// Why each one is suggested: one line of what the analyses saw, in
    /// the order of [`SuggestedSetting::ALL`]; empty when not told.
    pub reasons: [String; 10],
}

/// One of the settings a style suggests (#390).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuggestedSetting {
    Format,
    CaptionStyle,
    CaptionHighlight,
    Transition,
    Motion,
    MotionStrength,
    /// The graphics' ground.
    Ground,
    /// The graphics' ink.
    Ink,
    /// The graphics' accent.
    Accent,
    /// The graphics' type pair, by its kind.
    Type,
}

impl SuggestedSetting {
    pub const ALL: [SuggestedSetting; 10] = [
        SuggestedSetting::Format,
        SuggestedSetting::CaptionStyle,
        SuggestedSetting::CaptionHighlight,
        SuggestedSetting::Transition,
        SuggestedSetting::Motion,
        SuggestedSetting::MotionStrength,
        SuggestedSetting::Ground,
        SuggestedSetting::Ink,
        SuggestedSetting::Accent,
        SuggestedSetting::Type,
    ];

    /// Whether it is part of the graphics, which a channel or a video
    /// with settings of its own holds, and a channel's video never does.
    pub fn is_graphics(self) -> bool {
        matches!(
            self,
            SuggestedSetting::Ground
                | SuggestedSetting::Ink
                | SuggestedSetting::Accent
                | SuggestedSetting::Type
        )
    }

    /// Its key in an answer and in what is stored.
    pub fn code(self) -> &'static str {
        match self {
            SuggestedSetting::Format => "format",
            SuggestedSetting::CaptionStyle => "caption_style",
            SuggestedSetting::CaptionHighlight => "caption_highlight",
            SuggestedSetting::Transition => "transition",
            SuggestedSetting::Motion => "motion",
            SuggestedSetting::MotionStrength => "motion_strength",
            SuggestedSetting::Ground => "graphics_ground",
            SuggestedSetting::Ink => "graphics_ink",
            SuggestedSetting::Accent => "graphics_accent",
            SuggestedSetting::Type => "graphics_type",
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|other| *other == self)
            .expect("a listed setting")
    }
}

/// The word an answer gives for a setting the style says nothing about.
const NONE: &str = "unsure";

impl SuggestedSettings {
    /// The longest reason kept, in characters.
    pub const MAX_REASON_CHARS: usize = 200;

    /// Whether it suggests nothing.
    pub fn is_empty(&self) -> bool {
        self.suggests().next().is_none()
    }

    /// The settings it suggests, in order.
    pub fn suggests(&self) -> impl Iterator<Item = SuggestedSetting> + '_ {
        SuggestedSetting::ALL
            .into_iter()
            .filter(|setting| self.has(*setting))
    }

    /// Whether it suggests `setting`.
    pub fn has(&self, setting: SuggestedSetting) -> bool {
        match setting {
            SuggestedSetting::Format => self.format.is_some(),
            SuggestedSetting::CaptionStyle => self.caption_style.is_some(),
            SuggestedSetting::CaptionHighlight => self.caption_highlight.is_some(),
            SuggestedSetting::Transition => self.transition.is_some(),
            SuggestedSetting::Motion => self.motion.is_some(),
            SuggestedSetting::MotionStrength => self.motion_strength.is_some(),
            SuggestedSetting::Ground => self.ground.is_some(),
            SuggestedSetting::Ink => self.ink.is_some(),
            SuggestedSetting::Accent => self.accent.is_some(),
            SuggestedSetting::Type => self.type_kind.is_some(),
        }
    }

    /// The line of the analyses `setting` comes from; `None` when it is
    /// not suggested or no reason was given.
    pub fn reason(&self, setting: SuggestedSetting) -> Option<&str> {
        let reason = self.reasons[setting.index()].as_str();
        (self.has(setting) && !reason.is_empty()).then_some(reason)
    }

    /// The JSON Schema of the suggested settings in an answer: each one
    /// of Bardo's own codes, or `unsure`.
    fn schema() -> Value {
        let choice = |codes: Vec<&'static str>| {
            let mut codes = codes;
            codes.push(NONE);
            json!({ "type": "string", "enum": codes })
        };
        // Structured outputs hold no pattern to every provider: the format
        // is said, and a colour written another way is no suggestion.
        let colour = || {
            json!({
                "type": "string",
                "description": "an sRGB colour as #rrggbb, or unsure",
            })
        };
        let motions: Vec<&'static str> = MotionPattern::all()
            .into_iter()
            .map(MotionPattern::code)
            .collect();
        json!({
            "type": "object",
            "properties": {
                "format": choice(VideoFormat::ALL.map(VideoFormat::code).to_vec()),
                "caption_style": choice(CaptionStyle::ALL.map(CaptionStyle::code).to_vec()),
                "caption_highlight": choice(
                    CaptionHighlight::ALL.map(CaptionHighlight::code).to_vec()
                ),
                "transition": choice(TransitionKind::ALL.map(TransitionKind::code).to_vec()),
                "motion": choice(motions),
                "motion_strength": choice(MotionStrength::ALL.map(MotionStrength::code).to_vec()),
                "graphics_ground": colour(),
                "graphics_ink": colour(),
                "graphics_accent": colour(),
                "graphics_type": choice(TypeKind::ALL.map(TypeKind::code).to_vec()),
                "why": {
                    "type": "object",
                    "properties": SuggestedSetting::ALL
                        .map(|setting| (setting.code().to_owned(), json!({ "type": "string" })))
                        .into_iter()
                        .collect::<serde_json::Map<_, _>>(),
                    "required": SuggestedSetting::ALL.map(SuggestedSetting::code),
                    "additionalProperties": false,
                },
            },
            "required": [
                "format", "caption_style", "caption_highlight", "transition", "motion",
                "motion_strength", "graphics_ground", "graphics_ink", "graphics_accent",
                "graphics_type", "why",
            ],
            "additionalProperties": false,
        })
    }

    /// Reads the settings of an answer or of what is stored: a code Bardo
    /// does not know is no suggestion.
    fn read(value: &Value) -> Self {
        fn code<T: FromStr>(value: &Value, field: &str) -> Option<T> {
            value[field].as_str()?.trim().parse().ok()
        }
        let mut read = Self {
            format: code(value, "format"),
            caption_style: code(value, "caption_style"),
            caption_highlight: code(value, "caption_highlight"),
            transition: code(value, "transition"),
            motion: code(value, "motion"),
            motion_strength: code(value, "motion_strength"),
            ground: code(value, "graphics_ground"),
            ink: code(value, "graphics_ink"),
            accent: code(value, "graphics_accent"),
            type_kind: code(value, "graphics_type"),
            reasons: Default::default(),
        };
        // A reason is one line, without long quotes, kept only beside its
        // setting.
        for setting in SuggestedSetting::ALL {
            if !read.has(setting) {
                continue;
            }
            let reason = value["why"][setting.code()].as_str().unwrap_or_default();
            let reason = drop_long_quotes(reason)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            read.reasons[setting.index()] = match reason.char_indices().nth(Self::MAX_REASON_CHARS)
            {
                Some((end, _)) => reason[..end].trim_end().to_owned(),
                None => reason,
            };
        }
        read
    }

    /// As it is stored; empty for no suggestion at all.
    pub fn to_json(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut stored = serde_json::Map::new();
        let mut put = |field: &str, code: Option<&'static str>| {
            if let Some(code) = code {
                stored.insert(field.to_owned(), Value::from(code));
            }
        };
        put("format", self.format.map(VideoFormat::code));
        put("caption_style", self.caption_style.map(CaptionStyle::code));
        put(
            "caption_highlight",
            self.caption_highlight.map(CaptionHighlight::code),
        );
        put("transition", self.transition.map(TransitionKind::code));
        put("motion", self.motion.map(MotionPattern::code));
        put(
            "motion_strength",
            self.motion_strength.map(MotionStrength::code),
        );
        put("graphics_type", self.type_kind.map(TypeKind::code));
        for (field, colour) in [
            ("graphics_ground", self.ground),
            ("graphics_ink", self.ink),
            ("graphics_accent", self.accent),
        ] {
            if let Some(colour) = colour {
                stored.insert(field.to_owned(), Value::from(colour.to_string()));
            }
        }
        let why: serde_json::Map<String, Value> = self
            .suggests()
            .filter_map(|setting| {
                self.reason(setting)
                    .map(|reason| (setting.code().to_owned(), Value::from(reason)))
            })
            .collect();
        if !why.is_empty() {
            stored.insert("why".to_owned(), Value::Object(why));
        }
        Value::Object(stored).to_string()
    }

    /// What was stored; nothing for an empty or unreadable value.
    pub fn from_json(stored: &str) -> Self {
        serde_json::from_str::<Value>(stored)
            .map(|value| Self::read(&value))
            .unwrap_or_default()
    }
}

/// Text the job wrote for one field of a style, or that arrived in an
/// item file, waiting for the user: accepted (it becomes the field's
/// text) or discarded. It reaches no prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingText {
    /// The render line or a section; never the name.
    pub field: StyleField,
    pub text: String,
    pub written_at: SystemTime,
}

impl PendingText {
    /// The stable code a field's pending text is stored under: a
    /// section's code, or `render_line`.
    pub fn field_code(field: StyleField) -> Option<&'static str> {
        match field {
            StyleField::Name => None,
            StyleField::RenderLine => Some("render_line"),
            StyleField::Section(section) => Some(section.code()),
        }
    }

    pub fn field_of(code: &str) -> Option<StyleField> {
        match code {
            "render_line" => Some(StyleField::RenderLine),
            code => StyleSection::from_code(code).map(StyleField::Section),
        }
    }

    /// The fields that take pending text, in the order a style shows
    /// them: the render line, then the sections.
    pub fn fields() -> [StyleField; 7] {
        let mut fields = [StyleField::RenderLine; 7];
        for (ix, section) in StyleSection::ALL.into_iter().enumerate() {
            fields[ix + 1] = StyleField::Section(section);
        }
        fields
    }

    /// `text` as a field keeps it: trimmed, a render line on one line,
    /// cut at the field's limit, without long quotes.
    pub fn kept(field: StyleField, text: &str) -> String {
        let text = drop_long_quotes(text);
        let (text, max) = match field {
            StyleField::RenderLine => (
                text.split_whitespace().collect::<Vec<_>>().join(" "),
                LearnedStyleText::MAX_RENDER_LINE_CHARS,
            ),
            _ => (text, LearnedStyleText::MAX_SECTION_CHARS),
        };
        let text = text.trim();
        match text.char_indices().nth(max) {
            Some((end, _)) => text[..end].trim_end().to_owned(),
            None => text.to_owned(),
        }
    }
}

/// What the writing call answered, read into a style's shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WrittenStyle {
    /// One English paragraph; empty when nothing was written.
    pub render_line: String,
    /// In the order of [`StyleSection::ALL`]; empty when nothing was
    /// written.
    pub sections: [String; 6],
    pub suggested: SuggestedSettings,
}

impl WrittenStyle {
    /// The JSON Schema the writing answers in.
    pub fn schema() -> String {
        let text = || json!({ "type": "string" });
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();
        properties.insert("render_line".to_owned(), text());
        required.push("render_line");
        for section in StyleSection::ALL {
            properties.insert(section.code().to_owned(), text());
            required.push(section.code());
        }
        properties.insert("suggested_settings".to_owned(), SuggestedSettings::schema());
        required.push("suggested_settings");
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
        .to_string()
    }

    /// Reads an answer: every field cut at its limit, long quotes
    /// dropped, the render line made one paragraph. `Err` says why the
    /// answer is not a style.
    pub fn read(answer: &str) -> Result<Self, String> {
        let answer: Value = serde_json::from_str(answer).map_err(|error| error.to_string())?;
        if !answer.is_object() {
            return Err("the answer is not an object".to_owned());
        }
        let field = |name: &str| answer[name].as_str().unwrap_or_default();
        let written = Self {
            render_line: PendingText::kept(StyleField::RenderLine, field("render_line")),
            sections: StyleSection::ALL.map(|section| {
                PendingText::kept(StyleField::Section(section), field(section.code()))
            }),
            suggested: SuggestedSettings::read(&answer["suggested_settings"]),
        };
        if written.render_line.is_empty() && written.sections.iter().all(String::is_empty) {
            return Err("the answer writes nothing".to_owned());
        }
        Ok(written)
    }

    /// The text it wrote for `field`; empty for the name.
    pub fn text(&self, field: StyleField) -> &str {
        match field {
            StyleField::Name => "",
            StyleField::RenderLine => &self.render_line,
            StyleField::Section(section) => {
                let index = StyleSection::ALL
                    .iter()
                    .position(|other| *other == section)
                    .expect("a listed section");
                &self.sections[index]
            }
        }
    }

    /// What arrives as pending text: each field it wrote something for.
    pub fn pending(&self, now: SystemTime) -> Vec<PendingText> {
        PendingText::fields()
            .into_iter()
            .filter(|field| !self.text(*field).is_empty())
            .map(|field| PendingText {
                field,
                text: self.text(field).to_owned(),
                written_at: now,
            })
            .collect()
    }
}

/// What a field's pending text would change in its current text (#388),
/// so the user sees it before accepting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingChange {
    /// The field is empty now: all of it is new.
    New,
    /// The same text, but for spaces and case: nothing to accept.
    Same,
    /// Both texts as one, sentence by sentence and in reading order: what
    /// stays, what goes and what comes in its place (#880).
    Changed(Vec<ChangedSentence>),
}

/// A sentence of a changed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedSentence {
    pub text: String,
    pub fate: SentenceFate,
    /// Whether it starts a new line, after another, in the text it is from.
    pub starts_line: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentenceFate {
    Stays,
    Goes,
    Comes,
}

impl PendingChange {
    /// What `pending` changes in `current`. A sentence that moved goes from
    /// one place and comes in another.
    pub fn between(current: &str, pending: &str) -> Self {
        let current = sentences(current);
        if current.is_empty() {
            return Self::New;
        }
        let pending = sentences(pending);
        let keys = |of: &[Sentence]| of.iter().map(|s| folded(&s.text)).collect::<Vec<_>>();
        let (old, new) = (keys(&current), keys(&pending));
        if old == new {
            return Self::Same;
        }
        // The longest run of sentences both have, in order: `kept[i][j]` is
        // its length from the i-th of the one and the j-th of the other.
        let mut kept = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
        for i in (0..old.len()).rev() {
            for j in (0..new.len()).rev() {
                kept[i][j] = if old[i] == new[j] {
                    kept[i + 1][j + 1] + 1
                } else {
                    kept[i + 1][j].max(kept[i][j + 1])
                };
            }
        }
        let mut read = Vec::new();
        let mut say = |sentence: &Sentence, fate| {
            read.push(ChangedSentence {
                text: sentence.text.clone(),
                fate,
                starts_line: sentence.starts_line,
            });
        };
        let (mut i, mut j) = (0, 0);
        while i < old.len() || j < new.len() {
            if i < old.len() && j < new.len() && old[i] == new[j] {
                say(&pending[j], SentenceFate::Stays);
                (i, j) = (i + 1, j + 1);
            } else if i < old.len() && (j == new.len() || kept[i + 1][j] >= kept[i][j + 1]) {
                say(&current[i], SentenceFate::Goes);
                i += 1;
            } else {
                say(&pending[j], SentenceFate::Comes);
                j += 1;
            }
        }
        Self::Changed(read)
    }
}

/// A sentence as compared: lower case, spaces collapsed.
fn folded(sentence: &str) -> String {
    sentence
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Words a full stop follows without ending a sentence, in the languages
/// Bardo writes in, compared in lower case without the stop.
const ABBREVIATIONS: [&str; 22] = [
    "e.g", "i.e", "etc", "vs", "cf", "approx", "dr", "mr", "mrs", "ms", "st", "no", "sr", "sra",
    "dra", "srta", "prof", "aprox", "ex", "p", "pág", "obs",
];

/// Whether the full stop that ends `before` (the text up to it, without
/// it) ends a sentence: not after a single letter (an initial) or a
/// known abbreviation.
fn stop_ends(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
        .to_lowercase();
    if word.chars().count() == 1 && word.chars().all(char::is_alphabetic) {
        return false;
    }
    !ABBREVIATIONS.contains(&word.as_str())
}

/// A sentence of a text, and whether it starts a new line, after another.
struct Sentence {
    text: String,
    starts_line: bool,
}

/// `text` cut into sentences: after `.`, `!`, `?` or `;` followed by a
/// space (closing quotes and brackets may come between), and at line
/// breaks. A full stop after an initial or a known abbreviation ends
/// nothing. Each is trimmed; empty ones are dropped.
fn sentences(text: &str) -> Vec<Sentence> {
    const CLOSING: [char; 7] = ['"', '\'', '”', '’', '»', ')', ']'];
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out: Vec<Sentence> = Vec::new();
    let mut starts_line = false;
    let mut push = |said: &str, starts_line: &mut bool| {
        let said = said.trim();
        if !said.is_empty() {
            out.push(Sentence {
                text: said.to_owned(),
                starts_line: std::mem::take(starts_line),
            });
        }
    };
    let mut start = 0;
    let mut ix = 0;
    while ix < chars.len() {
        let (at, ch) = chars[ix];
        if ch == '\n' {
            push(&text[start..at], &mut starts_line);
            // Nothing said yet: the first sentence is where it was.
            starts_line = !text[..at].trim().is_empty();
            start = at + 1;
        } else if matches!(ch, '.' | '!' | '?' | ';') {
            // Past the closing marks that belong to this sentence.
            let mut last = ix;
            while last + 1 < chars.len() && CLOSING.contains(&chars[last + 1].1) {
                last += 1;
            }
            let at_space = chars
                .get(last + 1)
                .is_none_or(|(_, next)| next.is_whitespace());
            if at_space && (ch != '.' || stop_ends(&text[start..at])) {
                let end = chars[last].0 + chars[last].1.len_utf8();
                push(&text[start..end], &mut starts_line);
                start = end;
                ix = last;
            }
        }
        ix += 1;
    }
    push(&text[start..], &mut starts_line);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> Value {
        json!({
            "render_line": "Flat paper cut-outs,\n  soft daylight, a warm muted palette.",
            "visual": "  Wide establishing shots, then close-ups on hands. ",
            "pacing": "Cuts every four seconds; slower at the end.",
            "script": "Opens on a question. The narrator said \"one two three four five six seven eight nine ten\" once.",
            "music": "",
            "narration": "Calm, with pauses before each answer.",
            "themes": "Everyday science.",
            "suggested_settings": {
                "format": "short",
                "caption_style": "punch",
                "caption_highlight": "yellow",
                "transition": "crossfade",
                "motion": "varied",
                "motion_strength": "unsure",
                "graphics_ground": "#10261C",
                "graphics_ink": "cream",
                "graphics_accent": "unsure",
                "graphics_type": "serif",
                "why": {
                    "format": "  Vertical,\n under a minute. ",
                    "caption_style": "Big bold words, \"one two three four five six seven eight nine\" said.",
                    "caption_highlight": "",
                    "transition": "Soft dissolves between scenes.",
                    "motion": "Slow pushes on every still.",
                    "motion_strength": "Not told.",
                    "graphics_ground": "Titles sit on a dark green card.",
                    "graphics_ink": "Cream letters.",
                    "graphics_accent": "",
                    "graphics_type": "Titles in a serif.",
                },
            },
        })
    }

    #[test]
    fn an_answer_is_read_into_a_style_and_held_to_its_limits() {
        let written = WrittenStyle::read(&answer().to_string()).unwrap();
        assert_eq!(
            written.render_line,
            "Flat paper cut-outs, soft daylight, a warm muted palette."
        );
        assert_eq!(
            written.text(StyleField::Section(StyleSection::Visual)),
            "Wide establishing shots, then close-ups on hands."
        );
        // A long quote is a line of the video: it goes.
        assert_eq!(
            written.text(StyleField::Section(StyleSection::Script)),
            "Opens on a question. The narrator said once."
        );
        assert_eq!(written.text(StyleField::Section(StyleSection::Music)), "");
        assert_eq!(
            written.suggested,
            SuggestedSettings {
                format: Some(VideoFormat::Short),
                caption_style: Some(CaptionStyle::Punch),
                caption_highlight: Some(CaptionHighlight::Yellow),
                transition: Some(TransitionKind::Crossfade),
                motion: Some(MotionPattern::Varied),
                motion_strength: None,
                ground: Some(Rgb(0x10, 0x26, 0x1c)),
                // A colour not written as asked is no suggestion.
                ink: None,
                accent: None,
                type_kind: Some(TypeKind::Serif),
                reasons: [
                    "Vertical, under a minute.".to_owned(),
                    // A long quote is a line of the video: it goes.
                    "Big bold words, said.".to_owned(),
                    String::new(),
                    "Soft dissolves between scenes.".to_owned(),
                    "Slow pushes on every still.".to_owned(),
                    // No reason stays beside a setting not suggested.
                    String::new(),
                    "Titles sit on a dark green card.".to_owned(),
                    String::new(),
                    String::new(),
                    "Titles in a serif.".to_owned(),
                ],
            }
        );
        let suggested = &written.suggested;
        assert_eq!(
            suggested.reason(SuggestedSetting::Format),
            Some("Vertical, under a minute.")
        );
        assert_eq!(suggested.reason(SuggestedSetting::CaptionHighlight), None);
        assert_eq!(suggested.reason(SuggestedSetting::MotionStrength), None);
        assert_eq!(
            SuggestedSettings::from_json(&suggested.to_json()),
            *suggested,
            "the reasons are kept with the settings"
        );

        let mut long = answer();
        long["pacing"] = Value::from("é".repeat(LearnedStyleText::MAX_SECTION_CHARS + 10));
        long["render_line"] = Value::from("a ".repeat(LearnedStyleText::MAX_RENDER_LINE_CHARS));
        let written = WrittenStyle::read(&long.to_string()).unwrap();
        assert_eq!(
            written
                .text(StyleField::Section(StyleSection::Pacing))
                .chars()
                .count(),
            LearnedStyleText::MAX_SECTION_CHARS
        );
        assert!(written.render_line.chars().count() <= LearnedStyleText::MAX_RENDER_LINE_CHARS);
    }

    #[test]
    fn an_answer_that_writes_nothing_or_is_not_json_is_refused() {
        assert!(WrittenStyle::read("not json").is_err());
        assert!(WrittenStyle::read("[]").is_err());
        let empty = json!({ "render_line": " ", "visual": "", "suggested_settings": {} });
        assert!(WrittenStyle::read(&empty.to_string()).is_err());
    }

    #[test]
    fn what_was_written_arrives_as_pending_text_for_each_field_it_filled() {
        let now = SystemTime::UNIX_EPOCH;
        let written = WrittenStyle::read(&answer().to_string()).unwrap();
        let fields: Vec<StyleField> = written
            .pending(now)
            .into_iter()
            .map(|pending| pending.field)
            .collect();
        assert_eq!(
            fields,
            [
                StyleField::RenderLine,
                StyleField::Section(StyleSection::Visual),
                StyleField::Section(StyleSection::Pacing),
                StyleField::Section(StyleSection::Script),
                StyleField::Section(StyleSection::Narration),
                StyleField::Section(StyleSection::Themes),
            ]
        );
    }

    #[test]
    fn fields_have_stable_codes_and_the_name_takes_no_pending_text() {
        for field in PendingText::fields() {
            let code = PendingText::field_code(field).unwrap();
            assert_eq!(PendingText::field_of(code), Some(field));
        }
        assert_eq!(PendingText::field_code(StyleField::Name), None);
        assert_eq!(PendingText::field_of("name"), None);
    }

    #[test]
    fn suggested_settings_are_kept_by_their_codes_and_unknown_ones_are_dropped() {
        let settings = SuggestedSettings {
            format: Some(VideoFormat::Long),
            transition: Some(TransitionKind::ZoomIn),
            motion: Some(MotionPattern::Same(crate::MotionKind::PanLeft)),
            ..SuggestedSettings::default()
        };
        assert_eq!(SuggestedSettings::from_json(&settings.to_json()), settings);
        assert_eq!(SuggestedSettings::default().to_json(), "");
        assert!(SuggestedSettings::from_json("").is_empty());
        assert!(SuggestedSettings::from_json(r#"{"format":"square"}"#).is_empty());
    }

    #[test]
    fn the_schema_offers_only_bardos_own_codes() {
        let schema: Value = serde_json::from_str(&WrittenStyle::schema()).unwrap();
        let transitions = &schema["properties"]["suggested_settings"]["properties"]["transition"];
        let codes: Vec<&str> = transitions["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|code| code.as_str().unwrap())
            .collect();
        assert!(codes.contains(&"crossfade") && codes.contains(&"unsure"));
        assert_eq!(codes.len(), TransitionKind::ALL.len() + 1);
        assert_eq!(schema["required"].as_array().unwrap().len(), 8);
    }
    #[test]
    fn a_pending_text_says_what_it_adds_and_drops_sentence_by_sentence() {
        assert_eq!(PendingChange::between("", "Calm."), PendingChange::New);
        assert_eq!(PendingChange::between("  \n", "Calm."), PendingChange::New);
        assert_eq!(
            PendingChange::between("Calm, with pauses.  Warm.", "calm, with pauses. warm."),
            PendingChange::Same
        );
        assert_eq!(
            read(
                "Scenes of four to six seconds. Slower at the end.",
                "Scenes of four to six seconds. Quick cuts in the opening; a pause before the answer."
            ),
            [
                "Scenes of four to six seconds.",
                "-Slower at the end.",
                "+Quick cuts in the opening;",
                "+a pause before the answer.",
            ]
        );
        // A full stop inside a number ends nothing, and a line stays one.
        assert_eq!(
            read(
                "Shots of 2.5 s on average.",
                "Shots of 2.5 s on average.\n\nLonger at the end. Then still."
            ),
            [
                "Shots of 2.5 s on average.",
                "+/Longer at the end.",
                "+Then still."
            ]
        );
        // What stays holds its place between what goes and what comes.
        assert_eq!(
            read("One. Two. Three.", "Zero. Two. Four."),
            ["-One.", "+Zero.", "Two.", "-Three.", "+Four."]
        );
        // Moved: it goes from one place and comes in another.
        assert_eq!(read("One. Two.", "Two. One."), ["-One.", "Two.", "+One."]);
    }

    /// The changed text as lines: what goes after a "-", what comes after a
    /// "+", what starts a new line after a "/".
    fn read(current: &str, pending: &str) -> Vec<String> {
        let PendingChange::Changed(sentences) = PendingChange::between(current, pending) else {
            panic!("nothing changed");
        };
        sentences
            .iter()
            .map(|sentence| {
                let mark = match sentence.fate {
                    SentenceFate::Stays => "",
                    SentenceFate::Goes => "-",
                    SentenceFate::Comes => "+",
                };
                let line = if sentence.starts_line { "/" } else { "" };
                format!("{mark}{line}{}", sentence.text)
            })
            .collect()
    }

    #[test]
    fn sentences_are_counted_and_abbreviations_quotes_and_portuguese_are_read() {
        // A sentence said once more is added.
        assert_eq!(
            read("Calm. Warm.", "Calm. Calm. Warm."),
            ["Calm.", "+Calm.", "Warm."]
        );
        let sentences = |text: &str| -> Vec<String> {
            super::sentences(text).into_iter().map(|s| s.text).collect()
        };
        // An abbreviation or an initial ends no sentence.
        assert_eq!(
            sentences("Soft tones, e.g. beige. Dr. Silva style talk. J. R. reads it."),
            [
                "Soft tones, e.g. beige.",
                "Dr. Silva style talk.",
                "J. R. reads it."
            ]
        );
        assert_eq!(
            sentences("Cortes de aprox. 3 s, p. ex. no início. Depois, calma!"),
            ["Cortes de aprox. 3 s, p. ex. no início.", "Depois, calma!"]
        );
        // Closing quotes and brackets stay with their sentence.
        assert_eq!(
            sentences("It says \u{201c}stop.\u{201d} Then a pause (short.) End"),
            [
                "It says \u{201c}stop.\u{201d}",
                "Then a pause (short.)",
                "End"
            ]
        );
        assert_eq!(sentences("One.\r\nTwo..."), ["One.", "Two..."]);
        assert_eq!(read("Calm.", ""), ["-Calm."]);
    }
}
