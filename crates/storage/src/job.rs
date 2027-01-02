use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use bardo_domain::{
    Holder, Job, JobFailure, JobHeldElsewhere, JobId, JobRecord, JobRepository, JobState,
    ProfileId, Progress, RepositoryError, RunAheadId, RunnerRole, RunnerSeen,
};

use crate::project::{OriginRow, origin_of};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis, to_unix_millis_not_before};

/// The columns `JobRow::read` reads, in its order.
const JOB_COLUMNS: &str = "id, profile_id, kind, payload, state, progress, attempts, checkpoint,
     external_handle, failure_kind, failure_detail, retry_at, run_at, paid_call,
     owner_project_id, project_name, channel_name, video_title, run_ahead_id";

/// How long a runner that stopped saying it is up keeps its row.
const FORGET_RUNNER_AFTER_MILLIS: i64 = 24 * 60 * 60 * 1000;

/// Column values of a job row, before parsing.
struct JobRow {
    id: String,
    profile_id: String,
    kind: String,
    payload: String,
    state: String,
    progress: i64,
    attempts: i64,
    checkpoint: Option<String>,
    external_handle: Option<String>,
    failure_kind: Option<String>,
    failure_detail: Option<String>,
    retry_at: Option<i64>,
    run_at: Option<i64>,
    paid_call: Option<String>,
    origin: OriginRow,
    run_ahead: Option<String>,
}

impl JobRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            profile_id: row.get(1)?,
            kind: row.get(2)?,
            payload: row.get(3)?,
            state: row.get(4)?,
            progress: row.get(5)?,
            attempts: row.get(6)?,
            checkpoint: row.get(7)?,
            external_handle: row.get(8)?,
            failure_kind: row.get(9)?,
            failure_detail: row.get(10)?,
            retry_at: row.get(11)?,
            run_at: row.get(12)?,
            paid_call: row.get(13)?,
            origin: OriginRow::read(row, 14)?,
            run_ahead: row.get(18)?,
        })
    }

    /// Rebuilds the job through the domain's consistency check, so a row
    /// edited outside the app cannot load a state no transition produces.
    fn into_job(self) -> Result<Job, RepositoryError> {
        let failure = match (self.failure_kind, self.failure_detail) {
            (Some(kind), Some(detail)) => {
                Some(JobFailure::new(kind.parse().map_err(boxed)?, detail))
            }
            _ => None,
        };
        let record = JobRecord {
            id: JobId::from(Uuid::parse_str(&self.id).map_err(boxed)?),
            owner: ProfileId::from(Uuid::parse_str(&self.profile_id).map_err(boxed)?),
            kind: self.kind.parse().map_err(boxed)?,
            payload: self.payload,
            state: self.state.parse().map_err(boxed)?,
            progress: Progress::from_permille(u16::try_from(self.progress).map_err(boxed)?),
            attempts: u32::try_from(self.attempts).map_err(boxed)?,
            checkpoint: self.checkpoint,
            external_handle: self.external_handle,
            paid_call: self.paid_call,
            failure,
            retry_at: self.retry_at.map(from_unix_millis),
            run_at: self.run_at.map(from_unix_millis),
            origin: self.origin.into_origin()?,
            run_ahead: self
                .run_ahead
                .map(|id| Uuid::parse_str(&id).map(RunAheadId::from))
                .transpose()
                .map_err(boxed)?,
        };
        Job::restore(record).map_err(boxed)
    }
}

impl Database {
    /// The owner's jobs another runner's live lease holds at `now`, that
    /// meet `also` (SQL on `job`).
    fn held_by_others(
        &self,
        owner: ProfileId,
        now: SystemTime,
        also: &str,
    ) -> Result<HashSet<JobId>, RepositoryError> {
        let ids = self
            .conn()
            .prepare(&format!(
                "SELECT id FROM job
                 WHERE profile_id = ?1 AND leased_by IS NOT NULL AND leased_by <> ?2
                   AND leased_until > ?3 {also}"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map(
                        params![owner.to_string(), self.runner(), to_unix_millis(now)],
                        |row| row.get::<_, String>(0),
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        ids.iter()
            .map(|id| Ok(JobId::from(Uuid::parse_str(id).map_err(boxed)?)))
            .collect()
    }

    /// Inserts or updates `job` over `conn`, a transaction's or not.
    fn save_on(&self, conn: &rusqlite::Connection, job: &Job) -> Result<(), RepositoryError> {
        let failure = job.failure();
        // A job another runner's live lease holds is that runner's: the
        // update is skipped, and the caller told.
        let saved = conn
            .execute(
                &format!(
                    "INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts,
                                      checkpoint, external_handle, failure_kind, failure_detail,
                                      retry_at, run_at, paid_call, owner_project_id, project_name,
                                      channel_name, video_title, run_ahead_id)
                     SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?16,
                            COALESCE(origin.project_id, whole.id),
                            COALESCE(origin.project_name, whole.name), origin.channel_name,
                            origin.video_title,
                            (SELECT id FROM run_ahead WHERE id = ?17)
                     FROM (SELECT 1) LEFT JOIN {} origin ON 1
                     -- A job for a whole project (packing its media) names
                     -- it as `owner_project`.
                     LEFT JOIN project whole ON whole.id =
                         CASE WHEN json_valid(?4) THEN json_extract(?4, '$.owner_project') END
                     WHERE 1
                     ON CONFLICT (id) DO UPDATE SET
                         state = excluded.state,
                         progress = excluded.progress,
                         attempts = excluded.attempts,
                         checkpoint = excluded.checkpoint,
                         external_handle = excluded.external_handle,
                         failure_kind = excluded.failure_kind,
                         failure_detail = excluded.failure_detail,
                         retry_at = excluded.retry_at,
                         run_at = excluded.run_at,
                         paid_call = excluded.paid_call,
                         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                     WHERE job.leased_by IS NULL OR job.leased_by = ?14
                           OR job.leased_until <= ?15",
                    origin_of(
                        "CASE WHEN json_valid(?4) THEN json_extract(?4, '$.project') END",
                        "CASE WHEN json_valid(?4) THEN json_extract(?4, '$.channel') END",
                    ),
                ),
                params![
                    job.id().to_string(),
                    job.owner().to_string(),
                    job.kind().code(),
                    job.payload(),
                    job.state().code(),
                    job.progress().permille(),
                    job.attempts(),
                    job.checkpoint(),
                    job.external_handle(),
                    failure.map(|f| f.kind.code()),
                    failure.map(|f| f.detail.as_str()),
                    job.retry_at().map(to_unix_millis_not_before),
                    job.run_at().map(to_unix_millis_not_before),
                    self.runner(),
                    to_unix_millis(bardo_domain::now()),
                    job.paid_call(),
                    job.run_ahead().map(|id| id.to_string()),
                ],
            )
            .map_err(boxed)?;
        if saved == 0 {
            return Err(JobHeldElsewhere.into());
        }
        Ok(())
    }
}

impl JobRepository for Database {
    fn list(&self, owner: ProfileId) -> Result<Vec<Job>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(&format!(
                "SELECT {JOB_COLUMNS} FROM job WHERE profile_id = ?1 ORDER BY rowid"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], JobRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(JobRow::into_job).collect()
    }

    fn save(&self, job: &Job) -> Result<(), RepositoryError> {
        self.save_on(&self.conn(), job)
    }

    fn save_all(&self, jobs: &[Job]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for job in jobs {
            self.save_on(&tx, job)?;
        }
        tx.commit().map_err(boxed)
    }

    fn ended(&self, owner: ProfileId) -> Result<HashMap<JobId, SystemTime>, RepositoryError> {
        let conn = self.conn();
        let rows = conn
            .prepare(
                "SELECT id, CAST(ROUND((julianday(updated_at) - 2440587.5) * 86400000) AS INTEGER)
                 FROM job WHERE profile_id = ?1 AND state IN (?2, ?3, ?4)",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(
                        params![
                            owner.to_string(),
                            JobState::Done.code(),
                            JobState::Failed.code(),
                            JobState::Cancelled.code(),
                        ],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(id, at)| {
                let id = JobId::from(Uuid::parse_str(&id).map_err(boxed)?);
                Ok((id, from_unix_millis(at)))
            })
            .collect()
    }

    fn job(&self, id: JobId) -> Result<Option<Job>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                &format!("SELECT {JOB_COLUMNS} FROM job WHERE id = ?1"),
                [id.to_string()],
                JobRow::read,
            )
            .optional()
            .map_err(boxed)?;
        row.map(JobRow::into_job).transpose()
    }

    fn lease(
        &self,
        id: JobId,
        now: SystemTime,
        until: SystemTime,
    ) -> Result<bool, RepositoryError> {
        // One statement, so two runners racing for a job cannot both win.
        let leased = self
            .conn()
            .execute(
                "UPDATE job SET leased_by = ?2, leased_until = ?3
                 WHERE id = ?1
                   AND (leased_by IS NULL OR leased_by = ?2 OR leased_until <= ?4)",
                params![
                    id.to_string(),
                    self.runner(),
                    to_unix_millis(until),
                    to_unix_millis(now),
                ],
            )
            .map_err(boxed)?;
        Ok(leased > 0)
    }

    fn renew(&self, ids: &[JobId], until: SystemTime) -> Result<Vec<JobId>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("UPDATE job SET leased_until = ?3 WHERE id = ?1 AND leased_by = ?2")
            .map_err(boxed)?;
        let mut lost = Vec::new();
        for id in ids {
            let renewed = statement
                .execute(params![
                    id.to_string(),
                    self.runner(),
                    to_unix_millis(until)
                ])
                .map_err(boxed)?;
            if renewed == 0 {
                lost.push(*id);
            }
        }
        Ok(lost)
    }

    fn release(&self, id: JobId) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "UPDATE job SET leased_by = NULL, leased_until = NULL
                 WHERE id = ?1 AND leased_by = ?2",
                params![id.to_string(), self.runner()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn held_elsewhere(
        &self,
        owner: ProfileId,
        now: SystemTime,
    ) -> Result<HashSet<JobId>, RepositoryError> {
        self.held_by_others(owner, now, "")
    }

    fn left_behind(
        &self,
        owner: ProfileId,
        now: SystemTime,
    ) -> Result<HashSet<JobId>, RepositoryError> {
        // A runner has its row from its start until it leaves; one that
        // died without leaving keeps it, and is not known to be gone.
        self.held_by_others(
            owner,
            now,
            "AND NOT EXISTS (SELECT 1 FROM job_runner WHERE id = job.leased_by)",
        )
    }

    fn heartbeat(
        &self,
        role: RunnerRole,
        started_at: SystemTime,
        now: SystemTime,
    ) -> Result<(), RepositoryError> {
        let now = to_unix_millis(now);
        let conn = self.conn();
        conn.execute(
            "INSERT INTO job_runner (id, role, started_at, seen_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET seen_at = excluded.seen_at",
            params![self.runner(), role.code(), to_unix_millis(started_at), now],
        )
        .map_err(boxed)?;
        // Runners that died without leaving.
        conn.execute(
            "DELETE FROM job_runner WHERE seen_at < ?1",
            [now.saturating_sub(FORGET_RUNNER_AFTER_MILLIS)],
        )
        .map_err(boxed)?;
        Ok(())
    }

    fn runners(&self, since: SystemTime) -> Result<Vec<RunnerSeen>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(
                "SELECT role, started_at, seen_at FROM job_runner
                 WHERE id <> ?1 AND seen_at >= ?2 ORDER BY started_at",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(params![self.runner(), to_unix_millis(since)], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(role, started_at, seen_at)| {
                Ok(RunnerSeen {
                    role: role.parse().map_err(boxed)?,
                    started_at: from_unix_millis(started_at),
                    seen_at: from_unix_millis(seen_at),
                })
            })
            .collect()
    }

    fn leave(&self) -> Result<(), RepositoryError> {
        self.conn()
            .execute("DELETE FROM job_runner WHERE id = ?1", [self.runner()])
            .map_err(boxed)?;
        Ok(())
    }

    fn hold(&self, now: SystemTime, until: SystemTime) -> Result<bool, RepositoryError> {
        // One statement, so two runners racing for the hold cannot both
        // win: it is taken when free or run out, renewed when it is ours.
        let held = self
            .conn()
            .execute(
                "INSERT INTO runner_hold (id, held_by, held_until) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET
                     held_by = excluded.held_by,
                     held_until = excluded.held_until
                 WHERE runner_hold.held_by = excluded.held_by OR runner_hold.held_until <= ?3",
                params![self.runner(), to_unix_millis(until), to_unix_millis(now)],
            )
            .map_err(boxed)?;
        Ok(held > 0)
    }

    fn release_hold(&self) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM runner_hold WHERE held_by = ?1",
                [self.runner()],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn clear_hold(&self) -> Result<(), RepositoryError> {
        self.conn()
            .execute("DELETE FROM runner_hold", [])
            .map_err(boxed)?;
        Ok(())
    }

    fn holder(&self, now: SystemTime) -> Result<Option<Holder>, RepositoryError> {
        let held_by: Option<String> = self
            .conn()
            .query_row(
                "SELECT held_by FROM runner_hold WHERE held_until > ?1",
                [to_unix_millis(now)],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)?;
        Ok(held_by.map(|by| {
            if by == self.runner() {
                Holder::ThisRunner
            } else {
                Holder::OtherRunner
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bardo_domain::{
        JobFailureKind, JobKind, ProfileRepository, RetryPolicy, RunnerRole, RunnerSeen,
        UiLanguage, UserProfile,
    };

    use super::*;

    fn database_with_profile() -> (Database, ProfileId) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        (db, profile.id)
    }

    fn job(owner: ProfileId) -> Job {
        Job::new(owner, JobKind::Countdown, r#"{"steps":3}"#)
    }

    /// A job that has been through most transitions, so every column holds
    /// a value.
    fn busy_job(owner: ProfileId) -> Job {
        let now = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_123);
        let mut job = job(owner);
        job.start(now).unwrap();
        job.record_progress(Progress::of(1, 3), Some("1".into()))
            .unwrap();
        job.record_external_handle("provider-job-7").unwrap();
        job.fail_attempt(
            JobFailure::new(JobFailureKind::Simulated, "timeout"),
            now,
            &RetryPolicy::default(),
        )
        .unwrap();
        job
    }

    #[test]
    fn saved_job_is_read_back_with_every_field() {
        let (db, owner) = database_with_profile();
        let saved = busy_job(owner);
        JobRepository::save(&db, &saved).unwrap();
        assert_eq!(JobRepository::list(&db, owner).unwrap(), [saved]);
    }

    #[test]
    fn only_a_job_that_ended_has_the_time_it_did() {
        let (db, owner) = database_with_profile();
        let waiting = job(owner);
        let mut cancelled = job(owner);
        cancelled.cancel().unwrap();
        // The database keeps whole milliseconds, and on Windows it reads a
        // clock that moves in steps of about 16 ms, behind this one.
        let before = SystemTime::now() - Duration::from_millis(100);
        for job in [&waiting, &cancelled] {
            JobRepository::save(&db, job).unwrap();
        }
        let after = SystemTime::now() + Duration::from_millis(1);
        let ended = db.ended(owner).unwrap();
        assert_eq!(ended.len(), 1);
        let at = ended[&cancelled.id()];
        assert!((before..=after).contains(&at), "{at:?}");
    }

    #[test]
    fn a_waiting_job_keeps_its_time() {
        let (db, owner) = database_with_profile();
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_600_456);
        let saved = Job::scheduled(owner, JobKind::Countdown, "{}", at);
        JobRepository::save(&db, &saved).unwrap();
        let listed = JobRepository::list(&db, owner).unwrap();
        assert_eq!(listed, [saved]);
        assert_eq!(listed[0].run_at(), Some(at));
    }

    #[test]
    fn a_time_between_two_milliseconds_is_never_read_back_earlier() {
        let (db, owner) = database_with_profile();
        let whole = SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_600_456);
        let next = whole + Duration::from_millis(1);
        for (time, kept) in [
            (whole, whole),
            (whole + Duration::from_nanos(100), next),
            (whole + Duration::from_micros(999), next),
        ] {
            let scheduled = Job::scheduled(owner, JobKind::Countdown, "{}", time);
            JobRepository::save(&db, &scheduled).unwrap();
            let read = JobRepository::job(&db, scheduled.id()).unwrap().unwrap();
            assert_eq!(read.run_at(), Some(kept));

            let mut failed = job(owner);
            failed.start(time).unwrap();
            let policy = RetryPolicy::default();
            let failure = JobFailure::new(JobFailureKind::Simulated, "timeout");
            failed.fail_attempt(failure, time, &policy).unwrap();
            JobRepository::save(&db, &failed).unwrap();
            let read = JobRepository::job(&db, failed.id()).unwrap().unwrap();
            assert_eq!(read.retry_at(), Some(kept + policy.first_delay));
        }
    }

    #[test]
    fn saving_again_updates_the_job() {
        let (db, owner) = database_with_profile();
        let mut saved = job(owner);
        JobRepository::save(&db, &saved).unwrap();
        saved.cancel().unwrap();
        JobRepository::save(&db, &saved).unwrap();

        let listed = JobRepository::list(&db, owner).unwrap();
        assert_eq!(listed, [saved]);
        assert_eq!(listed[0].state(), JobState::Cancelled);
    }

    #[test]
    fn jobs_saved_together_are_all_saved_or_none() {
        let (db, owner) = database_with_profile();
        let mut stopped = job(owner);
        stopped.cancel().unwrap();
        JobRepository::save(&db, &stopped).unwrap();
        let before = stopped.clone();
        stopped.hand_over("what is left").unwrap();
        let taking = job(owner).going_on_from("what it took");

        // The last one belongs to no profile: nothing of the three stays.
        let refused = job(ProfileId::new());
        assert!(JobRepository::save_all(&db, &[stopped.clone(), taking.clone(), refused]).is_err());
        assert_eq!(JobRepository::list(&db, owner).unwrap(), [before]);

        JobRepository::save_all(&db, &[stopped.clone(), taking.clone()]).unwrap();
        assert_eq!(JobRepository::list(&db, owner).unwrap(), [stopped, taking]);
    }

    #[test]
    fn list_is_oldest_first_and_scoped_to_the_owner() {
        let (db, owner) = database_with_profile();
        let other = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &other).unwrap();

        let first = job(owner);
        let second = job(owner);
        JobRepository::save(&db, &first).unwrap();
        JobRepository::save(&db, &job(other.id)).unwrap();
        JobRepository::save(&db, &second).unwrap();
        // Updating does not move a job in the list.
        JobRepository::save(&db, &first).unwrap();

        let ids: Vec<_> = JobRepository::list(&db, owner)
            .unwrap()
            .iter()
            .map(Job::id)
            .collect();
        assert_eq!(ids, [first.id(), second.id()]);
    }

    #[test]
    fn a_job_needs_an_existing_profile() {
        let db = Database::open_in_memory().unwrap();
        assert!(JobRepository::save(&db, &job(ProfileId::new())).is_err());
    }

    #[test]
    fn jobs_survive_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let profile = UserProfile::new(UiLanguage::EnUs);
        let saved = busy_job(profile.id);
        {
            let db = Database::open(&path).unwrap();
            ProfileRepository::save(&db, &profile).unwrap();
            JobRepository::save(&db, &saved).unwrap();
        }

        let reopened = Database::open(&path).unwrap();
        assert_eq!(JobRepository::list(&reopened, profile.id).unwrap(), [saved]);
    }

    fn at(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(1_700_000_000_000 + millis)
    }

    #[test]
    fn only_one_runner_holds_a_job_until_its_lease_runs_out() {
        let (app, owner) = database_with_profile();
        let agent = app.other_runner();
        let saved = job(owner);
        JobRepository::save(&app, &saved).unwrap();
        let id = saved.id();

        assert!(app.lease(id, at(0), at(30_000)).unwrap());
        assert!(!agent.lease(id, at(1_000), at(31_000)).unwrap(), "held");
        assert!(app.lease(id, at(2_000), at(32_000)).unwrap(), "its own");
        assert_eq!(agent.held_elsewhere(owner, at(3_000)).unwrap(), [id].into());
        assert!(app.held_elsewhere(owner, at(3_000)).unwrap().is_empty());

        // The app stops renewing (it closed or slept): the lease runs out.
        assert!(agent.lease(id, at(32_000), at(62_000)).unwrap());
        assert_eq!(app.renew(&[id], at(70_000)).unwrap(), [id], "lost");
        assert!(agent.renew(&[id], at(70_000)).unwrap().is_empty());
    }

    #[test]
    fn a_held_job_is_left_behind_once_its_runner_leaves() {
        let (app, owner) = database_with_profile();
        let closing = app.other_runner();
        let saved = job(owner);
        JobRepository::save(&app, &saved).unwrap();
        let id = saved.id();
        closing.heartbeat(RunnerRole::App, at(0), at(0)).unwrap();
        assert!(closing.lease(id, at(0), at(30_000)).unwrap());
        assert!(app.left_behind(owner, at(1_000)).unwrap().is_empty(), "up");

        closing.leave().unwrap();
        assert_eq!(app.left_behind(owner, at(1_000)).unwrap(), [id].into());
        assert_eq!(app.held_elsewhere(owner, at(1_000)).unwrap(), [id].into());
        assert!(
            app.left_behind(owner, at(30_000)).unwrap().is_empty(),
            "run out"
        );
    }

    #[test]
    fn a_released_job_is_free_for_the_other_runner_at_once() {
        let (app, owner) = database_with_profile();
        let agent = app.other_runner();
        let saved = job(owner);
        JobRepository::save(&app, &saved).unwrap();
        assert!(app.lease(saved.id(), at(0), at(30_000)).unwrap());
        // Releasing someone else's lease does nothing.
        agent.release(saved.id()).unwrap();
        assert!(!agent.lease(saved.id(), at(1), at(30_001)).unwrap());
        app.release(saved.id()).unwrap();
        assert!(agent.lease(saved.id(), at(2), at(30_002)).unwrap());
    }

    #[test]
    fn a_job_another_runner_holds_is_not_saved_over() {
        let (app, owner) = database_with_profile();
        let agent = app.other_runner();
        let mut saved = job(owner);
        JobRepository::save(&app, &saved).unwrap();
        let now = SystemTime::now();
        assert!(
            agent
                .lease(saved.id(), now, now + Duration::from_secs(60))
                .unwrap()
        );

        saved.cancel().unwrap();
        let refused = JobRepository::save(&app, &saved).unwrap_err();
        assert!(refused.is_held_elsewhere());
        assert_eq!(
            JobRepository::job(&app, saved.id())
                .unwrap()
                .unwrap()
                .state(),
            JobState::Queued
        );
        // The holder saves as usual, and once it lets go so does the app.
        JobRepository::save(&agent, &saved).unwrap();
        agent.release(saved.id()).unwrap();
        saved.retry().unwrap();
        JobRepository::save(&app, &saved).unwrap();
        assert_eq!(JobRepository::job(&app, saved.id()).unwrap(), Some(saved));
    }

    #[test]
    fn a_write_waits_for_another_runners_write_instead_of_failing() {
        // The app and the agent each open the file: a write while the
        // other's is under way waits for it, up to `BUSY_TIMEOUT`, instead
        // of failing with "database is locked".
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let app = Database::open(&path).unwrap();
        let agent = Database::open(&path).unwrap();
        let timeout: i64 = agent
            .conn()
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(timeout as u128, crate::BUSY_TIMEOUT.as_millis());
        app.conn().execute_batch("BEGIN IMMEDIATE").unwrap();
        let held = Duration::from_millis(300);
        let started = std::time::Instant::now();
        let commit = std::thread::spawn(move || {
            std::thread::sleep(held);
            app.conn().execute_batch("COMMIT").unwrap();
        });

        agent
            .heartbeat(RunnerRole::Agent, at(0), at(5_000))
            .unwrap();
        assert!(started.elapsed() >= held, "it waited for the other write");
        commit.join().unwrap();
        assert_eq!(agent.runners(at(0)).unwrap(), []);
        assert_eq!(
            Database::open(&path).unwrap().runners(at(0)).unwrap().len(),
            1
        );
    }

    #[test]
    fn a_transaction_that_reads_before_it_writes_waits_for_another_runners_write() {
        // Begun without the write lock, its write would fail at once with
        // "database is locked", whatever the busy timeout.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let app = Database::open(&path).unwrap();
        let agent = Database::open(&path).unwrap();
        app.conn().execute_batch("BEGIN IMMEDIATE").unwrap();
        let commit = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            app.conn().execute_batch("COMMIT").unwrap();
        });

        let mut conn = agent.conn();
        let tx = conn.transaction().unwrap();
        let jobs: i64 = tx
            .query_row("SELECT count(*) FROM job", [], |row| row.get(0))
            .unwrap();
        assert_eq!(jobs, 0);
        tx.execute("DELETE FROM job", []).unwrap();
        tx.commit().unwrap();
        commit.join().unwrap();
    }

    #[test]
    fn runners_see_each_other_while_they_say_they_are_up() {
        let db = Database::open_in_memory().unwrap();
        let agent = db.other_runner();
        assert!(db.runners(at(0)).unwrap().is_empty());
        agent
            .heartbeat(RunnerRole::Agent, at(0), at(5_000))
            .unwrap();
        db.heartbeat(RunnerRole::App, at(4_000), at(5_000)).unwrap();

        let seen = db.runners(at(1_000)).unwrap();
        assert_eq!(
            seen,
            [RunnerSeen {
                role: RunnerRole::Agent,
                started_at: at(0),
                seen_at: at(5_000),
            }]
        );
        assert!(db.runners(at(6_000)).unwrap().is_empty(), "not seen since");
        agent
            .heartbeat(RunnerRole::Agent, at(0), at(9_000))
            .unwrap();
        assert_eq!(db.runners(at(6_000)).unwrap()[0].seen_at, at(9_000));
        assert_eq!(agent.runners(at(0)).unwrap()[0].role, RunnerRole::App);

        agent.leave().unwrap();
        assert!(db.runners(at(0)).unwrap().is_empty());
    }

    #[test]
    fn one_runner_holds_the_database_until_its_hold_runs_out() {
        let app = Database::open_in_memory().unwrap();
        let agent = app.other_runner();
        assert_eq!(app.holder(at(0)).unwrap(), None);

        assert!(app.hold(at(0), at(1_000)).unwrap());
        assert_eq!(app.holder(at(500)).unwrap(), Some(Holder::ThisRunner));
        assert_eq!(agent.holder(at(500)).unwrap(), Some(Holder::OtherRunner));
        assert!(!agent.hold(at(500), at(2_000)).unwrap(), "the app's");
        assert!(app.hold(at(900), at(3_000)).unwrap(), "renewed");
        assert_eq!(agent.holder(at(2_500)).unwrap(), Some(Holder::OtherRunner));

        // Not renewed, it runs out and is free.
        assert_eq!(agent.holder(at(3_000)).unwrap(), None);
        assert!(agent.hold(at(3_000), at(4_000)).unwrap());
        assert_eq!(app.holder(at(3_500)).unwrap(), Some(Holder::OtherRunner));
    }

    #[test]
    fn a_released_hold_is_free_at_once_and_only_its_holder_releases_it() {
        let app = Database::open_in_memory().unwrap();
        let agent = app.other_runner();
        assert!(app.hold(at(0), at(10_000)).unwrap());
        agent.release_hold().unwrap();
        assert_eq!(agent.holder(at(1)).unwrap(), Some(Holder::OtherRunner));
        app.release_hold().unwrap();
        assert_eq!(agent.holder(at(1)).unwrap(), None);
        assert!(agent.hold(at(1), at(2)).unwrap());

        // A new window clears any hold its earlier session left.
        app.clear_hold().unwrap();
        assert_eq!(agent.holder(at(1)).unwrap(), None);
    }

    #[test]
    fn an_inconsistent_row_fails_to_load_instead_of_guessing() {
        let (db, owner) = database_with_profile();
        JobRepository::save(&db, &job(owner)).unwrap();
        db.conn()
            .execute("UPDATE job SET state = 'failed'", [])
            .unwrap();
        assert!(JobRepository::list(&db, owner).is_err());
    }

    #[test]
    fn an_unknown_kind_fails_to_load() {
        let (db, owner) = database_with_profile();
        JobRepository::save(&db, &job(owner)).unwrap();
        db.conn()
            .execute("UPDATE job SET kind = 'teleport'", [])
            .unwrap();
        assert!(JobRepository::list(&db, owner).is_err());
    }
}
