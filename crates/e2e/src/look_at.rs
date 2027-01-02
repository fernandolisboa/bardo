//! What the QA runner asks of a Bardo from beside it: the look a run is in
//! (`look`, before the window opens), and what its database holds (`query`
//! and `held`), read without opening a second Bardo, which would take the
//! first one's jobs.

use std::path::Path;

use anyhow::{Context as _, anyhow, ensure};
use bardo_app::Bardo;
use bardo_domain::{InterfaceSize, UiLanguage, UiStyle, UiTheme, UiThemePreference};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};

/// Puts Bardo in one theme, interface style, language and interface size,
/// as Settings would.
pub fn look(bardo: &mut Bardo, [theme, style, language, size]: [&str; 4]) -> anyhow::Result<Value> {
    let theme: UiTheme = theme.parse()?;
    let style: UiStyle = style.parse()?;
    let language: UiLanguage = language.parse()?;
    let size: InterfaceSize = size.parse()?;
    bardo
        .set_ui_language(language)
        .and_then(|()| bardo.set_ui_theme(UiThemePreference::fixed(theme)))
        .and_then(|()| bardo.set_ui_style(style))
        .and_then(|()| bardo.set_ui_size(size))
        .map_err(|error| anyhow!("{error:?}"))?;
    Ok(
        json!({ "theme": theme.code(), "style": style.code(), "language": language.tag(), "size": size.code() }),
    )
}

fn open(database: &Path) -> anyhow::Result<Connection> {
    Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("opening {}", database.display()))
}

/// The first value `sql` finds; null when it finds no row.
pub fn query(database: &Path, sql: &str) -> anyhow::Result<Value> {
    let connection = open(database)?;
    let mut statement = connection.prepare(sql)?;
    let mut rows = statement.query([])?;
    Ok(match rows.next()? {
        Some(row) => value(row.get_ref(0)?),
        None => Value::Null,
    })
}

/// All that `sql` finds, a line a row under the names of its columns.
pub fn rows(database: &Path, sql: &str) -> anyhow::Result<String> {
    let connection = open(database)?;
    let mut statement = connection.prepare(sql)?;
    let mut lines = vec![statement.column_names().join(" | ")];
    let many = statement.column_count();
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let mut cells = Vec::new();
        for at in 0..many {
            cells.push(match value(row.get_ref(at)?) {
                Value::String(text) => text,
                other => other.to_string(),
            });
        }
        lines.push(cells.join(" | "));
    }
    Ok(lines.join("\n") + "\n")
}

/// Writes `sql` on the database, beside an open Bardo or before it opens: a
/// state that takes days of use, or another version of Bardo, to come to.
pub fn write(database: &Path, sql: &str) -> anyhow::Result<Value> {
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .with_context(|| format!("opening {}", database.display()))?;
    connection.busy_timeout(std::time::Duration::from_secs(10))?;
    let before = connection.total_changes();
    connection.execute_batch(&format!("PRAGMA foreign_keys = ON; BEGIN; {sql}; COMMIT;"))?;
    let rows = connection.total_changes() - before;
    ensure!(rows > 0, "no row changed by {sql}");
    Ok(json!({ "rows": rows }))
}

fn value(held: ValueRef<'_>) -> Value {
    match held {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => json!(number),
        ValueRef::Real(number) => json!(number),
        ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
        ValueRef::Blob(bytes) => json!(format!("{} bytes", bytes.len())),
    }
}

/// The jobs and what was spent, for the harness's side of an evidence pack.
pub fn held(database: &Path) -> anyhow::Result<Value> {
    let connection = open(database)?;
    let table = |sql: &str| -> anyhow::Result<Vec<Value>> {
        let mut statement = connection.prepare(sql)?;
        let names: Vec<String> = statement
            .column_names()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let mut one = Map::new();
            for (at, name) in names.iter().enumerate() {
                one.insert(name.clone(), value(row.get_ref(at)?));
            }
            found.push(Value::Object(one));
        }
        Ok(found)
    };
    Ok(json!({
        "jobs": table(
            "SELECT id, kind, state, progress, attempts, failure_kind, failure_detail, updated_at \
             FROM job ORDER BY created_at",
        )?,
        "costs": table(
            "SELECT provider, model, purpose, basis, amount_micros FROM cost_record ORDER BY at",
        )?,
    }))
}

#[cfg(test)]
mod tests {
    use bardo_storage::Database;

    use super::*;

    #[test]
    fn a_database_is_read_while_another_holds_it() {
        let folder = std::env::temp_dir().join(format!("bardo-e2e-query-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("bardo.db");
        let open = Database::open(&file).unwrap();
        assert_eq!(query(&file, "SELECT count(*) FROM job").unwrap(), json!(0));
        assert_eq!(query(&file, "SELECT id FROM job").unwrap(), Value::Null);
        assert_eq!(
            held(&file).unwrap(),
            json!({ "jobs": [], "costs": [] }),
            "every column is still there"
        );
        assert_eq!(
            rows(
                &file,
                "SELECT 1 AS one, 'two' AS two, NULL AS three UNION SELECT 3, 'four', 5"
            )
            .unwrap(),
            "one | two | three\n1 | two | null\n3 | four | 5\n"
        );
        // Asked by a journey, never told.
        assert!(query(&file, "DELETE FROM user_profile RETURNING id").is_err());
        // Told, and told that nothing was there to change.
        write(&file, "CREATE TABLE qa (a); INSERT INTO qa VALUES (1)").unwrap();
        assert_eq!(query(&file, "SELECT a FROM qa").unwrap(), json!(1));
        assert!(write(&file, "UPDATE qa SET a = 2 WHERE a = 3").is_err());
        drop(open);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
