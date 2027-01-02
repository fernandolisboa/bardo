//! SQLite persistence and migrations, the secret store for provider keys,
//! network app credentials and OAuth tokens (Windows Credential Manager),
//! the background agent's task (Windows Task Scheduler), the choices the
//! installer leaves for the next start, backups, and the installers of
//! updates.

mod ad;
mod ad_export;
mod ad_review;
mod agent_task;
mod backup;
mod bridge;
mod caption_translation;
mod capture;
mod channel;
mod commentary;
mod connection;
mod content_review;
mod cost;
mod custom_banks;
mod cut_suggestion;
mod data_home;
mod dossier;
mod end_card;
mod export;
mod export_files;
mod files;
mod folders;
mod footage;
mod graphics;
mod help_question;
mod highlight;
mod highlight_making;
mod highlight_piece;
mod highlight_video;
mod installers;
mod job;
mod learned_style;
mod localization;
mod media;
mod media_pool;
mod media_rights;
mod migrations;
mod miniatures;
mod moved_sentences;
mod narrated_part;
mod narration;
mod network_account;
mod package;
mod persona;
mod pool_thumbnails;
mod pose_sheet;
mod product;
mod product_sheet;
mod profile;
mod project;
mod project_folders;
mod project_key;
mod publication;
mod reading;
mod reference_video;
mod removal;
mod render;
mod research;
mod run_ahead;
mod scene;
mod scene_chat;
mod script;
mod secrets;
mod setup_choices;
mod sharing;
mod shown_picture;
mod soundtrack;
mod source_video;
mod staging;
mod steady;
mod template;
mod theme;
mod thumbnail;
mod timeline;
mod tour;
mod trash;
mod voice_samples;
mod word_list;
mod world;
mod youtube_data;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

use bardo_domain::RepositoryError;
use rusqlite::{Connection, TransactionBehavior};

#[cfg(windows)]
pub use agent_task::TaskScheduler;
pub use agent_task::{
    AGENT_ARGUMENT, MemoryAgentTask, platform_agent_task, task_definition, task_name,
};
pub use backup::{
    BACKUP_FORMAT, DATABASE_ENTRY, DataPaths, LocalBackups, MANIFEST, MemoryBackups, WindowLock,
    apply_pending_restore, clean_restore_leftovers, lock_window, restore_pending,
};
pub use data_home::{DataHome, data_home, use_data_home};
pub use export_files::{LocalExportFiles, MemoryExportFiles, default_exports_dir};
pub use files::{LocalProjectFiles, MemoryProjectFiles, default_projects_dir};
pub use installers::{
    LocalInstallers, MemoryInstallerRunner, MemoryInstallers, PART_SUFFIX, ProcessInstallerRunner,
    models_dir, updates_dir,
};
pub use migrations::{BrokenReferences, MigrationError, SCHEMA_VERSION};
pub use miniatures::{LocalMiniatures, MINIATURE_KEPT, MemoryMiniatures, miniatures_dir};
pub use package::{LocalPackages, PACKAGE_MANIFEST};
pub use pool_thumbnails::{
    LocalPoolThumbnails, MemoryPoolThumbnails, THUMBNAIL_KEPT, bank_cache_dir, pool_thumbnails_dir,
};
pub use project_folders::{LocalProjectFolders, MemoryProjectFolders, folder_places};
#[cfg(windows)]
pub use secrets::CredentialManager;
pub use secrets::{
    MemorySecretStore, app_credentials_target, bank_target, credential_target, plan_target,
    platform_bank_keys, platform_connection_secrets, platform_secret_store,
    project_credential_target, tokens_target,
};
pub use setup_choices::{
    SETUP_CHOICES_FILE, SetupChoices, SetupChoicesError, default_setup_choices_path,
    take_setup_choices,
};
pub use steady::SteadyFile;
pub use trash::{MemoryTrash, SystemTrash};
pub use voice_samples::{LocalVoiceSamples, MemoryVoiceSamples, default_voice_samples_dir};
pub use world::{LocalWorldFiles, MemoryWorldFiles};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Migration(#[from] migrations::MigrationError),
    #[error("could not create the data directory {path}: {source}")]
    DataDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("no per-user data directory is available on this system")]
    NoDataDir,
}

/// The app's database: one SQLite file per installation, migrated on open.
///
/// Each handle is one **runner** (`bardo_domain::runner`): the app and the
/// background agent open the file in their own processes, and the leases
/// on jobs and the claims on scheduled posts this handle takes are its own.
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    /// This runner's id in job leases and presence.
    runner: String,
}

impl Database {
    /// Opens (creating if needed) the database at `path` and migrates it.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|source| StorageError::DataDir {
                path: dir.to_owned(),
                source,
            })?;
        }
        let conn = Connection::open(path)?;
        // Another process (the background agent) may be writing: wait for
        // its lock instead of failing at once.
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    /// A fresh database in memory, as migrated as a new file.
    ///
    /// Migrating from nothing costs a second or more in a debug build, and
    /// grows with every migration, so the first call in a process migrates
    /// one template and every call copies it page by page (SQLite's backup
    /// API), which keeps `user_version` and the sharing triggers: `init`
    /// then finds nothing to do. The app's tests open thousands of these.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        static TEMPLATE: OnceLock<Mutex<Connection>> = OnceLock::new();
        let template = match TEMPLATE.get() {
            Some(template) => template,
            None => {
                let migrated = Self::init(Connection::open_in_memory()?)?;
                let conn = Arc::try_unwrap(migrated.conn)
                    .unwrap_or_else(|_| unreachable!("a new database has one handle"))
                    .into_inner()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                // Two first calls at once each migrate; one template stays.
                TEMPLATE.get_or_init(|| Mutex::new(conn))
            }
        };
        let mut conn = Connection::open_in_memory()?;
        {
            let template = template
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            rusqlite::backup::Backup::new(&template, &mut conn)?.run_to_completion(
                i32::MAX,
                Duration::ZERO,
                None,
            )?;
        }
        Self::init(conn)
    }

    fn init(mut conn: Connection) -> Result<Self, StorageError> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // A transaction takes the write lock as it begins. One that reads
        // first and writes later cannot wait for another process's write:
        // SQLite fails it at once, whatever the busy timeout.
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        // A migration may change the tables the sharing triggers read: they
        // go while one runs, and are written again as the tables are now.
        let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if usize::try_from(version).unwrap_or(0) < migrations::SCHEMA_VERSION {
            sharing::drop_mirrors(&conn)?;
        }
        migrations::run(&mut conn)?;
        sharing::install_mirrors(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            runner: uuid::Uuid::new_v4().to_string(),
        })
    }

    /// The same database seen by another runner, as a second process would
    /// open it, with its own leases. For tests of the app and the agent
    /// together on one in-memory database.
    pub fn other_runner(&self) -> Self {
        Self {
            conn: Arc::clone(&self.conn),
            runner: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// Runs SQL on it. For tests that need a state no call leaves behind,
    /// such as Bardo closing between two writes.
    pub fn execute_for_tests(&self, sql: &str) -> rusqlite::Result<()> {
        self.conn().execute_batch(sql)
    }

    /// Every row of every table, as text, by table. For tests that hold two
    /// moments of one database against each other.
    pub fn rows_by_table(&self) -> rusqlite::Result<BTreeMap<String, Vec<String>>> {
        let conn = self.conn();
        let tables: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut rows = BTreeMap::new();
        for table in tables {
            let mut statement = conn.prepare(&format!("SELECT * FROM \"{table}\""))?;
            let columns = statement.column_count();
            let mut of_table: Vec<String> = statement
                .query_map([], |row| {
                    (0..columns)
                        .map(|at| Ok(format!("{:?}", row.get_ref(at)?)))
                        .collect::<rusqlite::Result<Vec<_>>>()
                        .map(|values| values.join("|"))
                })?
                .collect::<rusqlite::Result<_>>()?;
            of_table.sort();
            rows.insert(table, of_table);
        }
        Ok(rows)
    }

    /// The database file, or `None` in memory.
    pub(crate) fn file_path(&self) -> Option<PathBuf> {
        self.conn()
            .path()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    }

    /// The connection this handle and its other runners share.
    pub(crate) fn connection_handle(&self) -> Arc<Mutex<Connection>> {
        Arc::clone(&self.conn)
    }

    pub(crate) fn runner(&self) -> &str {
        &self.runner
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock cannot leave SQLite half-written
        // (statements are atomic), so a poisoned lock is safe to reuse.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// How long a statement waits for another process's write lock.
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// Wraps an adapter error for the domain's repository ports.
pub(crate) fn boxed(error: impl std::error::Error + Send + Sync + 'static) -> RepositoryError {
    RepositoryError(Box::new(error))
}

/// Times are stored as Unix milliseconds; times before 1970 store as 0.
pub(crate) fn to_unix_millis(time: SystemTime) -> i64 {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_millis()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

/// `time` as stored Unix milliseconds, a part of a millisecond counting as
/// a whole one: for a time something waits for, which rounded down would
/// come early.
pub(crate) fn to_unix_millis_not_before(time: SystemTime) -> i64 {
    let millis = to_unix_millis(time);
    if from_unix_millis(millis) < time {
        millis.saturating_add(1)
    } else {
        millis
    }
}

pub(crate) fn from_unix_millis(millis: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(millis).unwrap_or(0))
}

/// `%APPDATA%\Bardo\bardo.db` on Windows (the platform's per-user data
/// directory elsewhere), under `Bardo Dev` for a copy built from source
/// (`data_home`).
pub fn default_database_path() -> Result<PathBuf, StorageError> {
    Ok(data_home().roaming()?.join("bardo.db"))
}

#[cfg(test)]
mod in_memory_tests {
    use super::*;

    fn schema(db: &Database) -> Vec<(String, String)> {
        let conn = db.conn();
        let mut statement = conn
            .prepare("SELECT name, IFNULL(sql, '') FROM sqlite_master ORDER BY name")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn a_database_in_memory_is_a_migrated_new_file_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let file = Database::open(&dir.path().join("bardo.db")).unwrap();
        let first = Database::open_in_memory().unwrap();
        let second = Database::open_in_memory().unwrap();

        // Copied from the template, it is what migrating a new file makes,
        // sharing triggers included.
        assert_eq!(schema(&first), schema(&file));
        assert_eq!(schema(&second), schema(&file));
        let version: i64 = second
            .conn()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(
            usize::try_from(version).unwrap(),
            migrations::SCHEMA_VERSION
        );
        let enforced: bool = second
            .conn()
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        assert!(enforced);

        // Each copy is its own database.
        first
            .conn()
            .execute_batch("CREATE TABLE only_in_first (id INTEGER);")
            .unwrap();
        assert!(
            !schema(&second)
                .iter()
                .any(|(name, _)| name == "only_in_first")
        );
        assert!(
            !schema(&Database::open_in_memory().unwrap())
                .iter()
                .any(|(name, _)| name == "only_in_first")
        );
    }
}
