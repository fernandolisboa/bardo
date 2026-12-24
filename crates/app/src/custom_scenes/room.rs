//! Where custom scenes are filmed: the filmer, one for the whole app, and
//! what this computer knows of its browsers (docs/spec/custom-scenes.md
//! § *The browser*). The choice and the results of the tests belong to the
//! computer: they are kept in a file of its own beside Bardo's data, never
//! in the database, a backup, a package or the settings file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_media::ffmpeg::Monitor;
use bardo_media::filmer::{
    BrowserFailure, BrowserProgram, Choice, FilmError, Filmed, Filmer, Scene, SinkMaker, Stills,
};
use serde::{Deserialize, Serialize};

/// Films pages: [`Filmer`], and a fake in tests. `program` is the browser
/// the user picked; `None` leaves it to the filmer.
pub trait PageFilmer: Send + Sync {
    fn stills(
        &self,
        program: Option<&Path>,
        scene: &Scene<'_>,
        times: &[Duration],
        longest: u32,
        monitor: &dyn Monitor,
    ) -> Result<Stills, FilmError>;

    fn clip(
        &self,
        program: Option<&Path>,
        scene: &Scene<'_>,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Filmed, FilmError>;

    /// Tests a browser now and gives its name and version.
    fn test(&self, program: &Path, monitor: &dyn Monitor) -> Result<String, FilmError>;

    /// The browsers in their usual places.
    fn found(&self) -> Vec<BrowserProgram>;
}

fn choice(program: Option<&Path>) -> Choice<'_> {
    program.map_or(Choice::Automatic, Choice::Program)
}

impl PageFilmer for Filmer {
    fn stills(
        &self,
        program: Option<&Path>,
        scene: &Scene<'_>,
        times: &[Duration],
        longest: u32,
        monitor: &dyn Monitor,
    ) -> Result<Stills, FilmError> {
        Filmer::stills(self, choice(program), scene, times, longest, monitor)
    }

    fn clip(
        &self,
        program: Option<&Path>,
        scene: &Scene<'_>,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Filmed, FilmError> {
        Filmer::clip(self, choice(program), scene, sink, monitor)
    }

    fn test(&self, program: &Path, monitor: &dyn Monitor) -> Result<String, FilmError> {
        Filmer::test(self, program, monitor)
    }

    fn found(&self) -> Vec<BrowserProgram> {
        bardo_media::filmer::found()
    }
}

/// What the computer keeps of its browsers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Browsers {
    /// The one the user picked; `None` is *Automatic*.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chosen: Option<PathBuf>,
    /// Whether *Automatic* found one that films, last it was asked.
    #[serde(default)]
    automatic: bool,
    /// The browsers that passed, by where they are, each with its name and
    /// version.
    #[serde(default)]
    passed: BTreeMap<PathBuf, String>,
}

/// A browser on this computer, for Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserTested {
    pub program: BrowserProgram,
    /// Its name and version, or the step of the test it failed.
    pub result: Result<String, BrowserFailure>,
}

/// The filmer with the computer's browsers. Clones share both.
#[derive(Clone)]
pub struct FilmRoom {
    filmer: Arc<dyn PageFilmer>,
    browsers: Arc<Mutex<Browsers>>,
    /// Where the browsers are kept; `None` keeps them for this run alone.
    file: Option<PathBuf>,
}

impl FilmRoom {
    pub fn new(filmer: Arc<dyn PageFilmer>, file: Option<PathBuf>) -> Self {
        let kept = file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            filmer,
            browsers: Arc::new(Mutex::new(kept)),
            file,
        }
    }

    /// The browsers of this computer, with their throwaway profiles and
    /// what is known of them in Bardo's local data folder.
    pub fn live() -> Self {
        let local = bardo_storage::data_home().local().ok();
        let profiles = local.as_ref().map_or_else(
            || std::env::temp_dir().join("bardo-filmer"),
            |local| local.join("filmer"),
        );
        Self::new(
            Arc::new(Filmer::new(profiles)),
            local.map(|local| local.join("browsers.json")),
        )
    }

    fn read<T>(&self, read: impl FnOnce(&Browsers) -> T) -> T {
        read(
            &self
                .browsers
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }

    /// Changes what is kept, and writes it down when it changed.
    fn learn(&self, change: impl FnOnce(&mut Browsers)) {
        let mut browsers = self
            .browsers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let before = browsers.clone();
        change(&mut browsers);
        if *browsers == before {
            return;
        }
        let Some(file) = &self.file else {
            return;
        };
        let text = serde_json::to_string_pretty(&*browsers).expect("browsers serialize");
        // What is lost with it is one test, which runs again for free.
        if let Err(error) = std::fs::write(file, text) {
            tracing::warn!("could not keep what is known of the browsers: {error}");
        }
    }

    /// The browser the user picked; `None` is *Automatic*.
    pub fn chosen(&self) -> Option<PathBuf> {
        self.read(|browsers| browsers.chosen.clone())
    }

    /// Picks the browser that films, or *Automatic*.
    pub fn choose(&self, program: Option<PathBuf>) {
        self.learn(|browsers| browsers.chosen = program);
    }

    /// Whether a browser has passed its test on this computer: the one
    /// picked, or any for *Automatic*.
    pub fn has_passed(&self) -> bool {
        self.read(|browsers| match &browsers.chosen {
            Some(chosen) => browsers.passed.contains_key(chosen),
            None => browsers.automatic || !browsers.passed.is_empty(),
        })
    }

    /// Tests every browser found, and the one picked, now.
    pub fn test_all(&self, monitor: &dyn Monitor) -> Vec<BrowserTested> {
        let mut programs = self.filmer.found();
        if let Some(chosen) = self.chosen()
            && !programs.iter().any(|program| program.path == chosen)
        {
            programs.push(BrowserProgram::at(&chosen));
        }
        let mut tested = Vec::new();
        for program in programs {
            let result = match self.filmer.test(&program.path, monitor) {
                Ok(version) => Ok(version),
                Err(FilmError::CannotRun(failed)) => match failed.into_iter().next() {
                    Some((_, failure)) => Err(failure),
                    None => continue,
                },
                // Told to stop: what was not tested is not known.
                Err(_) => break,
            };
            self.learn(|browsers| match &result {
                Ok(version) => {
                    browsers
                        .passed
                        .insert(program.path.clone(), version.clone());
                }
                Err(_) => {
                    browsers.passed.remove(&program.path);
                }
            });
            tested.push(BrowserTested { program, result });
        }
        self.learn(|browsers| browsers.automatic = !browsers.passed.is_empty());
        tested
    }

    /// Notes what filming says of the browser that filmed.
    fn note<T>(
        &self,
        chosen: Option<PathBuf>,
        filmed: Result<T, FilmError>,
        browser: impl FnOnce(&T) -> String,
    ) -> Result<T, FilmError> {
        match &filmed {
            Ok(filmed) => {
                let version = browser(filmed);
                self.learn(|browsers| match chosen {
                    Some(program) => {
                        browsers.passed.insert(program, version);
                    }
                    None => browsers.automatic = true,
                });
            }
            Err(FilmError::CannotRun(tried)) => self.learn(|browsers| {
                for (program, _) in tried {
                    browsers.passed.remove(&program.path);
                }
                if chosen.is_none() {
                    browsers.automatic = false;
                    browsers.passed.clear();
                }
            }),
            Err(_) => {}
        }
        filmed
    }

    pub(crate) fn stills(
        &self,
        scene: &Scene<'_>,
        times: &[Duration],
        longest: u32,
        monitor: &dyn Monitor,
    ) -> Result<Stills, FilmError> {
        let chosen = self.chosen();
        let taken = self
            .filmer
            .stills(chosen.as_deref(), scene, times, longest, monitor);
        self.note(chosen, taken, |stills| stills.browser.clone())
    }

    pub(crate) fn clip(
        &self,
        scene: &Scene<'_>,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Filmed, FilmError> {
        let chosen = self.chosen();
        let filmed = self.filmer.clip(chosen.as_deref(), scene, sink, monitor);
        self.note(chosen, filmed, |filmed| filmed.browser.clone())
    }
}
