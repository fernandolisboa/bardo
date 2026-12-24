//! A video's dossier (#435, docs/spec/dossier.md, ADR-0055): the Dossier
//! stage of a narrated video or a loose video, its marks and its entries,
//! typed and reviewed by the user; what `{{dossier}}` sends to the Script
//! and Image prompt templates; and the names of its real people, which no
//! prompt for a model that draws or animates may hold.

use std::time::SystemTime;

use bardo_domain::{
    ConfirmedAll, Dossier, DossierEntryId, DossierRepository, DossierUse, EntryDraft,
    EntryFieldError, EntryState, Marks, RealPeople, RepositoryError, RunAheadRepository,
    TemplateBody, TemplateValues, TemplateVariable, Unseen, UnseenKind, UnseenThing, VideoProject,
    VideoProjectId,
};

use crate::{Bardo, Text};

/// What a placed `{{dossier}}` reads when the video has nothing to send.
pub(crate) const NO_DOSSIER: &str = "None: this video's dossier has no confirmed entry.";

/// The heading Bardo writes above the dossier when it adds it after a
/// prompt. Fixed and in English, as every instruction a model reads.
const DOSSIER_HEADING: &str = "What is known about this video's topic, from its dossier. Use \
     each entry as the line above its group says";

/// Why a change to a dossier did not happen.
#[derive(Debug, thiserror::Error)]
pub enum DossierError {
    #[error("video project not found")]
    ProjectNotFound,
    /// An ad has its product's research and sheet instead.
    #[error("an ad project has no dossier")]
    NotOffered,
    #[error("the video has no dossier")]
    NoDossier,
    #[error("the video already has a dossier")]
    AlreadyStarted,
    #[error(transparent)]
    Dossier(bardo_domain::DossierError),
    /// A research of the dossier is at work: the dossier changes when it
    /// ends, so it waits (#436).
    #[error("the dossier is being researched")]
    Busy,
    /// Research calls Claude, and no key is saved for it.
    #[error("no Claude key saved")]
    MissingKey,
    /// The model picked for the AI checks cannot do them (#787).
    #[error(transparent)]
    Checker(#[from] crate::CheckerError),
    /// The AI review of its entries is at work already (#794).
    #[error("the entries are being reviewed")]
    Reviewing,
    /// No entry waits with the notes it came from.
    #[error("no entry to review")]
    NothingToReview,
    /// The video uses only *Fiction*: there is nothing to research.
    #[error("nothing to research")]
    NothingToResearch,
    /// The video does not use *Fiction*: there is no story bible to write
    /// (#437).
    #[error("the video does not use fiction")]
    NoFiction,
    #[error("the instruction is too long")]
    InstructionTooLong,
    /// The run would reach a budget or the video's cap; the stage asks
    /// before starting it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(Box<crate::SpendEstimate>),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<bardo_domain::DossierError> for DossierError {
    fn from(error: bardo_domain::DossierError) -> Self {
        DossierError::Dossier(error)
    }
}

impl From<crate::checker::CheckHeld> for DossierError {
    fn from(held: crate::checker::CheckHeld) -> Self {
        match held {
            crate::checker::CheckHeld::WriterKey => DossierError::MissingKey,
            crate::checker::CheckHeld::Checker(error) => DossierError::Checker(error),
        }
    }
}

impl DossierError {
    /// What the Dossier stage says. Field errors are shown next to their
    /// fields.
    pub fn message(&self) -> Option<Text> {
        use bardo_domain::DossierError as Rule;
        match self {
            DossierError::ProjectNotFound => Some(Text::ProjectNotFound),
            DossierError::NotOffered => Some(Text::DossierNotOffered),
            DossierError::NoDossier => Some(Text::DossierNone),
            DossierError::AlreadyStarted => Some(Text::DossierAlreadyStarted),
            DossierError::Dossier(Rule::NoMarks) => Some(Text::DossierNoMarks),
            DossierError::Dossier(Rule::MarkInUse(mark)) => Some(Text::DossierMarkInUse(*mark)),
            DossierError::Dossier(Rule::Full) => Some(Text::DossierFull),
            DossierError::Dossier(Rule::EntryNotFound) => Some(Text::DossierEntryNotFound),
            DossierError::Dossier(Rule::Fields(_)) => None,
            DossierError::Dossier(Rule::QuestionEmpty) => Some(Text::DossierQuestionEmpty),
            DossierError::Dossier(Rule::QuestionTooLong) => Some(Text::DossierQuestionTooLong),
            DossierError::Dossier(Rule::QuestionsFull) => Some(Text::DossierQuestionsFull),
            DossierError::Dossier(Rule::QuestionNotFound) => Some(Text::DossierQuestionNotFound),
            DossierError::Dossier(Rule::TermEmpty) => Some(Text::DossierTermEmpty),
            DossierError::Dossier(Rule::TermTooLong) => Some(Text::DossierTermTooLong),
            DossierError::Dossier(Rule::TermsFull) => Some(Text::DossierTermsFull),
            DossierError::Dossier(Rule::TermKnown) => Some(Text::DossierTermKnown),
            DossierError::Dossier(Rule::TermNotFound) => Some(Text::DossierTermNotFound),
            DossierError::Busy => Some(Text::DossierBusy),
            DossierError::MissingKey => Some(Text::DossierMissingKey),
            DossierError::Checker(error) => Some(error.message()),
            DossierError::Reviewing => Some(Text::DossierReviewRunning),
            DossierError::NothingToReview => Some(Text::DossierReviewNothing),
            DossierError::NothingToResearch => Some(Text::DossierNothingToResearch),
            DossierError::NoFiction => Some(Text::DossierBibleNoFiction),
            DossierError::InstructionTooLong => Some(Text::DossierInstructionTooLong),
            DossierError::OverBudget(_) => Some(Text::BudgetReachedTitle),
            DossierError::Repository(_) => Some(Text::DossierNotSaved),
        }
    }

    pub fn field_errors(&self) -> &[EntryFieldError] {
        match self {
            DossierError::Dossier(bardo_domain::DossierError::Fields(errors)) => errors,
            _ => &[],
        }
    }
}

/// Where a video's Dossier stage stands, as the project's stages read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DossierStanding {
    /// The video has no dossier: the stage is optional.
    None,
    /// The video has one.
    Started {
        /// Entries a model wrote, waiting for the user.
        waiting: usize,
        /// Confirmed entries.
        confirmed: usize,
        /// A research of it is at work (#436).
        researching: bool,
    },
}

/// The Dossier stage of a video.
#[derive(Debug, Clone, PartialEq)]
pub struct DossierView {
    /// The depth a research starts at: the video's channel's, or the
    /// profile's default (#436).
    pub depth: bardo_domain::ResearchDepth,
    /// The research runs, oldest first.
    pub runs: Vec<crate::DossierRun>,
    /// A run is at work, or one that was cancelled is still stopping: the
    /// dossier cannot be edited meanwhile.
    pub busy: bool,
    /// A run that was cancelled is still stopping: `Some(true)` for a
    /// story bible, `Some(false)` for a research.
    pub stopping: Option<bool>,
    pub project: VideoProject,
    /// The theme's title, or a loose video's typed idea.
    pub title: String,
    /// The theme's angle, or the angle typed with a loose video's idea.
    pub angle: String,
    /// The marks *Start the dossier* ticks first: *Real facts* for a theme
    /// from a niche, none for a loose video.
    pub suggested_marks: Marks,
    /// `None` until the dossier is started.
    pub dossier: Option<Dossier>,
    /// The AI review of the entries a research wrote (#794); `None` while
    /// none is there to look at.
    pub review: Option<crate::DossierReview>,
    /// Whether the estimates of a research hold the review that follows it
    /// by itself.
    pub review_follows: bool,
    /// The entries saved to the World whose character or place is still
    /// there (#437).
    pub in_world: Vec<DossierEntryId>,
    /// The entries that may be saved to the World now
    /// ([`bardo_domain::Dossier::world_kind_of`]) and are not in it.
    pub saveable: Vec<DossierEntryId>,
    /// The video belongs to a project, so an entry may be saved to its
    /// world as well as to the global library's; a loose video's only to
    /// the global library's.
    pub has_project_world: bool,
    /// *Real facts* is ticked and the video's look reads as a photograph:
    /// the stage suggests a style that does not, for reconstructions. The
    /// user decides (#444).
    pub suggests_drawn_look: bool,
    /// The finish the stage suggests (#445): *Documentary* once the plan
    /// has found scenes and the cut, or the cut the video would start
    /// with, has no finish. `None` before the video can have a cut.
    pub suggests_finish: Option<bardo_domain::Finish>,
}

/// What an entry's row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryAction {
    Confirm,
    Reject,
    Edit,
    Delete,
    /// Saves a fiction person or place to the World of the video's project.
    SaveToProjectWorld,
    /// The same, to the global library's World.
    SaveToLibrary,
}

impl EntryAction {
    pub fn label(self) -> Text {
        match self {
            EntryAction::Confirm => Text::DossierConfirm,
            EntryAction::Reject => Text::DossierReject,
            EntryAction::Edit => Text::DossierEdit,
            EntryAction::Delete => Text::DossierDelete,
            EntryAction::SaveToProjectWorld => Text::DossierSaveWorldProject,
            EntryAction::SaveToLibrary => Text::DossierSaveWorldGlobal,
        }
    }
}

/// What an entry's row offers (#463): the one action its state calls for,
/// shown on the row, and the rest, under its menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryActions {
    /// *Confirm* while the entry waits or is rejected; for a confirmed
    /// one, saving it to the World while that is offered, else nothing.
    pub lead: Option<EntryAction>,
    /// In the menu's order: *Delete* comes last.
    pub menu: Vec<EntryAction>,
}

impl DossierView {
    /// What `entry`'s row offers now.
    pub fn entry_actions(&self, entry: &bardo_domain::DossierEntry) -> EntryActions {
        let mut menu = vec![EntryAction::Edit];
        let lead = match entry.state {
            EntryState::Suggested => {
                menu.push(EntryAction::Reject);
                Some(EntryAction::Confirm)
            }
            EntryState::Rejected => Some(EntryAction::Confirm),
            EntryState::Confirmed => {
                menu.push(EntryAction::Reject);
                // Nothing is saved to the World while a run is at work.
                if self.busy || !self.saveable.contains(&entry.id) {
                    None
                } else if self.has_project_world {
                    menu.push(EntryAction::SaveToLibrary);
                    Some(EntryAction::SaveToProjectWorld)
                } else {
                    Some(EntryAction::SaveToLibrary)
                }
            }
        };
        menu.push(EntryAction::Delete);
        EntryActions { lead, menu }
    }

    /// The title and the angle as the Research tab's one summary line;
    /// `None` for the angle of a video that has none.
    pub fn summary(&self) -> (&str, Option<&str>) {
        let angle = self.angle.trim();
        (self.title.trim(), (!angle.is_empty()).then_some(angle))
    }
}

/// Why *Start the dossier* cannot be pressed with `marks` ticked, said
/// under the disabled button (#463).
pub fn start_refusal(marks: Marks) -> Option<Text> {
    marks.is_empty().then_some(Text::DossierNoMarks)
}

impl Bardo {
    pub(crate) fn dossier_video(&self, id: VideoProjectId) -> Result<VideoProject, DossierError> {
        let video = self
            .themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(DossierError::ProjectNotFound)?;
        if video.is_ad() || video.is_highlight() {
            return Err(DossierError::NotOffered);
        }
        Ok(video)
    }

    /// The Dossier stage of `project`.
    pub fn dossier_view(&self, project: VideoProjectId) -> Result<DossierView, DossierError> {
        let project = self.dossier_video(project)?;
        let angle = self.video_angle(&project)?;
        let dossier = self.dossiers.dossier(project.id)?;
        let mut in_world = Vec::new();
        let mut saveable = Vec::new();
        for dossier in dossier.iter() {
            for entry in dossier.entries() {
                if let Some(item) = entry.world_item
                    && self.world_book.world.character(item)?.is_some()
                {
                    in_world.push(entry.id);
                } else if dossier.world_kind_of(entry.id).is_some() {
                    saveable.push(entry.id);
                }
            }
        }
        let suggests_drawn_look = dossier
            .as_ref()
            .is_some_and(|dossier| dossier.marks().uses(bardo_domain::Mark::Fact))
            && self.photographic_look(&project)?;
        let review = match &dossier {
            Some(dossier) => self.dossier_review(&project, dossier)?,
            None => None,
        };
        Ok(DossierView {
            review,
            review_follows: self.dossier_review_follows(&project)?,
            suggests_drawn_look,
            suggests_finish: self.suggested_finish(&project)?,
            depth: self.default_research_depth(&project),
            runs: self.dossier_runs(project.id)?,
            busy: self.dossier_is_busy(project.id),
            stopping: self.dossier_stopping(project.id),
            title: project.title.clone(),
            angle,
            suggested_marks: if project.is_loose() {
                Marks::default()
            } else {
                Marks {
                    fact: true,
                    ..Marks::default()
                }
            },
            in_world,
            saveable,
            has_project_world: self.video_owner(&project)?.is_some(),
            dossier,
            project,
        })
    }

    /// Where the video's Dossier stage stands; `None` for an ad and
    /// a highlight, which have no such stage.
    pub(crate) fn dossier_standing(
        &self,
        project: &VideoProject,
    ) -> Result<Option<DossierStanding>, RepositoryError> {
        if project.is_ad() || project.is_highlight() {
            return Ok(None);
        }
        Ok(Some(match self.dossiers.dossier(project.id)? {
            None => DossierStanding::None,
            Some(dossier) => DossierStanding::Started {
                waiting: dossier.waiting(),
                confirmed: dossier.confirmed(),
                researching: self.dossier_is_busy(project.id),
            },
        }))
    }

    /// Starts the video's dossier with the marks it uses.
    pub fn start_dossier(
        &self,
        project: VideoProjectId,
        marks: Marks,
    ) -> Result<Dossier, DossierError> {
        let project = self.dossier_video(project)?;
        if self.dossiers.dossier(project.id)?.is_some() {
            return Err(DossierError::AlreadyStarted);
        }
        let dossier = Dossier::new(project.id, marks, SystemTime::now())?;
        self.dossiers.save_dossier(&dossier)?;
        Ok(dossier)
    }

    /// Changes `project`'s dossier with `change` and saves it.
    pub(crate) fn change_dossier<T>(
        &self,
        project: VideoProjectId,
        change: impl FnOnce(&mut Dossier, SystemTime) -> Result<T, bardo_domain::DossierError>,
    ) -> Result<(Dossier, T), DossierError> {
        let project = self.dossier_video(project)?;
        let mut dossier = self
            .dossiers
            .dossier(project.id)?
            .ok_or(DossierError::NoDossier)?;
        // A run's last write would undo the change (ADR-0055 point 9).
        if self.dossier_is_busy(project.id) {
            return Err(DossierError::Busy);
        }
        let done = change(&mut dossier, SystemTime::now())?;
        self.dossiers.save_dossier(&dossier)?;
        Ok((dossier, done))
    }

    /// Changes the marks the video uses.
    pub fn set_dossier_marks(
        &self,
        project: VideoProjectId,
        marks: Marks,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.set_marks(marks))?
            .0)
    }

    /// Adds an entry the user typed, confirmed at once.
    pub fn add_dossier_entry(
        &self,
        project: VideoProjectId,
        draft: &EntryDraft,
    ) -> Result<(Dossier, DossierEntryId), DossierError> {
        let fields = draft.check().map_err(bardo_domain::DossierError::Fields)?;
        self.change_dossier(project, |dossier, now| dossier.add_typed(fields, now))
    }

    /// Edits an entry: it becomes the user's, confirmed.
    pub fn edit_dossier_entry(
        &self,
        project: VideoProjectId,
        entry: DossierEntryId,
        draft: &EntryDraft,
    ) -> Result<Dossier, DossierError> {
        let fields = draft.check().map_err(bardo_domain::DossierError::Fields)?;
        let changed =
            self.change_dossier(project, |dossier, now| dossier.edit(entry, fields, now))?;
        self.saw_entries(project, &[entry])?;
        Ok(changed.0)
    }

    /// Confirms an entry, or rejects it (kept, so a later run does not
    /// bring it back).
    pub fn set_dossier_entry_state(
        &self,
        project: VideoProjectId,
        entry: DossierEntryId,
        state: EntryState,
    ) -> Result<Dossier, DossierError> {
        let changed =
            self.change_dossier(project, |dossier, now| dossier.set_state(entry, state, now))?;
        self.saw_entries(project, &[entry])?;
        Ok(changed.0)
    }

    /// Deletes an entry for good.
    pub fn delete_dossier_entry(
        &self,
        project: VideoProjectId,
        entry: DossierEntryId,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.delete(entry))?
            .0)
    }

    /// Confirms every waiting entry but the facts and myths that hold a
    /// digit and those the AI review left a serious finding open on.
    pub fn confirm_all_dossier_entries(
        &self,
        project: VideoProjectId,
    ) -> Result<(Dossier, ConfirmedAll), DossierError> {
        let flagged = match self.dossiers.dossier(project)? {
            Some(dossier) => self.seriously_flagged(&dossier)?,
            None => Default::default(),
        };
        self.change_dossier(project, |dossier, now| {
            Ok(dossier.confirm_all_waiting(now, |entry| flagged.contains(&entry)))
        })
    }

    /// Adds a question for a later pass to research, last.
    pub fn add_dossier_question(
        &self,
        project: VideoProjectId,
        text: &str,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.add_question(text))?
            .0)
    }

    /// Changes a question's text: it is open again.
    pub fn edit_dossier_question(
        &self,
        project: VideoProjectId,
        index: usize,
        text: &str,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.edit_question(index, text))?
            .0)
    }

    /// Moves a question to `to`: earlier ones are researched first.
    pub fn move_dossier_question(
        &self,
        project: VideoProjectId,
        index: usize,
        to: usize,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.move_question(index, to))?
            .0)
    }

    pub fn remove_dossier_question(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.remove_question(index))?
            .0)
    }

    /// Adds a media term the user typed, last (#440).
    pub fn add_dossier_media_term(
        &self,
        project: VideoProjectId,
        term: &str,
        shows: &str,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.add_media_term(term, shows))?
            .0)
    }

    /// Changes a media term and what it shows.
    pub fn edit_dossier_media_term(
        &self,
        project: VideoProjectId,
        index: usize,
        term: &str,
        shows: &str,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| {
                dossier.edit_media_term(index, term, shows)
            })?
            .0)
    }

    pub fn remove_dossier_media_term(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<Dossier, DossierError> {
        Ok(self
            .change_dossier(project, |dossier, _| dossier.remove_media_term(index))?
            .0)
    }

    /// The names of the video's real people; none without a dossier.
    pub fn real_people(&self, project: VideoProjectId) -> Result<RealPeople, RepositoryError> {
        Ok(self
            .dossiers
            .dossier(project)?
            .map(|dossier| dossier.real_people())
            .unwrap_or_default())
    }

    /// The real person `prompt` names, if any: such a prompt is not sent
    /// to a model that draws or animates.
    pub fn real_person_in(
        &self,
        project: VideoProjectId,
        prompt: &str,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(self
            .real_people(project)?
            .named_in(prompt)
            .map(str::to_owned))
    }

    /// What `{{dossier}}` holds for `project`; `None` when it says
    /// nothing.
    pub(crate) fn dossier_text(
        &self,
        project: &VideoProject,
        used: DossierUse,
    ) -> Result<Option<String>, RepositoryError> {
        if project.is_ad() || project.is_highlight() {
            return Ok(None);
        }
        Ok(self
            .dossiers
            .dossier(project.id)?
            .and_then(|dossier| dossier.prompt_text(used)))
    }
}

/// Gives `values` the dossier's text, or [`NO_DOSSIER`].
pub(crate) fn insert_dossier_value(values: &mut TemplateValues, text: Option<&str>) {
    values.insert(
        TemplateVariable::Dossier,
        text.unwrap_or(NO_DOSSIER).to_owned(),
    );
}

/// Adds the dossier's text to `prompt` under its heading when `template`
/// can place it and does not. With nothing to say `prompt` is left exactly
/// as it was.
pub(crate) fn add_unplaced_dossier(
    prompt: &mut String,
    template: &TemplateBody,
    text: Option<&str>,
) {
    let Some(text) = text else {
        return;
    };
    if !template
        .kind()
        .variables()
        .contains(&TemplateVariable::Dossier)
        || template.uses(TemplateVariable::Dossier)
    {
        return;
    }
    *prompt = format!(
        "{}\n\n{DOSSIER_HEADING}:\n<dossier>\n{text}\n</dossier>",
        prompt.trim_end()
    );
}

/// Copies the source's dossier to a new version in another language: the
/// entries stay as they are.
/// The id the copy of `entry` takes in `version`'s dossier: new for the
/// version, and always the same for the pair, so a version's compositions
/// name their entries' copies even when the dossier is copied after the
/// plan, on a retry (#472).
pub(crate) fn version_entry_id(version: VideoProjectId, entry: DossierEntryId) -> DossierEntryId {
    let mixed = version.as_uuid().as_u128() ^ entry.as_uuid().as_u128();
    uuid::Builder::from_random_bytes(mixed.to_be_bytes())
        .into_uuid()
        .into()
}

pub(crate) fn carry_dossier_to_version(
    dossiers: &dyn DossierRepository,
    runs: &dyn RunAheadRepository,
    source: VideoProjectId,
    version: VideoProjectId,
) -> Result<(), RepositoryError> {
    let Some(dossier) = dossiers.dossier(source)? else {
        return Ok(());
    };
    let entries = dossier
        .entries()
        .iter()
        // A version is of the same project: an entry saved to the World
        // stays linked to it.
        // Each copy takes the id the version's compositions name (#472),
        // the same however often the copy is made.
        .map(|entry| bardo_domain::DossierEntry {
            id: version_entry_id(version, entry.id),
            ..entry.clone()
        })
        .collect();
    dossiers.save_dossier(
        &Dossier::restore(version, dossier.marks(), entries, dossier.created_at)
            .with_research(dossier.questions().to_vec(), dossier.media_terms().to_vec()),
    )?;
    // What nobody looked at in the source nobody looked at in its version
    // (#506): each has its own state from here on.
    let unseen: Vec<Unseen> = runs
        .unseen(source)?
        .into_iter()
        .filter(|unseen| unseen.thing.kind == UnseenKind::DossierEntry)
        .map(|unseen| Unseen {
            project: version,
            thing: UnseenThing::entry(version_entry_id(version, unseen.thing.id.into())),
            run: None,
            ..unseen
        })
        .collect();
    if unseen.is_empty() {
        return Ok(());
    }
    runs.note_unseen(&unseen)
}

/// Refuses a prompt for a model that draws or animates while it names a
/// real person of `project`'s dossier: nothing is sent, and the failure
/// says which name to take out. `what` says what the prompt was for, for
/// the failure's detail.
pub(crate) fn refuse_real_person(
    dossiers: &dyn DossierRepository,
    project: VideoProjectId,
    prompt: &str,
    what: &str,
) -> Result<(), bardo_domain::JobFailure> {
    let people = dossiers
        .dossier(project)
        .map_err(|error| bardo_domain::JobFailure::unexpected(error.to_string()))?
        .map(|dossier| dossier.real_people())
        .unwrap_or_default();
    match people.named_in(prompt) {
        None => Ok(()),
        Some(name) => Err(bardo_domain::JobFailure::new(
            bardo_domain::JobFailureKind::RealPerson,
            format!("{what}: its prompt names {name}, a real person of the video's dossier"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{
        DossierEntry, EntryKind, EntryOrigin, EntrySource, JobFailureKind, JobState, Mark,
        Narration, NarrationRepository, REAL_PEOPLE_RULE, RenderedPrompt, ScenePlanRepository,
        TemplateKind,
    };

    use super::*;
    use crate::scenes::tests::{Harness, done, project, wait_done};
    use crate::{BudgetConsent, LooseVideoDraft, Stage, StageNote, StageState, opening_stage};

    fn facts() -> Marks {
        Marks::of(&[Mark::Fact])
    }

    fn typed(mark: Mark, kind: EntryKind, name: &str, text: &str) -> EntryDraft {
        EntryDraft {
            mark,
            kind,
            name: name.to_owned(),
            when: String::new(),
            text: text.to_owned(),
            address: String::new(),
        }
    }

    /// An entry a model wrote, waiting for the user.
    fn suggestion(mark: Mark, kind: EntryKind, name: Option<&str>, text: &str) -> DossierEntry {
        DossierEntry {
            id: DossierEntryId::new(),
            mark,
            kind,
            name: name.map(str::to_owned),
            when: None,
            text: text.to_owned(),
            arrived: String::new(),
            origin: EntryOrigin::Model,
            state: EntryState::Suggested,
            sources: vec![EntrySource {
                address: "https://example.org/probe".to_owned(),
                title: "The probe".to_owned(),
                read_at: Some(SystemTime::now()),
            }],
            added_at: SystemTime::now(),
            world_item: None,
            changed_at: SystemTime::now(),
        }
    }

    fn suggest(app: &Bardo, video: VideoProjectId, entry: DossierEntry) {
        let mut dossier = app.dossiers.dossier(video).unwrap().unwrap();
        dossier.add_suggested(entry).unwrap();
        app.dossiers.save_dossier(&dossier).unwrap();
    }

    /// The two requests a dossier reaches, as they would be sent now: the
    /// script's and the scene plan's.
    fn requests(app: &Bardo, video: &VideoProject) -> [RenderedPrompt; 2] {
        let video = app.themes.project(video.id).unwrap().unwrap();
        let script = app
            .channel_template(TemplateKind::Script, video.channel)
            .unwrap();
        let plan = app
            .channel_template(TemplateKind::ImagePrompt, video.channel)
            .unwrap();
        let narration: Narration = app.narrations.narration(video.id).unwrap().unwrap();
        [
            app.render_script(&video, &script, None).unwrap().0,
            app.render_plan(&video, &narration, &plan).unwrap().0,
        ]
    }

    fn stage(app: &Bardo, video: VideoProjectId) -> crate::StageStatus {
        let script = app.script(video).unwrap();
        script.dossier.map_or_else(
            || panic!("no Dossier stage"),
            |_| {
                let stages = crate::project_stages(
                    &script,
                    &app.narration(video).unwrap(),
                    &app.scenes(video).unwrap(),
                    &app.render_summary(video).unwrap(),
                    &app.export_summary(video).unwrap(),
                );
                stages[0]
            },
        )
    }

    #[test]
    fn a_row_leads_with_what_its_state_calls_for_and_keeps_the_rest_in_its_menu() {
        use EntryAction::*;
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        // A disabled start says what is missing.
        assert_eq!(start_refusal(Marks::default()), Some(Text::DossierNoMarks));
        assert_eq!(start_refusal(facts()), None);
        app.start_dossier(video.id, Marks::of(&[Mark::Fact, Mark::Fiction]))
            .unwrap();
        suggest(
            &app,
            video.id,
            suggestion(Mark::Fact, EntryKind::Point, None, "It went silent."),
        );
        app.add_dossier_entry(
            video.id,
            &typed(Mark::Fact, EntryKind::Point, "", "It never came back."),
        )
        .unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Fiction,
                EntryKind::Place,
                "Harbour",
                "A grey harbour.",
            ),
        )
        .unwrap();
        let view = app.dossier_view(video.id).unwrap();
        let dossier = view.dossier.clone().unwrap();
        let of = |text: &str| {
            let entry = dossier.entries().iter().find(|e| e.text == text).unwrap();
            view.entry_actions(entry)
        };
        // Waiting: Confirm on the row.
        let waiting = of("It went silent.");
        assert_eq!(waiting.lead, Some(Confirm));
        assert_eq!(waiting.menu, [Edit, Reject, Delete]);
        // Confirmed: nothing to press first.
        let confirmed = of("It never came back.");
        assert_eq!(confirmed.lead, None);
        assert_eq!(confirmed.menu, [Edit, Reject, Delete]);
        // A confirmed fiction place leads with the World it can go to: a
        // project's video offers the project's, and the library's under
        // the menu; a loose video's only the library's.
        let harbour = dossier
            .entries()
            .iter()
            .find(|e| e.text == "A grey harbour.")
            .unwrap();
        assert!(view.saveable.contains(&harbour.id));
        let mut in_project = view.clone();
        in_project.has_project_world = true;
        let place = in_project.entry_actions(harbour);
        assert_eq!(place.lead, Some(SaveToProjectWorld));
        assert_eq!(place.menu, [Edit, Reject, SaveToLibrary, Delete]);
        let mut loose = view.clone();
        loose.has_project_world = false;
        let place = loose.entry_actions(harbour);
        assert_eq!(place.lead, Some(SaveToLibrary));
        assert_eq!(place.menu, [Edit, Reject, Delete]);
        // While a run is at work nothing is saved to the World.
        let mut busy = view.clone();
        busy.busy = true;
        assert_eq!(busy.entry_actions(harbour).lead, None);
        assert_eq!(busy.entry_actions(harbour).menu, [Edit, Reject, Delete]);
        // Rejected: Confirm brings it back; Reject is not offered twice.
        let silent = dossier
            .entries()
            .iter()
            .find(|e| e.text == "It went silent.")
            .unwrap();
        app.set_dossier_entry_state(video.id, silent.id, EntryState::Rejected)
            .unwrap();
        let view = app.dossier_view(video.id).unwrap();
        let rejected = view.entry_actions(view.dossier.as_ref().unwrap().entry(silent.id).unwrap());
        assert_eq!(rejected.lead, Some(Confirm));
        assert_eq!(rejected.menu, [Edit, Delete]);
        // Every action has its words.
        for action in [
            Confirm,
            Reject,
            Edit,
            Delete,
            SaveToProjectWorld,
            SaveToLibrary,
        ] {
            assert!(!app.text(action.label()).is_empty());
        }
    }

    #[test]
    fn the_summary_line_holds_the_title_and_the_angle_when_there_is_one() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let mut view = app.dossier_view(video.id).unwrap();
        view.title = " The probe ".to_owned();
        view.angle = "  ".to_owned();
        assert_eq!(view.summary(), ("The probe", None));
        view.angle = "What went wrong".to_owned();
        assert_eq!(view.summary(), ("The probe", Some("What went wrong")));
    }

    #[test]
    fn a_video_without_a_dossier_or_a_confirmed_entry_sends_what_it_sent() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let before = requests(&app, &video);
        assert!(!before[0].prompt.contains("<dossier>"));

        app.start_dossier(video.id, facts()).unwrap();
        assert_eq!(requests(&app, &video), before);
        // Waiting and rejected entries reach no prompt, and fiction no rule.
        suggest(
            &app,
            video.id,
            suggestion(
                Mark::Fact,
                EntryKind::Point,
                None,
                "The probe was lost in 1999.",
            ),
        );
        let rejected = suggestion(Mark::Fact, EntryKind::Point, None, "It was found.");
        let rejected_id = rejected.id;
        suggest(&app, video.id, rejected);
        app.set_dossier_entry_state(video.id, rejected_id, EntryState::Rejected)
            .unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Fiction,
                EntryKind::Person,
                "Captain Vega",
                "Invented.",
            ),
        )
        .unwrap();
        let entry = app
            .dossier_view(video.id)
            .unwrap()
            .dossier
            .unwrap()
            .entries()[2]
            .id;
        app.set_dossier_entry_state(video.id, entry, EntryState::Rejected)
            .unwrap();
        assert_eq!(requests(&app, &video), before);
    }

    #[test]
    fn confirmed_entries_are_added_after_the_prompt_under_the_dossiers_heading() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let [script, plan] = requests(&app, &video);
        app.start_dossier(video.id, Marks::of(&[Mark::Fact, Mark::Myth]))
            .unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Fact,
                EntryKind::Point,
                "",
                "The probe weighed 600 kg.",
            ),
        )
        .unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Myth,
                EntryKind::Thing,
                "Last signal",
                "Said to hold a voice.",
            ),
        )
        .unwrap();
        let [dossier_script, dossier_plan] = requests(&app, &video);
        let entries = "Facts: state these as fact:\n- Point: The probe weighed 600 kg.\n\n\
            Myths and legends: tell these as a legend or a claim, never as fact:\n\
            - Thing, Last signal: Said to hold a voice.";
        let heading = format!("\n\n{DOSSIER_HEADING}:\n<dossier>\n");
        assert_eq!(
            dossier_script.prompt,
            format!("{}{heading}{entries}\n</dossier>", script.prompt.trim_end())
        );
        assert_eq!(dossier_script.instructions, script.instructions);
        assert_eq!(
            dossier_plan.prompt,
            format!(
                "{}{heading}{entries}\n</dossier>\n\n{}",
                plan.prompt.trim_end(),
                crate::found_scenes::RECONSTRUCTION_RULE
            )
        );

        // A real person: the planner is told how real people are shown,
        // and the script is not.
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Fact,
                EntryKind::Person,
                "Ada Ruiz",
                "Led the mission.",
            ),
        )
        .unwrap();
        let [script, plan] = requests(&app, &video);
        assert!(!script.prompt.contains(REAL_PEOPLE_RULE));
        assert!(
            script
                .prompt
                .contains("- Person, Ada Ruiz: Led the mission.")
        );
        assert!(
            plan.prompt
                .contains(&format!("<dossier>\n{REAL_PEOPLE_RULE}\n\nFacts"))
        );
    }

    #[test]
    fn a_template_that_places_the_dossier_decides_where_and_it_is_not_added_twice() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        app.save_template(
            TemplateKind::Script,
            "",
            "Theme: {{theme_title}}\nKnown: [{{dossier}}]",
        )
        .unwrap();
        let [script, _] = requests(&app, &video);
        assert_eq!(
            script.prompt,
            format!("Theme: The probe that never came home\nKnown: [{NO_DOSSIER}]")
        );
        app.start_dossier(video.id, facts()).unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(Mark::Fact, EntryKind::Point, "", "It launched at dawn."),
        )
        .unwrap();
        let [script, plan] = requests(&app, &video);
        assert_eq!(
            script.prompt,
            "Theme: The probe that never came home\n\
             Known: [Facts: state these as fact:\n- Point: It launched at dawn.]"
        );
        // The scene plan's template was not edited: it gets it added,
        // before the rule on reconstructions (#444).
        assert!(plan.prompt.contains(&format!(
            "- Point: It launched at dawn.\n</dossier>\n\n{}",
            crate::found_scenes::RECONSTRUCTION_RULE
        )));
    }

    #[test]
    fn the_stage_is_optional_without_a_dossier_and_waits_on_suggested_entries() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let status = stage(&app, video.id);
        assert_eq!(status.stage, Stage::Dossier);
        assert_eq!(status.state, StageState::Optional);
        assert_eq!(status.note, StageNote::DossierOptional);
        let stages = crate::project_stages(
            &app.script(video.id).unwrap(),
            &app.narration(video.id).unwrap(),
            &app.scenes(video.id).unwrap(),
            &app.render_summary(video.id).unwrap(),
            &app.export_summary(video.id).unwrap(),
        );
        assert_eq!(opening_stage(&stages), Stage::Script, "it opens as before");

        app.start_dossier(video.id, facts()).unwrap();
        assert_eq!(stage(&app, video.id).state, StageState::Done);
        assert_eq!(stage(&app, video.id).note, StageNote::DossierEntries(0));
        suggest(
            &app,
            video.id,
            suggestion(Mark::Fact, EntryKind::Point, None, "Waiting."),
        );
        let status = stage(&app, video.id);
        assert_eq!(status.state, StageState::Attention);
        assert_eq!(status.note, StageNote::DossierWaiting(1));
        app.confirm_all_dossier_entries(video.id).unwrap();
        assert_eq!(stage(&app, video.id).note, StageNote::DossierEntries(1));
    }

    #[test]
    fn a_loose_video_has_the_stage_with_no_mark_ticked_and_an_ad_has_none() {
        let h = Harness::new();
        let app = crate::ad_angles::testing::start(&h);
        let loose = app
            .start_loose_video(LooseVideoDraft {
                title: "Lighthouses of the north".into(),
                angle: "Who kept them".into(),
                copy_from: None,
            })
            .unwrap();
        let view = app.dossier_view(loose.id).unwrap();
        assert_eq!(view.suggested_marks, Marks::default());
        assert_eq!(view.title, "Lighthouses of the north");
        assert_eq!(view.angle, "Who kept them");
        assert_eq!(stage(&app, loose.id).stage, Stage::Dossier);
        let themed = project(&app);
        assert_eq!(
            app.dossier_view(themed.id).unwrap().suggested_marks,
            facts()
        );

        let (_, _, ad) = crate::ad_angles::testing::ad_project(&h, &app);
        assert!(app.script(ad.id).unwrap().dossier.is_none());
        assert!(matches!(
            app.dossier_view(ad.id),
            Err(DossierError::NotOffered)
        ));
        assert!(matches!(
            app.start_dossier(ad.id, facts()),
            Err(DossierError::NotOffered)
        ));
    }

    #[test]
    fn entries_are_typed_edited_reviewed_and_deleted() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        assert!(matches!(
            app.add_dossier_entry(video.id, &typed(Mark::Fact, EntryKind::Point, "", "X")),
            Err(DossierError::NoDossier)
        ));
        assert!(matches!(
            app.start_dossier(video.id, Marks::default()),
            Err(DossierError::Dossier(bardo_domain::DossierError::NoMarks))
        ));
        app.start_dossier(video.id, facts()).unwrap();
        assert!(matches!(
            app.start_dossier(video.id, facts()),
            Err(DossierError::AlreadyStarted)
        ));
        let invalid = app
            .add_dossier_entry(video.id, &typed(Mark::Fact, EntryKind::Person, "", "Who?"))
            .unwrap_err();
        assert_eq!(invalid.field_errors(), [EntryFieldError::NameRequired]);
        assert_eq!(invalid.message(), None);

        let (dossier, id) = app
            .add_dossier_entry(
                video.id,
                &typed(
                    Mark::Myth,
                    EntryKind::Place,
                    "Dark Bay",
                    "Ships vanish there.",
                ),
            )
            .unwrap();
        assert!(dossier.marks().myth, "an entry's mark is switched on");
        assert_eq!(dossier.entry(id).unwrap().state, EntryState::Confirmed);
        assert!(matches!(
            app.set_dossier_marks(video.id, facts()),
            Err(DossierError::Dossier(
                bardo_domain::DossierError::MarkInUse(Mark::Myth)
            ))
        ));

        let model = suggestion(Mark::Fact, EntryKind::Point, None, "It flew 9 years.");
        let model_id = model.id;
        suggest(&app, video.id, model);
        suggest(
            &app,
            video.id,
            suggestion(Mark::Fact, EntryKind::Point, None, "It was blue."),
        );
        let (_, all) = app.confirm_all_dossier_entries(video.id).unwrap();
        assert_eq!((all.confirmed, all.skipped), (1, 1));
        let mut edited = typed(Mark::Fact, EntryKind::Point, "", "It flew 8 years.");
        edited.address = "https://example.org/log".into();
        let dossier = app.edit_dossier_entry(video.id, model_id, &edited).unwrap();
        let entry = dossier.entry(model_id).unwrap();
        assert_eq!(
            (entry.state, entry.origin, entry.sources.len()),
            (EntryState::Confirmed, EntryOrigin::Typed, 2)
        );
        app.set_dossier_entry_state(video.id, model_id, EntryState::Rejected)
            .unwrap();
        let dossier = app.delete_dossier_entry(video.id, id).unwrap();
        assert!(dossier.entry(id).is_none());
        app.set_dossier_marks(video.id, facts()).unwrap();
        assert!(matches!(
            app.delete_dossier_entry(video.id, id),
            Err(DossierError::Dossier(
                bardo_domain::DossierError::EntryNotFound
            ))
        ));
    }

    #[test]
    fn a_scene_whose_prompt_names_a_real_person_is_not_drawn_until_the_name_is_gone() {
        let h = Harness::new();
        let app = h.start();
        let (video, _) = h.planned_project(&app);
        app.start_dossier(video.id, facts()).unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Fact,
                EntryKind::Person,
                "Ada Ruiz",
                "Led the mission.",
            ),
        )
        .unwrap();
        app.edit_scene_prompt(video.id, 1, "ADA RUÍZ waving at the probe")
            .unwrap();
        assert_eq!(
            app.real_person_in(video.id, "ADA RUÍZ waving").unwrap(),
            Some("Ada Ruiz".to_owned())
        );
        let job = wait_done(
            &app,
            app.generate_scene_images(video.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::RealPerson);
        let prompts = h.images.prompts();
        assert_eq!(prompts.len(), 2, "the other scenes are drawn");
        assert!(prompts.iter().all(|prompt| !prompt.contains("RUÍZ")));
        let plan = app.scene_plans.scene_plan(video.id).unwrap().unwrap();
        assert_eq!(plan.scenes()[1].failure(), Some(JobFailureKind::RealPerson));
        assert!(plan.scenes()[1].picture().is_none());

        // Shown by role, it is drawn.
        app.edit_scene_prompt(video.id, 1, "The mission's leader waving at the probe")
            .unwrap();
        done(
            &app,
            app.generate_scene_images(video.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.images.prompts().len(), 3);
    }

    #[test]
    fn a_clip_whose_motion_prompt_names_a_real_person_is_not_submitted() {
        let h = Harness::new();
        let app = h.start();
        let (video, _) = h.drawn_project(&app);
        app.start_dossier(video.id, Marks::of(&[Mark::Myth]))
            .unwrap();
        app.add_dossier_entry(
            video.id,
            &typed(
                Mark::Myth,
                EntryKind::Person,
                "Jon Kell",
                "Said to have seen it.",
            ),
        )
        .unwrap();
        app.edit_scene_motion_prompt(video.id, 0, "Jon Kell looks up as it passes")
            .unwrap();
        let job = wait_done(
            &app,
            app.generate_scene_clip(video.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::RealPerson);
        assert!(h.clips.submissions().is_empty(), "nothing was submitted");

        // A rejected entry no longer guards its name.
        let id = app
            .dossier_view(video.id)
            .unwrap()
            .dossier
            .unwrap()
            .entries()[0]
            .id;
        app.set_dossier_entry_state(video.id, id, EntryState::Rejected)
            .unwrap();
        done(
            &app,
            app.generate_scene_clip(video.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions().len(), 1);
    }

    #[test]
    fn a_version_in_another_language_gets_a_copy_of_the_dossier() {
        let h = Harness::new();
        let app = h.start();
        let source = project(&app);
        let version = project(&app);
        // No dossier: none to copy.
        carry_dossier_to_version(&*app.dossiers, &*app.runs_ahead, source.id, version.id).unwrap();
        assert_eq!(app.dossiers.dossier(version.id).unwrap(), None);

        app.start_dossier(source.id, facts()).unwrap();
        app.add_dossier_entry(
            source.id,
            &typed(Mark::Fact, EntryKind::Person, "Ada Baker", "Baked bread."),
        )
        .unwrap();
        carry_dossier_to_version(&*app.dossiers, &*app.runs_ahead, source.id, version.id).unwrap();
        let from = app.dossiers.dossier(source.id).unwrap().unwrap();
        let copy = app.dossiers.dossier(version.id).unwrap().unwrap();
        assert_eq!(copy.marks(), from.marks());
        assert_eq!(copy.entries().len(), 1);
        assert_eq!(copy.entries()[0].text, from.entries()[0].text);
        assert_ne!(copy.entries()[0].id, from.entries()[0].id);
        // The same id however often it is copied, as a version's
        // compositions name it (#472).
        assert_eq!(
            copy.entries()[0].id,
            version_entry_id(version.id, from.entries()[0].id)
        );
        carry_dossier_to_version(&*app.dossiers, &*app.runs_ahead, source.id, version.id).unwrap();
        let again = app.dossiers.dossier(version.id).unwrap().unwrap();
        assert_eq!(again.entries()[0].id, copy.entries()[0].id);
        // Each changes on its own afterwards.
        let id = copy.entries()[0].id;
        app.delete_dossier_entry(version.id, id).unwrap();
        assert_eq!(
            app.dossiers
                .dossier(source.id)
                .unwrap()
                .unwrap()
                .entries()
                .len(),
            1
        );
    }
}
