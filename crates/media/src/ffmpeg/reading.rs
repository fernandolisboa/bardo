//! Reading stretches of a local video for an analyst that reads locally
//! (#588): frames as JPEG at a rate, size and crop, and sound as 16 kHz
//! mono 16-bit WAV. Everything comes back through a pipe: nothing is
//! written to disk.

use std::path::Path;
use std::time::Duration;

use bardo_domain::{FramesRead, ReadFrame};

use super::{Ffmpeg, MediaError, path_arg, process, seconds};

/// The sample rate of the sound read.
pub const READ_SOUND_RATE: u32 = 16_000;
/// JPEG quality of the frames read (ffmpeg's `q:v`, 2 best to 31 worst).
const JPEG_QUALITY: &str = "4";

/// The filter of a frames read: the rate first, so a crop and a scale run
/// on the frames kept only.
fn frames_filter(read: &FramesRead) -> String {
    let mut filter = format!("fps=fps={}:start_time=0", read.fps);
    if let Some(crop) = read.crop {
        filter.push_str(&format!(
            ",crop={}:{}:{}:{}",
            crop.width, crop.height, crop.x, crop.y
        ));
    }
    filter.push_str(&format!(
        ",scale={}:{}:flags=bicubic,setsar=1",
        read.width, read.height
    ));
    filter
}

/// Splits a stream of JPEG pictures, one after another as ffmpeg's
/// `image2pipe` writes them, at each picture's end marker.
fn split_jpegs(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut pictures = Vec::new();
    let mut start = None;
    let mut at = 0;
    while at + 1 < bytes.len() {
        match (bytes[at], bytes[at + 1], start) {
            (0xFF, 0xD8, None) => {
                start = Some(at);
                at += 2;
            }
            (0xFF, 0xD9, Some(from)) => {
                pictures.push(bytes[from..at + 2].to_vec());
                start = None;
                at += 2;
            }
            _ => at += 1,
        }
    }
    pictures
}

/// A WAV file of 16-bit mono `samples` at [`READ_SOUND_RATE`].
pub fn wav(samples: &[u8]) -> Vec<u8> {
    let data = u32::try_from(samples.len()).unwrap_or(u32::MAX);
    let mut file = Vec::with_capacity(44 + samples.len());
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36u32.saturating_add(data)).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes()); // PCM
    file.extend_from_slice(&1u16.to_le_bytes()); // one channel
    file.extend_from_slice(&READ_SOUND_RATE.to_le_bytes());
    file.extend_from_slice(&(READ_SOUND_RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    file.extend_from_slice(&samples[..data as usize]);
    file
}

impl Ffmpeg {
    /// The frames of `read` from `path`, as JPEG, each at its time.
    pub fn read_frames(
        &self,
        path: &Path,
        read: &FramesRead,
    ) -> Result<Vec<ReadFrame>, MediaError> {
        let times = read.times();
        if times.is_empty() {
            return Ok(Vec::new());
        }
        let mut command = self.ffmpeg();
        command
            .args(["-ss", &seconds(read.start)])
            .args(["-t", &seconds(read.end - read.start)])
            .arg("-i")
            .arg(path_arg(path))
            .args(["-map", "0:v:0", "-an", "-sn", "-dn"])
            .args(["-vf", &frames_filter(read)])
            .args(["-c:v", "mjpeg", "-q:v", JPEG_QUALITY])
            .args(["-f", "image2pipe", "pipe:1"]);
        let bytes = process::output(command)?;
        // The rate filter may give one frame more at the end; only the
        // times asked for are kept.
        Ok(times
            .into_iter()
            .zip(split_jpegs(&bytes))
            .map(|(at, jpeg)| ReadFrame { at, jpeg })
            .collect())
    }

    /// The sound of `path` between `start` and `end` as WAV: 16 kHz, one
    /// channel, 16-bit. Fails on a file with no sound.
    pub fn read_sound(
        &self,
        path: &Path,
        start: Duration,
        end: Duration,
    ) -> Result<Vec<u8>, MediaError> {
        let mut command = self.ffmpeg();
        command
            .args(["-ss", &seconds(start)])
            .args(["-t", &seconds(end.saturating_sub(start))])
            .arg("-i")
            .arg(path_arg(path))
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn"])
            .args(["-ac", "1", "-ar", &READ_SOUND_RATE.to_string()])
            .args(["-c:a", "pcm_s16le", "-f", "s16le", "pipe:1"]);
        Ok(wav(&process::output(command)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_domain::Crop;

    #[test]
    fn the_filter_keeps_the_rate_then_crops_then_scales() {
        let mut read = FramesRead {
            start: Duration::ZERO,
            end: Duration::from_secs(4),
            fps: 0.5,
            width: 320,
            height: 180,
            crop: None,
        };
        assert_eq!(
            frames_filter(&read),
            "fps=fps=0.5:start_time=0,scale=320:180:flags=bicubic,setsar=1"
        );
        read.crop = Some(Crop {
            x: 10,
            y: 20,
            width: 300,
            height: 200,
        });
        assert_eq!(
            frames_filter(&read),
            "fps=fps=0.5:start_time=0,crop=300:200:10:20,scale=320:180:flags=bicubic,setsar=1"
        );
    }

    #[test]
    fn pictures_are_split_at_their_markers() {
        let stream = [0xFF, 0xD8, 1, 2, 0xFF, 0xD9, 0xFF, 0xD8, 3, 0xFF, 0xD9, 9];
        assert_eq!(
            split_jpegs(&stream),
            [
                vec![0xFF, 0xD8, 1, 2, 0xFF, 0xD9],
                vec![0xFF, 0xD8, 3, 0xFF, 0xD9]
            ]
        );
        assert!(split_jpegs(&[0xFF, 0xD8, 1]).is_empty());
    }

    #[test]
    fn a_wav_header_names_its_samples() {
        let file = wav(&[0, 0, 1, 0]);
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()), 40);
        assert_eq!(&file[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(file[24..28].try_into().unwrap()), 16_000);
        assert_eq!(&file[36..40], b"data");
        assert_eq!(u32::from_le_bytes(file[40..44].try_into().unwrap()), 4);
        assert_eq!(file.len(), 48);
    }
}
