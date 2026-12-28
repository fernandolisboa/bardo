//! Runs ahead (#506): what each was asked for and where it stands, the
//! steps it took, what is unseen, and the choices a channel used last.

use std::time::SystemTime;

use bardo_domain::{
    AcceptedRisks, ChannelId, ProfileId, RepositoryError, RunAhead, RunAheadChoices, RunAheadId,
    RunAheadRepository, RunAheadStep, RunPosting, RunState, RunStepKind, SeenHow, Unseen,
    UnseenKind, UnseenThing, VideoProjectId, left_out_from_json, left_out_json,
};
use rusqlite::{OptionalExtension, Row, named_params, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT: &str = "SELECT r.id, r.project_id, r.profile_id, r.channel_id, r.owner_project_id,
     r.choices, r.accepted_at, r.statement, r.state, r.halt, r.started_at, r.continued_at,
     r.ended_at, r.closed, r.left_out, r.posting FROM run_ahead r";

/// No later run ahead of the same video.
const LATEST: &str = "NOT EXISTS (SELECT 1 FROM run_ahead later
     WHERE later.project_id = r.project_id
       AND (later.started_at, later.rowid) > (r.started_at, r.rowid))";

fn id<T: From<Uuid>>(text: &str) -> rusqlite::Result<T> {
    Uuid::parse_str(text).map(T::from).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn maybe_id<T: From<Uuid>>(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<T>> {
    row.get::<_, Option<String>>(column)?
        .as_deref()
        .map(id)
        .transpose()
}

fn maybe_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<SystemTime>> {
    Ok(row.get::<_, Option<i64>>(column)?.map(from_unix_millis))
}

fn read(row: &Row<'_>) -> rusqlite::Result<RunAhead> {
    Ok(RunAhead {
        id: id(&row.get::<_, String>(0)?)?,
        project: id(&row.get::<_, String>(1)?)?,
        owner: id(&row.get::<_, String>(2)?)?,
        channel: maybe_id(row, 3)?,
        owner_project: maybe_id(row, 4)?,
        choices: RunAheadChoices::of_run_json(&row.get::<_, String>(5)?),
        accepted: AcceptedRisks {
            at: from_unix_millis(row.get(6)?),
            statement: row.get(7)?,
        },
        state: RunState::restore(
            &row.get::<_, String>(8)?,
            row.get::<_, Option<String>>(9)?.as_deref(),
        ),
        started_at: from_unix_millis(row.get(10)?),
        continued_at: maybe_at(row, 11)?,
        ended_at: maybe_at(row, 12)?,
        closed: row.get(13)?,
        left_out: left_out_from_json(&row.get::<_, String>(14)?),
        posting: row
            .get::<_, Option<String>>(15)?
            .as_deref()
            .and_then(RunPosting::from_json),
    })
}

impl Database {
    fn runs(&self, rest: &str, of: String) -> Result<Vec<RunAhead>, RepositoryError> {
        self.conn()
            .prepare_cached(&format!("{SELECT} WHERE {rest}"))
            .and_then(|mut statement| {
                statement
                    .query_map([of], read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)
    }
}

impl RunAheadRepository for Database {
    fn start_run(&self, run: &RunAhead) -> Result<bool, RepositoryError> {
        let (state, halt) = run.state.stored();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        // One statement decides, so two asks at once cannot both start.
        let started = tx
            .execute(
                "INSERT INTO run_ahead (id, project_id, profile_id, channel_id, owner_project_id,
                     choices, accepted_at, statement, state, halt, started_at, continued_at,
                     ended_at, closed, left_out, posting)
                 SELECT :id, :project, :owner, :channel, :owner_project, :choices, :accepted,
                     :statement, :state, :halt, :started, :continued, :ended, :closed, :left_out,
                     :posting
                 WHERE NOT EXISTS (SELECT 1 FROM run_ahead
                                   WHERE project_id = :project AND state = 'going')",
                named_params! {
                    ":id": run.id.to_string(),
                    ":project": run.project.to_string(),
                    ":owner": run.owner.to_string(),
                    ":channel": run.channel.map(|id| id.to_string()),
                    ":owner_project": run.owner_project.map(|id| id.to_string()),
                    ":choices": run.choices.to_json(),
                    ":accepted": to_unix_millis(run.accepted.at),
                    ":statement": run.accepted.statement,
                    ":state": state,
                    ":halt": halt,
                    ":started": to_unix_millis(run.started_at),
                    ":continued": run.continued_at.map(to_unix_millis),
                    ":ended": run.ended_at.map(to_unix_millis),
                    ":closed": run.closed,
                    ":left_out": left_out_json(&run.left_out),
                    ":posting": run.posting.as_ref().map(RunPosting::to_json),
                },
            )
            .map_err(boxed)?;
        tx.execute(
            "UPDATE run_ahead SET closed = 1 WHERE project_id = ?1 AND state <> 'going'",
            [run.project.to_string()],
        )
        .map_err(boxed)?;
        if started == 0 {
            return Ok(false);
        }
        tx.commit().map_err(boxed)?;
        Ok(true)
    }

    fn save_run(&self, run: &RunAhead) -> Result<(), RepositoryError> {
        let (state, halt) = run.state.stored();
        self.conn()
            .execute(
                "UPDATE run_ahead SET state = ?2, halt = ?3, continued_at = ?4, ended_at = ?5,
                     closed = ?6, left_out = ?7, posting = ?8
                 WHERE id = ?1",
                params![
                    run.id.to_string(),
                    state,
                    halt,
                    run.continued_at.map(to_unix_millis),
                    run.ended_at.map(to_unix_millis),
                    run.closed,
                    left_out_json(&run.left_out),
                    run.posting.as_ref().map(RunPosting::to_json),
                ],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn run(&self, id: RunAheadId) -> Result<Option<RunAhead>, RepositoryError> {
        Ok(self.runs("r.id = ?1", id.to_string())?.pop())
    }

    fn latest_run(&self, project: VideoProjectId) -> Result<Option<RunAhead>, RepositoryError> {
        Ok(self
            .runs(
                "r.project_id = ?1 ORDER BY r.started_at DESC, r.rowid DESC LIMIT 1",
                project.to_string(),
            )?
            .pop())
    }

    fn runs_going(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError> {
        self.runs(
            "r.profile_id = ?1 AND r.state = 'going' ORDER BY r.started_at, r.rowid",
            owner.to_string(),
        )
    }

    fn runs_open(&self, owner: ProfileId) -> Result<Vec<RunAhead>, RepositoryError> {
        self.runs(
            &format!(
                "r.profile_id = ?1 AND r.closed = 0 AND {LATEST} ORDER BY r.started_at, r.rowid"
            ),
            owner.to_string(),
        )
    }

    fn run_steps(&self, run: RunAheadId) -> Result<Vec<RunAheadStep>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(
                "SELECT kind, things, job_id, taken_at, settled FROM run_ahead_step
                 WHERE run_id = ?1 ORDER BY position",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([run.to_string()], |row| {
                        // Settling writes them back by their place, so none
                        // may be left out: one this Bardo does not know is
                        // an error, not a gap.
                        let code = row.get::<_, String>(0)?;
                        let kind = RunStepKind::from_code(&code).ok_or_else(|| {
                            rusqlite::Error::FromSqlConversionFailure(
                                0,
                                rusqlite::types::Type::Text,
                                format!("unknown step of a run ahead: {code}").into(),
                            )
                        })?;
                        Ok(RunAheadStep {
                            kind,
                            things: row.get(1)?,
                            job: maybe_id(row, 2)?,
                            at: from_unix_millis(row.get(3)?),
                            settled: row.get(4)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            });
        rows.map_err(boxed)
    }

    fn add_run_step(&self, run: RunAheadId, step: &RunAheadStep) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO run_ahead_step (run_id, position, kind, things, job_id, taken_at,
                     settled)
                 SELECT ?1, COALESCE(MAX(position) + 1, 0), ?2, ?3, ?4, ?5, ?6
                 FROM run_ahead_step WHERE run_id = ?1",
                params![
                    run.to_string(),
                    step.kind.code(),
                    step.things,
                    step.job.map(|id| id.to_string()),
                    to_unix_millis(step.at),
                    step.settled,
                ],
            )
            .map(drop)
            .map_err(boxed)
    }

    fn settle_run_steps(
        &self,
        run: RunAheadId,
        steps: &[RunAheadStep],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for (position, step) in (0_i64..).zip(steps) {
            tx.execute(
                "UPDATE run_ahead_step SET settled = ?3 WHERE run_id = ?1 AND position = ?2",
                params![run.to_string(), position, step.settled],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn unseen(&self, project: VideoProjectId) -> Result<Vec<Unseen>, RepositoryError> {
        let rows = self
            .conn()
            .prepare_cached(
                "SELECT kind, thing_id, run_id, made_at, seen_at, seen_how FROM unseen
                 WHERE project_id = ?1 ORDER BY made_at, rowid",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], |row| {
                        // A kind a newer Bardo keeps is not shown here.
                        let Some(kind) = UnseenKind::from_code(&row.get::<_, String>(0)?) else {
                            return Ok(None);
                        };
                        let how = row.get::<_, Option<String>>(5)?.unwrap_or_default();
                        Ok(Some(Unseen {
                            project,
                            thing: UnseenThing {
                                kind,
                                id: id(&row.get::<_, String>(1)?)?,
                            },
                            run: maybe_id(row, 2)?,
                            made_at: from_unix_millis(row.get(3)?),
                            seen: maybe_at(row, 4)?
                                .map(|at| (at, SeenHow::from_code_or_default(&how))),
                        }))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        Ok(rows.into_iter().flatten().collect())
    }

    fn note_unseen(&self, unseen: &[Unseen]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for one in unseen {
            tx.execute(
                "INSERT INTO unseen (project_id, kind, thing_id, run_id, made_at, seen_at, seen_how)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
                 WHERE EXISTS (SELECT 1 FROM video_project WHERE id = ?1)
                 ON CONFLICT (project_id, kind, thing_id) DO NOTHING",
                params![
                    one.project.to_string(),
                    one.thing.kind.code(),
                    one.thing.id.to_string(),
                    one.run.map(|id| id.to_string()),
                    to_unix_millis(one.made_at),
                    one.seen.map(|(at, _)| to_unix_millis(at)),
                    one.seen.map(|(_, how)| how.code()),
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn mark_seen(
        &self,
        project: VideoProjectId,
        things: &[UnseenThing],
        at: SystemTime,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for thing in things {
            tx.execute(
                "UPDATE unseen SET seen_at = ?4, seen_how = ?5
                 WHERE project_id = ?1 AND kind = ?2 AND thing_id = ?3 AND seen_at IS NULL",
                params![
                    project.to_string(),
                    thing.kind.code(),
                    thing.id.to_string(),
                    to_unix_millis(at),
                    how.code(),
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
    ) -> Result<Option<RunAheadChoices>, RepositoryError> {
        self.conn()
            .query_row(
                "SELECT choices FROM run_ahead_last_choices
                 WHERE profile_id = ?1 AND channel_id IS ?2",
                params![owner.to_string(), channel.map(|id| id.to_string())],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|choices| choices.map(|json| RunAheadChoices::from_json(&json)))
            .map_err(boxed)
    }

    fn save_last_run_choices(
        &self,
        owner: ProfileId,
        channel: Option<ChannelId>,
        choices: &RunAheadChoices,
    ) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO run_ahead_last_choices (profile_id, channel_id, choices)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (profile_id, COALESCE(channel_id, ''))
                 DO UPDATE SET choices = excluded.choices",
                params![
                    owner.to_string(),
                    channel.map(|id| id.to_string()),
                    choices.to_json()
                ],
            )
            .map(drop)
            .map_err(boxed)
    }
}

#[cfg(test)]
#[path = "run_ahead_tests.rs"]
mod tests;
