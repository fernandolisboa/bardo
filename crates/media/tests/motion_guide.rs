//! Motion guides through the pinned sidecar (#622): a guide becomes a
//! silent MP4 at its own frame rate and size, tall included, whose
//! pictures are the renderer's; cancelling leaves no file. Needs
//! `cargo xtask fetch-ffmpeg`.

use std::cell::Cell;
use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{GuidePass, MotionGuide};
use bardo_media::ffmpeg::{Ffmpeg, Monitor};
use bardo_media::motion_guide::{
    GuideDevice, GuideError, GuideRenderer, RustGuide, contact_sheet, export_guide,
};
use bardo_media::{BundledFfmpeg, MediaEngine};

const STARTER: &str = include_str!("../../domain/src/motion_guide/scenes/starter.json");

fn ffmpeg() -> Ffmpeg {
    Ffmpeg::locate().expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bardo-guide-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_guide_becomes_a_silent_mp4_at_its_rate_and_size() {
    let guide = MotionGuide::parse(STARTER).unwrap();
    let media = BundledFfmpeg::new();
    let dir = scratch("export");
    for size in [(320, 180), (180, 320)] {
        let clip = dir.join(format!("guide-{}x{}.mp4", size.0, size.1));
        let device = export_guide(
            &RustGuide::processor(),
            &media,
            &guide,
            GuidePass::Guide,
            size,
            &clip,
            &(),
        )
        .unwrap();
        assert_eq!(device, GuideDevice::Cpu);
        let info = media.probe(&clip).unwrap();
        assert!(info.audio.is_none(), "a guide has no sound");
        let video = info.video.expect("a picture");
        assert_eq!((video.width, video.height), size);
        assert_eq!(video.fps(), f64::from(guide.fps()));
        let length = Duration::from_millis(guide.duration_ms());
        assert!(
            info.duration.abs_diff(length) <= Duration::from_millis(50),
            "{:?} for {length:?}",
            info.duration
        );
    }
}

#[test]
fn the_encoded_pictures_are_the_renderers() {
    let guide = MotionGuide::parse(STARTER).unwrap();
    let media = BundledFfmpeg::new();
    let dir = scratch("pictures");
    let clip = dir.join("guide.mp4");
    let size = (320, 180);
    export_guide(
        &RustGuide::processor(),
        &media,
        &guide,
        GuidePass::Ids,
        size,
        &clip,
        &(),
    )
    .unwrap();
    let mut drawn = vec![];
    RustGuide::processor()
        .draw(&guide, GuidePass::Ids, 320, 180, 0..1, &(), &mut |f| {
            drawn = f.to_vec();
            Ok(())
        })
        .unwrap();
    let mut frames = ffmpeg()
        .video_frames(
            &clip,
            Duration::ZERO,
            Duration::from_millis(40),
            24_000,
            size,
        )
        .unwrap();
    let read = frames.next_frame().unwrap().expect("a frame");
    let mean = read
        .rgb
        .iter()
        .zip(&drawn)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / drawn.len() as f64;
    // H.264 at 4:2:0 blurs the colours' edges, nothing more.
    assert!(mean < 6.0, "mean difference {mean}");
}

struct StopAt<'a>(&'a Cell<f32>);

impl Monitor for StopAt<'_> {
    fn should_stop(&self) -> bool {
        self.0.get() >= 0.25
    }

    fn progress(&self, fraction: f32) {
        self.0.set(fraction);
    }
}

#[test]
fn a_cancelled_export_leaves_no_file() {
    let guide = MotionGuide::parse(STARTER).unwrap();
    let media = BundledFfmpeg::new();
    let dir = scratch("cancel");
    let clip = dir.join("guide.mp4");
    let progress = Cell::new(0.0);
    let error = export_guide(
        &RustGuide::processor(),
        &media,
        &guide,
        GuidePass::Guide,
        (320, 180),
        &clip,
        &StopAt(&progress),
    )
    .unwrap_err();
    assert!(matches!(error, GuideError::Cancelled), "{error}");
    assert!(!clip.exists());
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "no partial file"
    );
}

#[test]
fn a_contact_sheet_saves_as_a_picture() {
    let guide = MotionGuide::parse(STARTER).unwrap();
    let dir = scratch("sheet");
    let path = dir.join("sheet.png");
    let sheet = contact_sheet(
        &RustGuide::processor(),
        &guide,
        GuidePass::Guide,
        (1080, 1920),
        &(),
    )
    .unwrap();
    std::fs::write(&path, sheet.png().unwrap()).unwrap();
    let read = image::open(&path).unwrap().to_rgb8();
    assert_eq!(read.dimensions(), (sheet.width, sheet.height));
    assert_eq!(read.as_raw(), &sheet.rgb);
}
