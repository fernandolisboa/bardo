//! Learned styles (#382): the `learned_style` table. A linked copy's text
//! is kept equal to its original's by the triggers of `sharing.rs`.

use bardo_domain::{
    LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleRepository, LearnedStyleText,
    ProfileId, ProjectId, RepositoryError, StyleSection,
};
use rusqlite::{Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT_STYLE: &str = "SELECT id, profile_id, owner_project_id, name, render_line, visual, \
     pacing, script, music, narration, themes, created_at, updated_at FROM learned_style";

/// A style's row as stored.
struct StyleRow {
    id: String,
    profile_id: String,
    owner_project_id: Option<String>,
    draft: LearnedStyleDraft,
    created_at: i64,
    updated_at: i64,
}

impl StyleRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            profile_id: row.get(1)?,
            owner_project_id: row.get(2)?,
            draft: LearnedStyleDraft {
                name: row.get(3)?,
                render_line: row.get(4)?,
                // In the order of `StyleSection::ALL`.
                sections: [
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                ],
            },
            created_at: row.get(11)?,
            updated_at: row.get(12)?,
        })
    }

    /// The text is taken as it was saved: the name floor is checked when
    /// a style is saved, and may have grown since.
    fn into_style(self) -> Result<LearnedStyle, RepositoryError> {
        Ok(LearnedStyle {
            id: LearnedStyleId::from(Uuid::parse_str(&self.id).map_err(boxed)?),
            owner: ProfileId::from(Uuid::parse_str(&self.profile_id).map_err(boxed)?),
            owner_project: self
                .owner_project_id
                .map(|id| Uuid::parse_str(&id).map(ProjectId::from))
                .transpose()
                .map_err(boxed)?,
            text: LearnedStyleText::restore(self.draft),
            created_at: from_unix_millis(self.created_at),
            updated_at: from_unix_millis(self.updated_at),
        })
    }
}

impl LearnedStyleRepository for Database {
    fn save_style(&self, style: &LearnedStyle) -> Result<(), RepositoryError> {
        let text = &style.text;
        self.conn()
            .execute(
                "INSERT INTO learned_style (id, profile_id, owner_project_id, name, render_line,
                     visual, pacing, script, music, narration, themes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name,
                     render_line = excluded.render_line,
                     visual = excluded.visual,
                     pacing = excluded.pacing,
                     script = excluded.script,
                     music = excluded.music,
                     narration = excluded.narration,
                     themes = excluded.themes,
                     updated_at = excluded.updated_at",
                params![
                    style.id.to_string(),
                    style.owner.to_string(),
                    style.owner_project.map(|id| id.to_string()),
                    text.name(),
                    text.render_line(),
                    text.section(StyleSection::Visual),
                    text.section(StyleSection::Pacing),
                    text.section(StyleSection::Script),
                    text.section(StyleSection::Music),
                    text.section(StyleSection::Narration),
                    text.section(StyleSection::Themes),
                    to_unix_millis(style.created_at),
                    to_unix_millis(style.updated_at),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn style(&self, id: LearnedStyleId) -> Result<Option<LearnedStyle>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!("{SELECT_STYLE} WHERE id = ?1"))
            .map_err(boxed)?;
        let mut rows = statement
            .query_map([id.to_string()], StyleRow::read)
            .map_err(boxed)?;
        rows.next()
            .transpose()
            .map_err(boxed)?
            .map(StyleRow::into_style)
            .transpose()
    }

    fn styles(&self, owner: ProfileId) -> Result<Vec<LearnedStyle>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!(
                "{SELECT_STYLE} WHERE profile_id = ?1 ORDER BY name COLLATE NOCASE, id"
            ))
            .map_err(boxed)?;
        let rows = statement
            .query_map([owner.to_string()], StyleRow::read)
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        rows.into_iter().map(StyleRow::into_style).collect()
    }

    fn delete_style(&self, id: LearnedStyleId) -> Result<(), RepositoryError> {
        // Its linked copies are unlinked by the store's trigger, each
        // keeping the names it followed until the user saw that.
        self.conn()
            .execute("DELETE FROM learned_style WHERE id = ?1", [id.to_string()])
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        CopyKind, LibraryItem, LibraryKind, ProfileRepository, Project, ProjectColor,
        ProjectDetails, ProjectDraft, ProjectRepository, RemovalRepository, SharingRepository,
        UiLanguage, UserProfile,
    };

    use super::*;

    fn text(name: &str, pacing: &str) -> LearnedStyleText {
        let mut draft = LearnedStyleDraft {
            name: name.into(),
            render_line: "Soft gouache shapes on warm paper.".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Pacing) = pacing.into();
        *draft.section_mut(StyleSection::Themes) = "Small inventions.".into();
        LearnedStyleText::validate(draft).unwrap()
    }

    struct Store {
        db: Database,
        owner: ProfileId,
        space: ProjectId,
        sea: ProjectId,
    }

    fn store() -> Store {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let project = |name: &str| {
            let project = Project::new(
                profile.id,
                ProjectDetails::validate(ProjectDraft {
                    name: name.into(),
                    color: ProjectColor::Amber,
                })
                .unwrap(),
                SystemTime::UNIX_EPOCH,
            );
            db.save_project(&project).unwrap();
            project.id
        };
        let (space, sea) = (project("Space"), project("Sea"));
        Store {
            db,
            owner: profile.id,
            space,
            sea,
        }
    }

    fn add(store: &Store, project: Option<ProjectId>, name: &str) -> LearnedStyle {
        let style = LearnedStyle::new(
            store.owner,
            project,
            text(name, "Four second scenes."),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        );
        store.db.save_style(&style).unwrap();
        style
    }

    fn item(style: &LearnedStyle) -> LibraryItem {
        LibraryItem::Style(style.id)
    }

    fn copy_id(item: LibraryItem) -> LearnedStyleId {
        match item {
            LibraryItem::Style(id) => id,
            other => panic!("not a style: {other:?}"),
        }
    }

    #[test]
    fn a_style_round_trips_with_every_section() {
        let s = store();
        let saved = add(&s, Some(s.space), "Quiet explainer");
        let global = add(&s, None, "atlas");
        assert_eq!(s.db.style(saved.id).unwrap(), Some(saved.clone()));
        let names: Vec<String> =
            s.db.styles(s.owner)
                .unwrap()
                .iter()
                .map(|style| style.name().to_owned())
                .collect();
        assert_eq!(names, ["atlas", "Quiet explainer"]);
        assert!(global.is_global());

        let mut edited = saved.clone();
        edited.text = text("Quiet explainer", "Two second scenes.");
        edited.updated_at += Duration::from_secs(60);
        s.db.save_style(&edited).unwrap();
        assert_eq!(s.db.style(saved.id).unwrap(), Some(edited));

        s.db.delete_style(saved.id).unwrap();
        assert_eq!(s.db.style(saved.id).unwrap(), None);
        assert_eq!(s.db.styles(s.owner).unwrap().len(), 1);
    }

    #[test]
    fn a_name_is_unique_per_owner_ignoring_case() {
        let s = store();
        add(&s, Some(s.space), "Atlas");
        add(&s, Some(s.sea), "Atlas");
        add(&s, None, "Atlas");
        let again = LearnedStyle::new(s.owner, Some(s.space), text("ATLAS", ""), SystemTime::now());
        assert!(s.db.save_style(&again).is_err());
    }

    #[test]
    fn a_linked_copy_follows_its_originals_text_and_unlinking_keeps_it() {
        let s = store();
        let original = add(&s, Some(s.space), "Atlas");
        s.db.set_shareable(item(&original), true).unwrap();
        let listed = s.db.shareable_items(s.owner, LibraryKind::Style).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].item, listed[0].name.as_str()),
            (item(&original), "Atlas")
        );

        let now = SystemTime::now();
        let linked =
            s.db.copy_item(item(&original), Some(s.sea), "Atlas", CopyKind::Linked, now)
                .unwrap();
        let copy = s.db.style(copy_id(linked)).unwrap().unwrap();
        assert_eq!(copy.owner_project, Some(s.sea));
        assert_eq!(copy.text, original.text);
        let sharing = s.db.sharing(linked).unwrap();
        assert!(sharing.is_linked());
        let following = sharing.following.unwrap();
        assert_eq!(
            (following.name.as_str(), following.project.as_str()),
            ("Atlas", "Space")
        );
        assert_eq!(s.db.linked_copies(item(&original)).unwrap(), [linked]);
        assert_eq!(
            s.db.sharing_of(s.owner, Some(s.sea), LibraryKind::Style)
                .unwrap()
                .len(),
            1
        );

        // Every change of the original reaches the copy, which keeps its
        // own name and owner.
        let mut edited = original.clone();
        edited.text = text("Atlas of ideas", "One long take.");
        s.db.save_style(&edited).unwrap();
        let copy = s.db.style(copy.id).unwrap().unwrap();
        assert_eq!(copy.name(), "Atlas");
        assert_eq!(copy.owner_project, Some(s.sea));
        assert_eq!(copy.text.section(StyleSection::Pacing), "One long take.");
        assert_eq!(
            s.db.sharing(linked).unwrap().following.unwrap().name,
            "Atlas of ideas"
        );

        // A linked copy is not followed in turn, and unlinking keeps what
        // it holds while later changes pass it by.
        assert!(
            s.db.copy_item(linked, Some(s.space), "Again", CopyKind::Linked, now)
                .is_err()
        );
        s.db.unlink(linked).unwrap();
        assert!(!s.db.sharing(linked).unwrap().is_linked());
        edited.text = text("Atlas of ideas", "Jump cuts.");
        s.db.save_style(&edited).unwrap();
        let copy = s.db.style(copy.id).unwrap().unwrap();
        assert_eq!(copy.text.section(StyleSection::Pacing), "One long take.");
    }

    #[test]
    fn an_independent_copy_has_the_text_and_goes_its_own_way() {
        let s = store();
        let original = add(&s, None, "Atlas");
        let copied =
            s.db.copy_item(
                item(&original),
                Some(s.sea),
                "Atlas (Global)",
                CopyKind::Independent,
                SystemTime::now(),
            )
            .unwrap();
        let copy = s.db.style(copy_id(copied)).unwrap().unwrap();
        assert_eq!(copy.name(), "Atlas (Global)");
        assert_eq!(copy.text.render_line(), original.text.render_line());
        assert_eq!(s.db.sharing(copied).unwrap(), Default::default());
        let mut edited = original.clone();
        edited.text = text("Atlas", "Jump cuts.");
        s.db.save_style(&edited).unwrap();
        let copy = s.db.style(copy.id).unwrap().unwrap();
        assert_eq!(
            copy.text.section(StyleSection::Pacing),
            "Four second scenes."
        );
    }

    #[test]
    fn deleting_an_original_leaves_its_copies_independent_and_saying_so_once() {
        let s = store();
        let original = add(&s, Some(s.space), "Atlas");
        s.db.set_shareable(item(&original), true).unwrap();
        let linked =
            s.db.copy_item(
                item(&original),
                Some(s.sea),
                "Atlas",
                CopyKind::Linked,
                SystemTime::now(),
            )
            .unwrap();
        s.db.delete_style(original.id).unwrap();
        let sharing = s.db.sharing(linked).unwrap();
        assert!(!sharing.is_linked());
        assert_eq!(sharing.lost().unwrap().name, "Atlas");
        let copy = s.db.style(copy_id(linked)).unwrap().unwrap();
        assert_eq!(copy.text, original.text);
        s.db.forget_following(linked).unwrap();
        assert_eq!(s.db.sharing(linked).unwrap(), Default::default());
    }

    #[test]
    fn make_global_moves_the_style_and_its_linked_copies_become_the_global_one() {
        let s = store();
        let original = add(&s, Some(s.space), "Atlas");
        s.db.set_shareable(item(&original), true).unwrap();
        let linked =
            s.db.copy_item(
                item(&original),
                Some(s.sea),
                "Atlas",
                CopyKind::Linked,
                SystemTime::now(),
            )
            .unwrap();
        s.db.make_global(item(&original), "Atlas", SystemTime::now())
            .unwrap();
        let global = s.db.style(original.id).unwrap().unwrap();
        assert!(global.is_global());
        assert_eq!(global.text, original.text);
        assert_eq!(s.db.sharing(item(&original)).unwrap(), Default::default());
        // One style is left, for both projects to use by reference.
        assert_eq!(s.db.style(copy_id(linked)).unwrap(), None);
        assert_eq!(s.db.styles(s.owner).unwrap().len(), 1);
    }

    #[test]
    fn a_projects_styles_go_with_it_and_global_ones_stay() {
        let s = store();
        let own = add(&s, Some(s.space), "Atlas");
        let global = add(&s, None, "Atlas");
        RemovalRepository::delete_project(&s.db, s.space, &[]).unwrap();
        assert_eq!(s.db.style(own.id).unwrap(), None);
        assert!(s.db.style(global.id).unwrap().is_some());
    }
}
