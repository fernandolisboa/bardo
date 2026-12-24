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
        .filter_map(|run| run.loose)
        .collect()
}

/// The numbers `text` states, as [`number_tokens`] reads them, each with
/// how the text writes it.
pub(crate) fn written_numbers(text: &str, language: ContentLanguage) -> Vec<(NumberValue, String)> {
    digit_runs(text, language)
        .into_iter()
        .filter_map(|run| run.loose.map(|value| (value, run.written)))
        .collect()
}

/// The fractions in the drawable set, and its powers.
const FRACTIONS: &str = "½¼¾";
const POWERS: &str = "¹²³";
const CURRENCY: &str = "$€£¥";

/// A run of digits of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DigitRun {
    /// As the text writes it, marks included.
    written: String,
    /// The digits as [`number_tokens`] reads them, marks wherever they
    /// stand; `None` for part of a name.
    loose: Option<NumberValue>,
    reads: Reading,
}

/// What a run of digits is, for a text that must state it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reading {
    /// A number; `signed` when a minus stands before it.
    Number { value: NumberValue, signed: bool },
    /// No plain number: part of a name (*A320*), marks that read as no one
    /// number (*10.5.2*, *1,2,3*), a fraction or a power (*½*, *3/4*,
    /// *10²*). The whole word it stands in, folded to lower case.
    Name(String),
}

fn digit_runs(text: &str, language: ContentLanguage) -> Vec<DigitRun> {
    let marks = NumberMarks::of(language);
    let chars: Vec<char> = text.chars().collect();
    let is_digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    let mut runs = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !is_digit(at) {
            // A power after a letter is a unit's (*km²*), not a number.
            let power = POWERS.contains(chars[at]) && (at == 0 || !chars[at - 1].is_alphabetic());
            if FRACTIONS.contains(chars[at]) || power {
                runs.push(DigitRun {
                    written: chars[at].to_string(),
                    loose: None,
                    reads: Reading::Name(word_at(&chars, at)),
                });
            }
            at += 1;
            continue;
        }
        // A digit glued to a letter before it (*A320*, *x2*) is a name,
        // not a number.
        let glued = at > 0 && chars[at - 1].is_alphanumeric();
        let start = at;
        while at < chars.len()
            && (is_digit(at)
                || (is_digit(at + 1)
                    && is_digit(at - 1)
                    && match chars[at].is_whitespace() {
                        true => groups_next(&chars, start, at, marks),
                        false => is_mark(chars[at], marks),
                    }))
        {
            at += 1;
        }
        let written: String = chars[start..at].iter().collect();
        let loose = read_run(&written, marks).filter(|_| !glued);
        // A unit glued after it (*24.9km*, *1970s*) leaves it a number; a
        // fraction or a power (*5½*, *10²*, *3/4*) makes it another one.
        let part = chars
            .get(at)
            .is_some_and(|c| FRACTIONS.contains(*c) || POWERS.contains(*c))
            || is_ratio(&chars, start, at);
        // *.5* is half, not five.
        let bare_decimal = start > 0
            && chars[start - 1] == marks.decimal
            && (start == 1 || !(chars[start - 2].is_alphanumeric() || chars[start - 2] == '.'));
        let value = match bare_decimal {
            true if written.chars().all(|c| c.is_ascii_digit()) => {
                Some(NumberValue::of("", &written))
            }
            true => None,
            false => loose.clone().filter(|_| is_grouped(&written, marks)),
        };
        let reads = match value {
            Some(value) if !glued && !part => Reading::Number {
                value,
                signed: is_signed(&chars, start),
            },
            _ => Reading::Name(word_at(&chars, start)),
        };
        runs.push(DigitRun {
            written,
            loose,
            reads,
        });
    }
    runs
}

/// Whether the space at `at` groups the thousands of the number started at
/// `start`, in a language that groups with one: exactly three digits
/// follow, and at most three stand before the first. *En 1977 24 sondes*
/// holds two numbers.
fn groups_next(chars: &[char], start: usize, at: usize, marks: NumberMarks) -> bool {
    let digits = |part: &[char]| part.iter().take_while(|c| c.is_ascii_digit()).count();
    is_mark(chars[at], marks) && digits(&chars[start..]) <= 3 && digits(&chars[at + 1..]) == 3
}

/// Whether the thousands of a run are grouped as numbers are: one to three
/// digits, then threes. *1,2,3* and *1969,1972* are lists.
fn is_grouped(run: &str, marks: NumberMarks) -> bool {
    let whole = run.split(marks.decimal).next().unwrap_or("");
    let mut groups = whole.split(|c: char| !c.is_ascii_digit());
    let first = groups.next().unwrap_or("");
    let rest: Vec<&str> = groups.collect();
    rest.is_empty()
        || (first.len() <= 3 && !first.starts_with('0') && rest.iter().all(|g| g.len() == 3))
}

/// Whether the run is one side of a fraction (*3/4*). A date has three
/// parts, and its numbers stay numbers.
fn is_ratio(chars: &[char], start: usize, end: usize) -> bool {
    let part = |c: &char| c.is_ascii_digit() || *c == '/';
    let from = chars[..start]
        .iter()
        .rposition(|c| !part(c))
        .map_or(0, |at| at + 1);
    let to = chars[end..]
        .iter()
        .position(|c| !part(c))
        .map_or(chars.len(), |at| end + at);
    let chain: String = chars[from..to].iter().collect();
    chain.split('/').filter(|part| !part.is_empty()).count() == 2
}

/// Whether a minus stands before the number at `start`, or before its
/// currency (*-$5*, *-R$ 5*). A range or a hyphen (*1977-1979*) is none.
fn is_signed(chars: &[char], start: usize) -> bool {
    let before = |at: usize| at.checked_sub(1).map(|at| chars[at]);
    let currency = |at: usize| before(at).is_some_and(|c| CURRENCY.contains(c));
    let mut at = start;
    if before(at).is_some_and(char::is_whitespace) && currency(at - 1) {
        at -= 1;
    }
    if currency(at) {
        at -= 1;
        while before(at).is_some_and(|c| c.is_ascii_uppercase()) {
            at -= 1;
        }
    }
    before(at).is_some_and(|c| matches!(c, '-' | '−' | '–'))
        && !before(at - 1).is_some_and(char::is_alphanumeric)
}

/// The word of `chars` around `at`, in lower case and without the
/// punctuation around it or a possessive: *the A320's* and *A320/A321*
/// name the *A320*. A slash between digits stays (*3/4*).
fn word_at(chars: &[char], at: usize) -> String {
    let ends = |i: usize| {
        let digit = |i: Option<usize>| {
            i.and_then(|i| chars.get(i))
                .is_some_and(char::is_ascii_digit)
        };
        match chars[i] {
            '/' => !(digit(i.checked_sub(1)) && digit(Some(i + 1))),
            c => c.is_whitespace() || c == '—',
        }
    };
    let start = (0..at).rev().find(|i| ends(*i)).map_or(0, |i| i + 1);
    let end = (at..chars.len()).find(|i| ends(*i)).unwrap_or(chars.len());
    let word: String = chars[start..end].iter().collect();
    let word = word
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    ["'s", "’s"]
        .iter()
        .find_map(|own| word.strip_suffix(own))
        .unwrap_or(&word)
        .to_owned()
}

/// The numbers a planned text may hold: those of the texts it was taken
/// from (docs/spec/composed-scenes.md § *Proposed by the planner*).
#[derive(Debug, Clone)]
pub(super) struct StatedNumbers {
    runs: Vec<DigitRun>,
    language: ContentLanguage,
}

impl StatedNumbers {
    pub(super) fn of<'a>(
        texts: impl IntoIterator<Item = &'a str>,
        language: ContentLanguage,
    ) -> Self {
        Self {
            runs: texts
                .into_iter()
                .flat_map(|text| digit_runs(text, language))
                .collect(),
            language,
        }
    }

    /// Whether one of them is `number`. A composition's number has no
    /// sign, so a number stated below zero is not it.
    pub(super) fn state(&self, number: &Decimal) -> bool {
        let decimal = NumberMarks::of(self.language).decimal;
        // *2.000* from a planner that writes in a language where that is
        // two thousand reads as a plain two: it stands only for a number
        // the source writes with those three decimals.
        let thousands = decimal != '.'
            && number
                .as_str()
                .split_once('.')
                .is_some_and(|(whole, fraction)| whole.len() <= 3 && fraction.len() == 3);
        let written = number.as_str().replace('.', &decimal.to_string());
        let stated = Reading::Number {
            value: number.value(),
            signed: false,
        };
        self.runs
            .iter()
            .any(|run| run.reads == stated && (!thousands || run.written == written))
    }

    /// Whether every digit of `text` belongs to a number, or a name with
    /// digits, that is one of them.
    pub(super) fn hold(&self, text: &str) -> bool {
        digit_runs(text, self.language)
            .iter()
            .all(|run| self.runs.iter().any(|stated| stated.reads == run.reads))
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
