//! A still that moves with depth (#480), drawn by the pinned ffmpeg: two
//! pictures zoomed and panned, their first, middle and last frames held to
//! the ones looked at when it was built (`fixtures/depth`). Their depth is
//! pinned too: `bardo-vision`'s tests hold the model to it.
//! `BARDO_WRITE_GOLDEN=1` draws the frames again.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bardo_domain::{Finish, Motion, MotionKind, MotionStrength};
use bardo_media::ffmpeg::{
    self, ClipSource, Ffmpeg, FrameSize, Framing, RenderPlan, VideoClip, View,
};
use image::{Rgb, RgbImage};

const SIZE: FrameSize = FrameSize::new(640, 360);
const FRAMES: usize = 60;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/depth")
        .join(name)
}

fn plan(still: &str, kind: MotionKind, depth: bool) -> RenderPlan {
    let length = Duration::from_secs(2);
    let (from, to) = Motion::new(kind, MotionStrength::Medium).views();
    let view = |view: bardo_domain::MotionView| View {
        zoom: view.zoom,
        x: view.x,
        y: view.y,
    };
    RenderPlan {
        video: vec![VideoClip {
            source: ClipSource::Still(fixture(&format!("{still}.jpg"))),
            start: Duration::ZERO,
            duration: length,
            framing: Framing::Crop { x: 0.5, y: 0.5 },
            transition: None,
            motion: Some(ffmpeg::Motion {
                from: view(from),
                to: view(to),
                length,
                elapsed: Duration::ZERO,
            }),
            depth: depth.then(|| fixture(&format!("{still}-depth.png"))),
            slowed: None,
            offset: Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }],
        audio: Vec::new(),
        captions: None,
        credits: Vec::new(),
        extras: Default::default(),
        skipped: Duration::ZERO,
    }
}

fn all(plan: &RenderPlan) -> Vec<RgbImage> {
    Ffmpeg::locate()
        .expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
        .preview(plan, Duration::ZERO, SIZE, (30, 1))
        .unwrap()
        .map(|frame| {
            RgbImage::from_fn(SIZE.width, SIZE.height, |x, y| {
                let bgra = &frame.bgra[((y * SIZE.width + x) * 4) as usize..];
                Rgb([bgra[2], bgra[1], bgra[0]])
            })
        })
        .collect()
}

/// The first, middle and last frames of the plan.
fn moments(plan: &RenderPlan) -> [RgbImage; 3] {
    let frames = all(plan);
    assert_eq!(frames.len(), FRAMES);
    [0, FRAMES / 2, FRAMES - 1].map(|frame| frames[frame].clone())
}

/// How far apart two pictures are, a channel of a pixel on average.
fn apart(a: &RgbImage, b: &RgbImage) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    sum as f64 / a.len() as f64
}

fn check(still: &str, kind: MotionKind) {
    let deep = moments(&plan(still, kind, true));
    let flat = moments(&plan(still, kind, false));
    let name = fixture(&format!("{still}-{}.jpg", kind.code()));
    if std::env::var_os("BARDO_WRITE_GOLDEN").is_some() {
        let mut sheet = RgbImage::new(SIZE.width * 3, SIZE.height);
        for (moment, frame) in (0_i64..).zip(&deep) {
            image::imageops::replace(&mut sheet, frame, moment * i64::from(SIZE.width), 0);
        }
        let file = std::fs::File::create(&name).unwrap();
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, 88)
            .encode_image(&sheet)
            .unwrap();
    }
    let sheet = image::open(&name).unwrap().to_rgb8();
    for (moment, (deep, flat)) in deep.iter().zip(&flat).enumerate() {
        let left = moment as u32 * SIZE.width;
        let golden = image::imageops::crop_imm(&sheet, left, 0, SIZE.width, SIZE.height).to_image();
        let off = apart(deep, &golden);
        assert!(off < 5.0, "{still} {kind}, moment {moment}: {off:.2} apart");
        // It starts where it does without depth, and then leaves it.
        let without = apart(deep, flat);
        if moment == 0 {
            assert!(without < 0.5, "{still} {kind}: starts {without:.2} apart");
        } else {
            assert!(
                without > 1.5 * off,
                "{still} {kind}: {without:.2}, {off:.2}"
            );
        }
    }
}

/// Stills with depth share what draws them: each keeps its own frames,
/// whatever plays around it.
#[test]
fn stills_with_depth_one_after_the_other_keep_their_own_frames() {
    let alone = |still: &str, kind, depth| moments(&plan(still, kind, depth));
    let clip = |still: &str, kind, depth| plan(still, kind, depth).video.remove(0);
    let mut cut = plan("iceland", MotionKind::ZoomIn, true);
    cut.video = vec![
        clip("iceland", MotionKind::ZoomIn, true),
        clip("harvesters", MotionKind::PanRight, true),
        clip("harvesters", MotionKind::ZoomIn, false),
        clip("iceland", MotionKind::PanRight, true),
    ];
    // Into the last by a transition, half of it before the cut.
    cut.video[3].transition = Some(ffmpeg::Transition {
        kind: bardo_domain::TransitionKind::ALL[0],
        before: Duration::from_millis(200),
        after: Duration::from_millis(200),
    });
    // The clip makes six frames more, and moves on through them.
    if let Some(motion) = &mut cut.video[3].motion {
        motion.length += Duration::from_millis(200);
    }
    let frames = all(&cut);
    assert_eq!(frames.len(), FRAMES * 4);
    for (place, still, kind, depth) in [
        (0, "iceland", MotionKind::ZoomIn, true),
        (1, "harvesters", MotionKind::PanRight, true),
        (2, "harvesters", MotionKind::ZoomIn, false),
    ] {
        let alone = alone(still, kind, depth);
        for (moment, frame) in [0, FRAMES / 2].into_iter().enumerate() {
            let off = apart(&frames[place * FRAMES + frame], &alone[moment]);
            assert!(off < 0.5, "clip {place}, frame {frame}: {off:.2} apart");
        }
    }
    let last = alone("iceland", MotionKind::PanRight, true);
    let off = apart(&frames[FRAMES * 4 - 1], &last[2]);
    assert!(off < 0.5, "the last frame: {off:.2} apart");
}

#[test]
fn a_photograph_zoomed_with_depth_keeps_its_frames() {
    check("iceland", MotionKind::ZoomIn);
}

#[test]
fn a_photograph_panned_with_depth_keeps_its_frames() {
    check("iceland", MotionKind::PanRight);
}

#[test]
fn a_painting_zoomed_with_depth_keeps_its_frames() {
    check("harvesters", MotionKind::ZoomIn);
}

#[test]
fn a_painting_panned_with_depth_keeps_its_frames() {
    check("harvesters", MotionKind::PanRight);
}

#[test]
fn a_long_video_of_stills_with_depth_plays_to_its_end() {
    // More than ffmpeg reads in one plain sum: each still is a term of the
    // view they share.
    const STILLS: usize = 130;
    let one = plan("iceland", MotionKind::ZoomIn, true);
    let mut clip = one.video[0].clone();
    clip.duration = Duration::from_millis(100);
    if let Some(motion) = &mut clip.motion {
        motion.length = clip.duration;
    }
    let long = RenderPlan {
        video: vec![clip; STILLS],
        ..one
    };
    let frames = Ffmpeg::locate()
        .expect("ffmpeg not found: run `cargo xtask fetch-ffmpeg`")
        .preview(&long, Duration::ZERO, FrameSize::new(64, 36), (30, 1))
        .unwrap()
        .count();
    assert_eq!(frames, STILLS * 3);
}
