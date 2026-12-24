//! A filmer with no browser, for tests.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_media::ffmpeg::Monitor;
use bardo_media::filmer::{
    BrowserFailure, BrowserProgram, FilmError, Filmed, Finding, Scene, SinkMaker, Step, Still,
    Stills, Undrawable,
};

use super::{FilmRoom, PageFilmer};

/// The browser it says it films with.
pub(crate) const BROWSER: &str = "Edg/159.0.4012.5";

fn edge() -> BrowserProgram {
    BrowserProgram {
        name: "Edge".to_owned(),
        path: PathBuf::from("edge"),
    }
}

/// The one browser there is does not start.
fn no_browser() -> FilmError {
    let failure = BrowserFailure {
        step: Step::Start,
        detail: "it did not start".to_owned(),
    };
    FilmError::CannotRun(vec![(edge(), failure)])
}

/// A page it was given: what a browser would have got.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FilmedPage {
    pub page: String,
    pub words: Vec<(u32, Duration)>,
    pub length: Duration,
    pub accent: String,
    /// The whole clip, not its frames.
    pub clip: bool,
}

#[derive(Default)]
pub(crate) struct FakeFilmer {
    pub filmed: Mutex<Vec<FilmedPage>>,
    /// No browser on the computer films.
    pub no_browser: Mutex<bool>,
    /// One films the frames, and is gone for the clip.
    pub no_browser_for_clips: Mutex<bool>,
    /// Frames come, and the clip is too slow for the computer.
    pub slow_clip: Mutex<bool>,
    /// What the free checks find.
    pub findings: Mutex<Vec<Finding>>,
}

impl FakeFilmer {
    fn take(&self, scene: &Scene<'_>, clip: bool, monitor: &dyn Monitor) -> Result<(), FilmError> {
        if monitor.should_stop() {
            return Err(FilmError::Cancelled);
        }
        let gone = clip && *self.no_browser_for_clips.lock().unwrap();
        if gone || *self.no_browser.lock().unwrap() {
            return Err(no_browser());
        }
        self.filmed.lock().unwrap().push(FilmedPage {
            page: scene.page.text(),
            words: scene.words.iter().map(|(slot, at)| (*slot, *at)).collect(),
            length: scene.length,
            accent: scene.colours.accent.to_string(),
            clip,
        });
        if clip && *self.slow_clip.lock().unwrap() {
            return Err(FilmError::CannotBeDrawn(Undrawable::TooSlow {
                would_take: Duration::from_secs(900),
                limit: Duration::from_secs(300),
            }));
        }
        Ok(())
    }

    /// How many clips it filmed.
    pub(crate) fn clips(&self) -> usize {
        self.filmed
            .lock()
            .unwrap()
            .iter()
            .filter(|page| page.clip)
            .count()
    }
}

impl PageFilmer for FakeFilmer {
    fn stills(
        &self,
        _: Option<&Path>,
        scene: &Scene<'_>,
        times: &[Duration],
        _: u32,
        monitor: &dyn Monitor,
    ) -> Result<Stills, FilmError> {
        self.take(scene, false, monitor)?;
        Ok(Stills {
            stills: times
                .iter()
                .map(|at| Still {
                    at: *at,
                    jpeg: format!("a frame at {} ms", at.as_millis()).into_bytes(),
                })
                .collect(),
            findings: self.findings.lock().unwrap().clone(),
            browser: BROWSER.to_owned(),
        })
    }

    fn clip(
        &self,
        _: Option<&Path>,
        scene: &Scene<'_>,
        sink: SinkMaker<'_>,
        monitor: &dyn Monitor,
    ) -> Result<Filmed, FilmError> {
        self.take(scene, true, monitor)?;
        let mut sink = sink()?;
        sink.write(b"a whole frame")?;
        sink.finish()?;
        Ok(Filmed {
            findings: self.findings.lock().unwrap().clone(),
            browser: BROWSER.to_owned(),
        })
    }

    fn test(&self, _: &Path, _: &dyn Monitor) -> Result<String, FilmError> {
        match *self.no_browser.lock().unwrap() {
            true => Err(no_browser()),
            false => Ok(BROWSER.to_owned()),
        }
    }

    fn found(&self) -> Vec<BrowserProgram> {
        vec![edge()]
    }
}

/// A room with `filmer` in it and nothing kept of the browsers.
pub(crate) fn room(filmer: &Arc<FakeFilmer>) -> FilmRoom {
    FilmRoom::new(Arc::clone(filmer) as _, None)
}
