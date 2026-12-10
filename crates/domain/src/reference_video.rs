//! Reference videos (#384, `docs/spec/learned-styles.md`, ADR-0052): the
//! videos a learned style is learned from. Bardo keeps what was written
//! about one, its **analysis**, and numbers taken from it, its
//! **measures**; never the video, its sound or a transcript.
//!
//! A file comes in with the user's confirmation that the video is theirs
//! or that they may use it this way. A YouTube link (#386) is kept as the
//! video's id alone and read by the analysis model from its address;
//! Bardo never requests it. A label is the user's and reaches no prompt. The analysis has a fixed shape with a length cap per field,
//! and quoted passages longer than eight words are dropped before it is
//! kept.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use crate::{Excerpt, LearnedStyleId, RepositoryError, StyleSection, YouTubeVideo};

uuid_id!(
    /// Identifies a reference video of a learned style.
    ReferenceVideoId
);

/// The most reference videos one style holds.
pub const MAX_REFERENCE_VIDEOS: usize = 8;

/// The most minutes of one reference video Bardo analyses: a profile
/// setting, shown where a reference video is added and in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnalysisLimit(u32);

impl AnalysisLimit {
    pub const MIN_MINUTES: u32 = 1;
    pub const MAX_MINUTES: u32 = 60;
    pub const DEFAULT: AnalysisLimit = AnalysisLimit(10);

    /// `None` outside 1 to 60 minutes.
    pub fn new(minutes: u32) -> Option<Self> {
        (Self::MIN_MINUTES..=Self::MAX_MINUTES)
            .contains(&minutes)
            .then_some(Self(minutes))
    }

    /// The limit a stored number stands for: the nearest one allowed.
    pub fn nearest(minutes: i64) -> Self {
        Self(minutes.clamp(i64::from(Self::MIN_MINUTES), i64::from(Self::MAX_MINUTES)) as u32)
    }

    pub fn minutes(self) -> u32 {
        self.0
    }

    pub fn duration(self) -> Duration {
        Duration::from_secs(u64::from(self.0) * 60)
    }
}

impl Default for AnalysisLimit {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A time in a reference video that shows the style well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// From the start of the video, not of its excerpt.
    pub at: Duration,
    /// What it shows, in a line.
    pub shows: String,
}

/// What the analysis model wrote about one reference video: descriptions,
/// never a transcript. Always within its caps and free of long quotes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoAnalysis {
    /// In the order of [`StyleSection::ALL`].
    observations: [String; 6],
    subject: String,
    names: Vec<String>,
    moments: Vec<Moment>,
    music_share: Option<u8>,
    estimated: Option<EstimatedMeasures>,
}

/// How fast a video cuts, as the analysis model estimated it by watching
/// (#386): what a YouTube link has in place of measures, since Bardo
/// reads nothing of it. Always shown as estimates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EstimatedMeasures {
    /// Shots per minute, in tenths.
    pub shots_per_minute_tenths: u32,
    /// How long a shot holds on average.
    pub average_shot: Duration,
}

impl EstimatedMeasures {
    /// The most shots per minute an estimate is taken at: ten a second.
    const MAX_SHOTS_PER_MINUTE: f64 = 600.0;
    /// The longest average shot an estimate is taken at: an hour.
    const MAX_SHOT_SECONDS: f64 = 3600.0;

    /// The estimates a model wrote, when both read as numbers above zero,
    /// held to what a video can do.
    fn of(shots_per_minute: Option<f64>, average_shot_seconds: Option<f64>) -> Option<Self> {
        let positive = |value: Option<f64>| value.filter(|value| value.is_finite() && *value > 0.0);
        let shots = positive(shots_per_minute)?.min(Self::MAX_SHOTS_PER_MINUTE);
        let shot = positive(average_shot_seconds)?.min(Self::MAX_SHOT_SECONDS);
        Some(Self {
            shots_per_minute_tenths: ((shots * 10.0).round() as u32).max(1),
            average_shot: Duration::from_millis(((shot * 1000.0).round() as u64).max(1)),
        })
    }
}

/// The longest quoted passage an analysis keeps, in words.
pub const MAX_QUOTED_WORDS: usize = 8;

impl VideoAnalysis {
    /// Caps are in characters, not bytes.
    pub const MAX_OBSERVATION_CHARS: usize = 1500;
    pub const MAX_SUBJECT_CHARS: usize = 200;
    pub const MAX_NAMES: usize = 40;
    pub const MAX_NAME_CHARS: usize = 80;
    pub const MAX_MOMENTS: usize = 12;
    pub const MAX_MOMENT_CHARS: usize = 200;

    /// The JSON Schema an analysis is answered in.
    pub fn schema() -> String {
        let text = || json!({ "type": "string" });
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();
        for section in StyleSection::ALL {
            properties.insert(section.code().to_owned(), text());
            required.push(section.code());
        }
        properties.insert("subject".to_owned(), text());
        properties.insert(
            "names".to_owned(),
            json!({ "type": "array", "items": text() }),
        );
        properties.insert(
            "moments".to_owned(),
            json!({
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "second": { "type": "integer" }, "shows": text() },
                    "required": ["second", "shows"],
                },
            }),
        );
        properties.insert(
            "music_share_percent".to_owned(),
            json!({ "type": "integer" }),
        );
        properties.insert("shots_per_minute".to_owned(), json!({ "type": "number" }));
        properties.insert(
            "average_shot_seconds".to_owned(),
            json!({ "type": "number" }),
        );
        required.extend([
            "subject",
            "names",
            "moments",
            "music_share_percent",
            "shots_per_minute",
            "average_shot_seconds",
        ]);
        json!({ "type": "object", "properties": properties, "required": required }).to_string()
    }

    /// Reads a model's answer for `excerpt`: every field is cut at its
    /// cap and quoted passages longer than eight words are dropped. A
    /// moment's second counts from the excerpt's start; one outside the
    /// excerpt is left out. `Err` says why the answer is not an analysis.
    pub fn read(answer: &str, excerpt: Excerpt) -> Result<Self, String> {
        let answer: Value = serde_json::from_str(answer).map_err(|error| error.to_string())?;
        if !answer.is_object() {
            return Err("the answer is not an object".to_owned());
        }
        let field = |name: &str| answer[name].as_str().unwrap_or_default();
        let observations = StyleSection::ALL
            .map(|section| kept(field(section.code()), Self::MAX_OBSERVATION_CHARS));
        let mut names: Vec<String> = Vec::new();
        for name in answer["names"].as_array().into_iter().flatten() {
            let name = one_line(name.as_str().unwrap_or_default());
            let name = cut(&name, Self::MAX_NAME_CHARS);
            let known = names
                .iter()
                .any(|other| other.to_lowercase() == name.to_lowercase());
            if !name.is_empty() && !known && names.len() < Self::MAX_NAMES {
                names.push(name);
            }
        }
        let mut moments: Vec<Moment> = answer["moments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|moment| {
                let second = moment["second"].as_u64()?;
                let shows = one_line(&kept(
                    moment["shows"].as_str().unwrap_or_default(),
                    Self::MAX_MOMENT_CHARS,
                ));
                let within = Duration::from_secs(second);
                (within <= excerpt.length && !shows.is_empty()).then(|| Moment {
                    at: excerpt.start + within,
                    shows,
                })
            })
            .collect();
        moments.sort_by_key(|moment| moment.at);
        moments.dedup_by_key(|moment| moment.at);
        moments.truncate(Self::MAX_MOMENTS);
        let analysis = Self {
            observations,
            subject: one_line(&kept(field("subject"), Self::MAX_SUBJECT_CHARS)),
            names,
            moments,
            music_share: answer["music_share_percent"]
                .as_i64()
                .map(|share| share.clamp(0, 100) as u8),
            estimated: EstimatedMeasures::of(
                answer["shots_per_minute"].as_f64(),
                answer["average_shot_seconds"].as_f64(),
            ),
        };
        if analysis.is_empty() {
            return Err("the answer describes nothing".to_owned());
        }
        Ok(analysis)
    }

    /// Whether it says nothing at all.
    fn is_empty(&self) -> bool {
        self.observations.iter().all(String::is_empty)
            && self.subject.is_empty()
            && self.moments.is_empty()
    }

    /// What it observed for `section`; empty when the video teaches
    /// nothing about it (a silent video and Narration).
    pub fn observation(&self, section: StyleSection) -> &str {
        let index = StyleSection::ALL
            .iter()
            .position(|other| *other == section)
            .expect("a listed section");
        &self.observations[index]
    }

    /// The video's own subject, in one line.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The names it met: creators, channels, shows, brands, characters,
    /// works. Kept only to keep them out of a style's text.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn moments(&self) -> &[Moment] {
        &self.moments
    }

    /// How much of the video has music, in percent: the model's estimate.
    pub fn music_share(&self) -> Option<u8> {
        self.music_share
    }

    /// How fast the video cuts, as the model estimated it: what is shown
    /// for a YouTube link, which Bardo does not measure.
    pub fn estimated(&self) -> Option<EstimatedMeasures> {
        self.estimated
    }

    /// The analysis as it is stored.
    pub fn to_json(&self) -> String {
        let mut observations = serde_json::Map::new();
        for section in StyleSection::ALL {
            observations.insert(
                section.code().to_owned(),
                Value::from(self.observation(section)),
            );
        }
        json!({
            "observations": observations,
            "subject": self.subject,
            "names": self.names,
            "moments": self.moments.iter().map(|moment| json!({
                "at_ms": moment.at.as_millis() as u64,
                "shows": moment.shows,
            })).collect::<Vec<_>>(),
            "music_share": self.music_share,
            "estimated": self.estimated.map(|estimated| json!({
                "shots_per_minute_tenths": estimated.shots_per_minute_tenths,
                "average_shot_ms": estimated.average_shot.as_millis() as u64,
            })),
        })
        .to_string()
    }

    /// A stored analysis, held to the caps and the quote rule again: what
    /// arrives in a project package is another computer's text.
    pub fn from_json(stored: &str) -> Result<Self, String> {
        let stored: Value = serde_json::from_str(stored).map_err(|error| error.to_string())?;
        let text = |value: &Value, max| kept(value.as_str().unwrap_or_default(), max);
        let mut moments: Vec<Moment> = stored["moments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|moment| {
                let shows = one_line(&text(&moment["shows"], Self::MAX_MOMENT_CHARS));
                Some(Moment {
                    at: Duration::from_millis(moment["at_ms"].as_u64()?),
                    shows,
                })
            })
            .filter(|moment| !moment.shows.is_empty())
            .collect();
        moments.truncate(Self::MAX_MOMENTS);
        Ok(Self {
            observations: StyleSection::ALL.map(|section| {
                text(
                    &stored["observations"][section.code()],
                    Self::MAX_OBSERVATION_CHARS,
                )
            }),
            subject: one_line(&text(&stored["subject"], Self::MAX_SUBJECT_CHARS)),
            names: stored["names"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|name| {
                    cut(
                        &one_line(name.as_str().unwrap_or_default()),
                        Self::MAX_NAME_CHARS,
                    )
                })
                .filter(|name| !name.is_empty())
                .take(Self::MAX_NAMES)
                .collect(),
            moments,
            music_share: stored["music_share"]
                .as_i64()
                .map(|share| share.clamp(0, 100) as u8),
            estimated: EstimatedMeasures::of(
                stored["estimated"]["shots_per_minute_tenths"]
                    .as_f64()
                    .map(|tenths| tenths / 10.0),
                stored["estimated"]["average_shot_ms"]
                    .as_f64()
                    .map(|millis| millis / 1000.0),
            ),
        })
    }
}

/// `text` as an analysis keeps it: without long quotes, trimmed, cut at
/// `max_chars`.
fn kept(text: &str, max_chars: usize) -> String {
    cut(&drop_long_quotes(text), max_chars)
}

/// `text` trimmed and cut at `max_chars` characters.
fn cut(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => text[..end].trim_end().to_owned(),
        None => text.to_owned(),
    }
}

/// `text` on one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The mark that closes a quotation opened by `open`, when `open` opens
/// one. A straight mark closes itself.
fn closing(open: char) -> Option<char> {
    Some(match open {
        '"' => '"',
        '\'' => '\'',
        '“' | '„' => '”',
        '‘' => '’',
        '«' => '»',
        '‹' => '›',
        '「' => '」',
        '『' => '』',
        _ => return None,
    })
}

/// `text` without its quoted passages longer than [`MAX_QUOTED_WORDS`]
/// words: an analysis describes, and a long quotation is a piece of the
/// video's narration or on-screen text. A straight single mark counts
/// only where it cannot be an apostrophe. A quotation never closed is
/// dropped to the end of its paragraph when that is longer than the cap.
pub fn drop_long_quotes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let open = chars[at];
        let opens = closing(open).filter(|_| {
            // An apostrophe sits inside a word; an opening mark follows a
            // space, a bracket or the start.
            open != '\'' || at == 0 || !chars[at - 1].is_alphanumeric()
        });
        let Some(close) = opens else {
            out.push(open);
            at += 1;
            continue;
        };
        // The passage ends at its closing mark, or at the paragraph's end.
        let mut end = at + 1;
        let mut closed = false;
        while end < chars.len() && chars[end] != '\n' {
            let ends = chars[end] == close
                // “…“ and „…“ are written too.
                || (matches!(open, '“' | '„') && chars[end] == '“')
                    && end > at + 1;
            let apostrophe = close == '\''
                && chars
                    .get(end + 1)
                    .is_some_and(|next| next.is_alphanumeric());
            if ends && !apostrophe {
                closed = true;
                break;
            }
            end += 1;
        }
        let inside: String = chars[at + 1..end.min(chars.len())].iter().collect();
        let long = inside.split_whitespace().count() > MAX_QUOTED_WORDS;
        if long {
            at = if closed { end + 1 } else { end };
        } else if closed {
            out.extend(&chars[at..=end]);
            at = end + 1;
        } else {
            // A lone mark with little after it: an apostrophe or a typo.
            out.push(open);
            at += 1;
        }
    }
    tidy(&out)
}

/// Removes what a dropped passage leaves behind: doubled spaces, and a
/// space before punctuation or at a line's end.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let last = out.chars().next_back();
        if c == ' ' && matches!(last, Some(' ') | Some('\n') | None) {
            continue;
        }
        if matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '\n') && last == Some(' ') {
            out.pop();
        }
        out.push(c);
    }
    out.trim().to_owned()
}

/// Numbers measured on a reference video's excerpt by the media sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoMeasures {
    /// The length the numbers are of.
    pub measured: Duration,
    /// How many shots it has: one more than its shot changes.
    pub shots: u32,
    pub average_shot: Duration,
    pub median_shot: Duration,
    /// Integrated loudness in tenths of a LUFS; `None` for a video with
    /// no sound to speak of.
    pub loudness_tenths: Option<i32>,
}

impl VideoMeasures {
    /// The measures of an excerpt `length` long whose shots change at
    /// `changes` (from its start), with its sound at `loudness` LUFS.
    pub fn of(length: Duration, changes: &[Duration], loudness: Option<f64>) -> Self {
        let mut bounds: Vec<Duration> = changes
            .iter()
            .copied()
            .filter(|at| !at.is_zero() && *at < length)
            .collect();
        bounds.sort();
        bounds.dedup();
        bounds.insert(0, Duration::ZERO);
        bounds.push(length);
        let mut shots: Vec<Duration> = bounds.windows(2).map(|pair| pair[1] - pair[0]).collect();
        shots.sort();
        let count = shots.len() as u32;
        let median = match shots.len() {
            0 => Duration::ZERO,
            n if n % 2 == 1 => shots[n / 2],
            n => (shots[n / 2 - 1] + shots[n / 2]) / 2,
        };
        Self {
            measured: length,
            shots: count,
            average_shot: length / count.max(1),
            median_shot: median,
            loudness_tenths: loudness
                .filter(|lufs| lufs.is_finite() && *lufs >= crate::SILENCE)
                .map(|lufs| (lufs * 10.0).round() as i32),
        }
    }

    /// Shots per minute, in tenths.
    pub fn shots_per_minute_tenths(&self) -> u32 {
        let millis = self.measured.as_millis().max(1);
        (u128::from(self.shots) * 600_000 / millis) as u32
    }
}

/// When and by which model a reference video was analysed, and what the
/// model wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysed {
    pub at: SystemTime,
    pub model: String,
    pub analysis: VideoAnalysis,
}

/// Why a file is not a reference video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReferenceVideoError {
    /// The user did not confirm the video is theirs or that they may use
    /// it this way.
    #[error("not confirmed")]
    NotConfirmed,
    #[error("the label is too long")]
    LabelTooLong,
    /// The excerpt starts at or past the video's end.
    #[error("the excerpt starts past the end")]
    StartsPastEnd,
    /// The path names no file.
    #[error("no file")]
    NoFile,
    /// The address is not one of the YouTube addresses Bardo reads.
    #[error("not a YouTube address")]
    NotYouTube,
}

/// One video a learned style is learned from: a file on the computer or
/// a YouTube link. Bardo keeps no copy of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceVideo {
    pub id: ReferenceVideoId,
    pub style: LearnedStyleId,
    /// The YouTube video it is, for a link; `None` for a file.
    pub link: Option<YouTubeVideo>,
    /// The file's name, without its folder; empty for a link.
    pub file_name: String,
    /// The whole video's length; zero for a link, whose length Bardo
    /// does not know.
    pub length: Duration,
    label: String,
    /// The part that is analysed. For a link it runs from its start for
    /// the analysis limit, and the provider cuts it at the video's end.
    pub excerpt: Excerpt,
    /// When the user confirmed the video is theirs or that they may use
    /// it this way; `None` for a link, which asks for no confirmation.
    pub confirmed_at: Option<SystemTime>,
    /// Where the file is read from, kept only until it is analysed and
    /// never in anything that leaves the computer.
    pub source: Option<PathBuf>,
    pub analysed: Option<Analysed>,
    pub measures: Option<VideoMeasures>,
    /// What kind of failure ended the last analysis (a job failure's
    /// code); `None` once analysed or not yet tried.
    pub failure: Option<String>,
    /// The provider's own words for that failure, when it gave some (a
    /// private YouTube video), shown as they are once redacted.
    pub failure_reason: Option<String>,
    pub added_at: SystemTime,
    /// Whether the user ticked *Make a board* when adding it (#389): a
    /// frame board for a file, a moments board for a link, made once it
    /// is analysed. Travels with the reference video; the board itself
    /// does not (`crate::board`).
    pub board: bool,
}

/// What a reference video is added from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceInput {
    /// A video file on the computer.
    File(PathBuf),
    /// A public YouTube video, read by the analysis model from its
    /// address.
    Link(YouTubeVideo),
}

/// What the user gives when adding a reference video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceVideoDraft {
    pub input: ReferenceInput,
    /// The label the user typed; empty until they type one. Never filled
    /// from the file's name or the address.
    pub label: String,
    /// Where the excerpt starts.
    pub start: Duration,
    /// Whether the user confirmed the video is theirs or that they may
    /// use it this way: asked for a file only.
    pub confirmed: bool,
    /// *Make a board*, off unless ticked (#389).
    pub board: bool,
}

impl ReferenceVideoDraft {
    /// Whether it needs the user's confirmation before anything reads it:
    /// a file does, a link does not.
    pub fn needs_confirmation(&self) -> bool {
        matches!(self.input, ReferenceInput::File(_))
    }
}

impl ReferenceVideo {
    pub const MAX_LABEL_CHARS: usize = 80;

    /// A file `length` long as a reference video of `style`, its excerpt
    /// cut at `limit`. Refused without the confirmation.
    pub fn from_file(
        style: LearnedStyleId,
        draft: &ReferenceVideoDraft,
        length: Duration,
        limit: AnalysisLimit,
        now: SystemTime,
    ) -> Result<Self, ReferenceVideoError> {
        let ReferenceInput::File(path) = &draft.input else {
            return Err(ReferenceVideoError::NoFile);
        };
        if !draft.confirmed {
            return Err(ReferenceVideoError::NotConfirmed);
        }
        let label = Self::checked_label(&draft.label)?;
        let file_name = file_name(path).ok_or(ReferenceVideoError::NoFile)?;
        let excerpt = Excerpt::within(length, draft.start, limit.duration());
        if excerpt.length.is_zero() {
            return Err(ReferenceVideoError::StartsPastEnd);
        }
        Ok(Self {
            id: ReferenceVideoId::new(),
            style,
            link: None,
            file_name,
            length,
            label,
            excerpt,
            confirmed_at: Some(now),
            source: Some(path.clone()),
            analysed: None,
            measures: None,
            failure: None,
            failure_reason: None,
            added_at: now,
            board: draft.board,
        })
    }

    /// A YouTube link as a reference video of `style`. Its length is not
    /// known, so its excerpt runs from the start for the whole `limit`;
    /// the provider cuts it at the video's end.
    pub fn from_link(
        style: LearnedStyleId,
        draft: &ReferenceVideoDraft,
        limit: AnalysisLimit,
        now: SystemTime,
    ) -> Result<Self, ReferenceVideoError> {
        let ReferenceInput::Link(video) = &draft.input else {
            return Err(ReferenceVideoError::NotYouTube);
        };
        Ok(Self {
            id: ReferenceVideoId::new(),
            style,
            link: Some(video.clone()),
            file_name: String::new(),
            length: Duration::ZERO,
            label: Self::checked_label(&draft.label)?,
            excerpt: Excerpt {
                start: draft.start,
                length: limit.duration(),
            },
            confirmed_at: None,
            source: None,
            analysed: None,
            measures: None,
            failure: None,
            failure_reason: None,
            added_at: now,
            board: draft.board,
        })
    }

    /// Whether it is a YouTube link rather than a file.
    pub fn is_link(&self) -> bool {
        self.link.is_some()
    }

    fn checked_label(label: &str) -> Result<String, ReferenceVideoError> {
        let label = one_line(label);
        if label.chars().count() > Self::MAX_LABEL_CHARS {
            return Err(ReferenceVideoError::LabelTooLong);
        }
        Ok(label)
    }

    /// An empty record for a store to fill in.
    pub fn blank() -> Self {
        Self {
            id: ReferenceVideoId::new(),
            style: LearnedStyleId::new(),
            link: None,
            file_name: String::new(),
            length: Duration::ZERO,
            label: String::new(),
            excerpt: Excerpt {
                start: Duration::ZERO,
                length: Duration::ZERO,
            },
            confirmed_at: None,
            source: None,
            analysed: None,
            measures: None,
            failure: None,
            failure_reason: None,
            added_at: SystemTime::UNIX_EPOCH,
            board: false,
        }
    }

    /// A reference video as stored: its label is taken as it was saved.
    pub fn with_label(mut self, label: &str) -> Self {
        self.label = one_line(label);
        self
    }

    /// The label the user typed; empty until they type one, and never
    /// part of a prompt.
    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn set_label(&mut self, label: &str) -> Result<(), ReferenceVideoError> {
        self.label = Self::checked_label(label)?;
        Ok(())
    }

    pub fn is_analysed(&self) -> bool {
        self.analysed.is_some()
    }

    /// Keeps the analysis: the failure of an earlier try goes, and so
    /// does where the file was, which nothing reads again.
    pub fn take_analysis(&mut self, analysed: Analysed) {
        self.analysed = Some(analysed);
        self.failure = None;
        self.failure_reason = None;
        self.source = None;
    }

    /// The times its board shows, from the video's start (#389): the
    /// analysis's moments that fall in the excerpt (and, for a file, in
    /// the file), in order, at most [`crate::MAX_BOARD_STILLS`]. Empty
    /// until it is analysed.
    pub fn board_moments(&self) -> Vec<Duration> {
        let Some(analysed) = &self.analysed else {
            return Vec::new();
        };
        let start = self.excerpt.start;
        let end = start + self.excerpt.length;
        let mut times: Vec<Duration> = analysed
            .analysis
            .moments()
            .iter()
            .map(|moment| moment.at)
            .filter(|at| *at >= start && *at < end)
            .filter(|at| self.is_link() || *at < self.length)
            .collect();
        times.sort();
        times.dedup();
        times.truncate(crate::MAX_BOARD_STILLS);
        times
    }

    /// A copy for another style: an independent copy of a style carries
    /// its reference videos, their analyses and measures.
    pub fn copied_to(&self, style: LearnedStyleId) -> Self {
        Self {
            id: ReferenceVideoId::new(),
            style,
            ..self.clone()
        }
    }
}

fn file_name(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

/// Where reference videos are kept.
pub trait ReferenceVideoRepository: Send + Sync {
    /// Adds the reference video, or saves what changed.
    fn save_reference_video(&self, video: &ReferenceVideo) -> Result<(), RepositoryError>;

    fn reference_video(
        &self,
        id: ReferenceVideoId,
    ) -> Result<Option<ReferenceVideo>, RepositoryError>;

    /// The style's reference videos, in the order they were added.
    fn reference_videos(
        &self,
        style: LearnedStyleId,
    ) -> Result<Vec<ReferenceVideo>, RepositoryError>;

    /// Removes the reference video, and its board's rows with it.
    fn delete_reference_video(&self, id: ReferenceVideoId) -> Result<(), RepositoryError>;

    /// The board kept for `video` (#389), if one was made.
    fn board(&self, video: ReferenceVideoId) -> Result<Option<crate::Board>, RepositoryError>;

    /// Keeps `video`'s board, replacing one kept before.
    fn save_board(
        &self,
        video: ReferenceVideoId,
        board: &crate::Board,
    ) -> Result<(), RepositoryError>;
}

impl<T: ReferenceVideoRepository + ?Sized> ReferenceVideoRepository for std::sync::Arc<T> {
    fn save_reference_video(&self, video: &ReferenceVideo) -> Result<(), RepositoryError> {
        (**self).save_reference_video(video)
    }

    fn reference_video(
        &self,
        id: ReferenceVideoId,
    ) -> Result<Option<ReferenceVideo>, RepositoryError> {
        (**self).reference_video(id)
    }

    fn reference_videos(
        &self,
        style: LearnedStyleId,
    ) -> Result<Vec<ReferenceVideo>, RepositoryError> {
        (**self).reference_videos(style)
    }

    fn delete_reference_video(&self, id: ReferenceVideoId) -> Result<(), RepositoryError> {
        (**self).delete_reference_video(id)
    }

    fn board(&self, video: ReferenceVideoId) -> Result<Option<crate::Board>, RepositoryError> {
        (**self).board(video)
    }

    fn save_board(
        &self,
        video: ReferenceVideoId,
        board: &crate::Board,
    ) -> Result<(), RepositoryError> {
        (**self).save_board(video, board)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + secs(seconds)
    }

    fn draft(confirmed: bool) -> ReferenceVideoDraft {
        ReferenceVideoDraft {
            input: ReferenceInput::File(PathBuf::from("/videos/My Trip (final).mp4")),
            label: "  Fast  cuts ".into(),
            start: secs(30),
            confirmed,
            board: false,
        }
    }

    fn whole() -> Excerpt {
        Excerpt {
            start: secs(30),
            length: secs(600),
        }
    }

    fn answer() -> Value {
        json!({
            "visual": "Flat vector shapes, a camera that never moves.",
            "pacing": "A cut every three seconds, faster at the start.",
            "script": "Opens on a question, answers it last.",
            "music": "A slow synth pad under the voice.",
            "narration": "Short lines with a pause before each number.",
            "themes": "Everyday objects and how they are made.",
            "subject": "How pencils\nare made",
            "names": ["Acme Pencils", "acme pencils", " ", "The Pencil Show"],
            "moments": [
                {"second": 83, "shows": "Hard cut to a close-up as the question is asked"},
                {"second": 5, "shows": "The title drawn letter by letter"},
                {"second": 700, "shows": "Past the excerpt"},
                {"second": 9, "shows": "  "},
            ],
            "music_share_percent": 140,
        })
    }

    #[test]
    fn a_file_is_a_reference_video_only_once_the_user_confirmed() {
        let style = LearnedStyleId::new();
        let limit = AnalysisLimit::DEFAULT;
        assert_eq!(
            ReferenceVideo::from_file(style, &draft(false), secs(900), limit, at(5)),
            Err(ReferenceVideoError::NotConfirmed)
        );
        let video =
            ReferenceVideo::from_file(style, &draft(true), secs(900), limit, at(5)).unwrap();
        assert_eq!(video.confirmed_at, Some(at(5)));
        assert_eq!(video.file_name, "My Trip (final).mp4");
        assert_eq!(video.label(), "Fast cuts");
        assert_eq!(video.excerpt, whole());
        assert_eq!(
            video.source.as_deref(),
            Some(Path::new("/videos/My Trip (final).mp4"))
        );
        assert!(!video.is_analysed());
    }

    #[test]
    fn a_label_is_the_users_and_never_the_files_name() {
        let style = LearnedStyleId::new();
        let mut unnamed = draft(true);
        unnamed.label = String::new();
        let video =
            ReferenceVideo::from_file(style, &unnamed, secs(900), AnalysisLimit::DEFAULT, at(5))
                .unwrap();
        assert_eq!(video.label(), "");
        let mut long = draft(true);
        long.label = "é".repeat(ReferenceVideo::MAX_LABEL_CHARS + 1);
        assert_eq!(
            ReferenceVideo::from_file(style, &long, secs(900), AnalysisLimit::DEFAULT, at(5)),
            Err(ReferenceVideoError::LabelTooLong)
        );
        let mut video = video;
        video
            .set_label(&"é".repeat(ReferenceVideo::MAX_LABEL_CHARS))
            .unwrap();
        assert_eq!(
            video.label().chars().count(),
            ReferenceVideo::MAX_LABEL_CHARS
        );
    }

    #[test]
    fn an_excerpt_is_cut_at_the_limit_and_must_start_inside_the_video() {
        let style = LearnedStyleId::new();
        let one = AnalysisLimit::new(1).unwrap();
        let video = ReferenceVideo::from_file(style, &draft(true), secs(900), one, at(5)).unwrap();
        assert_eq!(video.excerpt.length, secs(60));
        let short =
            ReferenceVideo::from_file(style, &draft(true), secs(40), AnalysisLimit::DEFAULT, at(5))
                .unwrap();
        assert_eq!(short.excerpt.length, secs(10));
        assert_eq!(
            ReferenceVideo::from_file(style, &draft(true), secs(30), one, at(5)),
            Err(ReferenceVideoError::StartsPastEnd)
        );
    }

    #[test]
    fn the_analysis_limit_runs_from_one_to_sixty_minutes() {
        assert_eq!(AnalysisLimit::default().minutes(), 10);
        assert_eq!(AnalysisLimit::new(0), None);
        assert_eq!(AnalysisLimit::new(61), None);
        assert_eq!(AnalysisLimit::new(60).unwrap().duration(), secs(3600));
        assert_eq!(AnalysisLimit::nearest(0).minutes(), 1);
        assert_eq!(AnalysisLimit::nearest(500).minutes(), 60);
        assert_eq!(AnalysisLimit::nearest(25).minutes(), 25);
    }

    #[test]
    fn an_answer_is_read_into_the_fixed_shape() {
        let analysis = VideoAnalysis::read(&answer().to_string(), whole()).unwrap();
        assert_eq!(
            analysis.observation(StyleSection::Pacing),
            "A cut every three seconds, faster at the start."
        );
        assert_eq!(analysis.subject(), "How pencils are made");
        // Each name once, whatever its case; empty ones left out.
        assert_eq!(analysis.names(), ["Acme Pencils", "The Pencil Show"]);
        // Moments count from the video's start, in order, inside the
        // excerpt, each with something to say.
        assert_eq!(
            analysis
                .moments()
                .iter()
                .map(|moment| moment.at)
                .collect::<Vec<_>>(),
            [secs(35), secs(113)]
        );
        assert_eq!(analysis.music_share(), Some(100));
    }

    #[test]
    fn every_field_is_cut_at_its_cap() {
        let mut long = answer();
        long["visual"] = Value::from("é".repeat(VideoAnalysis::MAX_OBSERVATION_CHARS + 50));
        long["subject"] = Value::from("s".repeat(VideoAnalysis::MAX_SUBJECT_CHARS + 50));
        long["names"] = Value::from(
            (0..VideoAnalysis::MAX_NAMES + 5)
                .map(|n| format!("{n} {}", "n".repeat(VideoAnalysis::MAX_NAME_CHARS)))
                .collect::<Vec<_>>(),
        );
        long["moments"] = Value::from(
            (0..VideoAnalysis::MAX_MOMENTS as u64 + 5)
                .map(|n| json!({"second": n, "shows": "m".repeat(VideoAnalysis::MAX_MOMENT_CHARS + 9)}))
                .collect::<Vec<_>>(),
        );
        let analysis = VideoAnalysis::read(&long.to_string(), whole()).unwrap();
        assert_eq!(
            analysis.observation(StyleSection::Visual).chars().count(),
            VideoAnalysis::MAX_OBSERVATION_CHARS
        );
        assert_eq!(
            analysis.subject().chars().count(),
            VideoAnalysis::MAX_SUBJECT_CHARS
        );
        assert_eq!(analysis.names().len(), VideoAnalysis::MAX_NAMES);
        assert!(
            analysis
                .names()
                .iter()
                .all(|name| name.chars().count() <= VideoAnalysis::MAX_NAME_CHARS)
        );
        assert_eq!(analysis.moments().len(), VideoAnalysis::MAX_MOMENTS);
        assert!(
            analysis
                .moments()
                .iter()
                .all(|moment| moment.shows.chars().count() <= VideoAnalysis::MAX_MOMENT_CHARS)
        );
    }

    #[test]
    fn a_quoted_passage_longer_than_eight_words_is_dropped() {
        let nine = "one two three four five six seven eight nine";
        let eight = "one two three four five six seven eight";
        for (text, kept) in [
            (
                format!("The host says \"{nine}\" and then cuts."),
                "The host says and then cuts.".to_owned(),
            ),
            (
                format!("The host says \"{eight}\" and then cuts."),
                format!("The host says \"{eight}\" and then cuts."),
            ),
            (
                format!("A caption reads “{nine}”, in yellow."),
                "A caption reads, in yellow.".to_owned(),
            ),
            (
                format!("«{nine}» abre o vídeo."),
                "abre o vídeo.".to_owned(),
            ),
            (
                format!("It opens with '{nine}' over black."),
                "It opens with over black.".to_owned(),
            ),
            (
                format!("„{nine}“ steht am Anfang."),
                "steht am Anfang.".to_owned(),
            ),
            // An apostrophe opens nothing.
            (
                "The host's lines don't run long, and that's the point of it all here.".to_owned(),
                "The host's lines don't run long, and that's the point of it all here.".to_owned(),
            ),
            // A quotation never closed goes to the end of its paragraph.
            (
                format!("He says \"{nine} and more\nThen music."),
                "He says\nThen music.".to_owned(),
            ),
            (
                "Titles like \"How it works\" recur.".to_owned(),
                "Titles like \"How it works\" recur.".to_owned(),
            ),
        ] {
            assert_eq!(drop_long_quotes(&text), kept, "{text}");
        }
    }

    #[test]
    fn no_read_analysis_holds_a_long_quote_in_any_field() {
        let quote = "\"we take a block of cedar and cut it into thin slats for you\"";
        let mut quoting = answer();
        for field in [
            "visual",
            "pacing",
            "script",
            "music",
            "narration",
            "themes",
            "subject",
        ] {
            quoting[field] = Value::from(format!("It says {quote} twice."));
        }
        quoting["moments"] = json!([{"second": 4, "shows": format!("The line {quote} on screen")}]);
        let analysis = VideoAnalysis::read(&quoting.to_string(), whole()).unwrap();
        for section in StyleSection::ALL {
            assert_eq!(
                analysis.observation(section),
                "It says twice.",
                "{section:?}"
            );
        }
        assert_eq!(analysis.subject(), "It says twice.");
        assert_eq!(analysis.moments()[0].shows, "The line on screen");
        // What is stored reads back the same, and a stored text that was
        // changed elsewhere is held to the rule again.
        assert_eq!(
            VideoAnalysis::from_json(&analysis.to_json()).unwrap(),
            analysis
        );
        let mut stored: Value = serde_json::from_str(&analysis.to_json()).unwrap();
        stored["observations"]["script"] = Value::from(format!("It says {quote} twice."));
        stored["subject"] = Value::from("s".repeat(VideoAnalysis::MAX_SUBJECT_CHARS + 1));
        let read = VideoAnalysis::from_json(&stored.to_string()).unwrap();
        assert_eq!(read.observation(StyleSection::Script), "It says twice.");
        assert_eq!(
            read.subject().chars().count(),
            VideoAnalysis::MAX_SUBJECT_CHARS
        );
    }

    #[test]
    fn an_answer_that_describes_nothing_is_not_an_analysis() {
        assert!(VideoAnalysis::read("not json", whole()).is_err());
        assert!(VideoAnalysis::read("[]", whole()).is_err());
        assert!(VideoAnalysis::read("{}", whole()).is_err());
        // A silent video teaches nothing about narration, and is fine.
        let mut silent = answer();
        silent["narration"] = Value::from("");
        let analysis = VideoAnalysis::read(&silent.to_string(), whole()).unwrap();
        assert_eq!(analysis.observation(StyleSection::Narration), "");
    }

    #[test]
    fn the_schema_asks_for_every_section_and_the_rest() {
        let schema: Value = serde_json::from_str(&VideoAnalysis::schema()).unwrap();
        for section in StyleSection::ALL {
            assert_eq!(schema["properties"][section.code()]["type"], "string");
        }
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(required.len(), 12);
        assert!(required.contains(&"moments") && required.contains(&"names"));
        assert!(
            required.contains(&"shots_per_minute") && required.contains(&"average_shot_seconds")
        );
    }

    #[test]
    fn measures_come_from_where_the_shots_change() {
        let measures = VideoMeasures::of(
            secs(60),
            &[
                secs(10),
                secs(4),
                secs(30),
                secs(0),
                secs(60),
                secs(75),
                secs(10),
            ],
            Some(-16.24),
        );
        // Shots of 4, 6, 20 and 30 seconds.
        assert_eq!(measures.shots, 4);
        assert_eq!(measures.average_shot, secs(15));
        assert_eq!(measures.median_shot, secs(13));
        assert_eq!(measures.shots_per_minute_tenths(), 40);
        assert_eq!(measures.loudness_tenths, Some(-162));

        // One take, no sound.
        let still = VideoMeasures::of(secs(90), &[], Some(-91.0));
        assert_eq!((still.shots, still.median_shot), (1, secs(90)));
        assert_eq!(still.shots_per_minute_tenths(), 6);
        assert_eq!(still.loudness_tenths, None);
        assert_eq!(VideoMeasures::of(secs(90), &[], None).loudness_tenths, None);
    }

    #[test]
    fn an_analysis_forgets_where_the_file_was_and_a_copy_is_another_video() {
        let style = LearnedStyleId::new();
        let mut video = ReferenceVideo::from_file(
            style,
            &draft(true),
            secs(900),
            AnalysisLimit::DEFAULT,
            at(5),
        )
        .unwrap();
        video.failure = Some("offline".into());
        video.take_analysis(Analysed {
            at: at(9),
            model: "gemini-test".into(),
            analysis: VideoAnalysis::read(&answer().to_string(), whole()).unwrap(),
        });
        assert!(video.is_analysed());
        assert_eq!((video.source.clone(), video.failure.clone()), (None, None));

        let other = LearnedStyleId::new();
        let copy = video.copied_to(other);
        assert_ne!(copy.id, video.id);
        assert_eq!(copy.style, other);
        assert_eq!(copy.analysed, video.analysed);
        assert_eq!(copy.label(), video.label());
    }

    #[test]
    fn a_link_is_kept_as_its_video_and_read_for_the_whole_limit() {
        let style = LearnedStyleId::new();
        let link = YouTubeVideo::parse("https://youtu.be/dQw4w9WgXcQ").unwrap();
        let draft = ReferenceVideoDraft {
            input: ReferenceInput::Link(link.clone()),
            label: " Calm  explainer ".into(),
            start: secs(45),
            confirmed: false,
            board: false,
        };
        assert!(!draft.needs_confirmation());
        let video =
            ReferenceVideo::from_link(style, &draft, AnalysisLimit::DEFAULT, at(5)).unwrap();
        assert_eq!(video.link, Some(link));
        assert!(video.is_link());
        assert_eq!((video.file_name.as_str(), video.length), ("", secs(0)));
        assert_eq!(video.source, None);
        assert_eq!(video.confirmed_at, None);
        assert_eq!(video.label(), "Calm explainer");
        assert_eq!(
            video.excerpt,
            Excerpt {
                start: secs(45),
                length: AnalysisLimit::DEFAULT.duration()
            }
        );
        // A file is not a link, nor a link a file.
        assert_eq!(
            ReferenceVideo::from_link(style, &draft_file(), AnalysisLimit::DEFAULT, at(5)),
            Err(ReferenceVideoError::NotYouTube)
        );
        assert_eq!(
            ReferenceVideo::from_file(style, &draft, secs(900), AnalysisLimit::DEFAULT, at(5)),
            Err(ReferenceVideoError::NoFile)
        );
    }

    fn draft_file() -> ReferenceVideoDraft {
        draft(true)
    }

    #[test]
    fn estimated_measures_are_kept_held_to_what_a_video_can_do() {
        let mut estimated = answer();
        estimated["shots_per_minute"] = json!(11.26);
        estimated["average_shot_seconds"] = json!(5.3);
        let analysis = VideoAnalysis::read(&estimated.to_string(), whole()).unwrap();
        let measures = analysis.estimated().unwrap();
        assert_eq!(measures.shots_per_minute_tenths, 113);
        assert_eq!(measures.average_shot, Duration::from_millis(5300));
        let stored = VideoAnalysis::from_json(&analysis.to_json()).unwrap();
        assert_eq!(stored.estimated(), Some(measures));

        // Out of reach, missing or not a number: not an estimate.
        estimated["shots_per_minute"] = json!(9000);
        estimated["average_shot_seconds"] = json!(0.0001);
        let held = VideoAnalysis::read(&estimated.to_string(), whole())
            .unwrap()
            .estimated()
            .unwrap();
        assert_eq!(held.shots_per_minute_tenths, 6000);
        assert_eq!(held.average_shot, Duration::from_millis(1));
        for (shots, shot) in [
            (json!(0), json!(4)),
            (json!("fast"), json!(4)),
            (json!(12), json!(-1)),
        ] {
            estimated["shots_per_minute"] = shots;
            estimated["average_shot_seconds"] = shot;
            let analysis = VideoAnalysis::read(&estimated.to_string(), whole()).unwrap();
            assert_eq!(analysis.estimated(), None);
        }
        assert_eq!(
            VideoAnalysis::read(&answer().to_string(), whole())
                .unwrap()
                .estimated(),
            None
        );
        assert!(VideoAnalysis::schema().contains("shots_per_minute"));
    }
}
