//! Films a custom scene (#740, ADR-0066): a page a text model wrote, read
//! and written out again by Bardo ([`read`]), drawn frame by frame in a
//! browser already on the computer ([`Filmer`]).
//!
//! The page is hostile. The reading is the first wall; then the browser has
//! no network, every request of a page is stopped, a policy allows it only
//! its own styles and Bardo's fonts, and its scripts are off. The browser
//! runs in its own sandbox with an empty profile, is driven over pipes, with
//! no port another program could find, and is ended with everything it started when
//! the job ends in any way.

mod browser;
mod browsers;
mod film;
mod finding;
pub mod fonts;
mod hostile;
pub mod read;
#[cfg(test)]
mod tests;
mod trial;
mod wire;

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;

pub use browsers::{BrowserProgram, found};
pub use film::{MAX_ANIMATIONS, PACE, SETTLED, SHOWN_BY, Scene, Still, TABS, check_times};
pub use finding::Finding;

use browser::{Browser, StartError};
use film::Broke;
use wire::{CallError, Stop};

use crate::composed::frame_count;
use crate::ffmpeg::{FrameSink, MediaError, Monitor};

/// How long the parts of filming may take. The defaults are the product's;
/// tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// The first start of a browser: an update may be waiting for it.
    pub first_start: Duration,
    pub start: Duration,
    /// The whole test of a browser once it has started.
    pub test: Duration,
    /// One picture, before it is asked for once more.
    pub picture: Duration,
    /// Any other call.
    pub answer: Duration,
}

impl Default for Patience {
    fn default() -> Patience {
        Patience {
            first_start: Duration::from_secs(60),
            start: Duration::from_secs(20),
            test: Duration::from_secs(20),
            picture: Duration::from_secs(5),
            answer: Duration::from_secs(20),
        }
    }
}

/// The step of its test, or of filming, a browser failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// It did not start, or ended at once. A sandbox that cannot start is
    /// this one: Bardo never turns the sandbox off to get through.
    Start,
    /// It started and does not answer on its control channel: a policy of
    /// the computer may forbid remote debugging.
    Control,
    /// It opened no page that answers.
    NoPage,
    DrewWrong,
    /// A page got out with only the browser's own lack of a network on.
    Network,
    TookTooLong,
    /// Opera, which loses an animated outline now and then.
    LeftOut,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Step::Start => "did not start",
            Step::Control => "did not open its control channel",
            Step::NoPage => "opened no page that answers",
            Step::DrewWrong => "drew the page wrong",
            Step::Network => "could not be kept off the network",
            Step::TookTooLong => "took too long",
            Step::LeftOut => "is left out",
        })
    }
}

/// Why a browser may not film.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{step} ({detail})")]
pub struct BrowserFailure {
    pub step: Step,
    /// More on it in English, for the log.
    pub detail: String,
}

/// Why a page cannot be drawn: the scene code's own fault.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Undrawable {
    #[error("the page has {0} animations; at most {MAX_ANIMATIONS} are allowed")]
    TooManyAnimations(usize),
    #[error(
        "the page is too heavy to draw: its clip would take {} s, and at most {} s is allowed; \
         use fewer or smaller filters, blend modes and shapes",
        .would_take.as_secs(), .limit.as_secs()
    )]
    TooSlow {
        would_take: Duration,
        limit: Duration,
    },
    #[error("the browser could not finish drawing the page; it is too heavy")]
    NoPicture,
    #[error("the page made the browser end; it is too heavy")]
    EndsTheBrowser,
}

/// Why nothing was filmed. [`FilmError::CannotBeDrawn`] and
/// [`FilmError::CannotRun`] are a maker's two failures: the first is the
/// page's fault, the second is not.
#[derive(Debug, thiserror::Error)]
pub enum FilmError {
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    CannotBeDrawn(Undrawable),
    /// No browser that may film: each one tried with why, or none found.
    #[error("no browser on this computer can film: {}", list(.0))]
    CannotRun(Vec<(BrowserProgram, BrowserFailure)>),
    #[error("the page waits for word {0}, which has no time")]
    NoTime(u32),
    #[error(transparent)]
    Media(#[from] MediaError),
}

fn list(tried: &[(BrowserProgram, BrowserFailure)]) -> String {
    if tried.is_empty() {
        return "none was found".to_owned();
    }
    let each: Vec<String> = tried
        .iter()
        .map(|(browser, failure)| format!("{} {failure}", browser.name))
        .collect();
    each.join("; ")
}

/// Which browser films.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice<'a> {
    /// The first found that passes its test; the next one when it fails.
    Automatic,
    /// The user's: never swapped for another.
    Program(&'a Path),
}

/// Frames of a page with what the free checks found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stills {
    pub stills: Vec<Still>,
    pub findings: Vec<Finding>,
    /// Name and version of the browser that filmed: `Edg/159.0.4012.5`.
    pub browser: String,
}

/// A clip filmed whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filmed {
    pub findings: Vec<Finding>,
    pub browser: String,
}

/// Gives a clip its encoder: called again when filming starts over.
pub type SinkMaker<'a> = &'a (dyn Fn() -> Result<Box<dyn FrameSink>, MediaError> + Sync);

/// What this run of Bardo knows of a browser.
type Known = Result<String, BrowserFailure>;

/// Films pages, one browser at a time.
pub struct Filmer {
    profiles: PathBuf,
    patience: Patience,
    /// Held while a browser is under way.
    busy: Mutex<()>,
    known: Mutex<HashMap<PathBuf, Known>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why one browser did not do the work.
enum Failed {
    Cancelled,
    Browser(BrowserFailure),
    Page(Undrawable),
    Media(MediaError),
}

impl From<StartError> for Failed {
    fn from(error: StartError) -> Failed {
        match error {
            StartError::Stopped => Failed::Cancelled,
            StartError::Failed(failure) => Failed::Browser(failure),
        }
    }
}

impl Filmer {
    /// A filmer whose browsers keep their throwaway profiles in `profiles`,
    /// a folder of its own. What a Bardo that was killed left there is
    /// removed.
    pub fn new(profiles: PathBuf) -> Filmer {
        Filmer::with_patience(profiles, Patience::default())
    }

    #[doc(hidden)]
    pub fn with_patience(profiles: PathBuf, patience: Patience) -> Filmer {
        browser::sweep(&profiles);
        Filmer {
            profiles,
            patience,
            busy: Mutex::new(()),
            known: Mutex::default(),
        }
    }

    /// Tests a browser now, whatever is known of it, and gives its name and
    /// version.
    pub fn test(&self, program: &Path, monitor: &dyn Monitor) -> Result<String, FilmError> {
        watched(monitor, |stop, _| {
            let _busy = self.turn(stop)?;
            self.tried(program, stop).map_err(|failed| match failed {
                Failed::Browser(failure) => {
                    FilmError::CannotRun(vec![(BrowserProgram::at(program), failure)])
                }
                Failed::Cancelled => FilmError::Cancelled,
                Failed::Page(why) => FilmError::CannotBeDrawn(why),
                Failed::Media(error) => FilmError::Media(error),
            })
        })
    }

    /// Frames of `scene` at `times`, given in the order they play, each at
    /// most `longest` pixels on its longest side.
    pub fn stills(
        &self,
        choice: Choice<'_>,
        scene: &Scene<'_>,
        times: &[Duration],
        longest: u32,
        monitor: &dyn Monitor,
    ) -> Result<Stills, FilmError> {
        timed(scene)?;
        watched(monitor, |stop, _| {
            let ((stills, findings), browser) = self.with_browser(choice, stop, &|browser| {
                film::stills(browser.wire(), scene, times, longest, &self.patience, stop)
            })?;
            Ok(Stills {
                stills,
                findings,
                browser,
            })
        })
    }

    /// Films the whole of `scene` into the encoder `sink` makes. On any
    /// failure the encoder is dropped, which leaves no file.
    pub fn clip(
        &self,
        choice: Choice<'_>,
        scene: &Scene<'_>,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Filmed, FilmError> {
        timed(scene)?;
        let frames = frame_count(scene.length) as f32;
        watched(monitor, |stop, progress| {
            let (findings, browser) = self.with_browser(choice, stop, &|browser| {
                let written = AtomicU32::new(0);
                film::clip(
                    browser.wire(),
                    scene,
                    sink()?,
                    &|| {
                        let written = written.fetch_add(1, Ordering::Relaxed) + 1;
                        // Never back, when filming starts over: the bits of
                        // positive numbers are in their order.
                        progress.fetch_max((written as f32 / frames).to_bits(), Ordering::Relaxed);
                    },
                    &self.patience,
                    stop,
                )
            })?;
            Ok(Filmed { findings, browser })
        })
    }

    /// Waits for the browser before this one to end.
    fn turn(&self, stop: &Stop) -> Result<MutexGuard<'_, ()>, FilmError> {
        loop {
            match self.busy.try_lock() {
                Ok(turn) => return Ok(turn),
                Err(TryLockError::Poisoned(turn)) => return Ok(turn.into_inner()),
                Err(TryLockError::WouldBlock) if stop.load(Ordering::Relaxed) => {
                    return Err(FilmError::Cancelled);
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    /// Does `work` in the browser of `choice`.
    fn with_browser<T>(
        &self,
        choice: Choice<'_>,
        stop: &Stop,
        work: &dyn Fn(&Browser) -> Result<T, Broke>,
    ) -> Result<(T, String), FilmError> {
        let programs = match choice {
            Choice::Program(path) => vec![BrowserProgram::at(path)],
            Choice::Automatic => found(),
        };
        self.with_first_of(programs, stop, work)
    }

    /// Does `work` in the first of `programs` that can film. One that failed
    /// earlier is tried again only when no other can.
    fn with_first_of<T>(
        &self,
        mut programs: Vec<BrowserProgram>,
        stop: &Stop,
        work: &dyn Fn(&Browser) -> Result<T, Broke>,
    ) -> Result<(T, String), FilmError> {
        let _busy = self.turn(stop)?;
        {
            let known = lock(&self.known);
            programs.sort_by_key(|program| matches!(known.get(&program.path), Some(Err(_))));
        }
        let mut tried = Vec::new();
        for program in programs {
            match self.work_in(&program.path, stop, work) {
                Ok(done) => return Ok(done),
                Err(Failed::Browser(failure)) => tried.push((program, failure)),
                Err(Failed::Cancelled) => return Err(FilmError::Cancelled),
                Err(Failed::Page(why)) => return Err(FilmError::CannotBeDrawn(why)),
                Err(Failed::Media(error)) => return Err(FilmError::Media(error)),
            }
        }
        Err(FilmError::CannotRun(tried))
    }

    /// `work` in one browser, begun again in a new one when it breaks. The
    /// second time, the same program films the test page alone: if that
    /// comes, the page is at fault.
    fn work_in<T>(
        &self,
        program: &Path,
        stop: &Stop,
        work: &dyn Fn(&Browser) -> Result<T, Broke>,
    ) -> Result<(T, String), Failed> {
        let mut broke = CallError::Gone;
        for _ in 0..2 {
            let mut browser = self.passed(program, stop)?;
            match work(&browser) {
                Ok(done) => return Ok((done, browser.version.clone())),
                Err(error) => {
                    browser.give_up();
                    match error {
                        Broke::Stopped => return Err(Failed::Cancelled),
                        Broke::Page(why) => return Err(Failed::Page(why)),
                        Broke::Media(MediaError::Cancelled) => return Err(Failed::Cancelled),
                        Broke::Media(error) => return Err(Failed::Media(error)),
                        Broke::Silent(error) => broke = error,
                    }
                }
            }
        }
        let filmed = self.started(program, stop).and_then(|browser| {
            trial::draws_right(&browser, &self.patience, stop)?;
            Ok(())
        });
        match filmed {
            Ok(()) => Err(Failed::Page(match broke {
                CallError::Gone | CallError::PageGone => Undrawable::EndsTheBrowser,
                _ => Undrawable::NoPicture,
            })),
            Err(Failed::Browser(failure)) => {
                self.learn(program, Err(failure.clone()));
                Err(Failed::Browser(failure))
            }
            Err(failed) => Err(failed),
        }
    }

    /// A new browser of a program whose test this version of it passed in
    /// this run of Bardo: tested first when it did not.
    fn passed(&self, program: &Path, stop: &Stop) -> Result<Browser, Failed> {
        let known = lock(&self.known).get(program).cloned();
        if let Some(Ok(version)) = known {
            let browser = self.started(program, stop)?;
            if browser.version == version {
                return Ok(browser);
            }
        }
        let version = self.tried(program, stop)?;
        let browser = self.started(program, stop)?;
        if browser.version == version {
            return Ok(browser);
        }
        // Updated between the two: never filmed with untested.
        Err(Failed::Browser(BrowserFailure {
            step: Step::Start,
            detail: "it was updated while it was tested".to_owned(),
        }))
    }

    fn started(&self, program: &Path, stop: &Stop) -> Result<Browser, Failed> {
        let patience = if lock(&self.known).contains_key(program) {
            self.patience.start
        } else {
            self.patience.first_start
        };
        let started = Browser::start(program, &self.profiles, patience, stop);
        if let Err(StartError::Failed(failure)) = &started {
            self.learn(program, Err(failure.clone()));
        }
        Ok(started?)
    }

    fn learn(&self, program: &Path, known: Known) {
        lock(&self.known).insert(program.to_owned(), known);
    }

    /// The whole test of a program, its result kept.
    fn tried(&self, program: &Path, stop: &Stop) -> Result<String, Failed> {
        let left_out = |detail: &str| BrowserFailure {
            step: Step::LeftOut,
            detail: detail.to_owned(),
        };
        let tried = if browsers::is_opera(program) {
            Err(Failed::Browser(left_out("Opera, by its name")))
        } else {
            self.started(program, stop).and_then(|browser| {
                if browsers::is_opera_agent(&browser.agent) {
                    return Err(Failed::Browser(left_out("Opera, by its user agent")));
                }
                trial::take(&browser, &self.patience, stop)?;
                Ok(browser.version.clone())
            })
        };
        match &tried {
            Ok(version) => self.learn(program, Ok(version.clone())),
            Err(Failed::Browser(failure)) => self.learn(program, Err(failure.clone())),
            Err(_) => {}
        }
        tried
    }
}

/// Every slot of the page has a time: one without would show its element
/// from the start.
fn timed(scene: &Scene<'_>) -> Result<(), FilmError> {
    match scene
        .page
        .slots()
        .iter()
        .find(|slot| !scene.words.contains_key(slot))
    {
        Some(slot) => Err(FilmError::NoTime(*slot)),
        None => Ok(()),
    }
}

/// Runs `work` on a thread of its own while this one asks `monitor`
/// whether to stop and tells it the share done, which `work` leaves as the
/// bits of an `f32`.
fn watched<T: Send>(
    monitor: &dyn Monitor,
    work: impl FnOnce(&Stop, &AtomicU32) -> Result<T, FilmError> + Send,
) -> Result<T, FilmError> {
    let stop = AtomicBool::new(false);
    let progress = AtomicU32::new(0);
    std::thread::scope(|threads| {
        let working = threads.spawn(|| work(&stop, &progress));
        let mut told = 0;
        while !working.is_finished() {
            if monitor.should_stop() {
                stop.store(true, Ordering::Relaxed);
            }
            let share = progress.load(Ordering::Relaxed);
            if share != told {
                told = share;
                monitor.progress(f32::from_bits(share));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        working
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}
