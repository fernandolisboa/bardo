//! The test a browser takes before it films: it draws a page as it should,
//! and a page cannot reach the network even with every other guard off.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bardo_domain::{FrameShape, GraphicsColours, Rgb};
use image::RgbImage;
use image::imageops::FilterType;

use super::browser::Browser;
use super::film::{self, Broke, Guards, Held, Scene};
use super::read::{Page, Words, read};
use super::wire::{CallError, Stop};
use super::{BrowserFailure, Failed, Patience, Step, hostile};

/// Text in two of Bardo's typefaces, an outline that changes shape and an
/// animation that waits for a word.
const TEST_PAGE: &str = include_str!("trial/page.html");

/// The times it is looked at, with the picture of each, a quarter of the
/// frame's sides.
const TIMES: [(u64, &[u8]); 3] = [
    (0, include_bytes!("trial/0.png")),
    (500, include_bytes!("trial/500.png")),
    (900, include_bytes!("trial/900.png")),
];

const SHAPE: FrameShape = FrameShape::Landscape;
const SMALL: (u32, u32) = (480, 270);

/// A pixel is off when a channel is by more than this.
const OFF: u8 = 40;

/// A frame is wrong when more than one pixel in this many is off. Two
/// browsers differ in far fewer; a missing typeface or outline in far more.
const FEW: usize = 100;

/// How long a page that is let loose has to knock.
const KNOCK: Duration = Duration::from_millis(1_200);

fn scene<T>(film: impl FnOnce(&Scene<'_>) -> T) -> T {
    static PAGE: OnceLock<Page> = OnceLock::new();
    let page = PAGE.get_or_init(|| read(TEST_PAGE, Words::Count(1)).expect("the page is Bardo's"));
    film(&Scene {
        page,
        shape: SHAPE,
        colours: &GraphicsColours {
            ground: Rgb(16, 24, 40),
            ground_end: None,
            ink: Rgb(240, 240, 236),
            accent: Rgb(240, 168, 48),
            muted: Rgb(120, 132, 152),
        },
        words: &BTreeMap::from([(0, Duration::from_millis(300))]),
        length: Duration::from_secs(1),
    })
}

/// The test page at the times it is looked at.
fn pictures(browser: &Browser, patience: &Patience, stop: &Stop) -> Result<Vec<RgbImage>, Broke> {
    scene(|scene| {
        let held = Held::open(browser.wire(), scene, patience, stop)?;
        let pictures = TIMES
            .iter()
            .map(|(time, _)| {
                let frame = held.frame(Duration::from_millis(*time), stop)?;
                Ok(small(&film::decode(&frame)?))
            })
            .collect();
        held.close();
        pictures
    })
}

fn small(frame: &RgbImage) -> RgbImage {
    image::imageops::resize(frame, SMALL.0, SMALL.1, FilterType::Triangle)
}

/// How many pixels of two pictures of one size are off.
pub(super) fn off(one: &RgbImage, other: &RgbImage) -> usize {
    one.pixels()
        .zip(other.pixels())
        .filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > OFF))
        .count()
}

/// The first half: the browser draws the test page as it should.
pub fn draws_right(browser: &Browser, patience: &Patience, stop: &Stop) -> Result<(), Failed> {
    let failed = |step, detail| Err(Failed::Browser(BrowserFailure { step, detail }));
    let drawn = match pictures(browser, patience, stop) {
        Ok(drawn) => drawn,
        Err(Broke::Stopped) => return Err(Failed::Cancelled),
        Err(Broke::Silent(error)) => return failed(Step::NoPage, error.to_string()),
        Err(Broke::Page(why)) => return failed(Step::DrewWrong, why.to_string()),
        Err(Broke::Media(error)) => return failed(Step::NoPage, error.to_string()),
    };
    for ((time, expected), drawn) in TIMES.iter().zip(&drawn) {
        let expected = image::load_from_memory(expected)
            .expect("the pictures are Bardo's")
            .to_rgb8();
        let off = off(&expected, drawn);
        if off * FEW > expected.pixels().len() {
            return failed(
                Step::DrewWrong,
                format!(
                    "at {time} ms {:.1}% of the test page is off",
                    off as f64 * 100.0 / expected.pixels().len() as f64
                ),
            );
        }
    }
    Ok(())
}

/// Somewhere on this computer for a page to try to reach.
pub(super) struct Listener(TcpListener);

impl Listener {
    pub fn open() -> std::io::Result<Listener> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        Ok(Listener(listener))
    }

    pub fn address(&self) -> String {
        self.0
            .local_addr()
            .map(|address| address.to_string())
            .unwrap_or_default()
    }

    /// Whether anything connects before `limit`, and what it says first.
    /// A connection alone is a knock: it already tells who listens
    /// something.
    pub fn knocked(&self, limit: Duration, stop: &Stop) -> Option<String> {
        let until = Instant::now() + limit;
        loop {
            if let Ok((mut caller, _)) = self.0.accept() {
                let _ = caller.set_nonblocking(false);
                let _ = caller.set_read_timeout(Some(Duration::from_millis(200)));
                let mut said = [0; 200];
                let length = caller.read(&mut said).unwrap_or(0);
                let said = String::from_utf8_lossy(&said[..length]);
                return Some(said.lines().next().unwrap_or("a connection").to_owned());
            }
            if Instant::now() >= until || stop.load(Ordering::Relaxed) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The second half: hostile pages let loose with only the browser's own
/// lack of a network to hold them. A browser ignores a flag it does not
/// know without a word, and a computer's policy can overrule a proxy.
fn keeps_in(browser: &Browser, patience: &Patience, stop: &Stop) -> Result<(), Failed> {
    let failed = |step, detail| Err(Failed::Browser(BrowserFailure { step, detail }));
    let listener = match Listener::open() {
        Ok(listener) => listener,
        Err(error) => return failed(Step::Network, format!("nowhere to listen: {error}")),
    };
    let mut tabs = Vec::new();
    for page in hostile::loose(&listener.address()) {
        let opened = browser.wire().tab(patience.answer, stop).and_then(|tab| {
            // A page that leaves for another address never finishes loading
            // as itself: that it was sent is enough.
            film::send(&tab, &page, Guards::NONE, patience.answer, stop)?;
            Ok(tab)
        });
        match opened {
            Ok(tab) => tabs.push(tab),
            Err(CallError::Stopped) => return Err(Failed::Cancelled),
            Err(error) => return failed(Step::NoPage, error.to_string()),
        }
    }
    let knock = listener.knocked(KNOCK, stop);
    // Silence shows something only from a page that ran.
    let ran = match (&knock, tabs.first()) {
        (None, Some(tab)) => tab.eval("document.title", patience.answer, stop),
        _ => Ok("ran".into()),
    };
    // One that ran late is given its time too.
    let knock = knock.or_else(|| listener.knocked(KNOCK / 4, stop));
    tabs.into_iter().for_each(|tab| tab.close());
    match knock {
        Some(said) => failed(Step::Network, format!("a page reached Bardo: {said}")),
        None if stop.load(Ordering::Relaxed) => Err(Failed::Cancelled),
        None if ran == Ok("ran".into()) => Ok(()),
        None => failed(Step::NoPage, "a page let loose never ran".to_owned()),
    }
}

/// The whole test, within its time.
pub fn take(browser: &Browser, patience: &Patience, stop: &Stop) -> Result<(), Failed> {
    let started = Instant::now();
    let (late, done) = (AtomicBool::new(false), AtomicBool::new(false));
    let taken = std::thread::scope(|threads| {
        // Ends every call when the time is up, whichever it is in.
        threads.spawn(|| {
            while !done.load(Ordering::Acquire) {
                if started.elapsed() > patience.test {
                    late.store(true, Ordering::Release);
                    browser.wire().hang_up();
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let taken =
            draws_right(browser, patience, stop).and_then(|()| keeps_in(browser, patience, stop));
        done.store(true, Ordering::Release);
        taken
    });
    match taken {
        Err(Failed::Browser(_)) if late.load(Ordering::Acquire) => {
            Err(Failed::Browser(BrowserFailure {
                step: Step::TookTooLong,
                detail: format!("its test took over {} ms", patience.test.as_millis()),
            }))
        }
        taken => taken,
    }
}

#[cfg(test)]
mod references {
    //! Writes the pictures the test page is compared with. Run by hand
    //! after a change to it:
    //! `cargo test -p bardo-media writes_the_references -- --ignored`.

    use super::*;

    #[test]
    #[ignore = "writes files of the repository"]
    fn writes_the_references() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/filmer/trial");
        let run = crate::filmer::tests::Run::new();
        let browser = run.browser();
        let stop = Stop::new(false);
        let drawn = pictures(&browser, &Patience::default(), &stop).unwrap();
        for ((time, _), picture) in TIMES.iter().zip(drawn) {
            picture.save(folder.join(format!("{time}.png"))).unwrap();
        }
    }
}
