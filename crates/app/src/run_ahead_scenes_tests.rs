//! Runs ahead through the narration, the scenes and the clips (#507), over
//! in-memory fakes.

use super::tests::{halt, halted_at, of_run, order, priced, ready, state, to_the_end, wait_until};
use super::*;
use crate::clips::tests::channel_drafts;
use crate::scenes::tests::{
    GEMINI_KEY, Harness, SCRIPT, cast_answer, done, on_the_plan, plan_answer, project,
};
use crate::world::tests as world;

/// Through the clips, with nothing before the script.
fn everything() -> RunOrder {
    through(Stage::Clips)
}

fn through(last: Stage) -> RunOrder {
    order(RunAheadChoices {
        last,
        ..RunAheadChoices::default()
    })
}

fn to_finals() -> RunOrder {
    order(RunAheadChoices {
        finals: true,
        ..everything().choices
    })
}

/// The answers of the script and of a plan with a person in it.
fn answers(h: &Harness) {
    h.answer(SCRIPT.into());
    h.answer(cast_answer());
}

fn plan_of(app: &Bardo, video: &VideoProject) -> ScenePlan {
    app.scene_plans.scene_plan(video.id).unwrap().unwrap()
}

fn kinds(app: &Bardo) -> Vec<JobKind> {
    of_run(app).iter().map(Job::kind).collect()
}

fn unseen(app: &Bardo, video: &VideoProject, kind: UnseenKind) -> usize {
    app.unseen_list(video.id)
        .unwrap()
        .items
        .iter()
        .filter(|item| item.thing.kind == kind)
        .count()
}

/// The steps the video's latest run ahead took.
fn steps(app: &Bardo, video: &VideoProject) -> Vec<RunStepKind> {
    let run = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    app.runs_ahead
        .run_steps(run.id)
        .unwrap()
        .iter()
        .map(|step| step.kind)
        .collect()
}

#[test]
fn a_run_ahead_goes_from_the_script_to_the_clips() {
    let (h, app, video) = ready();
    answers(&h);
    let before = h.db.rows_by_table().unwrap();
    let ahead = app
        .run_ahead_estimate(video.id, &everything().choices, "")
        .unwrap();
    assert_eq!(ahead.halt, None);
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);

    // Each step through its stage's own job, and the clips accepted.
    assert_eq!(
        kinds(&app),
        [
            JobKind::ScriptGeneration,
            JobKind::Narration,
            JobKind::ScenePlan,
            JobKind::SceneImages,
            JobKind::SceneClips,
        ]
    );
    assert_eq!(
        steps(&app, &video),
        [
            RunStepKind::WriteScript,
            RunStepKind::RecordNarration,
            RunStepKind::PlanScenes,
            RunStepKind::DrawImages,
            RunStepKind::AnimateClips,
            RunStepKind::AcceptClips,
        ]
    );
    let plan = plan_of(&app, &video);
    let animated = plan.scenes().iter().filter(|s| s.clip().is_some()).count();
    assert!(animated > 0);
    assert!(plan.scenes().iter().all(|s| s.pending_clip().is_none()));

    // Everything it made is unseen, stage by stage, with its picture.
    let list = app.unseen_list(video.id).unwrap();
    let kinds: Vec<UnseenKind> = list.items.iter().map(|item| item.thing.kind).collect();
    let mut expected = vec![
        UnseenKind::Script,
        UnseenKind::Narration,
        UnseenKind::Plan,
        UnseenKind::Portrait,
        UnseenKind::Picture,
        UnseenKind::Picture,
        UnseenKind::Picture,
    ];
    expected.extend(vec![UnseenKind::Clip; animated]);
    assert_eq!(kinds, expected);
    assert_eq!(list.at(Stage::Scenes).count(), 5);
    for item in &list.items {
        let pictured = matches!(
            item.thing.kind,
            UnseenKind::Portrait | UnseenKind::Picture | UnseenKind::Clip
        );
        assert_eq!(item.picture.is_some(), pictured, "{item:?}");
        assert_eq!(item.cost.is_some(), !pictured, "{item:?}");
        assert!(!item.label.is_empty());
    }
    assert!(list.items[4].label.starts_with("Scene 1: "));

    // Its whole spend is in its share, and nothing but the video's own was
    // written.
    let view = app.run_ahead(video.id).unwrap().unwrap();
    assert_eq!(view.run_spent, view.spent);
    let after = h.db.rows_by_table().unwrap();
    let changed: Vec<&str> = after
        .iter()
        .filter(|(table, rows)| before.get(*table) != Some(rows))
        .map(|(table, _)| table.as_str())
        .filter(|table| !table.starts_with("job") && !table.starts_with("runner"))
        .collect();
    assert_eq!(
        changed,
        [
            "cost_record",
            "generation",
            "narration",
            "narration_word",
            "run_ahead",
            "run_ahead_last_choices",
            "run_ahead_step",
            "scene",
            "scene_cast",
            "scene_clip",
            "scene_plan",
            "script",
            "template_version",
            "unseen",
        ]
    );
}

#[test]
fn it_goes_on_from_a_script_of_your_own_which_is_never_unseen() {
    let (_h, app, video) = ready();
    app.save_script_text(video.id, SCRIPT).unwrap();
    app.start_run_ahead(video.id, &through(Stage::Narration))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(steps(&app, &video), [RunStepKind::RecordNarration]);
    assert_eq!(unseen(&app, &video, UnseenKind::Script), 0);
    assert_eq!(unseen(&app, &video, UnseenKind::Narration), 1);
    // Nor by an edit after it.
    app.save_script_text(video.id, "Another end.").unwrap();
    assert_eq!(unseen(&app, &video, UnseenKind::Script), 0);
}

#[test]
fn it_stops_at_the_stage_asked_for() {
    let (h, app, video) = ready();
    answers(&h);
    app.start_run_ahead(video.id, &through(Stage::Narration))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(kinds(&app), [JobKind::ScriptGeneration, JobKind::Narration]);

    // Another one takes it on from there, and is asked nothing of what
    // comes before the script.
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(
        form.last_stages,
        [Stage::Scenes, Stage::Clips, Stage::Render, Stage::Publish]
    );
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert!(h.clips.submissions().is_empty());
    assert_eq!(unseen(&app, &video, UnseenKind::Picture), 3);
}

#[test]
fn the_estimate_covers_each_stage_up_to_the_last_one() {
    let (h, app, video) = ready();
    let total = |last| {
        app.run_ahead_estimate(video.id, &through(last).choices, "")
            .unwrap()
            .estimate
            .total()
    };
    let costs = [Stage::Script, Stage::Narration, Stage::Scenes, Stage::Clips].map(total);
    assert!(costs.is_sorted_by(|a, b| a < b), "{costs:?}");
    // A cap the narration fits under stops it at the scenes, and says so
    // before.
    let cap = costs[1].to_string();
    let said = app
        .run_ahead_estimate(video.id, &everything().choices, &cap)
        .unwrap()
        .halt;
    assert_eq!(
        said,
        Some(RunHalt::at(HaltReason::SpendCap, RunStepKind::PlanScenes))
    );

    // Past the script, the whole of it is what the video's mode says is
    // left to pay.
    let narrated = h.narrated_project(&app);
    let left = app.production(narrated.id).unwrap();
    assert_eq!(
        app.run_ahead_estimate(narrated.id, &everything().choices, "")
            .unwrap()
            .estimate
            .total(),
        left.estimate(left.mode).unwrap().remaining
    );
}

#[test]
fn it_halts_at_the_cap_before_drawing() {
    let (h, app, _) = ready();
    let (video, _) = h.planned_project(&app);
    let order = RunOrder {
        cap: Some("0.01".into()),
        ..everything()
    };
    app.start_run_ahead(video.id, &order).unwrap();
    assert_eq!(
        state(&app, video.id),
        halted_at(HaltReason::SpendCap, RunStepKind::DrawImages)
    );
    assert!(h.images.prompts().is_empty());
}

/// A step a plan pays for adds nothing to a video past its cap (#978): the
/// run goes on to the first step that does.
#[test]
fn a_step_on_a_plan_does_not_halt_it_past_the_cap() {
    let (h, mut app, _) = ready();
    let video = h.narrated_project(&app);
    on_the_plan(&h, &mut app);
    h.answer(plan_answer());
    let order = RunOrder {
        cap: Some("0.0001".into()),
        ..everything()
    };
    let halted = RunHalt::at(HaltReason::SpendCap, RunStepKind::DrawImages);
    let said = app.run_ahead_estimate(video.id, &order.choices, "0.0001");
    assert_eq!(said.unwrap().halt, Some(halted.clone()));
    app.start_run_ahead(video.id, &order).unwrap();
    assert_eq!(halt(to_the_end(&app, video.id)), halted);
    assert_eq!(kinds(&app), [JobKind::ScenePlan]);
}

#[test]
fn a_scene_its_job_could_not_draw_halts_it_and_is_drawn_again_only_when_asked() {
    let (h, app, video) = ready();
    answers(&h);
    h.images.decline("drifting away");
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::DrawImages)
    );
    let asked = h.images.prompts().len();
    assert!(!app.advance_runs_ahead());
    assert_eq!(h.images.prompts().len(), asked);
    assert!(h.clips.submissions().is_empty());
    assert_eq!(unseen(&app, &video, UnseenKind::Picture), 2);

    h.images.accept_all();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.images.prompts().len(), asked + 1, "only what was missing");
}

#[test]
fn a_portrait_that_failed_halts_it() {
    let (h, app, video) = ready();
    answers(&h);
    h.images.decline("reference portrait");
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::DrawImages)
    );
}

#[test]
fn a_clip_its_provider_declined_halts_it_with_the_others_waiting() {
    let (h, app, video) = ready();
    answers(&h);
    channel_drafts(&app, &video, false);
    h.clips.fail("drifts left");
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::AnimateClips)
    );
    // Nothing is accepted by a run ahead that halted.
    let waiting = |app: &Bardo| {
        plan_of(app, &video)
            .scenes()
            .iter()
            .filter(|scene| scene.pending_clip().is_some())
            .count()
    };
    assert_eq!(waiting(&app), 2);
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 2);

    h.clips.succeed_all();
    let sent = h.clips.submissions().len();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(waiting(&app), 0);
    assert_eq!(h.clips.submissions().len(), sent + 1);
}

#[test]
fn clips_that_waited_before_it_started_are_left_to_the_user() {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, false);
    done(
        &app,
        app.generate_scene_clip(video.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );
    let step = StepKind::ReviewClips(1);
    let yours = RunHalt::new(HaltReason::Yours { step });
    let said = app
        .run_ahead_estimate(video.id, &everything().choices, "")
        .unwrap();
    assert_eq!(said.halt, Some(yours.clone()));
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(halt(state(&app, video.id)), yours);
    assert!(plan_of(&app, &video).scenes()[0].clip().is_none());
    assert_eq!(h.clips.submissions().len(), 1);

    // The user takes it, and it goes on with the others.
    app.accept_scene_clip(video.id, 0).unwrap();
    let theirs = plan_of(&app, &video).scenes()[0].clip().unwrap().clone();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(plan_of(&app, &video).scenes()[0].clip(), Some(&theirs));
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 2);
}

#[test]
fn a_clip_of_a_scene_with_one_in_use_never_takes_its_place() {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, false);
    for _ in 0..2 {
        let job = app
            .generate_scene_clip(video.id, 0, BudgetConsent::Ask)
            .unwrap();
        done(&app, job);
        if plan_of(&app, &video).scenes()[0].clip().is_none() {
            app.accept_scene_clip(video.id, 0).unwrap();
        }
    }
    let before = plan_of(&app, &video);
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert!(matches!(
        halt(to_the_end(&app, video.id)).reason,
        HaltReason::Yours {
            step: StepKind::ReviewClips(1)
        }
    ));
    assert_eq!(plan_of(&app, &video), before);
}

#[test]
fn what_the_user_accepts_or_edits_beside_it_is_seen() {
    let (h, app, video) = ready();
    answers(&h);
    channel_drafts(&app, &video, false);
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    to_the_end(&app, video.id);
    assert_eq!(unseen(&app, &video, UnseenKind::Plan), 1);
    // A changed plan was looked at; the pictures were not.
    app.edit_scene_prompt(video.id, 1, "The probe beside Saturn")
        .unwrap();
    assert_eq!(unseen(&app, &video, UnseenKind::Plan), 0);
    let pictures = unseen(&app, &video, UnseenKind::Picture);
    assert_eq!(pictures, 3);

    // Another picture the user asked for and took is theirs.
    let job = app
        .regenerate_scene_image(video.id, 0, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);
    app.accept_scene_image(video.id, 0).unwrap();
    assert_eq!(unseen(&app, &video, UnseenKind::Picture), pictures - 1);

    // Stopped with its clips on their way: they wait, unseen, and one the
    // user takes is seen.
    h.clips.hold(true);
    app.start_run_ahead(video.id, &everything()).unwrap();
    wait_until("a clip was sent", || !h.clips.submissions().is_empty());
    app.stop_run_ahead(video.id).unwrap();
    h.clips.hold(false);
    let job = of_run(&app).pop().unwrap();
    done(&app, job.id());
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 3);
    assert!(
        plan_of(&app, &video)
            .scenes()
            .iter()
            .all(|scene| scene.clip().is_none())
    );
    app.accept_scene_clip(video.id, 2).unwrap();
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 2);
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 2);
    assert_eq!(h.clips.submissions().len(), 3, "nothing made twice");
}

#[test]
fn drafts_stay_drafts_unless_it_carries_on_to_finals() {
    for finals in [false, true] {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        let app = h.start();
        priced(&app);
        let video = project(&app);
        channel_drafts(&app, &video, true);
        answers(&h);
        assert!(app.run_ahead_form(video.id).unwrap().drafts);
        let order = if finals { to_finals() } else { everything() };
        let said = |order: &RunOrder| {
            app.run_ahead_estimate(video.id, &order.choices, "")
                .unwrap()
                .estimate
                .total()
        };
        assert!(said(&to_finals()) > said(&everything()));
        app.start_run_ahead(video.id, &order).unwrap();
        assert_eq!(to_the_end(&app, video.id), RunState::Reached);

        let plan = plan_of(&app, &video);
        let clips = plan.scenes().iter().filter_map(Scene::clip);
        assert_eq!(clips.clone().count(), 3);
        assert!(clips.clone().all(|clip| clip.is_draft() != finals));
        assert_eq!(h.clips.finals().len(), if finals { 3 } else { 0 });
        // Every final in one job, held against the cap together.
        let jobs = kinds(&app);
        assert_eq!(
            jobs.iter().filter(|k| **k == JobKind::SceneClips).count(),
            if finals { 2 } else { 1 }
        );
        assert_eq!(unseen(&app, &video, UnseenKind::Clip), 3);
        // Remembered for the channel's next video.
        let next = app.run_ahead_form(project(&app).id).unwrap();
        assert!(!next.choices.finals, "another channel");
        assert_eq!(
            app.runs_ahead
                .last_run_choices(app.profile().id, video.channel)
                .unwrap()
                .unwrap()
                .finals,
            finals
        );
    }
}

#[test]
fn the_drafts_of_the_user_are_not_finished() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    priced(&app);
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, true);
    done(
        &app,
        app.generate_scene_clip(video.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );
    app.accept_scene_clip(video.id, 0).unwrap();
    app.start_run_ahead(video.id, &to_finals()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let plan = plan_of(&app, &video);
    let drafts: Vec<bool> = plan
        .scenes()
        .iter()
        .filter_map(Scene::clip)
        .map(SceneClip::is_draft)
        .collect();
    assert_eq!(drafts, [true, false, false]);
}

#[test]
fn a_draft_its_model_no_longer_finishes_halts_it_once() {
    let h = Harness::new();
    // The model finishes its own drafts, within a day.
    h.clips.offer_drafts(true);
    let app = h.start();
    priced(&app);
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, true);
    // The run ahead stops looking before its drafts are made, or it would
    // finish them at once.
    app.jobs.pause(true);
    app.start_run_ahead(video.id, &to_finals()).unwrap();
    app.jobs.pause(false);
    wait_until("its drafts are made", || {
        of_run(&app)
            .last()
            .is_some_and(|job| job.state() == JobState::Done)
    });
    // Two days pass before Bardo's window looks again.
    let mut plan = plan_of(&app, &video);
    for index in 0..plan.scenes().len() {
        let scene = plan.scene_mut(index, SystemTime::now()).unwrap();
        let mut clip = scene.reject_clip().unwrap();
        clip.generation.id = GenerationId::new();
        clip.generation.generated_at -= Duration::from_secs(2 * 86_400);
        scene.add_clip(clip);
        app.scene_plans.save_scene(&plan, index).unwrap();
    }
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(
            HaltReason::DraftsLost { drafts: 3 },
            RunStepKind::MakeFinals
        )
    );
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert!(h.clips.finals().is_empty());
}

#[test]
fn a_video_nobody_reads_halts_it_before_the_narration() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    let channel = app.channels().unwrap().pop().unwrap();
    app.update_channel(
        channel.id,
        bardo_domain::ChannelDraft {
            default_persona: None,
            ..bardo_domain::ChannelDraft::from(&channel.details)
        },
    )
    .unwrap();
    let yours = RunHalt::new(HaltReason::Yours {
        step: StepKind::RecordNarration,
    });
    let said = app
        .run_ahead_estimate(video.id, &everything().choices, "")
        .unwrap();
    assert_eq!(said.halt, Some(yours.clone()));
    app.start_run_ahead(video.id, &everything()).unwrap();
    let halted = halt(to_the_end(&app, video.id));
    assert_eq!(halted.reason, yours.reason);
    assert!(h.speech.requests().is_empty());
}

#[test]
fn pictures_drawn_again_beside_it_are_the_users_to_look_at() {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    let job = app
        .regenerate_scene_image(video.id, 1, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);
    let before = plan_of(&app, &video);
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(
        halt(state(&app, video.id)).reason,
        HaltReason::Yours {
            step: StepKind::ReviewImages(1)
        }
    );
    assert_eq!(plan_of(&app, &video), before);
}

#[test]
fn an_answered_plan_a_stopped_job_kept_is_used_and_unseen() {
    let (h, app, _) = ready();
    let video = h.narrated_project(&app);
    h.answer(plan_answer());
    // The answer arrives whole just as its job is stopped.
    *h.text.deaf.lock().unwrap() = true;
    h.text.hold();
    let job = app
        .plan_scenes(video.id, false, BudgetConsent::Ask)
        .unwrap();
    wait_until("the plan is asked", || h.text.requests().len() == 2);
    app.cancel_job(job).unwrap();
    h.text.let_go();
    wait_until("its answer is kept", || {
        app.jobs()
            .iter()
            .any(|one| one.id() == job && one.checkpoint().is_some())
            && !app.jobs.runs_here(job)
    });
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.text.requests().len(), 2, "asked once");
    assert_eq!(unseen(&app, &video, UnseenKind::Plan), 1);
}

#[test]
fn clips_it_takes_over_from_a_stopped_job_are_its_own() {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, false);
    h.clips.hold(true);
    let job = app
        .generate_missing_clips(video.id, BudgetConsent::Ask)
        .unwrap();
    wait_until("the clips are sent", || h.clips.submissions().len() == 3);
    wait_until("they are kept", || {
        app.jobs()
            .iter()
            .any(|one| one.id() == job && one.external_handle().is_some())
    });
    app.cancel_job(job).unwrap();
    wait_until("it stopped", || !app.jobs.runs_here(job));
    h.clips.hold(false);
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.clips.submissions().len(), 3, "none paid for twice");
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 3);
}

#[test]
fn bardo_closing_at_any_step_makes_nothing_twice() {
    let (h, app, video) = ready();
    answers(&h);
    channel_drafts(&app, &video, false);
    app.start_run_ahead(video.id, &everything()).unwrap();
    let mut app = app;
    for _ in 0..12 {
        // Each step in a Bardo of its own.
        let Some(job) = of_run(&app).pop() else { break };
        done(&app, job.id());
        drop(app);
        app = h.start();
        app.advance_runs_ahead();
        if state(&app, video.id) != RunState::Going {
            break;
        }
    }
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.text.requests().len(), 2);
    assert_eq!(h.images.prompts().len(), 4, "the chef and three scenes");
    assert_eq!(h.clips.submissions().len(), 3);
}

#[test]
fn a_version_has_unseen_what_it_copied_of_the_scenes() {
    let (h, app, video) = ready();
    answers(&h);
    channel_drafts(&app, &video, false);
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    // One scene's picture was looked at.
    let looked = app
        .unseen_list(video.id)
        .unwrap()
        .items
        .iter()
        .find(|item| item.thing.kind == UnseenKind::Picture)
        .unwrap()
        .thing;
    app.mark_seen(video.id, &[looked]).unwrap();

    let source = plan_of(&app, &video);
    let version = project(&app);
    let copy = crate::localization::copy_plan(
        &source,
        version.id,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        true,
        SystemTime::now(),
    );
    app.scene_plans.save_scene_plan(&copy).unwrap();
    for _ in 0..2 {
        carry_unseen_scenes(&*app.runs_ahead, &source, &copy).unwrap();
    }
    assert_eq!(unseen(&app, &version, UnseenKind::Plan), 1);
    assert_eq!(unseen(&app, &version, UnseenKind::Portrait), 1);
    assert_eq!(unseen(&app, &version, UnseenKind::Picture), 2);
    assert_eq!(unseen(&app, &version, UnseenKind::Clip), 3);
    // Each has a state of its own.
    let all: Vec<UnseenThing> = app
        .unseen_list(version.id)
        .unwrap()
        .items
        .iter()
        .map(|item| item.thing)
        .collect();
    app.mark_seen(version.id, &all).unwrap();
    assert_eq!(unseen(&app, &video, UnseenKind::Clip), 3);
}

#[test]
fn a_picture_the_world_would_keep_is_left_to_the_user() {
    let (h, app, _) = ready();
    let video = h.narrated_project(&app);
    let owner = world::owner(&app);
    let rosa = world::character(&app, owner, "Rosa", "White hair in a bun, green shawl");
    world::pick(&app, &video, &[(&rosa, "")]);
    world::plan(&h, &app, &video);
    let wanted = RunHalt::at(HaltReason::WorldPictures, RunStepKind::DrawImages);
    assert_eq!(
        app.run_ahead_estimate(video.id, &through(Stage::Scenes).choices, "")
            .unwrap()
            .halt,
        Some(wanted.clone())
    );
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    assert_eq!(halt(to_the_end(&app, video.id)), wanted);
    assert!(h.images.prompts().is_empty());
    assert!(world::kept_pictures(&app, rosa.id).is_empty());

    // The user draws once, and the World lends what it kept to the rest.
    done(
        &app,
        app.generate_scene_images(video.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let kept = world::kept_pictures(&app, rosa.id);
    assert_eq!(kept.len(), 1);
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(world::kept_pictures(&app, rosa.id), kept);
}

#[test]
fn it_works_with_the_keys_of_the_videos_project_whichever_is_open() {
    let (h, mut app, _) = ready();
    let (video, _) = h.planned_project(&app);
    let owner = app.open_project().unwrap().unwrap().id;
    app.save_project_key(owner, Provider::Gemini, GEMINI_KEY)
        .unwrap();
    app.remove_provider_key(Provider::Gemini).unwrap();
    let other = app
        .create_project(bardo_domain::ProjectDraft {
            name: "Another".into(),
            color: bardo_domain::ProjectColor::Teal,
        })
        .unwrap();
    app.switch_project(other.id).unwrap();
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(app.open_project().unwrap().unwrap().id, other.id);
}

#[test]
fn the_form_says_when_nobody_is_picked_and_stopping_at_narration_lets_the_user_pick() {
    let (h, app, video) = ready();
    // A world with nothing in it has nobody to pick.
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.who_appears_note(Stage::Render), None);

    let owner = world::owner(&app);
    let rosa = world::character(&app, owner, "Rosa", "White hair in a bun, green shawl");
    let form = app.run_ahead_form(video.id).unwrap();
    for last in [Stage::Scenes, Stage::Clips, Stage::Render, Stage::Publish] {
        assert_eq!(
            form.who_appears_note(last),
            Some(Text::RunAheadNobodyPicked)
        );
    }
    for last in [Stage::Dossier, Stage::Script, Stage::Narration] {
        assert_eq!(form.who_appears_note(last), None);
    }

    // The way it names: through Narration, pick, and on from there.
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &through(Stage::Narration))
        .unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(
        form.who_appears_note(Stage::Scenes),
        Some(Text::RunAheadNobodyPickedNow)
    );
    world::pick(&app, &video, &[(&rosa, "")]);
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.who_appears_note(Stage::Scenes), None);
    h.answer(world::rosa_answer());
    app.start_run_ahead(video.id, &through(Stage::Scenes))
        .unwrap();
    to_the_end(&app, video.id);
    assert_eq!(plan_of(&app, &video).cast()[0].name, "Rosa");
}

#[test]
fn a_video_with_a_plan_is_not_told_about_who_appears() {
    let (h, app, _) = ready();
    let video = h.narrated_project(&app);
    let owner = world::owner(&app);
    world::character(&app, owner, "Rosa", "White hair in a bun, green shawl");
    world::plan(&h, &app, &video);
    let form = app.run_ahead_form(video.id).unwrap();
    assert!(form.last_stages.contains(&Stage::Scenes));
    assert_eq!(form.who_appears_note(Stage::Render), None);
}
