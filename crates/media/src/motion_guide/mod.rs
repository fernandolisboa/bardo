//! Motion guides drawn (#622, docs/spec/motion-guides.md, ADR-0062): the
//! port every guide renderer is behind ([`GuideRenderer`]), the Rust
//! renderer ([`RustGuide`]: wgpu on the graphics card, its processor path
//! when there is none or only a software one), a guide encoded into a
//! silent MP4 by the media sidecar ([`export_guide`]) and its contact
//! sheet ([`contact_sheet`]).
//!
//! A renderer draws only a [`MotionGuide`] that passed `domain`'s checks:
//! typed data, never code a model wrote.

mod cpu;
mod gpu;
#[cfg(test)]
mod tests;

use std::ops::Range;
use std::path::Path;
use std::sync::mpsc;

use bardo_domain::{GuidePass, MotionGuide};

use crate::MediaEngine;
use crate::ffmpeg::{MediaError, Monitor};

/// The smallest side of a guide's picture, in pixels.
pub const MIN_GUIDE_SIDE: u32 = 16;
/// The largest side of a guide's picture, in pixels.
pub const MAX_GUIDE_SIDE: u32 = 4096;
/// The most pixels a frame of a guide's MP4 has: OpenH264, the encoder
/// drawn clips use, refuses more (4096 × 2304 fits, 4096 × 4096 does
/// not). The renderers draw larger pictures; only the MP4 is held to it.
pub const MAX_GUIDE_VIDEO_PIXELS: u64 = 9_437_184;
/// The longest side of one picture of a contact sheet.
pub const SHEET_TILE: u32 = 640;
/// Pictures a row of a contact sheet holds.
pub const SHEET_COLUMNS: u32 = 4;
/// Threads the processor path draws on at most: four frames in flight,
/// as the graphics-card path keeps.
pub const MAX_GUIDE_THREADS: usize = 4;

/// What drew a guide: said with the guide (its provenance).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideDevice {
    /// A graphics card (or a software device standing in for one), by the
    /// name its driver gives.
    Gpu(String),
    /// The processor.
    Cpu,
}

/// Why a guide was not drawn.
#[derive(Debug, thiserror::Error)]
pub enum GuideError {
    /// Stopped on request: no frame after it was written.
    #[error("cancelled")]
    Cancelled,
    /// The renderer does not draw this picture size.
    #[error("{0}")]
    Size(String),
    /// The renderer is not on this computer.
    #[error("{0}")]
    Unavailable(String),
    /// The renderer failed while drawing.
    #[error("{0}")]
    Renderer(String),
    #[error(transparent)]
    Media(#[from] MediaError),
}

/// Where a renderer puts each frame: raw RGB, three bytes a pixel, rows
/// top to bottom.
pub type GuideSink<'a> = &'a mut dyn FnMut(&[u8]) -> Result<(), MediaError>;

/// A guide renderer: draws frames of a checked guide, in order.
pub trait GuideRenderer: Send + Sync {
    /// Draws guide frames `frames` of `pass` at `width` × `height` into
    /// `sink`, one call a frame, in order. Asks `monitor` before each
    /// frame whether to stop ([`GuideError::Cancelled`]) and tells it the
    /// share of `frames` written.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        guide: &MotionGuide,
        pass: GuidePass,
        width: u32,
        height: u32,
        frames: Range<u32>,
        monitor: &dyn Monitor,
        sink: GuideSink<'_>,
    ) -> Result<GuideDevice, GuideError>;
}

/// Whether a guide can be drawn `width` × `height`: 16 to 4096 a side,
/// even (the encoder halves the colour's resolution).
pub fn check_guide_size(width: u32, height: u32) -> Result<(), GuideError> {
    let side = MIN_GUIDE_SIDE..=MAX_GUIDE_SIDE;
    if !side.contains(&width) || !side.contains(&height) {
        return Err(GuideError::Size(format!(
            "a guide is {MIN_GUIDE_SIDE} to {MAX_GUIDE_SIDE} pixels a side, not {width} × {height}"
        )));
    }
    if width % 2 == 1 || height % 2 == 1 {
        return Err(GuideError::Size(format!(
            "a guide's sides are even, not {width} × {height}"
        )));
    }
    Ok(())
}

fn check_frames(guide: &MotionGuide, frames: &Range<u32>) -> Result<(), GuideError> {
    if frames.is_empty() || frames.end > guide.frames() {
        return Err(GuideError::Renderer(format!(
            "frames {}..{} are not in a guide of {} frames",
            frames.start,
            frames.end,
            guide.frames()
        )));
    }
    Ok(())
}

/// Which path the Rust renderer draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// The graphics card, or the processor when wgpu finds no adapter,
    /// only a software one, or one that cannot hold the picture.
    Auto,
    /// The processor.
    Processor,
    /// The graphics card or nothing (tests and timings).
    Card,
}

/// The Rust guide renderer, *Motion guide (Rust)*: part of Bardo's own
/// binary, any size up to 4096 × 4096.
#[derive(Debug, Clone, Copy)]
pub struct RustGuide {
    path: Route,
    threads: usize,
}

impl Default for RustGuide {
    fn default() -> Self {
        Self::new()
    }
}

impl RustGuide {
    /// Draws on the graphics card when there is a real one, else on the
    /// processor: a choice inside this renderer, never another renderer.
    pub fn new() -> Self {
        RustGuide {
            path: Route::Auto,
            threads: MAX_GUIDE_THREADS,
        }
    }

    /// Always on the processor.
    pub fn processor() -> Self {
        RustGuide {
            path: Route::Processor,
            ..Self::new()
        }
    }

    /// Always on wgpu's adapter, software ones included; unavailable
    /// without one.
    pub fn graphics_card() -> Self {
        RustGuide {
            path: Route::Card,
            ..Self::new()
        }
    }

    /// On at most `threads` threads on the processor path (1 to 4).
    pub fn with_threads(self, threads: usize) -> Self {
        RustGuide {
            threads: threads.clamp(1, MAX_GUIDE_THREADS),
            ..self
        }
    }
}

impl GuideRenderer for RustGuide {
    fn draw(
        &self,
        guide: &MotionGuide,
        pass: GuidePass,
        width: u32,
        height: u32,
        frames: Range<u32>,
        monitor: &dyn Monitor,
        sink: GuideSink<'_>,
    ) -> Result<GuideDevice, GuideError> {
        check_guide_size(width, height)?;
        check_frames(guide, &frames)?;
        if self.path == Route::Processor {
            draw_on_processor(
                guide,
                pass,
                (width, height),
                frames,
                self.threads,
                monitor,
                sink,
            )?;
            return Ok(GuideDevice::Cpu);
        }
        let adapter = gpu::Adapter::find();
        let usable = adapter
            .as_ref()
            .filter(|a| a.fits(width, height) && (self.path == Route::Card || !a.software));
        let card = match (usable, self.path) {
            (Some(adapter), _) => {
                gpu::Gpu::new(adapter, width, height).map(|card| (card, adapter.name.clone()))
            }
            (None, Route::Card) => {
                return Err(GuideError::Unavailable(
                    "no graphics adapter can draw this guide".into(),
                ));
            }
            (None, _) => Err(gpu::GpuError("no graphics card".into())),
        };
        match card {
            Ok((card, name)) => {
                draw_on_card(card, guide, pass, (width, height), frames, monitor, sink)?;
                Ok(GuideDevice::Gpu(name))
            }
            Err(error) if self.path == Route::Card => Err(GuideError::Renderer(error.0)),
            Err(_) => {
                draw_on_processor(
                    guide,
                    pass,
                    (width, height),
                    frames,
                    self.threads,
                    monitor,
                    sink,
                )?;
                Ok(GuideDevice::Cpu)
            }
        }
    }
}

/// Counts frames written and asks whether to stop.
struct Written<'a> {
    monitor: &'a dyn Monitor,
    done: u32,
    total: u32,
}

impl Written<'_> {
    fn write(&mut self, sink: GuideSink<'_>, frame: &[u8]) -> Result<(), GuideError> {
        if self.monitor.should_stop() {
            return Err(GuideError::Cancelled);
        }
        sink(frame)?;
        self.done += 1;
        self.monitor
            .progress(self.done as f32 / self.total.max(1) as f32);
        Ok(())
    }
}

fn sample_error(error: bardo_domain::MotionGuideError) -> GuideError {
    GuideError::Renderer(error.to_string())
}

/// Frame `k` of `frames` is drawn by worker `k % threads`, each with its
/// own raster, and read from the workers in turn: frames come out in
/// order, and no worker holds more than two frames ahead (one waiting,
/// one being handed over). Stopping drops the channels, which ends the
/// workers.
fn draw_on_processor(
    guide: &MotionGuide,
    pass: GuidePass,
    (width, height): (u32, u32),
    frames: Range<u32>,
    threads: usize,
    monitor: &dyn Monitor,
    sink: GuideSink<'_>,
) -> Result<(), GuideError> {
    let count = frames.len();
    let threads = threads.clamp(1, MAX_GUIDE_THREADS).min(count);
    let mut written = Written {
        monitor,
        done: 0,
        total: count as u32,
    };
    std::thread::scope(|scope| {
        let mut channels = Vec::with_capacity(threads);
        for worker in 0..threads {
            let (send, receive) = mpsc::sync_channel::<Result<Vec<u8>, GuideError>>(1);
            channels.push(receive);
            let first = frames.start;
            scope.spawn(move || {
                let mut raster = cpu::Raster::new(width, height);
                for k in (worker..count).step_by(threads) {
                    let frame = guide
                        .sample(first + k as u32, pass, width, height)
                        .map_err(sample_error)
                        .map(|(cam, tris)| {
                            raster.frame(&cam, &tris);
                            raster.rgb.clone()
                        });
                    if send.send(frame).is_err() {
                        return;
                    }
                }
            });
        }
        for k in 0..count {
            let frame = channels[k % threads]
                .recv()
                .map_err(|_| GuideError::Renderer("a drawing thread stopped".into()))??;
            written.write(sink, &frame)?;
        }
        Ok(())
    })
}

/// Samplers on up to four threads feed the card on this one; the card
/// keeps up to four frames in flight.
fn draw_on_card(
    mut card: gpu::Gpu,
    guide: &MotionGuide,
    pass: GuidePass,
    (width, height): (u32, u32),
    frames: Range<u32>,
    monitor: &dyn Monitor,
    sink: GuideSink<'_>,
) -> Result<(), GuideError> {
    let count = frames.len();
    let threads = MAX_GUIDE_THREADS.min(count);
    let mut written = Written {
        monitor,
        done: 0,
        total: count as u32,
    };
    let card_error = |error: gpu::GpuError| GuideError::Renderer(error.0);
    std::thread::scope(|scope| {
        let mut channels = Vec::with_capacity(threads);
        for worker in 0..threads {
            let (send, receive) = mpsc::sync_channel(1);
            channels.push(receive);
            let first = frames.start;
            scope.spawn(move || {
                for k in (worker..count).step_by(threads) {
                    let sampled = guide.sample(first + k as u32, pass, width, height);
                    if send.send(sampled).is_err() {
                        return;
                    }
                }
            });
        }
        for k in 0..count {
            if monitor.should_stop() {
                return Err(GuideError::Cancelled);
            }
            let (cam, tris) = channels[k % threads]
                .recv()
                .map_err(|_| GuideError::Renderer("a sampling thread stopped".into()))?
                .map_err(sample_error)?;
            if let Some(rgb) = card.frame(&cam, &tris).map_err(card_error)? {
                written.write(sink, &rgb)?;
            }
        }
        for rgb in card.finish().map_err(card_error)? {
            written.write(sink, &rgb)?;
        }
        Ok(())
    })
}

/// Draws `pass` of the whole of `guide` at `size` with `renderer` into a
/// silent MP4 at `destination`, at the guide's own frame rate, encoded by
/// the sidecar's software H.264. The file is there only once every frame
/// is written: a stopped or failed export leaves none.
pub fn export_guide(
    renderer: &dyn GuideRenderer,
    media: &dyn MediaEngine,
    guide: &MotionGuide,
    pass: GuidePass,
    size: (u32, u32),
    destination: &Path,
    monitor: &dyn Monitor,
) -> Result<GuideDevice, GuideError> {
    check_guide_size(size.0, size.1)?;
    if u64::from(size.0) * u64::from(size.1) > MAX_GUIDE_VIDEO_PIXELS {
        return Err(GuideError::Size(format!(
            "a guide's video has at most {MAX_GUIDE_VIDEO_PIXELS} pixels a frame \
             (4096 × 2304), not {} × {}",
            size.0, size.1
        )));
    }
    let encoder = media.encoders()?.for_drawn_clips()?;
    let mut writer = media.guide_writer(destination, size, guide.fps(), encoder)?;
    let device = renderer.draw(
        guide,
        pass,
        size.0,
        size.1,
        0..guide.frames(),
        monitor,
        &mut |frame| writer.write(frame),
    )?;
    writer.finish()?;
    Ok(device)
}

/// A contact sheet: the first frame of each shot, in rows of
/// [`SHEET_COLUMNS`], RGB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideSheet {
    pub width: u32,
    pub height: u32,
    /// Where each shot's picture starts, in shot order.
    pub tiles: Vec<(u32, u32)>,
    pub tile: (u32, u32),
    pub rgb: Vec<u8>,
}

impl GuideSheet {
    /// The sheet as a PNG file's bytes.
    pub fn png(&self) -> Result<Vec<u8>, GuideError> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::write_buffer_with_format(
            &mut out,
            &self.rgb,
            self.width,
            self.height,
            image::ExtendedColorType::Rgb8,
            image::ImageFormat::Png,
        )
        .map_err(|error| GuideError::Renderer(format!("the contact sheet: {error}")))?;
        Ok(out.into_inner())
    }
}

/// The size of a sheet's picture for a guide `size`: the same shape,
/// its longest side [`SHEET_TILE`] at most, sides even.
pub fn sheet_tile(size: (u32, u32)) -> (u32, u32) {
    let (w, h) = size;
    let scale = (f64::from(SHEET_TILE) / f64::from(w.max(h))).min(1.0);
    let side = |x: u32| {
        let x = ((f64::from(x) * scale / 2.0).round() as u32 * 2).max(MIN_GUIDE_SIDE);
        x.min(MAX_GUIDE_SIDE)
    };
    (side(w), side(h))
}

/// The size of the whole contact sheet of a guide `size` with `shots`
/// shots: [`sheet_tile`]s in rows of [`SHEET_COLUMNS`]. What shows a
/// sheet reserves its place by this before the file is read.
pub fn sheet_size(size: (u32, u32), shots: u32) -> (u32, u32) {
    let (tw, th) = sheet_tile(size);
    let columns = shots.clamp(1, SHEET_COLUMNS);
    let rows = shots.max(1).div_ceil(columns);
    (tw * columns, th * rows)
}

/// One picture of a sheet's progress: `done` of `total` pictures before
/// it.
struct Tile<'a> {
    monitor: &'a dyn Monitor,
    done: u32,
    total: u32,
}

impl Monitor for Tile<'_> {
    fn should_stop(&self) -> bool {
        self.monitor.should_stop()
    }

    fn progress(&self, fraction: f32) {
        self.monitor
            .progress((self.done as f32 + fraction) / self.total.max(1) as f32);
    }
}

/// Draws `guide`'s contact sheet for a guide of `size` with `renderer`:
/// each shot's first frame, framed as the guide is (the same shape),
/// smaller.
pub fn contact_sheet(
    renderer: &dyn GuideRenderer,
    guide: &MotionGuide,
    pass: GuidePass,
    size: (u32, u32),
    monitor: &dyn Monitor,
) -> Result<GuideSheet, GuideError> {
    check_guide_size(size.0, size.1)?;
    let (tw, th) = sheet_tile(size);
    let starts = guide.shot_starts();
    let shots = starts.len() as u32;
    let columns = shots.clamp(1, SHEET_COLUMNS);
    let (width, height) = sheet_size(size, shots);
    let mut rgb = vec![0; width as usize * height as usize * 3];
    let mut tiles = Vec::with_capacity(starts.len());
    for (k, start) in starts.into_iter().enumerate() {
        let (x0, y0) = ((k as u32 % columns) * tw, (k as u32 / columns) * th);
        tiles.push((x0, y0));
        let tile = Tile {
            monitor,
            done: k as u32,
            total: shots,
        };
        renderer.draw(guide, pass, tw, th, start..start + 1, &tile, &mut |frame| {
            let row = tw as usize * 3;
            if frame.len() != row * th as usize {
                return Err(MediaError::Parse(format!(
                    "a frame of {} bytes, expected {}",
                    frame.len(),
                    row * th as usize
                )));
            }
            for y in 0..th as usize {
                let at = ((y0 as usize + y) * width as usize + x0 as usize) * 3;
                rgb[at..at + row].copy_from_slice(&frame[y * row..][..row]);
            }
            Ok(())
        })?;
    }
    Ok(GuideSheet {
        width,
        height,
        tiles,
        tile: (tw, th),
        rgb,
    })
}
