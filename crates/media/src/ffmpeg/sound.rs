//! A recording's sound on its own: what a capture (#189) sends to be
//! transcribed and voiced, so the video itself never leaves the computer.

use std::path::Path;

use super::process::{self, Span};
use super::{Ffmpeg, MediaError, Monitor, partial_path, path_arg, remove_partial};

/// The sample rate of extracted sound: CD quality, which every speech
/// provider reads.
pub const SOUND_RATE: u32 = 44_100;

impl Ffmpeg {
    /// Writes the first audio stream of `source` to `destination` as WAV:
    /// 16-bit PCM, mono, [`SOUND_RATE`].
    pub fn extract_sound(
        &self,
        source: &Path,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        let info = self.probe(source)?;
        if info.audio.is_none() {
            return Err(MediaError::Parse("the file has no audio stream".into()));
        }
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command
            .arg("-y")
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn"])
            .args(["-ac", "1", "-ar", &SOUND_RATE.to_string()])
            .args(["-c:a", "pcm_s16le", "-f", "wav"])
            .arg(path_arg(&partial));
        match process::run(command, monitor, Span::whole(info.duration)) {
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

    /// Encodes speech at `source` (a WAV a voice read, #575) as the MP3
    /// narration is kept in: mono, [`SOUND_RATE`], 128 kbit/s constant,
    /// with no tags and no Xing/LAME header frame, so its parts join frame
    /// by frame like ElevenLabs'.
    pub fn encode_speech(&self, source: &Path, destination: &Path) -> Result<(), MediaError> {
        let info = self.probe(source)?;
        if info.audio.is_none() {
            return Err(MediaError::Parse("the file has no audio stream".into()));
        }
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command
            .arg("-y")
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-map_metadata", "-1"])
            .args(["-ac", "1", "-ar", &SOUND_RATE.to_string()])
            .args(["-c:a", "libmp3lame", "-b:a", "128k"])
            .args([
                "-write_xing",
                "0",
                "-id3v2_version",
                "0",
                "-write_id3v1",
                "0",
            ])
            .args(["-f", "mp3"])
            .arg(path_arg(&partial));
        match process::run(command, &(), Span::whole(info.duration)) {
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
}
