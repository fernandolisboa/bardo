//! A video's dossier (#435): its marks, its entries in the order they were
//! added, and the pages each came from.

use bardo_domain::{
    CheckedScript, Dossier, DossierCheck, DossierEntry, DossierEntryId, DossierQuestion,
    DossierRepository, DossierStatement, EntrySource, JobId, Mark, Marks, MediaTerm,
    RepositoryError, StatementFrame, VideoProjectId, WorldItemId,
};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

type EntryRow = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    String,
    i64,
    i64,
    Option<String>,
);

impl DossierRepository for Database {
    fn dossier(&self, project: VideoProjectId) -> Result<Option<Dossier>, RepositoryError> {
        let conn = self.conn();
        let Some((marks, created_at)) = conn
            .query_row(
                "SELECT marks, created_at FROM dossier WHERE video_project_id = ?1",
                [project.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(boxed)?
        else {
            return Ok(None);
        };
        let rows: Vec<EntryRow> = conn
            .prepare(
                "SELECT id, mark, kind, name, when_text, text, arrived, origin, state,
                        added_at, changed_at, world_item_id
                 FROM dossier_entry WHERE video_project_id = ?1
                 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                            row.get(8)?,
                            row.get(9)?,
                            row.get(10)?,
                            row.get(11)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<_>>()
            })
            .map_err(boxed)?;
        let mut sources = conn
            .prepare(
                "SELECT address, title, read_at FROM dossier_entry_source
                 WHERE entry_id = ?1 ORDER BY position",
            )
            .map_err(boxed)?;
        let mut entries = Vec::with_capacity(rows.len());
        for (id, mark, kind, name, when, text, arrived, origin, state, added, changed, world) in
            rows
        {
            let entry_sources = sources
                .query_map([&id], |row| {
                    Ok(EntrySource {
                        address: row.get(0)?,
                        title: row.get(1)?,
                        read_at: row.get::<_, Option<i64>>(2)?.map(from_unix_millis),
                    })
                })
                .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
                .map_err(boxed)?;
            entries.push(DossierEntry {
                id: DossierEntryId::from(Uuid::parse_str(&id).map_err(boxed)?),
                mark: mark.parse().map_err(boxed)?,
                kind: kind.parse().map_err(boxed)?,
                name,
                when,
                text,
                arrived,
                origin: origin.parse().map_err(boxed)?,
                state: state.parse().map_err(boxed)?,
                sources: entry_sources,
                world_item: world
                    .map(|item| Uuid::parse_str(&item).map(WorldItemId::from))
                    .transpose()
                    .map_err(boxed)?,
                added_at: from_unix_millis(added),
                changed_at: from_unix_millis(changed),
            });
        }
        let questions = conn
            .prepare(
                "SELECT text, done FROM dossier_question WHERE video_project_id = ?1
                 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        Ok(DossierQuestion {
                            text: row.get(0)?,
                            done: row.get(1)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        let terms = conn
            .prepare(
                "SELECT term, shows FROM dossier_media_term WHERE video_project_id = ?1
                 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        Ok(MediaTerm {
                            term: row.get(0)?,
                            shows: row.get(1)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        Ok(Some(
            Dossier::restore(
                project,
                Marks::from_codes(&marks),
                entries,
                from_unix_millis(created_at),
            )
            .with_research(questions, terms),
        ))
    }

    fn save_dossier(&self, dossier: &Dossier) -> Result<(), RepositoryError> {
        let project = dossier.project.to_string();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "INSERT INTO dossier (video_project_id, marks, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (video_project_id) DO UPDATE SET marks = excluded.marks",
            params![
                project,
                dossier.marks().codes(),
                to_unix_millis(dossier.created_at)
            ],
        )
        .map_err(boxed)?;
        // Every entry is written again; sources go with their entries.
        tx.execute(
            "DELETE FROM dossier_entry WHERE video_project_id = ?1",
            [&project],
        )
        .map_err(boxed)?;
        {
            let mut entry_row = tx
                .prepare(
                    "INSERT INTO dossier_entry (id, video_project_id, position, mark, kind, name,
                         when_text, text, arrived, origin, state, added_at, changed_at,
                         world_item_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                )
                .map_err(boxed)?;
            let mut source_row = tx
                .prepare(
                    "INSERT INTO dossier_entry_source (entry_id, position, address, title,
                         read_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(boxed)?;
            for (position, entry) in dossier.entries().iter().enumerate() {
                let id = entry.id.to_string();
                entry_row
                    .execute(params![
                        id,
                        project,
                        position as i64,
                        entry.mark.code(),
                        entry.kind.code(),
                        entry.name,
                        entry.when,
                        entry.text,
                        entry.arrived,
                        entry.origin.code(),
                        entry.state.code(),
                        to_unix_millis(entry.added_at),
                        to_unix_millis(entry.changed_at),
                        entry.world_item.map(|item| item.to_string()),
                    ])
                    .map_err(boxed)?;
                for (place, source) in entry.sources.iter().enumerate() {
                    source_row
                        .execute(params![
                            id,
                            place as i64,
                            source.address,
                            source.title,
                            source.read_at.map(to_unix_millis),
                        ])
                        .map_err(boxed)?;
                }
            }
        }
        tx.execute(
            "DELETE FROM dossier_question WHERE video_project_id = ?1",
            [&project],
        )
        .map_err(boxed)?;
        for (position, question) in dossier.questions().iter().enumerate() {
            tx.execute(
                "INSERT INTO dossier_question (video_project_id, position, text, done)
                 VALUES (?1, ?2, ?3, ?4)",
                params![project, position as i64, question.text, question.done],
            )
            .map_err(boxed)?;
        }
        tx.execute(
            "DELETE FROM dossier_media_term WHERE video_project_id = ?1",
            [&project],
        )
        .map_err(boxed)?;
        for (position, term) in dossier.media_terms().iter().enumerate() {
            tx.execute(
                "INSERT INTO dossier_media_term (video_project_id, position, term, shows)
                 VALUES (?1, ?2, ?3, ?4)",
                params![project, position as i64, term.term, term.shows],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn dossier_check(
        &self,
        project: VideoProjectId,
        of: CheckedScript,
    ) -> Result<Option<DossierCheck>, RepositoryError> {
        let conn = self.conn();
        let id = project.to_string();
        let row = conn
            .query_row(
                "SELECT text, entries, checked_at, model, job_id FROM dossier_check
                 WHERE video_project_id = ?1 AND script = ?2",
                params![id, of.code()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(boxed)?;
        let Some((text, entries, checked_at, model, job)) = row else {
            return Ok(None);
        };
        let rows = conn
            .prepare(
                "SELECT sentence, says, framed, entry_id, entry_mark FROM dossier_check_statement
                 WHERE video_project_id = ?1 AND script = ?2 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(params![id, of.code()], |row| {
                        Ok((
                            row.get::<_, Option<i64>>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, Option<String>>(4)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        let mut statements = Vec::with_capacity(rows.len());
        for (sentence, says, framed, entry, mark) in rows {
            let backed_by = match (entry, mark) {
                (Some(entry), Some(mark)) => Some((
                    Uuid::parse_str(&entry)
                        .map(DossierEntryId::from)
                        .map_err(boxed)?,
                    mark.parse::<Mark>().map_err(boxed)?,
                )),
                _ => None,
            };
            statements.push(DossierStatement {
                sentence: sentence
                    .map(|sentence| usize::try_from(sentence).map_err(boxed))
                    .transpose()?,
                says,
                framed: StatementFrame::from_code(&framed)
                    .ok_or_else(|| boxed(bardo_domain::UnknownDossierCode(framed.clone())))?,
                backed_by,
            });
        }
        Ok(Some(DossierCheck {
            project,
            of,
            text,
            entries,
            statements,
            checked_at: from_unix_millis(checked_at),
            model,
            job: job
                .map(|job| Uuid::parse_str(&job).map(JobId::from))
                .transpose()
                .map_err(boxed)?,
        }))
    }

    fn save_dossier_check(&self, check: &DossierCheck) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let (project, script) = (check.project.to_string(), check.of.code());
        // The statements go with the check they belonged to.
        tx.execute(
            "DELETE FROM dossier_check WHERE video_project_id = ?1 AND script = ?2",
            params![project, script],
        )
        .map_err(boxed)?;
        tx.execute(
            "INSERT INTO dossier_check
                (video_project_id, script, text, entries, checked_at, model, job_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                project,
                script,
                check.text,
                check.entries,
                to_unix_millis(check.checked_at),
                check.model,
                check.job.map(|job| job.to_string()),
            ],
        )
        .map_err(boxed)?;
        for (position, statement) in check.statements.iter().enumerate() {
            tx.execute(
                "INSERT INTO dossier_check_statement
                    (video_project_id, script, position, sentence, says, framed, entry_id,
                     entry_mark)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    project,
                    script,
                    position as i64,
                    statement.sentence.map(|sentence| sentence as i64),
                    statement.says,
                    statement.framed.code(),
                    statement.backed_by.map(|(entry, _)| entry.to_string()),
                    statement.backed_by.map(|(_, mark)| mark.code()),
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn drop_dossier_check(
        &self,
        project: VideoProjectId,
        of: CheckedScript,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM dossier_check WHERE video_project_id = ?1 AND script = ?2",
                params![project.to_string(), of.code()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn accept_dossier_check(&self, project: VideoProjectId) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        let project = project.to_string();
        tx.execute(
            "DELETE FROM dossier_check WHERE video_project_id = ?1 AND script = ?2",
            params![project, CheckedScript::Current.code()],
        )
        .map_err(boxed)?;
        // Its statements follow it (ON UPDATE CASCADE).
        tx.execute(
            "UPDATE dossier_check SET script = ?2 WHERE video_project_id = ?1 AND script = ?3",
            params![
                project,
                CheckedScript::Current.code(),
                CheckedScript::Pending.code()
            ],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Channel, ChannelDetails, ChannelDraft, ChannelRepository, EntryDraft, EntryKind,
        EntryOrigin, EntryState, Mark, Niche, ProfileRepository, Theme, ThemeIdea, ThemeRepository,
        UiLanguage, UserProfile, VideoProject,
    };

    use super::*;

    fn time(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(secs * 1000 + 250)
    }

    pub(crate) fn setup() -> (Database, VideoProject) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        let details = ChannelDetails::validate(ChannelDraft {
            name: "Game Histories".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
        let channel = Channel::new(
            profile.id,
            crate::project::test_project(&db, profile.id),
            details,
        );
        ChannelRepository::save(&db, &channel).unwrap();
        let mut theme = Theme::suggested(
            profile.id,
            channel.id,
            Niche::new("game history").unwrap(),
            ThemeIdea::new("The plumber's first game", "").unwrap(),
            time(1_800_000_000),
            0,
            None,
        );
        db.save_themes(std::slice::from_ref(&theme)).unwrap();
        let project = theme.approve(time(1_800_000_001)).unwrap();
        db.start_project(&theme, &project).unwrap();
        (db, project)
    }

    fn dossier(project: &VideoProject) -> Dossier {
        let mut dossier = Dossier::new(
            project.id,
            Marks::of(&[Mark::Fact, Mark::Myth]),
            time(1_800_000_010),
        )
        .unwrap();
        let typed = EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Event,
            name: "Launch".into(),
            when: "1985".into(),
            text: "The game came out, açaí 🚀.".into(),
            address: "https://example.org/mine".into(),
        };
        dossier
            .add_typed(typed.check().unwrap(), time(1_800_000_011))
            .unwrap();
        dossier
            .add_suggested(DossierEntry {
                id: DossierEntryId::new(),
                mark: Mark::Myth,
                kind: EntryKind::Point,
                name: None,
                when: None,
                text: "A level is hidden.".into(),
                arrived: String::new(),
                origin: EntryOrigin::Model,
                state: EntryState::Suggested,
                sources: vec![
                    EntrySource {
                        address: "https://example.org/a".into(),
                        title: "A page".into(),
                        read_at: Some(time(1_800_000_009)),
                    },
                    EntrySource {
                        address: "https://example.org/b".into(),
                        title: "B page".into(),
                        read_at: Some(time(1_800_000_009)),
                    },
                ],
                world_item: None,
                added_at: time(1_800_000_012),
                changed_at: time(1_800_000_012),
            })
            .unwrap();
        dossier.add_question("Who drew the cover?").unwrap();
        dossier.take_planned(
            &["Why was it delayed?".to_owned()],
            &[("arcade cabinet".to_owned(), "the first cabinet".to_owned())],
        );
        dossier.mark_question_done("Who drew the cover?");
        dossier
    }

    #[test]
    fn a_dossier_is_kept_whole_and_in_order() {
        let (db, project) = setup();
        assert_eq!(db.dossier(project.id).unwrap(), None);
        let mut saved = dossier(&project);
        db.save_dossier(&saved).unwrap();
        assert_eq!(db.dossier(project.id).unwrap(), Some(saved.clone()));

        let first = saved.entries()[0].id;
        saved.delete(first).unwrap();
        saved.set_marks(Marks::of(&[Mark::Myth])).unwrap();
        db.save_dossier(&saved).unwrap();
        let read = db.dossier(project.id).unwrap().unwrap();
        assert_eq!(read, saved);
        assert_eq!(read.entries()[0].sources.len(), 2);
        assert_eq!(read.questions().len(), 2);
        assert!(read.questions()[0].done);
        assert_eq!(read.media_terms()[0].shows, "the first cabinet");
        let orphans: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM dossier_entry_source", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(orphans, 2);
    }

    #[test]
    fn an_entry_keeps_its_world_link_until_the_world_item_is_deleted() {
        use bardo_domain::{
            WorldItem, WorldItemDetails, WorldItemDraft, WorldKind, WorldRepository,
        };
        let (db, project) = setup();
        let owner = db.project(project.id).unwrap().unwrap().owner;
        let item = WorldItem::new(
            owner,
            None,
            WorldKind::Character,
            WorldItemDetails::validate(WorldItemDraft {
                name: "Mara".into(),
                appearance: "A lighthouse keeper.".into(),
                ..WorldItemDraft::default()
            })
            .unwrap(),
            time(1_800_000_020),
        );
        db.save_character(&item).unwrap();
        let mut saved = dossier(&project);
        let entry = saved.entries()[0].id;
        saved.link_world_item(entry, Some(item.id)).unwrap();
        db.save_dossier(&saved).unwrap();
        let read = db.dossier(project.id).unwrap().unwrap();
        assert_eq!(read.entry(entry).unwrap().world_item, Some(item.id));
        assert_eq!(read, saved);

        db.delete_character(item.id).unwrap();
        let read = db.dossier(project.id).unwrap().unwrap();
        assert_eq!(read.entry(entry).unwrap().world_item, None);
        assert_eq!(read.entries().len(), 2);
    }

    #[test]
    fn a_dossier_goes_with_its_video() {
        let (db, project) = setup();
        db.save_dossier(&dossier(&project)).unwrap();
        db.save_dossier_check(&check(project.id, CheckedScript::Current, "It was built."))
            .unwrap();
        db.conn()
            .execute(
                "DELETE FROM video_project WHERE id = ?1",
                [project.id.to_string()],
            )
            .unwrap();
        for table in [
            "dossier",
            "dossier_entry",
            "dossier_entry_source",
            "dossier_question",
            "dossier_media_term",
            "dossier_check",
            "dossier_check_statement",
        ] {
            let left: i64 = db
                .conn()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(left, 0, "{table}");
        }
    }

    fn check(project: VideoProjectId, of: CheckedScript, text: &str) -> DossierCheck {
        DossierCheck {
            project,
            of,
            text: text.to_owned(),
            entries: "1. [fact] Event (1890): The lighthouse was built.\n2. [myth] Point: A ghost."
                .to_owned(),
            statements: vec![
                DossierStatement {
                    sentence: Some(0),
                    says: "Built in 1890".into(),
                    framed: StatementFrame::AsTrue,
                    backed_by: Some((DossierEntryId::new(), Mark::Fact)),
                },
                DossierStatement {
                    sentence: None,
                    says: "A ghost keeps the lamp".into(),
                    framed: StatementFrame::AsClaim,
                    backed_by: Some((DossierEntryId::new(), Mark::Myth)),
                },
                DossierStatement {
                    sentence: Some(1),
                    says: String::new(),
                    framed: StatementFrame::AsStory,
                    backed_by: None,
                },
            ],
            checked_at: time(1_800_000_100),
            model: "claude-test".to_owned(),
            job: Some(JobId::new()),
        }
    }

    #[test]
    fn a_dossier_check_is_saved_whole_replaced_whole_and_accepted() {
        let (db, project) = setup();
        db.save_dossier(&dossier(&project)).unwrap();
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap(),
            None
        );
        let first = check(project.id, CheckedScript::Current, "It was built.");
        db.save_dossier_check(&first).unwrap();
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap(),
            Some(first.clone())
        );
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Pending)
                .unwrap(),
            None
        );
        // Saving the dossier again keeps the check: it is the script's.
        db.save_dossier(&dossier(&project)).unwrap();
        assert!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap()
                .is_some()
        );

        let mut again = check(project.id, CheckedScript::Current, "It was built in 1890.");
        again.statements.truncate(1);
        again.job = None;
        db.save_dossier_check(&again).unwrap();
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap(),
            Some(again)
        );

        let pending = check(project.id, CheckedScript::Pending, "A new script.");
        db.save_dossier_check(&pending).unwrap();
        db.accept_dossier_check(project.id).unwrap();
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap(),
            Some(pending.accepted())
        );
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Pending)
                .unwrap(),
            None
        );
        db.drop_dossier_check(project.id, CheckedScript::Current)
            .unwrap();
        assert_eq!(
            db.dossier_check(project.id, CheckedScript::Current)
                .unwrap(),
            None
        );
        let statements: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM dossier_check_statement", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(statements, 0);
    }
}
