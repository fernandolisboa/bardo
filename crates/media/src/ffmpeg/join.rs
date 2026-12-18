//! Joining stretches of videos into one (#645): a scene's clip with one
//! shot replaced by a new clip, or one shot cut out of a motion guide.
//! Silent, at one size and frame rate, every stretch scaled to cover the
//! picture, so clips of slightly different sizes join without bars.

use std::path::PathBuf;
use std::time::Duration;

use super::control::COMPOSED_BITRATE;
use super::process::{self, Span};
use super::{
    Ffmpeg, MediaError, Monitor, VideoEncoder, partial_path, path_arg, remove_partial, seconds,
};

/// A stretch of a video file, from `from` to `to` in its own time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoPart {
    pub path: PathBuf,
    pub from: Duration,
    pub to: Duration,
}

impl VideoPart {
    fn length(&self) -> Duration {
        self.to.saturating_sub(self.from)
    }
}

/// The filter graph that trims, fits and joins `parts` into `[out]`.
fn graph(parts: &[VideoPart], (width, height): (u32, u32), fps: u32) -> String {
    let mut graph = String::new();
    for (n, part) in parts.iter().enumerate() {
        graph.push_str(&format!(
            "[{n}:v:0]trim=start={}:end={},setpts=PTS-STARTPTS,fps={fps},\
             scale={width}:{height}:force_original_aspect_ratio=increase,\
             crop={width}:{height},setsar=1,format=yuv420p[v{n}];",
            seconds(part.from),
            seconds(part.to),
        ));
    }
    for n in 0..parts.len() {
        graph.push_str(&format!("[v{n}]"));
    }
    graph.push_str(&format!(
        "concat=n={}:v=1:a=0,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[out]",
        parts.len()
    ));
    graph
}

impl Ffmpeg {
    /// Joins `parts`, in order, into one silent MP4 at `destination` of
    /// `size` at `fps`, encoded by `encoder`, tagged BT.709. Written to a
    /// partial file renamed once complete: a failed or stopped join
    /// leaves no file.
    pub fn join_video(
        &self,
        parts: &[VideoPart],
        size: (u32, u32),
        fps: u32,
        encoder: VideoEncoder,
        destination: &std::path::Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        let parts: Vec<&VideoPart> = parts
            .iter()
            .filter(|part| !part.length().is_zero())
            .collect();
        if parts.is_empty() {
            return Err(MediaError::InvalidPlan("nothing to join"));
        }
        let owned: Vec<VideoPart> = parts.iter().map(|part| (*part).clone()).collect();
        let total = owned.iter().map(VideoPart::length).sum();
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command.arg("-y");
        for part in &owned {
            command.arg("-i").arg(path_arg(&part.path));
        }
        command
            .args(["-filter_complex", &graph(&owned, size, fps)])
            .args(["-map", "[out]", "-an", "-sn", "-dn"])
            .args(encoder.args(COMPOSED_BITRATE, fps))
            .args([
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
            ])
            .arg(path_arg(&partial));
        match process::run(command, monitor, Span::whole(total)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_is_trimmed_fitted_and_joined_in_order() {
        let part = |name: &str, from: u64, to: u64| VideoPart {
            path: PathBuf::from(name),
            from: Duration::from_millis(from),
            to: Duration::from_millis(to),
        };
        let graph = graph(
            &[
                part("a.mp4", 0, 2000),
                part("b.mp4", 0, 3000),
                part("a.mp4", 5000, 8000),
            ],
            (1920, 1080),
            24,
        );
        assert!(
            graph.starts_with("[0:v:0]trim=start=0.000000:end=2.000000,"),
            "{graph}"
        );
        assert!(graph.contains("[2:v:0]trim=start=5.000000:end=8.000000,"));
        assert!(graph.contains("fps=24,scale=1920:1080:force_original_aspect_ratio=increase"));
        assert!(graph.contains("[v0][v1][v2]concat=n=3:v=1:a=0"));
        assert!(graph.ends_with("[out]"));
    }
}
