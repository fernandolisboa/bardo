//! The window that follows who speaks (#710) and the blur behind a whole
//! picture, drawn by the pinned ffmpeg: where the window is on every
//! picture, the same in the preview and the render.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bardo_domain::Finish;
use bardo_media::ffmpeg::{
    ClipSource, Ffmpeg, FrameSize, Framing, Output, PathPoint, RenderPlan, VideoClip, VideoEncoder,
};

fn ffmpeg() -> Ffmpeg {
    Ffmpeg::locate().expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
}

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bardo-framing-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Red on the left and blue on the right for a second, then the other way
/// round, 25 pictures a second.
fn swapped_sides(dir: &Path) -> PathBuf {
    let path = dir.join("swapped.mp4");
    let output = Command::new(ffmpeg().ffmpeg_path())
        .args(["-v", "error", "-y", "-nostdin"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=320x360:r=25:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=320x360:r=25:d=2",
            "-filter_complex",
            "[0:v][1:v]hstack,split[a][b];[b]hflip,trim=start=1,setpts=PTS-STARTPTS[c];\
             [a]trim=end=1[d];[d][c]concat=n=2:v=1:a=0,format=yuv420p",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2M",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

/// A plan of one stretch of a piece, in this framing.
fn framed(picture: &Path, from: f64, length: f64, framing: Framing) -> RenderPlan {
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Piece(picture.to_owned()),
            start: secs(from),
            duration: secs(length),
            framing,
            transition: None,
            motion: None,
            slowed: None,
            offset: Duration::ZERO,
            finish: Finish::None,
        }],
        audio: Vec::new(),
        captions: None,
        skipped: Duration::ZERO,
        credits: Vec::new(),
        extras: Default::default(),
    }
}

fn point(at: f64, x: f32) -> PathPoint {
    PathPoint {
        at: secs(at),
        x,
        y: 0.5,
    }
}

/// The frames of a preview of `plan`, 90×160, BGRA.
fn frames_of(plan: &RenderPlan, from: f64) -> Vec<Vec<u8>> {
    ffmpeg()
        .preview(plan, secs(from), FrameSize::new(90, 160), (30, 1))
        .unwrap()
        .map(|frame| frame.bgra.to_vec())
        .collect()
}

fn is_red(frame: &[u8], x: usize, y: usize) -> bool {
    let at = (y * 90 + x) * 4;
    frame[at + 2] > 180 && frame[at] < 80
}

#[test]
fn a_window_jumps_on_the_very_picture_the_shot_changes() {
    let dir = scratch("jump");
    let source = swapped_sides(&dir);
    // Off the pictures of the source and of the output alike, and with the
    // preview started somewhere inside the stretch.
    for (from, length, preview) in [(0.0, 1.8, 0.0), (0.373, 1.4, 0.0), (0.12, 1.6, 0.5)] {
        let path = Framing::Path(vec![
            point(0.0, 0.05),
            point(1.0, 0.05),
            point(1.0, 0.95),
            point(2.0, 0.95),
        ]);
        let frames = frames_of(&framed(&source, from, length, path), preview);
        let expected = ((length - preview) * 30.0).round() as usize;
        assert_eq!(frames.len(), expected);
        for (index, frame) in frames.iter().enumerate() {
            for x in [4, 45, 85] {
                assert!(
                    is_red(frame, x, 80),
                    "from {from}, picture {index}: the other side at {x}"
                );
            }
        }
    }
}

#[test]
fn a_gliding_window_is_where_it_should_be_in_the_preview_and_the_render() {
    let dir = scratch("glide");
    let source = swapped_sides(&dir);
    // Over a second it goes from all red to all blue, past the middle.
    let path = Framing::Path(vec![point(0.0, 0.0), point(0.9, 1.0)]);
    let plan = framed(&source, 0.0, 0.95, path);
    // How much of a frame's middle row is red.
    let red = |frame: &[u8]| (0..90).filter(|x| is_red(frame, *x, 80)).count() as f64 / 90.0;
    let previewed: Vec<f64> = frames_of(&plan, 0.0)
        .iter()
        .map(|frame| red(frame))
        .collect();
    // The window is 202.5 of the picture's 640 across; red is its left half.
    for (index, seen) in previewed.iter().enumerate() {
        let left = (640.0 - 202.5) * (index as f64 / 27.0).min(1.0);
        let wanted = ((320.0 - left) / 202.5).clamp(0.0, 1.0);
        assert!(
            (seen - wanted).abs() < 0.05,
            "picture {index}: {seen} of {wanted}"
        );
    }
    let rendered = dir.join("glide-out.mp4");
    let ffmpeg = ffmpeg();
    let output = Output {
        size: FrameSize::new(90, 160),
        fps: (30, 1),
        encoder: VideoEncoder::OpenH264,
        video_bitrate: 2_000_000,
        audio_bitrate: 128_000,
    };
    ffmpeg.render(&plan, &output, None, &rendered, &()).unwrap();
    for index in [3, 10, 14, 18, 26] {
        let frame = ffmpeg
            .frame_at(
                &rendered,
                secs(index as f64 / 30.0 - 0.01),
                FrameSize::new(90, 160),
            )
            .unwrap();
        assert!(
            (red(&frame.bgra) - previewed[index]).abs() < 0.05,
            "picture {index}"
        );
    }
}

#[test]
fn a_way_of_thousands_of_points_is_not_too_deep_or_too_long_for_ffmpeg() {
    let dir = scratch("long-way");
    let source = swapped_sides(&dir);
    // More to say than Windows takes on a command line.
    let points = (0..2_400)
        .map(|step| point(f64::from(step) / 3_000.0, (step % 2) as f32 / 10.0))
        .collect();
    let plan = framed(&source, 0.0, 0.9, Framing::Path(points));
    assert_eq!(frames_of(&plan, 0.0).len(), 27);
    let output = Output {
        size: FrameSize::new(90, 160),
        fps: (30, 1),
        encoder: VideoEncoder::OpenH264,
        video_bitrate: 2_000_000,
        audio_bitrate: 128_000,
    };
    let rendered = dir.join("long-way-out.mp4");
    (ffmpeg().render(&plan, &output, None, &rendered, &())).unwrap();
}

#[test]
fn a_whole_picture_sits_over_a_blur_of_itself() {
    let dir = scratch("blur");
    let source = swapped_sides(&dir);
    let plan = framed(&source, 0.0, 0.5, Framing::Blur);
    let frames = frames_of(&plan, 0.0);
    assert_eq!(frames.len(), 15);
    let at = |x: usize, y: usize| {
        let at = (y * 90 + x) * 4;
        frames[7][at..at + 3].to_vec()
    };
    // The picture is 51 high, in the middle: red left, blue right.
    assert!(is_red(&frames[7], 10, 80) && !is_red(&frames[7], 80, 80));
    // Above and below it, its own colours, darker, melting together.
    for y in [6, 152] {
        let (left, middle, right) = (at(3, y), at(45, y), at(86, y));
        assert!(left[2] > 100 && left[2] < 230, "{left:?}");
        assert!(right[0] > 100 && right[0] < 230, "{right:?}");
        assert!(middle[0] > 20 && middle[2] > 20, "{middle:?}");
    }
}
