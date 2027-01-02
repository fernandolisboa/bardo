//! Who speaks is looked for as a highlight is cut, and its vertical frame
//! goes after them, in the preview and in the render, as the user leaves it.

use bardo_domain::{
    AspectRatio, CropPosition, Framing, ItemRef, OpeningLine, PIECE_SPARE, Pane, Provider,
    ReadWord, ReadingPart, ReadingRepository, Region, SeenFace, ShotWindow, SourceRange, Split,
    TouchChoice, TranscriptionExtras, TwoKind, TwoWindows, frame_time,
};
use bardo_media::ffmpeg::{self, AudioStream, MediaInfo, VideoStream};
use std::sync::atomic::Ordering;

use super::*;
use crate::highlight_videos::tests::{Setup, loose};
use crate::source_videos::tests::secs;
use crate::take_analysis::testing::FacesAt;
use crate::testing::arriving;
use crate::{BudgetConsent, EditAction, Editor, HighlightStage, Stage, StageState, WindowInHand};

/// `seconds` into the highlight, on the clock of its piece.
fn cut(seconds: u64) -> Duration {
    PIECE_SPARE + secs(seconds)
}

/// Two people at a table: the one on the left speaks for the first ten
/// seconds of the highlight, the one on the right after.
fn two_people(at: Duration) -> Vec<SeenFace> {
    let syllable = (at.as_secs_f32() * 4.0).fract() < 0.5;
    let left = at < cut(10);
    let face = |track: u32, x: f32, speaks: bool| SeenFace {
        track,
        region: Region {
            x,
            y: 0.4,
            width: 0.1,
            height: 0.2,
        },
        mouth: if speaks && syllable { 0.12 } else { 0.01 },
    };
    vec![face(1, 0.25, left), face(2, 0.75, !left)]
}

/// Bardo with a source read, whose pieces have a picture of 1920 × 1080
/// that changes shot ten and twenty seconds into the highlight.
fn ready(faces: Option<FacesAt>) -> Setup {
    let s = loose();
    s.read();
    looked_at(s, faces)
}

/// `s` with those pictures, and these faces in them.
fn looked_at(s: Setup, faces: Option<FacesAt>) -> Setup {
    s.h.media.probes.lock().unwrap().insert(
        "proxy".into(),
        MediaInfo {
            duration: secs(70),
            video: Some(VideoStream {
                codec: "h264".into(),
                width: 1920,
                height: 1080,
                frame_rate: (30, 1),
            }),
            audio: None::<AudioStream>,
        },
    );
    *s.h.media.shot_changes.lock().unwrap() = vec![cut(10), cut(20)];
    *s.h.vision.seen.followed.lock().unwrap() = faces;
    s
}

fn following(s: &Setup, video: VideoProjectId) -> FollowingState {
    let stage: HighlightStage = s.stage(video);
    stage.following.expect("it is cut")
}

/// The editor on `video`, its first clip selected.
fn editing(s: &Setup, video: VideoProjectId) -> Editor {
    drop(s.app.open_editor(video).unwrap());
    arriving::wait_until("the proxies are built", || {
        !s.app.editor_view(video).unwrap().is_building()
    });
    let mut editor = s.app.open_editor(video).unwrap();
    editor.select(Some(ItemRef::video(0)));
    editor
}

fn framing(editor: &Editor) -> ffmpeg::Framing {
    editor.preview_plan().unwrap().video[0].framing.clone()
}

/// Where the middle of the window is across the picture at `at` of the
/// piece, in shares of it.
fn middle(framing: &ffmpeg::Framing, at: Duration) -> f32 {
    let x = match framing {
        ffmpeg::Framing::Crop { x, .. } => *x,
        ffmpeg::Framing::Path(points) => {
            points
                .iter()
                .rev()
                .find(|point| point.at <= at)
                .unwrap_or(&points[0])
                .x
        }
        other => panic!("{other:?}"),
    };
    let window = 9.0 / 16.0 * 9.0 / 16.0;
    window / 2.0 + x * (1.0 - window)
}

#[test]
fn a_highlight_is_framed_on_who_speaks_in_each_shot() {
    let s = ready(Some(two_people));
    let video = s.make();
    assert_eq!(
        following(&s, video),
        FollowingState::Followed {
            shots: 3,
            anyone: true
        }
    );
    assert_eq!(s.h.vision.seen.shots.load(Ordering::SeqCst), 3);

    let mut editor = editing(&s, video);
    let clip = &editor.view().timeline.as_ref().unwrap().video()[0];
    assert_eq!(clip.framing, Framing::Follow);
    let shown = framing(&editor);
    assert!((middle(&shown, cut(5)) - 0.25).abs() < 0.02, "{shown:?}");
    assert!((middle(&shown, cut(15)) - 0.75).abs() < 0.02);
    assert!((middle(&shown, cut(25)) - 0.75).abs() < 0.02);

    // What is under the playhead, with the whole picture behind it.
    let shot = editor.shot_in_hand().unwrap();
    assert_eq!((shot.place, shot.shots), (0, 3));
    assert_eq!(
        (shot.speaking, shot.held, shot.pick),
        (Some(0), Some(0), None)
    );
    assert_eq!(shot.faces.len(), 2);
    let whole = s.h.media.previews().pop().unwrap();
    assert_eq!(whole.plan.video.len(), 1);
    assert_eq!(whole.plan.video[0].framing, ffmpeg::Framing::Fit);
    assert_eq!((whole.size.width, whole.size.height), (960, 540));
    assert!(editor.needs_ticks());
    assert!(editor.tick_whole().is_some());

    // The render takes the same way as the preview.
    let render = crate::editor::timeline_plan(
        editor.view(),
        &*s.app.files,
        AspectRatio::Vertical,
        crate::editor::PlanMedia::Originals,
    )
    .unwrap();
    assert_eq!(render.video[0].framing, shown);
    // A 16:9 cut shows every picture whole.
    s.app
        .edit(&mut editor, EditAction::SetAspect(AspectRatio::Landscape))
        .unwrap();
    assert_eq!(framing(&editor), ffmpeg::Framing::Fit);
    assert_eq!(editor.shot_in_hand(), None);
}

#[test]
fn each_shot_takes_another_face_a_place_or_the_middle_and_all_is_undone() {
    let s = ready(Some(two_people));
    let video = s.make();
    let mut editor = editing(&s, video);
    let set = |editor: &mut Editor, window| {
        let shot = editor.shot_in_hand().unwrap().starts;
        s.app
            .edit(editor, EditAction::SetShotWindow { shot, window })
            .unwrap();
    };
    editor.step_shot(true);
    assert_eq!(editor.playhead(), secs(10));
    assert_eq!(editor.shot_in_hand().unwrap().place, 1);
    set(&mut editor, Some(ShotWindow::Face(0)));
    let shot = editor.shot_in_hand().unwrap();
    assert_eq!((shot.speaking, shot.held), (Some(1), Some(0)));
    let shown = framing(&editor);
    assert!((middle(&shown, cut(15)) - 0.25).abs() < 0.02);
    assert!(
        (middle(&shown, cut(25)) - 0.75).abs() < 0.02,
        "its own shot"
    );

    editor.step_shot(true);
    let hand = CropPosition::new(100, 500);
    set(&mut editor, Some(ShotWindow::At(hand)));
    let shot = editor.shot_in_hand().unwrap();
    assert_eq!((shot.position, shot.held), (hand, None));
    set(&mut editor, Some(ShotWindow::CENTERED));
    assert!((middle(&framing(&editor), cut(25)) - 0.5).abs() < 0.01);
    // There is no fourth shot.
    let at = editor.playhead();
    editor.step_shot(true);
    assert_eq!(editor.playhead(), at);
    editor.step_shot(false);
    assert_eq!(editor.playhead(), secs(10));

    // Saved with the cut.
    let kept = s.app.open_editor(video).unwrap();
    assert_eq!(framing(&kept), framing(&editor));
    for _ in 0..3 {
        s.app.edit(&mut editor, EditAction::Undo).unwrap();
    }
    assert!((middle(&framing(&editor), cut(15)) - 0.75).abs() < 0.02);
    s.app.edit(&mut editor, EditAction::Redo).unwrap();
    set(&mut editor, None);
    assert_eq!(editor.shot_in_hand().unwrap().held, Some(1));
}

#[test]
fn without_the_models_the_window_waits_in_the_middle_and_nothing_fails() {
    let s = ready(Some(two_people));
    s.h.vision.seen.missing.store(true, Ordering::SeqCst);
    let video = s.make();
    assert_eq!(following(&s, video), FollowingState::NotLooked(None));
    assert_eq!(s.stages(video)[1], (Stage::Edit, StageState::Open));

    // The shots are known all the same: each takes a window by hand.
    let mut editor = editing(&s, video);
    assert_eq!(framing(&editor), ffmpeg::Framing::Crop { x: 0.5, y: 0.5 });
    let shot = editor.shot_in_hand().unwrap();
    assert_eq!((shot.shots, shot.faces.len()), (3, 0));
    editor.step_shot(true);
    let hand = CropPosition::new(900, 500);
    s.app
        .edit(
            &mut editor,
            EditAction::SetShotWindow {
                shot: cut(10),
                window: Some(ShotWindow::At(hand)),
            },
        )
        .unwrap();

    // Looked for again, it says why it cannot; the video is as it was.
    s.app.look_for_speakers(video).unwrap();
    let ended = arriving::ended(&s.app, s.app.following_job(video).unwrap().id());
    assert_eq!(ended.state(), JobState::Failed);
    match following(&s, video) {
        FollowingState::NotLooked(Some(failure)) => {
            assert_eq!(failure.kind, JobFailureKind::VisionModels);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(s.stage(video).making, MakingState::Ready);
    assert_eq!(s.stages(video)[0].1, StageState::Done);

    // With them, the open editor takes the windows, and keeps the one
    // placed by hand.
    s.h.vision.seen.missing.store(false, Ordering::SeqCst);
    s.app.look_for_speakers(video).unwrap();
    arriving::ended(&s.app, s.app.following_job(video).unwrap().id());
    assert!(matches!(
        following(&s, video),
        FollowingState::Followed { shots: 3, .. }
    ));
    assert!(
        s.app.look_for_speakers(video).is_err(),
        "nothing left to do"
    );
    s.app.refresh_editor(&mut editor).unwrap();
    let shown = framing(&editor);
    assert!((middle(&shown, cut(5)) - 0.25).abs() < 0.02);
    assert!(middle(&shown, cut(15)) > 0.77, "{shown:?}");
}

#[test]
fn a_piece_nobody_is_seen_in_keeps_its_windows_in_the_middle() {
    let s = ready(None);
    let video = s.make();
    assert_eq!(
        following(&s, video),
        FollowingState::Followed {
            shots: 3,
            anyone: false
        }
    );
    let editor = editing(&s, video);
    assert_eq!(framing(&editor), ffmpeg::Framing::Crop { x: 0.5, y: 0.5 });
}

#[test]
fn a_failure_halfway_leaves_the_video_made() {
    let s = ready(Some(two_people));
    s.h.vision.seen.follower_fails.store(true, Ordering::SeqCst);
    let video = s.make();
    assert_eq!(following(&s, video), FollowingState::NotLooked(None));
    // A file that will not be read, too: then not even the shots are known.
    let s = ready(Some(two_people));
    s.h.media.probes.lock().unwrap().clear();
    let video = s.make();
    assert_eq!(following(&s, video), FollowingState::NotLooked(None));
    let editor = editing(&s, video);
    assert_eq!(framing(&editor), ffmpeg::Framing::Crop { x: 0.5, y: 0.5 });
    assert_eq!(editor.shot_in_hand().unwrap().shots, 1);
}

#[test]
fn a_window_placed_before_the_shots_were_known_stays_where_the_highlight_starts() {
    let s = ready(Some(two_people));
    // The piece has another shot in what it keeps before the highlight.
    *s.h.media.shot_changes.lock().unwrap() = vec![secs(1), cut(10), cut(20)];
    let probes = std::mem::take(&mut *s.h.media.probes.lock().unwrap());
    let video = s.make();
    *s.h.media.probes.lock().unwrap() = probes;
    let mut editor = editing(&s, video);
    let shot = editor.shot_in_hand().unwrap();
    let hand = ShotWindow::At(CropPosition::new(900, 500));
    let set = |window| EditAction::SetShotWindow {
        shot: shot.starts,
        window,
    };
    // One kept before the highlight starts moves with the next.
    let before = EditAction::SetShotWindow {
        shot: Duration::ZERO,
        window: Some(ShotWindow::CENTERED),
    };
    s.app.edit(&mut editor, before).unwrap();
    let again = editor.shot_in_hand().unwrap();
    assert_eq!(
        (again.starts, again.pick),
        (shot.starts, Some(ShotWindow::CENTERED))
    );
    s.app.edit(&mut editor, set(Some(hand))).unwrap();
    assert_eq!(editor.shot_in_hand().unwrap().pick, Some(hand));

    s.app.look_for_speakers(video).unwrap();
    arriving::ended(&s.app, s.app.following_job(video).unwrap().id());
    s.app.refresh_editor(&mut editor).unwrap();
    editor.select(Some(ItemRef::video(0)));
    let first = editor.shot_in_hand().unwrap();
    assert_eq!((first.shots, first.pick), (3, Some(hand)));
    let shown = framing(&editor);
    assert!(middle(&shown, cut(5)) > 0.7, "{shown:?}");

    // It is let go like any other.
    let back = EditAction::SetShotWindow {
        shot: first.starts,
        window: None,
    };
    s.app.edit(&mut editor, back).unwrap();
    assert_eq!(editor.shot_in_hand().unwrap().pick, None);
    assert!((middle(&framing(&editor), cut(5)) - 0.25).abs() < 0.02);
}

#[test]
fn stopped_while_it_looks_the_video_stands_and_can_be_looked_over_later() {
    let s = ready(Some(two_people));
    s.h.vision.seen.hold.store(true, Ordering::SeqCst);
    let video = s
        .app
        .make_highlight(s.marked(), false, BudgetConsent::Ask)
        .unwrap();
    let job = s.app.making_job(video).unwrap().id();
    arriving::wait_until("it is looking", || {
        s.h.vision.seen.shots.load(Ordering::SeqCst) > 0
    });
    assert_eq!(s.stages(video)[0], (Stage::Highlight, StageState::Working));
    s.app.cancel_job(job).unwrap();
    s.h.vision.seen.hold.store(false, Ordering::SeqCst);
    arriving::ended(&s.app, job);
    assert_eq!(s.stage(video).making, MakingState::Ready);
    assert_eq!(following(&s, video), FollowingState::NotLooked(None));
    s.app.look_for_speakers(video).unwrap();
    arriving::ended(&s.app, s.app.following_job(video).unwrap().id());
    assert!(matches!(
        following(&s, video),
        FollowingState::Followed { .. }
    ));
}

#[test]
fn the_playhead_lands_on_the_first_frame_of_a_shot() {
    let s = ready(Some(two_people));
    // Between two frames.
    *s.h.media.shot_changes.lock().unwrap() =
        vec![PIECE_SPARE + frame_time(300) + Duration::from_millis(9)];
    let video = s.make();
    let mut editor = editing(&s, video);
    editor.step_shot(true);
    assert_eq!(editor.playhead(), frame_time(301));
    assert_eq!(editor.shot_in_hand().unwrap().place, 1);
    editor.step_shot(false);
    assert_eq!(editor.playhead(), Duration::ZERO);
}

#[test]
fn a_picture_is_looked_at_small_and_in_its_shape() {
    let size = |width, height| looked_at_size(PictureSize::new(width, height));
    assert_eq!(size(1920, 1080), (1280, 720));
    assert_eq!(size(1080, 1920), (720, 1280));
    assert_eq!(size(640, 360), (640, 360));
    assert_eq!(size(853, 481), (854, 482));
}

/// Four words and a second of silence, over and over, by nobody known.
fn say(s: &Setup) {
    let source = s.app.own_source(s.source).unwrap();
    let words = (0..600)
        .filter(|at| at % 5 != 4)
        .map(|at| ReadWord {
            text: format!("word{at}{}", if at % 5 == 3 { "." } else { "" }),
            start: secs(at),
            end: secs(at + 1),
            speaker: None,
        })
        .collect();
    let part = ReadingPart {
        range: SourceRange {
            start: Duration::ZERO,
            end: secs(600),
        },
        provider: Provider::ElevenLabs,
        model: "scribe_v2".into(),
        told: TranscriptionExtras::default(),
        words,
        sounds: Vec::new(),
    };
    s.h.db
        .save_reading_part(source.owner, &source.file.fingerprint, &part)
        .unwrap();
}

/// The two of [`two_people`], talking across the change of picture too: the
/// word passes from one to the other inside the first shot of the picture.
fn two_turns(at: Duration) -> Vec<SeenFace> {
    let mut faces = two_people(at);
    let speaks = usize::from(at >= cut(5));
    let open = (at.as_secs_f32() * 4.0).fract() < 0.5;
    for (index, face) in faces.iter_mut().enumerate() {
        face.mouth = if index == speaks && open { 0.12 } else { 0.01 };
    }
    faces
}

#[test]
fn a_window_goes_a_step_each_way_and_stops_at_the_edge() {
    let window = WindowInHand {
        size: 500,
        share: (0.4, 1.0),
        position: CropPosition::new(980, 500),
    };
    assert_eq!(window.zoom(), 200);
    let place = |pane: Option<Pane>| match pane {
        Some(Pane::At { position, size }) => Some((position.x(), position.y(), size)),
        _ => None,
    };
    assert_eq!(place(window.nudged(50, 0)), Some((1_000, 500, 500)));
    assert_eq!(place(window.nudged(-50, 0)), Some((930, 500, 500)));
    // As tall as the picture, it has no way up or down.
    assert_eq!(window.nudged(0, 50), None);
}

fn choose(s: &Setup, editor: &mut Editor, set: fn(&mut TouchChoice)) {
    let mut choice = editor.view().timeline.as_ref().unwrap().touches().choice();
    set(&mut choice);
    s.app.choose_touches(editor, &choice).unwrap();
    editor.select(Some(ItemRef::video(0)));
}

fn render_plan(s: &Setup, editor: &Editor) -> ffmpeg::RenderPlan {
    crate::editor::timeline_plan(
        editor.view(),
        &*s.app.files,
        AspectRatio::Vertical,
        crate::editor::PlanMedia::Originals,
    )
    .unwrap()
}

/// The framings of the preview, which the render has too.
fn framings(s: &Setup, editor: &Editor) -> Vec<ffmpeg::Framing> {
    let of = |plan: ffmpeg::RenderPlan| -> Vec<(ffmpeg::Framing, Duration, Duration)> {
        plan.video
            .into_iter()
            .map(|clip| (clip.framing, clip.start, clip.duration))
            .collect()
    };
    let preview = of(editor.preview_plan().unwrap());
    assert_eq!(preview, of(render_plan(s, editor)));
    let whole: Duration = preview.iter().map(|(.., duration)| *duration).sum();
    assert_eq!(whole, editor.view().timeline.as_ref().unwrap().duration());
    preview.into_iter().map(|(framing, ..)| framing).collect()
}

#[test]
fn two_people_go_one_above_the_other_where_they_fit_and_back_in_one_edit() {
    let s = looked_at(loose(), Some(two_turns));
    say(&s);
    let video = s.make();
    let mut editor = editing(&s, video);
    assert_eq!(framings(&s, &editor).len(), 1, "nothing changes by itself");
    let shot = editor.shot_in_hand().unwrap();
    assert_eq!(shot.two, None);
    assert_eq!(shot.proposal, Some(TwoWindows::people(0, 1)));

    choose(&s, &mut editor, |choice| choice.two_windows = true);
    let shown = framings(&s, &editor);
    assert!(
        (shown.iter()).all(|framing| matches!(framing, ffmpeg::Framing::Stacked { .. })),
        "{shown:?}"
    );
    let middles = |editor: &Editor| -> Vec<Option<f32>> {
        let lines = render_plan(&s, editor).captions.unwrap().lines;
        lines.iter().map(|line| line.middle).collect()
    };
    let between = middles(&editor);
    assert!(!between.is_empty() && between.iter().all(|middle| *middle == Some(0.5)));
    // One window for the first shot of the picture: for both its turns, in
    // one edit.
    let set = |editor: &mut Editor, window| {
        let shot = editor.shot_in_hand().unwrap().starts;
        s.app
            .edit(editor, EditAction::SetShotWindow { shot, window })
            .unwrap();
    };
    set(&mut editor, Some(ShotWindow::Speaker));
    let windows = |editor: &Editor| editor.view().timeline.as_ref().unwrap().windows().clone();
    assert_eq!(windows(&editor).len(), 2);
    assert_eq!(editor.shot_in_hand().unwrap().two, None);
    assert_eq!(middles(&editor)[0], None, "back where its style has it");
    assert!(matches!(
        framings(&s, &editor)[..],
        [
            ffmpeg::Framing::Path(_),
            ffmpeg::Framing::Stacked { .. },
            ..
        ]
    ));
    // And back to two, for both turns as well.
    set(&mut editor, None);
    assert!(windows(&editor).is_empty());
    assert_eq!(framings(&s, &editor), shown);
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(windows(&editor).len(), 2);
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert!(windows(&editor).is_empty());
    assert_eq!(framings(&s, &editor), shown);

    // Swapped and split elsewhere, kept with the cut.
    let two = TwoWindows {
        split: Split::new(60),
        ..TwoWindows::people(0, 1).swapped()
    };
    set(&mut editor, Some(ShotWindow::Two(two)));
    let hand = editor.shot_in_hand().unwrap().two.unwrap();
    assert_eq!(hand.windows, two);
    let [upper, lower] = hand.seen.map(|window| window.unwrap().region());
    assert!((upper.x - 0.75).abs() < 0.03 && (lower.x - 0.25).abs() < 0.03);
    let kept = s.app.open_editor(video).unwrap();
    assert_eq!(framings(&s, &kept), framings(&s, &editor));
    // A wide cut shows every picture whole, and its shots are not in hand.
    s.app
        .edit(&mut editor, EditAction::SetAspect(AspectRatio::Landscape))
        .unwrap();
    assert_eq!(framing(&editor), ffmpeg::Framing::Fit);
    assert_eq!(editor.shot_in_hand(), None);
}

/// A game with a small camera in the bottom left corner.
fn streamer(at: Duration) -> Vec<SeenFace> {
    let open = (at.as_secs_f32() * 4.0).fract() < 0.5;
    vec![SeenFace {
        track: 1,
        region: Region {
            x: 0.175,
            y: 0.67,
            width: 0.06,
            height: 0.12,
        },
        mouth: if open { 0.12 } else { 0.01 },
    }]
}

#[test]
fn a_camera_not_found_is_placed_by_hand_over_its_screen() {
    let s = ready(Some(streamer));
    let video = s.make();
    let mut editor = editing(&s, video);
    let shot = editor.shot_in_hand().unwrap();
    assert!(!shot.camera && shot.proposal.is_none());
    let [_, camera] = shot.asked;
    assert_eq!(camera.kind, TwoKind::Camera);
    let set = |editor: &mut Editor, two| {
        let shot = editor.shot_in_hand().unwrap().starts;
        let window = Some(ShotWindow::Two(two));
        s.app
            .edit(editor, EditAction::SetShotWindow { shot, window })
            .unwrap();
    };
    // It starts around the face there is.
    set(&mut editor, camera);
    let around = |editor: &Editor| {
        let two = editor.shot_in_hand().unwrap().two.unwrap();
        two.seen[0].unwrap().region()
    };
    let first = around(&editor);
    assert!((first.x - 0.175).abs() < 0.05 && first.width < 0.35);
    let position = CropPosition::new(0, 1_000);
    set(
        &mut editor,
        camera.with_pane(
            true,
            Pane::At {
                position,
                size: 260,
            },
        ),
    );
    let placed = around(&editor);
    assert!(placed.x - placed.width / 2.0 < 0.001);
    let ffmpeg::Framing::Stacked { top, .. } = &framings(&s, &editor)[0] else {
        panic!("two windows");
    };
    let ffmpeg::Pane::Window(top) = top else {
        panic!("a window");
    };
    assert_eq!((top.across, top.down), (placed.width, placed.height));
}

#[test]
fn the_window_comes_closer_for_the_lines_the_user_leaves() {
    let s = looked_at(loose(), Some(two_people));
    say(&s);
    let video = s.make();
    let mut editor = editing(&s, video);
    choose(&s, &mut editor, |choice| {
        choice.closer = true;
        choice.progress_bar = true;
        choice.opening = OpeningLine::Throughout;
    });
    s.app.set_opening_line(&mut editor, "Listen").unwrap();
    // One marked by hand has no strong line of its own.
    assert_eq!(framings(&s, &editor).len(), 1);
    let line = {
        let timeline = editor.view().timeline.as_ref().unwrap();
        assert!(timeline.closer_lines().is_empty());
        (0..10)
            .find_map(|at| timeline.line_at(secs(at)))
            .expect("somebody speaks")
    };
    let closer = EditAction::SetCloser { line, closer: true };
    s.app.edit(&mut editor, closer).unwrap();
    let shown = framings(&s, &editor);
    assert!((shown.iter()).any(|framing| matches!(framing, ffmpeg::Framing::Close(_))));
    assert!(shown.len() <= 3, "{shown:?}");
    // All of the picture is shown while a shot is in hand, line or not.
    editor.select(None);
    editor.select(Some(ItemRef::video(0)));
    let whole = s.h.media.previews().pop().unwrap();
    assert_eq!(whole.plan.video[0].framing, ffmpeg::Framing::Fit);
    // Nothing of the cut is written over it.
    let cut = render_plan(&s, &editor);
    assert!(!cut.credits.is_empty() && cut.extras.bar.is_some());
    assert!(whole.plan.credits.is_empty() && whole.plan.extras.bar.is_none());
    let kept = s.app.open_editor(video).unwrap();
    assert_eq!(framings(&s, &kept), shown);
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(framings(&s, &editor).len(), 1);
}
