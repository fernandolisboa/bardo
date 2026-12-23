//! Batches of highlights (#711): what each remembers of its videos, the
//! options a channel used last and the ones saved under a name.

use bardo_domain::{
    BatchOptions, ChannelId, HighlightMaking, HighlightMakingRepository, MakingGoal,
    MakingProgress, OptionSet, OptionSetId, ProfileId, RepositoryError, SourceVideoId,
    TranscriptionProvider, VideoProjectId, left_out_from_json, left_out_json,
};
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT: &str = "SELECT m.project_id, m.profile_id, m.goal, m.hear, m.over_budget, m.state, \
     m.halt, m.left_out, m.past_job, m.to_watch, m.asked_at FROM highlight_making m";

fn id<T: From<Uuid>>(text: &str) -> rusqlite::Result<T> {
    Uuid::parse_str(text).map(T::from).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn read(row: &Row<'_>) -> rusqlite::Result<HighlightMaking> {
    Ok(HighlightMaking {
        project: id(&row.get::<_, String>(0)?)?,
        owner: id(&row.get::<_, String>(1)?)?,
        goal: MakingGoal::from_code_or_default(&row.get::<_, String>(2)?),
        hear: row
            .get::<_, Option<String>>(3)?
            .map(|code| TranscriptionProvider::from_code(&code)),
        over_budget: row.get(4)?,
        progress: MakingProgress::restore(
            &row.get::<_, String>(5)?,
            row.get::<_, Option<String>>(6)?.as_deref(),
        ),
        left_out: left_out_from_json(&row.get::<_, String>(7)?),
        past: row
            .get::<_, Option<String>>(8)?
            .as_deref()
            .map(id)
            .transpose()?,
        to_watch: row.get(9)?,
        asked_at: from_unix_millis(row.get(10)?),
    })
}

/// Writes `making`, new or not; one that is there keeps its *to watch*.
pub(crate) fn write_making(
    conn: &Connection,
    making: &HighlightMaking,
) -> Result<(), RepositoryError> {
    let (state, halt) = making.progress.stored();
    conn.execute(
        "INSERT INTO highlight_making (project_id, profile_id, goal, hear, over_budget, state,
             halt, left_out, past_job, to_watch, asked_at)
         SELECT :project, :owner, :goal, :hear, :over, :state, :halt, :left, :past, :watch, :asked
         WHERE EXISTS (SELECT 1 FROM video_project WHERE id = :project)
         ON CONFLICT (project_id) DO UPDATE SET goal = excluded.goal, hear = excluded.hear,
             over_budget = excluded.over_budget, state = excluded.state, halt = excluded.halt,
             left_out = excluded.left_out, past_job = excluded.past_job",
        named_params! {
            ":project": making.project.to_string(),
            ":owner": making.owner.to_string(),
            ":goal": making.goal.code(),
            ":hear": making.hear.map(TranscriptionProvider::code),
            ":over": making.over_budget,
            ":state": state,
            ":halt": halt,
            ":left": left_out_json(&making.left_out),
            ":past": making.past.map(|id| id.to_string()),
            ":watch": making.to_watch,
            ":asked": to_unix_millis(making.asked_at),
        },
    )
    .map(drop)
    .map_err(boxed)
}

impl Database {
    fn makings(&self, rest: &str, of: String) -> Result<Vec<HighlightMaking>, RepositoryError> {
        self.conn()
            .prepare_cached(&format!("{SELECT} {rest}"))
            .and_then(|mut statement| {
                statement
                    .query_map([of], read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)
    }
}

impl HighlightMakingRepository for Database {
    fn highlight_making(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<HighlightMaking>, RepositoryError> {
        Ok(self
            .makings("WHERE m.project_id = ?1", project.to_string())?
            .pop())
    }

    fn makings_going(&self, owner: ProfileId) -> Result<Vec<HighlightMaking>, RepositoryError> {
        self.makings(
            "WHERE m.profile_id = ?1 AND m.state = 'going' ORDER BY m.asked_at, m.rowid",
            owner.to_string(),
        )
    }

    fn makings_of(&self, source: SourceVideoId) -> Result<Vec<HighlightMaking>, RepositoryError> {
        self.makings(
            "JOIN highlight_video h ON h.project_id = m.project_id
             WHERE h.source_id = ?1 ORDER BY h.start_ms",
            source.to_string(),
        )
    }

    fn save_making(&self, making: &HighlightMaking) -> Result<(), RepositoryError> {
        write_making(&self.conn(), making)
    }

    fn set_to_watch(&self, project: VideoProjectId, to_watch: bool) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE highlight_making SET to_watch = ?2 WHERE project_id = ?1",
                params![project.to_string(), to_watch],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<BatchOptions>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT options FROM highlight_last_options
                 WHERE profile_id = ?1 AND channel_id IS ?2",
                params![owner.to_string(), channel.map(|id| id.to_string())],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|options| options.map(|json| BatchOptions::from_json(&json)))
            .map_err(boxed)
    }

    fn save_last_options(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        batch: &BatchOptions,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO highlight_last_options (profile_id, channel_id, options)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (profile_id, COALESCE(channel_id, ''))
                 DO UPDATE SET options = excluded.options",
                params![
                    owner.to_string(),
                    channel.map(|id| id.to_string()),
                    batch.to_json()
                ],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn option_sets(&self, owner: ProfileId) -> Result<Vec<OptionSet>, RepositoryError> {
        self.conn()
            .prepare_cached(
                "SELECT id, name, options FROM highlight_option_set
                 WHERE profile_id = ?1 ORDER BY name",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], |row| {
                        Ok(OptionSet {
                            id: id(&row.get::<_, String>(0)?)?,
                            owner,
                            name: row.get(1)?,
                            batch: BatchOptions::from_json(&row.get::<_, String>(2)?),
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)
    }

    fn save_option_set(
        &self,
        owner: ProfileId,
        name: &str,
        batch: &BatchOptions,
    ) -> Result<OptionSetId, RepositoryError> {
        // SQLite folds only plain letters: *Edição* and *EDIÇÃO* are one name
        // too, and the newer spelling stays.
        let same = self
            .option_sets(owner)?
            .into_iter()
            .find(|set| set.name.to_lowercase() == name.to_lowercase());
        let id_of = |set: &OptionSet| set.id.to_string();
        self.conn()
            .query_row(
                "INSERT INTO highlight_option_set (id, profile_id, name, options)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, options = excluded.options
                 ON CONFLICT (profile_id, name)
                 DO UPDATE SET name = excluded.name, options = excluded.options
                 RETURNING id",
                params![
                    same.as_ref()
                        .map_or_else(|| OptionSetId::new().to_string(), id_of),
                    owner.to_string(),
                    name,
                    batch.to_json()
                ],
                |row| id(&row.get::<_, String>(0)?),
            )
            .map_err(boxed)
    }

    fn delete_option_set(&self, owner: ProfileId, id: OptionSetId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM highlight_option_set WHERE profile_id = ?1 AND id = ?2",
                [owner.to_string(), id.to_string()],
            )
            .map(drop)
            .map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        BlockedNetwork, Gate, HighlightFrame, HighlightOptions, JobId, MakingHalt, MaxDuration,
        Network, SourceVideoRepository,
    };

    use super::*;
    use crate::highlight_video::tests::made;

    fn making(project: VideoProjectId, owner: ProfileId) -> HighlightMaking {
        HighlightMaking {
            project,
            owner,
            goal: MakingGoal::Render,
            hear: Some(TranscriptionProvider::Google),
            over_budget: false,
            progress: MakingProgress::Going,
            left_out: Vec::new(),
            past: None,
            to_watch: true,
            asked_at: SystemTime::UNIX_EPOCH + Duration::from_secs(9),
        }
    }

    #[test]
    fn a_batch_remembers_each_video_until_it_goes() {
        let made = made();
        let db = &made.store.db;
        let mut making = making(made.video.project, made.store.owner);
        db.save_making(&making).unwrap();
        assert_eq!(
            db.highlight_making(making.project).unwrap(),
            Some(making.clone())
        );
        let going = |db: &Database| db.makings_going(made.store.owner).unwrap();
        assert_eq!(going(db), std::slice::from_ref(&making));
        assert_eq!(
            db.makings_of(made.source.id).unwrap(),
            std::slice::from_ref(&making)
        );

        // Watched while a step ends: saving that does not mark it again.
        db.set_to_watch(making.project, false).unwrap();
        making.progress = MakingProgress::Halted(MakingHalt::Gates);
        making.left_out = vec![BlockedNetwork {
            network: Network::YouTube,
            gate: Gate::TooLong {
                limit: MaxDuration::from_seconds(180).unwrap(),
            },
        }];
        making.past = Some(JobId::new());
        db.save_making(&making).unwrap();
        making.to_watch = false;
        assert_eq!(
            db.highlight_making(making.project).unwrap(),
            Some(making.clone())
        );
        assert!(going(db).is_empty());

        // The source goes and the video stays, with what it was asked for.
        db.delete_source_video(made.source.id).unwrap();
        assert!(db.highlight_making(making.project).unwrap().is_some());
        db.conn()
            .execute(
                "DELETE FROM video_project WHERE id = ?1",
                [making.project.to_string()],
            )
            .unwrap();
        assert_eq!(db.highlight_making(making.project).unwrap(), None);
        // A step that ends after its video was deleted brings nothing back.
        db.save_making(&making).unwrap();
        assert_eq!(db.highlight_making(making.project).unwrap(), None);
    }

    #[test]
    fn options_are_kept_per_channel_and_under_a_name() {
        let made = made();
        let db = &made.store.db;
        let owner = made.store.owner;
        let blurred = BatchOptions {
            options: HighlightOptions {
                frame: HighlightFrame::Blur,
                captions: false,
                ..HighlightOptions::default()
            },
            goal: MakingGoal::Edit,
        };
        assert_eq!(db.last_options(owner, None).unwrap(), None);
        db.save_last_options(owner, None, &BatchOptions::default())
            .unwrap();
        db.save_last_options(owner, None, &blurred).unwrap();
        assert_eq!(db.last_options(owner, None).unwrap(), Some(blurred));
        assert_eq!(
            db.last_options(owner, Some(ChannelId::new())).unwrap(),
            None
        );

        let podcast = db.save_option_set(owner, "Podcast", &blurred).unwrap();
        db.save_option_set(owner, "Live", &blurred).unwrap();
        // The same name in other capitals is the same one.
        let again = db
            .save_option_set(owner, "podcast", &BatchOptions::default())
            .unwrap();
        assert_eq!(again, podcast);
        let sets = db.option_sets(owner).unwrap();
        let names: Vec<_> = sets.iter().map(|set| set.name.as_str()).collect();
        assert_eq!(names, ["Live", "podcast"]);
        assert_eq!(sets[1].batch, BatchOptions::default());
        db.delete_option_set(owner, podcast).unwrap();
        assert_eq!(db.option_sets(owner).unwrap().len(), 1);
    }

    #[test]
    fn a_batch_in_a_restored_backup_waits_to_be_asked() {
        let made = made();
        let db = &made.store.db;
        let making = making(made.video.project, made.store.owner);
        db.save_making(&making).unwrap();
        // Going into the backup changes nothing; coming out of it does.
        crate::backup::clean(&db.conn(), None).unwrap();
        assert_eq!(db.makings_going(made.store.owner).unwrap().len(), 1);
        crate::backup::clean(&db.conn(), Some(SystemTime::now())).unwrap();
        assert!(db.makings_going(made.store.owner).unwrap().is_empty());
        assert!(matches!(
            db.highlight_making(making.project)
                .unwrap()
                .unwrap()
                .progress,
            MakingProgress::Halted(MakingHalt::Stopped { .. })
        ));
    }
}
