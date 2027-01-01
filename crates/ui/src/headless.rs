//! A real Bardo for the tests that draw a screen with no window of the
//! desktop's (#840): nothing saved, and nothing of this computer's read.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bardo_app::{Bardo, Providers, Repositories};
use bardo_media::{AudioOutput, PcmStream, Playback, PlaybackError, StreamPlayback};
use bardo_storage::{
    DataPaths, Database, MemoryAgentTask, MemoryExportFiles, MemorySecretStore, MemoryVoiceSamples,
};

/// Sound with no device to play on: it plays, pauses and goes where it is
/// told, and stays there.
struct Unheard;

#[derive(Default)]
struct UnheardPlayback {
    playing: bool,
    at: Duration,
}

impl Playback for UnheardPlayback {
    fn play(&mut self) -> Result<(), PlaybackError> {
        self.playing = true;
        Ok(())
    }

    fn pause(&mut self) {
        self.playing = false;
    }

    fn is_playing(&self) -> bool {
        self.playing
    }

    fn seek(&mut self, position: Duration) -> Result<(), PlaybackError> {
        self.at = position;
        Ok(())
    }

    fn position(&self) -> Duration {
        self.at
    }
}

impl AudioOutput for Unheard {
    fn open(&self, _: &Path) -> Result<Box<dyn Playback>, PlaybackError> {
        Ok(Box::new(UnheardPlayback::default()))
    }

    fn stream(&self, _: PcmStream) -> Result<Box<dyn StreamPlayback>, PlaybackError> {
        Err(PlaybackError::NoOutput("none in the tests".into()))
    }
}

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

/// Repositories whose database stays in `folder` for the next ones over it,
/// and whose keys do not: what a restored database finds elsewhere.
pub fn repositories_in(folder: &std::path::Path) -> Repositories {
    let database = folder.join("bardo.db");
    at(
        Database::open(&database).unwrap(),
        DataPaths {
            database,
            projects: folder.join("projects"),
            local: folder.to_owned(),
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
    let providers = Providers {
        audio: std::sync::Arc::new(Unheard),
        ..Providers::live()
    };
    let bardo = Bardo::start(repositories, providers, Some("en-US")).unwrap();
    // No notice that a folder is lost comes and goes under what a test
    // looks at.
    bardo.check_folders_by_hand(std::time::Duration::from_secs(120));
    bardo
}

pub fn bardo() -> Bardo {
    over(repositories())
}

/// A Bardo with the showcase's data, all of it in `folder`: what the look
/// job photographs every screen with. Its media are made with the bundled
/// ffmpeg.
pub fn showcase(folder: &std::path::Path) -> Bardo {
    seeded(folder).0
}

/// The same opened again after `change` wrote to its database.
pub fn showcase_changed(folder: &std::path::Path, change: impl FnOnce(&Bardo, &Database)) -> Bardo {
    let (bardo, repositories) = seeded(folder);
    change(&bardo, &Database::open(&folder.join("bardo.db")).unwrap());
    drop(bardo);
    over(repositories())
}

/// The folders a test filled, emptied once its thread ends. The app of a
/// test outlives the folder the test made, and Windows removes no folder
/// with a file open in it: some forty megabytes stayed behind each time,
/// until the disk was full.
#[derive(Default)]
struct Filled(RefCell<Vec<PathBuf>>);

impl Drop for Filled {
    fn drop(&mut self) {
        for folder in self.0.take() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

thread_local! {
    static FILLED: Filled = Filled::default();
}

fn seeded(folder: &std::path::Path) -> (Bardo, impl Fn() -> Repositories) {
    FILLED.with(|filled| filled.0.borrow_mut().push(folder.to_owned()));
    let paths = DataPaths {
        database: folder.join("bardo.db"),
        projects: folder.join("local/projects"),
        local: folder.join("local"),
    };
    let folder = folder.to_owned();
    let of = paths.clone();
    let repositories = move || {
        let repositories = at(Database::open(&of.database).unwrap(), of.clone());
        let places = bardo_app::bardo_domain::FolderPlaces {
            documents: Some(folder.join("documents")),
            synced: Vec::new(),
            ..repositories.places.clone()
        };
        Repositories {
            places,
            ..repositories
        }
    };
    let mut bardo = over(repositories());
    bardo_e2e::seed::seed_showcase(&mut bardo, &paths).unwrap();
    (bardo, repositories)
}

/// The channel of [`showcase`] that has a learned style as its default.
pub fn channel_with_a_style(bardo: &Bardo) -> bardo_app::bardo_domain::ChannelId {
    let channels = bardo.channels().unwrap().into_iter();
    channels
        .map(|channel| channel.id)
        .find(|id| bardo.default_style(*id).unwrap().default.is_some())
        .expect("a channel with a learned style")
}

#[test]
fn what_a_test_filled_goes_with_its_thread() {
    let folder = tempfile::tempdir().unwrap();
    let filled = folder.path().join("filled");
    std::fs::create_dir_all(filled.join("local")).unwrap();
    let of = filled.clone();
    std::thread::spawn(move || FILLED.with(|filled| filled.0.borrow_mut().push(of)))
        .join()
        .unwrap();
    assert!(!filled.exists());
}
