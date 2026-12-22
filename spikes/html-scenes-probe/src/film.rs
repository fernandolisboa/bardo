//! Filming a page: the clock is moved by hand, one frame at a time.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::Context;
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::browser::{Browser, Guards};
use crate::cdp::{Connection, PAGE};
use crate::scene::{POLICY, Scene};

pub const FPS: u32 = 30;

/// Fonts loaded, every animation held. The list is kept because an
/// animation that ended is no longer in `getAnimations()`.
///
/// The style Bardo adds starts each one paused, so none has run before this.
const HOLD: &str = "(async () => {
  await Promise.all([...document.fonts].map(font => font.load()));
  globalThis.held = document.getAnimations();
  for (const one of held) one.pause();
  return held.length;
})()";

/// The page's own faults at the time it is held at, from its layout: text
/// outside the room, text over text, text too small, animations that have
/// not settled.
const FAULTS: &str = include_str!("faults.js");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Png,
    Jpeg,
}

/// A tab showing a scene's page with its clock held at zero.
pub fn open(browser: &mut Browser, scene: &Scene, guards: Guards) -> anyhow::Result<Connection> {
    let refusals = scene.refusals();
    anyhow::ensure!(refusals.is_empty(), "{}: {refusals:?}", scene.id);
    let mut tab = browser.tab()?;
    let (width, height) = scene.size();
    tab.call(
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
    )?;
    load(&mut tab, scene.page(), guards)?;
    // The load event may have been that of the tab's first, empty page.
    let asked = Instant::now();
    while tab.eval("location.href + document.readyState")? != format!("{PAGE}complete") {
        anyhow::ensure!(asked.elapsed() < tab.patience, "the page never loaded");
        std::thread::sleep(Duration::from_millis(20));
    }
    tab.eval(HOLD)?;
    Ok(tab)
}

/// Serves `html` to the tab under `guards` and waits for it to load.
pub fn load(tab: &mut Connection, html: String, guards: Guards) -> anyhow::Result<()> {
    let mut headers = vec![("Content-Type", "text/html; charset=utf-8")];
    if guards.policy {
        headers.push(("Content-Security-Policy", POLICY));
    }
    tab.serve(html, &headers);
    // Without the guard, only the page's own address is answered here.
    let pattern = if guards.intercept { "*" } else { PAGE };
    tab.call("Page.enable", json!({}))?;
    tab.call(
        "Fetch.enable",
        json!({ "patterns": [{ "urlPattern": pattern }] }),
    )?;
    tab.call(
        "Emulation.setScriptExecutionDisabled",
        json!({ "value": guards.no_scripts }),
    )?;
    // Helium gave up a page now and then for no reason of the page's own.
    for tries in 1.. {
        tab.forget();
        let went = tab.call("Page.navigate", json!({ "url": PAGE }))?;
        match went["errorText"].as_str() {
            None => break,
            Some("net::ERR_ABORTED") if tries < 5 => {
                eprintln!("the page was given up, try {tries}");
                std::thread::sleep(Duration::from_millis(200));
            }
            Some(error) => anyhow::bail!("the page did not open: {error}"),
        }
    }
    tab.wait("Page.loadEventFired")
}

/// The picture of the page at `time` seconds.
pub fn frame(tab: &mut Connection, time: f64, picture: Picture) -> anyhow::Result<Vec<u8>> {
    tab.eval(&format!(
        "for (const one of held) one.currentTime = {}; 0",
        time * 1000.0
    ))?;
    let params = match picture {
        Picture::Png => json!({ "format": "png", "optimizeForSpeed": true }),
        Picture::Jpeg => json!({ "format": "jpeg", "quality": 95, "optimizeForSpeed": true }),
    };
    // About one clip in a hundred, a tab beside others never answered.
    let answer = tab.insist("Page.captureScreenshot", params, Duration::from_secs(5))?;
    let data = answer["data"].as_str().context("a picture without data")?;
    Ok(base64::engine::general_purpose::STANDARD.decode(data)?)
}

/// What the page's layout says is wrong once everything has settled, and
/// every typeface used that Bardo did not ship.
pub fn faults(tab: &mut Connection, scene: &Scene) -> anyhow::Result<Vec<String>> {
    let settled = scene.seconds - 0.3;
    frame(tab, settled, Picture::Jpeg)?;
    let (left, top, right, bottom) = scene.room();
    let found = tab.eval(&format!(
        "({FAULTS})({left}, {top}, {right}, {bottom}, {settled})"
    ))?;
    let mut found: Vec<String> = serde_json::from_value(found)?;
    tab.call("DOM.enable", json!({}))?;
    tab.call("CSS.enable", json!({}))?;
    let root = tab.call("DOM.getDocument", json!({ "depth": 0 }))?["root"]["nodeId"].clone();
    let nodes = tab.call(
        "DOM.querySelectorAll",
        json!({ "nodeId": root, "selector": "body, body *" }),
    )?;
    for node in nodes["nodeIds"].as_array().into_iter().flatten() {
        let used = tab.call("CSS.getPlatformFontsForNode", json!({ "nodeId": node }))?;
        for font in used["fonts"].as_array().into_iter().flatten() {
            if font["isCustomFont"] != Value::Bool(true) {
                let fault = format!("typeface not Bardo's: {}", font["familyName"]);
                if !found.contains(&fault) {
                    found.push(fault);
                }
            }
        }
    }
    Ok(found)
}

/// A PNG's pixels, as red, green and blue.
pub fn pixels(png: &[u8]) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(png).read_info()?;
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data)?;
    data.truncate(info.buffer_size());
    if info.color_type == png::ColorType::Rgba {
        data = data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
    }
    Ok((info.width, info.height, data))
}

pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub struct Filmed {
    pub frames: u32,
    /// Opening the tabs, loading the page and holding its clock.
    pub opening: Duration,
    pub total: Duration,
}

/// Films the whole scene in `tabs` tabs side by side into `out`, or only
/// takes the pictures, with no `ffmpeg`.
pub fn film(
    browser: &mut Browser,
    scene: &Scene,
    tabs: usize,
    picture: Picture,
    encode: Option<(&Path, &Path)>,
) -> anyhow::Result<Filmed> {
    let started = Instant::now();
    let frames = (scene.seconds * f64::from(FPS)).round() as u32;
    let mut open_tabs = Vec::new();
    for _ in 0..tabs {
        open_tabs.push(open(browser, scene, Guards::ALL)?);
    }
    let opening = started.elapsed();
    let mut pipe = encode
        .map(|(ffmpeg, out)| encoder(ffmpeg, picture, out))
        .transpose()?;
    let sent = std::thread::scope(|threads| -> anyhow::Result<()> {
        let mut queues = Vec::new();
        for (index, mut tab) in open_tabs.into_iter().enumerate() {
            // A few frames ahead of the encoder, never the whole clip.
            let (send, receive) = mpsc::sync_channel::<anyhow::Result<Vec<u8>>>(4);
            queues.push(receive);
            threads.spawn(move || {
                for at in (index as u32..frames).step_by(tabs) {
                    let taken = frame(&mut tab, f64::from(at) / f64::from(FPS), picture);
                    let failed = taken.is_err();
                    if send.send(taken).is_err() || failed {
                        break;
                    }
                }
                let _ = tab.call("Page.close", json!({}));
            });
        }
        for at in 0..frames {
            let taken = queues[at as usize % tabs]
                .recv()
                .context("a tab ended early")??;
            if let Some(pipe) = &mut pipe {
                let stdin = pipe.stdin.as_mut().context("ffmpeg's stdin is closed")?;
                stdin.write_all(&taken)?;
            }
        }
        Ok(())
    });
    if let Some(mut pipe) = pipe {
        if sent.is_err() {
            // Ended here, or it would still write the file filmed again.
            let _ = pipe.kill();
            let _ = pipe.wait();
        }
        sent?;
        drop(pipe.stdin.take());
        let status = pipe.wait()?;
        anyhow::ensure!(status.success(), "ffmpeg failed: {status}");
    } else {
        sent?;
    }
    Ok(Filmed {
        frames,
        opening,
        total: started.elapsed(),
    })
}

fn encoder(ffmpeg: &Path, picture: Picture, out: &Path) -> anyhow::Result<std::process::Child> {
    let list = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()?;
    // OpenH264 is what Bardo's sidecar has; a system ffmpeg may not.
    let open = String::from_utf8_lossy(&list.stdout).contains("libopenh264");
    let decoder = match picture {
        Picture::Png => "png",
        Picture::Jpeg => "mjpeg",
    };
    let mut command = Command::new(ffmpeg);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "image2pipe",
        ])
        .args([
            "-c:v",
            decoder,
            "-framerate",
            &FPS.to_string(),
            "-i",
            "pipe:0",
        ])
        .args([
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
        ])
        .args([
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
        ])
        .args(["-movflags", "+faststart"]);
    if open {
        command.args(["-c:v", "libopenh264", "-b:v", "8M"]);
    } else {
        command.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]);
    }
    Ok(command
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()?)
}
