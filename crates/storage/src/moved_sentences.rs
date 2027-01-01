//! The numbers of sentences saved before #1050, when the full stop of `Dr.`
//! ended one, moved to the sentences as they are cut now. Part of migration
//! 0184, so it runs once on a database, a backup or a package, and reads and
//! writes only the columns that were there by then.

use bardo_domain::{TiedSentence, moved_sentences, moved_tie};
use rusqlite::{Connection, params};
use serde_json::Value;

/// A check's table, the column with its video and that of its statements.
const CHECKS: [(&str, &str); 2] = [
    ("claims_check", "project_id"),
    ("dossier_check", "video_project_id"),
];

pub(crate) fn run(conn: &Connection) -> rusqlite::Result<()> {
    for (table, video) in CHECKS {
        move_statements(conn, table, video)?;
    }
    move_findings(conn)?;
    move_ties(conn)
}

/// Where each sentence of `text` went; `None` when none moved.
fn moves(text: &str) -> Option<Vec<usize>> {
    let moved = moved_sentences(text);
    let stay = moved.iter().enumerate().all(|(was, now)| was == *now);
    (!stay).then_some(moved)
}

fn move_statements(conn: &Connection, table: &str, video: &str) -> rusqlite::Result<()> {
    let checks: Vec<(String, String, String)> = conn
        .prepare(&format!("SELECT {video}, script, text FROM {table}"))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (project, script, text) in checks {
        let Some(moved) = moves(&text) else {
            continue;
        };
        // From the first on: a sentence only ever moves to a lower number,
        // one the statements moved before it have left.
        for (was, now) in moved.iter().enumerate().filter(|(was, now)| was != *now) {
            conn.execute(
                &format!(
                    "UPDATE {table}_statement SET sentence = ?4
                     WHERE {video} = ?1 AND script = ?2 AND sentence = ?3"
                ),
                params![project, script, was as i64, *now as i64],
            )?;
        }
    }
    Ok(())
}

/// The findings of a script's review, and of a narration's, whose subject
/// has the text after its first line.
fn move_findings(conn: &Connection) -> rusqlite::Result<()> {
    let reviews: Vec<(String, String, String, String, String)> = conn
        .prepare(
            "SELECT video_project_id, kind, thing, subject, findings FROM content_review
             WHERE kind IN ('script', 'narration')",
        )?
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    for (video, kind, thing, subject, findings) in reviews {
        let text = match kind.as_str() {
            "narration" => subject.split_once('\n').map_or("", |(_, text)| text),
            _ => &subject,
        };
        // Findings that do not read stay as they are, as everywhere else.
        let (Some(moved), Ok(Value::Array(mut findings))) =
            (moves(text), serde_json::from_str(&findings))
        else {
            continue;
        };
        for finding in &mut findings {
            let place = finding.get("place").and_then(Value::as_u64);
            let now = place.and_then(|place| moved.get(usize::try_from(place).ok()?));
            if let Some(now) = now {
                finding["place"] = Value::from(*now);
            }
        }
        conn.execute(
            "UPDATE content_review SET findings = ?4
             WHERE video_project_id = ?1 AND kind = ?2 AND thing = ?3",
            params![video, kind, thing, Value::Array(findings).to_string()],
        )?;
    }
    Ok(())
}

/// The sentences tied to an excerpt keep their words, so they are moved by
/// these, in the narration their video has.
fn move_ties(conn: &Connection) -> rusqlite::Result<()> {
    let excerpts: Vec<(String, String, String)> = conn
        .prepare(
            "SELECT excerpt.id, excerpt.ties, narration.text
             FROM commentary_excerpt AS excerpt
             JOIN narration ON narration.project_id = excerpt.project_id",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (id, ties, text) in excerpts {
        let Ok(Value::Array(ties)) = serde_json::from_str(&ties) else {
            continue;
        };
        let mut changed = false;
        let mut moved: Vec<Value> = Vec::new();
        for tie in ties {
            let now = tie_of(&tie).and_then(|tie| moved_tie(&text, &tie));
            changed |= now.is_some();
            let tie = now.map_or(
                tie,
                |now| serde_json::json!({ "text": now.text, "place": now.place }),
            );
            // `Dr.` and the rest of its sentence are one now.
            if !moved.contains(&tie) {
                moved.push(tie);
            }
        }
        if changed {
            conn.execute(
                "UPDATE commentary_excerpt SET ties = ?2 WHERE id = ?1",
                params![id, Value::Array(moved).to_string()],
            )?;
        }
    }
    Ok(())
}

fn tie_of(tie: &Value) -> Option<TiedSentence> {
    Some(TiedSentence {
        text: tie.get("text")?.as_str()?.to_owned(),
        place: usize::try_from(tie.get("place")?.as_u64()?).ok()?,
    })
}
