//! A character's pictures on the frame, from a sheet the test draws.

use bardo_domain::{
    CharacterPictures, MouthPatch, MouthStep, PictureShown, PoseKey, PosePictureId, PoseSheetId,
    PoseStand, ProfileId, SceneTrack, SceneVoice, ShownKind, ShownPicture, ShownPictureId,
    caption_band, poses_on_screen,
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

use bardo_domain::{Body, Mouth};

use super::super::super::figure::Figure;
use super::*;

const SIZE: (u32, u32) = (864, 1_152);
/// Where the drawn mouth is: as low as one may be, a third of the way
/// down the figure.
const PATCH: MouthPatch = MouthPatch {
    x: 372,
    y: 380,
    width: 120,
    height: 80,
};
const STAND: PoseStand = PoseStand {
    head_top: 80,
    head_middle: 432,
    bottom: 1_130,
};

fn paint(colour: [u8; 3]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(colour[0], colour[1], colour[2], 255);
    paint.anti_alias = true;
    paint
}

fn png(picture: &Pixmap) -> Vec<u8> {
    let pixels = picture
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        })
        .collect();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(picture.width(), picture.height(), pixels)
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

/// A figure from the knees up, an arm to its left when it `points`, with
/// its mouth `open` this many pixels.
fn drawn(points: bool, open: f32) -> Vec<u8> {
    let mut picture = Pixmap::new(SIZE.0, SIZE.1).unwrap();
    let mut fill = |path: tiny_skia::Path, colour: [u8; 3]| {
        picture.fill_path(
            &path,
            &paint(colour),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    };
    let block = |x: f32, y: f32, w: f32, h: f32| {
        PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).unwrap())
    };
    fill(block(292.0, 500.0, 280.0, 630.0), [40, 90, 160]);
    match points {
        true => fill(block(20.0, 560.0, 300.0, 70.0), [40, 90, 160]),
        false => fill(block(232.0, 540.0, 70.0, 340.0), [30, 70, 130]),
    }
    let head = PathBuilder::from_oval(Rect::from_xywh(262.0, 80.0, 340.0, 440.0).unwrap());
    fill(head.unwrap(), [230, 180, 140]);
    for x in [350.0, 490.0] {
        fill(
            PathBuilder::from_circle(x, 270.0, 18.0).unwrap(),
            [30, 30, 30],
        );
    }
    let mouth = Rect::from_xywh(392.0, 420.0 - open / 2.0, 80.0, open).unwrap();
    fill(PathBuilder::from_oval(mouth).unwrap(), [120, 20, 30]);
    png(&picture)
}

/// A place wider than any frame, its left half red and its right half
/// blue, with a white band at the middle.
fn place() -> Vec<u8> {
    let mut picture = Pixmap::new(1_600, 800).unwrap();
    picture.fill(Color::from_rgba8(60, 90, 200, 255));
    for (x, width, colour) in [(0.0, 800.0, [190, 70, 60]), (780.0, 40.0, [255, 255, 255])] {
        picture.fill_rect(
            Rect::from_xywh(x, 0.0, width, 800.0).unwrap(),
            &paint(colour),
            Transform::identity(),
            None,
        );
    }
    png(&picture)
}

fn read(picture: &ShownPicture) -> Result<Vec<u8>, String> {
    match picture.file.as_str() {
        "rest.png" => Ok(drawn(false, 6.0)),
        "rest-wide.png" => Ok(drawn(false, 50.0)),
        "explain.png" => Ok(drawn(true, 6.0)),
        "explain-wide.png" => Ok(drawn(true, 50.0)),
        "place.png" => Ok(place()),
        other => Err(format!("no {other}")),
    }
}

/// The pictures of a sheet with a resting and an explaining pose, each
/// with a wide mouth.
fn sheet(character: &bardo_domain::PosedCharacter) -> CharacterPictures {
    let shown = |file: &str, kind: ShownKind| PictureShown {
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
    let sheet: PoseSheetId = character.sheet;
    let mut all = Vec::new();
    for (pose, name) in [(PoseKey::Rest, "rest"), (PoseKey::Explain, "explain")] {
        let picture = PosePictureId::new();
        all.push(shown(
            &format!("{name}.png"),
            ShownKind::Pose {
                picture,
                sheet,
                pose,
                stand: STAND,
                photographic: false,
            },
        ));
        all.push(shown(
            &format!("{name}-wide.png"),
            ShownKind::Mouth {
                picture: PosePictureId::new(),
                sheet,
                pose,
                mouth: Mouth::Wide,
                of: picture,
                patch: PATCH,
            },
        ));
    }
    if let Some(id) = character.backdrop {
        all.push(shown("place.png", ShownKind::Backdrop(id)));
    }
    CharacterPictures::of(character, &all).unwrap()
}

fn track(character: &bardo_domain::PosedCharacter) -> SceneTrack {
    SceneTrack::new(
        poses_on_screen(character, &words(14), LENGTH),
        sheet(character),
        Some(SceneVoice {
            file: "narration.mp3".into(),
            start: Duration::ZERO,
            words: None,
        }),
    )
}

/// Closed for the first two seconds, wide open from then on.
const STEPS: [MouthStep; 2] = [
    MouthStep {
        at: Duration::ZERO,
        mouth: None,
    },
    MouthStep {
        at: Duration::from_millis(2_000),
        mouth: Some(Mouth::Wide),
    },
];

fn posed(composition: &Composition) -> &bardo_domain::PosedCharacter {
    let Body::Character(character) = &composition.body else {
        panic!("a character's scene");
    };
    character
}

fn figure(composition: &Composition, shape: FrameShape) -> Figure {
    let character = posed(composition);
    let texts = composition.title.is_some();
    Figure::new(character, &track(character), texts, shape, &STEPS, &read).unwrap()
}

/// The scene of the golden frames: with a place behind it, the character
/// is mirrored and on the right.
pub(super) fn character_layout(shape: FrameShape, backdrop: bool, graphics: &Graphics) -> Layout {
    let mut composition = character(ContentLanguage::Portuguese, backdrop);
    if backdrop && let Body::Character(character) = &mut composition.body {
        character.flip = true;
        character.stand = bardo_domain::Stand::Right;
    }
    let figure = figure(&composition, shape);
    layout_in(&composition, graphics, ContentLanguage::Portuguese, shape).with_figure(figure)
}

fn pixel(frame: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let at = (y * width + x) as usize * 4;
    [frame[at], frame[at + 1], frame[at + 2]]
}

/// The rows between which `colour` (within a little) shows.
fn rows(frame: &[u8], width: u32, colour: [u8; 3]) -> Option<(u32, u32)> {
    let mut found: Option<(u32, u32)> = None;
    for (index, pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
        if (0..3).all(|c| pixel[c].abs_diff(colour[c]) < 12) {
            let y = index as u32 / width;
            let (top, _) = found.unwrap_or((y, y));
            found = Some((top, y));
        }
    }
    found
}

const LIPS: [u8; 3] = [120, 20, 30];
const SKIN: [u8; 3] = [230, 180, 140];

#[test]
fn the_figure_stands_on_the_frames_edge_with_its_mouth_above_the_captions() {
    let tall = [
        (FrameShape::Vertical, 1_280),
        (FrameShape::Portrait, 920),
        (FrameShape::Landscape, 970),
        (FrameShape::Square, 820),
    ];
    for (shape, height) in tall {
        for backdrop in [false, true] {
            let layout = character_layout(shape, backdrop, &graphics());
            let frame = Renderer::of(&layout)
                .unwrap()
                .draw(&layout.frame(ms(3_900)))
                .to_vec();
            let (width, down) = layout.size();
            let (head, _) = rows(&frame, width, SKIN).expect("a head");
            assert!(
                head.abs_diff(down - height) <= 6,
                "{shape:?}: the head starts at {head}"
            );
            let (_, lips) = rows(&frame, width, LIPS).expect("an open mouth");
            let captions = f64::from(down) * (1.0 - caption_band(shape));
            assert!(
                f64::from(lips) < captions,
                "{shape:?}: {lips} of {captions}"
            );
            // Its drawn edge is under the frame's.
            assert!(
                (0..width).any(|x| {
                    let bottom = pixel(&frame, width, x, down - 1);
                    (0..3).all(|c| bottom[c].abs_diff([40, 90, 160][c]) < 8)
                }),
                "{shape:?}"
            );
        }
    }
}

#[test]
fn a_mouth_opens_and_a_pose_changes_nothing_but_themselves() {
    let layout = character_layout(FrameShape::Landscape, false, &graphics());
    let (width, _) = layout.size();
    let mut renderer = Renderer::of(&layout).unwrap();
    let closed = renderer.draw(&layout.frame(ms(1_950))).to_vec();
    let open = renderer.draw(&layout.frame(ms(2_000))).to_vec();
    let (top, bottom) = rows(&open, width, LIPS).unwrap();
    let (shut_top, shut_bottom) = rows(&closed, width, LIPS).unwrap();
    assert!(bottom - top > 30, "{top} {bottom}");
    assert!(shut_bottom - shut_top < 10, "{shut_top} {shut_bottom}");
    // Only pixels of the patch moved.
    let scale = 970.0 * 1.02 / f64::from(STAND.bottom - STAND.head_top);
    for (index, (a, b)) in closed
        .as_chunks::<4>()
        .0
        .iter()
        .zip(open.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            let (x, y) = (index as u32 % width, index as u32 / width);
            assert!(x.abs_diff(480) as f64 <= 62.0 * scale + 2.0, "{x} {y}");
            let from_head = f64::from(y) - 110.0;
            assert!(
                (298.0 * scale..=382.0 * scale).contains(&from_head),
                "{x} {y}"
            );
        }
    }
}

#[test]
fn a_pose_waits_for_its_word_and_replaces_the_other_at_once() {
    let layout = character_layout(FrameShape::Vertical, false, &graphics());
    let picture = |at: Duration| {
        layout
            .frame(at)
            .into_iter()
            .filter(|op| matches!(op, Op::Picture { .. }))
            .collect::<Vec<_>>()
    };
    // The second pose is on word 5, at 1,620 ms.
    assert_eq!(picture(Duration::ZERO), picture(ms(1_619)));
    assert_ne!(picture(ms(1_619)), picture(ms(1_620)));
    assert_eq!(picture(ms(1_620)).len(), 1, "never two figures");
}

#[test]
fn flipped_it_points_the_other_way_and_stays_where_it_stands() {
    let arm = |flip: bool| {
        let mut composition = character(ContentLanguage::English, false);
        composition.title = None;
        composition.footnote = None;
        if let Body::Character(character) = &mut composition.body {
            character.flip = flip;
            character.lines.clear();
        }
        let figure = figure(&composition, FrameShape::Landscape);
        let layout = layout_in(
            &composition,
            &graphics(),
            ContentLanguage::English,
            FrameShape::Landscape,
        )
        .with_figure(figure);
        let frame = Renderer::of(&layout)
            .unwrap()
            .draw(&layout.frame(ms(3_900)))
            .to_vec();
        // The arm is 480 to 550 pixels under the head's top.
        let row = 110 + (515.0 * 970.0 * 1.02 / 1_050.0) as u32;
        let ground = pixel(&frame, 1_920, 5, row);
        let across: Vec<u32> = (0..1_920)
            .filter(|x| pixel(&frame, 1_920, *x, row) != ground)
            .collect();
        (across[0], *across.last().unwrap())
    };
    // With no text it stands in the middle, 960.
    let (left, right) = arm(false);
    assert!(960 - left > 300 && right - 960 < 200, "{left} {right}");
    let (mirrored_left, mirrored_right) = arm(true);
    assert!(
        mirrored_left.abs_diff(1_920 - right) <= 2,
        "{mirrored_left}"
    );
    assert!(
        mirrored_right.abs_diff(1_920 - left) <= 2,
        "{mirrored_right}"
    );
}

#[test]
fn a_place_covers_the_frame_cropped_at_its_middle() {
    for shape in FrameShape::ALL {
        let mut composition = character(ContentLanguage::English, true);
        composition.title = None;
        composition.footnote = None;
        if let Body::Character(character) = &mut composition.body {
            character.lines.clear();
        }
        let layout = layout_in(&composition, &graphics(), ContentLanguage::English, shape)
            .with_figure(figure(&composition, shape));
        let frame = Renderer::of(&layout)
            .unwrap()
            .draw(&layout.frame(ms(0)))
            .to_vec();
        let (width, _) = layout.size();
        assert_eq!(pixel(&frame, width, 2, 2), [190, 70, 60], "{shape:?}");
        assert_eq!(
            pixel(&frame, width, width - 3, 2),
            [60, 90, 200],
            "{shape:?}"
        );
        assert_eq!(
            pixel(&frame, width, width / 2, 2),
            [255, 255, 255],
            "{shape:?}"
        );
    }
}

#[test]
fn a_mouth_the_pose_lacks_shows_the_nearest_and_no_voice_moves_none() {
    let composition = character(ContentLanguage::English, false);
    let character = posed(&composition);
    let round = [MouthStep {
        at: Duration::ZERO,
        mouth: Some(Mouth::Round),
    }];
    let draw = |track: &SceneTrack, steps: &[MouthStep]| {
        Figure::new(character, track, true, FrameShape::Square, steps, &read).unwrap()
    };
    let shut = draw(&track(character), &[]);
    // Neither a rounded nor a small mouth was drawn: it stays closed.
    assert_eq!(draw(&track(character), &round), shut);
    let mut silent = track(character);
    silent.voice = None;
    assert_eq!(draw(&silent, &STEPS), shut);
    assert_ne!(draw(&track(character), &STEPS), shut);
}

#[test]
fn a_picture_that_cannot_be_read_is_named() {
    let composition = character(ContentLanguage::English, false);
    let character = posed(&composition);
    let gone = |_: &ShownPicture| -> Result<Vec<u8>, String> { Err("no such file".into()) };
    let error = Figure::new(
        character,
        &track(character),
        true,
        FrameShape::Square,
        &STEPS,
        &gone,
    )
    .unwrap_err();
    assert!(error.to_string().contains("rest.png"), "{error}");
    let broken = |_: &ShownPicture| -> Result<Vec<u8>, String> { Ok(b"not a picture".to_vec()) };
    assert!(
        Figure::new(
            character,
            &track(character),
            true,
            FrameShape::Square,
            &STEPS,
            &broken
        )
        .is_err()
    );
}

/// The texts never lie on the head, and in the wide shapes stay on the
/// free side; in every shape they stay in the room, panels too.
#[test]
fn the_texts_keep_clear_of_the_head() {
    for shape in FrameShape::ALL {
        for backdrop in [false, true] {
            let layout = character_layout(shape, backdrop, &graphics());
            let ops = layout.frame(ms(3_900));
            let (width, down) = layout.size();
            let mut shaper = Shaper::new(graphics().type_pair).unwrap();
            let head_top = match shape {
                FrameShape::Vertical => down as f32 - 1_280.0,
                FrameShape::Portrait => down as f32 - 920.0,
                _ => f32::MAX,
            };
            for (left, right, _, base, text) in text_boxes(&ops, &mut shaper, graphics().type_pair)
            {
                assert!(base <= head_top, "{shape:?} {text}");
                if head_top == f32::MAX {
                    let middle = width as f32 / 2.0;
                    let clear = match backdrop {
                        // It stands on the right.
                        true => right <= middle + 40.0,
                        false => left >= middle - 40.0,
                    };
                    assert!(clear, "{shape:?} {text} {left} {right}");
                }
            }
            for op in &ops {
                if let Op::Rect { area, .. } = op {
                    assert!(layout.room().holds(area), "{shape:?} {area:?}");
                }
            }
        }
    }
}
