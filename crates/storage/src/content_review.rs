//! The AI reviews of what was made (#789, #790): every kind's in one
//! table, and the reviews that wait for their work to end.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    ContentReview, ContentReviewRepository, DueReview, Finding, FindingKind, FindingWeight,
    HeardAt, JobId, RepositoryError, ReviewHeld, ReviewKind, ReviewedThing, VideoProjectId,
};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

/// A finding as kept.
#[derive(Serialize, Deserialize)]
struct StoredFinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    place: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    weight: String,
    what: String,
    why: String,
    mend: String,
    #[serde(default)]
    dismissed: bool,
    /// What was heard there, for a narration's (#795).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heard: Option<StoredHeard>,
}

/// Where in the audio, in microseconds, and the words heard.
#[derive(Serialize, Deserialize)]
struct StoredHeard {
    from: u64,
    to: u64,
    words: String,
}

fn to_json(findings: &[Finding]) -> Result<String, RepositoryError> {
    let stored: Vec<StoredFinding> = findings
        .iter()
        .map(|finding| StoredFinding {
            place: finding.place,
            kind: finding.kind.map(|kind| kind.code().to_owned()),
            weight: finding.weight.code().to_owned(),
            what: finding.what.clone(),
            why: finding.why.clone(),
            mend: finding.mend.clone(),
            dismissed: finding.dismissed,
            heard: finding.heard.as_ref().map(|heard| StoredHeard {
                from: heard.from.as_micros() as u64,
                to: heard.to.as_micros() as u64,
                words: heard.words.clone(),
            }),
        })
        .collect();
    serde_json::to_string(&stored).map_err(boxed)
}

/// The findings as kept. A kind or a weight of a newer Bardo reads as the
/// reviewer's own slips do: without a kind, and as minor.
fn from_json(findings: &str) -> Result<Vec<Finding>, RepositoryError> {
    let stored: Vec<StoredFinding> = serde_json::from_str(findings).map_err(boxed)?;
    Ok(stored
        .into_iter()
        .map(|finding| Finding {
            place: finding.place,
            kind: finding.kind.as_deref().and_then(FindingKind::from_code),
            weight: FindingWeight::from_code(&finding.weight).unwrap_or(FindingWeight::Minor),
            what: finding.what,
            why: finding.why,
            mend: finding.mend,
            dismissed: finding.dismissed,
            heard: finding.heard.map(|heard| HeardAt {
                from: Duration::from_micros(heard.from),
                to: Duration::from_micros(heard.to),
                words: heard.words,
            }),
        })
        .collect())
}

/// A review's columns after its video's.
struct ReviewRow {
    kind: String,
    thing: String,
    subject: String,
    findings: String,
    reviewed_at: i64,
    model: String,
    job: Option<String>,
}

const COLUMNS: &str = "kind, thing, subject, findings, reviewed_at, model, job_id";

impl ReviewRow {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            kind: row.get(0)?,
            thing: row.get(1)?,
            subject: row.get(2)?,
            findings: row.get(3)?,
            reviewed_at: row.get(4)?,
            model: row.get(5)?,
            job: row.get(6)?,
        })
    }

    /// `None` for a kind of review this Bardo does not know.
    fn into_review(
        self,
        project: VideoProjectId,
    ) -> Result<Option<ContentReview>, RepositoryError> {
        let Some(kind) = ReviewKind::from_code(&self.kind) else {
            return Ok(None);
        };
        Ok(Some(ContentReview {
            thing: ReviewedThing {
                project,
                kind,
                name: self.thing,
            },
            subject: self.subject,
            findings: from_json(&self.findings)?,
            reviewed_at: from_unix_millis(self.reviewed_at),
            model: self.model,
            job: self
                .job
                .map(|job| Uuid::parse_str(&job).map(JobId::from))
                .transpose()
                .map_err(boxed)?,
        }))
    }
}

const OF_THING: &str = "video_project_id = ?1 AND kind = ?2 AND thing = ?3";

impl ContentReviewRepository for Database {
    fn reviews(&self, project: VideoProjectId) -> Result<Vec<ContentReview>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(&format!(
                "SELECT {COLUMNS} FROM content_review WHERE video_project_id = ?1
                 ORDER BY kind, thing"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([project.to_string()], ReviewRow::read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .filter_map(|row| row.into_review(project).transpose())
            .collect()
    }

    fn review(&self, thing: &ReviewedThing) -> Result<Option<ContentReview>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM content_review WHERE {OF_THING}"),
                params![thing.project.to_string(), thing.kind.code(), thing.name],
                ReviewRow::read,
            )
            .optional()
            .map_err(boxed)?;
        match row {
            Some(row) => row.into_review(thing.project),
            None => Ok(None),
        }
    }

    fn save_reviews(&self, reviews: &[ContentReview]) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        for review in reviews {
            tx.execute(
                "INSERT OR REPLACE INTO content_review
                    (video_project_id, kind, thing, subject, findings, reviewed_at, model, job_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    review.thing.project.to_string(),
                    review.thing.kind.code(),
                    review.thing.name,
                    review.subject,
                    to_json(&review.findings)?,
                    to_unix_millis(review.reviewed_at),
                    review.model,
                    review.job.map(|job| job.to_string()),
                ],
            )
            .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn drop_review(&self, thing: &ReviewedThing) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                &format!("DELETE FROM content_review WHERE {OF_THING}"),
                params![thing.project.to_string(), thing.kind.code(), thing.name],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn move_review(&self, from: &ReviewedThing, to: &str) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                &format!("UPDATE OR REPLACE content_review SET thing = ?4 WHERE {OF_THING}"),
                params![from.project.to_string(), from.kind.code(), from.name, to],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn dismiss_finding(
        &self,
        thing: &ReviewedThing,
        reviewed_at: SystemTime,
        index: usize,
        dismissed: bool,
    ) -> Result<bool, RepositoryError> {
        let mut conn = self.conn();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(boxed)?;
        let (project, kind) = (thing.project.to_string(), thing.kind.code());
        let at = to_unix_millis(reviewed_at);
        let kept: Option<String> = tx
            .query_row(
                &format!(
                    "SELECT findings FROM content_review WHERE {OF_THING} AND reviewed_at = ?4"
                ),
                params![project, kind, thing.name, at],
                |row| row.get(0),
            )
            .optional()
            .map_err(boxed)?;
        let Some(kept) = kept else {
            return Ok(false);
        };
        let mut findings: Vec<StoredFinding> = serde_json::from_str(&kept).map_err(boxed)?;
        let Some(finding) = findings.get_mut(index) else {
            return Ok(false);
        };
        finding.dismissed = dismissed;
        tx.execute(
            &format!("UPDATE content_review SET findings = ?4 WHERE {OF_THING}"),
            params![
                project,
                kind,
                thing.name,
                serde_json::to_string(&findings).map_err(boxed)?
            ],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(true)
    }

    fn due_reviews(&self) -> Result<Vec<DueReview>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(
                "SELECT after_job, kind, video_project_id, confirmed, held
                 FROM content_review_due ORDER BY after_job, kind",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, bool>(3)?,
                            row.get::<_, Option<String>>(4)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .filter_map(|(after, kind, project, confirmed, held)| {
                // A review of a newer Bardo waits for it.
                let kind = ReviewKind::from_code(&kind)?;
                Some(
                    Uuid::parse_str(&after)
                        .and_then(|after| Ok((after, Uuid::parse_str(&project)?)))
                        .map(|(after, project)| DueReview {
                            after: JobId::from(after),
                            kind,
                            project: VideoProjectId::from(project),
                            confirmed,
                            // A reason this Bardo does not know still held
                            // it: it must not start by itself.
                            held: held.map(|held| {
                                ReviewHeld::from_code(&held).unwrap_or(ReviewHeld::Budget)
                            }),
                        })
                        .map_err(boxed),
                )
            })
            .collect()
    }

    fn save_due_review(&self, due: &DueReview) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO content_review_due
                    (after_job, kind, video_project_id, confirmed, held)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    due.after.to_string(),
                    due.kind.code(),
                    due.project.to_string(),
                    due.confirmed,
                    due.held.map(ReviewHeld::code),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn drop_due_review(&self, after: JobId, kind: ReviewKind) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "DELETE FROM content_review_due WHERE after_job = ?1 AND kind = ?2",
                params![after.to_string(), kind.code()],
            )
            .map_err(boxed)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bardo_domain::CheckedScript;

    use super::*;
    fn started_video() -> (Database, VideoProjectId) {
        let (db, video) = crate::dossier::tests::setup();
        (db, video.id)
    }

    fn finding(place: Option<usize>, what: &str) -> Finding {
        Finding {
            place,
            kind: Some(FindingKind::Drags),
            weight: FindingWeight::Serious,
            what: what.to_owned(),
            why: "Viewers leave.".to_owned(),
            mend: "Cut it.".to_owned(),
            dismissed: false,
            heard: None,
        }
    }

    fn review(project: VideoProjectId, of: CheckedScript, subject: &str) -> ContentReview {
        ContentReview {
            thing: ReviewedThing::script(project, of),
            subject: subject.to_owned(),
            findings: vec![
                Finding {
                    kind: None,
                    weight: FindingWeight::Minor,
                    ..finding(None, "It never says why.")
                },
                finding(Some(2), "Too long."),
            ],
            reviewed_at: SystemTime::UNIX_EPOCH + Duration::from_millis(1_800_000_000_123),
            model: "gpt-6.3-astra".to_owned(),
            job: Some(JobId::new()),
        }
    }

    #[test]
    fn a_review_is_kept_whole_replaced_whole_and_moved() {
        let (db, project) = started_video();
        let first = review(project, CheckedScript::Current, "One.");
        db.save_review(&first).unwrap();
        assert_eq!(db.review(&first.thing).unwrap(), Some(first.clone()));
        let again = ContentReview {
            findings: Vec::new(),
            job: None,
            ..review(project, CheckedScript::Current, "Two.")
        };
        db.save_review(&again).unwrap();
        assert_eq!(db.reviews(project).unwrap(), std::slice::from_ref(&again));

        // The new script's takes the current one's place.
        let new = review(project, CheckedScript::Pending, "Three.");
        db.save_review(&new).unwrap();
        assert_eq!(db.reviews(project).unwrap().len(), 2);
        db.move_review(&new.thing, CheckedScript::Current.code())
            .unwrap();
        assert_eq!(db.review(&new.thing).unwrap(), None);
        assert_eq!(db.review(&first.thing).unwrap().unwrap().subject, "Three.");
        db.drop_review(&first.thing).unwrap();
        assert!(db.reviews(project).unwrap().is_empty());
    }

    #[test]
    fn what_one_answer_says_of_several_things_is_saved_whole_or_not_at_all() {
        let (db, project) = started_video();
        let entry = |project| ContentReview {
            thing: ReviewedThing::entry(project, bardo_domain::DossierEntryId::new()),
            findings: vec![Finding {
                kind: Some(FindingKind::NotInNotes),
                ..finding(None, "No note says so.")
            }],
            ..review(project, CheckedScript::Current, "{}")
        };
        let both = [entry(project), entry(project)];
        db.save_reviews(&both).unwrap();
        let mut kept = db.reviews(project).unwrap();
        kept.sort_by_key(|review| review.thing != both[0].thing);
        assert_eq!(kept, both);
        // The second is of a video that is gone.
        let more = [entry(project), entry(VideoProjectId::new())];
        assert!(db.save_reviews(&more).is_err());
        assert_eq!(db.reviews(project).unwrap().len(), 2);
    }

    #[test]
    fn a_narrations_finding_keeps_when_and_what_was_heard() {
        let (db, project) = started_video();
        let heard = Finding {
            kind: Some(FindingKind::SaidOtherwise),
            heard: Some(HeardAt {
                from: Duration::from_micros(3_600_250),
                to: Duration::from_millis(3_870),
                words: "silver".to_owned(),
            }),
            ..finding(Some(1), "golden")
        };
        let saved = ContentReview {
            thing: ReviewedThing::narration(project),
            findings: vec![heard, finding(None, "It drags.")],
            ..review(project, CheckedScript::Current, "1 2 3\nOne.")
        };
        db.save_review(&saved).unwrap();
        db.dismiss_finding(&saved.thing, saved.reviewed_at, 0, true)
            .unwrap();
        db.dismiss_finding(&saved.thing, saved.reviewed_at, 0, false)
            .unwrap();
        assert_eq!(db.review(&saved.thing).unwrap(), Some(saved));
    }

    #[test]
    fn a_finding_is_put_aside_and_back_in_the_review_the_user_saw_only() {
        let (db, project) = started_video();
        let saved = review(project, CheckedScript::Current, "One.");
        db.save_review(&saved).unwrap();
        let aside = |at, index, on| db.dismiss_finding(&saved.thing, at, index, on).unwrap();
        assert!(aside(saved.reviewed_at, 1, true));
        let kept = db.review(&saved.thing).unwrap().unwrap();
        assert_eq!(
            kept.findings
                .iter()
                .map(|f| f.dismissed)
                .collect::<Vec<_>>(),
            [false, true]
        );
        assert!(aside(saved.reviewed_at, 1, false));
        assert_eq!(db.review(&saved.thing).unwrap(), Some(saved.clone()));
        assert!(!aside(saved.reviewed_at, 9, true));
        assert!(!aside(saved.reviewed_at + Duration::from_secs(1), 0, true));
        assert_eq!(db.review(&saved.thing).unwrap(), Some(saved.clone()));
    }

    #[test]
    fn a_kind_of_review_of_a_newer_bardo_is_passed_over() {
        let (db, project) = started_video();
        let saved = review(project, CheckedScript::Current, "One.");
        db.save_review(&saved).unwrap();
        db.conn()
            .execute(
                "INSERT INTO content_review
                 SELECT video_project_id, 'hologram', thing, subject, findings, reviewed_at,
                        model, job_id FROM content_review",
                [],
            )
            .unwrap();
        assert_eq!(db.reviews(project).unwrap(), [saved]);
    }

    #[test]
    fn a_due_review_waits_is_held_with_its_reason_and_goes() {
        let (db, project) = started_video();
        assert!(db.due_reviews().unwrap().is_empty());
        let mut due = DueReview {
            after: JobId::new(),
            kind: ReviewKind::Script,
            project,
            confirmed: true,
            held: None,
        };
        db.save_due_review(&due).unwrap();
        assert_eq!(db.due_reviews().unwrap(), std::slice::from_ref(&due));
        due.held = Some(ReviewHeld::Cap);
        db.save_due_review(&due).unwrap();
        assert_eq!(db.due_reviews().unwrap(), std::slice::from_ref(&due));
        db.conn()
            .execute("UPDATE content_review_due SET held = 'eclipse'", [])
            .unwrap();
        assert!(db.due_reviews().unwrap()[0].held.is_some());
        db.drop_due_review(due.after, due.kind).unwrap();
        assert!(db.due_reviews().unwrap().is_empty());
    }
}
