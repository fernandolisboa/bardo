//! More frames for a highlight (#717): what Bardo proposes for the faces of
//! a shot, where the windows lie, and the stretches a cut is shown in.

use std::time::{Duration, SystemTime};

use crate::highlight_piece::tests::word;
use crate::timeline::tests::ms;
use crate::*;

const HD: PictureSize = PictureSize::new(1920, 1080);
const LENGTH: u64 = 60_000;

fn range(start: u64, end: u64) -> SourceRange {
    SourceRange {
        start: ms(start),
        end: ms(end),
    }
}

/// Someone who sits at `x` of the picture, their face `size` of its height.
fn sits(x: f32, size: f32, over: SourceRange) -> FollowedFace {
    let place = |at: Duration| FacePoint {
        at,
        region: Region {
            x,
            y: 0.4,
            width: size * 9.0 / 16.0,
            height: size,
        },
    };
    FollowedFace {
        points: vec![place(over.start), place(over.end)],
    }
}

fn shot(over: SourceRange, people: &[(f32, f32)], speaking: Option<usize>) -> FollowedShot {
    FollowedShot {
        range: over,
        faces: (people.iter())
            .map(|(x, size)| sits(*x, *size, over))
            .collect(),
        speaking,
        camera: None,
    }
}

fn faces(piece: &HighlightPiece, shots: Vec<FollowedShot>) -> PieceFaces {
    PieceFaces {
        piece: piece.id,
        picture: HD,
        looked: true,
        shots,
    }
}

const TWO: [(f32, f32); 2] = [(0.25, 0.2), (0.75, 0.2)];
const CAMERA: Region = Region {
    x: 0.86,
    y: 0.84,
    width: 0.24,
    height: 0.26,
};

/// The highlight plays 10 s to 40 s; two of its lines are strong.
fn piece() -> HighlightPiece {
    let words = [
        ("They", 10_500, 10_900),
        ("laughed.", 11_000, 12_000),
        ("Then", 20_000, 20_400),
        ("it", 20_400, 20_600),
        ("worked.", 20_600, 22_000),
        ("Nobody", 22_050, 22_500),
        ("clapped.", 22_500, 23_500),
        ("I", 30_000, 30_200),
        ("left.", 30_200, 32_000),
    ]
    .map(|(text, start, end)| word(text, start, end))
    .to_vec();
    HighlightPiece {
        id: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        picture: "piece-1.mp4".into(),
        voice: "piece-1.flac".into(),
        from: ms(0),
        length: ms(LENGTH),
        stretch: range(10_000, 40_000),
        words,
        strongest: Some(range(20_000, 22_000)),
        strong: vec![range(30_000, 32_000)],
        sounds: Vec::new(),
        made_at: SystemTime::UNIX_EPOCH,
        dub: None,
    }
}

fn cut(piece: &HighlightPiece, touches: Touches) -> Timeline {
    Timeline::highlight_cut(piece, AspectRatio::Vertical).with_touches(touches)
}

fn closer_on() -> Touches {
    Touches {
        closer: true,
        ..Touches::default()
    }
}

fn proposed() -> Touches {
    Touches {
        two_windows: true,
        ..Touches::default()
    }
}

fn picked(timeline: &Timeline, at: u64, window: ShotWindow) -> Timeline {
    let mut windows = timeline.windows().clone();
    windows.insert(ms(at), window);
    let mut changed = timeline.clone();
    let undo = changed.apply(&Edit::SetShotWindows(windows)).unwrap();
    let mut back = changed.clone();
    back.apply(&undo).unwrap();
    assert_eq!(back, *timeline, "undone whole");
    changed
}

fn shown(timeline: &Timeline, faces: &PieceFaces) -> Vec<FramedStretch> {
    let stretches = timeline.framed(0, AspectRatio::Vertical, faces);
    let item = &timeline.video()[0];
    let mut at = item.start;
    for stretch in &stretches {
        assert!(stretch.start.abs_diff(at) < Duration::from_micros(1));
        at += stretch.duration;
    }
    assert_eq!(at, item.start + item.duration, "no frame lost");
    stretches
}

/// The region `view` shows at `at` in a window of `shape`.
fn seen(view: &PaneView, shape: (u32, u32), at: Duration) -> Region {
    let PaneView::Window(way) = view else {
        panic!("all of the picture");
    };
    window_region(
        window_share(HD, shape, way.size),
        position_on(&way.path, at).unwrap(),
    )
}

fn holds(window: &Region, x: f32, y: f32) -> bool {
    (window.x - x).abs() <= window.width / 2.0 && (window.y - y).abs() <= window.height / 2.0
}

#[test]
fn two_people_apart_are_proposed_one_above_the_other() {
    let piece = piece();
    let of = |people: &[(f32, f32)], until: u64| {
        faces(&piece, vec![shot(range(0, until), people, None)]).proposal(0)
    };
    assert_eq!(of(&TWO, 9_000), Some(TwoWindows::people(0, 1)));
    // Too short to read, side by side in one window, one far behind the
    // other, too small, alone, and a table of three.
    assert_eq!(of(&TWO, 2_900), None);
    assert_eq!(of(&[(0.45, 0.2), (0.58, 0.2)], 9_000), None);
    assert_eq!(of(&[(0.25, 0.4), (0.75, 0.15)], 9_000), None);
    assert_eq!(of(&[(0.25, 0.06), (0.75, 0.06)], 9_000), None);
    assert_eq!(of(&[(0.5, 0.2)], 9_000), None);
    assert_eq!(of(&[(0.2, 0.2), (0.5, 0.2), (0.8, 0.2)], 9_000), None);
    assert_eq!(of(&[], 9_000), None);
}

#[test]
fn a_camera_over_the_picture_is_proposed_above_its_screen() {
    let piece = piece();
    let mut stream = shot(range(0, 2_000), &[(0.86, 0.12)], Some(0));
    stream.camera = Some(CAMERA);
    let faces = faces(&piece, vec![stream]);
    assert_eq!(faces.proposal(0), Some(TwoWindows::CAMERA));
}

#[test]
fn the_two_frames_of_a_call_are_two_people_and_not_a_camera() {
    let piece = piece();
    let frame = Region {
        x: 0.75,
        y: 0.5,
        width: 0.48,
        height: 0.48,
    };
    let of = |other: f32| {
        let mut call = shot(range(0, 9_000), &[(0.25, other), (0.75, 0.16)], Some(0));
        call.camera = Some(frame);
        faces(&piece, vec![call]).proposal(0)
    };
    assert_eq!(of(0.18), Some(TwoWindows::people(0, 1)));
    // Someone large in the video that is reacted to.
    assert_eq!(of(0.4), Some(TwoWindows::CAMERA));
}

#[test]
fn a_piece_with_no_shots_is_framed_as_it_was() {
    let piece = piece();
    let faces = faces(&piece, Vec::new());
    let timeline = cut(&piece, closer_on());
    assert_eq!(timeline.framed(0, AspectRatio::Vertical, &faces).len(), 1);
}

#[test]
fn the_turns_of_one_shot_of_the_picture_are_shown_in_the_same_two_windows() {
    let piece = piece();
    let whole = range(0, 30_000);
    // The word passes at 15 s: two shots, whose faces share the points
    // beside the border.
    let turn = |over: SourceRange, speaking: usize| {
        let mut turn = shot(over, &TWO, Some(speaking));
        for (face, (x, size)) in turn.faces.iter_mut().zip(TWO) {
            face.points = sits(x, size, whole).points;
            face.points.push(FacePoint {
                at: ms(15_000),
                ..face.points[0]
            });
            face.points.sort_by_key(|point| point.at);
            face.points
                .retain(|point| over.start <= point.at && point.at <= over.end);
        }
        turn
    };
    let faces = faces(
        &piece,
        vec![
            turn(range(0, 15_000), 0),
            turn(range(15_000, 30_000), 1),
            shot(range(30_000, LENGTH), &[(0.5, 0.3)], Some(0)),
        ],
    );
    assert_eq!(faces.picture_shot(0), 0..2);
    assert_eq!(faces.picture_shot(1), 0..2);
    assert_eq!(faces.picture_shot(2), 2..3);
    let shown = shown(&cut(&piece, proposed()), &faces);
    assert_eq!(shown.len(), 2);
    assert!(matches!(shown[0].picture, FramedPicture::Two { .. }));
    assert!(matches!(shown[1].picture, FramedPicture::Follow(_)));
    assert_eq!(shown[1].start, ms(30_000));
}

#[test]
fn each_window_holds_its_own_person_and_not_the_other() {
    let piece = piece();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &TWO, Some(0))]);
    let shown = shown(&cut(&piece, proposed()), &faces);
    let [
        FramedStretch {
            picture: FramedPicture::Two {
                split, top, bottom, ..
            },
            ..
        },
    ] = &shown[..]
    else {
        panic!("{shown:?}");
    };
    assert_eq!(*split, Split::HALF);
    let half = (9 * 100, 16 * 50);
    let (top, bottom) = (seen(top, half, ms(15_000)), seen(bottom, half, ms(15_000)));
    assert!(holds(&top, 0.25, 0.4) && !holds(&top, 0.7, 0.4), "{top:?}");
    assert!(holds(&bottom, 0.75, 0.4) && !holds(&bottom, 0.3, 0.4));
}

#[test]
fn a_person_near_a_side_is_in_the_middle_of_their_window() {
    let piece = piece();
    let of = |x: f32| {
        let shots = vec![shot(
            range(0, 30_000),
            &[(x, 0.32), (1.0 - x, 0.32)],
            Some(0),
        )];
        let faces = faces(&piece, shots);
        let shape = Split::HALF.shapes()[0];
        seen(&faces.pane_view(0, Pane::Face(0), shape), shape, ms(0))
    };
    let window = of(0.24);
    assert!((window.x - 0.24).abs() < 0.01, "{window:?}");
    // Not so near that it would be all face.
    assert!(of(0.1).height > 0.6, "{:?}", of(0.1));
}

#[test]
fn the_cameras_window_stays_within_it_and_the_screens_out_of_it() {
    let piece = piece();
    let mut stream = shot(range(0, LENGTH), &[(0.86, 0.12)], Some(0));
    stream.faces[0]
        .points
        .iter_mut()
        .for_each(|p| p.region.y = 0.82);
    stream.camera = Some(CAMERA);
    let faces = faces(&piece, vec![stream]);
    for percent in [Split::LEAST, 40, 60, Split::MOST] {
        let (upper, lower) = (
            (900, 16 * u32::from(percent)),
            (900, 16 * u32::from(100 - percent)),
        );
        let camera = seen(&faces.pane_view(0, Pane::Camera, upper), upper, ms(0));
        let close = |inner: f32, outer: f32| inner <= outer + 0.002;
        assert!(
            close(
                (camera.x - CAMERA.x).abs() + camera.width / 2.0,
                CAMERA.width / 2.0
            ) && close(
                (camera.y - CAMERA.y).abs() + camera.height / 2.0,
                CAMERA.height / 2.0
            ),
            "{percent}: {camera:?}"
        );
        assert!(holds(&camera, 0.86, 0.82));
        let screen = seen(&faces.pane_view(0, Pane::Screen, lower), lower, ms(0));
        if screen.width < 0.7 {
            assert!(screen.x + screen.width / 2.0 <= CAMERA.x - CAMERA.width / 2.0 + 0.002);
        }
    }
}

#[test]
fn a_camera_not_found_can_be_placed_by_hand() {
    let piece = piece();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &[], None)]);
    let position = CropPosition::new(1_000, 900);
    let two = TwoWindows::CAMERA.with_pane(
        true,
        Pane::At {
            position,
            size: 300,
        },
    );
    let timeline = picked(&cut(&piece, Touches::default()), 0, ShotWindow::Two(two));
    let shown = shown(&timeline, &faces);
    let FramedPicture::Two { top, .. } = &shown[0].picture else {
        panic!("{shown:?}");
    };
    assert_eq!(
        *top,
        PaneView::Window(WindowWay {
            size: 300,
            path: vec![WindowPoint {
                at: ms(10_000),
                position
            }],
        })
    );
}

#[test]
fn what_the_user_picks_wins_over_the_proposal() {
    let piece = piece();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &TWO, Some(0))]);
    let timeline = cut(&piece, proposed());
    assert_eq!(timeline.two_in(&faces, 0), Some(TwoWindows::people(0, 1)));
    let one = picked(&timeline, 0, ShotWindow::Speaker);
    assert_eq!(one.two_in(&faces, 0), None);
    assert!(matches!(
        shown(&one, &faces)[0].picture,
        FramedPicture::Follow(_)
    ));
    let swapped = TwoWindows::people(0, 1).swapped();
    assert_eq!(
        (swapped.top, swapped.bottom),
        (Pane::Face(1), Pane::Face(0))
    );
    let turned = picked(
        &cut(&piece, Touches::default()),
        0,
        ShotWindow::Two(swapped),
    );
    assert_eq!(turned.two_in(&faces, 0), Some(swapped));
    // Nor in another shape or another framing.
    let wide = timeline.framed(0, AspectRatio::Landscape, &faces);
    assert_eq!(wide[0].picture, FramedPicture::Set(Framing::Fit));
}

#[test]
fn a_cut_without_the_new_frames_is_one_stretch_with_the_old_path() {
    let piece = piece();
    let faces = faces(
        &piece,
        vec![
            shot(range(0, 20_000), &TWO, Some(0)),
            shot(range(20_000, LENGTH), &TWO, Some(1)),
        ],
    );
    let timeline = cut(&piece, Touches::default());
    let item = &timeline.video()[0];
    assert_eq!(
        shown(&timeline, &faces),
        [FramedStretch {
            start: item.start,
            duration: item.duration,
            picture: FramedPicture::Follow(faces.window_path(
                item.start,
                item.start + item.duration,
                timeline.windows(),
                AspectRatio::Vertical,
            )),
        }]
    );
}

#[test]
fn the_window_is_closer_for_the_strong_lines_alone() {
    let piece = piece();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &TWO, Some(0))]);
    let timeline = cut(&piece, closer_on());
    let shown = shown(&timeline, &faces);
    let near: Vec<bool> = (shown.iter())
        .map(|stretch| matches!(stretch.picture, FramedPicture::Close(_)))
        .collect();
    assert_eq!(near, [false, true, false, true, false]);
    // A breath before the line, and none of the next one after it.
    assert!(shown[1].start < ms(20_000) && shown[1].start > ms(19_800));
    assert!(shown[2].start <= ms(22_050) + min_length() && shown[2].start >= ms(22_000));
    // The face stays where it was in the frame, larger.
    let path = |stretch: &FramedStretch| match &stretch.picture {
        FramedPicture::Follow(path) => (WINDOW_STEPS, path.clone()),
        FramedPicture::Close(way) => (way.size, way.path.clone()),
        other => panic!("{other:?}"),
    };
    let place = |stretch: &FramedStretch| {
        let (size, path) = path(stretch);
        let share = window_share(HD, (9, 16), size);
        let window = window_region(share, position_on(&path, stretch.start).unwrap());
        (
            (0.25 - window.x) / window.width,
            (0.4 - window.y) / window.height,
        )
    };
    let (far, close) = (place(&shown[0]), place(&shown[1]));
    assert!((far.0 - close.0).abs() < 0.01 && (far.1 - close.1).abs() < 0.01);
    assert_eq!(
        timeline
            .without_closer()
            .framed(0, AspectRatio::Vertical, &faces)
            .len(),
        1
    );
}

#[test]
fn closer_works_over_all_of_the_picture_and_in_two_windows_for_who_speaks() {
    let piece = piece();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &TWO, Some(1))]);
    let timeline = cut(&piece, closer_on());
    let wide = timeline.framed(0, AspectRatio::Landscape, &faces);
    assert_eq!(wide.len(), 5);
    assert!(
        matches!(wide[1].picture, FramedPicture::Near { size: CLOSER_SIZE, position, framing: Framing::Fit } if position.fractions().0 > 0.7)
    );
    let both = cut(
        &piece,
        Touches {
            two_windows: true,
            ..closer_on()
        },
    );
    let shown = shown(&both, &faces);
    let sizes = |stretch: &FramedStretch| match &stretch.picture {
        FramedPicture::Two {
            top: PaneView::Window(top),
            bottom: PaneView::Window(bottom),
            ..
        } => (top.size, bottom.size),
        other => panic!("{other:?}"),
    };
    let (far, close) = (sizes(&shown[0]), sizes(&shown[1]));
    assert_eq!(far.0, close.0, "who listens stays");
    assert!(close.1 < far.1, "who speaks is closer");
}

#[test]
fn the_lines_can_be_changed_one_at_a_time() {
    let piece = piece();
    let timeline = cut(&piece, closer_on());
    assert_eq!(
        timeline.closer_lines(),
        [range(20_000, 22_000), range(30_000, 32_000)]
    );
    let line = timeline.line_at(ms(1_000)).expect("said there");
    assert_eq!(line, range(10_500, 12_000));
    assert_eq!(timeline.line_text(line), "They laughed.");
    assert_eq!(timeline.line_plays_at(line), Some(ms(500)));
    assert_eq!(timeline.line_at(ms(5_000)), None, "nobody speaks");
    let more = cut(&piece, timeline.touches_with_line(line, true));
    assert_eq!(more.closer_lines().len(), 3);
    assert_eq!(more.closer_lines()[0], line);
    let less = cut(&piece, more.touches_with_line(range(20_000, 22_000), false));
    assert_eq!(less.closer_lines(), [line, range(30_000, 32_000)]);
}

#[test]
fn a_transition_keeps_the_picture_of_its_side() {
    let piece = piece();
    let mut timeline = cut(&piece, closer_on());
    // The cut falls just after a strong line starts.
    timeline
        .apply(&Edit::Split {
            track: Track::Video,
            index: 0,
            at: ms(10_100),
        })
        .unwrap();
    timeline
        .apply(&Edit::SetTransition {
            index: 1,
            transition: Some(Transition::new(TransitionKind::Crossfade, 30)),
        })
        .unwrap();
    let faces = faces(&piece, vec![shot(range(0, LENGTH), &TWO, Some(0))]);
    let first = timeline.framed(0, AspectRatio::Vertical, &faces);
    let played = timeline.transition_into(1).unwrap();
    let item = &timeline.video()[0];
    let last = first.last().unwrap();
    assert!(last.start <= item.start + item.duration - (played.cut - played.start));
}

#[test]
fn a_window_is_centred_as_near_as_the_edges_let_it() {
    let share = window_share(HD, (9, 16), 500);
    for (x, y) in [(0.5, 0.5), (0.3, 0.6), (0.0, 1.0)] {
        let window = window_region(share, window_centred(share, x, y));
        assert!((window.x - x).abs() <= share.0 / 2.0 + 0.001);
        assert!((window.y - y).abs() <= share.1 / 2.0 + 0.001);
        assert!(window.x - share.0 / 2.0 >= -0.001 && window.y + share.1 / 2.0 <= 1.001);
    }
}
