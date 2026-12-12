//! A composed clip made: frames drawn on up to four threads, each with its
//! own renderer, and written in order as raw RGBA to the media sidecar,
//! which encodes them. Only pixels reach the sidecar, never a text. Once
//! every element has settled, every frame is the same: it is drawn once
//! and written for the rest of the clip.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use bardo_domain::FPS;

use crate::ffmpeg::{FrameSink, MediaError, Monitor};

use super::design::Layout;
use super::raster::{RenderError, Renderer};

/// The most threads a clip is drawn on.
pub const MAX_THREADS: usize = 4;

/// Why a composed clip was not made.
#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error("cancelled")]
    Cancelled,
}

/// How many frames a clip `length` long has at the cut's rate.
pub fn frame_count(length: Duration) -> usize {
    ((length.as_secs_f64() * f64::from(FPS)).round() as usize).max(1)
}

/// The time of frame `index`.
pub fn frame_time(index: usize) -> Duration {
    Duration::from_secs_f64(index as f64 / f64::from(FPS))
}

/// Draws `layout` for `length` into `sink` and finishes it, on up to
/// `threads` threads. `monitor` is told the share of frames written and
/// asked whether to stop: stopping drops the sink, which closes the pipe
/// and leaves no file.
pub fn draw_clip(
    layout: &Layout,
    length: Duration,
    threads: usize,
    mut sink: Box<dyn FrameSink>,
    monitor: &dyn Monitor,
) -> Result<(), ComposeError> {
    let frames = frame_count(length);
    // The first frame from which nothing moves any more.
    let still = (0..frames)
        .find(|&index| frame_time(index) >= layout.settled_at())
        .unwrap_or(frames);
    let threads = threads.clamp(1, MAX_THREADS).min(still.max(1));
    let stop = AtomicBool::new(false);
    let mut written = 0;
    let report = |written: usize| monitor.progress(written as f32 / frames as f32);
    std::thread::scope(|scope| -> Result<(), ComposeError> {
        // Frame `index` is drawn by worker `index % threads`, which sends
        // it on its own channel: reading the channels in turn writes the
        // frames in order, and at most two frames a worker wait, whatever
        // a worker's pace. Written buffers go back to be drawn into.
        let mut frames_in = Vec::with_capacity(threads);
        let mut buffers_out = Vec::with_capacity(threads);
        let mut workers = Vec::with_capacity(threads);
        for worker in 0..threads {
            let (send, receive) = mpsc::sync_channel::<Result<Vec<u8>, RenderError>>(2);
            let (give_back, take_back) = mpsc::channel::<Vec<u8>>();
            frames_in.push(receive);
            buffers_out.push(give_back);
            let stop = &stop;
            workers.push(scope.spawn(move || {
                let mut renderer =
                    match Renderer::new(layout.size(), layout.room(), layout.type_pair()) {
                        Ok(renderer) => renderer,
                        Err(error) => {
                            let _ = send.send(Err(error));
                            return;
                        }
                    };
                for index in (worker..still).step_by(threads) {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let drawn = renderer.draw(&layout.frame(frame_time(index)));
                    let mut frame = take_back.try_recv().unwrap_or_default();
                    frame.clear();
                    frame.extend_from_slice(drawn);
                    if send.send(Ok(frame)).is_err() {
                        return;
                    }
                }
            }));
        }
        let result = (|| {
            while written < still {
                let worker = written % threads;
                let frame = match frames_in[worker].recv() {
                    Ok(frame) => frame?,
                    // The worker ended early: it panicked.
                    Err(_) => return Err(ComposeError::Render(RenderError::Worker)),
                };
                if monitor.should_stop() {
                    return Err(ComposeError::Cancelled);
                }
                sink.write(&frame)?;
                let _ = buffers_out[worker].send(frame);
                written += 1;
                report(written);
            }
            Ok(())
        })();
        if result.is_err() {
            stop.store(true, Ordering::Relaxed);
        }
        drop(frames_in);
        // A worker that panicked is a failed clip, never a panic in the
        // job.
        let joined: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
        let panicked = joined.iter().any(Result::is_err);
        match result {
            Ok(()) if panicked => Err(ComposeError::Render(RenderError::Worker)),
            result => result,
        }
    })?;
    if written < frames {
        let mut renderer = Renderer::new(layout.size(), layout.room(), layout.type_pair())?;
        let frame = renderer.draw(&layout.frame(frame_time(still))).to_vec();
        while written < frames {
            if monitor.should_stop() {
                return Err(ComposeError::Cancelled);
            }
            sink.write(&frame)?;
            written += 1;
            if written % FPS as usize == 0 || written == frames {
                report(written);
            }
        }
    }
    sink.finish()?;
    Ok(())
}
