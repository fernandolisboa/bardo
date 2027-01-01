//! Learned styles (#382, `docs/spec/learned-styles.md`): a way of making
//! videos as written text, kept as a library item. This slice writes them
//! by hand: a style is created in a project or in the global library, its
//! sections and render line are checked against the name floor on every
//! save, and it is shared as every library item is (`sharing`).
//!
//! A style is used by another project's linked copy of it, by a channel
//! whose default it is and by a video whose own style it is
//! (`style_in_use`, #383).

use bardo_domain::{
    CopyKind, LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleText, LibraryItem,
    NameNotAllowed, PendingChange, PendingText, ProjectId, RepositoryError, StyleField,
    StyleFieldError, StyleNames, StyleProblem, StyleSection, field_problem,
};

use crate::{AppError, Bardo, SharingError, Text};

/// Why a learned style was not saved or deleted.
#[derive(Debug, thiserror::Error)]
pub enum LearnedStyleError {
    #[error("style not found")]
    NotFound,
    #[error("project not found")]
    ProjectNotFound,
    /// A linked copy is read-only: unlink it first.
    #[error("the style is a linked copy")]
    Linked,
    /// What each field holds that a style may not; nothing was saved.
    #[error("invalid: {0:?}")]
    Invalid(Vec<StyleFieldError>),
    /// Another style of the same owner has the name.
    #[error("the name is taken")]
    NameTaken,
    /// A learning job of the style is queued, running or still stopping:
    /// it is not deleted meanwhile.
    #[error("the style is being learned")]
    Learning,
    /// The style is used: deleting it needs the user to have seen where.
    #[error("in use: {0:?}")]
    InUse(Vec<LearnedStyleUse>),
    /// The field has no pending text any more (#385).
    #[error("no pending text")]
    PendingGone,
    /// A changed render line makes the images drawn in the style's learned
    /// look another look (#387): saving it needs the user to have seen
    /// how many. Nothing was saved.
    #[error("the look is in use: {0:?}")]
    LookInUse(crate::LookUse),
    /// The name cannot be allowed: off the style's list, or of the floor.
    #[error(transparent)]
    NameNotAllowed(NameNotAllowed),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<AppError> for LearnedStyleError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Repository(error) => LearnedStyleError::Repository(error),
        }
    }
}

impl LearnedStyleError {
    /// What the screen says; a field's problems are shown at the field.
    pub fn message(&self) -> Text {
        match self {
            LearnedStyleError::NotFound | LearnedStyleError::ProjectNotFound => {
                Text::LearnedStyleNotFound
            }
            LearnedStyleError::Linked => Text::SharingLinkedReadOnly,
            LearnedStyleError::Invalid(_) => Text::LearnedStyleInvalid,
            LearnedStyleError::NameTaken => Text::LearnedStyleNameTaken,
            LearnedStyleError::Learning => Text::ReferenceVideoBusy,
            LearnedStyleError::InUse(_) => Text::LearnedStyleInUse,
            LearnedStyleError::PendingGone => Text::PendingTextGone,
            LearnedStyleError::LookInUse(_) => Text::LearnedLookChanges,
            LearnedStyleError::NameNotAllowed(NameNotAllowed::Floor) => {
                Text::StyleNameFloorNotAllowed
            }
            LearnedStyleError::NameNotAllowed(NameNotAllowed::NotListed) => {
                Text::StyleNameNotListed
            }
            LearnedStyleError::Repository(_) => Text::LearnedStyleNotSaved,
        }
    }

    pub fn field_errors(&self) -> &[StyleFieldError] {
        match self {
            LearnedStyleError::Invalid(errors) => errors,
            _ => &[],
        }
    }
}

/// A field's pending text as its style shows it (#385): what the job
/// wrote, or what arrived in an item file, and what keeps it from being
/// accepted as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReview {
    pub pending: PendingText,
    /// A name of the floor or of the style's list it holds, or a limit it
    /// passes; `None` when it can be accepted as it is.
    pub problem: Option<StyleProblem>,
    /// What it changes in the field's saved text (#388), shown beside it.
    pub change: PendingChange,
}

/// One place a learned style is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LearnedStyleUse {
    /// The project of this name holds a linked copy that follows it.
    LinkedCopy { project: String },
    /// It is the default style of this channel (#383).
    ChannelDefault { project: String, channel: String },
    /// It is this video's own style (#383); a loose video has no project
    /// and no channel.
    Video {
        project: Option<(String, String)>,
        video: String,
    },
}

impl LearnedStyleUse {
    /// Whether the use ends with the style: a channel or a video that
    /// goes to no style. A linked copy stays, independent.
    pub fn is_style_in_use(&self) -> bool {
        !matches!(self, LearnedStyleUse::LinkedCopy { .. })
    }

    fn sort_key(&self) -> (u8, String) {
        match self {
            LearnedStyleUse::LinkedCopy { project } => (0, project.to_lowercase()),
            LearnedStyleUse::ChannelDefault { project, channel } => {
                (1, format!("{project}\n{channel}").to_lowercase())
            }
            LearnedStyleUse::Video { project, video } => (
                2,
                match project {
                    Some((project, channel)) => format!("{project}\n{channel}\n{video}"),
                    None => video.clone(),
                }
                .to_lowercase(),
            ),
        }
    }
}

impl Bardo {
    /// What a Styles screen lists: `project`'s own styles (its linked
    /// copies among them) and every global one it can use, or the global
    /// library's for `None`, ordered by name.
    pub fn learned_styles(
        &self,
        project: Option<ProjectId>,
    ) -> Result<Vec<LearnedStyle>, AppError> {
        Ok(self
            .styles
            .styles(self.profile.id)?
            .into_iter()
            .filter(|style| crate::usable_in(style.owner_project, project))
            .collect())
    }

    pub(crate) fn own_learned_style(
        &self,
        id: LearnedStyleId,
    ) -> Result<LearnedStyle, LearnedStyleError> {
        self.styles
            .style(id)?
            .filter(|style| style.owner == self.profile.id)
            .ok_or(LearnedStyleError::NotFound)
    }

    fn style_name_free(
        &self,
        owner: Option<ProjectId>,
        name: &str,
        except: Option<LearnedStyleId>,
    ) -> Result<(), LearnedStyleError> {
        let taken = self.styles.styles(self.profile.id)?.iter().any(|other| {
            other.owner_project == owner && Some(other.id) != except && other.text.same_name(name)
        });
        if taken {
            return Err(LearnedStyleError::NameTaken);
        }
        Ok(())
    }

    /// Adds a style written by hand to `owner` (`None`: the global
    /// library). Text that holds a name of the name floor, or a render
    /// line that begins as a catalog style does, is not saved.
    pub fn create_learned_style(
        &self,
        owner: Option<ProjectId>,
        draft: LearnedStyleDraft,
    ) -> Result<LearnedStyle, LearnedStyleError> {
        let style = self.new_learned_style(owner, draft)?;
        self.styles.save_style(&style)?;
        tracing::info!("created a learned style");
        Ok(style)
    }

    /// The style `draft` would be in `owner`, checked as
    /// [`Self::create_learned_style`] checks it, and not saved.
    pub(crate) fn new_learned_style(
        &self,
        owner: Option<ProjectId>,
        draft: LearnedStyleDraft,
    ) -> Result<LearnedStyle, LearnedStyleError> {
        if let Some(project) = owner
            && !self.own_project_exists(project)?
        {
            return Err(LearnedStyleError::ProjectNotFound);
        }
        let text = LearnedStyleText::validate(draft).map_err(LearnedStyleError::Invalid)?;
        self.style_name_free(owner, text.name(), None)?;
        Ok(LearnedStyle::new(
            self.profile.id,
            owner,
            text,
            bardo_domain::now(),
        ))
    }

    /// Saves the style's name and text, checked as a new style's and
    /// against the style's list of names. A linked copy is read-only. A
    /// changed render line whose look has images needs `confirmed` (the
    /// user saw how many, #387): otherwise nothing is saved and the error
    /// carries the count.
    pub fn edit_learned_style(
        &self,
        id: LearnedStyleId,
        draft: LearnedStyleDraft,
        confirmed: bool,
    ) -> Result<LearnedStyle, LearnedStyleError> {
        let mut style = self.own_learned_style(id)?;
        if self.is_linked_copy(LibraryItem::Style(id)) {
            return Err(LearnedStyleError::Linked);
        }
        // Held to the style's own list of names too (#385).
        let text = LearnedStyleText::validate_with(draft, &style.names)
            .map_err(LearnedStyleError::Invalid)?;
        // A name that stays is never asked about again.
        if !style.text.same_name(text.name()) {
            self.style_name_free(style.owner_project, text.name(), Some(id))?;
        }
        if text == style.text {
            return Ok(style);
        }
        self.line_change_seen(&style, text.render_line(), confirmed)?;
        style.text = text;
        style.updated_at = bardo_domain::now();
        self.styles.save_style(&style)?;
        Ok(style)
    }

    /// Where the style is used: the projects whose linked copy follows
    /// it, the channels whose default it is and the videos whose own
    /// style it is.
    pub fn learned_style_uses(
        &self,
        id: LearnedStyleId,
    ) -> Result<Vec<LearnedStyleUse>, LearnedStyleError> {
        self.own_learned_style(id)?;
        let mut uses = Vec::new();
        for copy in self
            .world_book
            .sharing
            .linked_copies(LibraryItem::Style(id))?
        {
            let LibraryItem::Style(copy) = copy else {
                continue;
            };
            if let Some(project) = self.styles.style(copy)?.and_then(|copy| copy.owner_project) {
                uses.push(LearnedStyleUse::LinkedCopy {
                    project: self.project_name(project),
                });
            }
        }
        // The channels whose default it is and the videos whose own style
        // it is (#383), in every project, archived ones included.
        let users = self.styles.style_users(id)?;
        for channel in users.channels {
            if let Some(channel) = self.channels.get(channel)? {
                uses.push(LearnedStyleUse::ChannelDefault {
                    project: self.project_name(channel.project),
                    channel: channel.details.name().to_owned(),
                });
            }
        }
        for video in users.videos {
            let Some(video) = self.themes.project(video)? else {
                continue;
            };
            let channel = match video.channel {
                Some(channel) => self.channels.get(channel)?,
                None => None,
            };
            uses.push(LearnedStyleUse::Video {
                project: channel.map(|channel| {
                    (
                        self.project_name(channel.project),
                        channel.details.name().to_owned(),
                    )
                }),
                video: video.title,
            });
        }
        uses.sort_by_key(LearnedStyleUse::sort_key);
        Ok(uses)
    }

    /// Deletes the style. While it is used, the delete needs `confirmed`
    /// (the user saw where): otherwise nothing is deleted and the error
    /// carries the uses. Its linked copies become independent, each saying
    /// so once; the channels and videos that used it go to no style, and
    /// what was written with it stays.
    pub fn delete_learned_style(
        &self,
        id: LearnedStyleId,
        confirmed: bool,
    ) -> Result<(), LearnedStyleError> {
        let uses = self.learned_style_uses(id)?;
        if self.style_is_learning(id) {
            return Err(LearnedStyleError::Learning);
        }
        if !confirmed && !uses.is_empty() {
            return Err(LearnedStyleError::InUse(uses));
        }
        // Its boards' files go with it (#389), once its rows are gone.
        let boards = self
            .styles
            .style(id)?
            .map(|style| (style.owner_project, self.board_stills_of(&style)));
        self.styles.delete_style(id)?;
        if let Some((owner, stills)) = boards {
            self.remove_board_files(owner, &stills);
        }
        tracing::info!("deleted a learned style");
        Ok(())
    }

    /// Refuses a change of `style`'s render line to `line` the user has not
    /// seen: one that leaves images of its look in another look.
    fn line_change_seen(
        &self,
        style: &LearnedStyle,
        line: &str,
        confirmed: bool,
    ) -> Result<(), LearnedStyleError> {
        let Some(look) = bardo_domain::LearnedLook::new(style.text.render_line()) else {
            return Ok(());
        };
        if confirmed || bardo_domain::LearnedLook::new(line).as_ref() == Some(&look) {
            return Ok(());
        }
        let used = self.look_use(style.id, &look)?;
        // Pictures kept for the line matter only to a style something
        // uses: another style with the same line keeps them.
        let pictures_matter = used.pictures > 0 && !self.learned_style_uses(style.id)?.is_empty();
        if used.videos == 0 && !pictures_matter {
            return Ok(());
        }
        Err(LearnedStyleError::LookInUse(used))
    }

    /// Makes an independent copy of a global style, owned by `project`,
    /// as `name` (`None`: the original's). A name the project has is
    /// refused with a suggestion.
    pub fn bring_learned_style_into_project(
        &self,
        id: LearnedStyleId,
        project: ProjectId,
        name: Option<&str>,
    ) -> Result<LearnedStyle, SharingError> {
        let item = LibraryItem::Style(id);
        let facts = self.item_facts(item)?;
        if facts.owner.is_some() {
            return Err(SharingError::NotShareable);
        }
        if !self.own_project_exists(project)? {
            return Err(SharingError::ProjectNotFound);
        }
        let copied = self.copy_into(item, &facts, Some(project), CopyKind::Independent, name)?;
        let LibraryItem::Style(copy) = copied else {
            return Err(SharingError::NotFound);
        };
        self.styles.style(copy)?.ok_or(SharingError::NotFound)
    }

    /// The style's own, to review: not a linked copy, and not while a
    /// learning of it is at work, which writes its names and pending text.
    fn style_to_review(&self, id: LearnedStyleId) -> Result<LearnedStyle, LearnedStyleError> {
        let style = self.own_learned_style(id)?;
        if self.is_linked_copy(LibraryItem::Style(id)) {
            return Err(LearnedStyleError::Linked);
        }
        if self.style_is_learning(id) {
            return Err(LearnedStyleError::Learning);
        }
        Ok(style)
    }

    /// The style's pending text, field by field, each checked against the
    /// name floor and the style's list (#385). A linked copy has none.
    pub fn style_pending_text(
        &self,
        id: LearnedStyleId,
    ) -> Result<Vec<PendingReview>, LearnedStyleError> {
        let style = self.own_learned_style(id)?;
        if self.is_linked_copy(LibraryItem::Style(id)) {
            return Ok(Vec::new());
        }
        Ok(self
            .styles
            .pending_text(id)?
            .into_iter()
            .map(|pending| PendingReview {
                problem: field_problem(pending.field, &pending.text, &style.names),
                change: PendingChange::between(style.text.field(pending.field), &pending.text),
                pending,
            })
            .collect())
    }

    /// Accepts the field's pending text as `text` (the pending text as
    /// the user edited it): it becomes the field's text, still editable,
    /// and the pending text goes. Text that holds a name of the floor or
    /// of the style's list not allowed in the field, or passes the
    /// field's limit, is refused and nothing changes. The other fields
    /// are left as they are saved.
    ///
    /// An accepted render line that changes the line is held as an edited
    /// one is: it needs `confirmed` while the look has images.
    pub fn accept_pending_text(
        &self,
        id: LearnedStyleId,
        field: StyleField,
        text: &str,
        confirmed: bool,
    ) -> Result<LearnedStyle, LearnedStyleError> {
        let mut style = self.style_to_review(id)?;
        if !self
            .styles
            .pending_text(id)?
            .iter()
            .any(|pending| pending.field == field)
        {
            return Err(LearnedStyleError::PendingGone);
        }
        let text = match field {
            StyleField::RenderLine => text.split_whitespace().collect::<Vec<_>>().join(" "),
            _ => text.trim().to_owned(),
        };
        if let Some(problem) = field_problem(field, &text, &style.names) {
            return Err(LearnedStyleError::Invalid(vec![StyleFieldError {
                field,
                problem,
            }]));
        }
        let mut draft = LearnedStyleDraft::from(&style.text);
        match field {
            StyleField::Name => return Err(LearnedStyleError::PendingGone),
            StyleField::RenderLine => {
                self.line_change_seen(&style, &text, confirmed)?;
                draft.render_line = text;
            }
            StyleField::Section(section) => *draft.section_mut(section) = text,
        }
        style.text = LearnedStyleText::restore(draft);
        style.updated_at = bardo_domain::now();
        self.styles.save_style(&style)?;
        self.styles.discard_pending_text(id, field)?;
        tracing::info!("accepted a style's pending text");
        Ok(style)
    }

    /// Discards the field's pending text; the field's own text stays.
    pub fn discard_pending_text(
        &self,
        id: LearnedStyleId,
        field: StyleField,
    ) -> Result<(), LearnedStyleError> {
        self.style_to_review(id)?;
        self.styles.discard_pending_text(id, field)?;
        Ok(())
    }

    /// Allows a name of the style's list in one section, where it is an
    /// ordinary word or a subject the section needs; it stays refused in
    /// the other sections and in the render line. A name of the floor is
    /// never allowed.
    pub fn allow_style_name(
        &self,
        id: LearnedStyleId,
        section: StyleSection,
        name: &str,
    ) -> Result<StyleNames, LearnedStyleError> {
        let mut style = self.style_to_review(id)?;
        style
            .names
            .allow(section, name)
            .map_err(LearnedStyleError::NameNotAllowed)?;
        self.styles.save_style_names(id, &style.names)?;
        Ok(style.names)
    }

    /// Refuses a name in a section again.
    pub fn refuse_style_name(
        &self,
        id: LearnedStyleId,
        section: StyleSection,
        name: &str,
    ) -> Result<StyleNames, LearnedStyleError> {
        let mut style = self.style_to_review(id)?;
        style.names.refuse(section, name);
        self.styles.save_style_names(id, &style.names)?;
        Ok(style.names)
    }

    /// What is wrong with a field, as its screen says it.
    pub fn style_problem_text(&self, problem: &StyleProblem) -> String {
        match problem {
            StyleProblem::Required => self.text(Text::LearnedStyleNameRequired).into_owned(),
            StyleProblem::TooLong => self.text(Text::LearnedStyleTooLong).into_owned(),
            StyleProblem::HoldsName(name) => {
                self.text_with(Text::LearnedStyleHoldsName, &[("name", name)])
            }
            StyleProblem::HoldsListedName(name) => {
                self.text_with(Text::LearnedStyleHoldsListedName, &[("name", name)])
            }
            StyleProblem::CatalogOpening(style) => self.text_with(
                Text::LearnedStyleCatalogOpening,
                &[("opening", style.opening())],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_domain::{
        LibraryKind, ProjectColor, ProjectDraft, StyleField, StyleSection, VisualStyle,
    };
    use bardo_storage::{Database, MemoryProjectFolders, MemorySecretStore, MemoryTrash};

    use super::*;
    use crate::item_file::ItemFileError;
    use crate::{Repositories, testing};

    fn start() -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories = Repositories {
            trash: Arc::new(MemoryTrash::default()) as _,
            ..Repositories::shared(Arc::clone(&db), Arc::new(MemorySecretStore::default()))
        };
        let _disk = MemoryProjectFolders::for_database(&db);
        Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap()
    }

    fn project(app: &Bardo, name: &str) -> ProjectId {
        app.create_project(ProjectDraft {
            name: name.into(),
            color: ProjectColor::Teal,
        })
        .unwrap()
        .id
    }

    fn draft(name: &str) -> LearnedStyleDraft {
        let mut draft = LearnedStyleDraft {
            name: name.into(),
            render_line: "Soft gouache shapes on warm paper, low contrast.".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Visual) = "Close on hands, then a wide.".into();
        *draft.section_mut(StyleSection::Pacing) = "Scenes of four to six seconds.".into();
        *draft.section_mut(StyleSection::Script) = "Opens on a question.".into();
        *draft.section_mut(StyleSection::Music) = "Sparse piano, slow.".into();
        *draft.section_mut(StyleSection::Narration) = "Short lines, long pauses.".into();
        *draft.section_mut(StyleSection::Themes) = "Small inventions.".into();
        draft
    }

    fn names(styles: &[LearnedStyle]) -> Vec<&str> {
        styles.iter().map(LearnedStyle::name).collect()
    }

    fn style_of(item: LibraryItem) -> LearnedStyleId {
        match item {
            LibraryItem::Style(id) => id,
            other => panic!("not a style: {other:?}"),
        }
    }

    #[test]
    fn a_style_is_created_in_a_project_or_in_the_global_library() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let own = app
            .create_learned_style(Some(space), draft("Quiet explainer"))
            .unwrap();
        let global = app.create_learned_style(None, draft("Atlas")).unwrap();
        assert_eq!(own.owner_project, Some(space));
        assert!(global.is_global());
        assert_eq!(own.text.section(StyleSection::Music), "Sparse piano, slow.");

        // A project lists its own and every global one; the global
        // library lists its own.
        assert_eq!(
            names(&app.learned_styles(Some(space)).unwrap()),
            ["Atlas", "Quiet explainer"]
        );
        assert_eq!(names(&app.learned_styles(Some(sea)).unwrap()), ["Atlas"]);
        assert_eq!(names(&app.learned_styles(None).unwrap()), ["Atlas"]);

        // Names are unique per owner, ignoring case.
        assert!(matches!(
            app.create_learned_style(Some(space), draft(" quiet EXPLAINER ")),
            Err(LearnedStyleError::NameTaken)
        ));
        app.create_learned_style(Some(sea), draft("Quiet explainer"))
            .unwrap();
        app.create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        assert!(matches!(
            app.create_learned_style(Some(ProjectId::new()), draft("Lost")),
            Err(LearnedStyleError::ProjectNotFound)
        ));
    }

    #[test]
    fn text_that_holds_a_floor_name_is_marked_and_not_saved() {
        let app = start();
        let mut named = draft("Atlas");
        *named.section_mut(StyleSection::Music) = "Strings, as in a Ghibli film.".into();
        named.render_line = "Oil painting: thick strokes.".into();
        let error = app.create_learned_style(None, named).unwrap_err();
        assert_eq!(error.message(), Text::LearnedStyleInvalid);
        let fields = error.field_errors().to_vec();
        assert_eq!(
            fields.iter().map(|e| e.field).collect::<Vec<_>>(),
            [
                StyleField::RenderLine,
                StyleField::Section(StyleSection::Music)
            ]
        );
        assert_eq!(
            fields[0].problem,
            StyleProblem::CatalogOpening(VisualStyle::OilPainting)
        );
        assert!(app.learned_styles(None).unwrap().is_empty());

        // An edit is held to the same check, and leaves the saved text.
        let saved = app.create_learned_style(None, draft("Atlas")).unwrap();
        let mut edit = draft("Atlas");
        *edit.section_mut(StyleSection::Themes) = "Like the Simpsons.".into();
        assert!(matches!(
            app.edit_learned_style(saved.id, edit, false),
            Err(LearnedStyleError::Invalid(_))
        ));
        assert_eq!(app.learned_styles(None).unwrap()[0].text, saved.text);

        // Each problem reads as a sentence that names what to take out.
        let holds = app.style_problem_text(&StyleProblem::HoldsName("ghibli"));
        assert!(holds.contains("ghibli"), "{holds}");
        let opening =
            app.style_problem_text(&StyleProblem::CatalogOpening(VisualStyle::OilPainting));
        assert!(opening.contains("Oil painting"), "{opening}");
    }

    #[test]
    fn an_edit_saves_the_text_and_keeps_names_unique() {
        let app = start();
        let space = project(&app, "Space");
        let style = app
            .create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        app.create_learned_style(Some(space), draft("Other"))
            .unwrap();
        let mut edit = draft("Atlas of ideas");
        *edit.section_mut(StyleSection::Pacing) = "One long take.".into();
        let saved = app.edit_learned_style(style.id, edit, false).unwrap();
        assert_eq!(saved.name(), "Atlas of ideas");
        assert_eq!(saved.text.section(StyleSection::Pacing), "One long take.");
        assert!(saved.updated_at >= app.own_learned_style(style.id).unwrap().created_at);
        assert!(matches!(
            app.edit_learned_style(style.id, draft("other"), false),
            Err(LearnedStyleError::NameTaken)
        ));
        // Saving what is there changes nothing.
        let same = app
            .edit_learned_style(style.id, LearnedStyleDraft::from(&saved.text), false)
            .unwrap();
        assert_eq!(same.text, saved.text);
        assert_eq!(
            same.updated_at,
            app.own_learned_style(style.id).unwrap().updated_at
        );
        assert!(matches!(
            app.edit_learned_style(LearnedStyleId::new(), draft("Lost"), false),
            Err(LearnedStyleError::NotFound)
        ));
    }

    #[test]
    fn a_linked_copy_follows_its_original_and_cannot_be_edited_until_unlinked() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let original = app
            .create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        let item = LibraryItem::Style(original.id);
        // Only what the user marked is offered to other projects.
        assert!(
            app.importable_items_for(LibraryKind::Style, sea)
                .unwrap()
                .is_empty()
        );
        app.set_item_shareable(item, true).unwrap();
        let offered = app.importable_items_for(LibraryKind::Style, sea).unwrap();
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].name, "Atlas");

        let linked = app
            .import_item_into(item, sea, CopyKind::Linked, None)
            .unwrap();
        let copy = style_of(linked);
        assert!(app.item_sharing(linked).unwrap().sharing.is_linked());
        assert!(matches!(
            app.edit_learned_style(copy, draft("Mine now"), false),
            Err(LearnedStyleError::Linked)
        ));

        let mut edit = draft("Atlas");
        *edit.section_mut(StyleSection::Script) = "Opens cold, on the result.".into();
        app.edit_learned_style(original.id, edit, false).unwrap();
        let followed = app.own_learned_style(copy).unwrap();
        assert_eq!(
            followed.text.section(StyleSection::Script),
            "Opens cold, on the result."
        );
        assert_eq!(names(&app.learned_styles(Some(sea)).unwrap()), ["Atlas"]);

        // Unlinked, it keeps the text and is the project's own to edit.
        app.unlink_item(linked).unwrap();
        let mut own = LearnedStyleDraft::from(&followed.text);
        *own.section_mut(StyleSection::Script) = "Opens on a joke.".into();
        app.edit_learned_style(copy, own, false).unwrap();
        assert_eq!(
            app.own_learned_style(original.id)
                .unwrap()
                .text
                .section(StyleSection::Script),
            "Opens cold, on the result."
        );
    }

    #[test]
    fn deleting_a_followed_style_shows_where_it_is_used_first() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let ocean = project(&app, "Ocean");
        let original = app
            .create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        let item = LibraryItem::Style(original.id);
        assert_eq!(app.learned_style_uses(original.id).unwrap(), []);
        app.set_item_shareable(item, true).unwrap();
        let in_sea = app
            .import_item_into(item, sea, CopyKind::Linked, None)
            .unwrap();
        app.import_item_into(item, ocean, CopyKind::Linked, Some("Atlas, linked"))
            .unwrap();
        // An independent copy is no use of it.
        app.export_item(item, ocean, Some("Atlas, own")).unwrap();
        let uses = [
            LearnedStyleUse::LinkedCopy {
                project: "Ocean".into(),
            },
            LearnedStyleUse::LinkedCopy {
                project: "Sea".into(),
            },
        ];
        assert_eq!(app.learned_style_uses(original.id).unwrap(), uses);
        match app.delete_learned_style(original.id, false) {
            Err(LearnedStyleError::InUse(shown)) => assert_eq!(shown, uses),
            other => panic!("{other:?}"),
        }
        assert!(app.own_learned_style(original.id).is_ok());

        app.delete_learned_style(original.id, true).unwrap();
        assert!(matches!(
            app.own_learned_style(original.id),
            Err(LearnedStyleError::NotFound)
        ));
        // The copies keep their text and say once what they followed.
        let sharing = app.item_sharing(in_sea).unwrap().sharing;
        assert!(!sharing.is_linked());
        assert_eq!(sharing.lost().unwrap().project, "Space");
        let kept = app.own_learned_style(style_of(in_sea)).unwrap();
        assert_eq!(kept.text, original.text);
        app.dismiss_unlinked(in_sea).unwrap();
        // A style nothing follows goes at once, a linked copy too.
        app.delete_learned_style(kept.id, false).unwrap();
    }

    #[test]
    fn make_global_keeps_every_project_using_the_one_style() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let original = app
            .create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        let item = LibraryItem::Style(original.id);
        app.set_item_shareable(item, true).unwrap();
        app.import_item_into(item, sea, CopyKind::Linked, None)
            .unwrap();
        app.create_learned_style(None, draft("Atlas")).unwrap();

        // The global library has the name: a suggestion comes back.
        let suggestion = match app.make_item_global(item, None, false) {
            Err(SharingError::NameClash { suggestion }) => suggestion,
            other => panic!("{other:?}"),
        };
        assert_eq!(suggestion, "Atlas (Space)");
        app.make_item_global(item, Some(&suggestion), false)
            .unwrap();
        let global = app.own_learned_style(original.id).unwrap();
        assert!(global.is_global());
        assert_eq!(global.text.render_line(), original.text.render_line());
        // Sea's linked copy became a reference to the global style: both
        // projects list the one style, and nothing follows anything.
        for project in [space, sea] {
            assert_eq!(
                names(&app.learned_styles(Some(project)).unwrap()),
                ["Atlas", "Atlas (Space)"]
            );
        }
        assert_eq!(app.learned_style_uses(original.id).unwrap(), []);
        assert!(
            app.sharing_in(Some(sea), LibraryKind::Style)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_global_style_is_brought_into_a_project_as_its_own_copy() {
        let app = start();
        let space = project(&app, "Space");
        let global = app.create_learned_style(None, draft("Atlas")).unwrap();
        let copy = app
            .bring_learned_style_into_project(global.id, space, None)
            .unwrap();
        assert_eq!(copy.owner_project, Some(space));
        assert_eq!(copy.text, global.text);
        assert_ne!(copy.id, global.id);
        assert!(
            !app.item_sharing(LibraryItem::Style(copy.id))
                .unwrap()
                .sharing
                .is_linked()
        );
        match app.bring_learned_style_into_project(global.id, space, None) {
            Err(SharingError::NameClash { suggestion }) => {
                assert_eq!(suggestion, "Atlas (Global)");
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            app.bring_learned_style_into_project(copy.id, space, Some("Again")),
            Err(SharingError::NotShareable)
        ));
        // The copy goes its own way.
        let mut edit = draft("Atlas");
        *edit.section_mut(StyleSection::Music) = "Brass.".into();
        app.edit_learned_style(global.id, edit, false).unwrap();
        assert_eq!(
            app.own_learned_style(copy.id)
                .unwrap()
                .text
                .section(StyleSection::Music),
            "Sparse piano, slow."
        );
    }

    #[test]
    fn a_style_round_trips_through_an_item_file_as_an_independent_copy() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let original = app
            .create_learned_style(Some(space), draft("Atlas"))
            .unwrap();
        let item = LibraryItem::Style(original.id);
        assert_eq!(app.item_file_name(item).unwrap(), "Atlas.bardo-item");
        let file = app.item_file(item).unwrap();

        // Text and nothing else: no id, no owner, no project's name.
        let json: serde_json::Value = serde_json::from_str(&file).unwrap();
        assert_eq!(json["format"], "bardo-item");
        assert_eq!(json["kind"], "style");
        assert_eq!(json["version"], 2);
        assert_eq!(json["style"]["name"], "Atlas");
        assert_eq!(json["style"]["render_line"], original.text.render_line());
        assert_eq!(json["style"]["sections"]["music"], "Sparse piano, slow.");
        let keys: Vec<&str> = json["style"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["name", "render_line", "sections"]);
        assert!(!file.contains(&original.id.to_string()));
        assert!(!file.contains("Space"));

        let opened = app.open_item_text(&file, Some(sea), false).unwrap();
        let copy = app.own_learned_style(style_of(opened)).unwrap();
        assert_eq!(copy.owner_project, Some(sea));
        // The text arrives as pending text, field by field, for the user
        // to accept: the new style has its name and nothing else.
        assert_eq!(copy.name(), "Atlas");
        assert!(
            StyleSection::ALL
                .iter()
                .all(|s| copy.text.section(*s).is_empty())
        );
        assert!(copy.text.render_line().is_empty());
        let arrived = app.style_pending_text(copy.id).unwrap();
        assert_eq!(arrived.len(), 7);
        for review in &arrived {
            assert_eq!(review.problem, None);
            let original_text = match review.pending.field {
                StyleField::RenderLine => original.text.render_line(),
                StyleField::Section(section) => original.text.section(section),
                StyleField::Name => unreachable!(),
            };
            assert_eq!(review.pending.text, original_text);
        }
        assert_eq!(
            app.item_sharing(opened).unwrap().sharing,
            Default::default()
        );
        // Opened again, into the global library and beside itself.
        let global = app.open_item_text(&file, None, false).unwrap();
        assert!(app.own_learned_style(style_of(global)).unwrap().is_global());
        let again = app.open_item_text(&file, Some(sea), false).unwrap();
        assert_eq!(
            app.own_learned_style(style_of(again)).unwrap().name(),
            "Atlas (imported)"
        );
    }

    #[test]
    fn a_style_file_is_refused_by_the_version_check_of_a_bardo_that_does_not_know_it() {
        let app = start();
        let style = app.create_learned_style(None, draft("Atlas")).unwrap();
        let file = app.item_file(LibraryItem::Style(style.id)).unwrap();
        // The kinds every released Bardo reads stay at version 1; a style
        // is written one above it, so a Bardo from before styles says the
        // file is newer than it reads and to update.
        assert!(file.contains("\"version\": 2"));
        assert_eq!(crate::item_file::VERSION, 2);
        let template = app
            .item_file(Bardo::template_item(
                None,
                bardo_domain::TemplateKind::Script,
            ))
            .unwrap();
        assert!(template.contains("\"version\": 1"));
        // This build does the same with a file from a later one.
        let newer = file.replace("\"version\": 2", "\"version\": 3");
        match app.open_item_text(&newer, None, false) {
            Err(SharingError::File(error)) => {
                assert_eq!(error, ItemFileError::NewerVersion(3));
                assert_eq!(error.message(), Text::SharingNewerItemFile);
            }
            other => panic!("{other:?}"),
        }
        // A style in a file that claims the older version is no item file.
        let older = file.replace("\"version\": 2", "\"version\": 1");
        assert!(matches!(
            app.open_item_text(&older, None, false),
            Err(SharingError::File(ItemFileError::Invalid))
        ));
    }

    #[test]
    fn an_edited_style_file_is_held_to_the_name_floor() {
        let app = start();
        let style = app.create_learned_style(None, draft("Atlas")).unwrap();
        let file = app.item_file(LibraryItem::Style(style.id)).unwrap();
        for edited in [
            file.replace("Sparse piano, slow.", "A Disney ballad."),
            file.replace("Soft gouache shapes", "Watercolor painting: soft shapes"),
            file.replace("\"Atlas\"", "\"\""),
        ] {
            assert!(matches!(
                app.open_item_text(&edited, None, false),
                Err(SharingError::File(ItemFileError::Invalid))
            ));
        }
        assert_eq!(app.learned_styles(None).unwrap().len(), 1);
        // A style file on another kind's screen is another kind of item.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("atlas.bardo-item");
        app.save_item_file(LibraryItem::Style(style.id), &path)
            .unwrap();
        assert!(matches!(
            app.open_item_file_as(&path, LibraryKind::Narrator, None, false),
            Err(SharingError::WrongKind)
        ));
        app.open_item_file_as(&path, LibraryKind::Style, None, false)
            .unwrap();
    }

    #[test]
    fn a_style_file_carries_the_names_and_where_each_is_allowed() {
        let app = start();
        let style = app.create_learned_style(None, draft("Atlas")).unwrap();
        // Without names the file holds no list, as before.
        let plain = app.item_file(LibraryItem::Style(style.id)).unwrap();
        assert!(!plain.contains("\"names\""));

        let mut listed = StyleNames::default();
        listed.add(["Night Owl", "Gem Office Supplies"]);
        app.styles.save_style_names(style.id, &listed).unwrap();
        app.allow_style_name(style.id, StyleSection::Themes, "Night Owl")
            .unwrap();
        let file = app.item_file(LibraryItem::Style(style.id)).unwrap();
        let opened = app.open_item_text(&file, None, false).unwrap();
        let copy = app.own_learned_style(style_of(opened)).unwrap();
        assert_eq!(copy.names.names(), ["Night Owl", "Gem Office Supplies"]);
        assert_eq!(copy.names.allowed(StyleSection::Themes), ["Night Owl"]);
        assert!(copy.names.allowed(StyleSection::Script).is_empty());

        // A file whose text holds a listed name where it is not allowed
        // is held to the list as a typed style is.
        let edited = file.replace("Opens on a question.", "Opens as Night Owl does.");
        assert!(matches!(
            app.open_item_text(&edited, None, false),
            Err(SharingError::File(ItemFileError::Invalid))
        ));
        let allowed = file.replace("Small inventions.", "Small inventions, Night Owl's way.");
        app.open_item_text(&allowed, None, false).unwrap();
    }

    /// A style whose learning met `Night Owl` and the floor's `Disney`,
    /// with pending text in Themes, Script and the render line that names
    /// the first.
    fn reviewed(app: &Bardo) -> LearnedStyle {
        reviewed_in(app, None)
    }

    fn reviewed_in(app: &Bardo, owner: Option<ProjectId>) -> LearnedStyle {
        let style = app.create_learned_style(owner, draft("Atlas")).unwrap();
        let mut listed = StyleNames::default();
        listed.add(["Night Owl", "Disney"]);
        app.styles.save_style_names(style.id, &listed).unwrap();
        for (field, text) in [
            (
                StyleField::Section(StyleSection::Themes),
                "Night sky stories, as Night Owl tells them.",
            ),
            (
                StyleField::Section(StyleSection::Script),
                "Opens like Night Owl: a question.",
            ),
            (StyleField::RenderLine, "Ink and wash, Night Owl blues."),
        ] {
            app.styles
                .set_pending_text(
                    style.id,
                    &PendingText {
                        field,
                        text: text.into(),
                        written_at: SystemTime::now(),
                    },
                )
                .unwrap();
        }
        app.own_learned_style(style.id).unwrap()
    }

    #[test]
    fn allowing_a_name_in_one_section_leaves_it_refused_in_the_others() {
        let app = start();
        let style = reviewed(&app);
        let themes = StyleField::Section(StyleSection::Themes);
        let script = StyleField::Section(StyleSection::Script);
        let problems = |app: &Bardo| -> Vec<Option<StyleProblem>> {
            app.style_pending_text(style.id)
                .unwrap()
                .into_iter()
                .map(|review| review.problem)
                .collect()
        };
        let held = Some(StyleProblem::HoldsListedName("Night Owl".into()));
        assert_eq!(problems(&app), [held.clone(), held.clone(), held.clone()]);
        // Marked text cannot be accepted, and nothing changes.
        let refused = app.accept_pending_text(
            style.id,
            themes,
            "Night sky stories, as Night Owl tells them.",
            false,
        );
        assert!(matches!(refused, Err(LearnedStyleError::Invalid(_))));
        assert_eq!(
            app.own_learned_style(style.id)
                .unwrap()
                .text
                .section(StyleSection::Themes),
            "Small inventions."
        );

        // Allowed in Themes, it is accepted there and nowhere else.
        let names = app
            .allow_style_name(style.id, StyleSection::Themes, "night owl")
            .unwrap();
        assert_eq!(names.allowed(StyleSection::Themes), ["Night Owl"]);
        let accepted = app
            .accept_pending_text(
                style.id,
                themes,
                "Night sky stories, as Night Owl tells them.",
                false,
            )
            .unwrap();
        assert_eq!(
            accepted.text.section(StyleSection::Themes),
            "Night sky stories, as Night Owl tells them."
        );
        assert!(matches!(
            app.accept_pending_text(style.id, script, "Opens like Night Owl: a question.", false),
            Err(LearnedStyleError::Invalid(_))
        ));
        assert!(matches!(
            app.accept_pending_text(
                style.id,
                StyleField::RenderLine,
                "Ink and wash, Night Owl blues.",
                false
            ),
            Err(LearnedStyleError::Invalid(_))
        ));
        // Typed text is held to the same list.
        let mut typed = LearnedStyleDraft::from(&accepted.text);
        *typed.section_mut(StyleSection::Music) = "Night Owl's piano.".into();
        assert!(matches!(
            app.edit_learned_style(style.id, typed, false),
            Err(LearnedStyleError::Invalid(_))
        ));
        // Edited before it is accepted, the name is gone and it passes.
        let script_now = app
            .accept_pending_text(style.id, script, "Opens on a question, then waits.", false)
            .unwrap();
        assert_eq!(
            script_now.text.section(StyleSection::Script),
            "Opens on a question, then waits."
        );
        assert_eq!(app.style_pending_text(style.id).unwrap().len(), 1);
        assert!(matches!(
            app.accept_pending_text(style.id, script, "Again.", false),
            Err(LearnedStyleError::PendingGone)
        ));

        // A name of the floor is never allowed, even when listed.
        assert!(matches!(
            app.allow_style_name(style.id, StyleSection::Themes, "Disney"),
            Err(LearnedStyleError::NameNotAllowed(NameNotAllowed::Floor))
        ));
        assert!(matches!(
            app.allow_style_name(style.id, StyleSection::Themes, "Pixel Fox"),
            Err(LearnedStyleError::NameNotAllowed(NameNotAllowed::NotListed))
        ));
        // Refused again, the accepted text stays, and is marked when edited.
        let names = app
            .refuse_style_name(style.id, StyleSection::Themes, "Night Owl")
            .unwrap();
        assert!(names.allowed(StyleSection::Themes).is_empty());
    }

    #[test]
    fn discarded_pending_text_leaves_the_section_as_it_was() {
        let app = start();
        let style = reviewed(&app);
        app.discard_pending_text(style.id, StyleField::Section(StyleSection::Script))
            .unwrap();
        let left: Vec<StyleField> = app
            .style_pending_text(style.id)
            .unwrap()
            .into_iter()
            .map(|review| review.pending.field)
            .collect();
        assert_eq!(
            left,
            [
                StyleField::RenderLine,
                StyleField::Section(StyleSection::Themes)
            ]
        );
        assert_eq!(app.own_learned_style(style.id).unwrap().text, style.text);
    }

    #[test]
    fn a_linked_copy_shows_no_pending_text_and_reviews_nothing() {
        let app = start();
        let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
        let style = reviewed_in(&app, Some(space));
        app.set_item_shareable(LibraryItem::Style(style.id), true)
            .unwrap();
        let linked = style_of(
            app.import_item_into(
                LibraryItem::Style(style.id),
                sea,
                bardo_domain::CopyKind::Linked,
                None,
            )
            .unwrap(),
        );
        assert!(app.style_pending_text(linked).unwrap().is_empty());
        assert!(matches!(
            app.discard_pending_text(linked, StyleField::RenderLine),
            Err(LearnedStyleError::Linked)
        ));
        assert!(matches!(
            app.allow_style_name(linked, StyleSection::Themes, "Night Owl"),
            Err(LearnedStyleError::Linked)
        ));
    }
}
