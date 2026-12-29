//! Scripts (PRD stories 29-30): what the narrator says in a video project.
//! Claude writes it from a template, or the user types it; the user edits
//! it freely before narration. A regenerated script waits beside the
//! current one until the user accepts it, so nothing is lost by asking
//! again.

use std::sync::Arc;
use std::time::SystemTime;

use crate::{Generation, ProfileId, RepositoryError, TypedText, VideoProjectId};

/// Why script text is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScriptFieldError {
    TextRequired,
    TextTooLong,
}

impl ScriptFieldError {
    pub const ALL: [ScriptFieldError; 2] = [
        ScriptFieldError::TextRequired,
        ScriptFieldError::TextTooLong,
    ];
}

/// The narration text. Always valid: present, ends trimmed, within limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptText(String);

impl ScriptText {
    /// In characters, not bytes. About an hour of narration, far beyond
    /// the videos Bardo makes, so the limit only stops runaway text.
    pub const MAX_CHARS: usize = 60_000;

    pub fn new(text: &str) -> Result<Self, ScriptFieldError> {
        let text = text.trim();
        if text.is_empty() {
            Err(ScriptFieldError::TextRequired)
        } else if text.chars().count() > Self::MAX_CHARS {
            Err(ScriptFieldError::TextTooLong)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Words as the narrator reads them, split on whitespace.
    pub fn word_count(&self) -> usize {
        self.0.split_whitespace().count()
    }

    /// Its sentences, in order, by the rules a narration's sentences
    /// follow ([`crate::sentences`]): what a scene of the video can start
    /// at, and what a check of the script names.
    pub fn sentences(&self) -> Vec<&str> {
        script_sentences(&self.0)
    }
}

/// What the user wants changed when a script is written again, in their
/// own words (#854). Always valid: present, ends trimmed, within limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNote(String);

/// A note on a script is longer than [`ScriptNote::MAX_CHARS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the note is too long")]
pub struct ScriptNoteTooLong;

impl ScriptNote {
    /// In characters, not bytes: a direction, not another script.
    pub const MAX_CHARS: usize = 500;

    /// The note `text` holds; `None` when it is blank.
    pub fn new(text: &str) -> Result<Option<Self>, ScriptNoteTooLong> {
        let text = text.trim();
        if text.is_empty() {
            Ok(None)
        } else if text.chars().count() > Self::MAX_CHARS {
            Err(ScriptNoteTooLong)
        } else {
            Ok(Some(Self(text.to_owned())))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The sentences of `text`, as [`ScriptText::sentences`] splits them.
pub(crate) fn script_sentences(text: &str) -> Vec<&str> {
    let words = crate::spoken_words(text);
    crate::scene::sentence_spans(text, &words)
        .into_iter()
        .map(|span| &text[words[span.start].start..words[span.end - 1].end])
        .collect()
}

/// A generated script: the generation and its output as valid script text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedScript {
    generation: Generation,
    text: ScriptText,
}

impl GeneratedScript {
    /// Fails when the output is not usable as a script (empty or runaway).
    pub fn new(generation: Generation) -> Result<Self, ScriptFieldError> {
        let text = ScriptText::new(&generation.output)?;
        Ok(Self { generation, text })
    }

    pub fn generation(&self) -> &Generation {
        &self.generation
    }

    pub fn text(&self) -> &ScriptText {
        &self.text
    }
}

/// A user action on the script that does not apply right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no regenerated script is waiting for review")]
pub struct NoPendingScript;

/// The script of one video project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    text: ScriptText,
    /// The generation the current text came from; `None` for a script the
    /// user wrote (#983). The user's edits change the text, never this.
    source: Option<GeneratedScript>,
    /// A regenerated script waiting for the user to accept or reject it.
    pending: Option<GeneratedScript>,
    /// When the current text last changed. What waits beside it, or is put
    /// aside, does not count: for a script the user wrote, this is when it
    /// last read the brief of its ad.
    pub updated_at: SystemTime,
}

/// Every stored field of a script, for adapters that rebuild one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRecord {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub text: ScriptText,
    pub source: Option<GeneratedScript>,
    pub pending: Option<GeneratedScript>,
    pub updated_at: SystemTime,
}

impl Script {
    /// The project's first script: the generated text as is.
    pub fn first(generated: GeneratedScript, now: SystemTime) -> Self {
        let generation = generated.generation();
        Self {
            project: generation.project,
            owner: generation.owner,
            text: generated.text().clone(),
            source: Some(generated),
            pending: None,
            updated_at: now,
        }
    }

    /// The project's first script, written by the user: no generation
    /// stands behind it.
    pub fn written(
        project: VideoProjectId,
        owner: ProfileId,
        text: ScriptText,
        now: SystemTime,
    ) -> Self {
        Self {
            project,
            owner,
            text,
            source: None,
            pending: None,
            updated_at: now,
        }
    }

    pub fn restore(record: ScriptRecord) -> Self {
        Self {
            project: record.project,
            owner: record.owner,
            text: record.text,
            source: record.source,
            pending: record.pending,
            updated_at: record.updated_at,
        }
    }

    pub fn text(&self) -> &ScriptText {
        &self.text
    }

    /// The generated script the current text came from; `None` for one the
    /// user wrote.
    pub fn source(&self) -> Option<&GeneratedScript> {
        self.source.as_ref()
    }

    /// The generation the current text came from; `None` for one the user
    /// wrote.
    pub fn generation(&self) -> Option<&Generation> {
        self.source.as_ref().map(GeneratedScript::generation)
    }

    pub fn pending(&self) -> Option<&GeneratedScript> {
        self.pending.as_ref()
    }

    /// Whether the user changed the text since it was generated; never for
    /// one they wrote.
    pub fn is_edited(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|source| self.text != source.text)
    }

    /// Replaces the text with the user's. Returns whether it changed.
    pub fn edit(&mut self, text: ScriptText, now: SystemTime) -> bool {
        if text == self.text {
            return false;
        }
        self.text = text;
        self.updated_at = now;
        true
    }

    /// Puts a regenerated script up for review. The current text stays
    /// until the user accepts it; an earlier one still waiting is replaced.
    pub fn offer(&mut self, generated: GeneratedScript) {
        self.pending = Some(generated);
    }

    /// Makes the regenerated script the current one, edits included in the
    /// replaced text.
    pub fn accept(&mut self, now: SystemTime) -> Result<(), NoPendingScript> {
        let pending = self.pending.take().ok_or(NoPendingScript)?;
        self.text = pending.text.clone();
        self.source = Some(pending);
        self.updated_at = now;
        Ok(())
    }

    /// Drops the regenerated script and keeps the current one.
    pub fn reject(&mut self) -> Result<(), NoPendingScript> {
        self.pending.take().map(drop).ok_or(NoPendingScript)
    }
}

/// What the user typed in a [`TypedText`] and neither saved nor discarded. It may break the
/// rules of the text it is to become: those are for saving it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedText {
    pub text: String,
    /// The saved text the typing started from.
    pub over: String,
}

/// Persistence port for scripts and their generations. Shared with job
/// worker threads.
pub trait ScriptRepository: Send + Sync {
    fn script(&self, project: VideoProjectId) -> Result<Option<Script>, RepositoryError>;

    /// Inserts or updates the script and saves the generations it refers
    /// to, all or none. Generations are never changed once saved.
    fn save_script(&self, script: &Script) -> Result<(), RepositoryError>;

    /// Every text of the video typed and not saved, in the order they were first kept.
    fn unsaved_texts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(TypedText, UnsavedText)>, RepositoryError>;

    /// Keeps `unsaved` in place of what was kept; `None` forgets it.
    fn keep_unsaved_text(
        &self,
        project: VideoProjectId,
        field: TypedText,
        unsaved: Option<&UnsavedText>,
    ) -> Result<(), RepositoryError>;
}

impl<T: ScriptRepository + ?Sized> ScriptRepository for Arc<T> {
    fn script(&self, project: VideoProjectId) -> Result<Option<Script>, RepositoryError> {
        (**self).script(project)
    }

    fn save_script(&self, script: &Script) -> Result<(), RepositoryError> {
        (**self).save_script(script)
    }

    fn unsaved_texts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(TypedText, UnsavedText)>, RepositoryError> {
        (**self).unsaved_texts(project)
    }

    fn keep_unsaved_text(
        &self,
        project: VideoProjectId,
        field: TypedText,
        unsaved: Option<&UnsavedText>,
    ) -> Result<(), RepositoryError> {
        (**self).keep_unsaved_text(project, field, unsaved)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        GenerationId, Provider, TemplateUsed, TemplateVersionId, TokenUsage, VideoProjectId,
    };

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    #[test]
    fn a_script_splits_into_its_sentences_at_marks_and_line_breaks() {
        let text = ScriptText::new(
            "Still squinting at your desk? The lamp folds flat… \"Really,\" she said.\n\
             A line with no mark\nOrder yours today.",
        )
        .unwrap();
        assert_eq!(
            text.sentences(),
            [
                "Still squinting at your desk?",
                "The lamp folds flat…",
                "\"Really,\" she said.",
                "A line with no mark",
                "Order yours today.",
            ]
        );
        assert_eq!(ScriptText::new("One").unwrap().sentences(), ["One"]);
    }

    fn generated(project: VideoProjectId, output: &str) -> GeneratedScript {
        GeneratedScript::new(Generation {
            id: GenerationId::new(),
            owner: ProfileId::new(),
            project,
            provider: Provider::Claude,
            model: "claude-test".into(),
            template: TemplateUsed {
                id: TemplateVersionId::new(),
                number: 1,
            },
            instructions: "Rules.".into(),
            prompt: "Task.".into(),
            output: output.into(),
            usage: TokenUsage {
                input_tokens: 10,
                output_tokens: 20,
                cached_input_tokens: 0,
            },
            generated_at: at(0),
            job: None,
        })
        .unwrap()
    }

    fn text(text: &str) -> ScriptText {
        ScriptText::new(text).unwrap()
    }

    #[test]
    fn text_is_trimmed_required_and_limited_in_characters() {
        assert_eq!(
            text("\n  Once upon a time. \n").as_str(),
            "Once upon a time."
        );
        assert_eq!(ScriptText::new(" \n"), Err(ScriptFieldError::TextRequired));
        let longest = "é".repeat(ScriptText::MAX_CHARS);
        assert!(ScriptText::new(&longest).is_ok());
        assert_eq!(
            ScriptText::new(&format!("{longest}é")),
            Err(ScriptFieldError::TextTooLong)
        );
        assert_eq!(text("One  two\nthree").word_count(), 3);
    }

    #[test]
    fn an_empty_output_is_not_a_script() {
        let mut generation = generated(VideoProjectId::new(), "x").generation().clone();
        generation.output = "  ".into();
        assert_eq!(
            GeneratedScript::new(generation),
            Err(ScriptFieldError::TextRequired)
        );
    }

    #[test]
    fn the_first_script_is_the_generated_text() {
        let project = VideoProjectId::new();
        let first = generated(project, "Draft one.\n");
        let script = Script::first(first.clone(), at(1));
        assert_eq!(script.project, project);
        assert_eq!(script.owner, first.generation().owner);
        assert_eq!(script.text().as_str(), "Draft one.");
        assert_eq!(script.source(), Some(&first));
        assert_eq!(script.pending(), None);
        assert!(!script.is_edited());
    }

    #[test]
    fn edits_change_the_text_but_not_its_provenance() {
        let first = generated(VideoProjectId::new(), "Draft one.");
        let mut script = Script::first(first.clone(), at(1));

        assert!(!script.edit(text("Draft one."), at(2)), "same text");
        assert_eq!(script.updated_at, at(1));
        assert!(script.edit(text("Draft one, tightened."), at(3)));
        assert_eq!(script.text().as_str(), "Draft one, tightened.");
        assert_eq!(script.source(), Some(&first));
        assert!(script.is_edited());
        assert_eq!(script.updated_at, at(3));
    }

    #[test]
    fn a_regenerated_script_waits_until_accepted() {
        let project = VideoProjectId::new();
        let mut script = Script::first(generated(project, "Draft one."), at(1));
        script.edit(text("Draft one, edited."), at(2));
        let second = generated(project, "Draft two.");

        script.offer(second.clone());
        assert_eq!(script.text().as_str(), "Draft one, edited.");
        assert_eq!(script.pending(), Some(&second));

        script.accept(at(4)).unwrap();
        assert_eq!(script.text().as_str(), "Draft two.");
        assert_eq!(script.source(), Some(&second));
        assert_eq!(script.pending(), None);
        assert!(!script.is_edited());
        assert_eq!(script.accept(at(5)), Err(NoPendingScript));
    }

    #[test]
    fn rejecting_keeps_the_current_script() {
        let project = VideoProjectId::new();
        let first = generated(project, "Draft one.");
        let mut script = Script::first(first.clone(), at(1));
        script.offer(generated(project, "Draft two."));
        script.offer(generated(project, "Draft three."));
        assert_eq!(
            script.pending().map(|p| p.text().as_str()),
            Some("Draft three."),
            "a newer regeneration replaces the one waiting"
        );

        script.reject().unwrap();
        assert_eq!(script.text().as_str(), "Draft one.");
        assert_eq!(script.source(), Some(&first));
        assert_eq!(script.pending(), None);
        assert_eq!(script.reject(), Err(NoPendingScript));
    }

    #[test]
    fn a_script_the_user_wrote_has_no_generation_until_one_is_accepted() {
        let project = VideoProjectId::new();
        let mut script = Script::written(project, ProfileId::new(), text("Mine."), at(1));
        assert_eq!((script.source(), script.generation()), (None, None));
        assert!(script.edit(text("Mine, tightened."), at(2)));
        assert!(!script.is_edited(), "it was never generated");

        script.offer(generated(project, "Claude's."));
        script.reject().unwrap();
        assert_eq!(script.text().as_str(), "Mine, tightened.");
        assert_eq!(script.source(), None);
        assert_eq!(script.updated_at, at(2), "the text did not change");

        let theirs = generated(project, "Claude's.");
        script.offer(theirs.clone());
        script.accept(at(3)).unwrap();
        assert_eq!(script.source(), Some(&theirs));
        assert_eq!(script.updated_at, at(3));
    }

    #[test]
    fn a_note_is_trimmed_short_and_nothing_when_blank() {
        assert_eq!(ScriptNote::new(" \n\t"), Ok(None));
        let note = ScriptNote::new("  Open with the storm.\n")
            .unwrap()
            .unwrap();
        assert_eq!(note.as_str(), "Open with the storm.");
        let most = "é".repeat(ScriptNote::MAX_CHARS);
        assert!(ScriptNote::new(&format!(" {most} ")).unwrap().is_some());
        assert_eq!(ScriptNote::new(&format!("{most}é")), Err(ScriptNoteTooLong));
    }
}
