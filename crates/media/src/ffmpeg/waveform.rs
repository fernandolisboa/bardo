//! Waveform peaks for the timeline's audio tracks: ffmpeg decodes to mono
//! 32-bit float samples on a pipe, and the peaks are taken here.

use std::path::Path;

use super::{Ffmpeg, MediaError, path_arg, process};

/// Sample rate the audio is decoded at for peaks: plenty for a drawing,
/// and cheap (a minute is under 2 MB of samples).
const SAMPLE_RATE: u32 = 8_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub peaks_per_second: u32,
    /// Loudest absolute sample in each slice, 0.0 to 1.0.
    pub peaks: Vec<f32>,
}

impl Ffmpeg {
    /// Peaks of the file's first audio stream, `peaks_per_second` of them
    /// for each second of audio (at most 8000).
    pub fn waveform(&self, path: &Path, peaks_per_second: u32) -> Result<Waveform, MediaError> {
        let peaks_per_second = peaks_per_second.clamp(1, SAMPLE_RATE);
        let mut command = self.ffmpeg();
        command
            .arg("-i")
            .arg(path_arg(path))
            .args(["-vn", "-ac", "1", "-ar", &SAMPLE_RATE.to_string()])
            .args(["-f", "f32le", "pipe:1"]);
        let bytes = process::output(command)?;
        Ok(Waveform {
            peaks_per_second,
            peaks: peaks(&bytes, (SAMPLE_RATE / peaks_per_second) as usize),
        })
    }

    /// How loud the voice is through an audio file, `per_second` levels of
    /// it, each from 0 to 1 against the loud end of the whole file: what
    /// moves a drawn mouth (#825).
    pub fn speech_levels(&self, path: &Path, per_second: u32) -> Result<Vec<f32>, MediaError> {
        let mut command = self.ffmpeg();
        command
            .arg("-i")
            .arg(path_arg(path))
            .args(["-vn", "-ac", "1", "-ar", &SAMPLE_RATE.to_string()])
            .args(["-f", "f32le", "pipe:1"]);
        let bytes = process::output(command)?;
        Ok(levels(&bytes, per_second.clamp(1, SAMPLE_RATE)))
    }
}

/// The root mean square of each window of little-endian f32 samples,
/// against the 95th percentile of them all. Window *k* starts at *k* /
/// `per_second`, whatever the sample rate leaves over.
fn levels(bytes: &[u8], per_second: u32) -> Vec<f32> {
    let samples = bytes.as_chunks::<4>().0;
    let start = |window: usize| window * SAMPLE_RATE as usize / per_second as usize;
    let mut levels: Vec<f32> = (0..)
        .map(|window| (start(window), start(window + 1)))
        .take_while(|(from, _)| *from < samples.len())
        .map(|(from, to)| {
            let window = &samples[from..to.min(samples.len())];
            let sum: f64 = window
                .iter()
                .map(|sample| f64::from(f32::from_le_bytes(*sample)).powi(2))
                .sum();
            (sum / window.len() as f64).sqrt() as f32
        })
        .collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // Under a step of 16-bit sound there is no voice to measure against.
    let loud = sorted
        .get(sorted.len() * 95 / 100)
        .copied()
        .unwrap_or_default()
        .max(1.0 / 32_768.0);
    for level in &mut levels {
        *level = (*level / loud).min(1.0);
    }
    levels
}

/// Max absolute value of each `slice` samples of little-endian f32.
fn peaks(bytes: &[u8], slice: usize) -> Vec<f32> {
    let samples: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|sample| f32::from_le_bytes(*sample))
        .collect();
    samples
        .chunks(slice.max(1))
        .map(|chunk| {
            chunk
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
                .min(1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(samples: &[f32]) -> Vec<u8> {
        samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect()
    }

    #[test]
    fn peaks_take_the_loudest_sample_of_each_slice() {
        let bytes = le(&[0.1, -0.5, 0.2, 0.0, 0.3, -0.25, 2.0]);
        assert_eq!(peaks(&bytes, 3), vec![0.5, 0.3, 1.0]);
    }

    #[test]
    fn levels_are_measured_against_the_loud_end_of_the_file() {
        // A second of voice at 0.5 with one click at 1.0, then a second at
        // 0.1, then silence.
        let rate = SAMPLE_RATE as usize;
        let mut samples = vec![0.5; rate];
        samples[10] = 1.0;
        samples.extend(vec![0.1; rate]);
        samples.extend(vec![0.0; rate]);
        let levels = levels(&le(&samples), 60);
        assert_eq!(levels.len(), 180);
        assert_eq!(levels[30], 1.0);
        assert!((levels[90] - 0.2).abs() < 0.001, "{}", levels[90]);
        assert_eq!(levels[150], 0.0);
    }

    #[test]
    fn a_silent_file_has_no_loud_moment() {
        let bytes = le(&vec![0.0; SAMPLE_RATE as usize]);
        assert!(levels(&bytes, 60).iter().all(|level| *level == 0.0));
        assert!(levels(&[], 60).is_empty());
    }

    #[test]
    fn no_samples_no_peaks() {
        assert!(peaks(&[], 100).is_empty());
    }
}
