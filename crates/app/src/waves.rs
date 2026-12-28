//! The wave of a project's sound file, for a player to draw and be gone
//! through by (#904): the same peaks the editor keeps for its lanes, made
//! once and read from then on. The wave of a cut (#905) is put together
//! from the peaks of what is heard in it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bardo_domain::{ProjectFiles, VideoProjectId};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::{AudioTrack, Dip, MediaError};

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
                covered.iter().sum::<f32>() / (to - from) as f32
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

/// The peaks kept of the project's sound file `file`.
fn kept(files: &dyn ProjectFiles, project: VideoProjectId, file: &str) -> Result<Wave, MediaError> {
    let bytes = files
        .read(project, &proxy_name(file, ProxyKind::Audio))
        .map_err(|error| MediaError::Io(error.source))?;
    let kept: Peaks =
        serde_json::from_slice(&bytes).map_err(|error| MediaError::Parse(error.to_string()))?;
    Ok(Wave {
        per_second: f64::from(kept.peaks_per_second),
        peaks: kept.peaks,
    })
}

/// How much of the music a dip leaves at `at` seconds, from 1 down.
fn ducked(dips: &[Dip], depth_db: f32, at: f64) -> f32 {
    let deep = dips
        .iter()
        .filter(|dip| (dip.start..dip.end).contains(&at))
        .map(|dip| {
            let part = |from: f64, to: f64| ((at - from) / (to - from).max(1e-6)).clamp(0., 1.);
            part(dip.start, dip.full).min(1. - part(dip.release, dip.end))
        })
        .fold(0., f64::max);
    gain(-depth_db.abs() * deep as f32)
}

fn gain(decibels: f32) -> f32 {
    10_f32.powf(decibels / 20.)
}

/// The wave of `tracks` heard together for `length`: at each moment, the
/// loudest of them. A sound with no peaks is left out.
fn mixed(
    tracks: &[AudioTrack],
    length: Duration,
    mut peaks_of: impl FnMut(&str) -> Option<Wave>,
) -> Wave {
    let per_second = f64::from(PEAKS_PER_SECOND);
    let mut peaks = vec![0_f32; (length.as_secs_f64() * per_second).ceil() as usize];
    let mut read: HashMap<String, Option<Wave>> = HashMap::new();
    for track in tracks {
        for clip in &track.clips {
            let Some(name) = clip.source.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let sound = read
                .entry(name.to_owned())
                .or_insert_with(|| peaks_of(name));
            let Some(sound) = sound else {
                continue;
            };
            let level = gain(track.gain_db + clip.gain_db);
            let at = clip.at.as_secs_f64();
            let from = (at * per_second) as usize;
            let to = ((at + clip.duration.as_secs_f64()) * per_second) as usize;
            for index in from..to.min(peaks.len()) {
                let moment = index as f64 / per_second;
                let inside = clip.start.as_secs_f64() + (moment - at).max(0.);
                let Some(peak) = sound.peaks.get((inside * sound.per_second) as usize) else {
                    break;
                };
                let duck = track
                    .duck
                    .as_ref()
                    .map_or(1., |duck| ducked(&duck.dips, duck.depth_db, moment));
                peaks[index] = peaks[index].max(peak * level * duck);
            }
        }
    }
    Wave { per_second, peaks }
}

/// What a wave is of.
pub(crate) enum WaveOf {
    File(String),
    /// What is heard in a cut, and how long it is.
    Mix(Vec<AudioTrack>, Duration),
}

/// Gets the wave of a file or of a cut. It may take a moment: run it off
/// the UI thread.
pub struct WaveMaker {
    files: Arc<dyn ProjectFiles>,
    media: Arc<dyn MediaEngine>,
    project: VideoProjectId,
    of: WaveOf,
}

impl WaveMaker {
    pub(crate) fn new(
        files: Arc<dyn ProjectFiles>,
        media: Arc<dyn MediaEngine>,
        project: VideoProjectId,
        of: WaveOf,
    ) -> Self {
        Self {
            files,
            media,
            project,
            of,
        }
    }

    /// Reads the wave, making a file's first when it is not there.
    pub fn run(self) -> Result<Wave, MediaError> {
        match &self.of {
            WaveOf::File(file) => {
                make_peaks(&*self.files, &*self.media, self.project, file)?;
                kept(&*self.files, self.project, file)
            }
            WaveOf::Mix(tracks, length) => Ok(mixed(tracks, *length, |file| {
                kept(&*self.files, self.project, file).ok()
            })),
        }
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
        Ok(narration.map(|narration| {
            WaveMaker::new(
                Arc::clone(&self.files),
                Arc::clone(&self.media),
                project.id,
                WaveOf::File(narration.audio_file),
            )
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

    #[test]
    fn the_wave_of_a_cut_is_its_loudest_sound_at_each_moment() {
        use bardo_media::ffmpeg::{AudioClip, Duck};
        let second = Duration::from_secs(1);
        let clip = |file: &str, start: u32, at: u32, long: u32, gain_db: f32| AudioClip {
            source: file.into(),
            start: second * start,
            duration: second * long,
            at: second * at,
            gain_db,
            fade_in: Duration::ZERO,
            fade_out: Duration::ZERO,
            skipped: Duration::ZERO,
            clocked: false,
        };
        let voice = AudioTrack {
            // Its second half, then its first, and one with no peaks.
            clips: vec![
                clip("/v/voice.mp3", 2, 0, 1, 0.),
                clip("/v/voice.mp3", 0, 2, 1, -20.),
                clip("/v/lost.mp3", 0, 1, 2, 0.),
            ],
            gain_db: 0.,
            duck: None,
        };
        let music = AudioTrack {
            clips: vec![clip("/v/music.mp3", 0, 0, 9, 0.)],
            gain_db: -20.,
            duck: Some(Duck {
                depth_db: 20.,
                dips: vec![Dip {
                    start: 0.,
                    full: 0.,
                    release: 1.,
                    end: 1.,
                }],
            }),
        };
        let made = mixed(&[voice, music], second * 4, |file| match file {
            "voice.mp3" => Some(wave(1., &[1., 1., 0.5])),
            "music.mp3" => Some(wave(1., &[1.; 9])),
            _ => None,
        });
        let at = |moment: usize| made.peaks[moment * PEAKS_PER_SECOND as usize + 5];
        for (moment, peak) in [(0, 0.5), (1, 0.1), (2, 0.1), (3, 0.1)] {
            assert!(
                (at(moment) - peak).abs() < 0.001,
                "{moment}: {}",
                at(moment)
            );
        }
        assert_eq!(made.peaks.len(), 4 * PEAKS_PER_SECOND as usize);
        // Held down while the voice speaks.
        assert!(
            (ducked(
                &[Dip {
                    start: 0.,
                    full: 1.,
                    release: 2.,
                    end: 3.
                }],
                20.,
                1.5
            ) - 0.1)
                .abs()
                < 0.001
        );
        assert!((ducked(&[], 20., 1.5) - 1.).abs() < 0.001);
    }
}
