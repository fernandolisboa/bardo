//! What a media file holds, from `ffprobe`'s JSON.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use super::{Ffmpeg, MediaError, path_arg, process};

#[derive(Debug, Clone, PartialEq)]
pub struct MediaInfo {
    pub duration: Duration,
    /// The first video stream, if any (cover art in audio files is not one).
    pub video: Option<VideoStream>,
    /// The first audio stream, if any.
    pub audio: Option<AudioStream>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoStream {
    pub codec: String,
    /// The picture's size as it is shown, turned if the file says so.
    pub width: u32,
    pub height: u32,
    /// Frames per second, as a fraction (30000/1001 for 29.97).
    pub frame_rate: (u32, u32),
}

impl VideoStream {
    pub fn fps(&self) -> f64 {
        f64::from(self.frame_rate.0) / f64::from(self.frame_rate.1.max(1))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u32,
}

/// What a file's own tags say of the video, as they were written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    /// The web address of the original, when a tag is one.
    pub address: Option<String>,
}

impl Ffmpeg {
    /// [`Self::probe`], with the file's tags.
    pub fn probe_tagged(&self, path: &Path) -> Result<(MediaInfo, FileTags), MediaError> {
        let mut command = self.ffprobe();
        command
            .args(["-print_format", "json", "-show_format", "-show_streams"])
            .arg(path_arg(path));
        let json = process::output(command)?;
        Ok((parse(&json)?, parse_tags(&json)?))
    }

    /// Reads duration and streams. Fast: ffprobe reads headers, not frames.
    pub fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        let mut command = self.ffprobe();
        command
            .args(["-print_format", "json", "-show_format", "-show_streams"])
            .arg(path_arg(path));
        let json = process::output(command)?;
        parse(&json)
    }

    /// Reads a file downloaded from a media bank as [`Self::probe`] does,
    /// through the `file` protocol alone and with `demuxer` (the one of the
    /// kind its first bytes showed) forced: a playlist, or a reference to
    /// another file or address inside it, is never followed.
    pub fn probe_downloaded(&self, path: &Path, demuxer: &str) -> Result<MediaInfo, MediaError> {
        let mut command = self.ffprobe();
        let mut input = std::ffi::OsString::from("file:");
        input.push(path_arg(path));
        command
            .args(["-protocol_whitelist", "file", "-f", demuxer])
            .args(["-print_format", "json", "-show_format", "-show_streams"])
            .arg(input);
        let json = process::output(command)?;
        parse(&json)
    }
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    side_data_list: Vec<SideData>,
}

impl Stream {
    /// Whether players turn the picture on its side to show it, as ffmpeg
    /// does before any filter: a phone held upright records that way.
    fn is_turned(&self) -> bool {
        self.side_data_list
            .iter()
            .filter_map(|data| data.rotation)
            .any(|degrees| (degrees.abs() % 180.0 - 90.0).abs() < 1.0)
    }
}

#[derive(Deserialize)]
struct SideData {
    rotation: Option<f64>,
}

#[derive(Deserialize, Default)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct Format {
    format_name: Option<String>,
    duration: Option<String>,
    /// Names in any case: Matroska writes them in capitals.
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

impl Format {
    /// Whether ffmpeg read the file as a still picture (`image2` for
    /// JPEG and BMP, `png_pipe`, `webp_pipe`…), which it gives a one-frame
    /// length to.
    fn is_still(&self) -> bool {
        self.format_name
            .as_deref()
            .is_some_and(|name| name == "image2" || name.ends_with("_pipe"))
    }
}

fn parse(json: &[u8]) -> Result<MediaInfo, MediaError> {
    let probe: Probe =
        serde_json::from_slice(json).map_err(|error| MediaError::Parse(error.to_string()))?;
    // A picture has no length, whatever ffmpeg says.
    let duration = if probe.format.is_still() {
        Duration::ZERO
    } else {
        probe
            .format
            .duration
            .as_deref()
            .and_then(|seconds| seconds.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map(Duration::from_secs_f64)
            .ok_or_else(|| MediaError::Parse("no duration".into()))?
    };
    let video = probe
        .streams
        .iter()
        .find(|stream| {
            stream.codec_type.as_deref() == Some("video") && stream.disposition.attached_pic == 0
        })
        .and_then(|stream| {
            let (mut width, mut height) = (stream.width?, stream.height?);
            if stream.is_turned() {
                (width, height) = (height, width);
            }
            Some(VideoStream {
                codec: stream.codec_name.clone().unwrap_or_default(),
                width,
                height,
                frame_rate: [&stream.avg_frame_rate, &stream.r_frame_rate]
                    .into_iter()
                    .find_map(|rate| rate.as_deref().and_then(fraction))?,
            })
        });
    let audio = probe
        .streams
        .iter()
        .find(|stream| stream.codec_type.as_deref() == Some("audio"))
        .map(|stream| AudioStream {
            codec: stream.codec_name.clone().unwrap_or_default(),
            sample_rate: stream
                .sample_rate
                .as_deref()
                .and_then(|rate| rate.parse().ok())
                .unwrap_or(0),
            channels: stream.channels.unwrap_or(0),
        });
    Ok(MediaInfo {
        duration,
        video,
        audio,
    })
}

fn parse_tags(json: &[u8]) -> Result<FileTags, MediaError> {
    let probe: Probe =
        serde_json::from_slice(json).map_err(|error| MediaError::Parse(error.to_string()))?;
    let tags = &probe.format.tags;
    // The first of `names` that says something.
    let tag = |names: &[&str]| {
        names.iter().find_map(|name| {
            tags.iter()
                .find(|(held, value)| held.eq_ignore_ascii_case(name) && !value.trim().is_empty())
                .map(|(_, value)| value.trim().to_owned())
        })
    };
    // Files saved from the web keep where they came from in one of these;
    // a comment counts only when it is an address and nothing else.
    let address = ["purl", "url", "comment"].iter().find_map(|name| {
        tag(&[name]).filter(|value| {
            let lower = value.to_ascii_lowercase();
            (lower.starts_with("https://") || lower.starts_with("http://"))
                && !value.contains(char::is_whitespace)
        })
    });
    Ok(FileTags {
        title: tag(&["title"]),
        artist: tag(&["artist", "author", "album_artist"]),
        address,
    })
}

/// "30000/1001" → (30000, 1001); "0/0" (unknown) → None.
fn fraction(text: &str) -> Option<(u32, u32)> {
    let (numerator, denominator) = text.split_once('/')?;
    let numerator: u32 = numerator.parse().ok()?;
    let denominator: u32 = denominator.parse().ok()?;
    (numerator > 0 && denominator > 0).then_some((numerator, denominator))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIP: &str = r#"{
        "streams": [
            {"codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080,
             "avg_frame_rate": "30000/1001", "r_frame_rate": "30000/1001",
             "disposition": {"attached_pic": 0}},
            {"codec_type": "audio", "codec_name": "aac", "sample_rate": "48000", "channels": 2}
        ],
        "format": {"duration": "5.005000"}
    }"#;

    #[test]
    fn reads_streams_and_duration() {
        let info = parse(CLIP.as_bytes()).unwrap();
        assert_eq!(info.duration, Duration::from_micros(5_005_000));
        let video = info.video.unwrap();
        assert_eq!((video.width, video.height), (1920, 1080));
        assert_eq!(video.frame_rate, (30000, 1001));
        assert!((video.fps() - 29.97).abs() < 0.01);
        let audio = info.audio.unwrap();
        assert_eq!(
            (audio.codec.as_str(), audio.sample_rate, audio.channels),
            ("aac", 48000, 2)
        );
    }

    #[test]
    fn a_picture_the_file_turns_has_the_size_it_is_shown_at() {
        for (degrees, size) in [
            ("-90", (1080, 1920)),
            ("90.0", (1080, 1920)),
            ("270", (1080, 1920)),
            ("180", (1920, 1080)),
            ("0", (1920, 1080)),
        ] {
            let turned = format!(
                r#""height": 1080, "side_data_list": [{{"side_data_type": "Content light"}},
                    {{"side_data_type": "Display Matrix", "rotation": {degrees}}}],"#
            );
            let json = CLIP.replace(r#""height": 1080,"#, &turned);
            let video = parse(json.as_bytes()).unwrap().video.unwrap();
            assert_eq!((video.width, video.height), size, "{degrees}");
        }
    }

    #[test]
    fn reads_the_files_tags_whatever_their_case() {
        let tags = |tags: &str| {
            parse_tags(format!(r#"{{"format": {{"duration": "1", "tags": {tags}}}}}"#).as_bytes())
                .unwrap()
        };
        assert_eq!(
            tags(
                r#"{"TITLE": " A talk ", "ARTIST": "Someone", "encoder": "x",
                    "COMMENT": "https://example.com/talk"}"#
            ),
            FileTags {
                title: Some("A talk".into()),
                artist: Some("Someone".into()),
                address: Some("https://example.com/talk".into()),
            }
        );
        assert_eq!(
            tags(r#"{"title": "", "comment": "see https://example.com", "album_artist": "Band"}"#),
            FileTags {
                artist: Some("Band".into()),
                ..FileTags::default()
            }
        );
        assert_eq!(parse_tags(CLIP.as_bytes()).unwrap(), FileTags::default());
    }

    #[test]
    fn cover_art_is_not_video() {
        let json = r#"{
            "streams": [
                {"codec_type": "audio", "codec_name": "mp3", "sample_rate": "44100", "channels": 1},
                {"codec_type": "video", "codec_name": "mjpeg", "width": 500, "height": 500,
                 "avg_frame_rate": "0/0", "r_frame_rate": "90000/1",
                 "disposition": {"attached_pic": 1}}
            ],
            "format": {"duration": "3.0"}
        }"#;
        let info = parse(json.as_bytes()).unwrap();
        assert!(info.video.is_none());
        assert_eq!(info.audio.unwrap().codec, "mp3");
    }

    #[test]
    fn unknown_average_rate_falls_back_to_the_base_rate() {
        assert_eq!(fraction("0/0"), None);
        let json = r#"{"streams": [{"codec_type": "video", "width": 2, "height": 2,
            "avg_frame_rate": "0/0", "r_frame_rate": "25/1"}], "format": {"duration": "1"}}"#;
        assert_eq!(
            parse(json.as_bytes()).unwrap().video.unwrap().frame_rate,
            (25, 1)
        );
    }

    #[test]
    fn a_still_picture_has_no_length() {
        for (format, duration) in [("image2", r#""0.040000""#), ("png_pipe", "null")] {
            let json = format!(
                r#"{{"streams": [{{"codec_type": "video", "codec_name": "mjpeg",
                "width": 640, "height": 360, "avg_frame_rate": "0/0",
                "r_frame_rate": "25/1"}}],
                "format": {{"format_name": "{format}", "duration": {duration}}}}}"#
            );
            let info = parse(json.as_bytes()).unwrap();
            assert!(info.duration.is_zero(), "{format}");
            assert!(info.video.is_some(), "{format}");
        }
    }

    #[test]
    fn no_duration_is_an_error() {
        let json = r#"{"streams": [], "format": {}}"#;
        assert!(matches!(parse(json.as_bytes()), Err(MediaError::Parse(_))));
    }
}
