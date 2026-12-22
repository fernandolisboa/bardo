//! What reading a long video needs of its file (#706): the sound of a
//! stretch, small enough to send; a pause to cut it at; and where the shot
//! changes. The picture is looked at here and never leaves the computer.

use std::path::Path;
use std::time::Duration;

use super::analysis::{look, notes_path, parse_shot_changes};
use super::process::{self, Span};
use super::reading::READ_SOUND_RATE;
use super::{Ffmpeg, MediaError, Monitor, partial_path, path_arg, remove_partial, seconds};

/// The sound sent to be heard: one channel at 24 kHz and 64 kbit/s, all a
/// voice needs. An hour is under 29 MB.
const PART_RATE: u32 = 24_000;
const PART_BITRATE: &str = "64k";
/// The sound is judged quiet or not this long at a time.
const FRAME: Duration = Duration::from_millis(20);
/// How much quieter than the loud of a stretch its pauses are (20 dB).
const QUIET: f64 = 0.1;
/// Quiet however low the rest is (about -60 dB of full scale).
const SILENT: f64 = 33.0;
/// The shortest quiet taken for a pause, and how long a stretch is judged
/// when there is none.
const PAUSE: Duration = Duration::from_millis(300);
/// How much before a stretch its picture is looked at, so a change right
/// at its start is seen.
const BEFORE: Duration = Duration::from_secs(1);

/// The middle of the longest pause of `samples` (16-bit mono), counted
/// from their start; with no pause, of their quietest moment. `None`
/// without sound enough to judge.
fn longest_pause(samples: &[i16], rate: u32) -> Option<Duration> {
    let frame = (rate as usize * FRAME.as_millis() as usize / 1000).max(1);
    let levels: Vec<f64> = samples
        .chunks_exact(frame)
        .map(|chunk| {
            let power: f64 = chunk.iter().map(|sample| f64::from(*sample).powi(2)).sum();
            (power / frame as f64).sqrt()
        })
        .collect();
    let least = (PAUSE.as_millis() / FRAME.as_millis()) as usize;
    if levels.len() < least {
        return None;
    }
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let quiet = (sorted[levels.len() * 9 / 10] * QUIET).max(SILENT);

    let middle = |start: usize, length: usize| FRAME * (2 * start + length) as u32 / 2;
    let mut longest = (0, 0);
    let mut start = 0;
    for (index, level) in levels.iter().chain([&f64::INFINITY]).enumerate() {
        if *level > quiet {
            // The later of two as long: nearer to the mark.
            if index - start >= longest.1 {
                longest = (start, index - start);
            }
            start = index + 1;
        }
    }
    if longest.1 >= least {
        return Some(middle(longest.0, longest.1));
    }
    let quietest = levels
        .windows(least)
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let sum = |window: &[f64]| window.iter().sum::<f64>();
            sum(a).total_cmp(&sum(b))
        })
        .map(|(start, _)| start)?;
    Some(middle(quietest, least))
}

impl Ffmpeg {
    /// Writes the sound of `length` of `source` from `start` to
    /// `destination` as a small mono MP3, timed as the file is: where its
    /// sound starts late or skips, the MP3 is silent.
    pub fn sound_part(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command
            .arg("-y")
            .args(["-ss", &seconds(start), "-t", &seconds(length)])
            .arg("-i")
            .arg(path_arg(source))
            // The file's own tags stay on the computer.
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-map_metadata", "-1"])
            .args(["-af", "aresample=async=1:first_pts=0"])
            .args(["-ac", "1", "-ar", &PART_RATE.to_string()])
            .args(["-c:a", "libmp3lame", "-b:a", PART_BITRATE, "-f", "mp3"])
            .arg(path_arg(&partial));
        match process::run(command, monitor, Span::whole(length)) {
            Ok(_) => {
                std::fs::rename(&partial, destination)?;
                Ok(())
            }
            Err(error) => {
                remove_partial(&partial);
                Err(error)
            }
        }
    }

    /// Where to cut the sound of `source` so nobody is cut short: the
    /// middle of its longest pause in the `window` before `mark`, or of
    /// its quietest moment there. `mark` itself when nothing is heard.
    pub fn pause_before(
        &self,
        source: &Path,
        mark: Duration,
        window: Duration,
    ) -> Result<Duration, MediaError> {
        let start = mark.saturating_sub(window);
        let wav = self.read_sound(source, start, mark)?;
        let samples: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect();
        Ok(longest_pause(&samples, READ_SOUND_RATE).map_or(mark, |at| (start + at).min(mark)))
    }

    /// When the picture of `length` of `source` from `start` changes shot,
    /// counted from the start of the file. `notes` is where ffmpeg writes
    /// them meanwhile; it is removed.
    pub fn shot_changes(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        notes: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError> {
        let from = start.saturating_sub(BEFORE);
        let length = length + (start - from);
        let notes = notes_path(notes);
        let mut command = self.ffmpeg();
        command
            .arg("-y")
            .args(["-ss", &seconds(from), "-t", &seconds(length)])
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", "0:v:0", "-an", "-sn", "-dn"])
            .args(["-vf", &look(&notes)])
            .args(["-f", "null", "-"]);
        let ran = process::run(command, monitor, Span::whole(length));
        let read = std::fs::read_to_string(&notes);
        remove_partial(&notes);
        ran?;
        Ok(parse_shot_changes(&read.unwrap_or_default())
            .into_iter()
            .map(|at| from + at)
            .filter(|at| *at >= start)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    /// `(milliseconds, level)` stretches of a square wave.
    fn sound(stretches: &[(usize, i16)]) -> Vec<i16> {
        stretches
            .iter()
            .flat_map(|(length, level)| {
                (0..*length).map(move |n| if n % 2 == 0 { *level } else { -*level })
            })
            .collect()
    }

    fn at(stretches: &[(usize, i16)]) -> Option<u128> {
        longest_pause(&sound(stretches), RATE).map(|at| at.as_millis())
    }

    #[test]
    fn the_cut_is_the_middle_of_the_longest_pause() {
        // A noisy room: the pause is quiet beside the voice, not silent.
        assert_eq!(
            at(&[
                (1000, 8000),
                (400, 300),
                (1000, 8000),
                (1000, 300),
                (600, 8000)
            ]),
            Some(2900)
        );
        // Of two as long, the later.
        assert_eq!(
            at(&[(1000, 8000), (400, 0), (1000, 8000), (400, 0), (1000, 8000)]),
            Some(2600)
        );
        // One that lasts to the end.
        assert_eq!(at(&[(2000, 8000), (1000, 0)]), Some(2500));
    }

    #[test]
    fn with_no_pause_it_is_the_quietest_moment() {
        assert_eq!(at(&[(1000, 8000), (300, 4000), (1000, 8000)]), Some(1150));
    }

    #[test]
    fn silence_is_cut_anywhere_and_too_little_nowhere() {
        assert_eq!(at(&[(2000, 0)]), Some(1000));
        assert_eq!(at(&[(100, 8000)]), None);
        assert_eq!(at(&[]), None);
    }
}
