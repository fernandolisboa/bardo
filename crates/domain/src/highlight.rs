//! Highlights (#707, `docs/spec/highlights.md`, *Finding highlights*):
//! stretches of a source video worth a video of their own, suggested by
//! Bardo or marked by the user, then kept or discarded.
//!
//! What a model proposes names sentences by number. Everything after that
//! is Bardo's: which sentences exist, how long the stretch is, where it
//! may start and end, and which proposals say the same.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, SystemTime};

use crate::reading::{is_marked, sentence_ends_at};
use crate::source_video::one_line;
use crate::{
    Confidence, JobId, ProfileId, ReadText, ReadWord, Reason, RepositoryError, Score, SourceRange,
    SourceVideoId,
};

uuid_id!(
    /// Identifies a highlight.
    HighlightId
);

/// The shortest and the longest a highlight may be.
pub const SHORTEST_HIGHLIGHT: Duration = Duration::from_secs(10);
pub const LONGEST_HIGHLIGHT: Duration = Duration::from_secs(10 * 60);
/// The most highlights one run asks for.
pub const MOST_HIGHLIGHTS: u32 = 30;
/// How much of a source is asked about at once, and how much of it the
/// next request repeats.
pub const FINDING_WINDOW: Duration = Duration::from_secs(60 * 60);
pub const FINDING_OVERLAP: Duration = Duration::from_secs(3 * 60);
/// The most characters each text of a highlight holds.
pub const MAX_HIGHLIGHT_TITLE: usize = 100;
pub const MAX_OPENING_LINE: usize = 90;
pub const MAX_HIGHLIGHT_REASON: usize = 200;
/// The most characters of *what to look for*.
pub const MAX_LOOKING_FOR: usize = 500;

/// With no number asked, one highlight is looked for in this much talk.
const TALK_PER_HIGHLIGHT: Duration = Duration::from_secs(6 * 60);
const FEWEST_BY_ITSELF: u32 = 3;
/// Silence this long ends a sentence whatever its last word is.
const SENTENCE_PAUSE: Duration = Duration::from_secs(2);
/// Talk with no punctuation is cut at a breath once it is this long, and
/// anyway at the longer mark.
const LONG_SENTENCE: usize = 25;
const LONGEST_SENTENCE: usize = 40;
const BREATH: Duration = Duration::from_millis(500);
/// How much of the silence around its words a highlight takes: never more
/// than half of it.
const LEAD: Duration = Duration::from_millis(150);
const TAIL: Duration = Duration::from_millis(300);
/// Two words' times may overlap this much and still be one after the
/// other: providers round.
const ROUNDING: Duration = Duration::from_millis(80);
/// How many words a start or an end may give way by where people talk over
/// each other.
const TALKED_OVER: usize = 5;
/// Where nothing is read, the ends move by these.
const SMALL_STEP: Duration = Duration::from_millis(500);
const LARGE_STEP: Duration = Duration::from_secs(5);

/// How long the highlights looked for may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HighlightLength {
    shortest: Duration,
    longest: Duration,
}

/// Why a typed range of lengths is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum LengthRefusal {
    #[error("shorter than ten seconds")]
    TooShort,
    #[error("longer than ten minutes")]
    TooLong,
    #[error("the shortest is not under the longest")]
    Backwards,
}

impl LengthRefusal {
    pub const ALL: [LengthRefusal; 3] = [Self::TooShort, Self::TooLong, Self::Backwards];
}

impl HighlightLength {
    const fn seconds(shortest: u64, longest: u64) -> Self {
        Self {
            shortest: Duration::from_secs(shortest),
            longest: Duration::from_secs(longest),
        }
    }

    /// The ranges offered by name, the shortest first.
    pub const OFFERED: [HighlightLength; 4] = [
        Self::seconds(15, 30),
        Self::seconds(30, 60),
        Self::seconds(60, 90),
        Self::seconds(90, 180),
    ];

    /// A range of the user's own.
    pub fn between(shortest: Duration, longest: Duration) -> Result<Self, LengthRefusal> {
        if shortest < SHORTEST_HIGHLIGHT {
            return Err(LengthRefusal::TooShort);
        }
        if longest > LONGEST_HIGHLIGHT {
            return Err(LengthRefusal::TooLong);
        }
        if shortest >= longest {
            return Err(LengthRefusal::Backwards);
        }
        Ok(Self { shortest, longest })
    }

    pub fn shortest(self) -> Duration {
        self.shortest
    }

    pub fn longest(self) -> Duration {
        self.longest
    }

    pub fn holds(self, length: Duration) -> bool {
        length >= self.shortest && length <= self.longest
    }
}

impl Default for HighlightLength {
    fn default() -> Self {
        Self::OFFERED[1]
    }
}

/// What a highlight is, as the model that proposed it sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightKind {
    Story,
    Opinion,
    Tip,
    Funny,
    Emotional,
    Argument,
    Explanation,
    /// Something is done: seen, not said (#716).
    Action,
    /// A face, a gesture or a crowd answers something: seen, not said.
    Reaction,
}

impl HighlightKind {
    pub const ALL: [HighlightKind; 9] = [
        Self::Story,
        Self::Opinion,
        Self::Tip,
        Self::Funny,
        Self::Emotional,
        Self::Argument,
        Self::Explanation,
        Self::Action,
        Self::Reaction,
    ];

    /// The kinds a search of what is said answers with.
    pub const SAID: [HighlightKind; 7] = [
        Self::Story,
        Self::Opinion,
        Self::Tip,
        Self::Funny,
        Self::Emotional,
        Self::Argument,
        Self::Explanation,
    ];

    /// How it is stored, and how a model answers it.
    pub fn code(self) -> &'static str {
        match self {
            Self::Story => "story",
            Self::Opinion => "opinion",
            Self::Tip => "tip",
            Self::Funny => "funny",
            Self::Emotional => "emotional",
            Self::Argument => "argument",
            Self::Explanation => "explanation",
            Self::Action => "action",
            Self::Reaction => "reaction",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// What a search for highlights goes by (#716).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FoundIn {
    /// The words, as they were read.
    #[default]
    Speech,
    /// The picture with its sound, as a model that watches videos sees it.
    Picture,
}

impl FoundIn {
    pub const ALL: [FoundIn; 2] = [Self::Speech, Self::Picture];

    pub fn code(self) -> &'static str {
        match self {
            Self::Speech => "speech",
            Self::Picture => "picture",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|found| found.code() == code)
    }
}

/// Who made a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightOrigin {
    /// Bardo proposed it.
    Suggested,
    /// The user marked it.
    Marked,
}

impl HighlightOrigin {
    pub const ALL: [HighlightOrigin; 2] = [Self::Suggested, Self::Marked];

    pub fn code(self) -> &'static str {
        match self {
            Self::Suggested => "suggested",
            Self::Marked => "marked",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.code() == code)
    }
}

/// What the user decided about a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightState {
    /// Nothing yet.
    Suggested,
    Kept,
    Discarded,
}

impl HighlightState {
    pub const ALL: [HighlightState; 3] = [Self::Suggested, Self::Kept, Self::Discarded];

    pub fn code(self) -> &'static str {
        match self {
            Self::Suggested => "suggested",
            Self::Kept => "kept",
            Self::Discarded => "discarded",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.code() == code)
    }
}

/// What the decision engine said about a highlight: typed reasons, each
/// judged from its words.
#[derive(Debug, Clone, PartialEq)]
pub struct HighlightRanking {
    /// Whether it is understood by someone who saw nothing else of the
    /// video. Higher is better, as in all four.
    pub stands_alone: Reason,
    /// Whether its first seconds would hold a viewer.
    pub hook: Reason,
    /// Whether it gives what its start promises.
    pub payoff: Reason,
    /// Whether it fits the channel; `None` when it is for none.
    pub fit: Option<Reason>,
    /// The engine's model, for the record.
    pub model: String,
    pub ranked_at: SystemTime,
}

impl HighlightRanking {
    /// The weights of the score, applied here and not asked of the engine
    /// so they stay visible, like a theme's. In hundredths. The hook
    /// leads: a short video nobody stays for says nothing.
    pub const HOOK_WEIGHT: u32 = 35;
    pub const STANDS_ALONE_WEIGHT: u32 = 30;
    pub const PAYOFF_WEIGHT: u32 = 20;
    pub const FIT_WEIGHT: u32 = 15;

    /// From 0 to 100: the weighted mean of the reasons there are, a half
    /// rounded up.
    pub fn score(&self) -> Score {
        let reasons = [
            (Self::HOOK_WEIGHT, Some(self.hook)),
            (Self::STANDS_ALONE_WEIGHT, Some(self.stands_alone)),
            (Self::PAYOFF_WEIGHT, Some(self.payoff)),
            (Self::FIT_WEIGHT, self.fit),
        ];
        let (mut sum, mut weights) = (0, 0);
        for (weight, reason) in reasons {
            if let Some(reason) = reason {
                sum += weight * u32::from(reason.score.value());
                weights += weight;
            }
        }
        // At most 100: a weighted mean of numbers from 0 to 100.
        Score::new(((sum + weights / 2) / weights) as u8)
    }

    /// The ranking is only as sure as its least sure reason.
    pub fn confidence(&self) -> Confidence {
        [
            Some(self.stands_alone),
            Some(self.hook),
            Some(self.payoff),
            self.fit,
        ]
        .into_iter()
        .flatten()
        .map(|reason| reason.confidence)
        .fold(
            Confidence::new(1.0),
            |lowest, c| {
                if c < lowest { c } else { lowest }
            },
        )
    }
}

/// A stretch of a source worth a video of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Highlight {
    pub id: HighlightId,
    pub source: SourceVideoId,
    /// Timed from the start of the file.
    pub stretch: SourceRange,
    pub title: String,
    /// The line that opens it on screen; may be empty.
    pub opening: String,
    /// Where its strongest sentence is said.
    pub strongest: Option<SourceRange>,
    /// Where the other sentences that carry it are said, in order (#717).
    pub strong: Vec<SourceRange>,
    /// `None` for one the user marked.
    pub kind: Option<HighlightKind>,
    /// Why it was proposed; empty for one the user marked.
    pub reason: String,
    pub origin: HighlightOrigin,
    pub state: HighlightState,
    /// The user changed its ends or its words.
    pub edited: bool,
    /// Of the stretch as it was proposed.
    pub ranking: Option<HighlightRanking>,
    /// The job that proposed it.
    pub found_by: Option<JobId>,
    /// What that job went by. One the user marked is of the speech.
    pub found_in: FoundIn,
    pub created_at: SystemTime,
    pub updated_at: SystemTime,
}

impl Highlight {
    /// What a finding proposed.
    pub fn suggested(
        source: SourceVideoId,
        proposed: ProposedHighlight,
        (found_by, found_in): (JobId, FoundIn),
        now: SystemTime,
    ) -> Self {
        Self {
            id: HighlightId::new(),
            source,
            stretch: proposed.stretch,
            title: proposed.title,
            opening: proposed.opening,
            strongest: proposed.strongest,
            strong: proposed.strong,
            kind: Some(proposed.kind),
            reason: proposed.reason,
            origin: HighlightOrigin::Suggested,
            state: HighlightState::Suggested,
            edited: false,
            ranking: None,
            found_by: Some(found_by),
            found_in,
            created_at: now,
            updated_at: now,
        }
    }

    /// One the user marked: they chose it, so it is kept.
    pub fn marked(
        source: SourceVideoId,
        stretch: SourceRange,
        title: &str,
        now: SystemTime,
    ) -> Self {
        Self {
            id: HighlightId::new(),
            source,
            stretch,
            title: one_line(title, MAX_HIGHLIGHT_TITLE).unwrap_or_default(),
            opening: String::new(),
            strongest: None,
            strong: Vec::new(),
            kind: None,
            reason: String::new(),
            origin: HighlightOrigin::Marked,
            state: HighlightState::Kept,
            edited: false,
            ranking: None,
            found_by: None,
            found_in: FoundIn::Speech,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn length(&self) -> Duration {
        self.stretch.length()
    }

    /// Whether the user had a hand in it. Finding again leaves such a one
    /// alone and proposes nothing like it; the others give their place to
    /// what the new run finds, when it goes by the same.
    pub fn stays(&self) -> bool {
        self.state != HighlightState::Suggested || self.edited
    }

    /// Gives it another title and opening line. An empty title changes
    /// nothing of the title: a highlight always has one.
    pub fn reword(&mut self, title: &str, opening: &str) -> bool {
        let title = one_line(title, MAX_HIGHLIGHT_TITLE).unwrap_or_else(|| self.title.clone());
        let opening = one_line(opening, MAX_OPENING_LINE).unwrap_or_default();
        let changed = title != self.title || opening != self.opening;
        if changed {
            (self.title, self.opening) = (title, opening);
            self.edited = true;
        }
        changed
    }

    /// Gives it another stretch.
    pub fn recut(&mut self, stretch: SourceRange) {
        if stretch != self.stretch {
            self.stretch = stretch;
            self.edited = true;
        }
    }

    fn holds(&self, said: &SourceRange) -> bool {
        said.start >= self.stretch.start && said.end <= self.stretch.end
    }

    /// Where its strongest sentence is said, while the stretch holds it.
    pub fn strongest(&self) -> Option<SourceRange> {
        self.strongest.filter(|said| self.holds(said))
    }

    /// Where the other sentences that carry it are said, those the stretch
    /// holds.
    pub fn strong(&self) -> Vec<SourceRange> {
        let held = self.strong.iter().filter(|said| self.holds(said));
        held.copied().collect()
    }
}

/// Puts highlights in the order they are shown: the best score first, then
/// the ones with none as they come in the source.
pub fn order_highlights(highlights: &mut [Highlight]) {
    highlights.sort_by_key(|highlight| {
        (
            Reverse(highlight.ranking.as_ref().map(HighlightRanking::score)),
            highlight.stretch.start,
            highlight.stretch.end,
        )
    });
}

/// A sentence of a reading, as a request numbers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadSentence {
    /// Its words, in [`ReadText::words`].
    pub words: Range<usize>,
    pub start: Duration,
    pub end: Duration,
    pub speaker: Option<u32>,
}

impl ReadText {
    /// The words in sentences: what one person says up to a full stop, a
    /// long silence or, with no punctuation, a breath.
    pub fn sentences(&self) -> Vec<ReadSentence> {
        self.sentences_ending(|index| sentence_ends_at(&self.words, index))
    }

    /// Its sentences as they were cut until #1050, when the full stop of
    /// `Dr.` ended one.
    pub fn sentences_at_every_stop(&self) -> Vec<ReadSentence> {
        self.sentences_ending(|index| is_marked(&self.words[index].text))
    }

    fn sentences_ending(&self, ends_at: impl Fn(usize) -> bool) -> Vec<ReadSentence> {
        let mut sentences: Vec<ReadSentence> = Vec::new();
        let mut closed = true;
        for (index, word) in self.words.iter().enumerate() {
            if let Some(open) = sentences.last_mut()
                && !closed
            {
                let quiet = word.start.saturating_sub(open.end);
                let said = open.words.len();
                let same = word.speaker.is_none()
                    || open.speaker.is_none()
                    || open.speaker == word.speaker;
                if same
                    && quiet < SENTENCE_PAUSE
                    && said < LONGEST_SENTENCE
                    && !(said >= LONG_SENTENCE && quiet >= BREATH)
                {
                    open.words.end = index + 1;
                    open.end = open.end.max(word.end);
                    open.speaker = open.speaker.or(word.speaker);
                    closed = ends_at(index);
                    continue;
                }
            }
            sentences.push(ReadSentence {
                words: index..index + 1,
                start: word.start,
                end: word.end,
                speaker: word.speaker,
            });
            closed = ends_at(index);
        }
        sentences
    }
}

/// The sentences of the next request, from the first that starts at `from`
/// or later, and where the request after it starts; `None` for that when
/// this one reaches the end. `None` when nothing is said from `from` on.
pub fn finding_window(
    sentences: &[ReadSentence],
    from: Duration,
) -> Option<(Range<usize>, Option<Duration>)> {
    let first = sentences.partition_point(|sentence| sentence.start < from);
    let start = sentences.get(first)?.start;
    let end = start + FINDING_WINDOW;
    let held = sentences[first..].partition_point(|sentence| sentence.start < end);
    // A sentence that runs past the end is the next request's, unless it is
    // all there is.
    let mut last = first + held;
    while last > first + 1 && sentences[last - 1].end > end {
        last -= 1;
    }
    let next = (last < sentences.len()).then(|| end - FINDING_OVERLAP);
    Some((first..last, next))
}

/// The parts of `range` a model watches, one request each: as long as a
/// request about the words, and overlapping as much, so a moment on the
/// line between two is whole in one of them.
pub fn watching_windows(range: SourceRange) -> Vec<SourceRange> {
    let mut windows = Vec::new();
    let mut start = range.start;
    while start < range.end {
        let end = (start + FINDING_WINDOW).min(range.end);
        windows.push(SourceRange { start, end });
        if end == range.end {
            break;
        }
        start = end - FINDING_OVERLAP;
    }
    windows
}

/// How many highlights to look for in a source with `talk` of talk, or
/// that long to watch: the number asked, or one for each six minutes.
pub fn highlights_wanted(asked: Option<u32>, talk: Duration) -> u32 {
    match asked {
        Some(asked) => asked.clamp(1, MOST_HIGHLIGHTS),
        None => {
            let by_talk = talk.as_secs().div_ceil(TALK_PER_HIGHLIGHT.as_secs());
            u32::try_from(by_talk)
                .unwrap_or(MOST_HIGHLIGHTS)
                .clamp(FEWEST_BY_ITSELF, MOST_HIGHLIGHTS)
        }
    }
}

/// The time from word `first` to word `last`, both whole, with some of the
/// silence around them. Where someone talks over an end, the end gives way
/// so that it falls inside nobody's word.
pub fn stretch_of_words(
    text: &ReadText,
    first: usize,
    last: usize,
    within: SourceRange,
) -> Option<SourceRange> {
    if first > last || last >= text.words.len() {
        return None;
    }
    Some(SourceRange {
        start: start_at(text, first, within),
        end: end_at(text, last, within),
    })
}

/// Where a highlight whose first word is `first` starts.
fn start_at(text: &ReadText, mut first: usize, within: SourceRange) -> Duration {
    let words = &text.words;
    for _ in 0..TALKED_OVER {
        let near = first.saturating_sub(TALKED_OVER * 4);
        let over = (near..first).find(|index| words[*index].end > words[first].start + ROUNDING);
        match over {
            Some(index) => first = index,
            None => break,
        }
    }
    let start = words[first].start;
    let near = first.saturating_sub(TALKED_OVER * 4);
    let before = words[near..first]
        .iter()
        .map(|word| word.end.min(start))
        .max()
        .unwrap_or(within.start.min(start));
    whole_millis(start - ((start - before) / 2).min(LEAD))
}

/// Highlights are kept in whole milliseconds: an edge between two would
/// never be the one kept, and moving to it would go nowhere.
fn whole_millis(at: Duration) -> Duration {
    Duration::from_millis(u64::try_from(at.as_millis()).unwrap_or(u64::MAX))
}

/// Where a highlight whose last word is `last` ends.
fn end_at(text: &ReadText, mut last: usize, within: SourceRange) -> Duration {
    let words = &text.words;
    let ends = |last: usize| {
        words[last.saturating_sub(TALKED_OVER * 4)..=last]
            .iter()
            .map(|word| word.end)
            .max()
            .unwrap_or_default()
    };
    for _ in 0..TALKED_OVER {
        match words.get(last + 1) {
            Some(next) if next.start + ROUNDING < ends(last) => last += 1,
            _ => break,
        }
    }
    let end = ends(last);
    let after = words
        .get(last + 1)
        .map_or(within.end, |next| next.start)
        .max(end);
    whole_millis(end + ((after - end) / 2).min(TAIL))
}

/// Whether an end of `stretch` falls inside a word: people talk over each
/// other for so long that no end near it is clear.
fn cuts_a_word(text: &ReadText, stretch: SourceRange) -> bool {
    let inside =
        |at: Duration, word: &ReadWord| at > word.start + ROUNDING && at + ROUNDING < word.end;
    text.words
        .iter()
        .any(|word| inside(stretch.start, word) || inside(stretch.end, word))
}

/// The room the words said in `range` have in `whole`, all that is read of
/// the file: from the last word said before them to the first one after.
pub fn room_for_words(whole: &ReadText, range: SourceRange, length: Duration) -> SourceRange {
    let first = whole.words.partition_point(|word| word.start < range.start);
    let after = whole.words.partition_point(|word| word.start < range.end);
    SourceRange {
        start: whole.words[..first]
            .iter()
            .map(|word| word.end)
            .max()
            .unwrap_or_default(),
        end: whole.words.get(after).map_or(length, |word| word.start),
    }
}

/// One of the two ends of a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightEnd {
    Start,
    End,
}

/// How far an end moves at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndStep {
    /// A word, or half a second where nothing is read.
    Small,
    /// A sentence, or five seconds where nothing is read.
    Large,
}

/// A move of one end of a highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EndMove {
    pub end: HighlightEnd,
    pub step: EndStep,
    /// Towards the end of the video.
    pub later: bool,
}

/// Whether the ends of `stretch` move by words: something is read there.
pub fn moves_by_words(text: &ReadText, stretch: SourceRange) -> bool {
    text.words
        .iter()
        .any(|word| word.end > stretch.start && word.start < stretch.end)
}

/// `stretch` after `asked`; `None` where the end cannot go: there is no
/// other word that way, or the highlight would be too short or too long.
pub fn moved_end(
    text: &ReadText,
    stretch: SourceRange,
    asked: EndMove,
    within: SourceRange,
) -> Option<SourceRange> {
    let at = match asked.end {
        HighlightEnd::Start => stretch.start,
        HighlightEnd::End => stretch.end,
    };
    let to = if moves_by_words(text, stretch) {
        next_edge(text, at, asked, within)?
    } else {
        let step = match asked.step {
            EndStep::Small => SMALL_STEP,
            EndStep::Large => LARGE_STEP,
        };
        let to = if asked.later {
            (at + step).min(within.end)
        } else {
            at.saturating_sub(step).max(within.start)
        };
        (to != at).then_some(to)?
    };
    let moved = match asked.end {
        HighlightEnd::Start => SourceRange {
            start: to,
            end: stretch.end,
        },
        HighlightEnd::End => SourceRange {
            start: stretch.start,
            end: to,
        },
    };
    may_be_highlight(moved).then_some(moved)
}

/// Whether `stretch` is long enough, and short enough, to be a highlight.
pub fn may_be_highlight(stretch: SourceRange) -> bool {
    stretch.end > stretch.start
        && stretch.length() >= SHORTEST_HIGHLIGHT
        && stretch.length() <= LONGEST_HIGHLIGHT
}

/// The next place past `at` where the end may be.
fn next_edge(
    text: &ReadText,
    at: Duration,
    asked: EndMove,
    within: SourceRange,
) -> Option<Duration> {
    // The words an end may stand at: any, or the first and last of each
    // sentence.
    let places: Vec<usize> = match asked.step {
        EndStep::Small => {
            let near = text.words.partition_point(|word| word.start < at);
            let far = TALKED_OVER * 8;
            (near.saturating_sub(far)..(near + far).min(text.words.len())).collect()
        }
        EndStep::Large => text
            .sentences()
            .into_iter()
            .map(|sentence| match asked.end {
                HighlightEnd::Start => sentence.words.start,
                HighlightEnd::End => sentence.words.end - 1,
            })
            .collect(),
    };
    let edges = places.into_iter().map(|index| match asked.end {
        HighlightEnd::Start => start_at(text, index, within),
        HighlightEnd::End => end_at(text, index, within),
    });
    if asked.later {
        edges.filter(|edge| *edge > at).min()
    } else {
        edges.filter(|edge| *edge < at).max()
    }
}

/// The most sentences beside its strongest that are said to carry a
/// highlight: with every line strong, none stands out.
pub const MAX_STRONG_LINES: usize = 3;

/// A highlight as a model answered it: sentences by the numbers the
/// request gave them, from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightAnswer {
    pub first: i64,
    pub last: i64,
    pub title: String,
    pub opening: String,
    pub strongest: i64,
    /// Other sentences that carry it.
    pub strong: Vec<i64>,
    pub reason: String,
    pub kind: HighlightKind,
}

/// A highlight that passed Bardo's checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedHighlight {
    pub stretch: SourceRange,
    pub title: String,
    pub opening: String,
    pub strongest: Option<SourceRange>,
    pub strong: Vec<SourceRange>,
    pub reason: String,
    pub kind: HighlightKind,
}

/// Why a proposal is dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProposalRefusal {
    /// It names a sentence the request did not hold, or ends before it
    /// starts.
    NoSuchSentence,
    /// It names a time the part watched did not hold, or ends before it
    /// starts.
    NoSuchTime,
    /// Its length is not the one asked.
    Length,
    /// It would start or end inside a word.
    CutsAWord,
    NoTitle,
}

/// Checks `answer` against the sentences its request held, `window` of
/// `sentences`, and works out its stretch. `whole` is all that is read of
/// the file: a word out of the range asked is cut no more than one in it.
pub fn check_proposal(
    text: &ReadText,
    whole: &ReadText,
    sentences: &[ReadSentence],
    window: &Range<usize>,
    length: HighlightLength,
    within: SourceRange,
    answer: &HighlightAnswer,
) -> Result<ProposedHighlight, ProposalRefusal> {
    let numbered = |number: i64| {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        window.contains(&index).then(|| sentences.get(index))?
    };
    let (Some(first), Some(last)) = (numbered(answer.first), numbered(answer.last)) else {
        return Err(ProposalRefusal::NoSuchSentence);
    };
    let stretch = stretch_of_words(text, first.words.start, last.words.end - 1, within)
        .ok_or(ProposalRefusal::NoSuchSentence)?;
    if !length.holds(stretch.length()) {
        return Err(ProposalRefusal::Length);
    }
    if cuts_a_word(whole, stretch) {
        return Err(ProposalRefusal::CutsAWord);
    }
    let title = one_line(&answer.title, MAX_HIGHLIGHT_TITLE).ok_or(ProposalRefusal::NoTitle)?;
    // One that is not in the highlight is left out, not the highlight.
    let said = |number: i64| {
        numbered(number)
            .map(|sentence| SourceRange {
                start: sentence.start,
                end: sentence.end,
            })
            .filter(|said| said.start >= stretch.start && said.end <= stretch.end)
    };
    let mut strong: Vec<SourceRange> = Vec::new();
    for number in &answer.strong {
        let known = |line: &SourceRange| strong.contains(line);
        if *number != answer.strongest
            && strong.len() < MAX_STRONG_LINES
            && let Some(line) = said(*number).filter(|line| !known(line))
        {
            strong.push(line);
        }
    }
    strong.sort_by_key(|said| said.start);
    Ok(ProposedHighlight {
        stretch,
        title,
        opening: one_line(&answer.opening, MAX_OPENING_LINE).unwrap_or_default(),
        strongest: said(answer.strongest),
        strong,
        reason: one_line(&answer.reason, MAX_HIGHLIGHT_REASON).unwrap_or_default(),
        kind: answer.kind,
    })
}

/// A moment as a model that watched a part of the video answered it: its
/// times are in seconds from the start of that part.
#[derive(Debug, Clone, PartialEq)]
pub struct MomentAnswer {
    pub start: f64,
    pub end: f64,
    pub title: String,
    pub opening: String,
    pub reason: String,
    pub kind: HighlightKind,
}

/// Checks a moment seen in `window` of the source, and works out its
/// stretch. Where `whole`, all that is read of the file, has words, an end
/// that falls inside one goes past it: a moment seen cuts a word no more
/// than one said does.
pub fn check_moment(
    whole: &ReadText,
    window: SourceRange,
    length: HighlightLength,
    answer: &MomentAnswer,
) -> Result<ProposedHighlight, ProposalRefusal> {
    // A second of grace: the model watches a frame a second.
    let last = window.length().as_secs_f64() + 1.0;
    let times = [answer.start, answer.end];
    if !times.iter().all(|at| (0.0..=last).contains(at)) || answer.end <= answer.start {
        return Err(ProposalRefusal::NoSuchTime);
    }
    let [start, end] =
        times.map(|at| whole_millis(window.start + Duration::from_secs_f64(at)).min(window.end));
    if !length.holds(end.saturating_sub(start)) {
        return Err(ProposalRefusal::Length);
    }
    let stretch = out_of_words(whole, SourceRange { start, end }, window);
    if !may_be_highlight(stretch) {
        return Err(ProposalRefusal::Length);
    }
    if cuts_a_word(whole, stretch) {
        return Err(ProposalRefusal::CutsAWord);
    }
    let title = one_line(&answer.title, MAX_HIGHLIGHT_TITLE).ok_or(ProposalRefusal::NoTitle)?;
    Ok(ProposedHighlight {
        stretch,
        title,
        opening: one_line(&answer.opening, MAX_OPENING_LINE).unwrap_or_default(),
        // A sentence: a moment seen has none to name.
        strongest: None,
        strong: Vec::new(),
        reason: one_line(&answer.reason, MAX_HIGHLIGHT_REASON).unwrap_or_default(),
        kind: answer.kind,
    })
}

/// `stretch` with each end that is inside a word moved to that word's own
/// edge: the word is in whole.
fn out_of_words(text: &ReadText, stretch: SourceRange, within: SourceRange) -> SourceRange {
    let around = |at: Duration| {
        text.words
            .iter()
            .position(|word| at > word.start && at < word.end)
    };
    SourceRange {
        start: around(stretch.start).map_or(stretch.start, |word| start_at(text, word, within)),
        end: around(stretch.end).map_or(stretch.end, |word| end_at(text, word, within)),
    }
}

/// `stretch`, timed on a source's link, as it is in a file that starts
/// `later` milliseconds after the link does: what comes before the file's
/// start, or after its end at `length`, is cut off. `None` when what is
/// left is no highlight.
pub fn moved_to_file(stretch: SourceRange, later: i64, length: Duration) -> Option<SourceRange> {
    let place = |at: Duration| shifted(at, later).min(length);
    let moved = SourceRange {
        start: place(stretch.start),
        end: place(stretch.end),
    };
    may_be_highlight(moved).then_some(moved)
}

/// The time on the file of `at` on the link, no earlier than its start.
pub fn shifted(at: Duration, later: i64) -> Duration {
    let by = Duration::from_millis(later.unsigned_abs());
    if later >= 0 {
        at.saturating_sub(by)
    } else {
        at + by
    }
}

/// Whether two stretches are the same highlight told twice: they share more
/// than half the time of the shorter.
pub fn same_highlight(one: SourceRange, other: SourceRange) -> bool {
    let shared = one
        .end
        .min(other.end)
        .saturating_sub(one.start.max(other.start));
    shared * 2 > one.length().min(other.length())
}

/// The proposals to keep, at most `most`, in the source's order. Each
/// request answers its best first, so `answers` holds one list for each:
/// all the first ones are taken before any second. One that repeats a
/// better one, or something in `taken`, is dropped.
pub fn choose_proposals(
    answers: Vec<Vec<ProposedHighlight>>,
    taken: &[SourceRange],
    most: usize,
) -> Vec<ProposedHighlight> {
    let mut ranked: Vec<(usize, ProposedHighlight)> = answers
        .into_iter()
        .flat_map(|answer| answer.into_iter().enumerate())
        .collect();
    ranked.sort_by_key(|(place, _)| *place);
    let mut chosen: Vec<ProposedHighlight> = Vec::new();
    for (_, proposal) in ranked {
        if chosen.len() == most {
            break;
        }
        let known = taken
            .iter()
            .copied()
            .chain(chosen.iter().map(|chosen| chosen.stretch))
            .any(|stretch| same_highlight(proposal.stretch, stretch));
        if !known {
            chosen.push(proposal);
        }
    }
    chosen.sort_by_key(|proposal| (proposal.stretch.start, proposal.stretch.end));
    chosen
}

/// Keeps the highlights of source videos.
pub trait HighlightRepository: Send + Sync {
    /// All of a source's, in any state and in no particular order.
    fn highlights(&self, source: SourceVideoId) -> Result<Vec<Highlight>, RepositoryError>;

    fn highlight(&self, id: HighlightId) -> Result<Option<Highlight>, RepositoryError>;

    /// How many wait for the user's word in each source of `owner`.
    fn suggested_highlights(
        &self,
        owner: ProfileId,
    ) -> Result<HashMap<SourceVideoId, usize>, RepositoryError>;

    /// Inserts a highlight, or writes what the user may change of one:
    /// its stretch, its words and its state. A ranking that arrived
    /// meanwhile stays.
    fn save_highlight(&self, highlight: &Highlight) -> Result<(), RepositoryError>;

    /// Puts `found` in the place of the suggestions of `source` that were
    /// `found_in` the same and the user has not touched, all or none. `false`, and nothing changed, once
    /// the source is gone or has another file than `fingerprint`'s.
    fn replace_suggestions(
        &self,
        source: SourceVideoId,
        fingerprint: &str,
        found_in: FoundIn,
        found: &[Highlight],
    ) -> Result<bool, RepositoryError>;

    /// Writes the ranking of each, and nothing else of it. One that is
    /// gone is left out.
    fn save_highlight_rankings(
        &self,
        rankings: &[(HighlightId, HighlightRanking)],
    ) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn range(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: ms(start),
            end: ms(end),
        }
    }

    const WHOLE: SourceRange = SourceRange {
        start: Duration::ZERO,
        end: Duration::from_secs(4 * 60 * 60),
    };

    /// Words of 400 ms, 100 ms apart, each `speaker:text`; `-n` waits `n`
    /// milliseconds more.
    fn text(said: &str) -> ReadText {
        let mut at = ms(1000);
        let mut words = Vec::new();
        for token in said.split_whitespace() {
            if let Some(wait) = token.strip_prefix('-') {
                at += ms(wait.parse().unwrap());
                continue;
            }
            let (speaker, text) = token.split_once(':').unwrap_or(("", token));
            words.push(ReadWord {
                text: text.into(),
                start: at,
                end: at + ms(400),
                speaker: speaker.parse().ok(),
            });
            at += ms(500);
        }
        ReadText {
            words,
            ..ReadText::default()
        }
    }

    /// `count` sentences of `words` words each, `pause` ms after each.
    fn talk(count: usize, words: usize, pause: u64) -> ReadText {
        let sentence = format!("{}end. -{pause} ", "word ".repeat(words - 1));
        text(&sentence.repeat(count))
    }

    fn said(text: &ReadText) -> Vec<String> {
        text.sentences()
            .iter()
            .map(|sentence| {
                text.words[sentence.words.clone()]
                    .iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// Whether `at` falls inside a word.
    fn cuts_a_word(text: &ReadText, at: Duration) -> bool {
        text.words
            .iter()
            .any(|word| at > word.start && at < word.end)
    }

    fn answer(first: i64, last: i64) -> HighlightAnswer {
        HighlightAnswer {
            first,
            last,
            title: format!("From {first}"),
            opening: "Watch this".into(),
            strongest: first,
            strong: Vec::new(),
            reason: "It lands.".into(),
            kind: HighlightKind::Story,
        }
    }

    fn proposal(start: u64, end: u64, title: &str) -> ProposedHighlight {
        ProposedHighlight {
            stretch: SourceRange {
                start: secs(start),
                end: secs(end),
            },
            title: title.into(),
            opening: String::new(),
            strongest: None,
            strong: Vec::new(),
            reason: String::new(),
            kind: HighlightKind::Tip,
        }
    }

    #[test]
    fn a_sentence_ends_at_a_full_stop_another_voice_or_a_long_silence() {
        assert_eq!(
            said(&text("1:So here. 1:We go 2:Right 1:and on -3000 1:Again.")),
            ["So here.", "We go", "Right", "and on", "Again."]
        );
        // A word nobody was told apart for stays with who speaks.
        assert_eq!(said(&text("1:We go on.")), ["We go on."]);
        assert_eq!(said(&text("")), Vec::<String>::new());
    }

    #[test]
    fn talk_with_no_punctuation_is_cut_at_a_breath() {
        let long = format!("{}-500 {}", "word ".repeat(30), "word ".repeat(70));
        let lengths: Vec<usize> = text(&long)
            .sentences()
            .iter()
            .map(|sentence| sentence.words.len())
            .collect();
        assert_eq!(lengths, [30, 40, 30]);
    }

    #[test]
    fn a_highlight_takes_some_of_the_silence_around_its_words_and_no_word() {
        let text = text("One. -1000 Two three. -200 Four.");
        // 1.1 s of silence before, 300 ms after.
        assert_eq!(
            stretch_of_words(&text, 1, 2, WHOLE),
            Some(range(2350, 3550))
        );
        // The last word of the file: up to the end of the file at most.
        assert_eq!(
            stretch_of_words(&text, 3, 3, range(0, 4200)),
            Some(range(3550, 4150))
        );
        assert_eq!(stretch_of_words(&text, 2, 1, WHOLE), None);
        assert_eq!(stretch_of_words(&text, 0, 4, WHOLE), None);
        // Words with no silence between them are cut between them.
        let mut tight = text.clone();
        tight.words[1].start = tight.words[0].end;
        assert_eq!(
            stretch_of_words(&tight, 1, 2, WHOLE).unwrap().start,
            tight.words[0].end
        );
    }

    #[test]
    fn an_end_gives_way_where_people_talk_over_each_other() {
        let mut text = text("1:So 1:it 2:Yes. 1:was 1:good. 2:Sure 1:And");
        // "Yes." is said over "was", and "Sure" over the end of "good.".
        text.words[2].end = text.words[3].start + ms(200);
        text.words[5].start = text.words[4].end - ms(200);
        let stretch = stretch_of_words(&text, 3, 4, WHOLE).unwrap();
        assert!(stretch.start <= text.words[2].start);
        assert!(stretch.end >= text.words[5].end);
        assert!(!cuts_a_word(&text, stretch.start) && !cuts_a_word(&text, stretch.end));
        // Times that only touch, as a provider rounds them, do not.
        let mut close = self::text("1:So 1:it 1:was. 1:Good 1:then.");
        close.words[2].end = close.words[3].start + ms(40);
        let stretch = stretch_of_words(&close, 3, 4, WHOLE).unwrap();
        assert_eq!(stretch.start, close.words[3].start);
    }

    #[test]
    fn talk_over_each_other_with_no_clear_end_near_is_refused() {
        // Two voices at once for a minute: every word is under another.
        let both = ReadText {
            words: (0..300)
                .map(|index| ReadWord {
                    text: if index % 60 > 57 { "so." } else { "word" }.into(),
                    start: ms(1000 + index * 200),
                    end: ms(1390 + index * 200),
                    speaker: Some(1 + (index % 2) as u32),
                })
                .collect(),
            ..ReadText::default()
        };
        let all = both.sentences();
        let length = HighlightLength::between(secs(10), secs(60)).unwrap();
        assert_eq!(
            check_proposal(
                &both,
                &both,
                &all,
                &(0..all.len()),
                length,
                WHOLE,
                &answer(20, 120)
            ),
            Err(ProposalRefusal::CutsAWord)
        );
    }

    #[test]
    fn words_out_of_the_range_are_cut_no_more_than_those_in_it() {
        let whole = text("One. Two. Three. Four. Five.");
        // Words 2 to 4 of the file.
        let room = room_for_words(&whole, range(1500, 3000), secs(60));
        assert_eq!(room, range(1400, 3000));
        let mut shown = whole.clone();
        shown.words = whole.words[1..4].to_vec();
        assert_eq!(
            stretch_of_words(&shown, 0, 2, room),
            stretch_of_words(&whole, 1, 3, WHOLE)
        );
        assert_eq!(
            room_for_words(&whole, range(0, 60_000), secs(60)),
            range(0, 60_000)
        );
        assert_eq!(room_for_words(&text(""), WHOLE, secs(60)), range(0, 60_000));
    }

    #[test]
    fn an_end_moves_on_from_where_it_is_kept_between_words_an_odd_silence_apart() {
        let text = text(&"One -1 two -3 three. -5 ".repeat(20));
        for end in [HighlightEnd::Start, HighlightEnd::End] {
            for step in [EndStep::Small, EndStep::Large] {
                let mut stretch = stretch_of_words(&text, 12, 44, WHOLE).unwrap();
                for _ in 0..4 {
                    let asked = EndMove {
                        end,
                        step,
                        later: true,
                    };
                    let moved = moved_end(&text, stretch, asked, WHOLE).unwrap();
                    let gone = (moved.start - stretch.start) + (moved.end - stretch.end);
                    assert!(gone > ms(300), "{end:?} {step:?} {gone:?}");
                    assert_eq!(moved.start.subsec_nanos() % 1_000_000, 0);
                    assert_eq!(moved.end.subsec_nanos() % 1_000_000, 0);
                    stretch = moved;
                }
            }
        }
    }

    #[test]
    fn a_long_source_is_asked_about_an_hour_at_a_time_with_three_minutes_twice() {
        // A sentence of 10 s every 20 s, for two hours and a half.
        let sentences: Vec<ReadSentence> = (0..450)
            .map(|index| ReadSentence {
                words: index..index + 1,
                start: secs(index as u64 * 20),
                end: secs(index as u64 * 20 + 10),
                speaker: None,
            })
            .collect();
        let mut from = Some(Duration::ZERO);
        let mut windows = Vec::new();
        while let Some(at) = from {
            let (window, next) = finding_window(&sentences, at).unwrap();
            let length = sentences[window.end - 1].end - sentences[window.start].start;
            assert!(length <= FINDING_WINDOW, "{length:?}");
            windows.push((
                sentences[window.start].start.as_secs() / 60,
                sentences[window.end - 1].end.as_secs() / 60,
            ));
            from = next;
        }
        assert_eq!(windows, [(0, 59), (57, 116), (114, 149)]);
        assert_eq!(finding_window(&sentences, secs(9000)), None);
        // An hour or less is asked about once.
        assert_eq!(
            finding_window(&sentences[..180], Duration::ZERO),
            Some((0..180, None))
        );
    }

    #[test]
    fn how_many_follow_the_talk_unless_asked() {
        assert_eq!(highlights_wanted(None, secs(120)), 3);
        assert_eq!(highlights_wanted(None, secs(3600)), 10);
        assert_eq!(highlights_wanted(None, secs(4 * 3600)), 30);
        assert_eq!(highlights_wanted(Some(7), secs(120)), 7);
        assert_eq!(highlights_wanted(Some(0), secs(120)), 1);
        assert_eq!(highlights_wanted(Some(90), secs(120)), 30);
    }

    #[test]
    fn a_length_is_between_ten_seconds_and_ten_minutes() {
        assert_eq!(HighlightLength::default().shortest(), secs(30));
        assert_eq!(HighlightLength::default().longest(), secs(60));
        assert!(HighlightLength::between(secs(10), secs(600)).is_ok());
        for (shortest, longest, refusal) in [
            (9, 60, LengthRefusal::TooShort),
            (10, 601, LengthRefusal::TooLong),
            (60, 60, LengthRefusal::Backwards),
            (90, 60, LengthRefusal::Backwards),
        ] {
            assert_eq!(
                HighlightLength::between(secs(shortest), secs(longest)),
                Err(refusal)
            );
        }
    }

    #[test]
    fn a_proposal_names_sentences_it_was_given_and_has_the_length_asked() {
        // Twenty sentences of 5 s, half a second between them.
        let text = talk(20, 10, 400);
        let all = text.sentences();
        assert_eq!(all.len(), 20);
        let length = HighlightLength::OFFERED[0];
        let check = |answer: &HighlightAnswer| {
            check_proposal(&text, &text, &all, &(5..20), length, WHOLE, answer)
        };
        let good = check(&answer(7, 10)).unwrap();
        assert_eq!(good.title, "From 7");
        assert!(length.holds(good.stretch.length()));
        assert!(!cuts_a_word(&text, good.stretch.start));
        assert!(!cuts_a_word(&text, good.stretch.end));
        assert!(good.stretch.start <= all[6].start && good.stretch.end >= all[9].end);
        assert_eq!(good.strongest.map(|said| said.start), Some(all[6].start));

        // Sentences 1 to 5 were not in this request, and there is no 21.
        for (first, last) in [(3, 7), (19, 21), (0, 3), (-4, 8), (10, 7), (i64::MAX, 8)] {
            assert_eq!(
                check(&answer(first, last)),
                Err(ProposalRefusal::NoSuchSentence),
                "{first} to {last}"
            );
        }
        // 11 s and 38 s.
        assert_eq!(check(&answer(7, 8)), Err(ProposalRefusal::Length));
        assert_eq!(check(&answer(7, 13)), Err(ProposalRefusal::Length));
        let untitled = HighlightAnswer {
            title: " \n".into(),
            ..answer(7, 10)
        };
        assert_eq!(check(&untitled), Err(ProposalRefusal::NoTitle));
        // A strongest sentence outside it is left out alone.
        let stray = HighlightAnswer {
            strongest: 15,
            ..answer(7, 10)
        };
        assert_eq!(check(&stray).unwrap().strongest, None);
        // Texts come back in one line, no longer than they may be.
        let long = HighlightAnswer {
            title: "a\nb ".repeat(100),
            opening: "c ".repeat(100),
            reason: "d ".repeat(300),
            ..answer(7, 10)
        };
        let long = check(&long).unwrap();
        assert!(long.title.starts_with("a b a b") && long.title.chars().count() <= 100);
        assert!(long.opening.chars().count() <= MAX_OPENING_LINE);
        assert!(long.reason.chars().count() <= MAX_HIGHLIGHT_REASON);
    }

    #[test]
    fn a_proposal_that_repeats_a_better_one_is_dropped() {
        let titles = |chosen: Vec<ProposedHighlight>| {
            chosen
                .into_iter()
                .map(|proposal| proposal.title)
                .collect::<Vec<_>>()
        };
        let answers = vec![
            vec![
                proposal(100, 140, "first"),
                // 25 of its 40 s are the first's.
                proposal(115, 155, "again"),
                // 10 of its 40 s are.
                proposal(130, 170, "beside"),
                // Holds the whole of the first.
                proposal(90, 200, "around"),
            ],
            vec![proposal(20, 60, "other"), proposal(300, 340, "late")],
        ];
        assert_eq!(
            titles(choose_proposals(answers.clone(), &[], 30)),
            ["other", "first", "beside", "late"]
        );
        // What the user kept, marked or discarded is not proposed again.
        let taken = [range(18_000, 58_000)];
        assert_eq!(
            titles(choose_proposals(answers.clone(), &taken, 30)),
            ["first", "beside", "late"]
        );
        // The best of each request come first when there are too many.
        assert_eq!(
            titles(choose_proposals(answers, &[], 2)),
            ["other", "first"]
        );
    }

    #[test]
    fn half_shared_is_not_a_repeat() {
        assert!(!same_highlight(range(0, 10), range(5, 15)));
        assert!(same_highlight(range(0, 10), range(4, 14)));
        assert!(!same_highlight(range(0, 10), range(20, 30)));
    }

    fn step(end: HighlightEnd, step: EndStep, later: bool) -> EndMove {
        EndMove { end, step, later }
    }

    #[test]
    fn an_end_moves_by_a_word_or_a_sentence() {
        use EndStep::{Large, Small};
        use HighlightEnd::{End, Start};
        // Ten sentences of 5 s and 500 ms of silence.
        let text = talk(10, 10, 400);
        let all = text.sentences();
        let at = |first: usize, last: usize| stretch_of_words(&text, first, last, WHOLE).unwrap();
        let sentence =
            |first: usize, last: usize| at(all[first].words.start, all[last].words.end - 1);
        let now = sentence(3, 5);
        assert!(moves_by_words(&text, now));
        let moved = |asked| moved_end(&text, now, asked, WHOLE);
        assert_eq!(moved(step(Start, Small, true)), Some(at(31, 59)));
        assert_eq!(moved(step(Start, Small, false)), Some(at(29, 59)));
        assert_eq!(moved(step(End, Small, true)), Some(at(30, 60)));
        assert_eq!(moved(step(End, Small, false)), Some(at(30, 58)));
        assert_eq!(moved(step(Start, Large, true)), Some(sentence(4, 5)));
        assert_eq!(moved(step(Start, Large, false)), Some(sentence(2, 5)));
        assert_eq!(moved(step(End, Large, true)), Some(sentence(3, 6)));
        assert_eq!(moved(step(End, Large, false)), Some(sentence(3, 4)));
        // There and back is where it was.
        let there = moved(step(End, Small, true)).unwrap();
        assert_eq!(
            moved_end(&text, there, step(End, Small, false), WHOLE),
            Some(now)
        );
        // Never under ten seconds, and never past what is said.
        let short = sentence(3, 4);
        assert_eq!(
            moved_end(&text, short, step(End, Large, false), WHOLE),
            None
        );
        let last = sentence(7, 9);
        assert_eq!(moved_end(&text, last, step(End, Small, true), WHOLE), None);
        let first = sentence(0, 2);
        assert_eq!(
            moved_end(&text, first, step(Start, Large, false), WHOLE),
            None
        );
    }

    #[test]
    fn a_marked_end_inside_a_word_moves_out_of_it() {
        let text = talk(10, 10, 400);
        // The user marked in the middle of the eleventh word.
        let start = text.words[10].start + ms(200);
        let now = SourceRange {
            start,
            end: stretch_of_words(&text, 10, 39, WHOLE).unwrap().end,
        };
        let to = |later| {
            moved_end(
                &text,
                now,
                step(HighlightEnd::Start, EndStep::Small, later),
                WHOLE,
            )
            .unwrap()
            .start
        };
        assert_eq!(
            to(false),
            stretch_of_words(&text, 10, 39, WHOLE).unwrap().start
        );
        assert_eq!(
            to(true),
            stretch_of_words(&text, 11, 39, WHOLE).unwrap().start
        );
    }

    #[test]
    fn with_nothing_read_the_ends_move_by_time() {
        let nothing = ReadText::default();
        let within = range(0, 62_000);
        let now = range(300, 60_000);
        assert!(!moves_by_words(&nothing, now));
        let moved = |end, by, later| moved_end(&nothing, now, step(end, by, later), within);
        assert_eq!(
            moved(HighlightEnd::Start, EndStep::Large, true),
            Some(range(5300, 60_000))
        );
        assert_eq!(
            moved(HighlightEnd::Start, EndStep::Small, false),
            Some(range(0, 60_000))
        );
        assert_eq!(
            moved(HighlightEnd::End, EndStep::Large, true),
            Some(range(300, 62_000))
        );
        assert_eq!(
            moved_end(
                &nothing,
                range(0, 62_000),
                step(HighlightEnd::End, EndStep::Small, true),
                within
            ),
            None
        );
    }

    fn reason(score: u8) -> Reason {
        Reason {
            score: Score::new(score),
            confidence: Confidence::new(f64::from(score) / 100.0),
        }
    }

    fn ranking(stands: u8, hook: u8, payoff: u8, fit: Option<u8>) -> HighlightRanking {
        HighlightRanking {
            stands_alone: reason(stands),
            hook: reason(hook),
            payoff: reason(payoff),
            fit: fit.map(reason),
            model: "engine".into(),
            ranked_at: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn the_score_is_the_weighted_mean_of_the_reasons_there_are() {
        let score = |ranking: HighlightRanking| ranking.score().value();
        assert_eq!(score(ranking(100, 100, 100, Some(100))), 100);
        assert_eq!(score(ranking(0, 0, 0, Some(0))), 0);
        assert_eq!(score(ranking(80, 60, 40, Some(20))), 56);
        // With no channel the other three share the whole of it.
        assert_eq!(score(ranking(100, 100, 100, None)), 100);
        assert_eq!(score(ranking(80, 60, 40, None)), 62);
        assert_eq!(
            ranking(80, 60, 40, Some(20)).confidence(),
            Confidence::new(0.2)
        );
        assert_eq!(ranking(80, 60, 40, None).confidence(), Confidence::new(0.4));
    }

    fn found(start: u64, end: u64, title: &str) -> Highlight {
        Highlight::suggested(
            SourceVideoId::new(),
            proposal(start, end, title),
            (JobId::new(), FoundIn::Speech),
            SystemTime::UNIX_EPOCH,
        )
    }

    #[test]
    fn the_best_score_comes_first_and_the_unscored_follow_the_source() {
        let mut highlights = vec![
            found(300, 340, "late"),
            found(10, 50, "early"),
            Highlight {
                ranking: Some(ranking(50, 50, 50, None)),
                ..found(100, 140, "fair")
            },
            Highlight {
                ranking: Some(ranking(90, 90, 90, None)),
                ..found(200, 240, "best")
            },
        ];
        order_highlights(&mut highlights);
        let titles: Vec<&str> = highlights.iter().map(|h| h.title.as_str()).collect();
        assert_eq!(titles, ["best", "fair", "early", "late"]);
    }

    #[test]
    fn what_the_user_touched_stays() {
        let fresh = found(10, 50, "A title");
        assert!(!fresh.stays());
        let mut reworded = fresh.clone();
        assert!(!reworded.reword(" A  title ", ""));
        assert!(!reworded.stays());
        assert!(!reworded.reword("  ", ""), "a highlight always has a title");
        assert!(reworded.reword("Another", "Look"));
        assert!(reworded.stays());
        let mut recut = fresh.clone();
        recut.recut(recut.stretch);
        assert!(!recut.stays());
        recut.recut(range(0, 20_000));
        assert!(recut.stays());
        let discarded = Highlight {
            state: HighlightState::Discarded,
            ..fresh
        };
        assert!(discarded.stays());
        let marked = Highlight::marked(
            SourceVideoId::new(),
            range(0, 20_000),
            "Mine",
            SystemTime::UNIX_EPOCH,
        );
        assert_eq!(marked.state, HighlightState::Kept);
        assert!(marked.stays());
    }

    #[test]
    fn the_strongest_sentence_counts_while_the_stretch_holds_it() {
        let mut highlight = Highlight {
            strongest: Some(range(20_000, 25_000)),
            ..found(10, 50, "One")
        };
        assert!(highlight.strongest().is_some());
        highlight.recut(range(22_000, 50_000));
        assert_eq!(highlight.strongest(), None);
    }

    #[test]
    fn codes_read_back() {
        for kind in HighlightKind::ALL {
            assert_eq!(HighlightKind::from_code(kind.code()), Some(kind));
        }
        for origin in HighlightOrigin::ALL {
            assert_eq!(HighlightOrigin::from_code(origin.code()), Some(origin));
        }
        for state in HighlightState::ALL {
            assert_eq!(HighlightState::from_code(state.code()), Some(state));
        }
    }

    fn moment(start: f64, end: f64) -> MomentAnswer {
        MomentAnswer {
            start,
            end,
            title: " The  catch ".into(),
            opening: "Watch his left hand".into(),
            reason: "He drops it and catches it behind his back".into(),
            kind: HighlightKind::Action,
        }
    }

    #[test]
    fn a_moment_is_timed_from_the_part_watched_and_checked() {
        let window = range(3_600_000, 7_200_000);
        let length = HighlightLength::OFFERED[0];
        let check = |start, end| {
            check_moment(&ReadText::default(), window, length, &moment(start, end))
                .map(|found| found.stretch)
        };
        let found =
            check_moment(&ReadText::default(), window, length, &moment(60.0, 80.0)).unwrap();
        assert_eq!(found.stretch, range(3_660_000, 3_680_000));
        assert_eq!(found.title, "The catch");
        assert_eq!(found.strongest, None);
        // A second past the end is the end; more is a time that is not
        // there, and so is one before the start, or no time at all.
        assert_eq!(check(3580.0, 3600.8), Ok(range(7_180_000, 7_200_000)));
        for (start, end) in [
            (3590.0, 3612.0),
            (-3.0, 20.0),
            (40.0, 20.0),
            (f64::NAN, 20.0),
            (0.0, f64::INFINITY),
        ] {
            assert_eq!(check(start, end), Err(ProposalRefusal::NoSuchTime));
        }
        assert_eq!(check(0.0, 14.0), Err(ProposalRefusal::Length));
        assert_eq!(check(0.0, 31.0), Err(ProposalRefusal::Length));
        let untitled = MomentAnswer {
            title: " ".into(),
            ..moment(0.0, 20.0)
        };
        assert_eq!(
            check_moment(&ReadText::default(), window, length, &untitled),
            Err(ProposalRefusal::NoTitle)
        );
    }

    #[test]
    fn a_moment_leaves_no_word_cut_in_half() {
        // Said from 1.0 s on, 400 ms a word.
        let whole = text("One two three. -15000 Four five six.");
        let words = &whole.words;
        // Both ends inside a word: "two" and "five".
        let inside = |word: usize| (words[word].start + ms(150)).as_secs_f64();
        let found = check_moment(
            &whole,
            range(0, 60_000),
            HighlightLength::OFFERED[0],
            &moment(inside(1), inside(4)),
        )
        .unwrap();
        assert!(found.stretch.start <= words[1].start);
        assert!(found.stretch.end >= words[4].end);
        assert!(!super::cuts_a_word(&whole, found.stretch));
    }

    #[test]
    fn a_long_video_is_watched_in_parts_that_share_some_minutes() {
        let hour = 3_600_000;
        assert_eq!(watching_windows(range(0, hour)), [range(0, hour)]);
        assert_eq!(
            watching_windows(range(60_000, 7_000_000)),
            [
                range(60_000, 60_000 + hour),
                range(60_000 + hour - 180_000, 7_000_000)
            ]
        );
        assert!(watching_windows(range(5, 5)).is_empty());
    }

    #[test]
    fn a_stretch_of_the_link_is_found_in_a_file_that_starts_elsewhere() {
        let length = secs(600);
        let said = range(30_000, 60_000);
        assert_eq!(moved_to_file(said, 0, length), Some(said));
        // The file starts 12.5 s after the link: everything is earlier.
        assert_eq!(
            moved_to_file(said, 12_500, length),
            Some(range(17_500, 47_500))
        );
        // It has something before what the link shows.
        assert_eq!(
            moved_to_file(said, -5_000, length),
            Some(range(35_000, 65_000))
        );
        // Cut at the file's start and end, while enough is left.
        assert_eq!(moved_to_file(said, 45_000, length), Some(range(0, 15_000)));
        assert_eq!(moved_to_file(said, 55_000, length), None);
        assert_eq!(moved_to_file(said, 90_000, length), None);
        assert_eq!(
            moved_to_file(said, 0, secs(45)),
            Some(range(30_000, 45_000))
        );
        assert_eq!(moved_to_file(said, 0, secs(20)), None);
    }
}
