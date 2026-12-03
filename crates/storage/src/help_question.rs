//! Ask Bardo's saved questions (#421): one row per question, grouped in
//! conversations by their id; the profile keeps its most recently asked
//! conversations.

use bardo_domain::{
    CostRecordId, HelpConversationId, HelpConversationSummary, HelpQuestionId, HelpRepository,
    JobId, KEPT_HELP_CONVERSATIONS, Money, ProfileId, RepositoryError, SavedHelpQuestion,
    UiLanguage,
};
use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const COLUMNS: &str = "id, profile_id, conversation_id, question, asked_from, language, answer,
                       model, version, costs, billed_micros, job_id, asked_at";

type RawRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
    String,
    String,
    String,
    Option<i64>,
    Option<String>,
    i64,
);

fn raw(row: &Row<'_>) -> rusqlite::Result<RawRow> {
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
        row.get(12)?,
    ))
}

fn uuid(text: &str) -> Result<Uuid, RepositoryError> {
    Uuid::parse_str(text).map_err(boxed)
}

fn question(row: RawRow) -> Result<SavedHelpQuestion, RepositoryError> {
    let (
        id,
        owner,
        conversation,
        question,
        asked_from,
        language,
        answer,
        model,
        version,
        costs,
        billed,
        job,
        asked_at,
    ) = row;
    Ok(SavedHelpQuestion {
        id: HelpQuestionId::from(uuid(&id)?),
        owner: ProfileId::from(uuid(&owner)?),
        conversation: HelpConversationId::from(uuid(&conversation)?),
        question,
        asked_from,
        language: language.parse::<UiLanguage>().map_err(boxed)?,
        answer,
        model,
        version,
        costs: costs
            .split(',')
            .filter(|id| !id.is_empty())
            .map(|id| uuid(id).map(CostRecordId::from))
            .collect::<Result<_, _>>()?,
        billed: billed
            .map(|micros| u64::try_from(micros).map(Money::from_micros))
            .transpose()
            .map_err(boxed)?,
        job: job.as_deref().map(uuid).transpose()?.map(JobId::from),
        asked_at: from_unix_millis(asked_at),
    })
}

impl HelpRepository for Database {
    fn save_help_question(&self, saved: &SavedHelpQuestion) -> Result<(), RepositoryError> {
        let costs = saved
            .costs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let billed = saved
            .billed
            .map(|money| i64::try_from(money.micros()))
            .transpose()
            .map_err(boxed)?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        {
            tx.execute(
                &format!(
                    "INSERT INTO help_question ({COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT DO NOTHING"
                ),
                params![
                    saved.id.to_string(),
                    saved.owner.to_string(),
                    saved.conversation.to_string(),
                    saved.question,
                    saved.asked_from,
                    saved.language.tag(),
                    saved.answer,
                    saved.model,
                    saved.version,
                    costs,
                    billed,
                    saved.job.map(|job| job.to_string()),
                    to_unix_millis(saved.asked_at),
                ],
            )
            .map_err(boxed)?;
            // Only the most recently asked conversations stay, and what
            // the ended jobs of those that go keep of them goes too.
            let older = "profile_id = ?1
                   AND conversation_id NOT IN (
                       SELECT conversation_id FROM help_question
                       WHERE profile_id = ?1
                       GROUP BY conversation_id
                       ORDER BY MAX(asked_at) DESC, MAX(rowid) DESC
                       LIMIT ?2)";
            let kept = params![saved.owner.to_string(), KEPT_HELP_CONVERSATIONS as i64];
            tx.execute(
                &format!(
                    "UPDATE job SET payload = '{{}}', checkpoint = NULL
                     WHERE kind = 'help_question' AND state NOT IN ('queued', 'running')
                       AND CASE WHEN json_valid(payload)
                           THEN json_extract(payload, '$.conversation') END IN (
                           SELECT conversation_id FROM help_question WHERE {older})"
                ),
                kept,
            )
            .map_err(boxed)?;
            tx.execute(&format!("DELETE FROM help_question WHERE {older}"), kept)
                .map_err(boxed)?;
        }
        tx.commit().map_err(boxed)
    }

    fn help_conversations(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<HelpConversationSummary>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(
                "SELECT conversation_id, COUNT(*), MAX(asked_at),
                        (SELECT first.question FROM help_question first
                         WHERE first.conversation_id = q.conversation_id
                         ORDER BY first.asked_at, first.rowid LIMIT 1),
                        (SELECT first.language FROM help_question first
                         WHERE first.conversation_id = q.conversation_id
                         ORDER BY first.asked_at, first.rowid LIMIT 1)
                 FROM help_question q
                 WHERE profile_id = ?1
                 GROUP BY conversation_id
                 ORDER BY MAX(asked_at) DESC, MAX(rowid) DESC",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([owner.to_string()], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter()
            .map(|(id, count, last, question, language)| {
                Ok(HelpConversationSummary {
                    id: HelpConversationId::from(uuid(&id)?),
                    question,
                    language: language.parse::<UiLanguage>().map_err(boxed)?,
                    questions: usize::try_from(count).map_err(boxed)?,
                    last_asked: from_unix_millis(last),
                })
            })
            .collect()
    }

    fn help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Vec<SavedHelpQuestion>, RepositoryError> {
        let rows = self
            .conn()
            .prepare(&format!(
                "SELECT {COLUMNS} FROM help_question
                 WHERE conversation_id = ?1
                 ORDER BY asked_at, rowid"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([conversation.to_string()], raw)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)?;
        rows.into_iter().map(question).collect()
    }

    fn help_question_of_job(
        &self,
        job: JobId,
    ) -> Result<Option<SavedHelpQuestion>, RepositoryError> {
        let row = self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM help_question WHERE job_id = ?1"),
                [job.to_string()],
                raw,
            )
            .optional()
            .map_err(boxed)?;
        row.map(question).transpose()
    }

    fn delete_help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "DELETE FROM help_question WHERE conversation_id = ?1",
            [conversation.to_string()],
        )
        .map_err(boxed)?;
        // What its ended help jobs keep of it: the question, the earlier
        // turns, the excerpts and the replies. Jobs at work keep theirs.
        tx.execute(
            "UPDATE job SET payload = '{}', checkpoint = NULL
             WHERE kind = 'help_question' AND state NOT IN ('queued', 'running')
               AND CASE WHEN json_valid(payload)
                   THEN json_extract(payload, '$.conversation') END = ?1",
            [conversation.to_string()],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }

    fn clear_help_questions(&self, owner: ProfileId) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "DELETE FROM help_question WHERE profile_id = ?1",
            [owner.to_string()],
        )
        .map_err(boxed)?;
        tx.execute(
            "UPDATE job SET payload = '{}', checkpoint = NULL
             WHERE kind = 'help_question' AND profile_id = ?1
               AND state NOT IN ('queued', 'running')",
            [owner.to_string()],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{Job, JobKind, JobRepository, ProfileRepository, UserProfile};

    use super::*;

    fn setup() -> (Database, ProfileId) {
        let db = Database::open_in_memory().unwrap();
        let profile = UserProfile::new(UiLanguage::EnUs);
        ProfileRepository::save(&db, &profile).unwrap();
        (db, profile.id)
    }

    fn asked(
        owner: ProfileId,
        conversation: HelpConversationId,
        text: &str,
        at: u64,
    ) -> SavedHelpQuestion {
        SavedHelpQuestion {
            id: HelpQuestionId::new(),
            owner,
            conversation,
            question: text.to_owned(),
            asked_from: Some("products".into()),
            language: UiLanguage::PtBr,
            answer: r#"{"kind":"answer"}"#.into(),
            model: "claude-haiku-5-5".into(),
            version: "0.6.0".into(),
            costs: vec![CostRecordId::new(), CostRecordId::new()],
            billed: Some(Money::from_micros(2_345)),
            job: Some(JobId::new()),
            asked_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 + at),
        }
    }

    #[test]
    fn a_question_reads_back_whole_and_saving_it_again_changes_nothing() {
        let (db, owner) = setup();
        let conversation = HelpConversationId::new();
        let first = asked(owner, conversation, "Como crio um produto?", 1);
        db.save_help_question(&first).unwrap();
        db.save_help_question(&first).unwrap();
        let mut none = asked(owner, conversation, "E depois?", 2);
        none.asked_from = None;
        none.billed = None;
        none.costs.clear();
        none.job = None;
        db.save_help_question(&none).unwrap();

        assert_eq!(
            db.help_conversation(conversation).unwrap(),
            vec![first.clone(), none]
        );
        assert_eq!(
            db.help_question_of_job(first.job.unwrap()).unwrap(),
            Some(first)
        );
        assert_eq!(db.help_question_of_job(JobId::new()).unwrap(), None);
    }

    #[test]
    fn conversations_list_the_most_recently_asked_first_with_their_first_question() {
        let (db, owner) = setup();
        let older = HelpConversationId::new();
        let newer = HelpConversationId::new();
        db.save_help_question(&asked(owner, older, "first", 1))
            .unwrap();
        db.save_help_question(&asked(owner, newer, "second", 2))
            .unwrap();
        db.save_help_question(&asked(owner, older, "follow-up", 3))
            .unwrap();

        let list = db.help_conversations(owner).unwrap();
        assert_eq!(
            list.iter().map(|c| c.id).collect::<Vec<_>>(),
            [older, newer]
        );
        assert_eq!(list[0].question, "first");
        assert_eq!(list[0].questions, 2);
        assert_eq!(list[0].language, UiLanguage::PtBr);
        assert_eq!(list[1].questions, 1);
    }

    #[test]
    fn the_fifty_first_conversation_removes_the_oldest() {
        let (db, owner) = setup();
        let ids: Vec<HelpConversationId> = (0..=KEPT_HELP_CONVERSATIONS)
            .map(|_| HelpConversationId::new())
            .collect();
        for (at, id) in ids.iter().enumerate() {
            db.save_help_question(&asked(owner, *id, "q", at as u64))
                .unwrap();
        }
        let list = db.help_conversations(owner).unwrap();
        assert_eq!(list.len(), KEPT_HELP_CONVERSATIONS);
        assert!(!list.iter().any(|c| c.id == ids[0]));
        assert!(db.help_conversation(ids[0]).unwrap().is_empty());
        assert!(list.iter().any(|c| c.id == ids[KEPT_HELP_CONVERSATIONS]));
    }

    #[test]
    fn delete_removes_one_conversation_and_clear_all_of_them() {
        let (db, owner) = setup();
        let one = HelpConversationId::new();
        let two = HelpConversationId::new();
        db.save_help_question(&asked(owner, one, "a", 1)).unwrap();
        db.save_help_question(&asked(owner, two, "b", 2)).unwrap();

        db.delete_help_conversation(one).unwrap();
        assert!(db.help_conversation(one).unwrap().is_empty());
        assert_eq!(db.help_conversations(owner).unwrap().len(), 1);

        db.clear_help_questions(owner).unwrap();
        assert!(db.help_conversations(owner).unwrap().is_empty());
    }

    /// A help job of `conversation` in `state`, saved.
    fn help_job(db: &Database, owner: ProfileId, conversation: HelpConversationId) -> Job {
        let payload = format!(
            r#"{{"conversation":"{conversation}","question":"q","model":"quick","sent":{{"question":"Como crio um produto?"}}}}"#
        );
        let job = Job::new(owner, JobKind::HelpQuestion, payload);
        JobRepository::save(db, &job).unwrap();
        job
    }

    fn payload_of(db: &Database, owner: ProfileId, job: JobId) -> String {
        JobRepository::list(db, owner)
            .unwrap()
            .into_iter()
            .find(|listed| listed.id() == job)
            .unwrap()
            .payload()
            .to_owned()
    }

    #[test]
    fn deleting_a_conversation_empties_what_its_ended_jobs_keep() {
        let (db, owner) = setup();
        let one = HelpConversationId::new();
        let two = HelpConversationId::new();
        let mut ended = help_job(&db, owner, one);
        ended.start(SystemTime::now()).unwrap();
        ended.complete().unwrap();
        JobRepository::save(&db, &ended).unwrap();
        let at_work = help_job(&db, owner, one);
        let other = help_job(&db, owner, two);

        db.delete_help_conversation(one).unwrap();
        assert_eq!(payload_of(&db, owner, ended.id()), "{}");
        assert!(payload_of(&db, owner, at_work.id()).contains("Como crio"));
        assert!(payload_of(&db, owner, other.id()).contains("Como crio"));

        // Clear empties every ended help job's.
        let mut cancelled = other.clone();
        cancelled.cancel().unwrap();
        JobRepository::save(&db, &cancelled).unwrap();
        db.clear_help_questions(owner).unwrap();
        assert_eq!(payload_of(&db, owner, other.id()), "{}");
        assert!(payload_of(&db, owner, at_work.id()).contains("Como crio"));
    }

    #[test]
    fn a_conversation_that_goes_for_a_newer_one_empties_what_its_jobs_keep() {
        let (db, owner) = setup();
        let oldest = HelpConversationId::new();
        let mut job = help_job(&db, owner, oldest);
        job.cancel().unwrap();
        JobRepository::save(&db, &job).unwrap();
        db.save_help_question(&asked(owner, oldest, "q", 0))
            .unwrap();
        for at in 1..=KEPT_HELP_CONVERSATIONS {
            db.save_help_question(&asked(owner, HelpConversationId::new(), "q", at as u64))
                .unwrap();
        }
        assert!(db.help_conversation(oldest).unwrap().is_empty());
        assert_eq!(payload_of(&db, owner, job.id()), "{}");
    }
}
