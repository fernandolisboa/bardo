//! Filming: a page in a tab behind the guards, its clock moved by hand, a
//! picture for each time.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Cursor;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use bardo_domain::{FrameShape, GraphicsColours};
use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, RgbImage};
use serde::Deserialize;
use serde_json::{Value, json};

use super::finding::{self, Finding};
use super::read::Page;
use super::wire::{CallError, PAGE, Stop, Tab, Wire};
use super::{Patience, Undrawable, fonts};
use crate::composed::{composed_room, frame_count, frame_time};
use crate::ffmpeg::{FrameSink, MediaError};

/// How many tabs of one browser film a clip side by side.
pub const TABS: usize = 4;

/// The most animations a page has.
pub const MAX_ANIMATIONS: usize = 200;

/// A clip that would take more than this many times its own length, at the
/// pace of its first frames, cannot be drawn.
pub const PACE: u32 = 10;

/// Everything has settled this long before the scene's end.
pub const SETTLED: Duration = Duration::from_millis(300);

/// Something is on screen by now.
pub const SHOWN_BY: Duration = Duration::from_millis(500);

/// The policy a page is served with: its own styles and Bardo's fonts.
const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; font-src data:; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'; sandbox";

/// What of the computer a page may ask for: nothing.
const PERMISSIONS: &str = "display-capture=(), camera=(), microphone=(), geolocation=(), \
     clipboard-read=(), clipboard-write=(), local-fonts=(), fullscreen=()";

/// What a page is filmed with.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    pub page: &'a Page,
    /// The frame the page was laid out for.
    pub shape: FrameShape,
    /// The colours of the video's graphics.
    pub colours: &'a GraphicsColours,
    /// When each word the page waits for starts, by its slot.
    pub words: &'a BTreeMap<u32, Duration>,
    pub length: Duration,
}

impl Scene<'_> {
    /// What the filmer puts first in the page's head: typefaces, colours,
    /// word times, the head kept off the screen whatever the page's own rules
    /// show, and every animation paused, so that none has run before
    /// its clock is taken.
    fn style(&self) -> String {
        let colours = self.colours;
        let mut style = String::from(fonts::faces());
        let _ = write!(
            style,
            ":root{{--ground:{};--ground2:{};--ink:{};--accent:{};--muted:{};",
            colours.ground,
            colours.ground_end.unwrap_or(colours.ground),
            colours.ink,
            colours.accent,
            colours.muted
        );
        for (word, start) in self.words {
            let _ = write!(style, "--w{word}:{:.3}s;", start.as_secs_f64());
        }
        let _ = write!(
            style,
            "--end:{:.3}s}}head,head *,style,title{{display:none!important}}html{{overflow:hidden!important;font-synthesis:none!important}}\
             *,*::before,*::after{{animation-play-state:paused!important}}",
            self.length.as_secs_f64()
        );
        style
    }
}

/// What keeps a page to itself in its tab, beside the browser's own lack
/// of a network. All of them always, but where one is tried alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guards {
    /// Every request is stopped but the page's own.
    pub intercept: bool,
    /// The page is served with a policy that allows its styles and fonts.
    pub policy: bool,
    /// The page's scripts do not run.
    pub no_scripts: bool,
}

impl Guards {
    pub const ALL: Guards = Guards {
        intercept: true,
        policy: true,
        no_scripts: true,
    };
    pub const NONE: Guards = Guards {
        intercept: false,
        policy: false,
        no_scripts: false,
    };
}

/// Why one attempt at filming ended.
#[derive(Debug)]
pub enum Broke {
    Stopped,
    /// The browser or the page did not answer: who is at fault is found out
    /// after.
    Silent(CallError),
    /// The page is known to be at fault.
    Page(Undrawable),
    Media(MediaError),
}

impl From<CallError> for Broke {
    fn from(error: CallError) -> Broke {
        match error {
            CallError::Stopped => Broke::Stopped,
            error => Broke::Silent(error),
        }
    }
}

impl From<MediaError> for Broke {
    fn from(error: MediaError) -> Broke {
        Broke::Media(error)
    }
}

/// Sends `html` to `tab` behind `guards`, without waiting for it to load.
pub fn send(
    tab: &Tab<'_>,
    html: &str,
    guards: Guards,
    patience: Duration,
    stop: &Stop,
) -> Result<(), CallError> {
    let mut headers = vec![("Content-Type", "text/html; charset=utf-8")];
    if guards.policy {
        headers.push(("Content-Security-Policy", POLICY));
        headers.push(("Permissions-Policy", PERMISSIONS));
    }
    tab.serve(html, &headers);
    // Without the guard, only the page's own address is answered here.
    let pattern = if guards.intercept { "*" } else { PAGE };
    let call = |method, params| tab.call(method, params, patience, stop);
    call("Page.enable", json!({}))?;
    call(
        "Fetch.enable",
        json!({ "patterns": [{ "urlPattern": pattern }] }),
    )?;
    call(
        "Emulation.setScriptExecutionDisabled",
        json!({ "value": guards.no_scripts }),
    )?;
    // A browser may give up the first page it opens for no reason of the
    // page's own (Helium does): it is opened again.
    let mut tries = 0;
    loop {
        tab.forget();
        let went = call("Page.navigate", json!({ "url": PAGE }))?;
        match went["errorText"].as_str() {
            None => break,
            Some("net::ERR_ABORTED") if tries < 4 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            Some(error) => {
                return Err(CallError::Refused {
                    method: "Page.navigate",
                    message: error.to_owned(),
                });
            }
        }
    }
    Ok(())
}

/// Opens `html` in `tab` behind `guards`, and waits for it to load.
pub fn load(
    tab: &Tab<'_>,
    html: &str,
    guards: Guards,
    patience: Duration,
    stop: &Stop,
) -> Result<(), CallError> {
    send(tab, html, guards, patience, stop)?;
    let until = Instant::now() + patience;
    loop {
        tab.loaded(until.saturating_duration_since(Instant::now()), stop)?;
        // It may have been the load of the tab's first, empty page.
        if tab.eval("location.href", patience, stop)? == PAGE {
            return Ok(());
        }
    }
}

/// Every animation held, its clock at zero. The list is kept, because an
/// animation that ended is no longer among the document's. A typeface that
/// does not come is seen in the picture.
const HOLD: &str = "(async () => {
  await Promise.allSettled([...document.fonts].map(font => font.load()));
  globalThis.bardoHeld = document.getAnimations();
  for (const one of bardoHeld) one.pause();
  return bardoHeld.length;
})()";

/// A tab with a scene's page in it, its clock in Bardo's hand.
pub struct Held<'a> {
    tab: Tab<'a>,
    patience: Patience,
}

impl<'a> Held<'a> {
    pub fn open(
        wire: &'a Wire,
        scene: &Scene<'_>,
        patience: &Patience,
        stop: &Stop,
    ) -> Result<Held<'a>, Broke> {
        let tab = wire.tab(patience.answer, stop)?;
        let (width, height) = scene.shape.size();
        tab.call(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
            patience.answer,
            stop,
        )?;
        let html = scene.page.with_style(&scene.style());
        load(&tab, &html, Guards::ALL, patience.answer, stop)?;
        let animations = tab.eval(HOLD, patience.answer, stop)?.as_u64().unwrap_or(0);
        if animations > MAX_ANIMATIONS as u64 {
            return Err(Broke::Page(Undrawable::TooManyAnimations(
                usize::try_from(animations).unwrap_or(usize::MAX),
            )));
        }
        Ok(Held {
            tab,
            patience: *patience,
        })
    }

    pub fn close(self) {
        self.tab.close();
    }

    /// The picture at `time`, as JPEG.
    pub fn frame(&self, time: Duration, stop: &Stop) -> Result<Vec<u8>, Broke> {
        let set = format!(
            "for (const one of bardoHeld) one.currentTime = {}; 0",
            time.as_secs_f64() * 1000.0
        );
        self.insist("Runtime.evaluate", json!({ "expression": set }), stop)?;
        let params = json!({ "format": "jpeg", "quality": 95, "optimizeForSpeed": true });
        let answer = self.insist("Page.captureScreenshot", params, stop)?;
        answer["data"]
            .as_str()
            .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
            .ok_or(Broke::Silent(CallError::NoAnswer("Page.captureScreenshot")))
    }

    /// A call for a picture, made once more when it is not answered: a tab
    /// beside others now and then never answers the first.
    fn insist(&self, method: &'static str, params: Value, stop: &Stop) -> Result<Value, CallError> {
        match self
            .tab
            .call(method, params.clone(), self.patience.picture, stop)
        {
            // Longer this time: the first may still be under way.
            Err(CallError::NoAnswer(_)) if !self.tab.crashed() => {
                self.tab
                    .call(method, params, self.patience.picture * 2, stop)
            }
            Err(CallError::NoAnswer(_)) => Err(CallError::PageGone),
            answer => answer,
        }
    }

    /// The free checks that read the page's layout, once it has settled.
    pub fn findings(&self, scene: &Scene<'_>, stop: &Stop) -> Result<Vec<Finding>, Broke> {
        #[derive(Deserialize)]
        struct Checked {
            findings: Vec<Finding>,
            holders: Vec<usize>,
        }
        let settled = scene.length.saturating_sub(SETTLED);
        self.frame(settled, stop)?;
        let room = composed_room(scene.shape);
        let checked = self.tab.eval(
            &format!(
                "({})(bardoHeld,{},{},{},{},{})",
                include_str!("page.js"),
                room.x,
                room.y,
                room.x + room.width,
                room.y + room.height,
                settled.as_secs_f64() * 1000.0
            ),
            self.patience.answer,
            stop,
        )?;
        let checked: Checked =
            serde_json::from_value(checked).map_err(|_| CallError::NoAnswer("Runtime.evaluate"))?;
        let mut findings: Vec<Finding> = Vec::new();
        let mut add = |finding: Finding| {
            let finding = finding.short();
            if !findings.contains(&finding) {
                findings.push(finding);
            }
        };
        checked.findings.into_iter().for_each(&mut add);
        let call = |method, params| self.tab.call(method, params, self.patience.answer, stop);
        call("DOM.enable", json!({}))?;
        call("CSS.enable", json!({}))?;
        let root = call("DOM.getDocument", json!({ "depth": 0 }))?;
        let nodes = call(
            "DOM.querySelectorAll",
            json!({ "nodeId": root["root"]["nodeId"], "selector": "body, body *" }),
        )?;
        for holder in checked.holders {
            let Some(node) = nodes["nodeIds"].get(holder) else {
                continue;
            };
            let used = call("CSS.getPlatformFontsForNode", json!({ "nodeId": node }))?;
            for font in used["fonts"].as_array().into_iter().flatten() {
                if font["isCustomFont"] != Value::Bool(true) {
                    add(Finding::Typeface {
                        family: font["familyName"].as_str().unwrap_or("?").to_owned(),
                    });
                }
            }
        }
        Ok(findings)
    }
}

/// A frame at a time of the scene, its longest side cut down to what was
/// asked, as JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Still {
    pub at: Duration,
    pub jpeg: Vec<u8>,
}

/// The six times a frame check looks at: 10%, 30%, 50%, 70%, 86% and 98% of
/// the scene, the first never later than 0.5 s.
pub fn check_times(length: Duration) -> [Duration; 6] {
    [0.10, 0.30, 0.50, 0.70, 0.86, 0.98].map(|share| {
        let at = length.mul_f64(share);
        if share < 0.2 { at.min(SHOWN_BY) } else { at }
    })
}

pub fn decode(jpeg: &[u8]) -> Result<RgbImage, Broke> {
    image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg)
        .map(|picture| picture.to_rgb8())
        .map_err(|_| Broke::Silent(CallError::NoAnswer("Page.captureScreenshot")))
}

fn scaled(frame: &RgbImage, longest: u32) -> Result<Vec<u8>, Broke> {
    let (width, height) = frame.dimensions();
    let side = width.max(height);
    let cut = |length: u32| {
        u32::try_from(u64::from(length) * u64::from(longest) / u64::from(side))
            .unwrap_or(longest)
            .max(1)
    };
    let small = if side > longest {
        &image::imageops::thumbnail(frame, cut(width), cut(height))
    } else {
        frame
    };
    let mut jpeg = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(small)
        .map_err(|error| Broke::Media(MediaError::Io(std::io::Error::other(error))))?;
    Ok(jpeg.into_inner())
}

/// Frames of `scene` at `times`, in the order they play, and what the free
/// checks find.
pub fn stills(
    wire: &Wire,
    scene: &Scene<'_>,
    times: &[Duration],
    longest: u32,
    patience: &Patience,
    stop: &Stop,
) -> Result<(Vec<Still>, Vec<Finding>), Broke> {
    let held = Held::open(wire, scene, patience, stop)?;
    let limit = scene.length * PACE;
    let frames = frame_count(scene.length) as u32;
    // The first picture of a page also pays for its fonts and first layout,
    // so it is no measure of the others.
    held.frame(Duration::ZERO, stop)?;
    let mut spent = Duration::ZERO;
    let mut taken = Vec::new();
    for at in times {
        let asked = Instant::now();
        let jpeg = held.frame(*at, stop)?;
        spent += asked.elapsed();
        // Known as soon as the frames so far take what all may.
        let least = spent * frames / times.len() as u32;
        if least > limit {
            return Err(Broke::Page(Undrawable::TooSlow {
                would_take: spent * frames / (taken.len() as u32 + 1),
                limit,
            }));
        }
        taken.push((*at, jpeg));
    }
    let mut findings = held.findings(scene, stop)?;
    let mut stills = Vec::new();
    for (index, (at, jpeg)) in taken.into_iter().enumerate() {
        let frame = decode(&jpeg)?;
        if index == 0 && at <= SHOWN_BY && finding::is_empty(&frame) {
            findings.insert(0, Finding::EmptyStart);
        }
        stills.push(Still {
            at,
            jpeg: scaled(&frame, longest)?,
        });
    }
    held.close();
    Ok((stills, findings))
}

/// Films the whole of `scene` into `sink`, dealt among tabs, and gives what
/// the free checks find. `written` is told of each frame that went in.
pub fn clip(
    wire: &Wire,
    scene: &Scene<'_>,
    mut sink: Box<dyn FrameSink>,
    written: &dyn Fn(),
    patience: &Patience,
    stop: &Stop,
) -> Result<Vec<Finding>, Broke> {
    let frames = frame_count(scene.length);
    let tabs = TABS.min(frames);
    let mut held = Vec::new();
    for _ in 0..tabs {
        held.push(Held::open(wire, scene, patience, stop)?);
    }
    let started = Instant::now();
    // Twice what its first frames may promise.
    let limit = scene.length * PACE * 2;
    let early = (0..frames)
        .take_while(|&index| frame_time(index) <= SHOWN_BY)
        .last()
        .unwrap_or(0);
    let mut empty = false;
    let filmed = std::thread::scope(|threads| -> Result<(), Broke> {
        let mut queues = Vec::new();
        for (index, tab) in held.iter_mut().enumerate() {
            // A few frames ahead of the encoder, never the whole clip.
            let (send, receive) = mpsc::sync_channel(2);
            queues.push(receive);
            let film = move || {
                for at in (index..frames).step_by(tabs) {
                    let taken = tab.frame(frame_time(at), stop);
                    let failed = taken.is_err();
                    if send.send(taken).is_err() || failed {
                        return;
                    }
                }
            };
            threads.spawn(film);
        }
        let filmed = (|| {
            for at in 0..frames {
                let frame = queues[at % tabs]
                    .recv()
                    .map_err(|_| Broke::Silent(CallError::Gone))??;
                if at == early {
                    empty = finding::is_empty(&decode(&frame)?);
                }
                sink.write(&frame)?;
                written();
                if started.elapsed() > limit {
                    return Err(Broke::Page(Undrawable::TooSlow {
                        would_take: started.elapsed() * frames as u32 / (at as u32 + 1),
                        limit,
                    }));
                }
            }
            Ok(())
        })();
        if filmed.is_err() {
            // Ends the calls the other tabs wait for.
            wire.hang_up();
        }
        filmed
    });
    filmed?;
    let mut findings = held[0].findings(scene, stop)?;
    if empty {
        findings.insert(0, Finding::EmptyStart);
    }
    sink.finish()?;
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_look_is_never_later_than_half_a_second() {
        let of = |seconds: u64| check_times(Duration::from_secs(seconds));
        assert_eq!(of(3)[0], Duration::from_millis(300));
        assert_eq!(of(12)[0], Duration::from_millis(500));
        assert_eq!(of(10)[5], Duration::from_millis(9_800));
        assert!(of(4).windows(2).all(|pair| pair[0] < pair[1]));
    }
}
