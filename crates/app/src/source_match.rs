//! Giving a source its file (#716, `docs/spec/highlights.md`, *Moments
//! seen, not said*). A source that came as a link has highlights timed on
//! the video at the link; the file the user has may start earlier or later.
//! Before the file is the source's, one moment is played in it, and the user
//! says where in the file it starts: every highlight then moves by the same
//! difference.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    HighlightId, HighlightState, SourceFile, SourceRange, SourceVideoId, YouTubeVideo,
    moved_to_file, shifted,
};

use crate::control_videos::ControlPlayer;
use crate::jobs::work::Work;
use crate::source_videos::SourceVideoError;
use crate::style_learning::excerpt_start;
use crate::{Bardo, Text};

/// A file held against the video at a source's link: nothing is saved
/// until it is taken ([`Bardo::take_matched_file`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceMatch {
    source: SourceVideoId,
    video: YouTubeVideo,
    file: SourceFile,
    /// The moment that is played in the file, and its title.
    moment: SourceRange,
    title: String,
    /// The highlights that go along, the moment too.
    others: Vec<SourceRange>,
    /// How long after the link the file starts, in milliseconds.
    later: i64,
}

fn signed(at: Duration) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

impl SourceMatch {
    pub fn source(&self) -> SourceVideoId {
        self.source
    }

    pub fn file(&self) -> &SourceFile {
        &self.file
    }

    /// The moment's title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Where the moment starts in the video at the link.
    pub fn at_link(&self) -> Duration {
        self.moment.start
    }

    /// The moment in the video at the link, for the user's browser.
    pub fn address(&self) -> String {
        self.video.address_at(self.moment.start)
    }

    /// Where the moment starts in the file, as it is set.
    pub fn in_file(&self) -> Duration {
        shifted(self.moment.start, self.later)
    }

    /// How long after the link the file starts, in milliseconds; negative
    /// when it starts before.
    pub fn later(&self) -> i64 {
        self.later
    }

    /// The part of the file that plays for the moment; `None` where the
    /// file does not hold it.
    pub fn plays(&self) -> Option<SourceRange> {
        moved_to_file(self.moment, self.later, self.file.facts.length)
    }

    /// Whether the moment may start `by` milliseconds further on in the
    /// file, or before when negative.
    pub fn can_move(&self, by: i64) -> bool {
        self.moved(by).is_some()
    }

    fn moved(&self, by: i64) -> Option<i64> {
        let starts = signed(self.in_file()).checked_add(by)?;
        (starts >= 0 && starts < signed(self.file.facts.length))
            .then(|| signed(self.moment.start) - starts)
    }

    /// Moves where the moment starts in the file.
    pub fn move_by(&mut self, by: i64) {
        if let Some(later) = self.moved(by) {
            self.later = later;
        }
    }

    /// Takes where the moment starts in the file as the user typed it,
    /// `m:ss` or `h:mm:ss`.
    pub fn starts_at(&mut self, typed: &str) -> Result<(), Text> {
        let at = Some(typed)
            .filter(|typed| !typed.trim().is_empty())
            .and_then(excerpt_start)
            .ok_or(Text::SourceMatchTime)?;
        if at >= self.file.facts.length {
            return Err(Text::SourceMatchOutside);
        }
        self.later = signed(self.moment.start) - signed(at);
        Ok(())
    }

    /// How many highlights the file does not hold, and how many there are.
    pub fn left_out(&self) -> (usize, usize) {
        let out = self
            .others
            .iter()
            .filter(|stretch| {
                moved_to_file(**stretch, self.later, self.file.facts.length).is_none()
            })
            .count();
        (out, self.others.len())
    }

    /// How many highlights the file holds only a part of: its start or its
    /// end cuts them.
    pub fn cut_short(&self) -> usize {
        self.others
            .iter()
            .filter(|stretch| {
                moved_to_file(**stretch, self.later, self.file.facts.length)
                    .is_some_and(|moved| moved.length() < stretch.length())
            })
            .count()
    }
}

impl Bardo {
    /// Holds `file` against the video at the link of a source that has no
    /// file yet, by the highlight `by` or, when it is `None`, the first one
    /// that was not discarded. `None` when the source has no highlight to
    /// go by: there is nothing to line up.
    pub fn match_source_file(
        &self,
        id: SourceVideoId,
        file: SourceFile,
        by: Option<HighlightId>,
    ) -> Result<Option<SourceMatch>, SourceVideoError> {
        let source = self.own_source(id)?;
        let video = source
            .file
            .awaited_video()
            .ok_or(SourceVideoError::HasFile)?;
        // What is on its way is timed on the link: said now, not once the
        // user has lined the file up.
        if self.work_busy(&Work::Highlights(id.to_string())) {
            return Err(SourceVideoError::BeingSearched);
        }
        let mut highlights = self.highlights.highlights(id)?;
        highlights.sort_by_key(|highlight| highlight.stretch.start);
        let moment = highlights
            .iter()
            .find(|highlight| Some(highlight.id) == by)
            .or_else(|| {
                highlights
                    .iter()
                    .find(|highlight| highlight.state != HighlightState::Discarded)
            });
        Ok(moment.map(|moment| SourceMatch {
            source: id,
            video,
            moment: moment.stretch,
            title: moment.title.clone(),
            others: highlights
                .iter()
                .map(|highlight| highlight.stretch)
                .collect(),
            later: 0,
            file,
        }))
    }

    /// A player of the file held, waiting where the moment starts.
    pub fn match_player(&self, held: &SourceMatch) -> Result<ControlPlayer, SourceVideoError> {
        let path: PathBuf = held
            .file
            .path
            .clone()
            .filter(|path| path.is_file())
            .ok_or_else(|| SourceVideoError::Unreadable("the file is gone".into()))?;
        let facts = &held.file.facts;
        Ok(ControlPlayer::waiting(
            Arc::clone(&self.media),
            Arc::clone(&self.audio),
            path,
            facts.length,
            (facts.width, facts.height),
            held.in_file(),
        ))
    }

    /// Makes the file held the source's, and moves its highlights to where
    /// they are in it. Returns how many the file does not hold: they are
    /// gone. While highlights are being looked for nothing changes: the
    /// answer on its way is timed on the link.
    pub fn take_matched_file(&mut self, held: &SourceMatch) -> Result<usize, SourceVideoError> {
        self.give_file(held.source, held.file.clone(), held.later)
    }

    /// Gives the source at a link its `file`, which starts `later`
    /// milliseconds after the link does.
    pub(crate) fn give_file(
        &mut self,
        id: SourceVideoId,
        file: SourceFile,
        later: i64,
    ) -> Result<usize, SourceVideoError> {
        let mut source = self.own_source(id)?;
        if !source.file.is_awaited() {
            return Err(SourceVideoError::HasFile);
        }
        if self.work_busy(&Work::Highlights(id.to_string())) {
            return Err(SourceVideoError::BeingSearched);
        }
        let awaited = source.file.fingerprint.clone();
        source.take_awaited_file(file, later);
        source.updated_at = std::time::SystemTime::now();
        self.source_videos
            .give_awaited_file(&source, &awaited, later)?
            .ok_or(SourceVideoError::HasFile)
    }
}

#[cfg(test)]
mod tests;
