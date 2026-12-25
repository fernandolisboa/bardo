//! A real Bardo for the tests that draw a screen with no window of the
//! desktop's (#840): nothing saved, and nothing of this computer's read.

use bardo_app::{Bardo, Providers, Repositories};
use bardo_storage::{
    DataPaths, Database, MemoryAgentTask, MemoryExportFiles, MemorySecretStore, MemoryVoiceSamples,
};

/// Empty repositories in memory. A test that needs what only a paid run
/// makes keeps a handle to one of them and saves it there.
pub fn repositories() -> Repositories {
    let nowhere = std::env::temp_dir().join(format!("bardo-headless-{}", std::process::id()));
    let repositories = Repositories::local(
        Database::open_in_memory().unwrap(),
        Box::new(MemorySecretStore::default()),
        Box::new(MemorySecretStore::default()),
        Box::new(MemorySecretStore::default()),
        Box::new(MemoryExportFiles::default()),
        Box::new(MemoryVoiceSamples::default()),
        DataPaths {
            database: nowhere.join("bardo.db"),
            projects: nowhere.join("projects"),
            local: nowhere,
        },
    );
    Repositories {
        agent_task: std::sync::Arc::new(MemoryAgentTask::default()),
        ..repositories
    }
}

pub fn over(repositories: Repositories) -> Bardo {
    Bardo::start(repositories, Providers::live(), Some("en-US")).unwrap()
}

pub fn bardo() -> Bardo {
    over(repositories())
}
