//! The narration against its script (#795, docs/spec/ai-reviews.md): the
//! words a transcriber heard, compared on the computer, word by word, with
//! the text the narration read. No model judges anything here; what is
//! found is where the two part, and when.
//!
//! A transcriber spells names, numbers and abbreviations its own way
//! (`spoken_form`): what reads the same aloud is no finding, and
//! a name is a minor one.

use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;

use crate::spoken_form::{Said, said_aloud, same_aloud};
use crate::{
    ContentLanguage, Finding, FindingKind, FindingWeight, HeardWord, Narration, ReviewKind,
    ReviewedThing, VideoProjectId, spoken_words,
};

/// A pause this long inside a sentence is a finding, and a serious one
/// from [`BREAK`] on.
const LONG_PAUSE: Duration = Duration::from_secs(2);
const BREAK: Duration = Duration::from_secs(4);

/// What was heard where a finding is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeardAt {
    /// Where in the audio it starts, and ends.
    pub from: Duration,
    pub to: Duration,
    /// The words heard there, as the transcriber wrote them; empty where
    /// nothing was said.
    pub words: String,
}

/// A stretch of a narration that was transcribed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeardPart {
    /// Where in the narration it ends; it starts where the one before did.
    pub end: Duration,
    /// Timed in the whole narration.
    pub words: Vec<HeardWord>,
    /// The model that listened, as the provider names it.
    pub model: String,
}

/// What of a narration was heard so far: its parts, from the start on.
/// Each is kept as soon as it is paid for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeardNarration {
    pub parts: Vec<HeardPart>,
}

impl HeardNarration {
    /// How much of `length` nobody heard yet, as where it starts.
    pub fn missing(&self, length: Duration) -> Option<Duration> {
        let heard = self.parts.last().map_or(Duration::ZERO, |part| part.end);
        (heard < length).then_some(heard)
    }

    pub fn words(&self) -> Vec<HeardWord> {
        self.parts
            .iter()
            .flat_map(|part| part.words.iter().cloned())
            .collect()
    }

    /// Who heard it: each model once, in order.
    pub fn models(&self) -> Vec<&str> {
        let mut models: Vec<&str> = Vec::new();
        for part in &self.parts {
            if !models.contains(&part.model.as_str()) {
                models.push(&part.model);
            }
        }
        models
    }
}

impl ReviewedThing {
    /// A video's one narration.
    pub fn narration(project: VideoProjectId) -> Self {
        Self {
            project,
            kind: ReviewKind::Narration,
            name: "current".to_owned(),
        }
    }
}

/// What a review of `narration` belongs to: which narration, told by when
/// it was made and how long it is, and on the lines after it the text it
/// read. Its id is left out, since a copy of the video has another.
pub fn narration_subject(narration: &Narration) -> String {
    let made = narration
        .generated_at
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!(
        "{made} {} {}\n{}",
        narration.duration.as_millis(),
        narration.words.len(),
        narration.text.as_str()
    )
}

/// The text a narration's review compared it with, from its subject.
pub(crate) fn subject_text(subject: &str) -> &str {
    subject.split_once('\n').map_or("", |(_, text)| text)
}

/// A stretch where the two sides part: words of the script that were not
/// heard there, and words heard that are not the script's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Gap {
    script: Range<usize>,
    heard: Range<usize>,
}

impl Gap {
    fn is_empty(&self) -> bool {
        self.script.is_empty() && self.heard.is_empty()
    }
}

/// The two sides, brought to the form they are said in.
struct Sides<'a> {
    text: &'a str,
    /// Where each written word of the script is.
    written: Vec<Range<usize>>,
    /// The sentence each written word is in.
    sentence: Vec<usize>,
    script: Vec<Said>,
    words: &'a [HeardWord],
    heard: Vec<Said>,
    /// Keys the script writes as names, somewhere inside a sentence.
    names: HashSet<String>,
    length: Duration,
    language: ContentLanguage,
}

/// What `heard`, the words of a narration `length` long, has that `text`,
/// the script it read, does not, and the other way around. In the order of
/// the script.
pub fn check_narration(
    text: &str,
    heard: &[HeardWord],
    length: Duration,
    language: ContentLanguage,
) -> Vec<Finding> {
    let sides = Sides::new(text, heard, length, language);
    let pairs = matching(&sides.script, &sides.heard);
    let mut findings: Vec<Finding> = sides
        .gaps(&pairs)
        .into_iter()
        .map(|gap| sides.finding(gap))
        .collect();
    findings.extend(sides.pauses(&pairs));
    // The place of one on nothing in the script goes by its time.
    findings.sort_by_key(|finding| {
        (
            finding.place,
            finding.heard.as_ref().map(|heard| heard.from),
        )
    });
    crate::content_review::most_serious(findings)
}

impl<'a> Sides<'a> {
    fn new(
        text: &'a str,
        words: &'a [HeardWord],
        length: Duration,
        language: ContentLanguage,
    ) -> Self {
        let written = spoken_words(text);
        let mut sentence = vec![0; written.len()];
        for (index, span) in crate::scene::sentence_spans(text, &written)
            .into_iter()
            .enumerate()
        {
            sentence[span].fill(index);
        }
        let of_script: Vec<&str> = written.iter().map(|range| &text[range.clone()]).collect();
        let script = said_aloud(&of_script, language);
        let known: HashSet<&str> = script.iter().map(|said| said.key.as_str()).collect();
        // A sound told in brackets is no word, and neither is a filler,
        // unless the script has it.
        let of_heard: Vec<&str> = words
            .iter()
            .map(|word| {
                let text = word.text.trim();
                if text.starts_with(['(', '[']) && text.ends_with([')', ']']) {
                    ""
                } else {
                    text
                }
            })
            .collect();
        let mut heard = said_aloud(&of_heard, language);
        heard.retain(|said| !is_filler(&said.key, language) || known.contains(said.key.as_str()));
        let names = script
            .iter()
            .filter(|said| {
                let word = said.words.start;
                word > 0
                    && sentence[word - 1] == sentence[word]
                    && starts_large(of_script[word])
                    && said.key != "i"
            })
            .map(|said| said.key.clone())
            .collect();
        Self {
            text,
            written,
            sentence,
            script,
            words,
            heard,
            names,
            length,
            language,
        }
    }

    /// The stretches between `pairs` where the two really part.
    fn gaps(&self, pairs: &[(usize, usize)]) -> Vec<Gap> {
        let mut gaps = Vec::new();
        let (mut s, mut h) = (0, 0);
        for (script, heard) in pairs
            .iter()
            .copied()
            .chain([(self.script.len(), self.heard.len())])
        {
            let gap = Gap {
                script: s..script,
                heard: h..heard,
            };
            if !gap.is_empty() {
                gaps.push(gap);
            }
            (s, h) = (script + 1, heard + 1);
        }
        self.joined(gaps)
            .into_iter()
            .filter(|gap| !self.same(gap))
            .collect()
    }

    fn same(&self, gap: &Gap) -> bool {
        same_aloud(
            &self.script[gap.script.clone()],
            &self.heard[gap.heard.clone()],
            self.language,
        )
    }

    /// Joins gaps with one shared word between them, where the word is
    /// there by chance (an "a" in the middle of other words) or the whole
    /// reads the same ("five dollars and fifty cents" against "US$ 5.50").
    fn joined(&self, gaps: Vec<Gap>) -> Vec<Gap> {
        let mut joined: Vec<Gap> = Vec::new();
        for gap in gaps {
            let Some(last) = joined.last_mut().filter(|last| {
                gap.script.start - last.script.end == 1 && gap.heard.start - last.heard.end == 1
            }) else {
                joined.push(gap);
                continue;
            };
            let whole = Gap {
                script: last.script.start..gap.script.end,
                heard: last.heard.start..gap.heard.end,
            };
            let short = self.script[last.script.end].key.chars().count() <= 3;
            let both = |gap: &Gap| !gap.script.is_empty() && !gap.heard.is_empty();
            if self.same(&whole) || (short && both(last) && both(&gap)) {
                *last = whole;
            } else {
                joined.push(gap);
            }
        }
        joined
    }

    fn finding(&self, gap: Gap) -> Finding {
        let gap = self.slid(gap);
        let script = &self.script[gap.script.clone()];
        let heard = &self.heard[gap.heard.clone()];
        // A figure or a "not" changes what is said by itself.
        let telling = |side: &[Said]| {
            side.iter()
                .any(|said| said.number || is_negation(&said.key, self.language))
        };
        let (kind, weight, about) = if script.is_empty() {
            match self.repeats(&gap) {
                Some(again) => (
                    FindingKind::Repeated,
                    serious_if(heard.len() > 2),
                    // The words of the script that were said twice.
                    again,
                ),
                None => (
                    FindingKind::Added,
                    serious_if(heard.len() > 2 || telling(heard)),
                    gap.script.clone(),
                ),
            }
        } else if heard.is_empty() {
            let kind = if self.cuts_a_sentence(&gap.script) {
                FindingKind::SentenceCut
            } else {
                FindingKind::Skipped
            };
            let weight = serious_if(script.len() > 1 || telling(script));
            (kind, weight, gap.script.clone())
        } else {
            (
                FindingKind::SaidOtherwise,
                self.weight_of_other(script, heard),
                gap.script.clone(),
            )
        };
        let (from, to) = self.times(&gap.heard);
        Finding {
            place: self.sentence_at(&about),
            kind: Some(kind),
            weight,
            what: cut(self.written(&about)),
            why: String::new(),
            mend: String::new(),
            dismissed: false,
            heard: Some(HeardAt {
                from,
                to,
                words: cut(self.heard_text(&gap.heard)),
            }),
        }
    }

    /// Words said instead of others matter, but for a name, which a
    /// transcriber spells as it can, a form of the same word, or a small
    /// word for another.
    fn weight_of_other(&self, script: &[Said], heard: &[Said]) -> FindingWeight {
        let is_name = |said: &Said| self.names.contains(&said.key);
        if script.iter().all(is_name) {
            return FindingWeight::Minor;
        }
        let both = || script.iter().chain(heard);
        if both().any(|said| said.number || is_negation(&said.key, self.language)) {
            return FindingWeight::Serious;
        }
        let joined = |side: &[Said]| -> Vec<char> {
            side.iter().flat_map(|said| said.key.chars()).collect()
        };
        let (a, b) = (joined(script), joined(heard));
        let longest = a.len().max(b.len());
        serious_if(longest > 3 && distance(&a, &b) * 10 > longest * 3)
    }

    /// Moves words heard besides the script's to the first place they can
    /// stand, so what was said twice is found by what follows it.
    fn slid(&self, mut gap: Gap) -> Gap {
        if !gap.script.is_empty() || gap.heard.is_empty() {
            return gap;
        }
        while gap.heard.start > 0
            && gap.script.start > 0
            && self.heard[gap.heard.start - 1].key == self.heard[gap.heard.end - 1].key
            && self.script[gap.script.start - 1].key == self.heard[gap.heard.start - 1].key
        {
            gap.heard = gap.heard.start - 1..gap.heard.end - 1;
            gap.script = gap.script.start - 1..gap.script.end - 1;
        }
        gap
    }

    /// The words of the script the words heard at `gap` say once more: all
    /// of them, or all but the one the speaker stopped at.
    fn repeats(&self, gap: &Gap) -> Option<Range<usize>> {
        let extra = &self.heard[gap.heard.clone()];
        let after = &self.script[gap.script.start..];
        let shared = extra
            .iter()
            .zip(after)
            .take_while(|(extra, after)| extra.key == after.key)
            .count();
        (shared == extra.len() || (shared >= 2 && shared + 1 == extra.len()))
            .then(|| gap.script.start..gap.script.start + shared)
    }

    /// Whether `missing` starts inside a sentence and takes it to its end.
    fn cuts_a_sentence(&self, missing: &Range<usize>) -> bool {
        let sentence = |said: usize| self.sentence[self.script[said].words.start];
        let begins = missing.start > 0 && sentence(missing.start - 1) == sentence(missing.start);
        let ends =
            missing.end == self.script.len() || sentence(missing.end - 1) != sentence(missing.end);
        begins && ends && missing.len() > 1
    }

    /// Long silences between two words of one sentence.
    fn pauses(&self, pairs: &[(usize, usize)]) -> Vec<Finding> {
        pairs
            .windows(2)
            .filter_map(|two| {
                let [(before, heard_before), (after, heard_after)] = *two else {
                    return None;
                };
                if after != before + 1 || heard_after != heard_before + 1 {
                    return None;
                }
                let place = self.sentence_at(&(before..after))?;
                if self.sentence_at(&(after..after + 1)) != Some(place) {
                    return None;
                }
                let from = self.words[self.heard[heard_before].words.end - 1].end;
                let to = self.words[self.heard[heard_after].words.start].start;
                let silence = to.saturating_sub(from);
                (silence >= LONG_PAUSE).then(|| Finding {
                    place: Some(place),
                    kind: Some(FindingKind::Silence),
                    weight: serious_if(silence >= BREAK),
                    // The silence is where the dots are.
                    what: cut(format!(
                        "{} … {}",
                        self.written(&(before..before + 1)),
                        self.written(&(after..after + 1))
                    )),
                    why: String::new(),
                    mend: String::new(),
                    dismissed: false,
                    heard: Some(HeardAt {
                        from,
                        to,
                        words: String::new(),
                    }),
                })
            })
            .collect()
    }

    /// When `heard` was said; for nothing, the time between the words
    /// around it.
    fn times(&self, heard: &Range<usize>) -> (Duration, Duration) {
        let start = |said: usize| self.words[self.heard[said].words.start].start;
        let end = |said: usize| self.words[self.heard[said].words.end - 1].end;
        if heard.is_empty() {
            let from = heard.start.checked_sub(1).map_or(Duration::ZERO, end);
            let to = if heard.end < self.heard.len() {
                start(heard.end)
            } else {
                self.length
            };
            (from, to.max(from))
        } else {
            let from = start(heard.start);
            (from, end(heard.end - 1).max(from))
        }
    }

    /// The sentence `about` starts in; for words the script does not have,
    /// that of the word before them.
    fn sentence_at(&self, about: &Range<usize>) -> Option<usize> {
        let said = if about.is_empty() {
            about.start.saturating_sub(1)
        } else {
            about.start
        };
        Some(self.sentence[self.script.get(said)?.words.start])
    }

    fn written(&self, about: &Range<usize>) -> &str {
        if about.is_empty() {
            return "";
        }
        let first = self.script[about.start].words.start;
        let last = self.script[about.end - 1].words.end - 1;
        &self.text[self.written[first].start..self.written[last].end]
    }

    fn heard_text(&self, heard: &Range<usize>) -> String {
        if heard.is_empty() {
            return String::new();
        }
        let first = self.heard[heard.start].words.start;
        let last = self.heard[heard.end - 1].words.end;
        self.words[first..last]
            .iter()
            .map(|word| word.text.trim())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn serious_if(serious: bool) -> FindingWeight {
    if serious {
        FindingWeight::Serious
    } else {
        FindingWeight::Minor
    }
}

fn starts_large(word: &str) -> bool {
    word.chars()
        .find(|c| c.is_alphanumeric())
        .is_some_and(char::is_uppercase)
}

/// On one line, and no longer than a finding's text.
fn cut(text: impl AsRef<str>) -> String {
    let line = text
        .as_ref()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= Finding::MAX_TEXT_CHARS {
        return line;
    }
    let mut short: String = line.chars().take(Finding::MAX_TEXT_CHARS - 1).collect();
    short.push('…');
    short
}

fn is_filler(key: &str, language: ContentLanguage) -> bool {
    match language {
        // "Um" is a word in Portuguese, and "er" and "um" are in German.
        ContentLanguage::English => {
            matches!(
                key,
                "uh" | "um" | "uhm" | "er" | "erm" | "hm" | "hmm" | "mm" | "ah"
            )
        }
        ContentLanguage::Portuguese => {
            matches!(key, "hum" | "hm" | "hmm" | "ah" | "ahn" | "eh" | "uh")
        }
        _ => matches!(key, "uh" | "hm" | "hmm"),
    }
}

/// A word whose loss turns a sentence around.
fn is_negation(key: &str, language: ContentLanguage) -> bool {
    match language {
        ContentLanguage::English => matches!(key, "not" | "no" | "never" | "without" | "nor"),
        ContentLanguage::Portuguese => {
            matches!(key, "nao" | "nunca" | "sem" | "nem" | "jamais")
        }
        ContentLanguage::Spanish => matches!(key, "no" | "nunca" | "sin" | "ni" | "jamas"),
        ContentLanguage::German => {
            matches!(key, "nicht" | "nie" | "ohne" | "kein" | "keine" | "niemals")
        }
        ContentLanguage::French => matches!(key, "pas" | "ne" | "jamais" | "sans" | "ni"),
    }
}

/// How many letters part `a` from `b`.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, one) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, other) in b.iter().enumerate() {
            let kept = corner + usize::from(one != other);
            corner = row[j + 1];
            row[j + 1] = kept.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

/// The pairs (word of the script, word heard) of the longest run of words
/// both have in the same order. In memory that grows with the words, not
/// with their square: an hour's narration has nine thousand.
fn matching(script: &[Said], heard: &[Said]) -> Vec<(usize, usize)> {
    let mut numbers = std::collections::HashMap::new();
    let mut numbered = |side: &'_ [Said]| -> Vec<u32> {
        side.iter()
            .map(|said| {
                let next = numbers.len() as u32;
                *numbers.entry(said.key.clone()).or_insert(next)
            })
            .collect()
    };
    let (a, b) = (numbered(script), numbered(heard));
    let mut pairs = Vec::new();
    match_words(&a, &b, 0, 0, &mut pairs);
    pairs
}

/// Hirschberg's way: halve `a`, find where `b` is best halved with it, and
/// do the same on each side.
fn match_words(a: &[u32], b: &[u32], at: usize, from: usize, pairs: &mut Vec<(usize, usize)>) {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    pairs.extend((0..start).map(|index| (at + index, from + index)));
    let (a, b, at, from) = (&a[start..], &b[start..], at + start, from + start);
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, tail) = (&a[..a.len() - end], a.len() - end);
    let (b, heard_tail) = (&b[..b.len() - end], b.len() - end);
    if a.len() == 1 {
        if let Some(index) = b.iter().position(|b| *b == a[0]) {
            pairs.push((at, from + index));
        }
    } else if !a.is_empty() && !b.is_empty() {
        let half = a.len() / 2;
        let before = run_lengths(a[..half].iter(), b.iter(), b.len());
        let after = run_lengths(a[half..].iter().rev(), b.iter().rev(), b.len());
        let split = (0..=b.len())
            .max_by_key(|split| before[*split] + after[b.len() - split])
            .unwrap_or(0);
        match_words(&a[..half], &b[..split], at, from, pairs);
        match_words(&a[half..], &b[split..], at + half, from + split, pairs);
    }
    pairs.extend((0..end).map(|index| (at + tail + index, from + heard_tail + index)));
}

/// The longest run `a` shares with each start of `b`.
fn run_lengths<'a>(
    a: impl Iterator<Item = &'a u32>,
    b: impl Iterator<Item = &'a u32> + Clone,
    width: usize,
) -> Vec<u32> {
    let mut row = vec![0u32; width + 1];
    for one in a {
        let mut corner = 0;
        for (j, other) in b.clone().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if one == other {
                corner + 1
            } else {
                above.max(row[j])
            };
            corner = above;
        }
    }
    row
}

#[cfg(test)]
#[path = "narration_check_tests.rs"]
mod tests;
