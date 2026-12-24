//! Source videos (#705, `docs/spec/highlights.md`, ADR-0065): the long
//! videos the user brings to take highlights from. Bardo keeps where the
//! file is, what identifies it and whom it is credited to; the file stays
//! where it is and is never changed.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::source_link::SourceLink;
use crate::{ChannelId, ProfileId, ProjectId, RepositoryError, YouTubeVideo, shifted};

uuid_id!(
    /// Identifies a source video.
    SourceVideoId
);

/// The shortest video, or range of one, highlights are taken from.
pub const SHORTEST_SOURCE: Duration = Duration::from_secs(60);
/// The longest stretch that is read. A longer video needs a range.
pub const LONGEST_SOURCE_RANGE: Duration = Duration::from_secs(4 * 60 * 60);
/// How much of a video at a link is watched when the user names no part.
const FIRST_WATCHED: Duration = Duration::from_secs(60 * 60);
/// The most characters a credit's author or title holds.
pub const MAX_CREDIT_CHARS: usize = 500;
/// The most characters a link, or a credit's address, holds.
pub const MAX_LINK_CHARS: usize = 2_000;

/// A field of a source's credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreditField {
    Author,
    Title,
    Address,
}

impl CreditField {
    pub const ALL: [CreditField; 3] = [Self::Author, Self::Title, Self::Address];

    /// `text` as this field holds it.
    pub(crate) fn line(self, text: &str) -> Option<String> {
        one_line(
            text,
            match self {
                Self::Author | Self::Title => MAX_CREDIT_CHARS,
                Self::Address => MAX_LINK_CHARS,
            },
        )
    }
}

/// Where a field of the credit came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreditOrigin {
    /// The link: its network's answer, or the address itself.
    Link,
    /// The file's own tags.
    File,
    /// What is said in the video.
    Said,
    /// The user. Never overwritten.
    Typed,
}

impl CreditOrigin {
    pub const ALL: [CreditOrigin; 4] = [Self::Link, Self::File, Self::Said, Self::Typed];

    /// How it is stored.
    pub fn code(self) -> &'static str {
        match self {
            Self::Link => "link",
            Self::File => "file",
            Self::Said => "said",
            Self::Typed => "typed",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.code() == code)
    }

    /// Which wins where two know the same field: the higher.
    fn rank(self) -> u8 {
        match self {
            Self::Said => 0,
            Self::File => 1,
            Self::Link => 2,
            Self::Typed => 3,
        }
    }
}

/// One field of the credit and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditText {
    pub text: String,
    pub origin: CreditOrigin,
}

/// What one place knows of a video's credit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreditFound {
    pub author: Option<String>,
    pub title: Option<String>,
    pub address: Option<String>,
}

impl CreditFound {
    pub fn get(&self, field: CreditField) -> Option<&str> {
        match field {
            CreditField::Author => self.author.as_deref(),
            CreditField::Title => self.title.as_deref(),
            CreditField::Address => self.address.as_deref(),
        }
    }

    pub fn is_empty(&self) -> bool {
        CreditField::ALL
            .into_iter()
            .all(|field| self.get(field).is_none())
    }
}

/// One line of at most `limit` characters, from text a network, a file
/// or the user gave. `None` when nothing is left of it.
pub(crate) fn one_line(text: &str, limit: usize) -> Option<String> {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        // Marks that turn the reading direction would reorder the line
        // around them.
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    let line = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.chars().take(limit).collect();
    let line = line.trim_end();
    (!line.is_empty()).then(|| line.to_owned())
}

/// Whom a source is credited to, each field with where it came from.
///
/// A field the user cleared is kept as cleared, an empty text of
/// [`CreditOrigin::Typed`]: what they took out does not come back by
/// itself. Another link may fill it again; the file it was cleared of may
/// not, which the origin [`CreditOrigin::File`] with no text says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceCredit {
    author: Option<CreditText>,
    title: Option<CreditText>,
    address: Option<CreditText>,
}

impl SourceCredit {
    /// What the field says and where it came from; `None` when it says
    /// nothing.
    pub fn get(&self, field: CreditField) -> Option<&CreditText> {
        self.stored(field).filter(|held| !held.text.is_empty())
    }

    /// The field as it is kept: as [`Self::get`], and with no text when
    /// the user cleared it.
    pub fn stored(&self, field: CreditField) -> Option<&CreditText> {
        match field {
            CreditField::Author => self.author.as_ref(),
            CreditField::Title => self.title.as_ref(),
            CreditField::Address => self.address.as_ref(),
        }
    }

    fn slot(&mut self, field: CreditField) -> &mut Option<CreditText> {
        match field {
            CreditField::Author => &mut self.author,
            CreditField::Title => &mut self.title,
            CreditField::Address => &mut self.address,
        }
    }

    pub fn text(&self, field: CreditField) -> &str {
        self.get(field).map_or("", |held| held.text.as_str())
    }

    pub fn is_empty(&self) -> bool {
        CreditField::ALL
            .into_iter()
            .all(|field| self.get(field).is_none())
    }

    /// The fields taken from what is said in the video.
    pub fn said(&self) -> CreditFound {
        let said = |field| {
            self.get(field)
                .filter(|held| held.origin == CreditOrigin::Said)
                .map(|held| held.text.clone())
        };
        CreditFound {
            author: said(CreditField::Author),
            title: said(CreditField::Title),
            address: said(CreditField::Address),
        }
    }

    /// Puts back a field as [`Self::stored`] gave it.
    pub fn restore(&mut self, field: CreditField, text: &str, origin: CreditOrigin) {
        *self.slot(field) = Some(CreditText {
            text: field.line(text).unwrap_or_default(),
            origin,
        });
    }

    /// The user's text for `field`. Text equal to what is there leaves
    /// where it came from alone; clearing it keeps it empty.
    pub fn type_in(&mut self, field: CreditField, text: &str) {
        let text = field.line(text).unwrap_or_default();
        if text == self.text(field) {
            return;
        }
        *self.slot(field) = Some(CreditText {
            text,
            origin: CreditOrigin::Typed,
        });
    }

    /// Takes in what `origin` knows. Each field is filled on its own: when
    /// it is empty, or holds something from the same place or one that
    /// counts for less (the link before the file, the file before what is
    /// said). What the user typed stays, and so does what they cleared.
    pub fn fill(&mut self, origin: CreditOrigin, found: &CreditFound) {
        for field in CreditField::ALL {
            let Some(text) = found.get(field).and_then(|text| field.line(text)) else {
                continue;
            };
            let held = self.slot(field);
            let takes = held.as_ref().is_none_or(|held| match held.origin {
                CreditOrigin::Typed => false,
                _ if held.text.is_empty() => held.origin.rank() < origin.rank(),
                _ => held.origin.rank() <= origin.rank(),
            });
            if takes {
                *held = Some(CreditText { text, origin });
            }
        }
    }

    /// Drops what `origin` had filled, before it is asked again about
    /// something else (another link, another file).
    pub fn forget(&mut self, origin: CreditOrigin) {
        for field in CreditField::ALL {
            let held = self.slot(field);
            if held.as_ref().is_some_and(|held| held.origin == origin) {
                *held = None;
            }
        }
    }

    /// The link changed to `link`: what the old one filled goes, and what
    /// the new one says by itself, then the file's tags, take its place. A
    /// field the user cleared is the new link's to fill.
    pub fn follow_link(&mut self, link: Option<&SourceLink>, tags: &CreditFound) {
        self.forget(CreditOrigin::Link);
        if let Some(link) = link {
            for field in CreditField::ALL {
                if let Some(cleared) = self.slot(field)
                    && cleared.text.is_empty()
                {
                    cleared.origin = CreditOrigin::File;
                }
            }
            self.fill(CreditOrigin::Link, &link.says());
        }
        self.fill(CreditOrigin::File, tags);
    }

    /// The file changed to one with `tags`: what the old one's said, and
    /// what was said in it, goes.
    pub fn follow_file(&mut self, tags: &CreditFound) {
        self.forget(CreditOrigin::File);
        self.forget(CreditOrigin::Said);
        self.fill(CreditOrigin::File, tags);
    }
}

/// The part of a source that is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceRange {
    pub start: Duration,
    pub end: Duration,
}

impl SourceRange {
    pub fn length(&self) -> Duration {
        self.end.saturating_sub(self.start)
    }
}

/// Why a file, or a range of it, cannot be a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SourceRefusal {
    #[error("the file has no picture")]
    NoPicture,
    #[error("the video is shorter than a minute")]
    TooShort,
    #[error("a video longer than four hours needs a range")]
    RangeNeeded,
    #[error("the range ends before it starts")]
    RangeBackwards,
    #[error("the range goes past the end of the video")]
    RangeOutside,
    #[error("the range is shorter than a minute")]
    RangeTooShort,
    #[error("the range is longer than four hours")]
    RangeTooLong,
}

/// What the file holds.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceFacts {
    pub length: Duration,
    pub width: u32,
    pub height: u32,
    /// Frames per second, as a fraction.
    pub frame_rate: (u32, u32),
    pub video_codec: String,
    /// Empty when the file has no sound, with no rate and no channels.
    pub audio_codec: String,
    pub sample_rate: u32,
    pub audio_channels: u32,
}

impl SourceFacts {
    /// Checks the length alone: what the bundled ffmpeg found already has
    /// a picture.
    pub fn check(&self) -> Result<(), SourceRefusal> {
        if self.length < SHORTEST_SOURCE {
            return Err(SourceRefusal::TooShort);
        }
        Ok(())
    }

    /// The range a new source starts with: none, or the first four hours
    /// of a longer video.
    pub fn default_range(&self) -> Option<SourceRange> {
        (self.length > LONGEST_SOURCE_RANGE).then_some(SourceRange {
            start: Duration::ZERO,
            end: LONGEST_SOURCE_RANGE,
        })
    }

    /// Checks the range the user chose; `None` reads the whole video.
    pub fn check_range(&self, range: Option<SourceRange>) -> Result<(), SourceRefusal> {
        let Some(range) = range else {
            return if self.length > LONGEST_SOURCE_RANGE {
                Err(SourceRefusal::RangeNeeded)
            } else {
                Ok(())
            };
        };
        if range.end <= range.start {
            return Err(SourceRefusal::RangeBackwards);
        }
        if range.end > self.length {
            return Err(SourceRefusal::RangeOutside);
        }
        let length = range.end - range.start;
        if length < SHORTEST_SOURCE {
            return Err(SourceRefusal::RangeTooShort);
        }
        if length > LONGEST_SOURCE_RANGE {
            return Err(SourceRefusal::RangeTooLong);
        }
        Ok(())
    }
}

/// A source's file: where it is and what identifies it.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceFile {
    /// `None` for a source that came in a project package: it says what
    /// the file was, and asks for it.
    pub path: Option<PathBuf>,
    pub name: String,
    /// In bytes.
    pub size: u64,
    /// Made from the size and samples of the file, so a very large file is
    /// known in a moment.
    pub fingerprint: String,
    pub facts: SourceFacts,
    /// What the file's own tags say.
    pub tags: CreditFound,
}

/// How the fingerprint of a file the user has not given yet starts: what
/// follows is the id of the YouTube video that stands for it. No real
/// file's starts like it.
const AWAITED: &str = "youtube:";

impl SourceFile {
    /// What stands for the file of a source that only has a link so far
    /// (#716): highlights are looked for in the video at the link, and
    /// making one asks for the file. Nothing is known of it, its length
    /// included.
    pub fn awaited(video: &YouTubeVideo) -> Self {
        Self {
            path: None,
            name: video.address(),
            size: 0,
            fingerprint: format!("{AWAITED}{}", video.id()),
            facts: SourceFacts {
                length: Duration::ZERO,
                width: 0,
                height: 0,
                frame_rate: (0, 1),
                video_codec: String::new(),
                audio_codec: String::new(),
                sample_rate: 0,
                audio_channels: 0,
            },
            tags: CreditFound::default(),
        }
    }

    /// The video at the link that stands for the file, while the user has
    /// not given one.
    pub fn awaited_video(&self) -> Option<YouTubeVideo> {
        Self::video_of(&self.fingerprint)
    }

    /// The video a file's `fingerprint` stands for; `None` for a real
    /// file's.
    pub fn video_of(fingerprint: &str) -> Option<YouTubeVideo> {
        YouTubeVideo::from_id(fingerprint.strip_prefix(AWAITED)?)
    }

    pub fn is_awaited(&self) -> bool {
        self.fingerprint.starts_with(AWAITED)
    }

    /// Whether it is known to have no sound: nothing is said in it, and
    /// its highlights are the ones seen in the picture.
    pub fn is_silent(&self) -> bool {
        !self.is_awaited() && self.facts.audio_channels == 0
    }
}

/// Checks the part of a video at a link to watch. How long the video is
/// nobody knows, so only the part itself is checked.
pub fn check_link_range(range: SourceRange) -> Result<(), SourceRefusal> {
    if range.end <= range.start {
        return Err(SourceRefusal::RangeBackwards);
    }
    if range.length() < SHORTEST_SOURCE {
        return Err(SourceRefusal::RangeTooShort);
    }
    if range.length() > LONGEST_SOURCE_RANGE {
        return Err(SourceRefusal::RangeTooLong);
    }
    Ok(())
}

/// A source video.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceVideo {
    pub id: SourceVideoId,
    pub owner: ProfileId,
    /// The project it belongs to; `None` under *No project*.
    pub owner_project: Option<ProjectId>,
    /// The channel its highlights are for.
    pub channel: Option<ChannelId>,
    pub file: SourceFile,
    /// The part that is read; `None` for all of it.
    pub range: Option<SourceRange>,
    pub link: Option<SourceLink>,
    pub credit: SourceCredit,
    pub added_at: SystemTime,
    pub updated_at: SystemTime,
}

impl SourceVideo {
    /// What a list calls it: the credit's title, or the file's name.
    pub fn title(&self) -> &str {
        match self.credit.text(CreditField::Title) {
            "" => &self.file.name,
            title => title,
        }
    }

    /// The stretch of the file that is read: the range, or all of it. Of a
    /// video at a link, whose length nobody knows, the first hour.
    pub fn stretch(&self) -> SourceRange {
        self.range.unwrap_or(SourceRange {
            start: Duration::ZERO,
            end: if self.file.is_awaited() {
                FIRST_WATCHED
            } else {
                self.file.facts.length
            },
        })
    }

    /// All of the video, for the ends of a highlight to move in. One at a
    /// link has no end Bardo knows: two days stand for it, longer than
    /// any.
    pub fn whole(&self) -> SourceRange {
        SourceRange {
            start: Duration::ZERO,
            end: if self.file.is_awaited() {
                Duration::from_secs(48 * 60 * 60)
            } else {
                self.file.facts.length
            },
        }
    }

    /// Takes the `file` its link stood for, which starts `later`
    /// milliseconds after the video at the link does. The range goes with
    /// the difference, or back to what a new source starts with when the
    /// file does not hold it.
    pub fn take_awaited_file(&mut self, file: SourceFile, later: i64) {
        self.range = self.range.map(|range| SourceRange {
            start: shifted(range.start, later),
            end: shifted(range.end, later).min(file.facts.length),
        });
        self.replace_file(file);
    }

    /// Takes `file` in place of the one it had. The credit follows the new
    /// file's tags, and a range that no longer fits goes back to what a
    /// new source starts with. Returns whether the range changed.
    pub fn replace_file(&mut self, file: SourceFile) -> bool {
        if file.fingerprint != self.file.fingerprint {
            self.credit.follow_file(&file.tags);
        }
        let before = self.range;
        if file.facts.check_range(self.range).is_err() {
            self.range = file.facts.default_range();
        }
        self.file = file;
        self.range != before
    }
}

/// Keeps source videos.
pub trait SourceVideoRepository: Send + Sync {
    /// Adds the source, or saves it whole. Whose it is never changes.
    fn save_source_video(&self, source: &SourceVideo) -> Result<(), RepositoryError>;

    fn source_video(&self, id: SourceVideoId) -> Result<Option<SourceVideo>, RepositoryError>;

    /// The sources of `project`, or those of *No project*, the newest
    /// first.
    fn source_videos(
        &self,
        owner: ProfileId,
        project: Option<ProjectId>,
    ) -> Result<Vec<SourceVideo>, RepositoryError>;

    /// Fills the credit of the source with what is said in its file, as
    /// [`SourceCredit::fill`] does, and leaves the rest of it as it is.
    /// Nothing changes once the source is gone or has another file.
    fn fill_said_credit(
        &self,
        id: SourceVideoId,
        fingerprint: &str,
        found: &CreditFound,
    ) -> Result<(), RepositoryError>;

    /// Saves `source`, which was given the file its link stood for, and
    /// puts each of its highlights where it is in that file, which starts
    /// `later` milliseconds after the link does ([`crate::moved_to_file`]).
    /// One the file does not hold goes; how many did is returned. All or
    /// nothing, and `None` with nothing changed once the source is gone or
    /// its file is not the one with the fingerprint `awaited` any more.
    fn give_awaited_file(
        &self,
        source: &SourceVideo,
        awaited: &str,
        later: i64,
    ) -> Result<Option<usize>, RepositoryError>;

    /// Removes the record. The file is not Bardo's to touch.
    fn delete_source_video(&self, id: SourceVideoId) -> Result<(), RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(author: &str, title: &str, address: &str) -> CreditFound {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        CreditFound {
            author: some(author),
            title: some(title),
            address: some(address),
        }
    }

    fn held(credit: &SourceCredit, field: CreditField) -> Option<(&str, CreditOrigin)> {
        credit
            .get(field)
            .map(|held| (held.text.as_str(), held.origin))
    }

    fn facts(length: u64) -> SourceFacts {
        SourceFacts {
            length: Duration::from_secs(length),
            width: 1920,
            height: 1080,
            frame_rate: (30, 1),
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            sample_rate: 48_000,
            audio_channels: 2,
        }
    }

    fn range(start: u64, end: u64) -> Option<SourceRange> {
        Some(SourceRange {
            start: Duration::from_secs(start),
            end: Duration::from_secs(end),
        })
    }

    #[test]
    fn the_link_counts_before_the_file_whichever_comes_first() {
        let link = found("Someone", "A talk", "https://example.com/a");
        let file = found("Tagged", "Tagged title", "https://example.com/b");
        for link_first in [true, false] {
            let mut credit = SourceCredit::default();
            if link_first {
                credit.fill(CreditOrigin::Link, &link);
                credit.fill(CreditOrigin::File, &file);
            } else {
                credit.fill(CreditOrigin::File, &file);
                credit.fill(CreditOrigin::Link, &link);
            }
            assert_eq!(
                held(&credit, CreditField::Author),
                Some(("Someone", CreditOrigin::Link))
            );
        }
    }

    #[test]
    fn each_field_is_filled_on_its_own() {
        // X answers with no title; the file may know it.
        let mut credit = SourceCredit::default();
        credit.fill(CreditOrigin::Link, &found("Someone", "", ""));
        credit.fill(CreditOrigin::File, &found("Tagged", "A talk", ""));
        credit.fill(CreditOrigin::Said, &found("Heard", "Heard title", ""));
        assert_eq!(
            held(&credit, CreditField::Author),
            Some(("Someone", CreditOrigin::Link))
        );
        assert_eq!(
            held(&credit, CreditField::Title),
            Some(("A talk", CreditOrigin::File))
        );
        assert_eq!(held(&credit, CreditField::Address), None);
    }

    #[test]
    fn what_the_user_typed_is_never_overwritten() {
        let mut credit = SourceCredit::default();
        credit.type_in(CreditField::Author, "  The right\nperson ");
        let link = SourceLink::parse("https://vimeo.com/1").unwrap();
        credit.fill(CreditOrigin::Link, &found("Wrong", "Title", ""));
        credit.follow_link(Some(&link), &found("Tagged", "", ""));
        credit.follow_file(&found("Tagged", "", ""));
        assert_eq!(
            held(&credit, CreditField::Author),
            Some(("The right person", CreditOrigin::Typed))
        );
    }

    #[test]
    fn what_the_user_cleared_stays_out_until_another_link() {
        let found = |author: &str| CreditFound {
            author: Some(author.into()),
            ..CreditFound::default()
        };
        let mut credit = SourceCredit::default();
        credit.fill(CreditOrigin::File, &found("Encoder 5"));
        credit.type_in(CreditField::Author, "");
        assert!(credit.is_empty());
        assert_eq!(credit.get(CreditField::Author), None);
        // Neither the file, nor the answer about the link that was there.
        credit.fill(CreditOrigin::File, &found("Encoder 5"));
        credit.fill(CreditOrigin::Link, &found("Someone"));
        assert!(credit.is_empty());

        // It reads back as cleared.
        let held = credit.stored(CreditField::Author).unwrap().clone();
        let mut again = SourceCredit::default();
        again.restore(CreditField::Author, &held.text, held.origin);
        assert_eq!(again, credit);

        // Another link says who made it; the file still does not.
        let link = SourceLink::parse("https://vimeo.com/2").unwrap();
        credit.follow_link(Some(&link), &found("Encoder 5"));
        assert_eq!(credit.text(CreditField::Author), "");
        credit.fill(CreditOrigin::Link, &found("Someone"));
        assert_eq!(credit.text(CreditField::Author), "Someone");
        // A field nothing ever filled is not one the user cleared.
        let mut empty = SourceCredit::default();
        empty.type_in(CreditField::Title, " ");
        assert_eq!(empty, SourceCredit::default());
    }

    #[test]
    fn saving_a_field_as_it_was_keeps_where_it_came_from() {
        let mut credit = SourceCredit::default();
        credit.fill(CreditOrigin::Link, &found("Someone", "", ""));
        credit.type_in(CreditField::Author, "Someone");
        assert_eq!(
            held(&credit, CreditField::Author),
            Some(("Someone", CreditOrigin::Link))
        );
        credit.type_in(CreditField::Author, " ");
        assert_eq!(held(&credit, CreditField::Author), None);
        assert!(credit.is_empty());
    }

    #[test]
    fn another_link_takes_the_old_ones_answers_away() {
        let mut credit = SourceCredit::default();
        credit.fill(
            CreditOrigin::Link,
            &found("First", "First title", "https://vimeo.com/1"),
        );
        let second = SourceLink::parse("https://vimeo.com/2").unwrap();
        credit.follow_link(Some(&second), &found("", "Tagged title", ""));
        assert_eq!(held(&credit, CreditField::Author), None);
        assert_eq!(
            held(&credit, CreditField::Title),
            Some(("Tagged title", CreditOrigin::File))
        );
        assert_eq!(
            held(&credit, CreditField::Address),
            Some(("https://vimeo.com/2", CreditOrigin::Link))
        );
        credit.follow_link(None, &CreditFound::default());
        assert_eq!(held(&credit, CreditField::Address), None);
    }

    #[test]
    fn a_credit_is_one_line_of_plain_text() {
        let mut credit = SourceCredit::default();
        let long = "a".repeat(MAX_CREDIT_CHARS + 10);
        credit.fill(
            CreditOrigin::Link,
            &found("Some\u{202e}\u{7}one\r\n  else", &long, "\u{0}"),
        );
        assert_eq!(credit.text(CreditField::Author), "Some one else");
        assert_eq!(
            credit.text(CreditField::Title).chars().count(),
            MAX_CREDIT_CHARS
        );
        assert_eq!(credit.get(CreditField::Address), None);
    }

    #[test]
    fn origins_read_back_from_their_codes() {
        for origin in CreditOrigin::ALL {
            assert_eq!(CreditOrigin::from_code(origin.code()), Some(origin));
        }
        assert_eq!(CreditOrigin::from_code("other"), None);
    }

    #[test]
    fn a_video_lasts_at_least_a_minute() {
        assert_eq!(facts(59).check(), Err(SourceRefusal::TooShort));
        assert_eq!(facts(60).check(), Ok(()));
    }

    #[test]
    fn a_range_fits_the_video_and_the_limits() {
        const HOUR: u64 = 3600;
        let short = facts(2 * HOUR);
        assert_eq!(short.default_range(), None);
        assert_eq!(short.check_range(None), Ok(()));
        assert_eq!(short.check_range(range(60, 120)), Ok(()));
        assert_eq!(
            short.check_range(range(120, 60)),
            Err(SourceRefusal::RangeBackwards)
        );
        assert_eq!(
            short.check_range(range(60, 60)),
            Err(SourceRefusal::RangeBackwards)
        );
        assert_eq!(
            short.check_range(range(60, 2 * HOUR + 1)),
            Err(SourceRefusal::RangeOutside)
        );
        assert_eq!(
            short.check_range(range(60, 119)),
            Err(SourceRefusal::RangeTooShort)
        );
        let long = facts(5 * HOUR);
        assert_eq!(long.check_range(None), Err(SourceRefusal::RangeNeeded));
        assert_eq!(long.default_range(), range(0, 4 * HOUR));
        assert_eq!(long.check_range(long.default_range()), Ok(()));
        assert_eq!(long.check_range(range(HOUR, 5 * HOUR)), Ok(()));
        assert_eq!(
            long.check_range(range(HOUR - 1, 5 * HOUR)),
            Err(SourceRefusal::RangeTooLong)
        );
    }

    #[test]
    fn another_file_brings_its_tags_and_a_range_that_fits() {
        let now = SystemTime::UNIX_EPOCH;
        let file = |length: u64, title: &str| SourceFile {
            path: Some(PathBuf::from("/videos/a.mp4")),
            name: "a.mp4".into(),
            size: 5,
            fingerprint: format!("{length} {title}"),
            facts: facts(length),
            tags: found("", title, ""),
        };
        let mut source = SourceVideo {
            id: SourceVideoId::new(),
            owner: ProfileId::new(),
            owner_project: None,
            channel: None,
            file: file(3600, "Old"),
            range: range(600, 3000),
            link: None,
            credit: SourceCredit::default(),
            added_at: now,
            updated_at: now,
        };
        assert_eq!(source.title(), "a.mp4");
        source.credit.follow_file(&source.file.tags.clone());
        assert_eq!(source.title(), "Old");
        // The same file, found again, brings back nothing the user cleared.
        let mut cleared = source.clone();
        cleared.credit.type_in(CreditField::Title, "");
        assert!(!cleared.replace_file(file(3600, "Old")));
        assert_eq!(cleared.title(), "a.mp4");
        assert!(!source.replace_file(file(3600, "New")));
        assert_eq!(source.title(), "New");
        assert_eq!(source.range, range(600, 3000));
        assert!(source.replace_file(file(1200, "")));
        assert_eq!(source.range, None);
        assert_eq!(source.title(), "a.mp4");
    }

    fn at_a_link(range: Option<SourceRange>) -> SourceVideo {
        let link = SourceLink::parse("https://youtu.be/dQw4w9WgXcQ").unwrap();
        let video = YouTubeVideo::parse(link.address()).unwrap();
        let now = SystemTime::UNIX_EPOCH;
        SourceVideo {
            id: SourceVideoId::new(),
            owner: ProfileId::new(),
            owner_project: None,
            channel: None,
            file: SourceFile::awaited(&video),
            range,
            link: Some(link),
            credit: SourceCredit::default(),
            added_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn a_link_stands_for_the_file_until_it_is_given() {
        let mut source = at_a_link(range(600, 3000));
        assert!(source.file.is_awaited());
        assert_eq!(source.file.awaited_video().unwrap().id(), "dQw4w9WgXcQ");
        assert_eq!(Some(source.stretch()), range(600, 3000));
        assert_eq!(Some(at_a_link(None).stretch()), range(0, 3600));

        let given = SourceFile {
            path: Some("/v/a.mp4".into()),
            name: "a.mp4".into(),
            size: 1,
            fingerprint: "abc".into(),
            facts: facts(2500),
            tags: found("", "", ""),
        };
        assert!(!given.is_awaited());
        assert_eq!(given.awaited_video(), None);
        // The file starts a minute after the link does, and ends sooner.
        source.take_awaited_file(given.clone(), 60_000);
        assert_eq!(source.range, range(540, 2500));
        assert_eq!(source.file, given);
        // One that does not hold the part watched is read whole.
        let mut source = at_a_link(range(600, 3000));
        source.take_awaited_file(
            SourceFile {
                facts: facts(300),
                ..given
            },
            0,
        );
        assert_eq!(source.range, None);
    }

    #[test]
    fn the_part_of_a_link_to_watch_is_checked_with_no_length_known() {
        let check = |start, end| check_link_range(range(start, end).unwrap());
        assert_eq!(check(0, 60), Ok(()));
        assert_eq!(check(100_000, 114_400), Ok(()));
        assert_eq!(check(60, 60), Err(SourceRefusal::RangeBackwards));
        assert_eq!(check(0, 59), Err(SourceRefusal::RangeTooShort));
        assert_eq!(check(0, 14_401), Err(SourceRefusal::RangeTooLong));
    }
}
