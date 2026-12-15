//! Reading a stretch of a video that stays on the computer (#588,
//! `docs/spec/openai-and-google.md`, *Video analysis by OpenAI*): what an
//! analyst that reads locally is handed instead of a staged file. The
//! media crate answers it over the sidecar, so an adapter never runs
//! ffmpeg itself.

use std::path::Path;
use std::time::Duration;

/// What a local video holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalVideo {
    pub length: Duration,
    pub width: u32,
    pub height: u32,
    /// Frames a second.
    pub fps: f64,
    pub has_sound: bool,
}

/// A part of the picture, in the video's own pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Crop {
    /// Whether it lies inside a picture `width` × `height` and is not
    /// empty.
    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.width > 0
            && self.height > 0
            && self
                .x
                .checked_add(self.width)
                .is_some_and(|end| end <= width)
            && self
                .y
                .checked_add(self.height)
                .is_some_and(|end| end <= height)
    }
}

/// Frames to read between two times of the video.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FramesRead {
    pub start: Duration,
    pub end: Duration,
    /// Frames a second.
    pub fps: f64,
    /// The size each frame is scaled to, after the crop.
    pub width: u32,
    pub height: u32,
    pub crop: Option<Crop>,
}

impl FramesRead {
    /// When each frame is taken: from the start, one every `1 / fps`,
    /// before the end. Strictly increasing.
    pub fn times(&self) -> Vec<Duration> {
        if !(self.fps.is_finite() && self.fps > 0.0) || self.end <= self.start {
            return Vec::new();
        }
        let step = 1.0 / self.fps;
        let span = (self.end - self.start).as_secs_f64();
        let count = (span * self.fps).ceil().max(1.0) as u64;
        (0..count)
            .map(|index| index as f64 * step)
            .filter(|offset| *offset < span)
            .map(|offset| self.start + Duration::from_secs_f64(offset))
            .collect()
    }
}

/// One frame read, as JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFrame {
    /// When it is in the video.
    pub at: Duration,
    pub jpeg: Vec<u8>,
}

/// Why a stretch could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct VideoReadError(pub String);

/// Reads a local video. Runs the sidecar and blocks, so it is called
/// inside a job.
pub trait VideoReader: Send + Sync {
    /// Its length, picture size, frame rate and whether it has sound.
    fn video(&self, path: &Path) -> Result<LocalVideo, VideoReadError>;

    /// The frames of `read`, at [`FramesRead::times`], in order.
    fn frames(&self, path: &Path, read: &FramesRead) -> Result<Vec<ReadFrame>, VideoReadError>;

    /// The sound between `start` and `end` as WAV: 16 kHz, one channel,
    /// 16-bit.
    fn sound(&self, path: &Path, start: Duration, end: Duration)
    -> Result<Vec<u8>, VideoReadError>;
}

/// Bytes a second of the WAV [`VideoReader::sound`] gives.
pub const WAV_BYTES_PER_SECOND: u64 = 16_000 * 2;

#[cfg(test)]
mod tests {
    use super::*;

    fn read(start: f64, end: f64, fps: f64) -> FramesRead {
        FramesRead {
            start: Duration::from_secs_f64(start),
            end: Duration::from_secs_f64(end),
            fps,
            width: 64,
            height: 36,
            crop: None,
        }
    }

    #[test]
    fn frames_are_taken_from_the_start_before_the_end() {
        let secs =
            |times: Vec<Duration>| times.iter().map(Duration::as_secs_f64).collect::<Vec<_>>();
        assert_eq!(secs(read(2.0, 4.0, 1.0).times()), [2.0, 3.0]);
        assert_eq!(secs(read(0.0, 1.0, 2.0).times()), [0.0, 0.5]);
        assert_eq!(secs(read(0.0, 1.2, 1.0).times()), [0.0, 1.0]);
        assert!(read(3.0, 3.0, 1.0).times().is_empty());
        assert!(read(0.0, 3.0, 0.0).times().is_empty());
        assert!(read(0.0, 3.0, f64::NAN).times().is_empty());
    }

    #[test]
    fn a_crop_fits_only_inside_the_picture() {
        let crop = |x, y, width, height| Crop {
            x,
            y,
            width,
            height,
        };
        assert!(crop(0, 0, 640, 360).fits(640, 360));
        assert!(crop(100, 50, 200, 100).fits(640, 360));
        assert!(!crop(500, 0, 200, 100).fits(640, 360));
        assert!(!crop(0, 0, 0, 100).fits(640, 360));
        assert!(!crop(u32::MAX, 0, 2, 2).fits(640, 360));
    }
}
