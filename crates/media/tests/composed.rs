//! Composed clips through the pinned sidecar (#503): a flat colour comes
//! back within 2 levels, a clip has the scene's length and frame count,
//! and cancelling leaves no file. Needs `cargo xtask fetch-ffmpeg`.

use std::cell::Cell;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    Body, CharacterPictures, Composition, ContentLanguage, FrameShape, Mouth, MouthPatch,
    MouthStep, PictureShown, PosePictureId, PoseStand, ProfileId, Rgb, STARTING_GRAPHICS,
    SceneTrack, SceneVoice, SceneWords, ShownKind, ShownPicture, ShownPictureId, entrances,
    poses_on_screen,
};
use bardo_media::composed::{
    ComposeError, ComposedScene, Figure, Layout, Shaper, draw_clip, frame_count,
};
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
        .for_drawn_clips()
        .expect("an encoder for drawn clips")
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

/// Issue #967: a scene's miniature is its clip's last frame, asked for half
/// a frame early (`Scene::standing_frame`), also where a frame's time does
/// not round to a whole millisecond.
#[test]
fn the_last_frame_of_a_clip_can_be_read() {
    let ffmpeg = ffmpeg();
    let dir = scratch("last");
    let clip = dir.join("last.mp4");
    let size = (320, 240);
    for frames in [29_u64, 30, 31] {
        let mut sink = ffmpeg
            .composed_writer(&clip, size, encoder(&ffmpeg))
            .unwrap();
        for frame in 0..frames {
            let level = if frame + 1 == frames { 230 } else { 20 };
            sink.write(&[level, level, level, 255].repeat(320 * 240))
                .unwrap();
        }
        sink.finish().unwrap();
        let at = bardo_domain::frame_time(frames - 1) - bardo_domain::frame_time(1) / 2;
        let still = dir.join("last.jpg");
        ffmpeg
            .board_still(&clip, at, 360, &still, 1_000_000)
            .unwrap();
        let read = image::open(&still).unwrap().to_rgb8();
        assert!(read.get_pixel(160, 120).0[0] > 200, "{frames} frames");
    }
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

/// A character's picture the size a model draws one: a figure with hair of
/// loose strands, so its edge is as busy as a drawn one's, and its mouth
/// open or closed.
fn drawn_pose(open: bool) -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(864, 1_152, |x, y| {
        let (dx, dy) = (f64::from(x) - 432.0, f64::from(y) - 300.0);
        let head = (dx / 170.0).powi(2) + (dy / 220.0).powi(2);
        let strand = (x * 7 + y * 3) % 5 == 0 && head < 1.3 && y < 300;
        let mouth = (dx / 45.0).powi(2) + ((f64::from(y) - 420.0) / 25.0).powi(2) < 1.0;
        let body = y >= 480 && dx.abs() < 190.0;
        match (head < 1.0, body) {
            (true, _) if mouth && open => image::Rgba([90, 20, 30, 255]),
            (true, _) => image::Rgba([225, 180, 140, 255]),
            (_, true) => image::Rgba([40, 90 + (y % 40) as u8, 160, 255]),
            _ if strand => image::Rgba([40, 30, 20, 200]),
            _ => image::Rgba([0, 0, 0, 0]),
        }
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// The issue's bar (#825): ten character scenes of five seconds, whose
/// mouths change twelve times a second, drawn and encoded as a video's
/// are. Held to a loose bound; the time is printed for the spec.
#[test]
fn ten_character_scenes_are_made_in_reasonable_time() {
    let ffmpeg = ffmpeg();
    let dir = scratch("character");
    let length = Duration::from_secs(5);
    let composition = Composition::read(
        r#"{"format":2,"design":"character","sheet":"5a1c0c0e-7b2f-4a55-9a5e-0f6d2f0a7c11",
            "poses":[{"pose":"rest"}],"title":"Por que o sinal enfraquece",
            "lines":[{"text":"Distância"},{"text":"24,9 bilhões de km"}]}"#,
    )
    .unwrap();
    let Body::Character(character) = &composition.body else {
        panic!("a character's scene");
    };
    let picture = |file: &str, kind| PictureShown {
        picture: ShownPicture {
            id: ShownPictureId::new(),
            owner: ProfileId::new(),
            project: None,
            item: None,
            file: file.to_owned(),
            kind,
        },
        speaking: true,
    };
    let (rest, sheet, pose) = (
        PosePictureId::new(),
        character.sheet,
        character.poses[0].pose,
    );
    let shown = [
        picture(
            "rest.png",
            ShownKind::Pose {
                picture: rest,
                sheet,
                pose,
                stand: PoseStand {
                    head_top: 80,
                    head_middle: 432,
                    bottom: 1_152,
                },
                photographic: false,
            },
        ),
        picture(
            "open.png",
            ShownKind::Mouth {
                picture: PosePictureId::new(),
                sheet,
                pose,
                mouth: Mouth::Small,
                of: rest,
                patch: MouthPatch {
                    x: 370,
                    y: 380,
                    width: 124,
                    height: 80,
                },
            },
        ),
    ];
    let track = SceneTrack::new(
        poses_on_screen(character, &SceneWords::default(), length),
        CharacterPictures::of(character, &shown).unwrap(),
        Some(SceneVoice {
            file: "narration.mp3".into(),
            start: Duration::ZERO,
            words: None,
        }),
    );
    let mouth: Vec<MouthStep> = (0..60)
        .map(|step| MouthStep {
            at: Duration::from_secs_f64(f64::from(step) / 12.0),
            mouth: (step % 2 == 1).then_some(Mouth::Small),
        })
        .collect();
    let (shut, open) = (drawn_pose(false), drawn_pose(true));
    let graphics = STARTING_GRAPHICS[1].graphics;
    let timing = entrances(&composition.elements(), &SceneWords::default(), length);
    let started = std::time::Instant::now();
    for scene in 0..10 {
        let shape = [FrameShape::Vertical, FrameShape::Landscape][scene % 2];
        let mut shaper = Shaper::new(graphics.type_pair).unwrap();
        let figure = Figure::new(character, &track, true, shape, &mouth, &|picture| {
            Ok(match picture.file.as_str() {
                "rest.png" => shut.clone(),
                _ => open.clone(),
            })
        })
        .unwrap();
        let layout = Layout::new(
            &ComposedScene {
                composition: &composition,
                graphics: &graphics,
                language: ContentLanguage::Portuguese,
                shape,
                entrances: &timing,
            },
            &mut shaper,
        )
        .with_figure(figure);
        let clip = dir.join(format!("{scene}.mp4"));
        let sink = ffmpeg
            .composed_writer(&clip, layout.size(), encoder(&ffmpeg))
            .unwrap();
        draw_clip(&layout, length, 4, sink, &()).unwrap();
        assert_eq!(frame_count(length), 150);
    }
    let took = started.elapsed();
    // Straight to the terminal: a test that passes shows no `eprintln!`.
    let _ = writeln!(std::io::stderr(), "ten character scenes of 5 s: {took:?}");
    assert!(took < Duration::from_secs(120), "took {took:?}");
}
