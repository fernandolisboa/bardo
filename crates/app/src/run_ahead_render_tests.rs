//! Runs ahead through the render (#508), over in-memory fakes.

use std::sync::atomic::Ordering;

use bardo_domain::{
    MaxDuration, Network, NetworkAccount, NetworkAccountDraft, ProductionMode, ProjectFiles,
    Render, RenderHold, VideoCodec,
};
use bardo_media::ffmpeg::{Encoders, VideoEncoder};

use super::tests::{check, halt, halted_at, of_run, order, ready, state, to_the_end, wait_until};
use super::*;
use crate::render::tests::{account, render_all};
use crate::scenes::tests::{Harness, SCRIPT, cast_answer, done, wait_done};
use crate::{EditAction, render_job_files};

fn to_render() -> RunOrder {
    order(RunAheadChoices::default())
}

/// A drawn video whose next step is its render.
fn drawn() -> (Harness, Bardo, VideoProject) {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    app.set_project_production(video.id, Some(ProductionMode::Economy))
        .unwrap();
    (h, app, video)
}

fn on(app: &Bardo, video: &VideoProject, network: Network) -> NetworkAccount {
    account(app, video, network, NetworkAccountDraft::default())
}

/// An account whose files no encoder of this machine makes, once `h` has
/// none for HEVC.
fn hevc(app: &Bardo, video: &VideoProject, network: Network) -> NetworkAccount {
    account(
        app,
        video,
        network,
        NetworkAccountDraft {
            codec: Some(VideoCodec::Hevc),
            ..NetworkAccountDraft::default()
        },
    )
}

fn no_hevc(h: &Harness) {
    *h.media.encoders.lock().unwrap() = Some(Encoders {
        working: vec![VideoEncoder::OpenH264],
    });
}

fn renders(app: &Bardo, video: &VideoProject) -> Vec<Render> {
    app.renders(video.id).unwrap()
}

fn networks(app: &Bardo, video: &VideoProject) -> Vec<Network> {
    renders(app, video).iter().map(|one| one.network).collect()
}

fn run_of(app: &Bardo, video: &VideoProject) -> RunAhead {
    app.runs_ahead.latest_run(video.id).unwrap().unwrap()
}

fn held(by: RenderHold) -> RunState {
    halted_at(HaltReason::RenderHeld { by }, RunStepKind::Render)
}

/// Decides until the run ahead's render is at work.
fn until_rendering(app: &Bardo, video: &VideoProject) -> Job {
    wait_until("it renders", || {
        app.advance_runs_ahead();
        check(app);
        app.render_job(video.id)
            .is_some_and(|job| job.state() == JobState::Running)
    });
    app.render_job(video.id).unwrap()
}

#[test]
fn a_run_ahead_goes_from_the_script_to_the_render() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    h.answer(cast_answer());
    on(&app, &video, Network::YouTube);
    on(&app, &video, Network::Kick);
    let said = app
        .run_ahead_estimate(video.id, &to_render().choices, "")
        .unwrap();
    assert_eq!(said.halt, None);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);

    let kinds: Vec<JobKind> = of_run(&app).iter().map(Job::kind).collect();
    assert_eq!(
        kinds,
        [
            JobKind::ScriptGeneration,
            JobKind::Narration,
            JobKind::ScenePlan,
            JobKind::SceneImages,
            JobKind::SceneClips,
            JobKind::Render,
        ]
    );
    // The accounts' files and no other network's, each as the stage has it.
    assert_eq!(networks(&app, &video), [Network::YouTube, Network::Kick]);
    let review = app.render_review(video.id).unwrap();
    assert!(
        review
            .targets
            .iter()
            .filter(|target| !target.file_only)
            .all(|target| target.last_current)
    );

    // Both unseen, with a frame to know them by; rendering costs nothing.
    let list = app.unseen_list(video.id).unwrap();
    let files: Vec<_> = list.at(Stage::Render).collect();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].label, "File for YouTube");
    assert!(files.iter().all(|file| file.picture.is_some()));
    assert!(files.iter().all(|file| file.cost.is_none()));
    assert!(list.cut_unopened, "nobody opened the editor");
    assert_eq!(list.cut_warnings, [app.gate_text(&Gate::NoMusic)]);
    assert!(list.left_out.is_empty());
    app.open_editor(video.id).unwrap();
    assert!(!app.unseen_list(video.id).unwrap().cut_unopened);

    // One the user looked at, and one the user renders again.
    app.mark_seen(video.id, &[files[0].thing]).unwrap();
    assert_eq!(
        app.unseen_list(video.id).unwrap().at(Stage::Render).count(),
        1
    );
    let mut editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::ShowCaptions(false))
        .unwrap();
    render_all(&app, video.id);
    let list = app.unseen_list(video.id).unwrap();
    assert_eq!(list.at(Stage::Render).count(), 0);
    assert!(list.cut_warnings.is_empty());
}

#[test]
fn a_video_with_no_account_gets_every_networks_file() {
    let (_h, app, video) = drawn();
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(networks(&app, &video), Network::ALL);
}

#[test]
fn a_target_a_gate_blocks_is_left_out_and_said() {
    let (h, app, video) = drawn();
    no_hevc(&h);
    on(&app, &video, Network::YouTube);
    hevc(&app, &video, Network::TikTok);
    account(
        &app,
        &video,
        Network::X,
        NetworkAccountDraft {
            max_duration: "1".into(),
            ..NetworkAccountDraft::default()
        },
    );
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(networks(&app, &video), [Network::YouTube]);
    assert_eq!(h.media.renders().len(), 1);
    let left: Vec<(Network, Gate)> = run_of(&app, &video)
        .left_out
        .iter()
        .map(|left| (left.network, left.gate))
        .collect();
    let too_long = Gate::TooLong {
        limit: MaxDuration::from_seconds(1).unwrap(),
    };
    assert_eq!(left.len(), 2);
    assert!(left.contains(&(Network::TikTok, Gate::NoEncoder(VideoCodec::Hevc))));
    assert!(left.contains(&(Network::X, too_long)));
    // The strip names them; the list says why, one by one.
    let said = app.run_left_out(&run_of(&app, &video)).unwrap();
    assert!(said.contains("TikTok") && said.contains('X'), "{said}");
    let left = app.unseen_list(video.id).unwrap().left_out;
    assert_eq!(left.len(), 2);
    assert!(left.iter().any(|line| line.contains("TikTok")), "{left:?}");

    // The encoder is there by now: once the user renders it, it is not
    // named any more.
    *h.media.encoders.lock().unwrap() = None;
    render_all(&app, video.id);
    let left = app.unseen_list(video.id).unwrap().left_out;
    assert_eq!(left.len(), 1);
    assert!(!left[0].contains("TikTok"));
}

#[test]
fn a_file_out_of_date_that_a_gate_blocks_does_not_keep_it_rendering() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    hevc(&app, &video, Network::TikTok);
    render_all(&app, video.id);
    let mut editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::ShowCaptions(false))
        .unwrap();
    no_hevc(&h);
    // Both are out of date, and only one can be made.
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.media.renders().len(), 3);
    assert_eq!(run_of(&app, &video).left_out.len(), 1);
    // The warning is the cut's, so it is said once, over the files.
    let list = app.unseen_list(video.id).unwrap();
    assert_eq!(
        list.cut_warnings,
        [Gate::CaptionsOff, Gate::NoMusic].map(|gate| app.gate_text(&gate)),
    );
    assert!(!list.cut_unopened);
    assert_eq!(list.at(Stage::Render).count(), 1);
}

#[test]
fn what_a_files_gates_warned_of_is_said_with_it() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    *h.media.mix.lock().unwrap() = Some(crate::editor::testing::loudness(-40.0, -30.0));
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let render = renders(&app, &video).remove(0);
    assert!(
        render
            .warnings
            .iter()
            .any(|gate| matches!(gate, Gate::LoudnessFar { .. })),
        "{:?}",
        render.warnings
    );
    let list = app.unseen_list(video.id).unwrap();
    let file = list.at(Stage::Render).next().unwrap();
    let (cut, of_the_file): (Vec<&Gate>, Vec<&Gate>) =
        (render.warnings.iter()).partition(|gate| gate.of_the_cut());
    assert_eq!(file.warnings.len(), of_the_file.len());
    assert_eq!(list.cut_warnings.len(), cut.len());
}

#[test]
fn every_target_blocked_halts_it_and_continue_looks_again() {
    let (h, app, video) = drawn();
    no_hevc(&h);
    hevc(&app, &video, Network::TikTok);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), held(RenderHold::EveryFile));
    assert!(app.render_job(video.id).is_none());
    assert_eq!(run_of(&app, &video).left_out.len(), 1);
    assert_eq!(app.run_left_out(&run_of(&app, &video)), None);

    *h.media.encoders.lock().unwrap() = None;
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(networks(&app, &video), [Network::TikTok]);
    assert!(run_of(&app, &video).left_out.is_empty());
}

#[test]
fn missing_media_in_the_cut_halts_it_before_it_renders() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    let plan = app.scene_plans.scene_plan(video.id).unwrap().unwrap();
    let file = plan.scenes()[1].image().unwrap().file.clone();
    h.files.remove(video.id, &file).unwrap();
    let wanted = held(RenderHold::MissingMedia { clips: 1 });
    // The form says so before anything starts.
    let said = app
        .run_ahead_estimate(video.id, &to_render().choices, "")
        .unwrap();
    assert_eq!(said.halt, Some(halt(wanted.clone())));
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), wanted);
    assert!(h.media.renders().is_empty());
    assert!(app.take_run_check().is_none(), "nothing to check either");
}

#[test]
fn a_failed_render_goes_on_only_after_continue_with_the_files_left() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    hevc(&app, &video, Network::TikTok);
    let broken = &h.media.broken_encoders;
    broken.lock().unwrap().push(VideoEncoder::Kvazaar);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    let failed = halted_at(HaltReason::JobFailed, RunStepKind::Render);
    assert_eq!(to_the_end(&app, video.id), failed);
    let job = app.render_job(video.id).unwrap();
    assert_eq!(render_job_files(&job), (1, 2));

    // Nothing by itself, however often it is looked at.
    broken.lock().unwrap().clear();
    for _ in 0..3 {
        assert!(!app.advance_runs_ahead());
        assert!(app.take_run_check().is_none());
    }
    assert_eq!(networks(&app, &video).len(), 1);

    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    // The same job, from the file it stopped at.
    assert_eq!(app.render_job(video.id).unwrap().id(), job.id());
    let made = h.media.renders().iter().filter(|call| call.made).count();
    assert_eq!(made, 2);
    assert_eq!(
        app.unseen_list(video.id).unwrap().at(Stage::Render).count(),
        2
    );
}

#[test]
fn a_render_that_fails_again_halts_it_again() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    let broken = &h.media.broken_encoders;
    broken.lock().unwrap().push(VideoEncoder::OpenH264);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    let failed = halted_at(HaltReason::JobFailed, RunStepKind::Render);
    for _ in 0..2 {
        assert_eq!(to_the_end(&app, video.id), failed);
        app.continue_run_ahead(video.id).unwrap();
    }
    assert_eq!(to_the_end(&app, video.id), failed);
    broken.lock().unwrap().clear();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(networks(&app, &video), [Network::YouTube]);
}

#[test]
fn a_cut_changed_since_its_render_stopped_is_rendered_anew() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    h.media.render_hold.store(true, Ordering::SeqCst);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    let job = until_rendering(&app, &video);
    app.cancel_job(job.id()).unwrap();
    wait_done(&app, job.id());
    let stopped = halted_at(HaltReason::Stopped, RunStepKind::Render);
    assert_eq!(to_the_end(&app, video.id), stopped);
    h.media.render_hold.store(false, Ordering::SeqCst);

    let mut editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::ShowCaptions(false))
        .unwrap();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_ne!(app.render_job(video.id).unwrap().id(), job.id());
    let review = app.render_review(video.id).unwrap();
    assert!(review.targets[0].last_current);
}

#[test]
fn the_users_own_stopped_render_is_not_taken_up() {
    let (h, app, video) = drawn();
    let youtube = on(&app, &video, Network::YouTube);
    h.media
        .broken_encoders
        .lock()
        .unwrap()
        .push(VideoEncoder::OpenH264);
    let review = crate::render::tests::checked(&app, video.id);
    let job = app.start_render(&review, &[youtube.id]).unwrap();
    wait_done(&app, job);
    h.media.broken_encoders.lock().unwrap().clear();
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let latest = app.render_job(video.id).unwrap();
    assert_ne!(latest.id(), job);
    assert!(latest.run_ahead().is_some());
}

#[test]
fn it_waits_for_the_check_of_its_cut_which_is_asked_once() {
    let (_h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    let asked = app.take_run_check().expect("its cut is to be checked");
    assert_eq!(asked.video, video.id);
    for _ in 0..3 {
        assert!(!app.advance_runs_ahead());
        assert!(app.take_run_check().is_none());
    }
    assert_eq!(
        app.run_ahead(video.id).unwrap().unwrap().now,
        Some(RunNow::Checking)
    );

    // The cut changes while it is checked: it is checked again.
    let found = asked.checks.run();
    let mut editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::ShowCaptions(false))
        .unwrap();
    // The editor makes the cut's proxies, and no check is asked for while a
    // job of the video is at work.
    for job in app.jobs() {
        wait_done(&app, job.id());
    }
    assert!(!app.run_checked(video.id, found));
    assert!(app.render_job(video.id).is_none());
    let again = app.take_run_check().expect("the new cut is to be checked");

    // Stopped meanwhile: what the check found starts nothing.
    app.stop_run_ahead(video.id).unwrap();
    assert!(!app.run_checked(video.id, again.checks.run()));
    assert!(app.render_job(video.id).is_none());
    assert_eq!(
        halt(state(&app, video.id)).reason,
        HaltReason::Stopped,
        "the user stopped it"
    );
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
}

#[test]
fn a_check_that_cannot_run_halts_it() {
    let (_h, app, video) = drawn();
    app.start_run_ahead(video.id, &to_render()).unwrap();
    let check = app.take_run_check().unwrap();
    assert!(app.run_checked(check.video, RunFound::Cut(Err(crate::RenderError::NoCut))));
    assert_eq!(
        state(&app, video.id),
        halted_at(HaltReason::NotStarted, RunStepKind::Render)
    );
}

#[test]
fn bardo_closing_beside_the_render_makes_no_file_twice() {
    let (h, app, video) = drawn();
    on(&app, &video, Network::YouTube);
    // Closed during the check: it is asked again.
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert!(app.take_run_check().is_some());
    drop(app);
    let app = h.start();
    app.advance_runs_ahead();
    check(&app);
    let job = of_run(&app).pop().unwrap();
    done(&app, job.id());
    drop(app);
    let app = h.start();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.media.renders().len(), 1);
}

#[test]
fn drafts_kept_on_the_way_are_what_it_renders() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    super::tests::priced(&app);
    let (video, _) = h.drawn_project(&app);
    crate::clips::tests::channel_drafts(&app, &video, true);
    on(&app, &video, Network::YouTube);
    app.start_run_ahead(video.id, &to_render()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert!(h.clips.finals().is_empty());
    assert_eq!(networks(&app, &video), [Network::YouTube]);
    assert!(app.unseen_list(video.id).unwrap().shows_drafts);
}

#[test]
fn a_highlight_runs_ahead_to_its_render() {
    let s = crate::highlight_videos::tests::in_a_channel();
    s.marked();
    let video = s.make();
    s.wait(video);
    let form = s.app.run_ahead_form(video).unwrap();
    assert_eq!(form.refusal, None);
    assert_eq!(form.last_stages, [Stage::Render, Stage::Publish]);
    assert!(!form.before_script && !form.drafts);
    let ahead = s
        .app
        .run_ahead_estimate(video, &to_render().choices, "")
        .unwrap();
    assert_eq!(ahead.estimate.total(), Money::ZERO);
    assert!(ahead.free);
    s.app.start_run_ahead(video, &to_render()).unwrap();
    assert_eq!(to_the_end(&s.app, video), RunState::Reached);
    assert!(!s.app.renders(video).unwrap().is_empty());
}
