//! A sample clip: the character over a backdrop, pose by pose, the mouth
//! moving with the narration. Frames are drawn here and piped to ffmpeg.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use image::{RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

use crate::mouth::{self, Rect};
use crate::talk::{self, Drive, Shape, Word};

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
const FRAMES_PER_SECOND: usize = 30;
/// The figure's height on screen and where its middle stands.
const FIGURE_HEIGHT: u32 = 700;
const FIGURE_MIDDLE: i64 = 340;
const RATE: usize = 16000;

/// What `tools/narration.py` writes: the narration's lines, each said in
/// one pose. A line with no words is a silent beat.
#[derive(Debug, Deserialize)]
struct Narration {
    seconds: f64,
    lines: Vec<Line>,
}

#[derive(Debug, Deserialize)]
struct Line {
    pose: String,
    start: f64,
    words: Vec<Word>,
}

#[derive(Debug, Deserialize)]
struct Mouth {
    pose: String,
    shape: String,
    mouth: Rect,
}

pub struct Ask<'a> {
    pub poses: &'a Path,
    pub mouths: &'a Path,
    pub narration: &'a Path,
    pub audio: &'a Path,
    pub drive: Drive,
    pub shapes: u8,
    pub encoder: &'a str,
    pub out: &'a Path,
}

/// How the mouth moved over a clip.
#[derive(Debug, Serialize)]
struct Motion {
    drive: String,
    shapes: u8,
    seconds: f64,
    changes_per_second: f64,
    /// The share of the spoken time (inside a word) the mouth is closed.
    closed_while_speaking: f64,
    /// The share of the silent time the mouth is open.
    open_while_silent: f64,
    share: HashMap<&'static str, f64>,
}

/// A figure ready to be laid on a frame: colors multiplied by alpha.
struct Figure {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

fn figure(picture: &RgbaImage) -> Figure {
    let mut pre = picture.clone();
    for pixel in pre.pixels_mut() {
        for c in 0..3 {
            pixel[c] = (u16::from(pixel[c]) * u16::from(pixel[3]) / 255) as u8;
        }
    }
    let width = FIGURE_HEIGHT * pre.width() / pre.height();
    let small = image::imageops::resize(&pre, width, FIGURE_HEIGHT, FilterType::CatmullRom);
    Figure {
        width: width as usize,
        height: FIGURE_HEIGHT as usize,
        pixels: small.pixels().map(|pixel| pixel.0).collect(),
    }
}

/// A plain room: a wall that darkens toward the floor, and a board to the
/// right where a composed scene would put what the narration is about.
fn backdrop() -> Vec<u8> {
    let mut frame = vec![0u8; WIDTH * HEIGHT * 3];
    for y in 0..HEIGHT {
        let down = y as f32 / HEIGHT as f32;
        for x in 0..WIDTH {
            let board = (700..1200).contains(&x) && (110..560).contains(&y);
            let color = if board {
                [244.0 - 6.0 * down, 240.0 - 6.0 * down, 228.0 - 6.0 * down]
            } else {
                [58.0 - 18.0 * down, 84.0 - 26.0 * down, 96.0 - 28.0 * down]
            };
            for c in 0..3 {
                frame[(y * WIDTH + x) * 3 + c] = color[c] as u8;
            }
        }
    }
    frame
}

fn lay(frame: &mut [u8], figure: &Figure) {
    let left = FIGURE_MIDDLE - figure.width as i64 / 2;
    let top = HEIGHT as i64 - figure.height as i64;
    for y in 0..figure.height {
        let fy = top + y as i64;
        if fy < 0 || fy >= HEIGHT as i64 {
            continue;
        }
        for x in 0..figure.width {
            let fx = left + x as i64;
            if fx < 0 || fx >= WIDTH as i64 {
                continue;
            }
            let pixel = figure.pixels[y * figure.width + x];
            let under = &mut frame[(fy as usize * WIDTH + fx as usize) * 3..][..3];
            let keep = 255 - u16::from(pixel[3]);
            for c in 0..3 {
                under[c] = (u16::from(pixel[c]) + u16::from(under[c]) * keep / 255).min(255) as u8;
            }
        }
    }
}

fn samples(audio: &Path) -> Result<Vec<i16>> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(audio)
        .args(["-f", "s16le", "-ac", "1", "-ar", &RATE.to_string(), "-"])
        .output()
        .context("running ffmpeg")?;
    ensure!(out.status.success(), "ffmpeg could not read the narration");
    Ok(out
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect())
}

pub fn run(ask: &Ask) -> Result<()> {
    let narration: Narration = serde_json::from_str(&fs::read_to_string(ask.narration)?)?;
    ensure!(!narration.lines.is_empty(), "the narration has no lines");
    let mouths: Vec<Mouth> =
        serde_json::from_str(&fs::read_to_string(ask.mouths.join("mouths.json"))?)?;
    let levels = talk::loudness(&samples(ask.audio)?, RATE);
    let words: Vec<Word> = narration
        .lines
        .iter()
        .flat_map(|line| line.words.clone())
        .collect();

    // Every pose with every mouth it has, drawn once.
    let mut figures: HashMap<(String, Shape), Figure> = HashMap::new();
    for line in &narration.lines {
        if figures.contains_key(&(line.pose.clone(), Shape::Closed)) {
            continue;
        }
        let pose = image::open(ask.poses.join(format!("pose-{}.png", line.pose)))
            .with_context(|| format!("the pose {}", line.pose))?
            .to_rgba8();
        figures.insert((line.pose.clone(), Shape::Closed), figure(&pose));
        for shape in [Shape::Small, Shape::Wide, Shape::Round] {
            let Some(found) = mouths
                .iter()
                .find(|m| m.pose == line.pose && m.shape == shape.id())
            else {
                continue;
            };
            let file: PathBuf = ask
                .mouths
                .join(format!("mouth-{}-{}.png", line.pose, shape.id()));
            let patch = image::open(file)?.to_rgba8();
            let fits = patch.dimensions() == (found.mouth.width, found.mouth.height)
                && found.mouth.x + found.mouth.width <= pose.width()
                && found.mouth.y + found.mouth.height <= pose.height();
            ensure!(
                fits,
                "the {} mouth of {} is not the size mouths.json says",
                shape.id(),
                line.pose
            );
            let mut open = pose.clone();
            mouth::lay(&mut open, &patch, found.mouth);
            figures.insert((line.pose.clone(), shape), figure(&open));
        }
    }

    let mut encoder = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args([
            "-s",
            &format!("{WIDTH}x{HEIGHT}"),
            "-r",
            &FRAMES_PER_SECOND.to_string(),
            "-i",
            "-",
            "-i",
        ])
        .arg(ask.audio)
        .args([
            "-c:v",
            ask.encoder,
            "-pix_fmt",
            "yuv420p",
            "-b:v",
            "2500k",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-shortest",
        ])
        .arg(ask.out)
        .stdin(Stdio::piped())
        .spawn()
        .context("starting ffmpeg")?;
    let mut pipe = encoder.stdin.take().context("no pipe to ffmpeg")?;
    let ground = backdrop();
    let frames = (narration.seconds * FRAMES_PER_SECOND as f64).ceil() as usize;
    let (mut changes, mut last) = (0usize, Shape::Closed);
    let mut time: HashMap<&'static str, f64> = HashMap::new();
    let (mut spoken, mut spoken_closed, mut silent, mut silent_open) = (0.0, 0.0, 0.0, 0.0);
    for at in 0..frames {
        let seconds = at as f64 / FRAMES_PER_SECOND as f64;
        let line = narration
            .lines
            .iter()
            .rev()
            .find(|line| seconds >= line.start)
            .unwrap_or(&narration.lines[0]);
        let wanted = talk::shape_at(ask.drive, ask.shapes, &words, &levels, seconds);
        // A pose with no mouth of that shape shows the nearest it has.
        let shape = [wanted, Shape::Small, Shape::Closed]
            .into_iter()
            .find(|shape| figures.contains_key(&(line.pose.clone(), *shape)))
            .context("a pose with no picture")?;
        changes += usize::from(shape != last);
        last = shape;
        *time.entry(shape.id()).or_default() += 1.0;
        let speaking = words
            .iter()
            .any(|word| seconds >= word.start && seconds < word.end);
        match (speaking, shape == Shape::Closed) {
            (true, closed) => {
                spoken += 1.0;
                spoken_closed += f64::from(u8::from(closed));
            }
            (false, closed) => {
                silent += 1.0;
                silent_open += f64::from(u8::from(!closed));
            }
        }
        let mut frame = ground.clone();
        lay(&mut frame, &figures[&(line.pose.clone(), shape)]);
        pipe.write_all(&frame)?;
    }
    drop(pipe);
    if !encoder.wait()?.success() {
        bail!("ffmpeg failed");
    }
    let total = frames as f64;
    let motion = Motion {
        drive: format!("{:?}", ask.drive).to_lowercase(),
        shapes: ask.shapes,
        seconds: narration.seconds,
        changes_per_second: changes as f64 / narration.seconds,
        closed_while_speaking: spoken_closed / f64::max(spoken, 1.0),
        open_while_silent: silent_open / f64::max(silent, 1.0),
        share: time
            .into_iter()
            .map(|(shape, frames)| (shape, frames / total))
            .collect(),
    };
    println!("{}", serde_json::to_string(&motion)?);
    fs::write(
        ask.out.with_extension("json"),
        serde_json::to_string_pretty(&motion)?,
    )?;
    Ok(())
}
