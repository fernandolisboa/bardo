//! Source videos (#705, `docs/spec/highlights.md`, ADR-0065): the long
//! videos the user brings to take highlights from, listed on *Highlights*
//! for the open project and for *No project*.
//!
//! The file stays where it is: a [`SourceWorker`] reads what it holds on a
//! background thread, and Bardo keeps where it is and what identifies it.
//! The credit is a [`SourceVideoForm`]'s to work out, field by field: the
//! link counts before the file's tags, and what the user typed is never
//! overwritten. A link's network is asked only from [`SourceVideoForm::set_link`],
//! which says when: a link the user has just given, of a network Bardo
//! knows.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ChannelId, CreditField, CreditFound, CreditLookup, CreditOrigin, FINDING_WINDOW,
    HighlightState, LookupError, ProjectId, RepositoryError, SourceCredit, SourceFacts, SourceFile,
    SourceLink, SourceRange, SourceRefusal, SourceVideo, SourceVideoId, YouTubeVideo,
    check_link_range,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::MediaError;

use crate::readings::SourceReadingState;
use crate::style_learning::excerpt_start;
use crate::{AppError, Bardo, Text};

/// Why a source video was not read, saved or found.
#[derive(Debug, thiserror::Error)]
pub enum SourceVideoError {
    #[error("source video not found")]
    NotFound,
    /// Neither a project nor *No project* is open.
    #[error("no project open")]
    NoProject,
    #[error("no file chosen")]
    NoFile,
    /// The file is gone, or cannot be opened.
    #[error("the file cannot be read: {0}")]
    Unreadable(String),
    #[error("not a video: {0}")]
    NotAVideo(String),
    /// The media sidecar is not there.
    #[error("the media tools are missing")]
    NoMediaTools,
    #[error(transparent)]
    Refused(#[from] SourceRefusal),
    /// A time of the range is not one.
    #[error("the range's times cannot be read")]
    RangeTimes,
    /// The link is no web address.
    #[error("the link is no web address")]
    Link,
    /// The channel is gone, or another project's.
    #[error("channel not found")]
    ChannelNotFound,
    /// *Locate…* found a file that is not the one the source had.
    #[error("another file")]
    AnotherFile,
    /// The link of a source with no file yet leads to another video now,
    /// and highlights were found at the old one.
    #[error("another video")]
    AnotherVideo {
        /// How many highlights leave with the old one, and how many of
        /// them the user kept.
        highlights: usize,
        kept: usize,
    },
    /// The source was given its file meanwhile.
    #[error("the source has a file already")]
    HasFile,
    /// Highlights are being looked for in the video at its link.
    #[error("highlights are being looked for")]
    BeingSearched,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<AppError> for SourceVideoError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Repository(error) => Self::Repository(error),
        }
    }
}

impl SourceVideoError {
    /// What the screen says.
    pub fn message(&self) -> Text {
        match self {
            Self::NotFound => Text::SourceNotFound,
            Self::NoProject => Text::SourceNoProject,
            Self::NoFile => Text::SourceNoFile,
            Self::Unreadable(_) => Text::SourceUnreadable,
            Self::NotAVideo(_) => Text::SourceNotAVideo,
            Self::NoMediaTools => Text::SourceNoMediaTools,
            Self::Refused(refusal) => match refusal {
                SourceRefusal::NoPicture => Text::SourceNoPicture,
                SourceRefusal::TooShort => Text::SourceTooShort,
                SourceRefusal::RangeNeeded => Text::SourceRangeNeeded,
                SourceRefusal::RangeBackwards => Text::SourceRangeBackwards,
                SourceRefusal::RangeOutside => Text::SourceRangeOutside,
                SourceRefusal::RangeTooShort => Text::SourceRangeTooShort,
                SourceRefusal::RangeTooLong => Text::SourceRangeTooLong,
            },
            Self::RangeTimes => Text::SourceRangeTimes,
            Self::Link => Text::SourceLinkUnreadable,
            Self::ChannelNotFound => Text::SourceChannelNotFound,
            Self::AnotherFile => Text::SourceAnotherFile,
            Self::AnotherVideo { .. } => Text::SourceOtherLinkTitle,
            Self::HasFile => Text::SourceHasFile,
            Self::BeingSearched => Text::SourceMatchBusy,
            Self::Repository(_) => Text::SourceNotSaved,
        }
    }

    /// The part of the form the problem is in, for the error to stand
    /// beside it.
    pub fn field(&self) -> Option<SourceField> {
        match self {
            Self::NoFile
            | Self::Unreadable(_)
            | Self::NotAVideo(_)
            | Self::NoMediaTools
            | Self::Refused(SourceRefusal::NoPicture | SourceRefusal::TooShort) => {
                Some(SourceField::File)
            }
            Self::Refused(_) | Self::RangeTimes => Some(SourceField::Range),
            Self::Link => Some(SourceField::Link),
            Self::ChannelNotFound => Some(SourceField::Channel),
            _ => None,
        }
    }
}

/// A part of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceField {
    File,
    Range,
    Link,
    Channel,
}

/// What the form says when a link's network did not answer who made the
/// video. Nothing waits on it.
pub fn lookup_message(error: &LookupError) -> Text {
    match error {
        LookupError::NotAsked => Text::SourceLinkOther,
        LookupError::Refused(_) => Text::SourceLinkRefused,
        LookupError::Wait => Text::SourceLinkWait,
        LookupError::Unreachable(_) => Text::SourceLinkUnreachable,
        LookupError::Answer(_) => Text::SourceLinkAnswer,
    }
}

/// Where a field of the credit came from, as the form says beside it.
pub fn origin_text(origin: CreditOrigin) -> Text {
    match origin {
        CreditOrigin::Link => Text::SourceFromLink,
        CreditOrigin::File => Text::SourceFromFile,
        CreditOrigin::Said => Text::SourceFromSaid,
        CreditOrigin::Typed => Text::SourceTyped,
    }
}

/// Reads files and asks about links off the interface thread: a handle a
/// background task owns.
#[derive(Clone)]
pub struct SourceWorker {
    media: Arc<dyn MediaEngine>,
    lookup: Arc<dyn CreditLookup>,
}

impl SourceWorker {
    /// What the file at `path` is, when it can be a source. Reads its
    /// headers and samples of it, never the whole of it, and changes
    /// nothing.
    pub fn inspect(&self, path: &Path) -> Result<SourceFile, SourceVideoError> {
        let unreadable = |error: std::io::Error| SourceVideoError::Unreadable(error.to_string());
        if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
            return Err(SourceVideoError::NotAVideo("not a file".into()));
        }
        let (info, tags) = self.media.probe_tagged(path).map_err(|error| match error {
            MediaError::NotFound { .. } => SourceVideoError::NoMediaTools,
            // What the tools say names the file, and errors reach the log,
            // which the user may share: where their files are stays out.
            error => SourceVideoError::NotAVideo(
                error
                    .to_string()
                    .replace(&*path.to_string_lossy(), "the file"),
            ),
        })?;
        let video = info.video.ok_or(SourceRefusal::NoPicture)?;
        // A picture has no length.
        if info.duration.is_zero() {
            return Err(SourceVideoError::NotAVideo("no moving picture".into()));
        }
        // With no sound its moments are found by the picture (#716).
        let (audio_codec, sample_rate, audio_channels) = info
            .audio
            .map(|audio| (audio.codec, audio.sample_rate, audio.channels))
            .unwrap_or_default();
        let facts = SourceFacts {
            length: info.duration,
            width: video.width,
            height: video.height,
            frame_rate: video.frame_rate,
            video_codec: video.codec,
            audio_codec,
            sample_rate,
            audio_channels,
        };
        facts.check()?;
        let known = bardo_media::fingerprint(path).map_err(unreadable)?;
        Ok(SourceFile {
            path: Some(path.to_owned()),
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size: known.size,
            fingerprint: known.code,
            facts,
            tags: CreditFound {
                author: tags.artist,
                title: tags.title,
                // Rebuilt as a pasted link is.
                address: tags
                    .address
                    .and_then(|address| SourceLink::parse(&address))
                    .map(|link| link.address().to_owned()),
            },
        })
    }

    /// Asks the link's network who made the video.
    pub fn look_up(&self, link: &SourceLink) -> Result<CreditFound, LookupError> {
        self.lookup.look_up(link)
    }

    /// Whether a source's file is not where it was. A disk that does not
    /// answer takes its time.
    pub fn is_missing(&self, path: Option<&Path>) -> bool {
        !path.is_some_and(Path::is_file)
    }
}

/// A source video as the list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceVideoRow {
    pub id: SourceVideoId,
    /// The credit's title, or the file's name.
    pub title: String,
    /// Whom it is credited to; empty when nobody is yet.
    pub author: String,
    /// Whether the credit says anything at all.
    pub credited: bool,
    pub length: Duration,
    /// It only has a link so far: its length is not known, and making a
    /// highlight asks for the file.
    pub awaits_file: bool,
    /// Its file has no sound: there are no words in it to read.
    pub silent: bool,
    /// Where the file was last known to be.
    pub path: Option<PathBuf>,
    /// How far its range is read (#706).
    pub reading: SourceReadingState,
    /// Highlights are being looked for in it (#707).
    pub finding: bool,
    /// How many suggested highlights wait for the user.
    pub suggested: usize,
}

impl SourceVideoRow {
    /// The moment of the video its miniature shows: past an opening's
    /// black or title card.
    pub fn miniature_at(&self) -> Duration {
        miniature_at(self.length)
    }
}

pub(crate) fn miniature_at(length: Duration) -> Duration {
    (length / 10).min(Duration::from_secs(5 * 60))
}

/// A source video being added or changed: what its form holds, and how
/// its credit follows the file and the link.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceVideoForm {
    id: Option<SourceVideoId>,
    file: Option<SourceFile>,
    pub channel: Option<ChannelId>,
    /// `h:mm:ss`, as typed; both empty for the whole video.
    pub range_start: String,
    pub range_end: String,
    link_text: String,
    link: Option<SourceLink>,
    credit: SourceCredit,
    /// The user was told that the highlights found at the old link leave.
    another_video: bool,
}

impl SourceVideoForm {
    fn of(source: SourceVideo) -> Self {
        let (range_start, range_end) = range_text(source.range);
        Self {
            id: Some(source.id),
            file: Some(source.file).filter(|file| !file.is_awaited()),
            channel: source.channel,
            range_start,
            range_end,
            link_text: source
                .link
                .as_ref()
                .map(|link| link.address().to_owned())
                .unwrap_or_default(),
            link: source.link,
            credit: source.credit,
            another_video: false,
        }
    }

    /// Saves it although its link leads to another video now: the
    /// highlights found at the old one leave.
    pub fn accept_another_video(&mut self) {
        self.another_video = true;
    }

    /// The source it changes; `None` for a new one.
    pub fn id(&self) -> Option<SourceVideoId> {
        self.id
    }

    pub fn file(&self) -> Option<&SourceFile> {
        self.file.as_ref()
    }

    pub fn link_text(&self) -> &str {
        &self.link_text
    }

    pub fn link(&self) -> Option<&SourceLink> {
        self.link.as_ref()
    }

    /// Whether the text in the link's field is no web address.
    pub fn link_unreadable(&self) -> bool {
        self.link.is_none() && !self.link_text.trim().is_empty()
    }

    pub fn credit(&self) -> &SourceCredit {
        &self.credit
    }

    /// Takes the file the user chose: its tags fill what the link does
    /// not, and a video longer than four hours starts with a range.
    pub fn set_file(&mut self, file: SourceFile) {
        // The same file, found again, has nothing new to say.
        if self.file.as_ref().map(|file| &file.fingerprint) != Some(&file.fingerprint) {
            self.credit.follow_file(&file.tags);
        }
        let kept = parse_range(&self.range_start, &self.range_end, &file.facts)
            .is_ok_and(|range| file.facts.check_range(range).is_ok());
        if !kept {
            (self.range_start, self.range_end) = range_text(file.facts.default_range());
        }
        self.file = Some(file);
    }

    /// Takes the text of the link's field. What the link before it filled
    /// goes; the link's address becomes the credit's. Returns the link to
    /// ask about: a new one, of a network that says who made a video.
    pub fn set_link(&mut self, text: &str) -> Option<SourceLink> {
        self.link_text = text.to_owned();
        let link = SourceLink::parse(text);
        if link == self.link {
            return None;
        }
        let tags = self
            .file
            .as_ref()
            .map(|file| file.tags.clone())
            .unwrap_or_default();
        self.credit.follow_link(link.as_ref(), &tags);
        self.link = link.clone();
        link.filter(|link| link.network().is_some())
    }

    /// Takes in what the network said of `link`. An answer about a link
    /// that is no longer the form's is left out. Returns whether it was
    /// taken.
    pub fn answered(&mut self, link: &SourceLink, found: &CreditFound) -> bool {
        if self.link.as_ref() != Some(link) {
            return false;
        }
        self.credit.fill(CreditOrigin::Link, found);
        true
    }

    /// The user's text for a field of the credit.
    pub fn type_credit(&mut self, field: CreditField, text: &str) {
        self.credit.type_in(field, text);
    }

    /// The YouTube video that can stand for the file: its link's, while no
    /// file is chosen.
    pub fn awaited_video(&self) -> Option<YouTubeVideo> {
        if self.file.is_some() {
            return None;
        }
        YouTubeVideo::parse(self.link.as_ref()?.address())
    }

    /// The range to read of `file`; `None` for the whole video, or for the
    /// first hour of one at a link.
    fn range(&self, file: &SourceFile) -> Result<Option<SourceRange>, SourceVideoError> {
        if file.is_awaited() {
            return parse_link_range(&self.range_start, &self.range_end);
        }
        let range = parse_range(&self.range_start, &self.range_end, &file.facts)?;
        file.facts.check_range(range)?;
        Ok(range)
    }
}

/// A range as the form's two fields hold it.
fn range_text(range: Option<SourceRange>) -> (String, String) {
    range.map_or_else(Default::default, |range| {
        (long_clock(range.start), long_clock(range.end))
    })
}

/// `h:mm:ss`.
fn long_clock(at: Duration) -> String {
    let seconds = at.as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The range typed in the form's two fields, for a video with `facts`. An
/// empty start is the video's, and an empty end too.
fn parse_range(
    start: &str,
    end: &str,
    facts: &SourceFacts,
) -> Result<Option<SourceRange>, SourceVideoError> {
    if start.trim().is_empty() && end.trim().is_empty() {
        return Ok(None);
    }
    let length = facts.length;
    let start = excerpt_start(start).ok_or(SourceVideoError::RangeTimes)?;
    let until = |end: Duration| {
        let whole = start.is_zero() && end == length;
        (!whole).then_some(SourceRange { start, end })
    };
    if end.trim().is_empty() {
        return Ok(until(length));
    }
    let end = excerpt_start(end).ok_or(SourceVideoError::RangeTimes)?;
    // The length shows in whole seconds, so its last one, or the one it is
    // rounded up to, is the video's end; unless the part of a second past
    // it is what makes the range too long.
    if end.abs_diff(length) < Duration::from_secs(1)
        && let to_the_end = until(length)
        && (end > length || facts.check_range(to_the_end).is_ok())
    {
        return Ok(to_the_end);
    }
    Ok(until(end))
}

/// The part of a video at a link typed in the form's two fields. Its length
/// is not known: an empty end is an hour after the start.
fn parse_link_range(start: &str, end: &str) -> Result<Option<SourceRange>, SourceVideoError> {
    if start.trim().is_empty() && end.trim().is_empty() {
        return Ok(None);
    }
    let time = |text: &str| excerpt_start(text).ok_or(SourceVideoError::RangeTimes);
    let start = time(start)?;
    let end = if end.trim().is_empty() {
        start + FINDING_WINDOW
    } else {
        time(end)?
    };
    let range = SourceRange { start, end };
    check_link_range(range)?;
    Ok(Some(range))
}

/// What *Locate…* did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Located {
    /// The range no longer fitted the other file and went back to what a
    /// new source starts with.
    pub range_changed: bool,
}

impl Bardo {
    /// The project new sources belong to: the open one, or none under *No
    /// project*.
    fn source_place(&self) -> Result<Option<ProjectId>, SourceVideoError> {
        match self.open_project_id()? {
            Some(project) => Ok(Some(project)),
            None if self.loose_open() => Ok(None),
            None => Err(SourceVideoError::NoProject),
        }
    }

    pub(crate) fn own_source(&self, id: SourceVideoId) -> Result<SourceVideo, SourceVideoError> {
        self.source_videos
            .source_video(id)?
            .filter(|source| source.owner == self.profile.id)
            .ok_or(SourceVideoError::NotFound)
    }

    /// The source videos of the open project, or of *No project*, the
    /// newest first. Empty while neither is open.
    pub fn source_videos(&self) -> Result<Vec<SourceVideoRow>, SourceVideoError> {
        let place = match self.source_place() {
            Ok(place) => place,
            Err(SourceVideoError::NoProject) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let sources = self.source_videos.source_videos(self.profile.id, place)?;
        let readings = self.reading_states(&sources)?;
        let suggested = self.highlights.suggested_highlights(self.profile.id)?;
        let searched = self.sources_being_searched();
        Ok(sources
            .into_iter()
            .zip(readings)
            .map(|(source, reading)| SourceVideoRow {
                id: source.id,
                title: source.title().to_owned(),
                author: source.credit.text(CreditField::Author).to_owned(),
                credited: !source.credit.is_empty(),
                length: source.file.facts.length,
                awaits_file: source.file.is_awaited(),
                silent: source.file.is_silent(),
                path: source.file.path,
                reading,
                finding: searched.contains(&source.id.to_string()),
                suggested: suggested.get(&source.id).copied().unwrap_or_default(),
            })
            .collect())
    }

    /// The channels a source's highlights may be for: the open project's.
    /// None under *No project*.
    pub fn source_channels(&self) -> Result<Vec<(ChannelId, String)>, SourceVideoError> {
        Ok(self
            .channels()?
            .into_iter()
            .map(|channel| (channel.id, channel.details.name().to_owned()))
            .collect())
    }

    /// An empty form. A project with one channel starts with it.
    pub fn new_source_video(&self) -> SourceVideoForm {
        let channels = self.source_channels().unwrap_or_default();
        SourceVideoForm {
            channel: match &channels[..] {
                [(only, _)] => Some(*only),
                _ => None,
            },
            ..SourceVideoForm::default()
        }
    }

    /// The form of a source as it is saved.
    pub fn source_video_form(
        &self,
        id: SourceVideoId,
    ) -> Result<SourceVideoForm, SourceVideoError> {
        let mut source = self.own_source(id)?;
        // A channel may have moved to another project since.
        if let Some(channel) = source.channel
            && !self
                .channels
                .get(channel)?
                .is_some_and(|channel| Some(channel.project) == source.owner_project)
        {
            source.channel = None;
        }
        Ok(SourceVideoForm::of(source))
    }

    /// Saves what the form holds: a new source in the open project or
    /// *No project*, or the one it changes. Asks no network anything, and
    /// never touches the file. A YouTube link stands for the file while
    /// there is none. A source that had only its link takes the form's file
    /// as one that starts where the link does: with highlights to move,
    /// hold it against the link first ([`Bardo::match_source_file`]).
    pub fn save_source_video(
        &mut self,
        form: &SourceVideoForm,
    ) -> Result<SourceVideoId, SourceVideoError> {
        if form.link_unreadable() {
            return Err(SourceVideoError::Link);
        }
        let file = form
            .file
            .clone()
            .or_else(|| Some(SourceFile::awaited(&form.awaited_video()?)))
            .ok_or(SourceVideoError::NoFile)?;
        let range = form.range(&file)?;
        let now = SystemTime::now();
        let mut source = match form.id {
            Some(id) => self.own_source(id)?,
            None => SourceVideo {
                id: SourceVideoId::new(),
                owner: self.profile.id,
                owner_project: self.source_place()?,
                channel: None,
                file: file.clone(),
                range: None,
                link: None,
                credit: SourceCredit::default(),
                added_at: now,
                updated_at: now,
            },
        };
        if let Some(channel) = form.channel
            && !self
                .channels
                .get(channel)?
                .is_some_and(|channel| Some(channel.project) == source.owner_project)
        {
            return Err(SourceVideoError::ChannelNotFound);
        }
        if source.file.is_awaited()
            && file.is_awaited()
            && file.fingerprint != source.file.fingerprint
            && !form.another_video
        {
            let held = self.highlights.highlights(source.id)?;
            let kept = held
                .iter()
                .filter(|highlight| highlight.state == HighlightState::Kept)
                .count();
            if !held.is_empty() {
                return Err(SourceVideoError::AnotherVideo {
                    highlights: held.len(),
                    kept,
                });
            }
        }
        if source.file.is_awaited() && !file.is_awaited() {
            self.give_file(source.id, file.clone(), 0)?;
            source = self.own_source(source.id)?;
        }
        let before = std::mem::replace(&mut source.file, file).fingerprint;
        source.channel = form.channel;
        source.range = range;
        source.link = form.link.clone();
        let credited = std::mem::replace(&mut source.credit, form.credit.clone());
        if source.file.fingerprint == before {
            // A search may have heard whom the video is by while the form
            // was open: what the form left empty keeps it.
            source.credit.fill(CreditOrigin::Said, &credited.said());
        }
        source.updated_at = now;
        self.source_videos.save_source_video(&source)?;
        if source.file.fingerprint != before {
            self.stop_reading(source.id, &before);
            self.stop_finding(source.id);
        }
        Ok(source.id)
    }

    /// Fills the credit of a saved source with what the network said of
    /// `link`, asked before the source was saved. Nothing changes when the
    /// source has another link by now. Returns whether it was filled.
    pub fn credit_answered(
        &mut self,
        id: SourceVideoId,
        link: &SourceLink,
        found: &CreditFound,
    ) -> Result<bool, SourceVideoError> {
        let mut source = self.own_source(id)?;
        if source.link.as_ref() != Some(link) {
            return Ok(false);
        }
        let before = source.credit.clone();
        source.credit.fill(CreditOrigin::Link, found);
        if source.credit == before {
            return Ok(false);
        }
        source.updated_at = SystemTime::now();
        self.source_videos.save_source_video(&source)?;
        Ok(true)
    }

    /// Takes `file` as the source's: the one it had, wherever it is now.
    /// Another file is taken only when the user `accepts` it after the
    /// warning.
    pub fn locate_source_video(
        &mut self,
        id: SourceVideoId,
        file: SourceFile,
        accepts: bool,
    ) -> Result<Located, SourceVideoError> {
        let mut source = self.own_source(id)?;
        if source.file.is_awaited() {
            self.give_file(id, file, 0)?;
            return Ok(Located {
                range_changed: false,
            });
        }
        let before = source.file.fingerprint.clone();
        let range_changed = if file.fingerprint == source.file.fingerprint {
            source.file.path = file.path;
            source.file.name = file.name;
            false
        } else if accepts {
            source.replace_file(file)
        } else {
            return Err(SourceVideoError::AnotherFile);
        };
        source.updated_at = SystemTime::now();
        self.source_videos.save_source_video(&source)?;
        if source.file.fingerprint != before {
            self.stop_reading(id, &before);
            self.stop_finding(id);
        }
        Ok(Located { range_changed })
    }

    /// Removes the source from Bardo, and what was read of its file unless
    /// another source has it. The file stays as it is.
    pub fn remove_source_video(&mut self, id: SourceVideoId) -> Result<(), SourceVideoError> {
        let source = self.own_source(id)?;
        self.source_videos.delete_source_video(id)?;
        self.stop_reading(id, &source.file.fingerprint);
        self.stop_finding(id);
        Ok(())
    }

    /// A handle that reads files and asks about links on a background
    /// thread.
    pub fn source_worker(&self) -> SourceWorker {
        SourceWorker {
            media: Arc::clone(&self.media),
            lookup: Arc::clone(&self.credit_lookup),
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! A network that answers from memory.

    use std::sync::Mutex;

    use super::*;

    /// Answers every link with `answer`, or says it has no connection.
    #[derive(Default)]
    pub(crate) struct FakeLookup {
        pub(crate) answer: Mutex<Option<CreditFound>>,
        pub(crate) asked: Mutex<Vec<String>>,
    }

    impl CreditLookup for FakeLookup {
        fn look_up(&self, link: &SourceLink) -> Result<CreditFound, LookupError> {
            self.asked.lock().unwrap().push(link.address().to_owned());
            self.answer
                .lock()
                .unwrap()
                .clone()
                .ok_or_else(|| LookupError::Unreachable("no connection".into()))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
