//! A highlight's text and rhythm (#713, `docs/spec/highlights.md`, *Text and
//! rhythm*): the user's lists of words, each channel's mark, what a new
//! highlight is made with, and changing it on a cut that is made. What each
//! touch does to a cut is the domain's.

use std::path::Path;

use bardo_domain::{
    ChannelId, ContentLanguage, CutBasis, Edit, RepositoryError, SourceVideoId, TouchChoice,
    Touches, VideoMetadata, VideoProjectId, WordList,
};
use sha2::{Digest, Sha256};

use crate::editor::{Editor, EditorError};
use crate::highlight_videos::spoken_in;
use crate::highlights::HighlightError;
use crate::{Bardo, Text};

/// The longest side a mark is kept with: it is drawn far smaller.
const MARK_SIDE: u32 = 512;
/// The largest picture taken as a mark.
const MARK_FILE_LIMIT: u64 = 20 * 1024 * 1024;

/// Why a picture is not a channel's mark.
#[derive(Debug, thiserror::Error)]
pub enum MarkError {
    /// It is no picture Bardo can read, or too large a file.
    #[error("not a picture that can be a mark")]
    NotAPicture,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl MarkError {
    pub fn message(&self) -> Text {
        match self {
            MarkError::NotAPicture => Text::TouchesMarkRefused,
            MarkError::Repository(_) => Text::TouchesNotSaved,
        }
    }
}

/// What a mark is called in a video's folder: by what it shows, so another
/// one never writes over a file a render is reading.
fn mark_file(picture: &[u8]) -> String {
    let digest = Sha256::digest(picture);
    let code: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("mark-{code}.png")
}

/// Whose the highlights of a source are: what their marks and lists go by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightHome {
    /// The project whose narrators can lend a voice, and whose keys pay.
    pub project: Option<bardo_domain::ProjectId>,
    /// None for highlights of no channel.
    pub channel: Option<ChannelId>,
    pub language: ContentLanguage,
}

impl Bardo {
    /// Whose the highlights made of `source` are.
    pub fn highlight_home(&self, source: SourceVideoId) -> Result<HighlightHome, HighlightError> {
        let source = self.own_source(source)?;
        let channel = self.highlight_channel(&source)?;
        Ok(HighlightHome {
            project: source.owner_project,
            channel: channel.as_ref().map(|channel| channel.id),
            language: channel.map_or_else(
                || spoken_in(self.profile.ui_language),
                |channel| channel.details.language(),
            ),
        })
    }

    /// The words of `list`, as the user left it or as it came.
    pub fn word_list(&self, list: WordList) -> Result<Vec<String>, RepositoryError> {
        Ok(self
            .word_lists
            .word_list(self.profile.id, list)?
            .unwrap_or_else(|| list.first()))
    }

    /// Whether the user changed `list`.
    pub fn word_list_is_changed(&self, list: WordList) -> Result<bool, RepositoryError> {
        Ok(self
            .word_lists
            .word_list(self.profile.id, list)?
            .is_some_and(|words| words != list.first()))
    }

    /// Keeps `words` as `list` for the highlights made from now on. Those
    /// made keep the words they were made with.
    pub fn save_word_list(&self, list: WordList, words: &[String]) -> Result<(), RepositoryError> {
        let own = (words != list.first()).then_some(words);
        self.word_lists.save_word_list(self.profile.id, list, own)
    }

    /// The picture `channel` puts in a corner of its highlights, a PNG.
    pub fn channel_mark(&self, channel: ChannelId) -> Result<Option<Vec<u8>>, RepositoryError> {
        self.channel_marks.channel_mark(channel)
    }

    /// Makes the picture at `path` the mark of `channel`. Highlights made
    /// with another keep theirs.
    pub fn set_channel_mark(&self, channel: ChannelId, path: &Path) -> Result<(), MarkError> {
        let refused = |error: &dyn std::fmt::Display| {
            tracing::info!(%error, "a picture was refused as a mark");
            MarkError::NotAPicture
        };
        let size = std::fs::metadata(path).map_err(|e| refused(&e))?.len();
        if size > MARK_FILE_LIMIT {
            return Err(MarkError::NotAPicture);
        }
        let folder = tempfile::tempdir().map_err(|e| refused(&e))?;
        let small = folder.path().join("mark.png");
        // Its words would name the user's folders: the kind alone is kept.
        self.media
            .small_png(path, MARK_SIDE, &small)
            .map_err(|_| refused(&"it could not be read"))?;
        let picture = std::fs::read(&small).map_err(|e| refused(&e))?;
        Ok(self
            .channel_marks
            .save_channel_mark(channel, Some(&picture))?)
    }

    pub fn remove_channel_mark(&self, channel: ChannelId) -> Result<(), RepositoryError> {
        self.channel_marks.save_channel_mark(channel, None)
    }

    /// What a new highlight of `channel` has with `choice`: the lists and
    /// the mark as they are now. A video of no channel has neither a mark
    /// nor an end card, which are the channel's.
    pub(crate) fn new_touches(
        &self,
        choice: &TouchChoice,
        opening: &str,
        language: ContentLanguage,
        channel: Option<ChannelId>,
    ) -> Result<Touches, RepositoryError> {
        let first = Touches {
            line: opening.to_owned(),
            language,
            ..Touches::default()
        };
        self.touched(first, choice, channel)
    }

    /// `before` with `choice` on. What stays on keeps its words and its
    /// picture; what comes on takes those of now.
    fn touched(
        &self,
        before: Touches,
        choice: &TouchChoice,
        channel: Option<ChannelId>,
    ) -> Result<Touches, RepositoryError> {
        let mark = match (choice.mark, before.mark, channel) {
            (true, Some(mark), _) => Some(mark),
            (true, None, Some(channel)) => self
                .channel_mark(channel)?
                .map(|picture| mark_file(&picture)),
            _ => None,
        };
        let words = |on: bool, before: Option<Vec<String>>, list: WordList| match (on, before) {
            (false, _) => Ok(None),
            (true, Some(words)) => Ok(Some(words)),
            (true, None) => self.word_list(list).map(Some),
        };
        Ok(Touches {
            opening: choice.opening,
            line: before.line,
            progress_bar: choice.progress_bar,
            mark,
            end_card: choice.end_card && channel.is_some(),
            masked: words(choice.masks, before.masked, WordList::Masked)?,
            pauses: choice.pauses,
            fillers: words(
                choice.fillers,
                before.fillers,
                WordList::Fillers(before.language),
            )?,
            language: before.language,
            strongest: choice.strongest,
            two_windows: choice.two_windows,
            closer: choice.closer,
            closer_lines: before.closer_lines,
        })
    }

    /// Copies the mark `touches` name into the folder of `project`, of
    /// `channel`, unless it is there.
    pub(crate) fn keep_mark(
        &self,
        project: VideoProjectId,
        channel: Option<ChannelId>,
        touches: &Touches,
    ) -> Result<(), RepositoryError> {
        let (Some(mark), Some(channel)) = (&touches.mark, channel) else {
            return Ok(());
        };
        if self.files.exists(project, mark) {
            return Ok(());
        }
        match self.channel_mark(channel)? {
            Some(picture) if mark_file(&picture) == *mark => self
                .files
                .write(project, mark, &picture)
                .map_err(|error| RepositoryError(Box::new(error))),
            _ => Ok(()),
        }
    }

    /// The touches of the highlight `project`: its cut's, or those it was
    /// made with while nobody changed the cut. None for any other video.
    pub(crate) fn highlight_touches(
        &self,
        project: VideoProjectId,
    ) -> Result<Touches, RepositoryError> {
        let Some(video) = self.highlight_videos.highlight_video(project)? else {
            return Ok(Touches::default());
        };
        let piece = self.highlight_pieces.highlight_piece(project)?;
        let saved = self.timelines.saved_timeline(project)?;
        Ok(match (piece, saved) {
            (Some(piece), Some(saved))
                if saved.basis == (CutBasis::Highlight { piece: piece.id }) =>
            {
                saved.touches
            }
            _ => video.touches,
        })
    }

    /// The posts of `project` as they go out and as the user reads them.
    pub(crate) fn posts_as_shown(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<VideoMetadata>, RepositoryError> {
        let posts = self.exports.video_metadata(project)?;
        if posts.is_empty() {
            return Ok(posts);
        }
        let touches = self.highlight_touches(project)?;
        Ok(posts
            .into_iter()
            .map(|post| post.masked(&touches))
            .collect())
    }

    /// Switches the touches of the editor's highlight to `choice`: one edit,
    /// undone whole.
    pub fn choose_touches(
        &self,
        editor: &mut Editor,
        choice: &TouchChoice,
    ) -> Result<(), EditorError> {
        let Some(mut before) = self.touches_in_hand(editor) else {
            return Err(EditorError::NothingToCut);
        };
        let project = &editor.view().project;
        let (id, channel) = (project.id, project.channel);
        // A line cleared, or never written, starts from the highlight's own.
        if choice.opening != Default::default()
            && before.line.trim().is_empty()
            && let Some((video, _)) = &editor.view().highlight
        {
            before.line = video.opening.clone();
        }
        let touches = self.touched(before, choice, channel)?;
        self.keep_mark(id, channel, &touches)?;
        self.set_touches(editor, touches)
    }

    /// Writes the opening line of the editor's highlight.
    pub fn set_opening_line(&self, editor: &mut Editor, line: &str) -> Result<(), EditorError> {
        let Some(before) = self.touches_in_hand(editor) else {
            return Err(EditorError::NothingToCut);
        };
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        self.set_touches(editor, Touches { line, ..before })
    }

    /// Writes what the opening line of the editor's highlight says in the
    /// captions' other language (#718); with nothing, it goes back to what
    /// was translated.
    pub fn set_translated_opening(
        &self,
        editor: &mut Editor,
        text: &str,
    ) -> Result<(), EditorError> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let view = editor.view();
        let edit = (view.timeline.as_ref())
            .and_then(|timeline| timeline.opening_in(&text, &view.caption_sources));
        match edit {
            Some(edit) => self.apply_edit(editor, edit, None),
            None => Ok(()),
        }
    }

    /// Gives the editor's highlight the words of `list` as they are now,
    /// where it covers or leaves them out.
    pub fn take_word_list(&self, editor: &mut Editor, list: WordList) -> Result<(), EditorError> {
        let Some(mut touches) = self.touches_in_hand(editor) else {
            return Err(EditorError::NothingToCut);
        };
        let words = match list {
            WordList::Masked => &mut touches.masked,
            WordList::Fillers(language) if language == touches.language => &mut touches.fillers,
            WordList::Fillers(_) => return Ok(()),
        };
        if words.is_some() {
            *words = Some(self.word_list(list)?);
        }
        self.set_touches(editor, touches)
    }

    /// Gives the editor's highlight the channel's mark as it is now, where
    /// it has one on.
    pub fn take_channel_mark(&self, editor: &mut Editor) -> Result<(), EditorError> {
        let Some(mut touches) = self.touches_in_hand(editor) else {
            return Err(EditorError::NothingToCut);
        };
        let project = &editor.view().project;
        let (id, channel) = (project.id, project.channel);
        let Some(channel) = channel.filter(|_| touches.mark.is_some()) else {
            return Ok(());
        };
        touches.mark = self
            .channel_mark(channel)?
            .map(|picture| mark_file(&picture));
        self.keep_mark(id, Some(channel), &touches)?;
        self.set_touches(editor, touches)
    }

    fn touches_in_hand(&self, editor: &Editor) -> Option<Touches> {
        let timeline = editor.view().timeline.as_ref()?;
        timeline.is_tied().then(|| timeline.touches().clone())
    }

    fn set_touches(&self, editor: &mut Editor, touches: Touches) -> Result<(), EditorError> {
        self.apply_edit(
            editor,
            Edit::Retouch {
                touches: Box::new(touches),
                tracks: None,
            },
            None,
        )
    }
}

#[cfg(test)]
mod tests;
