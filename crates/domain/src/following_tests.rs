//! The windows of a vertical frame, chosen from recorded faces and words.

use std::time::Duration;

use crate::{
    AspectRatio, CropPosition, FOLLOWING_FPS, FacesSeen, FrameShape, HighlightPieceId, PictureSize,
    PieceFaces, ReadWord, Region, SeenFace, ShotWindow, ShotWindows, SourceRange, WindowPoint,
    crop_window, position_on,
};

const HD: PictureSize = PictureSize::new(1920, 1080);

fn at(seconds: f32) -> Duration {
    Duration::from_millis((seconds * 1_000.0).round() as u64)
}

fn range(start: f32, end: f32) -> SourceRange {
    SourceRange {
        start: at(start),
        end: at(end),
    }
}

/// A word every 0.4 s from `start` to `end`, said by `speaker`.
fn words(start: f32, end: f32, speaker: Option<u32>) -> Vec<ReadWord> {
    let mut from = start;
    let mut words = Vec::new();
    while from + 0.35 <= end {
        words.push(ReadWord {
            text: "word".to_owned(),
            start: at(from),
            end: at(from + 0.35),
            speaker,
        });
        from += 0.4;
    }
    words
}

/// Someone in the picture: where they are and when their mouth moves.
struct Someone {
    x: Box<dyn Fn(f32) -> f32>,
    size: f32,
    talks: Vec<(f32, f32)>,
    /// When they are in the picture.
    there: (f32, f32),
}

impl Someone {
    fn sitting(x: f32, talks: &[(f32, f32)]) -> Someone {
        Someone {
            x: Box::new(move |_| x),
            size: 0.2,
            talks: talks.to_vec(),
            there: (0.0, f32::MAX),
        }
    }

    fn seen(&self, track: u32, now: f32) -> Option<SeenFace> {
        if now < self.there.0 || now >= self.there.1 {
            return None;
        }
        let talking = self.talks.iter().any(|(a, b)| (*a..*b).contains(&now));
        // Syllables: open, closed, open… and a mouth at rest that trembles.
        let frame = (now * FOLLOWING_FPS as f32).round() as u32;
        let mouth = match (talking, frame % 4) {
            (true, 0) => 0.02,
            (true, 1 | 3) => 0.07,
            (true, _) => 0.12,
            (false, step) => 0.01 + step as f32 * 0.001,
        };
        Some(SeenFace {
            track,
            region: Region {
                x: (self.x)(now),
                y: 0.4,
                width: self.size * 9.0 / 16.0,
                height: self.size,
            },
            mouth,
        })
    }
}

/// The faces of a piece `length` long with `people` in it.
fn look(length: f32, changes: &[f32], people: &[Someone], words: &[ReadWord]) -> PieceFaces {
    let changes: Vec<Duration> = changes.iter().map(|change| at(*change)).collect();
    let mut seen = FacesSeen::new(at(length), &changes);
    let mut shot = 0;
    for frame in 0..(length * FOLLOWING_FPS as f32) as u32 {
        let now = frame as f32 / FOLLOWING_FPS as f32;
        if seen.starts_shot(at(now)) {
            shot += 1;
        }
        let faces: Vec<SeenFace> = people
            .iter()
            .enumerate()
            .filter_map(|(index, one)| one.seen(shot * 100 + index as u32, now))
            .collect();
        seen.saw(at(now), &faces);
    }
    seen.finish(HighlightPieceId::new(), HD, words)
}

/// Where the window's left and right are at `now`, in shares of the
/// picture.
fn window(path: &[WindowPoint], now: f32, shape: impl Into<FrameShape>) -> (f32, f32) {
    let position = position_on(path, at(now)).expect("a window");
    let window = crop_window(HD, shape, position);
    (
        window.x as f32 / 1920.0,
        (window.x + window.width) as f32 / 1920.0,
    )
}

fn path(faces: &PieceFaces, length: f32) -> Vec<WindowPoint> {
    faces.window_path(
        Duration::ZERO,
        at(length),
        &ShotWindows::new(),
        AspectRatio::Vertical,
    )
}

fn holds(path: &[WindowPoint], now: f32, x: f32) -> bool {
    let (left, right) = window(path, now, AspectRatio::Vertical);
    left <= x && x <= right
}

#[test]
fn a_piece_nobody_looked_at_has_one_shot_with_a_window_in_the_middle() {
    let faces = PieceFaces::unseen(HighlightPieceId::new(), HD, at(30.0));
    assert!(!faces.any_face());
    assert_eq!(faces.shots.len(), 1);
    assert_eq!(
        path(&faces, 30.0),
        [WindowPoint {
            at: Duration::ZERO,
            position: CropPosition::CENTER
        }]
    );
}

#[test]
fn a_shot_without_faces_stays_centred_beside_one_with_a_face() {
    let mut someone = Someone::sitting(0.8, &[(0.0, 4.0)]);
    someone.there = (0.0, 4.0);
    let faces = look(8.0, &[4.0], &[someone], &words(0.0, 8.0, None));
    assert_eq!(faces.shots.len(), 2);
    assert!(faces.any_face());
    let path = path(&faces, 8.0);
    assert!(holds(&path, 1.0, 0.8));
    assert_eq!(position_on(&path, at(6.0)), Some(CropPosition::CENTER));
}

#[test]
fn one_person_who_sits_has_a_window_that_stands_still() {
    let mut someone = Someone::sitting(0.7, &[(0.0, 10.0)]);
    // Nods and leans, as people do.
    someone.x = Box::new(|now| 0.7 + 0.02 * (now * 2.0).sin());
    let faces = look(10.0, &[], &[someone], &words(0.0, 10.0, Some(1)));
    assert_eq!(faces.shots.len(), 1);
    assert_eq!(faces.shots[0].speaking, Some(0));
    let path = path(&faces, 10.0);
    assert_eq!(path.len(), 1, "{path:?}");
    let (left, right) = window(&path, 0.0, AspectRatio::Vertical);
    assert!(((left + right) / 2.0 - 0.7).abs() < 0.03, "{left} {right}");
}

#[test]
fn a_window_glides_after_someone_who_walks_and_never_loses_their_face() {
    let walk = |now: f32| 0.2 + 0.6 * ((now - 2.0) / 6.0).clamp(0.0, 1.0);
    let mut someone = Someone::sitting(0.2, &[(0.0, 10.0)]);
    someone.x = Box::new(walk);
    let half = someone.size * 9.0 / 16.0 / 2.0;
    let faces = look(10.0, &[], &[someone], &words(0.0, 10.0, None));
    let path = path(&faces, 10.0);
    assert!(path.len() > 2, "{path:?}");
    assert!(path.len() < 20, "few points say it: {}", path.len());
    let mut before: Option<f32> = None;
    for step in 0..=100 {
        let now = step as f32 / 10.0;
        let (left, right) = window(&path, now, AspectRatio::Vertical);
        let x = walk(now);
        assert!(
            left <= x - half + 0.01 && x + half - 0.01 <= right,
            "at {now} the face at {x} is out of {left}..{right}"
        );
        if let Some(before) = before {
            // The walk is 0.1 of the picture a second: the window neither
            // jumps nor runs.
            assert!((left - before).abs() < 0.02, "at {now}: {before} {left}");
        }
        before = Some(left);
    }
}

#[test]
fn ten_minutes_of_pacing_up_and_down_stay_few_enough_points_and_keep_the_face() {
    let pace = |now: f32| 0.5 + 0.25 * (now * 0.5).sin();
    let mut someone = Someone::sitting(0.5, &[]);
    someone.x = Box::new(pace);
    let faces = look(600.0, &[], &[someone], &[]);
    let path = path(&faces, 600.0);
    assert!(path.len() <= 1_200, "{}", path.len());
    for step in 0..6_000 {
        let now = step as f32 / 10.0;
        assert!(holds(&path, now, pace(now)), "at {now}");
    }
}

#[test]
fn words_that_begin_before_a_shot_leave_none_of_no_length() {
    let word = |start: f32, end: f32, speaker| ReadWord {
        text: "word".to_owned(),
        start: at(start),
        end: at(end),
        speaker: Some(speaker),
    };
    // Both are said across the change of shot at 4 s, one over the other.
    let said = [word(3.0, 7.0, 0), word(3.2, 7.5, 1)];
    let people = [
        Someone::sitting(0.2, &[(0.0, 5.5)]),
        Someone::sitting(0.8, &[(5.5, 8.0)]),
    ];
    let faces = look(8.0, &[4.0], &people, &said);
    let mut from = Duration::ZERO;
    for shot in &faces.shots {
        assert!(
            shot.range.start == from && shot.range.end > from,
            "{faces:?}"
        );
        from = shot.range.end;
    }
    assert_eq!(from, at(8.0));
}

#[test]
fn of_two_people_the_window_holds_the_one_whose_mouth_moves_with_the_words() {
    for (talker, x) in [(0, 0.25), (1, 0.75)] {
        let people = [0, 1].map(|index| {
            let talks = [(0.0, 5.0)];
            Someone::sitting(
                [0.25, 0.75][index],
                if index == talker { &talks } else { &[] },
            )
        });
        let faces = look(5.0, &[], &people, &words(0.0, 5.0, None));
        assert_eq!(faces.shots.len(), 1);
        assert_eq!(faces.shots[0].faces.len(), 2);
        assert_eq!(faces.shots[0].speaking, Some(talker));
        assert!(holds(&path(&faces, 5.0), 2.0, x));
    }
}

#[test]
fn the_window_passes_to_who_answers_and_not_for_a_yes() {
    // The first asks, the second says a word in between, then answers.
    let people = [
        Someone::sitting(0.25, &[(0.0, 8.0)]),
        Someone::sitting(0.75, &[(4.0, 4.4), (8.0, 14.0)]),
    ];
    let mut said = words(0.0, 4.0, Some(3));
    said.extend(words(4.0, 4.4, Some(7)));
    said.extend(words(4.4, 8.0, Some(3)));
    said.extend(words(8.0, 14.0, Some(7)));
    for known in [true, false] {
        let mut said = said.clone();
        if !known {
            said.iter_mut().for_each(|word| word.speaker = None);
        }
        let faces = look(14.0, &[], &people, &said);
        let speaking: Vec<_> = faces.shots.iter().map(|shot| shot.speaking).collect();
        assert_eq!(speaking, [Some(0), Some(1)], "speakers known: {known}");
        let passes = faces.shots[1].range.start;
        assert!(
            passes.abs_diff(at(8.0)) <= at(if known { 0.01 } else { 2.0 }),
            "{passes:?}"
        );
        assert_eq!(faces.shots[0].range.end, passes);
        assert_eq!(faces.shots[1].range.end, at(14.0));
        let path = path(&faces, 14.0);
        assert!(holds(&path, 5.0, 0.25) && holds(&path, 4.2, 0.25));
        assert!(holds(&path, 11.0, 0.75));
        // It cuts over: no picture is taken in between.
        let just = passes - Duration::from_millis(1);
        assert!(holds(&path, just.as_secs_f32(), 0.25), "{path:?}");
        assert!(holds(&path, passes.as_secs_f32(), 0.75), "{path:?}");
    }
}

#[test]
fn someone_who_laughs_all_along_does_not_take_the_voice_of_who_speaks() {
    // Both mouths move while the first speaks, only the second's after.
    let people = [
        Someone::sitting(0.25, &[(0.0, 5.0)]),
        Someone::sitting(0.75, &[(0.0, 10.0)]),
    ];
    let mut said = words(0.0, 5.0, Some(1));
    said.extend(words(5.0, 10.0, Some(2)));
    let faces = look(10.0, &[], &people, &said);
    let speaking: Vec<_> = faces.shots.iter().map(|shot| shot.speaking).collect();
    assert_eq!(speaking, [Some(0), Some(1)]);
}

#[test]
fn two_people_in_one_window_are_not_cut_between() {
    let mut people = [
        Someone::sitting(0.45, &[(0.0, 4.0)]),
        Someone::sitting(0.58, &[(4.0, 10.0)]),
    ];
    people.iter_mut().for_each(|one| one.size = 0.15);
    let mut said = words(0.0, 4.0, Some(1));
    said.extend(words(4.0, 10.0, Some(2)));
    let faces = look(10.0, &[], &people, &said);
    assert_eq!(faces.shots.len(), 1);
    assert_eq!(faces.shots[0].speaking, Some(1), "who speaks the most");
}

#[test]
fn a_voice_nobody_is_seen_with_leaves_the_window_on_the_largest_face() {
    let mut people = [Someone::sitting(0.2, &[]), Someone::sitting(0.8, &[])];
    people[1].size = 0.3;
    let faces = look(5.0, &[], &people, &words(0.0, 5.0, Some(1)));
    assert_eq!(faces.shots[0].speaking, None);
    assert_eq!(faces.shots[0].led_by(), Some(1));
    assert!(holds(&path(&faces, 5.0), 2.0, 0.8));
}

#[test]
fn a_passer_by_is_no_face_of_the_shot() {
    let mut passing = Someone::sitting(0.1, &[]);
    passing.there = (3.0, 4.0);
    let people = [Someone::sitting(0.6, &[(0.0, 10.0)]), passing];
    let faces = look(10.0, &[], &people, &words(0.0, 10.0, None));
    assert_eq!(faces.shots[0].faces.len(), 1);
}

#[test]
fn what_the_user_picks_wins_in_its_shot_only() {
    let people = [
        Someone::sitting(0.25, &[(0.0, 10.0)]),
        Someone::sitting(0.75, &[]),
    ];
    let faces = look(10.0, &[5.0], &people, &words(0.0, 10.0, None));
    assert_eq!(faces.shots.len(), 2);
    let with = |pick| {
        faces.window_path(
            Duration::ZERO,
            at(10.0),
            &ShotWindows::from([(at(5.0), pick)]),
            AspectRatio::Vertical,
        )
    };
    let other = with(ShotWindow::Face(1));
    assert!(holds(&other, 2.0, 0.25) && holds(&other, 7.0, 0.75));
    let hand = CropPosition::new(120, 500);
    assert_eq!(
        position_on(&with(ShotWindow::At(hand)), at(7.0)),
        Some(hand)
    );
    assert_eq!(
        position_on(&with(ShotWindow::CENTERED), at(7.0)),
        Some(CropPosition::CENTER)
    );
    // A face the shot has no longer: who speaks.
    assert!(holds(&with(ShotWindow::Face(9)), 7.0, 0.25));
}

#[test]
fn a_clip_gets_the_part_of_the_way_it_plays() {
    let people = [
        Someone::sitting(0.25, &[(0.0, 10.0)]),
        Someone::sitting(0.75, &[]),
    ];
    let faces = look(10.0, &[5.0], &people, &words(0.0, 10.0, None));
    let picks = ShotWindows::from([(at(5.0), ShotWindow::Face(1))]);
    let part = |start, end| faces.window_path(at(start), at(end), &picks, AspectRatio::Vertical);
    assert_eq!(part(1.0, 4.0).len(), 1);
    assert!(holds(&part(1.0, 4.0), 2.0, 0.25));
    assert_eq!(part(5.0, 9.0).len(), 1, "a clip that starts with the shot");
    assert!(holds(&part(5.0, 9.0), 6.0, 0.75));
    let both = part(4.0, 6.0);
    assert_eq!(both.first().map(|point| point.at), Some(at(4.0)));
    assert!(holds(&both, 4.99, 0.25) && holds(&both, 5.0, 0.75));
    assert_eq!(faces.shots_in(at(1.0), at(4.0)), 0..1);
    assert_eq!(faces.shots_in(at(4.0), at(5.0)), 0..1);
    assert_eq!(faces.shots_in(at(4.0), at(6.0)), 0..2);
    assert_eq!(faces.shot_at(at(5.0)), 1);
}

#[test]
fn other_shapes_follow_the_same_faces() {
    let faces = look(
        5.0,
        &[],
        &[Someone::sitting(0.8, &[(0.0, 5.0)])],
        &words(0.0, 5.0, None),
    );
    let square = faces.window_path(at(0.0), at(5.0), &ShotWindows::new(), FrameShape::Square);
    let (left, right) = window(&square, 1.0, FrameShape::Square);
    assert!(left < 0.7 && right > 0.9, "{left} {right}");
}

#[test]
fn a_picture_next_to_a_change_belongs_to_the_shot_that_starts() {
    let mut seen = FacesSeen::new(at(10.0), &[at(5.0), at(0.0), at(12.0)]);
    assert!(seen.starts_shot(at(0.0)));
    assert!(!seen.starts_shot(at(4.9)));
    assert!(seen.starts_shot(at(4.97)));
    assert!(!seen.starts_shot(at(5.05)));
    let shots = seen.finish(HighlightPieceId::new(), HD, &[]).shots;
    let ranges: Vec<_> = shots.iter().map(|shot| shot.range).collect();
    assert_eq!(ranges, [range(0.0, 5.0), range(5.0, 10.0)]);
}

#[test]
fn the_camera_of_a_stream_is_found_in_its_shots_and_kept() {
    use crate::camera::tests::{face_in, stream};
    let camera = (16, 200, 192, 108);
    let mut seen = FacesSeen::new(at(12.0), &[at(6.0)]);
    for frame in 0..12 * FOLLOWING_FPS {
        let now = at(frame as f32 / FOLLOWING_FPS as f32);
        seen.starts_shot(now);
        seen.look(&stream(frame / 6, Some(camera)), now);
        let face = SeenFace {
            track: 0,
            region: face_in(camera),
            mouth: 0.02,
        };
        seen.saw(now, &[face]);
    }
    let faces = seen.finish(HighlightPieceId::new(), HD, &[]);
    let found = faces.shots[0].camera.expect("found");
    assert!(found.x + found.width / 2.0 <= 208.5 / 640.0 && found.width > 0.28);
    assert_eq!(faces.shots[1].camera, Some(found), "the same all along");

    // Two people in a room have none.
    let two = look(
        8.0,
        &[],
        &[Someone::sitting(0.2, &[]), Someone::sitting(0.8, &[])],
        &[],
    );
    assert_eq!(two.shots[0].camera, None);
}
