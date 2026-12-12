//! Composed clips through the pinned sidecar (#503): a flat colour comes
//! back within 2 levels, a clip has the scene's length and frame count,
//! and cancelling leaves no file. Needs `cargo xtask fetch-ffmpeg`.

use std::cell::Cell;
use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    Composition, ContentLanguage, FrameShape, Rgb, STARTING_GRAPHICS, SceneWords, VideoCodec,
    entrances,
};
use bardo_media::composed::{ComposeError, ComposedScene, Layout, Shaper, draw_clip, frame_count};
use bardo_media::ffmpeg::{Ffmpeg, FrameSink, Monitor, VideoEncoder};

fn ffmpeg() -> Ffmpeg {
    Ffmpeg::locate().expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bardo-composed-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn encoder(ffmpeg: &Ffmpeg) -> VideoEncoder {
    ffmpeg
        .detect_encoders()
        .software(VideoCodec::H264)
        .expect("a software H.264 encoder")
}

#[test]
fn a_flat_colour_survives_the_encoder_within_two_levels() {
    let ffmpeg = ffmpeg();
    let dir = scratch("flat");
    let clip = dir.join("flat.mp4");
    let size = (320, 240);
    for colour in [
        Rgb(0x0e, 0x17, 0x26),
        Rgb(0xf2, 0xb2, 0x33),
        Rgb(0x2a, 0x9d, 0x8f),
    ] {
        let mut sink = ffmpeg
            .composed_writer(&clip, size, encoder(&ffmpeg))
            .unwrap();
        let frame: Vec<u8> = std::iter::repeat_n([colour.0, colour.1, colour.2, 255], 320 * 240)
            .flatten()
            .collect();
        for _ in 0..15 {
            sink.write(&frame).unwrap();
        }
        sink.finish().unwrap();
        let mut frames = ffmpeg
            .video_frames(
                &clip,
                Duration::ZERO,
                Duration::from_millis(500),
                30_000,
                size,
            )
            .unwrap();
        let read = frames.next_frame().unwrap().expect("a frame");
        let centre = (120 * 320 + 160) * 3;
        let got = &read.rgb[centre..centre + 3];
        for (got, want) in got.iter().zip([colour.0, colour.1, colour.2]) {
            assert!(
                got.abs_diff(want) <= 2,
                "{colour}: read {:?}",
                &read.rgb[centre..centre + 3]
            );
        }
    }
}

fn layout(shape: FrameShape, length: Duration) -> Layout {
    let composition = Composition::read(
        r#"{"format":1,"design":"comparison","title":"Até onde","items":[
            {"label":"A","value":"24.9"},{"label":"B","value":"20.8"}]}"#,
    )
    .unwrap();
    let graphics = STARTING_GRAPHICS[1].graphics;
    let timing = entrances(&composition.elements(), &SceneWords::default(), length);
    let mut shaper = Shaper::new(graphics.type_pair).unwrap();
    Layout::new(
        &ComposedScene {
            composition: &composition,
            graphics: &graphics,
            language: ContentLanguage::Portuguese,
            shape,
            entrances: &timing,
        },
        &mut shaper,
    )
}

#[derive(Default)]
struct Watch {
    progress: Cell<f32>,
    stop_after: Option<f32>,
}

impl Monitor for Watch {
    fn should_stop(&self) -> bool {
        self.stop_after
            .is_some_and(|share| self.progress.get() >= share)
    }

    fn progress(&self, fraction: f32) {
        self.progress.set(fraction);
    }
}

#[test]
fn a_clip_has_the_scenes_length_and_every_frame() {
    let ffmpeg = ffmpeg();
    let dir = scratch("length");
    let clip = dir.join("clip.mp4");
    let length = Duration::from_millis(2_500);
    let layout = layout(FrameShape::Landscape, length);
    let sink = ffmpeg
        .composed_writer(&clip, layout.size(), encoder(&ffmpeg))
        .unwrap();
    let watch = Watch::default();
    draw_clip(&layout, length, 4, sink, &watch).unwrap();
    assert_eq!(watch.progress.get(), 1.0);
    let info = ffmpeg.probe(&clip).unwrap();
    let video = info.video.expect("a video stream");
    assert_eq!((video.width, video.height), (1920, 1080));
    assert_eq!(video.fps(), 30.0);
    assert_eq!(frame_count(length), 75);
    assert!(
        (info.duration.as_secs_f64() - 2.5).abs() < 0.04,
        "{:?}",
        info.duration
    );
}

#[test]
fn cancelling_closes_the_pipe_and_leaves_no_file() {
    let ffmpeg = ffmpeg();
    let dir = scratch("cancel");
    let clip = dir.join("clip.mp4");
    let length = Duration::from_secs(3);
    let layout = layout(FrameShape::Vertical, length);
    let sink: Box<dyn FrameSink> = ffmpeg
        .composed_writer(&clip, layout.size(), encoder(&ffmpeg))
        .unwrap();
    let watch = Watch {
        stop_after: Some(0.2),
        ..Watch::default()
    };
    let result = draw_clip(&layout, length, 2, sink, &watch);
    assert!(matches!(result, Err(ComposeError::Cancelled)), "{result:?}");
    assert!(!clip.exists());
    assert!(
        std::fs::read_dir(&dir).unwrap().next().is_none(),
        "no partial file is left"
    );
}

/// The spec's *Speed*: a 4-second clip took 0.9 to 1.3 s on four threads
/// on GitHub's runners in the spike. Held to a loose bound here, so a
/// slow runner does not fail it; the time is printed for the PR.
#[test]
fn a_four_second_clip_is_made_in_seconds() {
    let ffmpeg = ffmpeg();
    let dir = scratch("speed");
    for shape in [FrameShape::Vertical, FrameShape::Landscape] {
        let clip = dir.join(format!("{}.mp4", shape.code().replace(':', "x")));
        let length = Duration::from_secs(4);
        let layout = layout(shape, length);
        let sink = ffmpeg
            .composed_writer(&clip, layout.size(), encoder(&ffmpeg))
            .unwrap();
        let started = std::time::Instant::now();
        draw_clip(&layout, length, 4, sink, &()).unwrap();
        let took = started.elapsed();
        eprintln!("composed clip, 4 s, {shape:?}: {took:?}");
        assert!(took < Duration::from_secs(20), "{shape:?} took {took:?}");
    }
}
