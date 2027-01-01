//! What a highlight's cut adds to its text and takes out of its rhythm
//! (#713, `docs/spec/highlights.md`, *Text and rhythm*): the opening line, a
//! progress bar, the channel's mark, an end card, covered words, shorter
//! pauses, no fillers, the strongest line first.
//!
//! They are settings of the cut ([`Touches`]), changed by one edit
//! ([`Timeline::retouch`]) that undoes whole. What the rhythm takes out is
//! nowhere written down: it is worked out from the words of the piece, and
//! the cut's clips are split around it like any split of the user's. So a
//! setting switched off finds again the very stretches it left out, where
//! the user has not cut otherwise since, and gives them back.
//!
//! What is drawn or covered is read off the settings wherever the cut is
//! played: nothing in the user's captions is overwritten.
//!
//! A narrated video's cut has one of them, the opening line (#863):
//! [`Touches::of_scenes`].

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::caption::shared_time;
use crate::highlight::MAX_OPENING_LINE;
use crate::sentence_end::ends_sentence;
use crate::source_video::one_line;
use crate::timeline::CutPiece;
use crate::word_list::{filler_form, fillers, masked_words};
use crate::{
    AudioItem, CaptionSpan, ChannelId, ContentLanguage, ReadText, ReadWord, RepositoryError,
    SourceRange, Timeline, TranslationShown, VideoItem, frame_at, frame_time, mask_text,
    min_length, nearest_frame, spoken_words,
};

/// How long the opening line shows when it does not stay.
pub const OPENING_LINE_START: Duration = Duration::from_secs(3);
/// How long the end card shows, after the last clip.
pub const END_CARD_TIME: Duration = Duration::from_secs(3);

/// A silence longer than this is a long pause…
const LONG_PAUSE: Duration = Duration::from_millis(700);
/// …left with this much on each side of it, 0.25 s in all.
const PAUSE_SIDE: Duration = Duration::from_millis(125);
/// Two fillers closer than this go with what is between them.
const FILLERS_TOGETHER: Duration = Duration::from_millis(200);
/// The strongest line opens the cut only when it is said this far into it.
const OPENS_FROM: Duration = Duration::from_secs(3);
/// What the strongest line keeps of the silence around it, at most.
const LINE_LEAD: Duration = Duration::from_millis(100);
const LINE_TAIL: Duration = Duration::from_millis(250);
/// Two strong lines this close to each other are one for the window.
const CLOSER_TOGETHER: Duration = Duration::from_millis(800);
/// How far a cover reaches past its word, at most: where a word starts and
/// ends is heard to within some tens of milliseconds.
const COVER_BEFORE: Duration = Duration::from_millis(50);
const COVER_AFTER: Duration = Duration::from_millis(80);
/// How long the voice takes to go and come back around a cover.
const COVER_FADE: Duration = Duration::from_millis(5);
/// A clip shorter than this many frames is not worth keeping between two
/// stretches left out.
const SHORTEST_KEPT: u64 = 3;

/// How long a highlight shows its opening line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OpeningLine {
    #[default]
    Off,
    /// Its first [`OPENING_LINE_START`].
    Start,
    Throughout,
}

impl OpeningLine {
    pub const ALL: [OpeningLine; 3] = [
        OpeningLine::Off,
        OpeningLine::Start,
        OpeningLine::Throughout,
    ];

    pub fn code(self) -> &'static str {
        match self {
            OpeningLine::Off => "off",
            OpeningLine::Start => "start",
            OpeningLine::Throughout => "throughout",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|choice| choice.code() == code)
            .unwrap_or_default()
    }
}

/// Which touches highlights are made with. All of them are off unless
/// chosen; `HighlightOptions::first` says what a first making has on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TouchChoice {
    pub opening: OpeningLine,
    pub progress_bar: bool,
    pub mark: bool,
    pub end_card: bool,
    pub masks: bool,
    pub pauses: bool,
    pub fillers: bool,
    pub strongest: bool,
    /// Shots of two people, or with a camera over a screen, in two windows
    /// (#717).
    pub two_windows: bool,
    /// Closer while a strong line is said (#717).
    pub closer: bool,
}

/// The touches of one cut, with what they need: the text, the picture and
/// the lists as they were when each was switched on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touches {
    pub opening: OpeningLine,
    /// The opening line's words.
    pub line: String,
    pub progress_bar: bool,
    /// The channel's mark, a file of the video's folder; `None` for none.
    pub mark: Option<String>,
    pub end_card: bool,
    /// The words covered; none when that is off.
    pub masked: Option<Vec<String>>,
    pub pauses: bool,
    /// The fillers left out; none when that is off.
    pub fillers: Option<Vec<String>>,
    /// What the video is spoken in: which fillers go wherever they are.
    pub language: ContentLanguage,
    /// Whether the cut opens on its strongest line. Read off its clips.
    pub strongest: bool,
    /// Whether shots show in the two windows Bardo proposes for them.
    pub two_windows: bool,
    /// Whether the window is closer while strong lines are said.
    pub closer: bool,
    /// Which lines those are, in the piece's time, in order and apart, once
    /// the user changed them; the piece's own until then.
    pub closer_lines: Option<Vec<SourceRange>>,
}

/// [`Touches`] as stored. What is missing reads as off.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct StoredTouches {
    #[serde(skip_serializing_if = "Option::is_none")]
    opening: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    line: String,
    progress_bar: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    mark: Option<String>,
    end_card: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    masked: Option<Vec<String>>,
    pauses: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    fillers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    strongest: bool,
    #[serde(skip_serializing_if = "is_off")]
    two_windows: bool,
    #[serde(skip_serializing_if = "is_off")]
    closer: bool,
    /// `[[start_ns, end_ns], …]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    closer_lines: Option<Vec<(u64, u64)>>,
}

fn is_off(on: &bool) -> bool {
    !on
}

impl Touches {
    pub fn to_json(&self) -> String {
        let stored = StoredTouches {
            opening: Some(self.opening.code().to_owned()),
            line: self.line.clone(),
            progress_bar: self.progress_bar,
            mark: self.mark.clone(),
            end_card: self.end_card,
            masked: self.masked.clone(),
            pauses: self.pauses,
            fillers: self.fillers.clone(),
            language: Some(self.language.code().to_owned()),
            strongest: self.strongest,
            two_windows: self.two_windows,
            closer: self.closer,
            closer_lines: self.closer_lines.as_ref().map(|lines| {
                lines
                    .iter()
                    .map(|line| (line.start.as_nanos() as u64, line.end.as_nanos() as u64))
                    .collect()
            }),
        };
        serde_json::to_string(&stored).expect("touches become JSON")
    }

    /// The touches stored as `json`; none for what cannot be read.
    pub fn from_json(json: &str) -> Self {
        let stored: StoredTouches = serde_json::from_str(json).unwrap_or_default();
        Self {
            opening: stored
                .opening
                .as_deref()
                .map(OpeningLine::from_code_or_default)
                .unwrap_or_default(),
            line: stored.line,
            progress_bar: stored.progress_bar,
            mark: stored.mark,
            end_card: stored.end_card,
            masked: stored.masked,
            pauses: stored.pauses,
            fillers: stored.fillers,
            language: stored
                .language
                .and_then(|code| code.parse().ok())
                .unwrap_or_default(),
            strongest: stored.strongest,
            two_windows: stored.two_windows,
            closer: stored.closer,
            closer_lines: stored.closer_lines.map(|lines| {
                let time = Duration::from_nanos;
                lines
                    .into_iter()
                    .filter(|(start, end)| start < end)
                    .map(|(start, end)| SourceRange {
                        start: time(start),
                        end: time(end),
                    })
                    .collect()
            }),
        }
    }

    /// Which of them are on.
    pub fn choice(&self) -> TouchChoice {
        TouchChoice {
            opening: self.opening,
            progress_bar: self.progress_bar,
            mark: self.mark.is_some(),
            end_card: self.end_card,
            masks: self.masked.is_some(),
            pauses: self.pauses,
            fillers: self.fillers.is_some(),
            strongest: self.strongest,
            two_windows: self.two_windows,
            closer: self.closer,
        }
    }

    /// The touches a new narrated Short starts with (#863): the first line of
    /// its idea over the first seconds, or nothing when it has none.
    pub fn opening_with(first_line: &str) -> Touches {
        let line = opening_text(first_line);
        Touches {
            opening: if line.is_empty() {
                OpeningLine::Off
            } else {
                OpeningLine::Start
            },
            line,
            ..Touches::default()
        }
    }

    /// What of them a cut of scenes has (#863): the opening line, and the
    /// words covered in it. The rest is a highlight's.
    pub fn of_scenes(self) -> Touches {
        Touches {
            opening: self.opening,
            line: self.line,
            masked: self.masked,
            ..Touches::default()
        }
    }

    /// `text` with the masked words covered.
    pub fn masked_text(&self, text: &str) -> String {
        mask_text(text, self.masked.as_deref().unwrap_or_default())
    }

    /// Whether the two leave the same out.
    fn same_rhythm(&self, other: &Touches) -> bool {
        self.pauses == other.pauses
            && self.fillers == other.fillers
            && (self.fillers.is_none() || self.language == other.language)
    }
}

/// `line` as the opening line of a narrated video (#863), on one line and
/// within [`MAX_OPENING_LINE`], where it stays clear of the captions: the
/// sentences of it that fit, or as many of its words, with an ellipsis.
pub fn opening_text(line: &str) -> String {
    let Some(line) = one_line(line, usize::MAX) else {
        return String::new();
    };
    if line.chars().count() <= MAX_OPENING_LINE {
        return line;
    }
    let mut whole: Option<usize> = None;
    let mut words: Option<usize> = None;
    for (length, (at, char)) in line.char_indices().enumerate() {
        if char == ' ' {
            let kept = &line[..at];
            // A word or two alone say too little of the line.
            let fits = (MAX_OPENING_LINE / 3..=MAX_OPENING_LINE).contains(&length);
            if fits && ends_a_sentence(kept, &line[at..]) {
                whole = Some(at);
            }
            if length < MAX_OPENING_LINE {
                words = Some(at);
            }
        }
    }
    match (whole, words) {
        (Some(end), _) => line[..end].to_owned(),
        (None, Some(end)) => format!("{}…", line[..end].trim_end_matches([',', ';', ':', ' '])),
        // One word longer than the line.
        (None, None) => {
            let kept: String = line.chars().take(MAX_OPENING_LINE - 1).collect();
            format!("{kept}…")
        }
    }
}

/// Whether the last word of `text` ends a sentence, with `rest` after it.
fn ends_a_sentence(text: &str, rest: &str) -> bool {
    let mut words = text.split_whitespace().rev();
    let word = words.next().unwrap_or_default();
    ends_sentence(words.next(), word, rest.split_whitespace().next())
}

/// The words of `text` as they sound: no marks, no capitals.
fn plain_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect()
}

/// Persistence port for the small picture each channel puts in a corner of
/// its highlights.
pub trait ChannelMarkRepository: Send + Sync {
    /// The channel's mark, a PNG, if it has one.
    fn channel_mark(&self, channel: ChannelId) -> Result<Option<Vec<u8>>, RepositoryError>;

    fn save_channel_mark(
        &self,
        channel: ChannelId,
        picture: Option<&[u8]>,
    ) -> Result<(), RepositoryError>;
}

impl<T: ChannelMarkRepository + ?Sized> ChannelMarkRepository for Arc<T> {
    fn channel_mark(&self, channel: ChannelId) -> Result<Option<Vec<u8>>, RepositoryError> {
        (**self).channel_mark(channel)
    }

    fn save_channel_mark(
        &self,
        channel: ChannelId,
        picture: Option<&[u8]>,
    ) -> Result<(), RepositoryError> {
        (**self).save_channel_mark(channel, picture)
    }
}

/// The tracks a change of the touches moves, as they were before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutTracks {
    pub(crate) video: Vec<VideoItem>,
    pub(crate) music: Vec<AudioItem>,
    pub(crate) sfx: Vec<AudioItem>,
}

/// A caption as it is drawn: without the fillers the cut left out, the
/// masked words covered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownCaption {
    pub text: String,
    /// When each of its words starts to light up on the timeline.
    pub starts: Vec<Duration>,
    /// The other language under it (#718).
    pub under: Option<String>,
}

/// `time` later, in whole frames, than `from`; none before it.
fn frames_after(from: Duration, time: Duration) -> u64 {
    nearest_frame(time.saturating_sub(from))
}

/// How long a clip of a piece `length` long that starts at `start` is to
/// end near `end`: whole frames, within the piece.
fn clip_length(start: Duration, end: Duration, length: Duration) -> Duration {
    let room = frame_at(length.saturating_sub(start));
    frame_time(frames_after(start, end).min(room))
}

/// Two moments the cut takes for one: a clip a few frames long may have
/// gone with what was left out beside it.
fn same_moment(one: Duration, other: Duration) -> bool {
    one.abs_diff(other) <= frame_time(SHORTEST_KEPT + 1)
}

impl CutPiece {
    /// The stretches of the piece `touches` leaves out, in order and apart.
    fn left_out(&self, touches: &Touches) -> Vec<SourceRange> {
        let filler = match &touches.fillers {
            Some(list) => fillers(&self.words, list, touches.language),
            None if touches.pauses => vec![false; self.words.len()],
            None => return Vec::new(),
        };
        // What is heard and stays: words, and laughter and the like, which
        // a pause may hold.
        let mut heard: Vec<(Duration, Duration)> = self
            .words
            .iter()
            .zip(&filler)
            .filter(|(_, filler)| !**filler)
            .map(|(word, _)| (word.start, word.end))
            .chain(self.sounds.iter().map(|sound| (sound.start, sound.end)))
            .collect();
        heard.sort();
        let gone: Vec<(Duration, Duration)> = self
            .words
            .iter()
            .zip(&filler)
            .filter(|(_, filler)| **filler)
            .map(|(word, _)| (word.start, word.end))
            .collect();
        let mut gaps = Vec::new();
        let mut end = Duration::ZERO;
        let mut said_before = false;
        for &(from, to) in &heard {
            if from > end {
                gaps.push((end, from, said_before));
            }
            end = end.max(to);
            said_before = true;
        }
        if self.length > end {
            gaps.push((end, self.length, false));
        }
        let mut out: Vec<SourceRange> = Vec::new();
        for (from, to, between) in gaps {
            let inside = || {
                gone.iter()
                    .filter(move |&&(start, end)| start < to && end > from)
                    .map(move |&(start, end)| (start.max(from), end.min(to)))
            };
            let (near, far) = (from + PAUSE_SIDE, to.saturating_sub(PAUSE_SIDE));
            match (inside().next(), touches.pauses) {
                (None, true) if between && to - from > LONG_PAUSE => out.push(SourceRange {
                    start: near,
                    end: far,
                }),
                (None, _) => {}
                // A filler goes with the silence around it, short of
                // PAUSE_SIDE on each side.
                (Some((first, _)), true) => {
                    let last = inside().map(|(_, end)| end).max().unwrap_or(first);
                    out.push(SourceRange {
                        start: near.min(first),
                        end: far.max(last),
                    });
                }
                (Some(_), false) => {
                    let mut last: Option<SourceRange> = None;
                    for (start, end) in inside() {
                        match &mut last {
                            Some(last) if start <= last.end + FILLERS_TOGETHER => {
                                last.end = last.end.max(end);
                            }
                            _ => out.extend(last.replace(SourceRange { start, end })),
                        }
                    }
                    out.extend(last);
                }
            }
        }
        out.retain(|range| range.start + min_length() * 2 <= range.end);
        out
    }

    /// The strongest line with a breath around it, never into the words
    /// beside it.
    fn opening_stretch(&self) -> Option<SourceRange> {
        self.with_breath(self.strongest?)
    }

    fn with_breath(&self, line: SourceRange) -> Option<SourceRange> {
        let before = self
            .words
            .iter()
            .map(|word| word.end)
            .filter(|end| *end <= line.start)
            .max()
            .unwrap_or_default();
        let after = self
            .words
            .iter()
            .map(|word| word.start)
            .filter(|start| *start >= line.end)
            .min()
            .unwrap_or(self.length);
        let end = (line.end + LINE_TAIL).min(after).min(self.length);
        let start = line.start.saturating_sub(LINE_LEAD).max(before);
        (start + min_length() * 2 <= end).then_some(SourceRange { start, end })
    }

    /// Its sentences.
    fn sentences(&self) -> Vec<SourceRange> {
        let text = ReadText {
            words: self.words.to_vec(),
            ..ReadText::default()
        };
        text.sentences()
            .into_iter()
            .map(|sentence| SourceRange {
                start: sentence.start,
                end: sentence.end,
            })
            .collect()
    }
}

/// The stretches of a voice `length` long that says `words` covered by a
/// tone, one to each run of words with nothing said between.
pub fn covered(words: &[ReadWord], length: Duration, masked: &[String]) -> Vec<SourceRange> {
    let hit = masked_words(words, masked);
    words
        .iter()
        .enumerate()
        .zip(hit)
        .filter(|(_, hit)| *hit)
        .map(|((index, word), _)| {
            let before = index
                .checked_sub(1)
                .map_or(Duration::ZERO, |before| words[before].end);
            let after = words.get(index + 1).map_or(length, |next| next.start);
            SourceRange {
                start: word
                    .start
                    .saturating_sub(COVER_BEFORE)
                    .max(before)
                    .min(word.start),
                end: (word.end + COVER_AFTER).min(after).max(word.end),
            }
        })
        .collect()
}

/// `item` without the stretches of `out` it plays: the clips left of it, on
/// its own frames.
fn without(item: &VideoItem, out: &[SourceRange]) -> Vec<VideoItem> {
    let whole = nearest_frame(item.duration);
    let mut kept: Vec<(u64, u64)> = Vec::new();
    let mut from = 0;
    for range in out {
        let start = frames_after(item.start, range.start).min(whole);
        let end = frames_after(item.start, range.end).min(whole);
        if end > start {
            kept.push((from, start));
            from = end;
        }
    }
    if from == 0 {
        return vec![item.clone()];
    }
    kept.push((from, whole));
    kept.into_iter()
        .filter(|(from, to)| *to >= from + SHORTEST_KEPT)
        .enumerate()
        .map(|(index, (from, to))| VideoItem {
            start: item.start + frame_time(from),
            duration: frame_time(to - from),
            transition: item.transition.filter(|_| index == 0),
            ..item.clone()
        })
        .collect()
}

impl Timeline {
    /// What its text and rhythm are (#713); on a cut of scenes, its opening
    /// line alone (#863).
    pub fn touches(&self) -> &Touches {
        &self.touches
    }

    /// This timeline with `touches`, for a new cut.
    pub fn with_touches(mut self, touches: Touches) -> Timeline {
        self.retouch(touches);
        self
    }

    /// This timeline as it goes where a file may not carry the channel's
    /// mark or name: without either.
    pub fn without_channel(&self) -> Timeline {
        let mut bare = self.clone();
        bare.retouch(Touches {
            mark: None,
            end_card: false,
            ..self.touches.clone()
        });
        bare
    }

    /// Whether the cut could open on its strongest line: there is one, and
    /// it is not said right at the start.
    pub fn can_open_on_strongest(&self) -> bool {
        let start = self
            .video
            .get(self.lead() + self.opener())
            .filter(|item| item.is_piece())
            .map(|item| item.start);
        let line = self.piece.as_ref().and_then(CutPiece::opening_stretch);
        matches!((start, line), (Some(start), Some(line)) if line.start >= start + OPENS_FROM)
    }

    /// How many clips the cut opens on its strongest line with: those
    /// within it that come before clips from earlier in the piece.
    pub(crate) fn opener(&self) -> usize {
        let Some(line) = self.piece.as_ref().and_then(CutPiece::opening_stretch) else {
            return 0;
        };
        let mut count = 0;
        let mut from = Duration::ZERO;
        let clips = &self.video[self.lead()..];
        for item in clips {
            let end = item.start + item.duration;
            let within = end.min(line.end).saturating_sub(item.start.max(line.start));
            if !item.is_piece() || item.start < from || within * 2 < item.duration {
                break;
            }
            from = end;
            count += 1;
        }
        let goes_back = clips
            .get(count)
            .is_some_and(|next| next.is_piece() && next.start < clips[0].start);
        if goes_back { count } else { 0 }
    }

    /// The lines the window is closer in, in the piece's time: those the
    /// user left, or the ones that carry the highlight.
    pub fn closer_lines(&self) -> Vec<SourceRange> {
        let Some(piece) = &self.piece else {
            return Vec::new();
        };
        match &self.touches.closer_lines {
            Some(lines) => lines.clone(),
            None => {
                let mut lines: Vec<SourceRange> = piece
                    .strongest
                    .iter()
                    .chain(piece.strong.iter())
                    .copied()
                    .collect();
                lines.sort_by_key(|line| line.start);
                lines.dedup();
                lines
            }
        }
    }

    /// Whether the window is closer in any of `line`. A line kept before
    /// may be cut elsewhere than `line` (#1050).
    pub fn is_closer_in(&self, line: SourceRange) -> bool {
        (self.closer_lines().iter()).any(|held| held.start < line.end && line.start < held.end)
    }

    /// Whether anything is said in the highlight's piece.
    pub fn says_anything(&self) -> bool {
        (self.piece.as_ref()).is_some_and(|piece| !piece.words.is_empty())
    }

    /// The sentence said at `time` of the cut, in the piece's time.
    pub fn line_at(&self, time: Duration) -> Option<SourceRange> {
        let item = (self.video.iter())
            .find(|item| item.is_piece() && item.at <= time && time < item.end())?;
        let at = item.start + (time - item.at);
        let piece = self.piece.as_ref()?;
        piece
            .sentences()
            .into_iter()
            .filter_map(|line| Some((line, piece.with_breath(line)?)))
            .find(|(_, held)| held.start <= at && at < held.end)
            .map(|(line, _)| line)
    }

    /// What is said in `line` of the piece, covered words covered.
    pub fn line_text(&self, line: SourceRange) -> String {
        let words: Vec<&str> = (self.piece.iter())
            .flat_map(|piece| piece.words.iter())
            .filter(|word| word.start >= line.start && word.end <= line.end)
            .map(|word| word.text.trim())
            .collect();
        self.touches.masked_text(&words.join(" "))
    }

    /// When `line` of the piece plays first in the cut, if it does.
    pub fn line_plays_at(&self, line: SourceRange) -> Option<Duration> {
        self.video
            .iter()
            .filter(|item| item.is_piece())
            .find(|item| item.start < line.end && line.start < item.start + item.duration)
            .map(|item| item.at + line.start.saturating_sub(item.start))
    }

    /// The touches with the window closer in `line`, or no longer.
    pub fn touches_with_line(&self, line: SourceRange, closer: bool) -> Touches {
        let mut lines = self.closer_lines();
        lines.retain(|other| other.end <= line.start || line.end <= other.start);
        if closer {
            lines.push(line);
            lines.sort_by_key(|line| line.start);
        }
        Touches {
            closer_lines: Some(lines),
            ..self.touches.clone()
        }
    }

    /// Where of the piece the window is closer while `item` plays, each line
    /// with a breath around it.
    pub(crate) fn close_ranges(&self, item: &VideoItem) -> Vec<SourceRange> {
        let Some(piece) = self
            .piece
            .as_ref()
            .filter(|_| self.touches.closer && item.is_piece())
        else {
            return Vec::new();
        };
        let mut ranges: Vec<SourceRange> = Vec::new();
        for held in (self.closer_lines().into_iter()).filter_map(|line| piece.with_breath(line)) {
            match ranges.last_mut() {
                // Back for a moment between two lines, it would only shake.
                Some(last) if held.start <= last.end + CLOSER_TOGETHER => {
                    last.end = last.end.max(held.end);
                }
                _ => ranges.push(held),
            }
        }
        let end = item.start + item.duration;
        ranges.retain(|range| range.start < end && range.end > item.start);
        ranges
    }

    /// This cut without the window coming closer.
    pub fn without_closer(&self) -> Timeline {
        let mut plain = self.clone();
        plain.touches.closer = false;
        plain
    }

    /// How long the cut goes on after its last clip, for the end card.
    pub(crate) fn end_card_time(&self) -> Duration {
        if self.touches.end_card && self.is_tied() && !self.video.is_empty() {
            END_CARD_TIME
        } else {
            Duration::ZERO
        }
    }

    /// When the end card shows: from when, and for how long.
    pub fn end_card_span(&self) -> Option<(Duration, Duration)> {
        let time = self.end_card_time();
        (!time.is_zero()).then(|| (self.video_end(), time))
    }

    /// When the opening line shows: from when, and for how long. Never over
    /// the end card.
    pub fn opening_line_span(&self) -> Option<(Duration, Duration)> {
        let shown = match self.touches.opening {
            OpeningLine::Off => return None,
            OpeningLine::Start => OPENING_LINE_START.min(self.video_end()),
            OpeningLine::Throughout => self.video_end(),
        };
        (!self.touches.line.trim().is_empty() && !shown.is_zero())
            .then_some((Duration::ZERO, shown))
    }

    /// Whether all the opening line says is what the first caption under it
    /// says, word for word: the two then show the same text at once.
    pub fn opening_repeats_a_caption(&self) -> bool {
        let Some((at, length)) = self.opening_line_span() else {
            return false;
        };
        if !self.captions.shown() {
            return false;
        }
        let first = self.caption_spans().into_iter().next();
        let Some(caption) = first
            .filter(|span| span.at < at + length)
            .and_then(|span| self.shown_caption(&span))
        else {
            return false;
        };
        let line = plain_words(&self.shown_opening_line());
        !line.is_empty() && plain_words(&caption.text).starts_with(&line)
    }

    /// Gives the cut `touches` in place of those it has. Clips the rhythm
    /// had split come together where nothing else was changed since, those
    /// the new one leaves out go, and music that ran to the end still does.
    /// Returns the tracks as they were.
    pub(crate) fn retouch(&mut self, touches: Touches) -> CutTracks {
        let before = CutTracks {
            video: self.video.clone(),
            music: self.music.clone(),
            sfx: self.sfx.clone(),
        };
        let Some(piece) = self.piece.clone() else {
            self.touches = touches.of_scenes();
            return before;
        };
        let end = self.video_end() + self.end_card_time();
        let rhythm = !self.touches.same_rhythm(&touches);
        if rhythm {
            self.give_back(&piece, &piece.left_out(&self.touches));
        }
        let (lead, opener) = (self.lead(), self.opener());
        let out = piece.left_out(&touches);
        let mut opened = false;
        if touches.strongest && opener == 0 && self.can_open_on_strongest() {
            let line = piece.opening_stretch();
            let first = self.video.iter().find(|item| item.is_piece());
            if let (Some(line), Some(first)) = (line, first) {
                let opening = VideoItem {
                    start: line.start,
                    duration: clip_length(line.start, line.end, piece.length),
                    transition: None,
                    ..first.clone()
                };
                self.video.insert(lead, opening);
                opened = true;
            }
        } else if !touches.strongest {
            self.video.drain(lead..lead + opener);
        }
        let cut = if rhythm {
            self.video.len()
        } else {
            lead + usize::from(opened)
        };
        let kept: Vec<VideoItem> = self
            .video
            .iter()
            .enumerate()
            .flat_map(|(index, item)| {
                if index < cut && item.is_piece() {
                    without(item, &out)
                } else {
                    vec![item.clone()]
                }
            })
            .collect();
        // A cut of nothing but silence stays as it is.
        if !kept.is_empty() {
            self.video = kept;
        }
        self.touches = touches;
        self.relayout();
        self.follow_the_end(end);
        before
    }

    /// Puts `tracks` and `touches` back, and returns those they replace.
    pub(crate) fn put_back(&mut self, touches: Touches, tracks: CutTracks) -> (Touches, CutTracks) {
        let before = CutTracks {
            video: std::mem::replace(&mut self.video, tracks.video),
            music: std::mem::replace(&mut self.music, tracks.music),
            sfx: std::mem::replace(&mut self.sfx, tracks.sfx),
        };
        (std::mem::replace(&mut self.touches, touches), before)
    }

    /// Joins the clips `out` was left out between, and gives the ends of the
    /// highlight what was left out there.
    fn give_back(&mut self, piece: &CutPiece, out: &[SourceRange]) {
        if out.is_empty() {
            return;
        }
        let mut whole: Vec<VideoItem> = Vec::with_capacity(self.video.len());
        for item in self.video.drain(..) {
            if let Some(last) = whole.last_mut()
                && last.is_piece()
                && item.is_piece()
                && item.transition.is_none()
                && item.framing == last.framing
                && item.motion == last.motion
                && item.kept_as_is == last.kept_as_is
                && out.iter().any(|range| {
                    same_moment(range.start, last.start + last.duration)
                        && same_moment(range.end, item.start)
                })
            {
                let end = item.start + item.duration;
                last.duration = clip_length(last.start, end, piece.length);
                continue;
            }
            whole.push(item);
        }
        for item in &mut whole {
            if !item.is_piece() {
                continue;
            }
            let end = item.start + item.duration;
            let holds = |range: &&SourceRange, moment: Duration| {
                range.start <= moment && moment <= range.end
            };
            if let Some(range) = out.iter().find(|range| {
                same_moment(range.end, item.start) && holds(range, piece.stretch.start)
            }) {
                let start = range.start.max(piece.stretch.start);
                let more = frame_time(frames_after(start, item.start)).min(item.start);
                item.start -= more;
                item.duration += more;
            }
            if let Some(range) = out
                .iter()
                .find(|range| same_moment(range.start, end) && holds(range, piece.stretch.end))
            {
                let until = range.end.min(piece.stretch.end);
                item.duration = clip_length(item.start, until.max(end), piece.length);
            }
        }
        self.video = whole;
    }

    /// Music that ran to `end`, where the cut was over, runs to where it is
    /// over now, as far as its file goes; no sound put on it before is left
    /// playing over nothing.
    pub(crate) fn follow_the_end(&mut self, end: Duration) {
        let now = self.video_end() + self.end_card_time();
        for (lane, stretches) in [(&mut self.music, true), (&mut self.sfx, false)] {
            for item in lane.iter_mut() {
                let ran_to_it = item.end().abs_diff(end) <= min_length();
                if (stretches && ran_to_it) || (item.end() <= end && item.end() > now) {
                    let room = item.length.saturating_sub(item.start);
                    item.duration = now.saturating_sub(item.at).min(room);
                }
            }
            lane.retain(|item| item.duration >= min_length());
        }
    }

    /// Where a tone covers the voice: from when, and for how long.
    pub fn covers(&self) -> Vec<(Duration, Duration)> {
        let (Some(piece), Some(masked)) = (&self.piece, &self.touches.masked) else {
            return Vec::new();
        };
        let mut words = covered(&piece.words, piece.length, masked);
        // A dub says other words at other moments: what was to be covered
        // was silent already in what it was made of (#718).
        if let Some(dub) = &piece.dub {
            words.retain(|word| {
                !(dub.covered.iter()).any(|made| made.start < word.end && word.start < made.end)
            });
        }
        for part in &piece.parts {
            words.extend(covered(&part.words, part.slot() + part.length, masked));
        }
        let mut covers: Vec<(Duration, Duration)> = Vec::new();
        for item in &self.narration {
            let (from, to) = (item.start, item.start + item.duration);
            for word in &words {
                let (start, end) = (word.start.max(from), word.end.min(to));
                if start >= end {
                    continue;
                }
                let (at, until) = (item.at + (start - from), item.at + (end - from));
                match covers.last_mut() {
                    Some((last, length)) if at <= *last + *length + COVER_AFTER => {
                        *length = until.max(*last + *length) - *last;
                    }
                    _ => covers.push((at, until - at)),
                }
            }
        }
        covers
    }

    /// `voice` silent where a tone covers it.
    pub(crate) fn uncovered(&self, voice: Vec<AudioItem>) -> Vec<AudioItem> {
        let covers = self.covers();
        voice
            .into_iter()
            .flat_map(|item| {
                let mut left = vec![item];
                for &(at, length) in &covers {
                    let Some(last) = left.pop() else { break };
                    let until = at + length;
                    if until <= last.at || at >= last.end() {
                        left.push(last);
                        continue;
                    }
                    if at > last.at {
                        left.push(AudioItem {
                            duration: at - last.at,
                            fade_out: COVER_FADE,
                            ..last.clone()
                        });
                    }
                    if until < last.end() {
                        let skipped = until - last.at;
                        left.push(AudioItem {
                            start: last.start + skipped,
                            at: until,
                            duration: last.duration - skipped,
                            fade_in: COVER_FADE,
                            ..last
                        });
                    } else {
                        // Covered to its end: nothing of it comes after.
                        break;
                    }
                }
                left
            })
            .filter(|item| item.duration > COVER_FADE)
            .collect()
    }

    /// The caption of `span` as it is drawn; `None` when the cut left out
    /// all it says. A caption the user wrote otherwise keeps their words.
    pub fn shown_caption(&self, span: &CaptionSpan) -> Option<ShownCaption> {
        let line = self.captions.lines.get(span.index)?;
        let said_otherwise = |shown: TranslationShown| {
            let translation = self.captions.translation.as_ref()?;
            (translation.shown == shown)
                .then_some(line.translation.as_deref())
                .flatten()
        };
        if let Some(text) = said_otherwise(TranslationShown::Instead) {
            let text = self.touches.masked_text(text);
            let words: Vec<&str> = spoken_words(&text)
                .into_iter()
                .map(|range| &text[range])
                .collect();
            // Nobody says these words here: they light up as they go by.
            let starts = shared_time(&words, line.start, line.end)
                .into_iter()
                .map(|start| (span.at + start).saturating_sub(span.from))
                .collect();
            return (!text.is_empty()).then_some(ShownCaption {
                text,
                starts,
                under: None,
            });
        }
        let mut text = line.text.clone();
        let mut starts = self.caption_word_starts(span);
        if let (Some(piece), Some(list)) = (&self.piece, &self.touches.fillers) {
            let filler = fillers(&piece.words, list, self.touches.language);
            let words = spoken_words(&text);
            let inside: Vec<_> = piece
                .words
                .iter()
                .zip(filler)
                .map(|(word, filler)| {
                    let middle = word.start + word.end.saturating_sub(word.start) / 2;
                    (word, middle, filler)
                })
                .filter(|(_, middle, _)| line.start <= *middle && *middle < line.end)
                .collect();
            let heard = |middle: Duration| {
                self.narration
                    .iter()
                    .any(|item| item.start <= middle && middle < item.start + item.duration)
            };
            let said: Vec<bool> = inside
                .into_iter()
                .zip(&words)
                .map(|((word, middle, filler), shown)| {
                    let same = filler_form(&word.text) == filler_form(&text[shown.clone()]);
                    !filler || !same || heard(middle)
                })
                .collect();
            if said.len() == words.len() && said.contains(&false) {
                let kept: Vec<&str> = words
                    .iter()
                    .zip(&said)
                    .filter(|(_, said)| **said)
                    .map(|(word, _)| &text[word.clone()])
                    .collect();
                if kept.is_empty() {
                    return None;
                }
                let last_left = words.last().map(|word| &text[word.clone()]);
                let first_left = words.first().map(|word| &text[word.clone()]);
                let whole = tidied(
                    &kept,
                    first_left.filter(|_| !said[0]),
                    last_left.filter(|_| !said[said.len() - 1]),
                );
                if starts.len() == said.len() {
                    let mut said = said.iter();
                    starts.retain(|_| *said.next().unwrap_or(&true));
                }
                text = whole;
            }
        }
        let under = said_otherwise(TranslationShown::Under)
            .map(|text| self.touches.masked_text(text))
            .filter(|text| !text.is_empty());
        Some(ShownCaption {
            // A narrator is heard whole, so what they say is read whole: on a
            // cut of scenes only the opening line is covered.
            text: if self.is_tied() {
                self.touches.masked_text(&text)
            } else {
                text
            },
            starts,
            under,
        })
    }
}

/// `words` as one line again: starting as the word left out before them
/// did, ending on the mark of the one left out after them.
fn tidied(words: &[&str], first_left: Option<&str>, last_left: Option<&str>) -> String {
    let mut text = words.join(" ");
    let capital = |word: &str| {
        word.chars()
            .find(|c| c.is_alphanumeric())
            .is_some_and(char::is_uppercase)
    };
    if first_left.is_some_and(capital) {
        let mut chars = text.chars();
        if let Some(first) = chars.next() {
            text = first.to_uppercase().chain(chars).collect();
        }
    }
    if let Some(mark) = last_left
        .and_then(|word| word.chars().last())
        .filter(|c| matches!(c, '.' | '!' | '?' | '…'))
    {
        let kept = text.trim_end_matches([',', ';', ':']).len();
        text.truncate(kept);
        if !text.ends_with(['.', '!', '?', '…']) {
            text.push(mark);
        }
    }
    text
}
