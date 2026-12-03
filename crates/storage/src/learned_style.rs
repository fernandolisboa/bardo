//! Learned styles (#382): the `learned_style` table. A linked copy's text
//! is kept equal to its original's by the triggers of `sharing.rs`. The
//! style in use (#383) is `channel_style` and `video_style`.

use bardo_domain::{
    ChannelId, LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleRepository,
    LearnedStyleText, PendingText, ProfileId, ProjectId, RepositoryError, StyleField, StyleInUse,
    StyleNames, StyleSection, StyleSwitches, StyleUsers, SuggestedSettings, VideoProjectId,
    VideoStyle,
};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT_STYLE: &str = "SELECT id, profile_id, owner_project_id, name, render_line, visual, \
     pacing, script, music, narration, themes, created_at, updated_at, names, suggested_settings \
     FROM learned_style";

/// A style's row as stored.
struct StyleRow {
    id: String,
    profile_id: String,
    owner_project_id: Option<String>,
    draft: LearnedStyleDraft,
    created_at: i64,
    updated_at: i64,
    names: String,
    suggested: String,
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
            names: row.get(13)?,
            suggested: row.get(14)?,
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
            names: StyleNames::from_json(&self.names),
            suggested: SuggestedSettings::from_json(&self.suggested),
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

    fn save_style_names(
        &self,
        style: LearnedStyleId,
        names: &StyleNames,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE learned_style SET names = ?2 WHERE id = ?1",
                params![style.to_string(), names.to_json()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn save_suggested(
        &self,
        style: LearnedStyleId,
        suggested: &SuggestedSettings,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE learned_style SET suggested_settings = ?2 WHERE id = ?1",
                params![style.to_string(), suggested.to_json()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn pending_text(&self, style: LearnedStyleId) -> Result<Vec<PendingText>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("SELECT field, text, written_at FROM style_pending WHERE style_id = ?1")
            .map_err(boxed)?;
        let rows = statement
            .query_map([style.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(boxed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(boxed)?;
        let mut pending: Vec<PendingText> = rows
            .into_iter()
            // A field this Bardo does not know is left where it is.
            .filter_map(|(field, text, at)| {
                Some(PendingText {
                    field: PendingText::field_of(&field)?,
                    text,
                    written_at: from_unix_millis(at),
                })
            })
            .collect();
        let order = PendingText::fields();
        pending.sort_by_key(|pending| order.iter().position(|field| *field == pending.field));
        Ok(pending)
    }

    fn set_pending_text(
        &self,
        style: LearnedStyleId,
        pending: &PendingText,
    ) -> Result<(), RepositoryError> {
        let Some(field) = PendingText::field_code(pending.field) else {
            return Ok(());
        };
        self.conn()
            .execute(
                "INSERT INTO style_pending (style_id, field, text, written_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (style_id, field) DO UPDATE SET
                     text = excluded.text, written_at = excluded.written_at",
                params![
                    style.to_string(),
                    field,
                    pending.text,
                    to_unix_millis(pending.written_at)
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn discard_pending_text(
        &self,
        style: LearnedStyleId,
        field: StyleField,
    ) -> Result<(), RepositoryError> {
        let Some(field) = PendingText::field_code(field) else {
            return Ok(());
        };
        self.conn()
            .execute(
                "DELETE FROM style_pending WHERE style_id = ?1 AND field = ?2",
                params![style.to_string(), field],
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

    fn channel_style(&self, channel: ChannelId) -> Result<Option<StyleInUse>, RepositoryError> {
        let row: Option<(Option<String>, String)> = self
            .conn()
            .query_row(
                "SELECT style_id, sections FROM channel_style WHERE channel_id = ?1",
                [channel.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(boxed)?;
        match row {
            Some((Some(style), sections)) => Ok(Some(in_use(&style, &sections)?)),
            // No default, or its style was deleted.
            Some((None, _)) | None => Ok(None),
        }
    }

    fn set_channel_style(
        &self,
        channel: ChannelId,
        style: Option<StyleInUse>,
    ) -> Result<(), RepositoryError> {
        let conn = self.conn();
        match style {
            Some(used) => conn.execute(
                "INSERT INTO channel_style (channel_id, style_id, sections) VALUES (?1, ?2, ?3)
                 ON CONFLICT (channel_id) DO UPDATE SET
                     style_id = excluded.style_id, sections = excluded.sections",
                params![
                    channel.to_string(),
                    used.style.to_string(),
                    used.switches.codes()
                ],
            ),
            None => conn.execute(
                "DELETE FROM channel_style WHERE channel_id = ?1",
                [channel.to_string()],
            ),
        }
        .map_err(boxed)?;
        Ok(())
    }

    fn video_style(&self, video: VideoProjectId) -> Result<VideoStyle, RepositoryError> {
        let row: Option<(String, Option<String>, String)> = self
            .conn()
            .query_row(
                "SELECT choice, style_id, sections FROM video_style WHERE video_project_id = ?1",
                [video.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(boxed)?;
        Ok(match row {
            None => VideoStyle::FollowChannel,
            Some((choice, Some(style), sections)) if choice == "own" => {
                VideoStyle::Own(in_use(&style, &sections)?)
            }
            // None chosen, or its own style was deleted: it does not go
            // back to following its channel.
            Some(_) => VideoStyle::NoStyle,
        })
    }

    fn set_video_style(
        &self,
        video: VideoProjectId,
        style: VideoStyle,
    ) -> Result<(), RepositoryError> {
        let conn = self.conn();
        let (choice, used) = match style {
            VideoStyle::FollowChannel => {
                conn.execute(
                    "DELETE FROM video_style WHERE video_project_id = ?1",
                    [video.to_string()],
                )
                .map_err(boxed)?;
                return Ok(());
            }
            VideoStyle::Own(used) => ("own", Some(used)),
            VideoStyle::NoStyle => ("none", None),
        };
        conn.execute(
            "INSERT INTO video_style (video_project_id, choice, style_id, sections)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (video_project_id) DO UPDATE SET choice = excluded.choice,
                 style_id = excluded.style_id, sections = excluded.sections",
            params![
                video.to_string(),
                choice,
                used.map(|used| used.style.to_string()),
                used.map(|used| used.switches.codes()).unwrap_or_default(),
            ],
        )
        .map_err(boxed)?;
        Ok(())
    }

    fn style_users(&self, style: LearnedStyleId) -> Result<StyleUsers, RepositoryError> {
        let conn = self.conn();
        let ids = |sql: &str| -> Result<Vec<Uuid>, RepositoryError> {
            let mut statement = conn.prepare(sql).map_err(boxed)?;
            let rows = statement
                .query_map([style.to_string()], |row| row.get::<_, String>(0))
                .map_err(boxed)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(boxed)?;
            rows.iter()
                .map(|id| Uuid::parse_str(id).map_err(boxed))
                .collect()
        };
        Ok(StyleUsers {
            channels: ids(
                "SELECT channel_id FROM channel_style WHERE style_id = ?1 ORDER BY channel_id",
            )?
            .into_iter()
            .map(ChannelId::from)
            .collect(),
            videos: ids("SELECT video_project_id FROM video_style
                 WHERE style_id = ?1 AND choice = 'own' ORDER BY video_project_id")?
            .into_iter()
            .map(VideoProjectId::from)
            .collect(),
        })
    }
}

/// A stored style in use.
fn in_use(style: &str, sections: &str) -> Result<StyleInUse, RepositoryError> {
    Ok(StyleInUse {
        style: LearnedStyleId::from(Uuid::parse_str(style).map_err(boxed)?),
        switches: StyleSwitches::from_codes(sections),
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Channel, ChannelDetails, ChannelDraft, ChannelRepository, CopyKind, LibraryItem,
        LibraryKind, Niche, ProfileRepository, Project, ProjectColor, ProjectDetails, ProjectDraft,
        ProjectRepository, RemovalRepository, SharingRepository, Theme, ThemeIdea, ThemeRepository,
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

    /// A channel of `project` and one video of it.
    fn channel_and_video(s: &Store, project: ProjectId, name: &str) -> (ChannelId, VideoProjectId) {
        let channel = Channel::new(
            s.owner,
            project,
            ChannelDetails::validate(ChannelDraft {
                name: name.into(),
                ..ChannelDraft::default()
            })
            .unwrap(),
        );
        ChannelRepository::save(&s.db, &channel).unwrap();
        let mut theme = Theme::suggested(
            s.owner,
            channel.id,
            Niche::new("Space History").unwrap(),
            ThemeIdea::new("The lost cosmonauts", "").unwrap(),
            SystemTime::UNIX_EPOCH,
            0,
            None,
        );
        s.db.save_themes(std::slice::from_ref(&theme)).unwrap();
        let video = theme.approve(SystemTime::UNIX_EPOCH).unwrap();
        s.db.start_project(&theme, &video).unwrap();
        (channel.id, video.id)
    }

    fn used(style: &LearnedStyle, sections: &[StyleSection]) -> StyleInUse {
        StyleInUse {
            style: style.id,
            switches: StyleSwitches::of(sections),
        }
    }

    #[test]
    fn a_channels_default_and_a_videos_choice_round_trip() {
        let s = store();
        let atlas = add(&s, Some(s.space), "Atlas");
        let quiet = add(&s, None, "Quiet");
        let (channel, video) = channel_and_video(&s, s.space, "Space Archives");
        assert_eq!(s.db.channel_style(channel).unwrap(), None);
        assert_eq!(s.db.video_style(video).unwrap(), VideoStyle::FollowChannel);

        let default = used(&atlas, &[StyleSection::Pacing, StyleSection::Script]);
        s.db.set_channel_style(channel, Some(default)).unwrap();
        assert_eq!(s.db.channel_style(channel).unwrap(), Some(default));
        let other = used(&quiet, &[]);
        s.db.set_channel_style(channel, Some(other)).unwrap();
        assert_eq!(s.db.channel_style(channel).unwrap(), Some(other));

        let own = used(&atlas, &[StyleSection::Music]);
        for choice in [
            VideoStyle::Own(own),
            VideoStyle::NoStyle,
            VideoStyle::Own(other),
            VideoStyle::FollowChannel,
        ] {
            s.db.set_video_style(video, choice).unwrap();
            assert_eq!(s.db.video_style(video).unwrap(), choice);
        }

        s.db.set_video_style(video, VideoStyle::Own(other)).unwrap();
        assert_eq!(
            s.db.style_users(quiet.id).unwrap(),
            StyleUsers {
                channels: vec![channel],
                videos: vec![video],
            }
        );
        assert_eq!(s.db.style_users(atlas.id).unwrap(), StyleUsers::default());
        s.db.set_channel_style(channel, None).unwrap();
        assert_eq!(s.db.channel_style(channel).unwrap(), None);
    }

    #[test]
    fn a_deleted_style_leaves_its_channel_without_a_default_and_its_video_with_no_style() {
        let s = store();
        let atlas = add(&s, Some(s.space), "Atlas");
        let (channel, video) = channel_and_video(&s, s.space, "Space Archives");
        s.db.set_channel_style(channel, Some(used(&atlas, &[StyleSection::Pacing])))
            .unwrap();
        s.db.set_video_style(
            video,
            VideoStyle::Own(used(&atlas, &[StyleSection::Pacing])),
        )
        .unwrap();
        s.db.delete_style(atlas.id).unwrap();
        assert_eq!(s.db.channel_style(channel).unwrap(), None);
        assert_eq!(
            s.db.video_style(video).unwrap(),
            VideoStyle::NoStyle,
            "it does not start following its channel"
        );
        // The channel can be given another default over what was left.
        let quiet = add(&s, None, "Quiet");
        s.db.set_channel_style(channel, Some(used(&quiet, &[])))
            .unwrap();
        assert_eq!(
            s.db.channel_style(channel).unwrap(),
            Some(used(&quiet, &[]))
        );
    }

    #[test]
    fn make_global_points_the_uses_of_a_linked_copy_at_the_global_style() {
        let s = store();
        let original = add(&s, Some(s.space), "Atlas");
        s.db.set_shareable(item(&original), true).unwrap();
        let linked = copy_id(
            s.db.copy_item(
                item(&original),
                Some(s.sea),
                "Atlas",
                CopyKind::Linked,
                SystemTime::now(),
            )
            .unwrap(),
        );
        let (space_channel, space_video) = channel_and_video(&s, s.space, "Space Archives");
        let (sea_channel, sea_video) = channel_and_video(&s, s.sea, "Deep Sea");
        let switches = StyleSwitches::of(&[StyleSection::Pacing]);
        let of = |style| StyleInUse { style, switches };
        s.db.set_channel_style(space_channel, Some(of(original.id)))
            .unwrap();
        s.db.set_video_style(space_video, VideoStyle::Own(of(original.id)))
            .unwrap();
        s.db.set_channel_style(sea_channel, Some(of(linked)))
            .unwrap();
        s.db.set_video_style(sea_video, VideoStyle::Own(of(linked)))
            .unwrap();

        s.db.make_global(item(&original), "Atlas", SystemTime::now())
            .unwrap();
        for channel in [space_channel, sea_channel] {
            assert_eq!(s.db.channel_style(channel).unwrap(), Some(of(original.id)));
        }
        for video in [space_video, sea_video] {
            assert_eq!(
                s.db.video_style(video).unwrap(),
                VideoStyle::Own(of(original.id))
            );
        }
    }

    fn names(listed: &[&str]) -> StyleNames {
        let mut names = StyleNames::default();
        names.add(listed.iter().copied());
        names
    }

    fn pending(field: StyleField, text: &str) -> PendingText {
        PendingText {
            field,
            text: text.into(),
            written_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_100),
        }
    }

    #[test]
    fn names_suggestions_and_pending_text_are_kept_apart_from_the_text() {
        let s = store();
        let style = add(&s, Some(s.space), "Atlas");
        let mut list = names(&["Orion", "Night Owl"]);
        list.allow(StyleSection::Themes, "Orion").unwrap();
        s.db.save_style_names(style.id, &list).unwrap();
        let suggested = SuggestedSettings {
            format: Some(bardo_domain::VideoFormat::Long),
            ..SuggestedSettings::default()
        };
        s.db.save_suggested(style.id, &suggested).unwrap();
        let themes = StyleField::Section(StyleSection::Themes);
        s.db.set_pending_text(style.id, &pending(themes, "Small inventions, told slowly."))
            .unwrap();
        s.db.set_pending_text(
            style.id,
            &pending(StyleField::RenderLine, "Paper cut-outs."),
        )
        .unwrap();
        // A newer pending text replaces the older one of its field.
        s.db.set_pending_text(style.id, &pending(themes, "Everyday science."))
            .unwrap();

        let read = s.db.style(style.id).unwrap().unwrap();
        assert_eq!((read.names, read.suggested), (list.clone(), suggested));
        assert_eq!(read.text, style.text, "the text is untouched");
        assert_eq!(
            s.db.pending_text(style.id).unwrap(),
            [
                pending(StyleField::RenderLine, "Paper cut-outs."),
                pending(themes, "Everyday science."),
            ]
        );

        // Saving the text from a form never puts back an older list.
        let mut edited = style.clone();
        edited.text = text("Atlas", "Jump cuts.");
        s.db.save_style(&edited).unwrap();
        assert_eq!(s.db.style(style.id).unwrap().unwrap().names, list);

        s.db.discard_pending_text(style.id, themes).unwrap();
        s.db.discard_pending_text(style.id, StyleField::Name)
            .unwrap();
        assert_eq!(s.db.pending_text(style.id).unwrap().len(), 1);
        s.db.delete_style(style.id).unwrap();
        assert!(s.db.pending_text(style.id).unwrap().is_empty());
    }

    #[test]
    fn a_linked_copy_follows_the_names_but_never_the_pending_text() {
        let s = store();
        let original = add(&s, Some(s.space), "Atlas");
        s.db.save_style_names(original.id, &names(&["Orion"]))
            .unwrap();
        s.db.set_pending_text(
            original.id,
            &pending(StyleField::Section(StyleSection::Music), "Low drones."),
        )
        .unwrap();
        s.db.set_shareable(item(&original), true).unwrap();
        let now = SystemTime::now();
        let linked = copy_id(
            s.db.copy_item(item(&original), Some(s.sea), "Atlas", CopyKind::Linked, now)
                .unwrap(),
        );
        let independent = copy_id(
            s.db.copy_item(
                item(&original),
                Some(s.sea),
                "Atlas 2",
                CopyKind::Independent,
                now,
            )
            .unwrap(),
        );
        for copy in [linked, independent] {
            assert_eq!(s.db.style(copy).unwrap().unwrap().names, names(&["Orion"]));
            assert!(s.db.pending_text(copy).unwrap().is_empty());
        }
        let longer = names(&["Orion", "Vega"]);
        s.db.save_style_names(original.id, &longer).unwrap();
        assert_eq!(s.db.style(linked).unwrap().unwrap().names, longer);
        assert_eq!(
            s.db.style(independent).unwrap().unwrap().names,
            names(&["Orion"])
        );

        // A move keeps the pending text with its style.
        s.db.make_global(item(&original), "Atlas", now).unwrap();
        assert_eq!(s.db.pending_text(original.id).unwrap().len(), 1);
    }
}
