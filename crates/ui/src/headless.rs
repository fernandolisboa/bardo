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
    at(
        Database::open_in_memory().unwrap(),
        DataPaths {
            database: nowhere.join("bardo.db"),
            projects: nowhere.join("projects"),
            local: nowhere,
        },
    )
}

/// `database`'s repositories, with everything they write in `paths`.
fn at(database: Database, paths: DataPaths) -> Repositories {
    let repositories = Repositories::local(
        database,
        Box::new(MemorySecretStore::default()),
        Box::new(MemorySecretStore::default()),
        Box::new(MemorySecretStore::default()),
        Box::new(MemoryExportFiles::default()),
        Box::new(MemoryVoiceSamples::default()),
        paths,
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

/// A Bardo with the showcase's data, all of it in `folder`: what the look
/// job photographs every screen with. Its media are made with the bundled
/// ffmpeg.
pub fn showcase(folder: &std::path::Path) -> Bardo {
    let paths = DataPaths {
        database: folder.join("bardo.db"),
        projects: folder.join("local/projects"),
        local: folder.join("local"),
    };
    let repositories = at(Database::open(&paths.database).unwrap(), paths.clone());
    let places = bardo_app::bardo_domain::FolderPlaces {
        documents: Some(folder.join("documents")),
        synced: Vec::new(),
        ..repositories.places.clone()
    };
    let mut bardo = over(Repositories {
        places,
        ..repositories
    });
    bardo_e2e::seed::seed_showcase(&mut bardo, &paths).unwrap();
    bardo
}

/// The channel of [`showcase`] that has a learned style as its default.
pub fn channel_with_a_style(bardo: &Bardo) -> bardo_app::bardo_domain::ChannelId {
    let channels = bardo.channels().unwrap().into_iter();
    channels
        .map(|channel| channel.id)
        .find(|id| bardo.default_style(*id).unwrap().default.is_some())
        .expect("a channel with a learned style")
}
