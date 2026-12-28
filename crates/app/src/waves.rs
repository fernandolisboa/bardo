//! The wave of a project's sound file, for a player to draw and be gone
//! through by (#904): the same peaks the editor keeps for its lanes, made
//! once and read from then on.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_domain::{ProjectFiles, VideoProjectId};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::MediaError;

use crate::proxies::{PEAKS_PER_SECOND, Peaks, ProxyKind, proxy_name};
use crate::{Bardo, NarrationError};

/// Held while a file of peaks is made: a stage and the editor's job may
/// want the same one at once.
static MAKING: Mutex<()> = Mutex::new(());

/// Makes the peaks of the project's sound file `file` and keeps them,
/// unless they are there.
pub(crate) fn make_peaks(
    files: &dyn ProjectFiles,
    media: &dyn MediaEngine,
    project: VideoProjectId,
    file: &str,
) -> Result<(), MediaError> {
    let _making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    let name = proxy_name(file, ProxyKind::Audio);
    if files.exists(project, &name) {
        return Ok(());
    }
    let made = media.waveform(&files.path(project, file), PEAKS_PER_SECOND)?;
    let peaks = Peaks {
        peaks_per_second: made.peaks_per_second,
        peaks: made.peaks,
    };
    let json = serde_json::to_vec(&peaks).map_err(|error| MediaError::Parse(error.to_string()))?;
    files
        .write(project, &name, &json)
        .map_err(|error| MediaError::Io(error.source))?;
    // Replaced meanwhile: its peaks go as it did.
    if !files.exists(project, file) {
        let _ = files.remove(project, &name);
    }
    Ok(())
}

/// How loud a sound is all along.
#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    per_second: f64,
    peaks: Vec<f32>,
}

impl Wave {
    /// How high each of `count` bars stands over a sound of `length`, from
    /// 0 to 1, the loudest at 1. A bar is the mean of what it covers, so a
    /// pause shorter than the bar still lowers it. Bars go by the clock:
    /// peaks that end before `length` leave the rest flat.
    pub fn bars(&self, length: Duration, count: usize) -> Vec<f32> {
        let peaks_per_bar = length.as_secs_f64() * self.per_second / count.max(1) as f64;
        let mut bars: Vec<f32> = (0..count)
            .map(|bar| {
                let from = (bar as f64 * peaks_per_bar) as usize;
                let to = (((bar + 1) as f64 * peaks_per_bar) as usize).max(from + 1);
                let covered = self
                    .peaks
                    .get(from..to.min(self.peaks.len()))
                    .unwrap_or_default();
                covered.iter().sum::<f32>() / covered.len().max(1) as f32
            })
            .collect();
        let loudest = bars.iter().copied().fold(0., f32::max);
        if loudest > 0. {
            for bar in &mut bars {
                *bar /= loudest;
            }
        }
        bars
    }
}

/// Gets the wave of one file. It may take a moment: run it off the UI
/// thread.
pub struct WaveMaker {
    files: Arc<dyn ProjectFiles>,
    media: Arc<dyn MediaEngine>,
    project: VideoProjectId,
    file: String,
}

impl WaveMaker {
    /// Reads the wave, making it first when it is not there.
    pub fn run(self) -> Result<Wave, MediaError> {
        make_peaks(&*self.files, &*self.media, self.project, &self.file)?;
        let name = proxy_name(&self.file, ProxyKind::Audio);
        let bytes = self
            .files
            .read(self.project, &name)
            .map_err(|error| MediaError::Io(error.source))?;
        let kept: Peaks =
            serde_json::from_slice(&bytes).map_err(|error| MediaError::Parse(error.to_string()))?;
        Ok(Wave {
            per_second: f64::from(kept.peaks_per_second),
            peaks: kept.peaks,
        })
    }
}

impl Bardo {
    /// What gets the wave of the project's narration; `None` without one.
    pub fn narration_wave(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<WaveMaker>, NarrationError> {
        let project = self.narration_project(project)?;
        let narration = self.narrations.narration(project.id)?;
        Ok(narration.map(|narration| WaveMaker {
            files: Arc::clone(&self.files),
            media: Arc::clone(&self.media),
            project: project.id,
            file: narration.audio_file,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BudgetConsent;
    use crate::PicturesConsent;
    use crate::narrations::tests::{Harness, project, wait_done};

    fn wave(per_second: f64, peaks: &[f32]) -> Wave {
        Wave {
            per_second,
            peaks: peaks.to_vec(),
        }
    }

    #[test]
    fn bars_stand_by_the_clock_and_against_the_loudest() {
        // Four seconds, two peaks each: loud, a pause, half as loud, and
        // nothing kept of the last one.
        let kept = wave(2., &[0.4, 0.4, 0., 0., 0.2, 0.2]);
        let four = Duration::from_secs(4);
        assert_eq!(kept.bars(four, 4), [1., 0., 0.5, 0.]);
        // Narrower than a peak, and wider than several.
        assert_eq!(kept.bars(four, 16)[..5], [1., 1., 1., 1., 0.]);
        assert_eq!(kept.bars(four, 2), [1., 0.5]);
    }

    #[test]
    fn a_pause_shorter_than_a_bar_still_shows() {
        let mut peaks = vec![0.8; 40];
        peaks[24..34].fill(0.);
        let bars = wave(10., &peaks).bars(Duration::from_secs(4), 2);
        assert_eq!(bars[0], 1.);
        assert!((bars[1] - 0.5).abs() < 0.001, "{bars:?}");
    }

    #[test]
    fn silence_and_no_room_draw_nothing() {
        let second = Duration::from_secs(1);
        assert_eq!(wave(10., &[0.; 10]).bars(second, 2), [0., 0.]);
        assert!(wave(10., &[0.5; 10]).bars(second, 0).is_empty());
        assert_eq!(wave(10., &[]).bars(Duration::ZERO, 1), [0.]);
    }

    #[test]
    fn the_narrations_wave_is_made_once_and_shared_with_the_editor() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        assert!(app.narration_wave(video.id).unwrap().is_none());
        let job = app
            .generate_narration(video.id, PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap();
        wait_done(&app, job);

        let made = app.narration_wave(video.id).unwrap().unwrap().run();
        assert_eq!(made.unwrap(), wave(50., &[0.25, 0.5, 1.]));
        let file = app
            .narration(video.id)
            .unwrap()
            .narration
            .unwrap()
            .audio_file;
        let name = proxy_name(&file, ProxyKind::Audio);
        assert!(h.files.exists(video.id, &name));

        // From then on it is read, not made again.
        let other = Peaks {
            peaks_per_second: 10,
            peaks: vec![1.],
        };
        h.files
            .write(video.id, &name, &serde_json::to_vec(&other).unwrap())
            .unwrap();
        let read = app.narration_wave(video.id).unwrap().unwrap().run();
        assert_eq!(read.unwrap(), wave(10., &[1.]));
    }
}
