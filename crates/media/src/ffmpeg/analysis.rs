//! What Bardo makes of a reference video before a model reads it
//! (ADR-0052): the **analysis copy** of the excerpt, small enough to stage
//! at a provider, and the measures a model would only guess at: where the
//! picture changes shot and how loud the sound is.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::captions::{escape_graph, escape_option, path_option};
use super::process::{self, Span};
use super::render::{REFERENCE_TARGET, loudnorm, parse_loudness};
use super::{
    Ffmpeg, Loudness, MediaError, Monitor, VideoEncoder, partial_path, path_arg, remove_partial,
    seconds,
};

/// Lines of an analysis copy; the width follows the source's shape.
pub const ANALYSIS_LINES: u32 = 360;
/// Frames a second of an analysis copy: twice what the model samples.
pub const ANALYSIS_FPS: u32 = 2;
/// Bits a second of an analysis copy's picture.
const ANALYSIS_BITRATE: u32 = 250_000;
/// Bits a second of its sound, in one channel.
const ANALYSIS_AUDIO_BITRATE: u32 = 64_000;
/// How unlike the frame before a frame is (0 to 1) for a shot to change
/// there: ffmpeg's `scene` score, at the value its manual suggests.
const SHOT_CHANGE: f64 = 0.3;
/// Lines the picture is scaled to before shots are told apart.
const SHOT_LINES: u32 = 180;
/// Changes closer than this to the one before are the same change: a
/// flash, or a dissolve crossing the score more than once.
const SAME_CHANGE: Duration = Duration::from_millis(250);

/// The file the run writes the shot changes to, next to the copy.
pub(super) fn notes_path(destination: &Path) -> PathBuf {
    destination.with_extension("shots")
}

/// The filters that find the frames where the shot changes and write their
/// times to `notes`.
pub(super) fn look(notes: &Path) -> String {
    let select = escape_graph(&format!("gt(scene,{SHOT_CHANGE})"));
    let print = escape_graph(&format!(
        "mode=print:file={}",
        escape_option(&path_option(notes))
    ));
    format!("scale=-2:{SHOT_LINES}:flags=fast_bilinear,select={select},metadata={print}")
}

/// The filter graph of an analysis copy: one decoded picture, split into
/// the copy and the frames where the shot changes. Those end in the graph:
/// as an output they would fail a video in one shot, which has none.
fn graph(notes: &Path) -> String {
    let look = look(notes);
    format!(
        "[0:v:0]split=2[copy][look];\
         [copy]fps={ANALYSIS_FPS},scale=-2:{ANALYSIS_LINES}:flags=bilinear,setsar=1[small];\
         [look]{look},nullsink"
    )
}

/// Reads the times of the frames ffmpeg's `metadata` filter printed
/// (`frame:0 pts:23040 pts_time:1.5`), in order, changes too close to the
/// one before left out.
pub(super) fn parse_shot_changes(notes: &str) -> Vec<Duration> {
    let mut changes: Vec<Duration> = Vec::new();
    let times = notes
        .lines()
        .filter(|line| line.starts_with("frame:"))
        .filter_map(|line| {
            line.split_whitespace()
                .find_map(|part| part.strip_prefix("pts_time:"))
        })
        .filter_map(|time| time.parse::<f64>().ok())
        .filter(|time| time.is_finite() && *time > 0.0);
    for time in times {
        let at = Duration::from_secs_f64(time);
        match changes.last() {
            Some(last) if at.saturating_sub(*last) < SAME_CHANGE => {}
            _ => changes.push(at),
        }
    }
    changes
}

impl Ffmpeg {
    /// Writes the analysis copy of `length` of `source` from `start` to
    /// `destination` (MP4: 360 lines, two frames a second, one channel of
    /// sound) and returns when the picture changes shot, counted from the
    /// excerpt's start. Fails on a source with no picture.
    pub fn analysis_copy(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Vec<Duration>, MediaError> {
        let partial = partial_path(destination);
        let notes = notes_path(destination);
        let mut command = self.ffmpeg();
        command
            .arg("-y")
            .args(["-ss", &seconds(start), "-t", &seconds(length)])
            .arg("-i")
            .arg(path_arg(source))
            .args(["-filter_complex", &graph(&notes)])
            .args(["-map", "[small]", "-map", "0:a:0?", "-sn", "-dn"])
            // A phone writes where a video was filmed beside it.
            .args(["-map_metadata", "-1", "-map_chapters", "-1"])
            // Software, so the copy is the same on every machine.
            .args(VideoEncoder::OpenH264.args(ANALYSIS_BITRATE, ANALYSIS_FPS * 2))
            .args(["-ac", "1", "-c:a", "aac", "-b:a"])
            .arg(ANALYSIS_AUDIO_BITRATE.to_string())
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(path_arg(&partial));
        let ran = process::run(command, monitor, Span::whole(length));
        let read = std::fs::read_to_string(&notes);
        remove_partial(&notes);
        match ran {
            Ok(_) => {
                std::fs::rename(&partial, destination)?;
                // No change found leaves an empty file, or none.
                Ok(parse_shot_changes(&read.unwrap_or_default()))
            }
            Err(error) => {
                remove_partial(&partial);
                Err(error)
            }
        }
    }

    /// Loudness of the sound of `length` of `source` from `start`; `None`
    /// for a source with no sound.
    pub fn excerpt_loudness(
        &self,
        source: &Path,
        start: Duration,
        length: Duration,
        monitor: &dyn Monitor,
    ) -> Result<Option<Loudness>, MediaError> {
        if self.probe(source)?.audio.is_none() {
            return Ok(None);
        }
        let mut command = self.ffmpeg();
        command
            .args(["-loglevel", "info"])
            .args(["-ss", &seconds(start), "-t", &seconds(length)])
            .arg("-i")
            .arg(path_arg(source))
            .args([
                "-vn",
                "-af",
                &format!("{}:print_format=json", loudnorm(REFERENCE_TARGET)),
            ])
            .args(["-f", "null", "-"]);
        let log = process::run(command, monitor, Span::whole(length))?;
        parse_loudness(&log).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot_changes_are_read_in_order_and_a_flash_counts_once() {
        let notes = "frame:0    pts:23040   pts_time:1.5\n\
                     lavfi.scene_score=0.760745\n\
                     frame:1    pts:24000   pts_time:1.6\n\
                     lavfi.scene_score=0.5\n\
                     frame:2    pts:92160   pts_time:6\n\
                     lavfi.scene_score=0.41\n";
        assert_eq!(
            parse_shot_changes(notes),
            [Duration::from_millis(1500), Duration::from_secs(6)]
        );
        assert!(parse_shot_changes("").is_empty());
        assert!(parse_shot_changes("frame:0 pts:0 pts_time:nan\n").is_empty());
    }

    #[test]
    fn the_notes_file_is_named_in_the_graph_as_a_filter_reads_it() {
        let graph = graph(Path::new(r"C:\Users\me\copy.shots"));
        assert!(graph.contains(r"select=gt(scene\,0.3)"), "{graph}");
        assert!(
            graph.contains(r"metadata=mode=print:file=C\\:/Users/me/copy.shots,nullsink"),
            "{graph}"
        );
        assert!(graph.contains("fps=2,scale=-2:360"));
    }
}
