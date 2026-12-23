//! The samples of a highlight's voice (#714): taking out what a provider is
//! sent, and laying what comes back over the voice it came from, each word
//! where it was.
//!
//! A provider answers with an MP3, whose encoder puts a few hundredths of a
//! second before the sound, and with a voice at a level of its own. Both are
//! put right here, by comparing the answer with what was sent, so the voice
//! stays on the speaker's lips and beside the others'.

use std::ops::Range;
use std::time::Duration;

/// The rate a highlight's voice is kept at, the one its cut is mixed at.
pub const VOICE_RATE: u32 = 48_000;

/// How far an answer may be from what was sent and still be put back: no
/// encoder adds more, and further off it is no delay but another speech.
const FARTHEST: Duration = Duration::from_millis(120);
/// The steps the loudness of two voices is compared in.
const STEP: Duration = Duration::from_millis(2);
/// How alike the two must be for the answer to be moved.
const ALIKE: f64 = 0.5;
/// How long one voice takes to give way to the other where they meet.
const CROSSOVER: Duration = Duration::from_millis(10);
/// How much an answer is turned up or down at most: 12 dB.
const MOST_GAIN: f64 = 4.0;
/// Quieter than this there is no level to compare: about -60 dB.
const SILENCE: f64 = 33.0;

/// Sound in 16-bit samples, the channels of each moment together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceSound {
    pub channels: usize,
    pub samples: Vec<i16>,
}

fn frames(length: Duration) -> usize {
    (length.as_nanos() * u128::from(VOICE_RATE) / 1_000_000_000) as usize
}

/// The sample the moment `at` starts in.
pub fn sample_at(at: Duration) -> isize {
    frames(at) as isize
}

/// How long `count` moments of sound last.
pub fn length_of(count: usize) -> Duration {
    Duration::from_nanos((count as u128 * 1_000_000_000 / u128::from(VOICE_RATE)) as u64)
}

fn rms(samples: &[i16]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let power: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
    (power / samples.len() as f64).sqrt()
}

impl VoiceSound {
    /// Moments of sound.
    pub fn len(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn duration(&self) -> Duration {
        length_of(self.len())
    }

    fn place(&self, range: &Range<Duration>) -> Range<usize> {
        let end = frames(range.end).min(self.len());
        frames(range.start).min(end)..end
    }

    /// `range` of it, its channels made one.
    pub fn mono(&self, range: &Range<Duration>) -> Vec<i16> {
        let channels = self.channels.max(1);
        let place = self.place(range);
        self.samples[place.start * channels..place.end * channels]
            .chunks_exact(channels)
            .map(|moment| {
                let sum: i32 = moment.iter().map(|sample| i32::from(*sample)).sum();
                (sum / channels as i32) as i16
            })
            .collect()
    }

    /// Lays `answer` over `range` of it, from its sample `from` on: as long
    /// as `range` whatever is left of the answer, as loud as what was there
    /// when `level`, and giving way softly at both ends. Outside `range` not
    /// a sample changes.
    pub fn lay(&mut self, range: &Range<Duration>, answer: &[i16], from: isize, level: bool) {
        let sent = self.mono(range);
        let place = self.place(range);
        let voice = |index: usize| -> f64 {
            index
                .checked_add_signed(from)
                .and_then(|index| answer.get(index))
                .map_or(0.0, |sample| f64::from(*sample))
        };
        let count = sent.len();
        let gain = if level {
            let heard: Vec<i16> = (0..count).map(|index| voice(index) as i16).collect();
            gain(&sent, &heard)
        } else {
            1.0
        };
        let soft = frames(CROSSOVER).min(count / 2).max(1);
        let channels = self.channels.max(1);
        for index in 0..count {
            let edge = (index + 1).min(count - index);
            let new = (edge as f64 / soft as f64).min(1.0);
            for channel in 0..channels {
                let sample = &mut self.samples[(place.start + index) * channels + channel];
                let mixed = voice(index) * gain * new + f64::from(*sample) * (1.0 - new);
                *sample = mixed.round().clamp(-32_768.0, 32_767.0) as i16;
            }
        }
    }

    /// As a WAV file.
    pub fn wav(&self) -> Vec<u8> {
        wav(self.channels, &self.samples)
    }
}

/// Stretches of one voice after another with `gap` of silence between them,
/// at least `shortest` long: what a provider is sent.
pub fn part(stretches: &[Vec<i16>], gap: Duration, shortest: Duration) -> VoiceSound {
    let mut samples = Vec::new();
    for (index, stretch) in stretches.iter().enumerate() {
        if index > 0 {
            samples.resize(samples.len() + frames(gap), 0);
        }
        samples.extend_from_slice(stretch);
    }
    samples.resize(samples.len().max(frames(shortest)), 0);
    VoiceSound {
        channels: 1,
        samples,
    }
}

fn wav(channels: usize, samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() * 2;
    let align = channels as u16 * 2;
    let mut wav = Vec::with_capacity(44 + bytes);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + bytes as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&(channels as u16).to_le_bytes());
    wav.extend_from_slice(&VOICE_RATE.to_le_bytes());
    wav.extend_from_slice(&(VOICE_RATE * u32::from(align)).to_le_bytes());
    wav.extend_from_slice(&align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(bytes as u32).to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// How loud each step of `samples` is, about its mean.
fn loudness(samples: &[i16]) -> Vec<f64> {
    let steps: Vec<f64> = samples.chunks(frames(STEP)).map(rms).collect();
    let mean = steps.iter().sum::<f64>() / steps.len().max(1) as f64;
    steps.into_iter().map(|step| step - mean).collect()
}

/// How many samples later than in `sent` the same speech is in `answer`:
/// where the rise and fall of the two agree best. Nothing where they never
/// agree well, as in a sound with no speech.
pub fn delay(sent: &[i16], answer: &[i16]) -> isize {
    let (sent, answer) = (loudness(sent), loudness(answer));
    let farthest = (FARTHEST.as_micros() / STEP.as_micros()) as isize;
    let alike = |shift: isize| {
        let (mut both, mut one, mut other) = (0.0, 0.0, 0.0);
        for (index, a) in sent.iter().enumerate() {
            let Some(b) = index
                .checked_add_signed(shift)
                .and_then(|index| answer.get(index))
            else {
                continue;
            };
            both += a * b;
            one += a * a;
            other += b * b;
        }
        let size = (one * other).sqrt();
        if size > 0.0 { both / size } else { 0.0 }
    };
    let still = alike(0);
    let (shift, best) = (-farthest..=farthest)
        .map(|shift| (shift, alike(shift)))
        .max_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then_with(|| b.0.unsigned_abs().cmp(&a.0.unsigned_abs()))
        })
        .unwrap_or((0, 0.0));
    if best < ALIKE || best <= still {
        return 0;
    }
    shift * frames(STEP) as isize
}

/// What brings `heard` to the level of `sent`.
fn gain(sent: &[i16], heard: &[i16]) -> f64 {
    let (sent, heard) = (rms(sent), rms(heard));
    if sent < SILENCE || heard < SILENCE {
        return 1.0;
    }
    (sent / heard).clamp(1.0 / MOST_GAIN, MOST_GAIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Bursts of a tone at `times` (from, to, in ms), `loud` at most.
    fn speech(length: u64, times: &[(u64, u64)], loud: f64, hertz: f64) -> Vec<i16> {
        (0..frames(ms(length)))
            .map(|index| {
                let at = length_of(index);
                let on = times
                    .iter()
                    .any(|(from, to)| ms(*from) <= at && at < ms(*to));
                let wave =
                    (index as f64 / f64::from(VOICE_RATE) * hertz * std::f64::consts::TAU).sin();
                if on { (wave * loud) as i16 } else { 0 }
            })
            .collect()
    }

    fn first_loud(samples: &[i16]) -> Duration {
        length_of(samples.iter().position(|s| s.abs() > 2_000).unwrap())
    }

    const WORDS: [(u64, u64); 3] = [(300, 650), (900, 1_200), (1_500, 1_620)];

    #[test]
    fn an_answer_that_starts_late_is_put_back_on_its_words() {
        let mut sound = VoiceSound {
            channels: 1,
            samples: speech(3_000, &WORDS, 9_000.0, 220.0),
        };
        for late in [0, 25, 50, 110] {
            // Another voice, later and longer than what was sent.
            let mut answer = vec![0; frames(ms(late))];
            answer.extend(speech(2_100, &WORDS, 5_000.0, 330.0));
            let mut laid = sound.clone();
            let range = ms(0)..ms(2_000);
            laid.lay(&range, &answer, delay(&sound.mono(&range), &answer), true);
            assert_eq!(laid.len(), sound.len());
            let off = first_loud(&laid.samples).abs_diff(ms(300));
            assert!(off <= ms(3), "{late} ms late lands {off:?} off");
            let level = rms(&laid.samples[..frames(ms(2_000))]);
            let was = rms(&sound.samples[..frames(ms(2_000))]);
            assert!((level / was - 1.0).abs() < 0.05, "{level} for {was}");
        }
        // Nothing alike in it: it is laid as it came.
        let silence = vec![0; frames(ms(2_000))];
        assert_eq!(delay(&sound.samples, &silence), 0);
        sound.lay(&(ms(0)..ms(2_000)), &silence, 0, true);
        assert_eq!(rms(&sound.samples[frames(ms(300))..frames(ms(1_700))]), 0.0);
    }

    #[test]
    fn nothing_outside_the_stretch_changes_and_its_ends_make_no_click() {
        let mono = speech(2_000, &[(0, 2_000)], 8_000.0, 200.0);
        let stereo: Vec<i16> = mono.iter().flat_map(|s| [*s, *s / 2]).collect();
        let before = VoiceSound {
            channels: 2,
            samples: stereo,
        };
        let mut after = before.clone();
        let answer = speech(500, &[(0, 500)], 8_000.0, 300.0);
        after.lay(&(ms(700)..ms(1_200)), &answer, 0, true);
        let (from, to) = (frames(ms(700)) * 2, frames(ms(1_200)) * 2);
        assert_eq!(after.samples[..from], before.samples[..from]);
        assert_eq!(after.samples[to..], before.samples[to..]);
        assert_ne!(after.samples[from..to], before.samples[from..to]);
        let jump = |sound: &VoiceSound| {
            sound
                .samples
                .chunks_exact(2)
                .collect::<Vec<_>>()
                .windows(2)
                .map(|pair| (i32::from(pair[1][0]) - i32::from(pair[0][0])).abs())
                .max()
                .unwrap()
        };
        assert!(jump(&after) < jump(&before) * 2, "no click");
    }

    #[test]
    fn a_short_answer_leaves_silence_and_a_long_one_is_cut() {
        let mut sound = VoiceSound {
            channels: 1,
            samples: vec![1_000; frames(ms(1_000))],
        };
        sound.lay(&(ms(0)..ms(1_000)), &vec![1_000; frames(ms(400))], 0, false);
        assert_eq!(sound.len(), frames(ms(1_000)));
        assert_eq!(sound.samples[frames(ms(700))], 0);
        sound.lay(&(ms(900)..ms(5_000)), &vec![7; frames(ms(9_000))], 0, false);
        assert_eq!(sound.len(), frames(ms(1_000)));
    }

    #[test]
    fn a_part_is_a_wav_with_its_stretches_apart_and_never_too_short() {
        let wav = part(
            &[vec![5; frames(ms(1_000))], vec![6; frames(ms(500))]],
            ms(300),
            ms(0),
        )
        .wav();
        assert_eq!(crate::audio::probe(&wav).unwrap().duration, ms(1_800));
        let sample = |at: u64| {
            let byte = 44 + frames(ms(at)) * 2;
            i16::from_le_bytes([wav[byte], wav[byte + 1]])
        };
        assert_eq!((sample(900), sample(1_100), sample(1_400)), (5, 0, 6));
        let short = part(&[vec![5; frames(ms(1_000))]], ms(300), ms(5_000));
        assert_eq!(short.duration(), ms(5_000));
    }
}
