//! The Capture stage's player and takes (issue #972).

use std::path::Path;
use std::time::{Duration, SystemTime};

use bardo_app::bardo_domain::{
    AnalysisPart, CaptureRepository as _, ChannelRepository, ClipModelRef, ControlVideo, Device,
    JobKind, LookFaceMeasure, LookImage, PersonaLook, PersonaRepository as _, ScenesForm, Take,
    TakeAnalysis, TakeChecks, TakePrompt, TakeResult, TakeSet, TakeStep, Takes,
    ThemeRepository as _, TourId, VideoProjectId, control_fingerprint, needed_analyses,
};
use bardo_app::{
    Control, FilmOf, GuidePlace, ShowcasePlace, StageVideo, TakeStand, TourAnchor, look_print,
};
use bardo_storage::Database;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use super::super::publish_tests::{STYLES, render_ready};
use super::super::stage_video::tests::{until, with_picture};
use super::super::{ProjectsScreen, Stage};
use crate::guide::GuideEvent;
use crate::kit::{self, PlayerAct};
use crate::layout;
use crate::shell::Shell;

/// Cuts the showcase's recording into takes that start at these seconds.
fn cut_at(folder: &Path, video: VideoProjectId, starts: &[u64]) {
    let db = Database::open(&folder.join("bardo.db")).unwrap();
    let capture = db.capture(video).unwrap().unwrap();
    let words = capture.takes.as_slice().last().unwrap().words.end;
    let end = capture.video.duration;
    let takes = (starts.iter().enumerate())
        .map(|(nth, start)| Take {
            words: words * nth / starts.len()..words * (nth + 1) / starts.len(),
            start: Duration::from_secs(*start),
            end: starts
                .get(nth + 1)
                .map_or(end, |next| Duration::from_secs(*next)),
            revision: 2 + nth as u32,
            mode: Default::default(),
            set: TakeSet::Room,
            model: None,
        })
        .collect();
    let takes = Takes::restore(words, takes).unwrap();
    db.save_takes(video, capture.id, &takes).unwrap();
}

fn open<'a>(
    folder: &Path,
    starts: Option<&[u64]>,
    cx: &'a mut TestAppContext,
) -> (Entity<ProjectsScreen>, &'a mut VisualTestContext) {
    let (_, screen, cx) = open_in_shell(folder, starts, cx);
    (screen, cx)
}

fn open_in_shell<'a>(
    folder: &Path,
    starts: Option<&[u64]>,
    cx: &'a mut TestAppContext,
) -> (
    Entity<Shell>,
    Entity<ProjectsScreen>,
    &'a mut VisualTestContext,
) {
    let bardo = crate::headless::showcase(folder);
    let video = render_ready(&bardo).id;
    if let Some(starts) = starts {
        cut_at(folder, video, starts);
    }
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    cx.executor().allow_parking();
    let screen = shell.read_with(cx, |shell, _| shell.videos().clone());
    shell.update_in(cx, |shell, window, cx| {
        let place = GuidePlace::Stage(Stage::Capture);
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    screen.update_in(cx, |screen, window, cx| {
        screen.show_project(video, window, cx);
        screen.show_stage(Stage::Capture, window, cx);
    });
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    cx.run_until_parked();
    (shell, screen, cx)
}

fn reload(screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext) {
    screen.update_in(cx, |screen, window, cx| {
        screen.load(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

fn position(screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext) -> Duration {
    screen.update(cx, |screen, _| screen.stage_player.position())
}

fn act(screen: &Entity<ProjectsScreen>, act: PlayerAct, cx: &mut VisualTestContext) {
    screen.update(cx, |screen, cx| screen.act_on_stage_video(act, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_recording_plays_pauses_and_goes_where_it_is_told(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), None, cx);
    until("a picture", &screen, cx, with_picture);
    screen.update(cx, |screen, _| {
        let film = screen.stage_player.film().unwrap();
        assert_eq!(film.of, FilmOf::Recording);
        assert_eq!(film.duration, Duration::from_secs(24));
        assert!(!screen.stage_player.is_playing(), "at rest until asked");
    });
    act(&screen, PlayerAct::Go(Duration::from_secs(10)), cx);
    assert_eq!(position(&screen, cx), Duration::from_secs(10));
    act(&screen, PlayerAct::Toggle, cx);
    assert!(screen.update(cx, |screen, _| screen.stage_player.is_playing()));
    act(&screen, PlayerAct::Toggle, cx);
    assert!(!screen.update(cx, |screen, _| screen.stage_player.is_playing()));
    assert!(position(&screen, cx) >= Duration::from_secs(10));

    // Its takes have pictures of the recording.
    until("a take's picture", &screen, cx, |screen| {
        let path = screen.capture.frames_of.as_deref();
        let capture = screen.narration.as_ref().unwrap().capture.as_ref();
        let take = &capture.unwrap().takes.as_slice()[0];
        (screen.take_frames)
            .ready_at(path, bardo_app::take_moment(take))
            .is_some()
    });
}

#[gpui_kit::test]
fn a_mark_goes_to_its_take(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let starts = [0, 4, 8, 12, 16, 20];
    let (screen, cx) = open(folder.path(), Some(&starts), cx);
    until("a picture", &screen, cx, with_picture);
    let last = cx.debug_bounds("capture-take-5").unwrap();
    let player = cx.debug_bounds("stage-video").unwrap();
    assert!(last.top() > kit::fixed(780.), "{last:?}");

    act(&screen, PlayerAct::Mark(5), cx);
    // Scrolled to as it is drawn, it is there in the next frame.
    screen.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(position(&screen, cx), Duration::from_secs(20));
    screen.update(cx, |screen, _| {
        let takes = screen.narration.as_ref().unwrap().capture.as_ref().unwrap();
        assert_eq!(screen.take_playing(takes.takes.as_slice()), Some(5));
    });
    // The page went towards it, and the player is still there to listen.
    let after = cx.debug_bounds("stage-video").unwrap();
    assert!(after.top() < player.top(), "{after:?} {player:?}");
    let seen = |id: &'static str, cx: &mut VisualTestContext| {
        let at = cx.debug_bounds(id).unwrap();
        assert!(
            at.top() >= kit::fixed(0.) && at.bottom() < kit::fixed(780.),
            "{id}: {at:?}"
        );
    };
    seen("stage-video", cx);
    // One that fits beside it is in view.
    act(&screen, PlayerAct::Mark(0), cx);
    screen.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    seen("stage-video", cx);
    seen("take-stand-0", cx);
    // The line under the wave names one that does not, and its button goes
    // all the way.
    act(&screen, PlayerAct::Mark(5), cx);
    screen.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    seen("show-take", cx);
    let go = cx.debug_bounds("show-take").unwrap();
    cx.simulate_click(go.center(), gpui_kit::Modifiers::none());
    screen.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    seen("take-stand-5", cx);
}

/// The takes are what the stage is for: the first shows with no scrolling.
#[gpui_kit::test]
fn the_first_take_is_in_view_in_every_style(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), None, cx);
    until("a picture", &screen, cx, with_picture);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
        cx.run_until_parked();
        let player = cx.debug_bounds("stage-video").unwrap();
        let frame = cx.debug_bounds("take-frame").unwrap();
        let stand = cx.debug_bounds("take-stand-0").unwrap();
        assert!(player.bottom() < frame.top(), "{style:?}");
        assert!(frame.bottom() < kit::fixed(780.), "{style:?}: {frame:?}");
        assert!(stand.bottom() < frame.bottom(), "{style:?}: {stand:?}");
        // The chip of the checks is a chip, not a band.
        screen.update(cx, |screen, cx| {
            screen.capture.steps_open = vec![0];
            cx.notify();
        });
        cx.run_until_parked();
        let passed = cx.debug_bounds("checks-passed").unwrap();
        assert!(passed.size.width < kit::fixed(200.), "{passed:?}");

        screen.update(cx, |screen, _| screen.capture.steps_open.clear());
        for width in [900., 640.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
            cx.run_until_parked();
            for id in ["stage-video", "capture-facts", "capture-take-0"] {
                let there = cx.debug_bounds(id).unwrap();
                assert!(
                    there.right() <= kit::fixed(width),
                    "{style:?} {width} {id}: {there:?}"
                );
            }
        }
    }
}

#[gpui_kit::test]
fn a_recording_that_is_gone_leaves_its_takes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), Some(&[0, 12]), cx);
    until("a picture", &screen, cx, with_picture);
    assert!(cx.debug_bounds("take-analyze-0").is_some());
    let path = screen.update(cx, |screen, cx| {
        let view = screen.narration.as_ref().unwrap();
        let bardo = screen.bardo.read(cx);
        bardo
            .recording_path(view.capture.as_ref().unwrap())
            .unwrap()
    });
    std::fs::remove_file(path).unwrap();
    reload(&screen, cx);
    screen.update(cx, |screen, _| {
        assert_eq!(screen.stage_player.shown, Some(StageVideo::RecordingGone));
        assert!(screen.stage_player.player.is_none());
        assert_eq!(screen.capture.frames_of, None);
    });
    assert!(cx.debug_bounds("stage-video").is_some());
    assert!(cx.debug_bounds("take-stand-0").is_some());
    // Nothing of it can be analyzed, so nothing asks for that.
    assert!(cx.debug_bounds("take-analyze-0").is_none());
    assert_eq!(kit::lead::on_screen().0, None);

    // The way out: another one is imported on Narration.
    let narration = cx.debug_bounds("recording-gone-narration").unwrap();
    assert!(narration.size.width < kit::fixed(240.), "{narration:?}");
    cx.simulate_click(narration.center(), Modifiers::default());
    cx.run_until_parked();
    screen.update(cx, |screen, _| {
        assert_eq!(screen.current_stage(), Some(Stage::Narration));
    });
}

/// Its file is closed first: Windows does not remove an open one.
#[gpui_kit::test]
fn a_recording_being_played_can_be_removed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), None, cx);
    until("a picture", &screen, cx, with_picture);
    act(&screen, PlayerAct::Toggle, cx);
    let recording = screen.update_in(cx, |screen, window, cx| {
        let view = screen.narration.as_ref().unwrap();
        let capture = view.capture.as_ref().unwrap();
        let path = screen.bardo.read(cx).recording_path(capture).unwrap();
        screen.remove_capture(window, cx);
        assert!(screen.stage_player.player.is_none());
        assert_eq!(screen.capture.error, None);
        path
    });
    cx.run_until_parked();
    let name = recording.file_stem().unwrap().to_str().unwrap();
    let left: Vec<_> = std::fs::read_dir(recording.parent().unwrap())
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .filter(|file| file.contains(name))
        .collect();
    assert_eq!(left, Vec::<String>::new());
}

/// Of many takes with a step to do, one is the screen's next.
#[gpui_kit::test]
fn one_take_leads(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), Some(&[0, 6, 12, 18]), cx);
    screen.update(cx, |screen, _| {
        let stands = screen.take_stands();
        assert_eq!(stands.len(), 4);
        assert!(stands.iter().all(|stand| stand.has_next()), "{stands:?}");
    });
    cx.run_until_parked();
    let (lead, contested) = kit::lead::on_screen();
    assert_eq!((lead, contested), (Some(kit::Lead::NextStep), 0));
    // Its button does what it says.
    let analyses = |cx: &mut VisualTestContext| {
        screen.update(cx, |screen, cx| {
            let jobs = screen.bardo.read(cx).jobs();
            jobs.iter()
                .filter(|job| job.kind() == JobKind::TakeAnalysis)
                .count()
        })
    };
    let before = analyses(cx);
    let analyze = cx.debug_bounds("take-analyze-0");
    let analyze = analyze.expect("the first take is analyzed by its button");
    cx.simulate_click(analyze.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(analyses(cx) > before);
}

/// Takes every take to its written prompt: analyzed, its control video
/// approved, and a look on the persona that performs. `made` says what the
/// provider made of each take; a test is approved, too.
fn prompted(
    db: &Database,
    folder: &Path,
    video: VideoProjectId,
    model: &ClipModelRef,
    made: impl Fn(u32) -> &'static [TakeStep],
) {
    let capture = db.capture(video).unwrap().unwrap();
    let project = db.project(video).unwrap().unwrap();
    let channel = project
        .channel
        .and_then(|id| ChannelRepository::get(db, id).unwrap());
    let persona = project
        .persona
        .or_else(|| channel.and_then(|channel| channel.details.default_persona()))
        .unwrap();
    let mut look = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(720, 1280, image::Rgb([90, 110, 130]))
        .write_to(&mut look, image::ImageFormat::Png)
        .unwrap();
    let look = LookImage::check(look.into_inner()).unwrap();
    let print = look_print(look.bytes());
    let now = SystemTime::now();
    db.save_look(&PersonaLook::imported(persona, look, now))
        .unwrap();
    // Its face is measured: where the face models are there, as on the
    // Windows CI, a job would find none in this plain picture, and the
    // framing check would hold the takes.
    let face = LookFaceMeasure {
        image: print.clone(),
        face_height: Some(0.3),
    };
    db.save_look_face(persona, &face).unwrap();
    for (index, take) in capture.takes.as_slice().iter().enumerate() {
        let position = index as u32;
        db.save_analysis(&TakeAnalysis {
            project: video,
            capture: capture.id,
            position,
            revision: take.revision,
            part: AnalysisPart::Face,
            device: Device::Gpu,
            model: "a model".into(),
            checks: TakeChecks {
                frames: 100,
                ..TakeChecks::default()
            },
            depth_range: None,
            finished_at: now,
            job: None,
        })
        .unwrap();
        let analyses = db.analyses(video).unwrap();
        let needed = needed_analyses(&analyses, capture.id, position, take).unwrap();
        let fingerprint =
            control_fingerprint(capture.id, position, take, capture.narration, &needed);
        let recording = folder.join(&capture.video_file);
        let control = format!("control-{index}.mov");
        std::fs::copy(&recording, folder.join(&control)).unwrap();
        db.save_control_video(&ControlVideo {
            project: video,
            capture: capture.id,
            position,
            fingerprint: fingerprint.clone(),
            file: control,
            bytes: 5,
            frames: 100,
            uncovered: 0,
            encoder: "mpeg4".into(),
            built_at: now,
            job: None,
            approved_at: None,
            replaced_approval: false,
        })
        .unwrap();
        db.approve_control_video(video, position, &fingerprint, now)
            .unwrap();
        db.save_take_prompt(&TakePrompt {
            project: video,
            capture: capture.id,
            position,
            control: fingerprint.clone(),
            model: model.clone(),
            text: "The narrator speaks to the camera, calm, in a small room.".into(),
            template: None,
            writer: "claude".into(),
            written_at: now,
            job: None,
            edited: false,
        })
        .unwrap();
        for step in made(position) {
            let file = format!("take-{}-{index}.mov", step.code());
            std::fs::copy(&recording, folder.join(&file)).unwrap();
            db.save_take_result(&TakeResult {
                project: video,
                capture: capture.id,
                position,
                step: *step,
                control: fingerprint.clone(),
                model: model.clone(),
                priced_model: "a model".into(),
                prompt: "p".into(),
                template: None,
                look: print.clone(),
                realistic: true,
                request: "r".into(),
                cost: None,
                file,
                duration: take.length(),
                made_at: now,
                job: None,
                accepted_at: (*step == TakeStep::Test).then_some(now),
                seed: None,
                deadline: None,
            })
            .unwrap();
        }
    }
}

#[gpui_kit::test]
fn the_test_leads_until_it_is_made_and_then_the_takes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), Some(&[0, 8, 16]), cx);
    let (video, files, model) = screen.update(cx, |screen, cx| {
        let video = screen.project.unwrap();
        let bardo = screen.bardo.read(cx);
        let model = bardo.take_models()[0].id.clone();
        (video, bardo.video_folder(video), model)
    });
    let db = Database::open(&folder.path().join("bardo.db")).unwrap();
    let stands = |cx: &mut VisualTestContext| screen.update(cx, |screen, _| screen.take_stands());

    prompted(&db, &files, video, &model, |_| &[]);
    reload(&screen, cx);
    assert_eq!(stands(cx), [TakeStand::ToTest; 3]);
    assert!(cx.debug_bounds("take-test").is_some());
    assert_eq!(kit::lead::on_screen(), (Some(kit::Lead::NextStep), 0));

    // Once the test is approved, each take has its own next step.
    prompted(&db, &files, video, &model, |take| match take {
        0 => &[TakeStep::Test, TakeStep::Final],
        _ => &[],
    });
    reload(&screen, cx);
    let after = [TakeStand::ToUse, TakeStand::ToFinish, TakeStand::ToFinish];
    assert_eq!(stands(cx), after);
    assert!(cx.debug_bounds("take-test").is_none());
    assert_eq!(kit::lead::on_screen(), (Some(kit::Lead::NextStep), 0));

    // What is done folds: the button that leads is near its take's text.
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
        cx.run_until_parked();
        let (stand, used) = (
            cx.debug_bounds("take-stand-0"),
            cx.debug_bounds("use-take-0"),
        );
        let (stand, used) = (stand.unwrap(), used.unwrap());
        let under = used.top() - stand.bottom();
        assert!(under < kit::fixed(200.), "{style:?}: {under:?}");
        assert!(used.bottom() < kit::fixed(780.), "{style:?}: {used:?}");
    }
    let folded = cx.debug_bounds("capture-take-0").unwrap().size.height;
    screen.update(cx, |screen, cx| {
        screen.capture.steps_open.push(0);
        cx.notify();
    });
    cx.run_until_parked();
    let open = cx.debug_bounds("capture-take-0").unwrap().size.height;
    assert!(open > folded * 2., "{folded:?} {open:?}");

    // From the media, the way to the edit.
    assert!(cx.debug_bounds("take-open-edit-0").is_none());
    screen.update_in(cx, |screen, window, cx| {
        screen.use_performed_take(0, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(stands(cx)[0], TakeStand::Used);
    assert!(cx.debug_bounds("take-open-edit-0").is_some());
}

#[gpui_kit::test]
fn one_video_of_the_stage_plays_at_a_time(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), Some(&[0, 8, 16]), cx);
    until("a picture", &screen, cx, with_picture);
    let playing = |cx: &mut VisualTestContext| {
        screen.update(cx, |screen, _| {
            let watching = screen.capture.watching.as_ref();
            let take = watching.is_some_and(|watching| watching.player.is_playing());
            (screen.stage_player.is_playing(), take)
        })
    };
    let (video, files, model) = screen.update(cx, |screen, cx| {
        let video = screen.project.unwrap();
        let bardo = screen.bardo.read(cx);
        let model = bardo.take_models()[0].id.clone();
        (video, bardo.video_folder(video), model)
    });
    let db = Database::open(&folder.path().join("bardo.db")).unwrap();
    prompted(&db, &files, video, &model, |_| {
        &[TakeStep::Test, TakeStep::Final]
    });
    reload(&screen, cx);

    act(&screen, PlayerAct::Toggle, cx);
    assert_eq!(playing(cx), (true, false));
    screen.update_in(cx, |screen, window, cx| {
        screen.toggle_take_result(0, TakeStep::Final, window, cx);
    });
    assert_eq!(playing(cx), (false, true));
    act(&screen, PlayerAct::Toggle, cx);
    assert_eq!(playing(cx), (true, false));
    // Going on with one that was paused, too.
    screen.update_in(cx, |screen, window, cx| {
        screen.toggle_take_result(0, TakeStep::Final, window, cx);
    });
    assert_eq!(playing(cx), (false, true));
    screen.update_in(cx, |screen, window, cx| {
        screen.toggle_control(1, window, cx);
    });
    assert_eq!(playing(cx), (false, true));
    act(&screen, PlayerAct::Toggle, cx);
    assert_eq!(playing(cx), (true, false));
}

/// The parts that fold once they are done show again while a tour is at
/// them.
#[gpui_kit::test]
fn a_tour_shows_the_part_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, screen, cx) = open_in_shell(folder.path(), Some(&[0, 8, 16]), cx);
    let (video, files, model) = screen.update(cx, |screen, cx| {
        let video = screen.project.unwrap();
        let bardo = screen.bardo.read(cx);
        let model = bardo.take_models()[0].id.clone();
        (video, bardo.video_folder(video), model)
    });
    let db = Database::open(&folder.path().join("bardo.db")).unwrap();
    prompted(&db, &files, video, &model, |_| &[]);
    reload(&screen, cx);
    let height = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("capture-take-0").unwrap().size.height
    };
    let folded = height(cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.guide_event(GuideEvent::Start(TourId::Capture), window, cx);
    });
    let mut lit = 0;
    for _ in 0..7 {
        let now = height(cx);
        let anchor = screen.update(cx, |screen, cx| screen.bardo.read(cx).lit_anchor());
        let part = matches!(
            anchor,
            Some(TourAnchor::Control(
                Control::CaptureAnalysis | Control::CaptureControl | Control::CapturePerformed
            ))
        );
        assert_eq!(now > folded * 2., part, "{anchor:?}: {folded:?} {now:?}");
        lit += usize::from(part);
        shell.update_in(cx, |shell, window, cx| {
            shell.guide_event(GuideEvent::Next, window, cx)
        });
    }
    assert_eq!(lit, 3);
    assert_eq!(height(cx), folded);
}

/// What tells about drafts and finals stands at the side of the button that
/// makes one, not alone on the line under it (#1047).
#[gpui_kit::test]
fn the_mark_of_a_draft_stands_beside_its_button(cx: &mut TestAppContext) {
    stands_beside(&[TakeStep::Test], TakeStand::ToDraft, cx);
}

/// As above, in the row of a draft already made, after *Play* and *Approve*.
#[gpui_kit::test]
fn the_mark_of_another_draft_stands_beside_its_button(cx: &mut TestAppContext) {
    stands_beside(
        &[TakeStep::Test, TakeStep::Draft],
        TakeStand::DraftToReview,
        cx,
    );
}

fn stands_beside(made: &'static [TakeStep], stand: TakeStand, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = open(folder.path(), Some(&[0, 8, 16]), cx);
    let (video, files, model) = screen.update(cx, |screen, cx| {
        let video = screen.project.unwrap();
        let bardo = screen.bardo.read(cx);
        let drafts = (bardo.take_models().iter())
            .find(|model| model.draft.is_some())
            .map(|model| model.id.clone());
        (video, bardo.video_folder(video), drafts.unwrap())
    });
    screen.update_in(cx, |screen, window, cx| {
        screen.set_take_model(0, Some(model.clone()), window, cx)
    });
    let db = Database::open(&folder.path().join("bardo.db")).unwrap();
    prompted(&db, &files, video, &model, |_| made);
    reload(&screen, cx);
    let stands = screen.update(cx, |screen, _| screen.take_stands());
    assert_eq!(stands[0], stand);

    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [1260., 640.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
            cx.run_until_parked();
            let found = ["marked-button", "paid-mark"].map(|name| cx.debug_bounds(name));
            let [Some(button), Some(mark)] = found else {
                panic!("{style:?} {width}: {found:?}");
            };
            assert!(
                mark.left() >= button.right()
                    && mark.left() - button.right() < kit::fixed(12.)
                    && (button.top()..button.bottom()).contains(&mark.center().y),
                "{style:?} {width}: {button:?} {mark:?}",
            );
        }
    }
}
