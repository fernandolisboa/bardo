//! Puts a closed Bardo in a state that a journey starts from and that would
//! take many steps, or a provider, to reach (`put`): a scene of every kind, a
//! plan of ninety scenes, a clip whose file is gone. One state is one file of
//! SQL in `e2e/qa/states`, on the showcase; `README.md` there says how.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow};
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use serde_json::{Value, json};

/// Where the states are, from the repository's root.
pub const FOLDER: &str = "e2e/qa/states";

/// Puts each of `names` in `database`, in order; the videos' folders are
/// under `projects`.
pub fn put(
    database: &Path,
    projects: &Path,
    repository: &Path,
    names: &[String],
) -> anyhow::Result<Value> {
    let mut connection =
        Connection::open(database).with_context(|| format!("opening {}", database.display()))?;
    functions(&connection, projects, repository)?;
    make_loose_folders(&connection)?;
    for name in names {
        let file = repository.join(FOLDER).join(format!("{name}.sql"));
        let sql = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let change = connection.transaction()?;
        change
            .execute_batch(&sql)
            .with_context(|| format!("putting {name}"))?;
        change.commit()?;
    }
    Ok(json!({ "put": names }))
}

/// Moves `database`, with its journal, and the folders of the projects out of
/// Bardo's sight, so that it next opens as on another computer. Nothing is
/// erased: both stay beside where they were, under a name of their own.
pub fn set_aside(database: &Path, projects: &Path) -> anyhow::Result<Value> {
    let mut moved = Vec::new();
    let journal = |end: &str| PathBuf::from(format!("{}{end}", database.display()));
    for from in [
        database.to_owned(),
        journal("-wal"),
        journal("-shm"),
        projects.to_owned(),
    ] {
        if !from.exists() {
            continue;
        }
        let to = PathBuf::from(format!("{} set aside", from.display()));
        std::fs::rename(&from, &to).with_context(|| format!("moving {}", from.display()))?;
        moved.push(from.display().to_string());
    }
    Ok(json!({ "set_aside": moved }))
}

/// Makes the folder of each loose video: Bardo only names it until the video
/// has a first file of its own.
fn make_loose_folders(connection: &Connection) -> anyhow::Result<()> {
    let mut named = connection.prepare(
        "SELECT loose_folder, folder_name FROM video_project
         WHERE loose_folder IS NOT NULL AND folder_name IS NOT NULL",
    )?;
    let folders = named.query_map([], |row| {
        Ok(PathBuf::from(row.get::<_, String>(0)?).join(row.get::<_, String>(1)?))
    })?;
    for folder in folders {
        let folder = folder?;
        std::fs::create_dir_all(&folder).with_context(|| format!("making {}", folder.display()))?;
    }
    Ok(())
}

/// What the SQL of a state has beside SQLite's own functions.
fn functions(connection: &Connection, projects: &Path, repository: &Path) -> anyhow::Result<()> {
    connection.execute_batch("PRAGMA foreign_keys = ON")?;
    connection.create_scalar_function("new_id", 0, FunctionFlags::SQLITE_UTF8, |_| {
        Ok(bardo_domain::GenerationId::new().to_string())
    })?;
    let from = repository.to_owned();
    connection.create_scalar_function("text_of", 1, FunctionFlags::SQLITE_UTF8, move |given| {
        let file: String = given.get(0)?;
        std::fs::read_to_string(from.join(&file)).map_err(|error| failed(&file, &error))
    })?;
    let from = repository.to_owned();
    connection.create_scalar_function("bytes_of", 1, FunctionFlags::SQLITE_UTF8, move |given| {
        let file: String = given.get(0)?;
        std::fs::read(from.join(&file)).map_err(|error| failed(&file, &error))
    })?;
    // keep(video, file, name): a file of the repository, or one that the
    // video's folder already has (a bare name), copied there as `name`.
    let (from, under) = (repository.to_owned(), projects.to_owned());
    connection.create_scalar_function("keep", 3, FunctionFlags::SQLITE_UTF8, move |given| {
        let (video, file, name): (String, String, String) =
            (given.get(0)?, given.get(1)?, given.get(2)?);
        let folder = folder_of(&under, &video).map_err(|error| failed(&video, &error))?;
        let source = match file.contains('/') {
            true => from.join(&file),
            false => folder.join(&file),
        };
        std::fs::copy(&source, folder.join(&name)).map_err(|error| failed(&file, &error))?;
        Ok(name)
    })?;
    let under = projects.to_owned();
    connection.create_scalar_function("lose", 2, FunctionFlags::SQLITE_UTF8, move |given| {
        let (video, name): (String, String) = (given.get(0)?, given.get(1)?);
        let folder = folder_of(&under, &video).map_err(|error| failed(&video, &error))?;
        std::fs::remove_file(folder.join(&name)).map_err(|error| failed(&name, &error))?;
        Ok(name)
    })?;
    // keep_in(folder, file, name) and rename_in(folder, name, new name): as
    // `keep`, for a folder no video owns, such as a project's World.
    let from = repository.to_owned();
    connection.create_scalar_function("keep_in", 3, FunctionFlags::SQLITE_UTF8, move |given| {
        let (folder, file, name): (String, String, String) =
            (given.get(0)?, given.get(1)?, given.get(2)?);
        let folder = PathBuf::from(folder);
        std::fs::create_dir_all(&folder).map_err(|error| failed(&name, &error))?;
        std::fs::copy(from.join(&file), folder.join(&name))
            .map_err(|error| failed(&file, &error))?;
        Ok(name)
    })?;
    connection.create_scalar_function("rename_in", 3, FunctionFlags::SQLITE_UTF8, |given| {
        let (folder, name, new): (String, String, String) =
            (given.get(0)?, given.get(1)?, given.get(2)?);
        let folder = PathBuf::from(folder);
        std::fs::rename(folder.join(&name), folder.join(&new))
            .map_err(|error| failed(&name, &error))?;
        Ok(new)
    })?;
    Ok(())
}

fn failed(what: &str, error: &dyn std::fmt::Display) -> rusqlite::Error {
    rusqlite::Error::UserFunctionError(anyhow!("{what}: {error}").into())
}

/// The folder of a video: its name ends with the first part of its id.
fn folder_of(projects: &Path, video: &str) -> anyhow::Result<PathBuf> {
    let end = format!("-{}", video.split('-').next().unwrap_or(video));
    let mut left = vec![projects.to_owned()];
    while let Some(folder) = left.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if !path.is_dir() {
                continue;
            }
            if path.to_string_lossy().ends_with(&end) {
                return Ok(path);
            }
            left.push(path);
        }
    }
    Err(anyhow!("no folder of its own"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every state still fits the tables: it runs on an empty database, where
    /// it finds nothing to change.
    #[test]
    fn every_state_fits_the_tables() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("bardo.db");
        drop(bardo_storage::Database::open(&database).unwrap());
        let mut names: Vec<String> = std::fs::read_dir(repository.join(FOLDER))
            .unwrap()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                (path.extension()? == "sql")
                    .then(|| path.file_stem()?.to_str().map(str::to_owned))?
            })
            .collect();
        names.sort();
        assert!(!names.is_empty());
        for name in names {
            put(
                &database,
                folder.path(),
                &repository,
                std::slice::from_ref(&name),
            )
            .unwrap_or_else(|error| panic!("{name}: {error:#}"));
        }
    }

    #[test]
    fn what_is_set_aside_is_kept_beside() {
        let folder = tempfile::tempdir().unwrap();
        let (database, projects) = (folder.path().join("bardo.db"), folder.path().join("Bardo"));
        std::fs::write(&database, "records").unwrap();
        std::fs::create_dir(&projects).unwrap();
        std::fs::write(projects.join("clip.mp4"), "clip").unwrap();

        set_aside(&database, &projects).unwrap();

        assert!(!database.exists() && !projects.exists());
        let kept = |name: &str| std::fs::read_to_string(folder.path().join(name)).unwrap();
        assert_eq!(kept("bardo.db set aside"), "records");
        assert_eq!(kept("Bardo set aside/clip.mp4"), "clip");
    }
}
