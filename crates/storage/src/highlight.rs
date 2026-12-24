//! Highlights (#707): the `highlight` table.

use std::collections::HashMap;

use bardo_domain::{
    Confidence, FoundIn, Highlight, HighlightId, HighlightKind, HighlightOrigin, HighlightRanking,
    HighlightRepository, HighlightState, JobId, ProfileId, Reason, RepositoryError, Score,
    SourceRange, SourceVideoId,
};
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use uuid::Uuid;

use crate::source_video::{duration, millis};
use crate::{Database, boxed, from_unix_millis, to_unix_millis};

const SELECT: &str = "SELECT id, source_id, start_ms, end_ms, title, opening, \
     strongest_start_ms, strongest_end_ms, strong, kind, reason, origin, state, edited, \
     stands_alone_score, stands_alone_confidence, hook_score, hook_confidence, payoff_score, \
     payoff_confidence, fit_score, fit_confidence, ranked_by, ranked_at, found_by, found_in, \
     created_at, updated_at FROM highlight";

fn stretch(start: i64, end: i64) -> SourceRange {
    SourceRange {
        start: duration(start),
        end: duration(end),
    }
}

/// A column of text read by `parse`; what a newer Bardo wrote and this one
/// does not know is an error, never a guess.
fn coded<T>(
    row: &Row<'_>,
    column: &'static str,
    parse: impl Fn(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let code: String = row.get(column)?;
    parse(&code).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("unknown {column} of a highlight: {code}").into(),
        )
    })
}

/// The stretches of a column of `[[start_ms, end_ms], …]`.
fn ranges(column: &str) -> rusqlite::Result<Vec<SourceRange>> {
    let rows: Vec<(i64, i64)> = serde_json::from_str(column).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, error.into())
    })?;
    Ok(rows
        .into_iter()
        .map(|(start, end)| stretch(start, end))
        .collect())
}

fn uuid<T: From<Uuid>>(text: &str) -> Option<T> {
    Uuid::parse_str(text).ok().map(T::from)
}

fn reason(row: &Row<'_>, score: &str, confidence: &str) -> rusqlite::Result<Option<Reason>> {
    let score: Option<u8> = row.get(score)?;
    let confidence: Option<f64> = row.get(confidence)?;
    Ok(score.map(|score| Reason {
        score: Score::new(score),
        confidence: Confidence::new(confidence.unwrap_or_default()),
    }))
}

fn ranking(row: &Row<'_>) -> rusqlite::Result<Option<HighlightRanking>> {
    let (Some(stands_alone), Some(hook), Some(payoff)) = (
        reason(row, "stands_alone_score", "stands_alone_confidence")?,
        reason(row, "hook_score", "hook_confidence")?,
        reason(row, "payoff_score", "payoff_confidence")?,
    ) else {
        return Ok(None);
    };
    Ok(Some(HighlightRanking {
        stands_alone,
        hook,
        payoff,
        fit: reason(row, "fit_score", "fit_confidence")?,
        model: row
            .get::<_, Option<String>>("ranked_by")?
            .unwrap_or_default(),
        ranked_at: from_unix_millis(row.get::<_, Option<i64>>("ranked_at")?.unwrap_or_default()),
    }))
}

fn read(row: &Row<'_>) -> rusqlite::Result<Highlight> {
    Ok(Highlight {
        id: coded(row, "id", uuid)?,
        source: coded(row, "source_id", uuid)?,
        stretch: stretch(row.get("start_ms")?, row.get("end_ms")?),
        title: row.get("title")?,
        opening: row.get("opening")?,
        strongest: match (row.get("strongest_start_ms")?, row.get("strongest_end_ms")?) {
            (Some(start), Some(end)) => Some(stretch(start, end)),
            _ => None,
        },
        strong: ranges(&row.get::<_, String>("strong")?)?,
        kind: match row.get::<_, Option<String>>("kind")? {
            Some(_) => Some(coded(row, "kind", HighlightKind::from_code)?),
            None => None,
        },
        reason: row.get("reason")?,
        origin: coded(row, "origin", HighlightOrigin::from_code)?,
        state: coded(row, "state", HighlightState::from_code)?,
        edited: row.get("edited")?,
        ranking: ranking(row)?,
        found_by: match row.get::<_, Option<String>>("found_by")? {
            Some(_) => Some(coded(row, "found_by", uuid::<JobId>)?),
            None => None,
        },
        found_in: coded(row, "found_in", FoundIn::from_code)?,
        created_at: from_unix_millis(row.get("created_at")?),
        updated_at: from_unix_millis(row.get("updated_at")?),
    })
}

/// Inserts `highlight` whole, or updates what the user may change of it.
fn save(conn: &Connection, highlight: &Highlight) -> rusqlite::Result<()> {
    let ranking = highlight.ranking.as_ref();
    let score = |reason: Option<Reason>| reason.map(|reason| reason.score.value());
    let confidence = |reason: Option<Reason>| reason.map(|reason| reason.confidence.value());
    let stands_alone = ranking.map(|ranking| ranking.stands_alone);
    let hook = ranking.map(|ranking| ranking.hook);
    let payoff = ranking.map(|ranking| ranking.payoff);
    let fit = ranking.and_then(|ranking| ranking.fit);
    conn.execute(
        "INSERT INTO highlight (id, source_id, start_ms, end_ms, title, opening,
             strongest_start_ms, strongest_end_ms, strong, kind, reason, origin, state, edited,
             stands_alone_score, stands_alone_confidence, hook_score, hook_confidence,
             payoff_score, payoff_confidence, fit_score, fit_confidence, ranked_by, ranked_at,
             found_by, found_in, created_at, updated_at)
         VALUES (:id, :source, :start, :end, :title, :opening, :strongest_start,
             :strongest_end, :strong, :kind, :reason, :origin, :state, :edited, :stands_alone,
             :stands_alone_confidence, :hook, :hook_confidence, :payoff, :payoff_confidence,
             :fit, :fit_confidence, :ranked_by, :ranked_at, :found_by, :found_in,
             :created_at, :updated_at)
         ON CONFLICT (id) DO UPDATE SET
             start_ms = excluded.start_ms,
             end_ms = excluded.end_ms,
             title = excluded.title,
             opening = excluded.opening,
             state = excluded.state,
             edited = excluded.edited,
             updated_at = excluded.updated_at",
        named_params! {
            ":id": highlight.id.to_string(),
            ":source": highlight.source.to_string(),
            ":start": millis(highlight.stretch.start),
            ":end": millis(highlight.stretch.end),
            ":title": highlight.title,
            ":opening": highlight.opening,
            ":strongest_start": highlight.strongest.map(|said| millis(said.start)),
            ":strongest_end": highlight.strongest.map(|said| millis(said.end)),
            ":strong": serde_json::Value::from_iter(highlight.strong.iter().map(|said| {
                serde_json::json!([millis(said.start), millis(said.end)])
            }))
            .to_string(),
            ":kind": highlight.kind.map(HighlightKind::code),
            ":reason": highlight.reason,
            ":origin": highlight.origin.code(),
            ":state": highlight.state.code(),
            ":edited": highlight.edited,
            ":stands_alone": score(stands_alone),
            ":stands_alone_confidence": confidence(stands_alone),
            ":hook": score(hook),
            ":hook_confidence": confidence(hook),
            ":payoff": score(payoff),
            ":payoff_confidence": confidence(payoff),
            ":fit": score(fit),
            ":fit_confidence": confidence(fit),
            ":ranked_by": ranking.map(|ranking| ranking.model.as_str()),
            ":ranked_at": ranking.map(|ranking| to_unix_millis(ranking.ranked_at)),
            ":found_by": highlight.found_by.map(|job| job.to_string()),
            ":found_in": highlight.found_in.code(),
            ":created_at": to_unix_millis(highlight.created_at),
            ":updated_at": to_unix_millis(highlight.updated_at),
        },
    )?;
    Ok(())
}

impl HighlightRepository for Database {
    fn highlights(&self, source: SourceVideoId) -> Result<Vec<Highlight>, RepositoryError> {
        self.conn()
            .prepare(&format!(
                "{SELECT} WHERE source_id = ?1 ORDER BY start_ms, id"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([source.to_string()], read)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(boxed)
    }

    fn highlight(&self, id: HighlightId) -> Result<Option<Highlight>, RepositoryError> {
        self.conn()
            .query_row(&format!("{SELECT} WHERE id = ?1"), [id.to_string()], read)
            .optional()
            .map_err(boxed)
    }

    fn suggested_highlights(
        &self,
        owner: ProfileId,
    ) -> Result<HashMap<SourceVideoId, usize>, RepositoryError> {
        self.conn()
            .prepare(
                "SELECT h.source_id, COUNT(*) AS suggested FROM highlight h
                 JOIN source_video s ON s.id = h.source_id
                 WHERE s.profile_id = ?1 AND h.state = ?2
                 GROUP BY h.source_id",
            )
            .and_then(|mut statement| {
                statement
                    .query_map(
                        [&owner.to_string(), HighlightState::Suggested.code()],
                        |row| {
                            Ok((
                                coded(row, "source_id", uuid)?,
                                usize::try_from(row.get::<_, i64>("suggested")?).unwrap_or(0),
                            ))
                        },
                    )?
                    .collect::<rusqlite::Result<HashMap<_, _>>>()
            })
            .map_err(boxed)
    }

    fn save_highlight(&self, highlight: &Highlight) -> Result<(), RepositoryError> {
        save(&self.conn(), highlight).map_err(boxed)
    }

    fn replace_suggestions(
        &self,
        source: SourceVideoId,
        fingerprint: &str,
        found_in: FoundIn,
        found: &[Highlight],
    ) -> Result<bool, RepositoryError> {
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        let id = source.to_string();
        let there: bool = transaction
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM source_video WHERE id = ?1 AND fingerprint = ?2)",
                [&id, fingerprint],
                |row| row.get(0),
            )
            .map_err(boxed)?;
        if !there {
            return Ok(false);
        }
        transaction
            .execute(
                "DELETE FROM highlight
                 WHERE source_id = ?1 AND state = ?2 AND edited = 0 AND found_in = ?3",
                [&id, HighlightState::Suggested.code(), found_in.code()],
            )
            .map_err(boxed)?;
        for highlight in found {
            save(&transaction, highlight).map_err(boxed)?;
        }
        transaction.commit().map_err(boxed)?;
        Ok(true)
    }

    fn save_highlight_rankings(
        &self,
        rankings: &[(HighlightId, HighlightRanking)],
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let transaction = conn.transaction().map_err(boxed)?;
        for (id, ranking) in rankings {
            transaction
                .execute(
                    "UPDATE highlight SET stands_alone_score = ?2, stands_alone_confidence = ?3,
                         hook_score = ?4, hook_confidence = ?5, payoff_score = ?6,
                         payoff_confidence = ?7, fit_score = ?8, fit_confidence = ?9,
                         ranked_by = ?10, ranked_at = ?11
                     WHERE id = ?1",
                    params![
                        id.to_string(),
                        ranking.stands_alone.score.value(),
                        ranking.stands_alone.confidence.value(),
                        ranking.hook.score.value(),
                        ranking.hook.confidence.value(),
                        ranking.payoff.score.value(),
                        ranking.payoff.confidence.value(),
                        ranking.fit.map(|fit| fit.score.value()),
                        ranking.fit.map(|fit| fit.confidence.value()),
                        ranking.model,
                        to_unix_millis(ranking.ranked_at),
                    ],
                )
                .map_err(boxed)?;
        }
        transaction.commit().map_err(boxed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{RemovalRepository, SourceVideoRepository};

    use super::*;
    use crate::source_video::tests::{Store, source, store};

    fn seconds(start: u64, end: u64) -> SourceRange {
        SourceRange {
            start: Duration::from_secs(start),
            end: Duration::from_secs(end),
        }
    }

    pub(crate) fn found(source: SourceVideoId, start: u64) -> Highlight {
        Highlight {
            id: HighlightId::new(),
            source,
            stretch: seconds(start, start + 40),
            title: format!("At {start}"),
            opening: "Look".into(),
            strongest: Some(seconds(start + 5, start + 9)),
            strong: vec![
                seconds(start + 12, start + 15),
                seconds(start + 30, start + 40),
            ],
            kind: Some(HighlightKind::Funny),
            reason: "It lands".into(),
            origin: HighlightOrigin::Suggested,
            state: HighlightState::Suggested,
            edited: false,
            ranking: None,
            found_by: Some(JobId::new()),
            found_in: FoundIn::Speech,
            created_at: SystemTime::UNIX_EPOCH + Duration::from_secs(7),
            updated_at: SystemTime::UNIX_EPOCH + Duration::from_secs(8),
        }
    }

    fn ranked(fit: Option<u8>) -> HighlightRanking {
        let reason = |score| Reason {
            score: Score::new(score),
            confidence: Confidence::new(0.5),
        };
        HighlightRanking {
            stands_alone: reason(80),
            hook: reason(70),
            payoff: reason(60),
            fit: fit.map(reason),
            model: "engine".into(),
            ranked_at: SystemTime::UNIX_EPOCH + Duration::from_secs(9),
        }
    }

    fn with_source() -> (Store, SourceVideoId) {
        let store = store();
        let held = source(&store, Some(store.project), 5);
        store.db.save_source_video(&held).unwrap();
        (store, held.id)
    }

    fn titles(store: &Store, source: SourceVideoId) -> Vec<String> {
        store
            .db
            .highlights(source)
            .unwrap()
            .into_iter()
            .map(|highlight| highlight.title)
            .collect()
    }

    #[test]
    fn a_highlight_reads_back_as_it_was_saved() {
        let (store, source) = with_source();
        let full = Highlight {
            ranking: Some(ranked(Some(50))),
            edited: true,
            ..found(source, 100)
        };
        let marked = Highlight::marked(
            source,
            seconds(5, 25),
            "Mine",
            SystemTime::UNIX_EPOCH + Duration::from_secs(3),
        );
        for highlight in [&full, &marked] {
            store.db.save_highlight(highlight).unwrap();
            assert_eq!(
                store.db.highlight(highlight.id).unwrap().as_ref(),
                Some(highlight)
            );
        }
        assert_eq!(store.db.highlights(source).unwrap(), [marked, full]);
        assert_eq!(store.db.highlight(HighlightId::new()).unwrap(), None);
    }

    #[test]
    fn a_ranking_and_the_users_changes_do_not_undo_each_other() {
        let (store, source) = with_source();
        let first = found(source, 100);
        store.db.save_highlight(&first).unwrap();
        // The user renames what they were shown while the engine answers.
        store
            .db
            .save_highlight_rankings(&[(first.id, ranked(None))])
            .unwrap();
        let mut renamed = first.clone();
        renamed.reword("Another", "");
        store.db.save_highlight(&renamed).unwrap();
        let now = store.db.highlight(first.id).unwrap().unwrap();
        assert_eq!(now.title, "Another");
        assert_eq!(now.ranking, Some(ranked(None)));
        // One that is gone is left out.
        store
            .db
            .save_highlight_rankings(&[(HighlightId::new(), ranked(None))])
            .unwrap();
        assert_eq!(store.db.highlights(source).unwrap().len(), 1);
    }

    #[test]
    fn finding_again_takes_the_place_of_what_nobody_touched() {
        let (store, source) = with_source();
        let mut kept = found(source, 100);
        kept.state = HighlightState::Kept;
        let mut discarded = found(source, 200);
        discarded.state = HighlightState::Discarded;
        let edited = Highlight {
            edited: true,
            ..found(source, 300)
        };
        let marked = Highlight::marked(source, seconds(400, 440), "Mine", SystemTime::now());
        for highlight in [&kept, &discarded, &edited, &marked, &found(source, 500)] {
            store.db.save_highlight(highlight).unwrap();
        }
        assert_eq!(
            store.db.suggested_highlights(store.owner).unwrap(),
            HashMap::from([(source, 2)])
        );
        let new = [found(source, 600), found(source, 700)];
        assert!(
            store
                .db
                .replace_suggestions(source, "abc", FoundIn::Speech, &new)
                .unwrap()
        );
        assert_eq!(
            titles(&store, source),
            ["At 100", "At 200", "At 300", "Mine", "At 600", "At 700"]
        );
        // Another file by now, or no source: nothing changes.
        assert!(
            !store
                .db
                .replace_suggestions(source, "other", FoundIn::Speech, &[])
                .unwrap()
        );
        assert!(
            !store
                .db
                .replace_suggestions(SourceVideoId::new(), "abc", FoundIn::Speech, &new)
                .unwrap()
        );
        assert_eq!(titles(&store, source).len(), 6);
    }

    #[test]
    fn highlights_go_with_their_source_and_with_its_file() {
        let (store, first) = with_source();
        let mut second = source(&store, None, 6);
        store.db.save_source_video(&second).unwrap();
        for source in [first, second.id] {
            store.db.save_highlight(&found(source, 100)).unwrap();
        }
        store.db.delete_source_video(first).unwrap();
        assert!(titles(&store, first).is_empty());
        // Found again somewhere else, it is the same file.
        second.file.path = Some("/elsewhere/talk.mp4".into());
        store.db.save_source_video(&second).unwrap();
        assert_eq!(titles(&store, second.id).len(), 1);
        second.file.fingerprint = "other".into();
        store.db.save_source_video(&second).unwrap();
        assert!(titles(&store, second.id).is_empty());

        // And with the project.
        let third = source(&store, Some(store.project), 7);
        store.db.save_source_video(&third).unwrap();
        store.db.save_highlight(&found(third.id, 100)).unwrap();
        store.db.delete_project(store.project, &[]).unwrap();
        assert!(titles(&store, third.id).is_empty());
    }

    #[test]
    fn a_search_takes_the_place_of_what_the_same_kind_of_search_found() {
        let (store, source) = with_source();
        let seen = |start| Highlight {
            found_in: FoundIn::Picture,
            ..found(source, start)
        };
        for highlight in [&found(source, 100), &seen(200)] {
            store.db.save_highlight(highlight).unwrap();
        }
        let replace = |found_in, found: &[Highlight]| {
            assert!(
                store
                    .db
                    .replace_suggestions(source, "abc", found_in, found)
                    .unwrap()
            );
        };
        replace(FoundIn::Picture, &[seen(300)]);
        assert_eq!(titles(&store, source), ["At 100", "At 300"]);
        replace(FoundIn::Speech, &[]);
        assert_eq!(titles(&store, source), ["At 300"]);
        assert_eq!(
            store.db.highlights(source).unwrap()[0].found_in,
            FoundIn::Picture
        );
    }

    #[test]
    fn highlights_go_along_to_the_file_their_link_stood_for() {
        let store = store();
        let mut at_link = source(&store, None, 5);
        let file = at_link.file.clone();
        let video = bardo_domain::YouTubeVideo::from_id("dQw4w9WgXcQ").unwrap();
        at_link.file = bardo_domain::SourceFile::awaited(&video);
        store.db.save_source_video(&at_link).unwrap();
        assert_eq!(
            store.db.source_video(at_link.id).unwrap(),
            Some(at_link.clone())
        );
        for start in [5, 100] {
            store.db.save_highlight(&found(at_link.id, start)).unwrap();
        }
        let awaited = at_link.file.fingerprint.clone();
        let mut given = at_link.clone();
        given.take_awaited_file(file, 35_000);
        // From 5 to 45 s of the link: ten of them are in the file.
        let give = |awaited: &str| store.db.give_awaited_file(&given, awaited, 35_000).unwrap();
        assert_eq!(give("youtube:another"), None);
        assert_eq!(give(&awaited), Some(0));
        let stretches: Vec<SourceRange> = store
            .db
            .highlights(given.id)
            .unwrap()
            .iter()
            .map(|highlight| highlight.stretch)
            .collect();
        assert_eq!(stretches, [seconds(0, 10), seconds(65, 105)]);
        assert_eq!(
            store.db.source_video(given.id).unwrap(),
            Some(given.clone())
        );
        // Given once: a second answer finds no source waiting.
        assert_eq!(give(&awaited), None);

        // What the file does not hold goes, and is counted.
        store.db.save_source_video(&at_link).unwrap();
        store.db.save_highlight(&found(at_link.id, 5)).unwrap();
        assert_eq!(
            store
                .db
                .give_awaited_file(&given, &awaited, 60_000)
                .unwrap(),
            Some(1)
        );

        // Another link is another video.
        store.db.save_source_video(&at_link).unwrap();
        store.db.save_highlight(&found(at_link.id, 5)).unwrap();
        let other = bardo_domain::YouTubeVideo::from_id("aaaaaaaaaaa").unwrap();
        at_link.file = bardo_domain::SourceFile::awaited(&other);
        store.db.save_source_video(&at_link).unwrap();
        assert!(titles(&store, at_link.id).is_empty());
    }
}
