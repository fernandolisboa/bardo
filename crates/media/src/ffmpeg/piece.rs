//! A highlight's piece (#708, docs/spec/highlights.md *Making*): the
//! stretch of a long video its cut plays, in a file of its own, and that
//! stretch's sound in another. Both start at the same moment, so a time in
//! one is the same time in the other.
//!
//! **The picture is copied**, not encoded, wherever an MP4 can hold it as
//! it is. A copy can only start at a keyframe, which may come long before
//! the moment asked for, and the container may write its times anew: so
//! where the piece starts is never assumed. Every packet that went into it
//! is compared with the packet it came from, and the distance between
//! their times is where the piece starts. A copy whose packets are not all
//! at one distance, or whose first picture does not come out first, is
//! thrown away and the stretch is encoded once, at a high quality.
//!
//! **Times** are the file's own, as `-ss` counts them: from the moment its
//! first stream starts.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use super::process::{self, Span};
use super::{
    Ffmpeg, MediaError, Monitor, VideoEncoder, partial_path, path_arg, remove_partial, seconds,
};

/// Codecs copied into a piece as they are: what an MP4 holds and every
/// build of ffmpeg reads back with its times.
const COPIED: [&str; 4] = ["h264", "hevc", "vp9", "av1"];

/// A keyframe further back than this makes the piece longer than it is
/// worth: the stretch is encoded instead.
const LATEST_KEYFRAME: f64 = 60.0;

/// How far apart, in seconds, the distances of a copy's packets may be:
/// what times rounded to the millisecond in one file and not in the other
/// come to.
const STEADY: f64 = 0.003;

/// How much of its end a copy may lack: what the last picture of a file and
/// the end of its sound are usually apart. One that ends sooner is encoded,
/// its last picture held for as long as there is sound.
const SHORT: f64 = 0.25;

/// The largest side and frame rate of a piece encoded anew.
const LARGEST_SIDE: u32 = 3840;
const FASTEST: f64 = 60.0;

/// Below this many pictures a second, as a slide show or a file of a
/// variable rate may have on average, one is encoded at `USUAL`: each
/// picture then comes within a frame of its time.
const SLOWEST: f64 = 24.0;
const USUAL: f64 = 30.0;

/// Bits spent on each pixel of each frame of a piece encoded anew, and the
/// bitrates it stays between: enough that the cut's own encoding is what
/// is seen.
const BITS_PER_PIXEL: f64 = 0.16;
const BITRATES: (f64, f64) = (8_000_000.0, 60_000_000.0);

/// The rate of a piece's sound, the one the cut is mixed at.
const VOICE_RATE: u32 = 48_000;

/// A gap or an overlap of the sound this long is put right, so it never
/// drifts a frame from the picture; shorter ones are how files round.
const SOUND_SLIP: &str = "0.03";

/// A piece as it came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PieceCut {
    /// The moment of the source the piece starts at, as measured.
    pub start: Duration,
    /// How long the piece is.
    pub length: Duration,
    /// Whether the picture was copied, rather than encoded anew.
    pub copied: bool,
}

/// How much of a source to list the packets of.
#[derive(Debug, Clone, Copy)]
enum Limit {
    One,
    Length(Duration),
}

/// A packet's place in a file, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Packet {
    pts: f64,
    duration: f64,
}

/// Below any time of a file: how ffmpeg writes that there is none.
const NO_TIME: f64 = -9e18;

/// The packets `-f framecrc` listed: `stream, dts, pts, duration, size,
/// checksum`, in the time base a `#tb` line gives.
fn packets(listed: &str) -> Vec<Packet> {
    let mut base = 0.0;
    let mut packets = Vec::new();
    for line in listed.lines() {
        if let Some(tb) = line.strip_prefix("#tb 0:") {
            let mut parts = tb.trim().split('/').map(|part| part.parse::<f64>());
            if let (Some(Ok(top)), Some(Ok(bottom))) = (parts.next(), parts.next())
                && bottom > 0.0
            {
                base = top / bottom;
            }
        } else if !line.starts_with('#') {
            let fields: Vec<&str> = line.split(',').map(str::trim).collect();
            let number = |at: usize| fields.get(at)?.parse::<f64>().ok();
            // A program stream may give a packet no time to be shown at;
            // when it is decoded is then the closest there is.
            let time = |at| number(at).filter(|time| *time > NO_TIME);
            let shown = time(2).or_else(|| time(1));
            if let (Some(pts), Some(duration)) = (shown, number(3)) {
                packets.push(Packet {
                    pts: pts * base,
                    duration: duration * base,
                });
            }
        }
    }
    packets
}

/// Where the first picture and the end of `packets` are.
fn bounds(packets: &[Packet]) -> Option<(f64, f64)> {
    let first = packets.iter().map(|p| p.pts).reduce(f64::min)?;
    let end = packets
        .iter()
        .map(|p| p.pts + p.duration)
        .reduce(f64::max)?;
    Some((first, end))
}

/// How much later than in `piece` each packet is in `source`; `None` when
/// they are not the same packets at one distance.
fn distance(source: &[Packet], piece: &[Packet]) -> Option<f64> {
    if source.len() != piece.len() {
        return None;
    }
    let apart = || source.iter().zip(piece).map(|(a, b)| a.pts - b.pts);
    let least = apart().reduce(f64::min)?;
    let most = apart().reduce(f64::max)?;
    (most - least <= STEADY).then_some((least + most) / 2.0)
}

fn since(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.0))
}

/// The size and rate a stretch is encoded anew at, and its bitrate.
fn encoded_as(width: u32, height: u32, fps: f64) -> (String, String, u32) {
    let fps = if fps.is_finite() && fps >= SLOWEST - 0.1 {
        fps.min(FASTEST)
    } else {
        USUAL
    };
    let shrink = (f64::from(LARGEST_SIDE) / f64::from(width.max(height).max(1))).min(1.0);
    let pixels = f64::from(width) * f64::from(height) * shrink * shrink;
    let bitrate = (pixels * fps * BITS_PER_PIXEL).clamp(BITRATES.0, BITRATES.1);
    let side = |side: &str| format!("'trunc({side}*min(1,{LARGEST_SIDE}/max(iw,ih))/2)*2'");
    (
        format!("scale=w={}:h={}:flags=bicubic", side("iw"), side("ih")),
        format!("{fps:.6}"),
        bitrate as u32,
    )
}

impl Ffmpeg {
    /// Cuts `length` of `source` from `start` into a piece: its picture at
    /// `picture` (MP4) and its sound at `sound` (FLAC), which is silent
    /// where the source is. The piece may start earlier than asked, at the
    /// keyframe before; both files start there. `encoder` is used where
    /// the picture cannot be copied. A failed or stopped cut leaves
    /// neither file.
    pub fn cut_piece(
        &self,
        source: &Path,
        (start, length): (Duration, Duration),
        encoder: VideoEncoder,
        picture: &Path,
        sound: &Path,
        monitor: &dyn Monitor,
    ) -> Result<PieceCut, MediaError> {
        let info = self.probe(source)?;
        let video = info
            .video
            .ok_or_else(|| MediaError::Parse("the file has no picture".into()))?;
        // No further than the file goes: past its end nothing is held.
        let left = info.duration.saturating_sub(start);
        let length = if left.is_zero() {
            length
        } else {
            length.min(left)
        };
        let part = partial_path(picture);
        let voice = partial_path(sound);
        let cut = (|| {
            // The first files of their video: its folder may not be there.
            for folder in [picture.parent(), sound.parent()].into_iter().flatten() {
                std::fs::create_dir_all(folder)?;
            }
            let seek = self.seek_before(source, start)?;
            // Nor further than what is really in it, whatever it says.
            let holds = self.holds_until(source, info.audio.is_some(), seek, start + length)?;
            let length = match holds {
                Some(end) if end <= start => {
                    return Err(MediaError::PastEnd);
                }
                Some(end) if end + since(SHORT) < start + length => end - start,
                _ => length,
            };
            let copied = if COPIED.contains(&video.codec.as_str()) {
                self.copy_picture(source, seek, (start, length), &part, monitor)?
            } else {
                None
            };
            let cut = match copied {
                Some(cut) => cut,
                None => {
                    let (scale, fps, bitrate) = encoded_as(video.width, video.height, video.fps());
                    self.encode_picture(
                        source,
                        seek,
                        (start, length),
                        (&scale, &fps, encoder, bitrate),
                        &part,
                        monitor,
                    )?
                }
            };
            self.cut_sound(
                source,
                info.audio.map(|audio| audio.channels),
                cut,
                &voice,
                monitor,
            )?;
            std::fs::rename(&voice, sound)?;
            std::fs::rename(&part, picture)?;
            Ok(cut)
        })();
        if cut.is_err() {
            remove_partial(&part);
            remove_partial(&voice);
        }
        cut
    }

    /// Where to ask for `source` to be read from, so that the picture on
    /// screen at `start` is there: a file is searched by the order its
    /// pictures are kept in, or by where they may be, and may be entered at
    /// the keyframe after the moment asked. Earlier ones are asked for until
    /// what comes first is no later than `start`, or the file begins.
    fn seek_before(&self, source: &Path, start: Duration) -> Result<Duration, MediaError> {
        let zero = self.clock_start(source)?;
        let mut back = Duration::ZERO;
        loop {
            let seek = start.saturating_sub(back);
            let first = self.first_packet(source, seek)?;
            if seek.is_zero()
                || first.is_some_and(|first| first - zero <= start.as_secs_f64() + STEADY)
            {
                return Ok(seek);
            }
            back = (back * 2).max(Duration::from_secs(1));
        }
    }

    /// When the first picture read of `source` from `seek` is, on the
    /// file's own clock; `None` past the last one.
    fn first_packet(&self, source: &Path, seek: Duration) -> Result<Option<f64>, MediaError> {
        let listed = self.source_packets(source, seek, "0:V:0", Limit::One)?;
        Ok(listed.first().map(|first| first.pts))
    }

    /// Where what `source` holds between `from` and `until` ends, pictures
    /// and sound: a file cut off on its way says it is longer than it is.
    /// `None` when that cannot be told.
    fn holds_until(
        &self,
        source: &Path,
        heard: bool,
        from: Duration,
        until: Duration,
    ) -> Result<Option<Duration>, MediaError> {
        let zero = self.clock_start(source)?;
        let mut end = None;
        for stream in ["0:V:0", "0:a:0"].into_iter().take(1 + usize::from(heard)) {
            let listed = self.source_packets(source, from, stream, Limit::Length(until - from))?;
            let last = bounds(&listed).map(|(_, end)| end - zero);
            end = [end, last].into_iter().flatten().reduce(f64::max);
        }
        Ok(end.map(since))
    }

    /// The packets of a stream of `source` read from `seek`, on the file's
    /// own clock; none where nothing can be read.
    fn source_packets(
        &self,
        source: &Path,
        seek: Duration,
        stream: &str,
        limit: Limit,
    ) -> Result<Vec<Packet>, MediaError> {
        let mut command = self.ffmpeg();
        command.args(["-copyts", "-ss", &seconds(seek)]);
        if let Limit::Length(length) = limit {
            command.args(["-t", &seconds(length)]);
        }
        command
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", stream, "-c", "copy"]);
        if let Limit::One = limit {
            command.args(["-frames", "1"]);
        }
        command.args(["-f", "framecrc", "pipe:1"]);
        match process::output(command) {
            Err(MediaError::Failed { .. }) => Ok(Vec::new()),
            listed => Ok(packets(&String::from_utf8_lossy(&listed?))),
        }
    }

    /// Copies the picture into `part`, reading from `seek`; `None`
    /// when the copy cannot be trusted to be where it is measured to be.
    fn copy_picture(
        &self,
        source: &Path,
        seek: Duration,
        (start, length): (Duration, Duration),
        part: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Option<PieceCut>, MediaError> {
        let zero = self.clock_start(source)?;
        let notes = part.with_extension("packets");
        // Pictures shown before the keyframe but kept after it lean on
        // ones the copy does not have: they are left out.
        const LEADING: &str = "noise=drop=lt(pts\\,startpts)";
        let mut command = self.ffmpeg();
        command
            .args(["-y", "-copyts"])
            .args(["-ss", &seconds(seek)])
            .args(["-t", &seconds(start - seek + length)])
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", "0:V:0", "-c", "copy", "-bsf:v", LEADING])
            .args(["-map_metadata", "-1", "-map_chapters", "-1"])
            .args(["-avoid_negative_ts", "make_zero", "-f", "mp4"])
            .arg(path_arg(part))
            .args(["-map", "0:V:0", "-c", "copy", "-bsf:v", LEADING])
            .args(["-f", "framecrc"])
            .arg(path_arg(&notes));
        let ran = process::run(command, monitor, Span::part(start + length, 0.0, 0.3));
        let listed = std::fs::read_to_string(&notes);
        remove_partial(&notes);
        match ran {
            Err(MediaError::Failed { .. }) => return Ok(None),
            ran => ran?,
        };
        let taken = packets(&listed.unwrap_or_default());
        let Some((clock, held)) = self.piece_packets(part)? else {
            return Ok(None);
        };
        let Some((distance, (first, end))) = distance(&taken, &held).zip(bounds(&held)) else {
            return Ok(None);
        };
        // The moment of the source at the piece's own zero.
        let from = clock + distance - zero;
        let asked = (start.as_secs_f64(), (start + length).as_secs_f64());
        let reached = from + end - clock;
        let whole = from <= asked.0 + STEADY.max(1.0 / FASTEST) || start.is_zero();
        let near = asked.0 - from <= LATEST_KEYFRAME;
        let shown = (first - clock).abs() <= STEADY && self.shows_from_the_start(part)?;
        if from < -STEADY || !whole || !near || !shown || reached + SHORT < asked.1 {
            return Ok(None);
        }
        Ok(Some(PieceCut {
            start: since(from),
            length: since(end - clock),
            copied: true,
        }))
    }

    /// Encodes the picture into `part`, from the very moment asked, reading
    /// from `seek`. Where the pictures end before the stretch does, the last
    /// one stays on.
    fn encode_picture(
        &self,
        source: &Path,
        seek: Duration,
        (start, length): (Duration, Duration),
        (scale, fps, encoder, bitrate): (&str, &str, VideoEncoder, u32),
        part: &Path,
        monitor: &dyn Monitor,
    ) -> Result<PieceCut, MediaError> {
        let rate: f64 = fps.parse().unwrap_or(30.0);
        let mut command = self.ffmpeg();
        command
            // By the file's own clock, as the render reads a piece: the
            // picture on screen when the piece starts may have come before.
            .args(["-y", "-noaccurate_seek", "-ss", &seconds(seek)])
            .arg("-i")
            .arg(path_arg(source))
            .args(["-map", "0:V:0", "-an", "-sn", "-dn"])
            .args([
                "-vf",
                &format!(
                    "{},settb=AVTB,setpts=PTS-{}/TB,\
                     tpad=stop=-1:stop_mode=clone,fps={fps}:start_time=0,\
                     trim=duration={},{scale}",
                    super::finish::DEINTERLACE,
                    seconds(start - seek),
                    seconds(length),
                ),
            ])
            .args(encoder.args(bitrate, rate.round().max(1.0) as u32))
            .args(["-map_metadata", "-1", "-map_chapters", "-1", "-f", "mp4"])
            .arg(path_arg(part));
        process::run(command, monitor, Span::part(length, 0.3, 0.8))?;
        let held = self.piece_packets(part)?;
        let (clock, (_, end)) = held
            .and_then(|(clock, packets)| Some((clock, bounds(&packets)?)))
            .ok_or_else(|| MediaError::Parse("the piece came out empty".into()))?;
        Ok(PieceCut {
            start,
            length: since(end - clock),
            copied: false,
        })
    }

    /// Writes the sound under `cut` to `voice`, as long as the picture:
    /// silent where the source has none.
    fn cut_sound(
        &self,
        source: &Path,
        channels: Option<u32>,
        cut: PieceCut,
        voice: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        let length = seconds(cut.length);
        let mut command = self.ffmpeg();
        command.arg("-y");
        match channels {
            Some(_) => {
                command
                    .args(["-ss", &seconds(cut.start), "-t", &length, "-i"])
                    .arg(path_arg(source))
                    .args(["-map", "0:a:0", "-af"])
                    .arg(format!(
                        "aresample=async=1:min_hard_comp={SOUND_SLIP}:first_pts=0,\
                         apad=whole_dur={length},atrim=duration={length}"
                    ));
            }
            None => {
                command
                    .args(["-f", "lavfi", "-t", &length, "-i"])
                    .arg(format!("anullsrc=r={VOICE_RATE}:cl=mono"));
            }
        }
        command
            .args(["-ac", if channels.unwrap_or(1) > 1 { "2" } else { "1" }])
            .args(["-ar", &VOICE_RATE.to_string(), "-sample_fmt", "s16"])
            .args(["-map_metadata", "-1", "-map_chapters", "-1"])
            .args(["-c:a", "flac", "-f", "flac"])
            .arg(path_arg(voice));
        process::run(command, monitor, Span::part(cut.length, 0.8, 1.0)).map(|_| ())
    }

    /// The packets of the piece at `path`, and where its clock starts.
    fn piece_packets(&self, path: &Path) -> Result<Option<(f64, Vec<Packet>)>, MediaError> {
        let mut command = self.ffmpeg();
        command
            .args(["-copyts", "-i"])
            .arg(path_arg(path))
            .args(["-map", "0:V:0", "-c", "copy", "-f", "framecrc", "pipe:1"]);
        let listed = match process::output(command) {
            // A copy with nothing in it is not even a file to read.
            Err(MediaError::Failed { .. }) => return Ok(None),
            listed => listed?,
        };
        let packets = packets(&String::from_utf8_lossy(&listed));
        Ok(Some((self.clock_start(path)?, packets)))
    }

    /// Whether the first picture that comes out of the piece at `path` is
    /// the one it starts with.
    fn shows_from_the_start(&self, path: &Path) -> Result<bool, MediaError> {
        let mut command = self.ffmpeg();
        command
            .arg("-i")
            .arg(path_arg(path))
            .args([
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-fps_mode",
                "passthrough",
            ])
            .args(["-enc_time_base", "demux", "-f", "framecrc", "pipe:1"]);
        let listed = match process::output(command) {
            Err(MediaError::Failed { .. }) => return Ok(false),
            listed => listed?,
        };
        Ok(packets(&String::from_utf8_lossy(&listed))
            .first()
            .is_some_and(|first| first.pts.abs() <= STEADY))
    }

    /// Where the times of the file at `path` start counting, in seconds.
    fn clock_start(&self, path: &Path) -> Result<f64, MediaError> {
        #[derive(Deserialize)]
        struct Shown {
            format: Format,
        }
        #[derive(Deserialize)]
        struct Format {
            start_time: Option<String>,
        }
        let mut command = self.ffprobe();
        command
            .args(["-of", "json", "-show_entries", "format=start_time", "-i"])
            .arg(path_arg(path));
        let shown: Shown = serde_json::from_slice(&process::output(command)?)
            .map_err(|error| MediaError::Parse(error.to_string()))?;
        Ok(shown
            .format
            .start_time
            .and_then(|start| start.parse().ok())
            .unwrap_or(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(times: &[f64]) -> Vec<Packet> {
        times
            .iter()
            .map(|pts| Packet {
                pts: *pts,
                duration: 0.04,
            })
            .collect()
    }

    #[test]
    fn packets_are_read_in_seconds() {
        let listed = "#software: Lavf\n#tb 0: 1/1000\n#media_type 0: video\n\
                      0,      20020,      20060,       33,     7390, 0xc282687a\n\
                      0,      20053,      20020,       40,     8428, 0xf12cba92, F=0x0\n";
        let packets = packets(listed);
        assert_eq!(packets.len(), 2);
        assert_eq!(bounds(&packets), Some((20.02, 20.093)));
        assert_eq!(bounds(&[]), None);
    }

    #[test]
    fn a_packet_with_no_time_of_its_own_is_where_it_is_decoded() {
        let listed = "#tb 0: 1/1000\n\
                      0,      50500, -9223372036854775808,       33,     7390, 0xc282687a\n";
        assert_eq!(bounds(&packets(listed)).map(|(first, _)| first), Some(50.5));
        // With neither, it says nothing of where anything is.
        let listed = "#tb 0: 1/1000\n\
                      0, -9223372036854775808, -9223372036854775808, 33, 7390, 0xc282687a\n\
                      0, 60000, 60000, 33, 7390, 0xc282687a\n";
        assert_eq!(bounds(&packets(listed)).map(|(first, _)| first), Some(60.0));
    }

    #[test]
    fn a_copy_is_where_all_its_packets_are() {
        let source = at(&[20.0, 20.08, 20.04, 20.12]);
        assert_eq!(
            distance(&source, &at(&[0.5, 0.58, 0.54, 0.62])).map(|d| (d * 1e6).round()),
            Some(19_500_000.0)
        );
        // Times rounded to the millisecond still agree.
        assert!(distance(&source, &at(&[0.5, 0.579, 0.541, 0.62])).is_some());
        // A packet missing, or one moved.
        assert_eq!(distance(&source, &at(&[0.5, 0.58, 0.54])), None);
        assert_eq!(distance(&source, &at(&[0.5, 0.58, 0.54, 0.7])), None);
        assert_eq!(distance(&[], &[]), None);
    }

    #[test]
    fn a_stretch_encoded_anew_is_large_enough_and_never_too_large() {
        let (scale, fps, bitrate) = encoded_as(1920, 1080, 30.0);
        assert!(scale.contains("3840/max(iw,ih)"));
        assert_eq!(fps, "30.000000");
        assert_eq!(bitrate, 9_953_280);
        assert_eq!(encoded_as(640, 360, 25.0).2, 8_000_000);
        let (_, fps, bitrate) = encoded_as(7680, 4320, 120.0);
        assert_eq!((fps.as_str(), bitrate), ("60.000000", 60_000_000));
        for slow in [0.0, 0.78, 15.0, f64::NAN] {
            assert_eq!(encoded_as(1280, 720, slow).1, "30.000000");
        }
        assert_eq!(encoded_as(1280, 720, 23.976).1, "23.976000");
    }
}
