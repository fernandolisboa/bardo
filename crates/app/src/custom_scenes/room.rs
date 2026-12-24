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

/// Whether this computer films custom scenes, as far as Bardo knows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserStanding {
    /// No browser was tested for the choice in force.
    Unknown,
    /// The browsers are being tested, and none had passed before.
    Testing,
    Passes,
    NonePasses,
    /// The one picked by hand did not pass, and another did.
    PickedFails,
}

/// What this run of Bardo saw of the browsers: never kept.
#[derive(Default)]
struct Seen {
    /// The last test of each, `None` before the first.
    tested: Option<Vec<BrowserTested>>,
    /// The browser picked when that test began: it is not tested again by
    /// itself, whatever the test said of it.
    asked: Option<PathBuf>,
    testing: bool,
}

/// The filmer with the computer's browsers. Clones share both.
#[derive(Clone)]
pub struct FilmRoom {
    filmer: Arc<dyn PageFilmer>,
    browsers: Arc<Mutex<Browsers>>,
    seen: Arc<Mutex<Seen>>,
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
            seen: Arc::default(),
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
        read(&self.browsers.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Changes what is kept, and writes it down when it changed.
    fn learn(&self, change: impl FnOnce(&mut Browsers)) {
        let mut browsers = self.browsers.lock().unwrap_or_else(PoisonError::into_inner);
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

    fn seen<T>(&self, with: impl FnOnce(&mut Seen) -> T) -> T {
        with(&mut self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether custom scenes can be filmed here, for whoever offers them.
    pub fn standing(&self) -> BrowserStanding {
        if self.has_passed() {
            return BrowserStanding::Passes;
        }
        let chosen = self.chosen();
        self.seen(|seen| match (&seen.tested, &chosen) {
            _ if seen.testing => BrowserStanding::Testing,
            (None, _) => BrowserStanding::Unknown,
            (Some(tested), Some(chosen))
                if seen.asked.as_ref() != Some(chosen)
                    && !tested.iter().any(|browser| browser.program.path == *chosen) =>
            {
                BrowserStanding::Unknown
            }
            (Some(tested), Some(_)) if tested.iter().any(|b| b.result.is_ok()) => {
                BrowserStanding::PickedFails
            }
            (Some(_), _) => BrowserStanding::NonePasses,
        })
    }

    /// The browsers as last tested in this run; `None` before the first
    /// test.
    pub fn tested(&self) -> Option<Vec<BrowserTested>> {
        self.seen(|seen| seen.tested.clone())
    }

    pub fn is_testing(&self) -> bool {
        self.seen(|seen| seen.testing)
    }

    /// Takes the test for the caller, who runs [`Self::test_all`] next on a
    /// background thread; `false` while another test runs.
    pub fn begin_test(&self) -> bool {
        self.seen(|seen| !std::mem::replace(&mut seen.testing, true))
    }

    /// Tests every browser found, and the one picked, now. Reads the disk
    /// and starts browsers: for a background thread.
    pub fn test_all(&self, monitor: &dyn Monitor) -> Vec<BrowserTested> {
        /// Said over however the test ends.
        struct Over<'a>(&'a FilmRoom);
        impl Drop for Over<'_> {
            fn drop(&mut self) {
                self.0.seen(|seen| seen.testing = false);
            }
        }
        let _over = Over(self);
        let asked = self.chosen();
        let tested = self.test_each(asked.as_deref(), monitor);
        self.seen(|seen| {
            seen.tested = Some(tested.clone());
            seen.asked = asked;
        });
        tested
    }

    fn test_each(&self, chosen: Option<&Path>, monitor: &dyn Monitor) -> Vec<BrowserTested> {
        let mut programs = self.filmer.found();
        if let Some(chosen) = chosen
            && !programs.iter().any(|program| program.path == chosen)
        {
            programs.push(BrowserProgram::at(chosen));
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
            Err(FilmError::CannotRun(tried)) => {
                self.learn(|browsers| {
                    for (program, _) in tried {
                        browsers.passed.remove(&program.path);
                    }
                    if chosen.is_none() {
                        browsers.automatic = false;
                        browsers.passed.clear();
                    }
                });
                // Settings then says the step that failed, not the test
                // that passed before. Before the first test there is nothing
                // to correct: that test is still to run.
                self.seen(|seen| {
                    let Some(tested) = &mut seen.tested else {
                        return;
                    };
                    for (program, failure) in tried {
                        let now = BrowserTested {
                            program: program.clone(),
                            result: Err(failure.clone()),
                        };
                        match tested.iter_mut().find(|b| b.program.path == program.path) {
                            Some(browser) => *browser = now,
                            None => tested.push(now),
                        }
                    }
                });
            }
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
