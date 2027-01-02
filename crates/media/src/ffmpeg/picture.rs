//! A picture rewritten as a JPEG of the same size, small enough for a
//! limit: a persona's look drawn larger than every take model reads
//! (#188) is kept this way rather than thrown away, and every look is sent
//! to a take model this way, which drops its metadata (#192). A frame of a
//! video is taken the same way.

use std::path::Path;
use std::time::Duration;

use super::{Ffmpeg, MediaError, partial_path, path_arg, process, remove_partial};

/// JPEG qualities tried in turn (ffmpeg's `-q:v`, lower is better) until
/// the file is small enough.
const QUALITIES: [u8; 4] = [2, 4, 7, 12];

/// Puts a picture over white: a JPEG has no transparency, and what a
/// cutout hides under it is often black.
const OVER_WHITE: &str = "format=rgba,split[picture][white];\
                          [white]drawbox=color=white:t=fill:replace=1[white];\
                          [white][picture]overlay=format=auto";

impl Ffmpeg {
    /// Writes `source` as a JPEG at `destination`, same width and height,
    /// within `max_bytes`, over white where it is transparent.
    pub fn fit_picture(
        &self,
        source: &Path,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        let a_photo = source
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("jpg"));
        let filter = (!a_photo).then_some(OVER_WHITE);
        self.jpeg_filtered(source, None, filter, destination, max_bytes)
    }

    /// Writes the frame of the video at `source` shown at `at` as a JPEG
    /// at `destination`, within `max_bytes`.
    pub fn frame_picture(
        &self,
        source: &Path,
        at: Duration,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.jpeg(source, Some(at), destination, max_bytes)
    }

    /// Writes one end of an AI bridge (#363) as a JPEG at `destination`,
    /// within `max_bytes`: the frame of the video at `source` shown at
    /// `at`, or the still image at `source` with no `at`. With a `size`
    /// the picture is scaled to cover it and cut to it from the middle, so
    /// both ends of a bridge have the same shape; without one it keeps its
    /// own size, rounded down to even sides.
    pub fn bridge_frame(
        &self,
        source: &Path,
        at: Option<Duration>,
        size: Option<(u32, u32)>,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        let filter = match size {
            Some((width, height)) => format!(
                "scale={width}:{height}:force_original_aspect_ratio=increase,\
                 crop={width}:{height},setsar=1"
            ),
            None => "crop=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1".to_owned(),
        };
        self.jpeg_filtered(source, at, Some(&filter), destination, max_bytes)
    }

    /// Writes a still of a reference video's frame board (#389) as a JPEG
    /// at `destination`, within `max_bytes`: the frame of the video at
    /// `source` shown at `at`, scaled down to at most `lines` high, never
    /// up, keeping its shape.
    pub fn board_still(
        &self,
        source: &Path,
        at: Duration,
        lines: u32,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        let filter = format!("scale=-2:'min({lines},ih)',setsar=1");
        self.jpeg_filtered(source, Some(at), Some(&filter), destination, max_bytes)
    }

    /// Writes the picture at `source` as a PNG at `destination`, at most
    /// `side` pixels on its longer side, never larger than it was, what is
    /// see-through in it kept and its metadata left out.
    pub fn small_png(
        &self,
        source: &Path,
        side: u32,
        destination: &Path,
    ) -> Result<(), MediaError> {
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command
            .args(["-y", "-i"])
            .arg(path_arg(source))
            .args(["-map_metadata", "-1", "-frames:v", "1", "-vf"])
            .arg(format!(
                "scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease,\
                 setsar=1,format=rgba"
            ))
            .args(["-c:v", "png", "-f", "image2", "-update", "1"])
            .arg(path_arg(&partial));
        if let Err(error) = process::output(command) {
            remove_partial(&partial);
            return Err(error);
        }
        Ok(std::fs::rename(&partial, destination)?)
    }

    /// One picture of `source`, from `at` for a video, as a JPEG with no
    /// metadata (EXIF, GPS, device) within `max_bytes`.
    fn jpeg(
        &self,
        source: &Path,
        at: Option<Duration>,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        self.jpeg_filtered(source, at, None, destination, max_bytes)
    }

    /// `jpeg`, through the video `filter` when given.
    fn jpeg_filtered(
        &self,
        source: &Path,
        at: Option<Duration>,
        filter: Option<&str>,
        destination: &Path,
        max_bytes: u64,
    ) -> Result<(), MediaError> {
        let partial = partial_path(destination);
        for quality in QUALITIES {
            let mut command = self.ffmpeg();
            command.arg("-y");
            if let Some(at) = at {
                command.args(["-ss", &format!("{:.3}", at.as_secs_f64())]);
            }
            command
                .arg("-i")
                .arg(path_arg(source))
                .args(["-map_metadata", "-1"])
                .args(["-frames:v", "1"]);
            if let Some(filter) = filter {
                command.args(["-vf", filter]);
            }
            command
                .args(["-c:v", "mjpeg", "-q:v", &quality.to_string()])
                .args(["-pix_fmt", "yuvj420p", "-f", "mjpeg"])
                .arg(path_arg(&partial));
            if let Err(error) = process::output(command) {
                remove_partial(&partial);
                return Err(error);
            }
            if std::fs::metadata(&partial)?.len() <= max_bytes {
                std::fs::rename(&partial, destination)?;
                return Ok(());
            }
        }
        remove_partial(&partial);
        Err(MediaError::Io(std::io::Error::other(format!(
            "the picture stays over {max_bytes} bytes at every quality"
        ))))
    }
}
