//! Numbers of a composition (docs/spec/composed-scenes.md § *Numbers,
//! entries and cues*): kept as the plain decimal text they were typed as,
//! written as the video's language writes numbers, and compared with the
//! numbers of a text as numbers, never as parts of one.

use std::fmt;

use crate::ContentLanguage;

/// A plain decimal, as text: digits with at most one `.` as the decimal
/// point, no sign, no exponent, at most [`Decimal::MAX_DIGITS`] significant
/// digits and [`Decimal::MAX_DECIMALS`] decimals. Shown exactly as written:
/// never rounded or padded, and never a float.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Decimal(String);

/// A text that is not a plain decimal a composition shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a plain decimal")]
pub struct NotDecimal;

impl Decimal {
    pub const MAX_DIGITS: usize = 15;
    pub const MAX_DECIMALS: usize = 3;

    pub fn parse(text: &str) -> Result<Self, NotDecimal> {
        let (whole, fraction) = match text.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (text, None),
        };
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || fraction.is_some_and(|fraction| !digits(fraction)) {
            return Err(NotDecimal);
        }
        // No leading zeros: what shows is what was typed, so *007* would
        // show its zeros, and thousands of them pass every other limit.
        if whole.len() > 1 && whole.starts_with('0') {
            return Err(NotDecimal);
        }
        let fraction = fraction.unwrap_or("");
        if fraction.len() > Self::MAX_DECIMALS {
            return Err(NotDecimal);
        }
        let significant = format!("{whole}{fraction}");
        let significant = significant.trim_start_matches('0');
        if significant.len() > Self::MAX_DIGITS {
            return Err(NotDecimal);
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Its value, to compare with another number: the whole part without
    /// leading zeros and the decimals without trailing ones.
    pub fn value(&self) -> NumberValue {
        NumberValue::of(
            self.0.split('.').next().unwrap_or(""),
            self.0.split_once('.').map_or("", |(_, fraction)| fraction),
        )
    }

    /// The number as `language` writes it: its decimal mark, and its
    /// thousands grouped when `grouping` says so (never for a year).
    /// Every digit stays as typed.
    pub fn written(&self, language: ContentLanguage, grouping: bool) -> String {
        let (whole, fraction) = match self.0.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (self.0.as_str(), None),
        };
        let marks = NumberMarks::of(language);
        let mut out = String::new();
        let count = whole.len();
        for (index, digit) in whole.chars().enumerate() {
            if grouping && index > 0 && (count - index) % 3 == 0 && count > 4 {
                out.push(marks.group);
            }
            out.push(digit);
        }
        if let Some(fraction) = fraction {
            out.push(marks.decimal);
            out.push_str(fraction);
        }
        out
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A number's value, for comparison only: its whole digits without
/// leading zeros, its decimals without trailing ones.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NumberValue {
    whole: String,
    fraction: String,
}

impl NumberValue {
    fn of(whole: &str, fraction: &str) -> Self {
        Self {
            whole: whole.trim_start_matches('0').to_owned(),
            fraction: fraction.trim_end_matches('0').to_owned(),
        }
    }
}

/// How a language writes numbers: its decimal mark and the mark that
/// groups thousands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberMarks {
    pub decimal: char,
    pub group: char,
}

impl NumberMarks {
    /// English: *24.9*, *1,250*. Portuguese, Spanish and German: *24,9*,
    /// *1.250*. French: *24,9*, *1 250* with a no-break space.
    pub fn of(language: ContentLanguage) -> Self {
        match language {
            ContentLanguage::English => Self {
                decimal: '.',
                group: ',',
            },
            ContentLanguage::Portuguese | ContentLanguage::Spanish | ContentLanguage::German => {
                Self {
                    decimal: ',',
                    group: '.',
                }
            }
            ContentLanguage::French => Self {
                decimal: ',',
                group: '\u{a0}',
            },
        }
    }
}

/// The numbers `text` states, read as `language` writes numbers: each a
/// whole run of digits with the marks between them, never part of one, so
/// *9* is not read inside *1977*. A run whose marks do not read as one
/// number in that language (two decimal marks) states none. A number said
/// in words is not a number here.
pub fn number_tokens(text: &str, language: ContentLanguage) -> Vec<NumberValue> {
    digit_runs(text, language)
        .into_iter()
        .filter_map(|run| match run {
            DigitRun::Number { value, .. } => Some(value),
            DigitRun::Name(_) => None,
        })
        .collect()
}

/// The fractions in the drawable set.
const FRACTIONS: &str = "½¼¾";

/// A run of digits of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DigitRun {
    /// It reads as a number; `signed` when a minus stands right before it.
    Number { value: NumberValue, signed: bool },
    /// It does not: it is part of a name (*A320*), its marks read as no
    /// one number (*10.5.2*), or it is a fraction or a power (*½*, *10²*).
    /// The whole word it stands in, folded to lower case.
    Name(String),
}

fn digit_runs(text: &str, language: ContentLanguage) -> Vec<DigitRun> {
    let marks = NumberMarks::of(language);
    let chars: Vec<char> = text.chars().collect();
    let mut runs = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            if FRACTIONS.contains(chars[at]) {
                runs.push(DigitRun::Name(word_at(&chars, at)));
            }
            at += 1;
            continue;
        }
        // A digit glued to a letter before it (*A320*, *x2*) is a name,
        // not a number.
        let glued = at > 0 && chars[at - 1].is_alphanumeric();
        let start = at;
        while at < chars.len()
            && (chars[at].is_ascii_digit()
                || (is_mark(chars[at], marks)
                    && chars.get(at + 1).is_some_and(char::is_ascii_digit)
                    && chars[at - 1].is_ascii_digit()))
        {
            at += 1;
        }
        // A unit glued after it (*24.9km*, *1970s*) leaves it a number; a
        // fraction or a power (*5½*, *10²*) makes it another one.
        let whole = !chars
            .get(at)
            .is_some_and(|c| FRACTIONS.contains(*c) || "¹²³".contains(*c));
        let run: String = chars[start..at].iter().collect();
        runs.push(match read_run(&run, marks) {
            Some(value) if !glued && whole => DigitRun::Number {
                value,
                signed: start > 0
                    && matches!(chars[start - 1], '-' | '−' | '–')
                    && (start == 1 || !chars[start - 2].is_alphanumeric()),
            },
            _ => DigitRun::Name(word_at(&chars, start)),
        });
    }
    runs
}

/// The word of `chars` around `at`, between spaces, in lower case and
/// without the punctuation around it.
fn word_at(chars: &[char], at: usize) -> String {
    let start = chars[..at]
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |space| space + 1);
    let end = chars[at..]
        .iter()
        .position(|c| c.is_whitespace())
        .map_or(chars.len(), |space| at + space);
    let word: String = chars[start..end].iter().collect();
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// The numbers a planned text may hold: those of the texts it was taken
/// from (docs/spec/composed-scenes.md § *Proposed by the planner*).
#[derive(Debug, Clone, Default)]
pub(super) struct StatedNumbers(Vec<DigitRun>);

impl StatedNumbers {
    pub(super) fn of<'a>(
        texts: impl IntoIterator<Item = &'a str>,
        language: ContentLanguage,
    ) -> Self {
        Self(
            texts
                .into_iter()
                .flat_map(|text| digit_runs(text, language))
                .collect(),
        )
    }

    /// Whether one of them is `number`. A composition's number has no
    /// sign, so a number stated below zero is not it.
    pub(super) fn state(&self, number: &Decimal) -> bool {
        self.0.contains(&DigitRun::Number {
            value: number.value(),
            signed: false,
        })
    }

    /// Whether every digit of `text` belongs to a number, or a name with
    /// digits, that is one of them.
    pub(super) fn hold(&self, text: &str, language: ContentLanguage) -> bool {
        digit_runs(text, language)
            .iter()
            .all(|run| self.0.contains(run))
    }
}

fn is_mark(c: char, marks: NumberMarks) -> bool {
    // French groups with a no-break space, narrow (U+202F) or not, or a
    // plain one.
    c == marks.decimal
        || c == marks.group
        || (marks.group == '\u{a0}' && matches!(c, ' ' | '\u{202f}'))
}

fn read_run(run: &str, marks: NumberMarks) -> Option<NumberValue> {
    let mut whole = String::new();
    let mut fraction: Option<String> = None;
    for c in run.chars() {
        if c == marks.decimal {
            if fraction.is_some() {
                return None;
            }
            fraction = Some(String::new());
        } else if c.is_ascii_digit() {
            match &mut fraction {
                Some(fraction) => fraction.push(c),
                None => whole.push(c),
            }
        } else if fraction.is_some() {
            // A thousands mark after the decimal one.
            return None;
        }
    }
    Some(NumberValue::of(&whole, fraction.as_deref().unwrap_or("")))
}

/// Whether a free text holds a digit: a list line or an event's text
/// that does is a value (docs/spec/composed-scenes.md § *Values*).
pub fn holds_digit(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
}
