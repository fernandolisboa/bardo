//! A clip paid for that a stopped job holds is fetched, not bought again
//! (#297).

use super::*;

const ASK: BudgetConsent = BudgetConsent::Ask;

/// Scene `index` sent, and its job cancelled with the clip still being
/// made: the provider goes on, and answers from now on.
fn sent_and_cancelled(h: &Harness, app: &Bardo, project: &VideoProject, index: usize) -> JobId {
    h.clips.hold(true);
    h.clips.polls.lock().unwrap().clear();
    let id = app.generate_scene_clip(project.id, index, ASK).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    app.cancel_job(id).unwrap();
    returned(app, id);
    h.clips.hold(false);
    h.clips.polls.lock().unwrap().clear();
    id
}

fn sent(h: &Harness) -> usize {
    h.clips.submissions().len()
}

fn paid(app: &Bardo, project: &VideoProject, index: usize) -> bool {
    app.scenes(project.id).unwrap().clips.scenes[index].paid
}

fn job(app: &Bardo, id: JobId) -> Job {
    app.jobs().into_iter().find(|job| job.id() == id).unwrap()
}

#[test]
fn a_clip_left_by_a_cancelled_job_is_fetched_by_animate_at_no_new_cost() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let stopped = sent_and_cancelled(&h, &app, &project, 0);
    assert!(paid(&app, &project, 0));
    assert!(!paid(&app, &project, 1));

    let asked = app
        .clips_paid_for(project.id, ClipsAsked::Scene(0))
        .unwrap();
    assert_eq!((asked.scenes.len(), &asked.paid[..]), (1, &[0][..]));
    assert_eq!(asked.rest, None, "nothing is left to pay for");
    assert!(asked.anew.total() > Money::default());
    assert_eq!(app.clips_paid_for(project.id, ClipsAsked::Scene(1)), None);

    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    assert_ne!(id, stopped);
    done(&app, id);
    assert_eq!(sent(&h), 1, "the scene was sent, and paid for, again");
    assert_eq!(sends(&h.clips), 1);
    assert_eq!(*h.clips.polls.lock().unwrap(), ["req-0"]);
    assert_eq!(clips_in_costs(&h, &project), 1);
    let plan = plan_of(&app, &project);
    let clip = plan.scenes()[0].pending_clip().unwrap();
    assert_eq!(clip.generation.job, Some(id));
    assert!(!paid(&app, &project, 0));

    // The stopped job let go of it: run again it neither asks nor sends.
    app.reject_scene_clip(project.id, 0).unwrap();
    h.clips.polls.lock().unwrap().clear();
    app.retry_job(stopped).unwrap();
    done(&app, stopped);
    assert_eq!(sent(&h), 1);
    assert!(h.clips.polls.lock().unwrap().is_empty());
    assert_eq!(clips_in_costs(&h, &project), 1);
    assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_none());
}

#[test]
fn a_clip_that_could_not_be_downloaded_is_fetched_by_animate() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    *h.clips.gone.lock().unwrap() = 1;
    let failed = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    let job = wait_done(&app, failed);
    assert_eq!(job.state(), JobState::Failed);
    let why = &job.failure().unwrap().detail;
    assert!(why.contains("or animate the scene again as it is"), "{why}");
    assert!(paid(&app, &project, 0));

    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes()[0].pending_clip().is_some());
    assert_eq!(plan.scenes()[0].clip_failure(), None);
}

#[test]
fn a_fetch_that_fails_again_leaves_the_clip_to_the_next_animate() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    *h.clips.gone.lock().unwrap() = 2;
    for _ in 0..2 {
        let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
    }
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

#[test]
fn a_new_clip_is_paid_for_when_the_user_asks_for_one() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let stopped = sent_and_cancelled(&h, &app, &project, 0);

    let id = app
        .animate_anew(project.id, ClipsAsked::Scene(0), ASK)
        .unwrap();
    done(&app, id);
    assert_eq!(sent(&h), 2);
    assert_eq!(clips_in_costs(&h, &project), 2);
    assert!(
        has_requests_out(job(&app, stopped).external_handle()),
        "the paid one is still there to fetch"
    );
    app.reject_scene_clip(project.id, 0).unwrap();
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 2);
}

/// Animates scene 0 after `change`, with a clip of it paid for before:
/// it is another clip, sent and paid for as such.
fn sent_anew_after(change: impl Fn(&Harness, &Bardo, &VideoProject)) {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    channel_uses(&app, &project, Some(model("fake/range")));
    sent_and_cancelled(&h, &app, &project, 0);
    assert!(paid(&app, &project, 0));
    change(&h, &app, &project);
    assert!(!paid(&app, &project, 0));
    assert_eq!(app.clips_paid_for(project.id, ClipsAsked::Scene(0)), None);
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 2);
    assert_eq!(clips_in_costs(&h, &project), 2);
}

#[test]
fn another_motion_prompt_is_another_clip() {
    sent_anew_after(|_, app, project| {
        app.edit_scene_motion_prompt(project.id, 0, "the camera pulls back fast")
            .unwrap();
    });
}

#[test]
fn another_model_is_another_clip() {
    sent_anew_after(|_, app, project| {
        app.set_scene_clip_model(project.id, 0, Some(model("fake/choices")))
            .unwrap();
    });
}

#[test]
fn another_image_is_another_clip() {
    sent_anew_after(|_, app, project| {
        done(app, app.regenerate_scene_image(project.id, 0, ASK).unwrap());
        app.accept_scene_image(project.id, 0).unwrap();
    });
}

#[test]
fn another_length_is_another_clip() {
    sent_anew_after(|h, app, project| {
        let seconds = plan_of(app, project).scenes()[0].duration().as_millis() as u64;
        scenes_last(h, app, project, &[seconds + 3_000]);
    });
}

#[test]
fn a_guide_approved_since_is_another_clip() {
    sent_anew_after(|h, app, project| guided(h, app, project, true, true));
}

#[test]
fn references_the_clip_was_not_sent_with_make_it_another_clip() {
    let limits = bardo_domain::ClipReferenceLimits {
        images: 3,
        with_frames: true,
    };
    let (h, app, project) = chef_drawn(Some(limits));
    sent_and_cancelled(&h, &app, &project, 0);
    assert!(paid(&app, &project, 0), "sent with the chef's portrait");
    // The model takes none any more: the clip would be asked for without.
    *h.clips.references.lock().unwrap() = Some(bardo_domain::ClipReferenceLimits {
        images: 1,
        ..limits
    });
    assert!(!paid(&app, &project, 0));
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 2);
}

/// A clip sent while a recurring object still went as a person, and ahead
/// of the product for it, is the clip the scene asks for now.
#[test]
fn a_clip_sent_with_an_object_as_a_person_is_still_paid_for() {
    let run: ClipRun = serde_json::from_value(serde_json::json!({
        "scene": 0, "submission": 1, "prompt": "a", "seconds": 5,
        "source_image": "i", "image_file": "i.png", "staged": null,
        "request": "req-1", "quote_micros": null,
        "references": [
            { "job": "person", "name": "the cup", "file": "cup.png", "staged": "a" },
            { "job": "product", "name": "the lamp", "file": "lamp.png", "staged": "b" },
        ],
    }))
    .unwrap();
    let now = |job, name: &str, file: &str| bardo_domain::DrawnReference {
        job,
        name: name.to_owned(),
        file: file.to_owned(),
    };
    let lamp = now(ClipReferenceJob::Product, "the lamp", "lamp.png");
    let cup = now(ClipReferenceJob::Object, "the cup", "cup.png");
    let same = crate::clips::paid::same_references;
    assert!(same(&run, &[lamp.clone(), cup]));
    // Another picture, or another job, is another clip.
    let redrawn = now(ClipReferenceJob::Object, "the cup", "cup-2.png");
    assert!(!same(&run, &[lamp.clone(), redrawn]));
    let place = now(ClipReferenceJob::Place, "the cup", "cup.png");
    assert!(!same(&run, &[lamp.clone(), place]));
    assert!(!same(&run, &[lamp]));
}

#[test]
fn a_draft_paid_for_is_fetched_as_a_draft_and_never_as_a_full_clip() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    channel_drafts(&app, &project, true);
    sent_and_cancelled(&h, &app, &project, 0);
    let ask = |asked| app.clips_paid_for(project.id, asked);
    assert!(ask(ClipsAsked::Scene(0)).is_some());
    assert_eq!(ask(ClipsAsked::SceneFull(0)), None);

    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 1);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes()[0].pending_clip().unwrap().is_draft());
}

#[test]
fn a_paid_request_its_provider_failed_costs_nothing_and_the_next_animate_sends_again() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let stopped = sent_and_cancelled(&h, &app, &project, 0);
    h.clips.fail("launch pad");
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    assert_eq!(wait_done(&app, id).state(), JobState::Failed);
    assert!(plan_of(&app, &project).scenes()[0].clip_failure().is_some());
    assert_eq!(clips_in_costs(&h, &project), 0, "taken back");

    // Nor does the job it came from count it again.
    h.clips.succeed_all();
    app.retry_job(stopped).unwrap();
    done(&app, stopped);
    assert_eq!(clips_in_costs(&h, &project), 0);

    assert!(!paid(&app, &project, 0));
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 2);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

#[test]
fn a_paid_request_its_provider_lost_keeps_its_cost() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    sent_and_cancelled(&h, &app, &project, 0);
    h.clips
        .forgot
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    assert_eq!(wait_done(&app, id).state(), JobState::Failed);
    assert_eq!(clips_in_costs(&h, &project), 1);
    assert_eq!(sent(&h), 1);
}

#[test]
fn animating_the_missing_clips_fetches_the_paid_ones_and_pays_for_the_rest() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = h.drawn_project(&app);
    app.set_project_production(project.id, Some(ProductionMode::ChannelModel))
        .unwrap();
    let left = || {
        let production = app.production(project.id).unwrap();
        production
            .estimate(ProductionMode::ChannelModel)
            .unwrap()
            .clips
    };
    let view = || app.scenes(project.id).unwrap().clips;
    let all = view().missing_estimate.unwrap().total();
    sent_and_cancelled(&h, &app, &project, 0);

    let now = view();
    assert_eq!((now.missing.len(), now.missing_paid), (3, 1));
    let rest = now.missing_estimate.unwrap().total();
    assert!(rest < all);
    assert_eq!(left(), plan.scenes().len() - 1);
    let asked = app.clips_paid_for(project.id, ClipsAsked::Missing).unwrap();
    assert_eq!(asked.paid, [0]);
    assert_eq!(asked.rest.as_ref().unwrap().total(), rest);
    assert_eq!(asked.anew.total(), all);
    assert_eq!(
        app.clips_paid_title(&asked),
        "Already paid for: scene 1 (1 of 3 clips)."
    );
    let (fetch, anew) = app.clips_paid_choices(&asked);
    assert_eq!(fetch, "Fetch 1, animate 2");
    assert_eq!(anew, "Make all 3 new, paying again for 1");

    done(
        &app,
        app.generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap(),
    );
    assert_eq!(sent(&h), 3);
    assert_eq!(clips_in_costs(&h, &project), 3);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
}

#[test]
fn with_every_missing_clip_paid_for_nothing_is_left_to_ask_about() {
    let h = Harness::new();
    let app = h.start();
    let (project, id) = all_sent(&h, &app, &["launch pad", "camera", "a"]);
    app.cancel_job(id).unwrap();
    returned(&app, id);
    h.clips.hold(false);
    let view = app.scenes(project.id).unwrap().clips;
    assert_eq!((view.missing.len(), view.missing_paid), (3, 3));
    assert_eq!(view.missing_estimate, None);

    // The budget is not asked about: nothing is spent.
    done(&app, app.generate_missing_clips(project.id, ASK).unwrap());
    assert_eq!(sent(&h), 3);
    assert_eq!(clips_in_costs(&h, &project), 3);
}

#[test]
fn one_scene_of_a_stopped_job_leaves_the_others_to_its_retry() {
    let h = Harness::new();
    let app = h.start();
    let (project, stopped) = all_sent(&h, &app, &["launch pad", "camera", "a"]);
    app.cancel_job(stopped).unwrap();
    returned(&app, stopped);
    h.clips.hold(false);
    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    h.clips.polls.lock().unwrap().clear();

    app.retry_job(stopped).unwrap();
    done(&app, stopped);
    let polls = h.clips.polls.lock().unwrap().clone();
    assert!(!polls.contains(&"req-1".to_owned()), "{polls:?}");
    assert_eq!(sent(&h), 3);
    assert_eq!(clips_in_costs(&h, &project), 3);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
}

#[test]
fn a_clip_whose_job_is_still_stopping_is_not_taken_from_it() {
    let h = Harness::new();
    let app = h.start();
    let (project, id) = all_sent(&h, &app, &[]);
    h.clips.pause_at(ClipCall::Cancel);
    app.cancel_job(id).unwrap();
    wait_for(&h.clips, FakeClips::paused);
    assert!(matches!(
        app.generate_scene_clip(project.id, 0, ASK),
        Err(SceneError::Busy)
    ));
    h.clips.resume();
    returned(&app, id);
    assert!(!paid(&app, &project, 0), "it was cancelled at the provider");
}

#[test]
fn a_fetch_picked_up_after_a_restart_still_sends_nothing() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    sent_and_cancelled(&h, &app, &project, 0);
    drop(app);
    let app = h.start();
    h.clips.hold(true);
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    drop(app);

    h.clips.hold(false);
    let app = h.start();
    done(&app, id);
    assert_eq!(sent(&h), 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

#[test]
fn a_follow_on_is_fetched_while_the_scene_before_ends_where_it_did() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, true);
    sent_and_cancelled(&h, &app, &project, 1);
    assert!(paid(&app, &project, 1));
    // Asked for with the scene before, it starts from that one's new clip.
    let asked = app.clips_paid_for(project.id, ClipsAsked::Missing);
    assert_eq!(asked, None);

    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    assert_eq!(sent(&h), 1);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes()[1].pending_clip().unwrap().follows.is_some());
    let frames = h.files.names(project.id);
    assert!(
        !frames.iter().any(|name| name.starts_with("follow-on-")),
        "{frames:?}"
    );

    // With another clip before it, it is another clip.
    app.reject_scene_clip(project.id, 1).unwrap();
    sent_and_cancelled(&h, &app, &project, 1);
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert!(!paid(&app, &project, 1));
}

#[test]
fn only_a_clip_animate_would_fetch_says_that_animate_fetches_it() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    *h.clips.gone.lock().unwrap() = 1;
    let id = app
        .animate_scene_with(project.id, 0, Some("a slow pan"), ASK)
        .unwrap();
    let job = wait_done(&app, id);
    let why = &job.failure().unwrap().detail;
    assert!(why.contains("retry to fetch it at no new cost"), "{why}");
    assert!(
        !paid(&app, &project, 0),
        "the scene asks for another motion"
    );
}

#[test]
fn a_clip_cancelled_while_it_is_being_sent_is_not_sent_again_beside_it() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    h.clips.hold(true);
    h.clips.pause_at(ClipCall::Submit);
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, FakeClips::paused);
    app.cancel_job(id).unwrap();
    // Nobody knows yet whether it is paid for, not even for a new one.
    assert!(matches!(
        app.generate_scene_clip(project.id, 0, ASK),
        Err(SceneError::Busy)
    ));
    assert!(matches!(
        app.animate_anew(project.id, ClipsAsked::Scene(0), ASK),
        Err(SceneError::Busy)
    ));
    h.clips.resume();
    returned(&app, id);
    h.clips.hold(false);

    assert!(paid(&app, &project, 0));
    done(&app, app.generate_scene_clip(project.id, 0, ASK).unwrap());
    assert_eq!(sent(&h), 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

#[test]
fn a_sheet_drawn_since_is_another_clip() {
    let limits = bardo_domain::ClipReferenceLimits {
        images: 3,
        with_frames: true,
    };
    let (h, app, project) = chef_drawn(Some(limits));
    sent_and_cancelled(&h, &app, &project, 0);
    assert!(paid(&app, &project, 0));
    done(&app, app.draw_cast_sheet(project.id, 0, ASK).unwrap());
    assert!(!paid(&app, &project, 0), "it was sent with the portrait");
}

#[test]
fn a_portrait_sent_for_a_sheet_that_would_not_read_is_the_same_clip() {
    let limits = bardo_domain::ClipReferenceLimits {
        images: 3,
        with_frames: true,
    };
    let (h, app, project) = chef_drawn(Some(limits));
    done(&app, app.draw_cast_sheet(project.id, 0, ASK).unwrap());
    let sheet = plan_of(&app, &project).cast()[0]
        .sheet()
        .unwrap()
        .file
        .clone();
    h.files.remove(project.id, &sheet).unwrap();
    sent_and_cancelled(&h, &app, &project, 0);
    assert!(paid(&app, &project, 0));
}

#[test]
fn a_follow_on_waits_for_the_scene_before_that_is_being_animated() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    sent_and_cancelled(&h, &app, &project, 1);
    assert!(paid(&app, &project, 1));

    h.clips.hold(true);
    let first = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    assert_eq!(app.clips_paid_for(project.id, ClipsAsked::Scene(1)), None);
    let second = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    h.clips.hold(false);
    done(&app, first);
    done(&app, second);
    assert_eq!(sent(&h), 3);
}

#[test]
fn only_a_mode_that_makes_the_clip_paid_for_leaves_it_out_of_its_estimate() {
    let mut h = Harness::new();
    h.more_clips.push(Arc::new(
        bardo_ai::KlingClips::with_transport(KlingApi::default()).with_sleeper(Arc::new(|_| {})),
    ));
    let app = h.start();
    let (project, plan) = h.drawn_project(&app);
    channel_uses(&app, &project, Some(model("fake/choices")));
    app.set_project_production(project.id, Some(ProductionMode::ChannelModel))
        .unwrap();
    app.set_scene_clip_model(project.id, 1, Some(model("fake/range")))
        .unwrap();
    sent_and_cancelled(&h, &app, &project, 0);
    let ahead = app
        .clips_paid_ahead(&project, &plan_of(&app, &project))
        .unwrap();
    assert_eq!(ahead[&0].model, model("fake/choices"));
    let left_in = |mode| {
        app.production(project.id)
            .unwrap()
            .estimate(mode)
            .unwrap()
            .clips
    };
    let left = || left_in(ProductionMode::ChannelModel);
    assert_eq!(left(), plan.scenes().len() - 1);
    // Kling would make it again.
    assert_eq!(left_in(ProductionMode::AllAnimated), plan.scenes().len());
    // Another model for the channel is another clip for the scene.
    channel_uses(&app, &project, Some(model("fake/range")));
    assert_eq!(left(), plan.scenes().len());
}

#[test]
fn a_fetch_the_user_agreed_to_sends_nothing_when_fewer_are_paid_for() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let stopped = sent_and_cancelled(&h, &app, &project, 0);
    let agreed = |paid| app.animate_with_paid(project.id, ClipsAsked::Scene(0), paid, ASK);
    app.edit_scene_motion_prompt(project.id, 0, "the camera pulls back fast")
        .unwrap();
    assert!(matches!(agreed(1), Err(SceneError::Busy)));
    assert_eq!(sent(&h), 1);
    assert!(has_requests_out(job(&app, stopped).external_handle()));
}

/// A job for `ask` stopped at the provider's door by a rejected key: it
/// sent nothing.
fn stopped_unsent(h: &Harness, app: &Bardo, ask: impl Fn() -> JobId) -> JobId {
    *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "invalid credentials",
    ));
    let id = ask();
    assert_eq!(wait_done(app, id).state(), JobState::Failed);
    returned(app, id);
    assert!(!has_requests_out(job(app, id).external_handle()));
    *h.clips.submit_failure.lock().unwrap() = None;
    h.clips.polls.lock().unwrap().clear();
    id
}

fn one_unsent(h: &Harness, app: &Bardo, project: &VideoProject) -> JobId {
    stopped_unsent(h, app, || {
        app.generate_scene_clip(project.id, 0, ASK).unwrap()
    })
}

#[test]
fn a_retry_fetches_the_clip_another_stopped_job_holds() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let older = one_unsent(&h, &app, &project);
    let before = sent(&h);
    let holder = sent_and_cancelled(&h, &app, &project, 0);
    assert!(
        app.clips_left(&job(&app, older)).is_none(),
        "nothing to pay"
    );

    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), before + 1, "the scene was paid for again");
    assert_eq!(clips_in_costs(&h, &project), 1);
    let plan = plan_of(&app, &project);
    let clip = plan.scenes()[0].pending_clip().unwrap();
    assert_eq!(clip.generation.job, Some(older));

    // Saved once: the job that held it neither asks nor sends.
    app.reject_scene_clip(project.id, 0).unwrap();
    h.clips.polls.lock().unwrap().clear();
    app.retry_job(holder).unwrap();
    done(&app, holder);
    assert_eq!(sent(&h), before + 1);
    assert!(h.clips.polls.lock().unwrap().is_empty());
    assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_none());
}

#[test]
fn a_retry_sends_a_scene_that_asks_for_another_clip_now() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let older = one_unsent(&h, &app, &project);
    let before = sent(&h);
    let holder = sent_and_cancelled(&h, &app, &project, 0);
    app.edit_scene_motion_prompt(project.id, 0, "the camera pulls back fast")
        .unwrap();
    assert!(app.clips_left(&job(&app, older)).is_some());

    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), before + 2);
    assert_eq!(clips_in_costs(&h, &project), 2);
    assert!(
        has_requests_out(job(&app, holder).external_handle()),
        "the paid one stays with its job"
    );
}

#[test]
fn a_retry_of_several_scenes_fetches_the_paid_one_and_pays_for_the_rest() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let older = stopped_unsent(&h, &app, || {
        app.generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap()
    });
    let before = sent(&h);
    let left = |id| app.clips_left(&job(&app, id)).unwrap().1.len();
    assert_eq!(left(older), 3);
    sent_and_cancelled(&h, &app, &project, 1);
    assert_eq!(left(older), 2);

    app.retry_job_with(older, BudgetConsent::Confirmed).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), before + 3);
    assert_eq!(clips_in_costs(&h, &project), 3);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
}

#[test]
fn a_retry_fetches_the_paid_clip_of_a_scene_whose_own_request_failed() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    h.clips.fail("launch pad");
    let older = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    assert_eq!(wait_done(&app, older).state(), JobState::Failed);
    h.clips.succeed_all();
    sent_and_cancelled(&h, &app, &project, 0);

    // It is lost at the provider in the end: the next retry sends a new
    // request, under a key neither of this job's two had.
    h.clips.fail("launch pad");
    app.retry_job(older).unwrap();
    assert_eq!(wait_done(&app, older).state(), JobState::Failed);
    assert_eq!(sent(&h), 2);
    h.clips.succeed_all();
    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), 3);
    assert_eq!(clips_in_costs(&h, &project), 1);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes()[0].pending_clip().is_some());
    assert_eq!(plan.scenes()[0].clip_failure(), None);
}

#[test]
fn a_request_taken_over_never_brings_back_a_number_the_job_sent_under() {
    let run = |submission: u32, request: Option<&str>| -> ClipRun {
        serde_json::from_value(serde_json::json!({
            "scene": 0, "submission": submission, "prompt": "a", "seconds": 5,
            "source_image": "i", "image_file": "i.png", "staged": null,
            "request": request, "quote_micros": null,
        }))
        .unwrap()
    };
    let mut state = ClipsState {
        scenes: vec![run(3, None)],
        ..ClipsState::default()
    };
    crate::clips::paid::go_on_with(&mut state, vec![run(1, Some("req-9"))]).unwrap();
    assert_eq!(state.scenes, [run(3, Some("req-9"))]);

    // One the job has on its way itself is never replaced.
    assert_eq!(
        crate::clips::paid::go_on_with(&mut state, vec![run(1, Some("req-10"))]),
        None
    );
}

#[test]
fn a_retry_of_a_new_clip_the_user_chose_to_pay_for_is_a_new_clip() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let holder = sent_and_cancelled(&h, &app, &project, 0);
    let anew = stopped_unsent(&h, &app, || {
        app.animate_anew(project.id, ClipsAsked::Scene(0), ASK)
            .unwrap()
    });
    let before = sent(&h);
    assert!(app.clips_left(&job(&app, anew)).is_some());

    app.retry_job(anew).unwrap();
    done(&app, anew);
    assert_eq!(sent(&h), before + 1);
    assert_eq!(clips_in_costs(&h, &project), 2);
    assert!(has_requests_out(job(&app, holder).external_handle()));
}

#[test]
fn a_retry_waits_for_a_cancelled_job_that_may_be_sending_its_scene() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let older = one_unsent(&h, &app, &project);
    let before = sent(&h);
    h.clips.hold(true);
    h.clips.pause_at(ClipCall::Submit);
    let holder = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, FakeClips::paused);
    app.cancel_job(holder).unwrap();
    assert!(matches!(
        app.retry_job(older),
        Err(crate::jobs::JobActionError::ScenesTaken)
    ));
    h.clips.resume();
    returned(&app, holder);
    h.clips.hold(false);

    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), before + 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

#[test]
fn a_retry_of_a_follow_on_beside_the_scene_before_it_is_another_clip() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let older = stopped_unsent(&h, &app, || {
        app.generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap()
    });
    let before = sent(&h);
    sent_and_cancelled(&h, &app, &project, 1);
    assert_eq!(app.clips_left(&job(&app, older)).unwrap().1.len(), 3);

    app.retry_job_with(older, BudgetConsent::Confirmed).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), before + 4);
}

#[test]
fn a_retry_fetches_a_follow_on_beside_a_newer_job_for_the_scene_before() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let older = stopped_unsent(&h, &app, || {
        app.generate_scene_clip(project.id, 1, ASK).unwrap()
    });
    let before = sent(&h);
    sent_and_cancelled(&h, &app, &project, 1);
    // The older job does not wait for this one: it would send the scene
    // from the very frame the paid clip starts from.
    h.clips.hold(true);
    let newer = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    assert!(app.clips_left(&job(&app, older)).is_none());
    app.retry_job(older).unwrap();
    h.clips.hold(false);
    done(&app, older);
    done(&app, newer);
    assert_eq!(sent(&h), before + 2);
    assert_eq!(clips_in_costs(&h, &project), 2);
}

#[test]
fn a_retry_of_a_new_clip_fetches_the_new_one_a_later_job_holds() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let first = sent_and_cancelled(&h, &app, &project, 0);
    let again = || {
        app.animate_anew(project.id, ClipsAsked::Scene(0), ASK)
            .unwrap()
    };
    let anew = stopped_unsent(&h, &app, again);
    let before = sent(&h);
    h.clips.hold(true);
    let later = again();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    app.cancel_job(later).unwrap();
    returned(&app, later);
    h.clips.hold(false);

    app.retry_job(anew).unwrap();
    done(&app, anew);
    assert_eq!(sent(&h), before + 1);
    assert_eq!(clips_in_costs(&h, &project), 2);
    assert!(has_requests_out(job(&app, first).external_handle()));
    assert!(!has_requests_out(job(&app, later).external_handle()));
}

#[test]
fn a_clip_fetched_by_a_retry_survives_a_restart() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let older = one_unsent(&h, &app, &project);
    let before = sent(&h);
    sent_and_cancelled(&h, &app, &project, 0);
    h.clips.hold(true);
    app.retry_job(older).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    drop(app);

    h.clips.hold(false);
    let app = h.start();
    done(&app, older);
    assert_eq!(sent(&h), before + 1);
    assert_eq!(clips_in_costs(&h, &project), 1);
}

/// Scene 0 being animated by a job started before those that wait for it.
fn animating_the_scene_before(h: &Harness, app: &Bardo, project: &VideoProject) -> JobId {
    h.clips.hold(true);
    h.clips.polls.lock().unwrap().clear();
    let id = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    id
}

/// Cancels job `before`, which the follow-on of job `waiting` waits for,
/// and gives why that one then failed, with nothing more sent.
fn cancelled_under(h: &Harness, app: &Bardo, before: JobId, waiting: JobId) -> String {
    let already = sent(h);
    assert!(job(app, waiting).state().is_active());
    app.cancel_job(before).unwrap();
    let ended = wait_done(app, waiting);
    returned(app, before);
    h.clips.hold(false);
    assert_eq!(sent(h), already, "the follow-on was paid for again");
    assert_eq!(ended.state(), JobState::Failed);
    ended.failure().unwrap().detail.clone()
}

#[test]
fn a_follow_on_paid_for_is_not_sent_when_the_job_it_waited_for_is_cancelled() {
    for by_retry in [false, true] {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, true);
        sent_and_cancelled(&h, &app, &project, 1);
        let before = animating_the_scene_before(&h, &app, &project);
        let waiting = app.generate_scene_clip(project.id, 1, ASK).unwrap();
        let why = cancelled_under(&h, &app, before, waiting);
        assert!(why.contains("already paid for"), "{why}");
        let plan = plan_of(&app, &project);
        assert_eq!(
            plan.scenes()[1].clip_failure(),
            Some(JobFailureKind::AlreadyPaid)
        );
        assert!(paid(&app, &project, 1));
        let already = sent(&h);
        let costs = clips_in_costs(&h, &project);

        let fetching = match by_retry {
            true => {
                assert!(app.clips_left(&job(&app, waiting)).is_none());
                app.retry_job(waiting).unwrap();
                waiting
            }
            false => app.generate_scene_clip(project.id, 1, ASK).unwrap(),
        };
        done(&app, fetching);
        assert_eq!(sent(&h), already);
        assert_eq!(clips_in_costs(&h, &project), costs);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[1].pending_clip().is_some());
        assert_eq!(plan.scenes()[1].clip_failure(), None);
    }
}

#[test]
fn a_retried_follow_on_paid_for_is_not_sent_when_the_job_it_waited_for_is_cancelled() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let before = stopped_unsent(&h, &app, || {
        app.generate_scene_clip(project.id, 0, ASK).unwrap()
    });
    let older = stopped_unsent(&h, &app, || {
        app.generate_scene_clip(project.id, 1, ASK).unwrap()
    });
    sent_and_cancelled(&h, &app, &project, 1);
    h.clips.hold(true);
    app.retry_job(before).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    app.retry_job(older).unwrap();
    cancelled_under(&h, &app, before, older);
    let already = sent(&h);

    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), already);
}

#[test]
fn a_follow_on_nobody_holds_is_sent_when_the_job_it_waited_for_is_cancelled() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let before = animating_the_scene_before(&h, &app, &project);
    let waiting = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    app.cancel_job(before).unwrap();
    returned(&app, before);
    h.clips.hold(false);
    done(&app, waiting);
    assert_eq!(sent(&h), 2);
    let plan = plan_of(&app, &project);
    assert!(plan.scenes()[1].pending_clip().is_some());
}

#[test]
fn a_new_follow_on_the_user_chose_to_pay_for_is_sent_whatever_was_paid_for() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let holder = sent_and_cancelled(&h, &app, &project, 1);
    done(
        &app,
        app.animate_anew(project.id, ClipsAsked::Scene(1), ASK)
            .unwrap(),
    );
    assert_eq!(sent(&h), 2);
    assert!(has_requests_out(job(&app, holder).external_handle()));
}

#[test]
fn a_new_follow_on_is_not_sent_beside_the_new_one_a_later_job_holds() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    let anew = || {
        app.animate_anew(project.id, ClipsAsked::Scene(1), ASK)
            .unwrap()
    };
    let before = stopped_unsent(&h, &app, || {
        app.generate_scene_clip(project.id, 0, ASK).unwrap()
    });
    let older = stopped_unsent(&h, &app, anew);
    h.clips.hold(true);
    let later = anew();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    app.cancel_job(later).unwrap();
    returned(&app, later);
    h.clips.polls.lock().unwrap().clear();
    app.retry_job(before).unwrap();
    wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
    app.retry_job(older).unwrap();
    cancelled_under(&h, &app, before, older);
    let already = sent(&h);

    app.retry_job(older).unwrap();
    done(&app, older);
    assert_eq!(sent(&h), already);
}

#[test]
fn a_follow_on_waits_for_a_cancelled_job_that_still_saves_the_clip_before() {
    let h = Harness::new();
    let app = h.start();
    let project = following_on(&h, &app, false);
    sent_and_cancelled(&h, &app, &project, 1);
    h.clips.pause_at(ClipCall::Status);
    let before = app.generate_scene_clip(project.id, 0, ASK).unwrap();
    wait_for(&h.clips, FakeClips::paused);
    let waiting = app.generate_scene_clip(project.id, 1, ASK).unwrap();
    app.cancel_job(before).unwrap();
    // Long enough for the follow-on to look again several times.
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(job(&app, waiting).state().is_active());
    h.clips.resume();
    returned(&app, before);
    done(&app, waiting);
    let plan = plan_of(&app, &project);
    let first = plan.scenes()[0]
        .pending_clip()
        .expect("saved on its way out");
    let follow_on = plan.scenes()[1].pending_clip().unwrap();
    assert_eq!(follow_on.follows.as_ref().unwrap().file(), first.file);
    assert_eq!(sent(&h), 3);
}

/// Whether a clip paid for with the second scene extending the first's clip
/// or not is still the one asked for once `change` is made (#494).
fn extension_paid_after(change: impl Fn(&Bardo, &VideoProject)) -> bool {
    let h = Harness::new();
    let app = h.start();
    let project = super::extend::extending(&h, &app);
    sent_and_cancelled(&h, &app, &project, 1);
    assert_eq!(h.clips.extensions().len(), 1);
    assert!(paid(&app, &project, 1));
    change(&app, &project);
    let same = paid(&app, &project, 1);
    done(&app, app.generate_scene_clip(project.id, 1, ASK).unwrap());
    assert_eq!(sent(&h), if same { 1 } else { 2 });
    same
}

#[test]
fn an_extension_paid_for_is_fetched() {
    assert!(extension_paid_after(|_, _| {}));
}

#[test]
fn a_follow_on_that_no_longer_extends_is_another_clip() {
    assert!(!extension_paid_after(|app, project| {
        app.set_scene_extends_before(project.id, 1, false).unwrap();
    }));
}

#[test]
fn a_follow_on_that_now_extends_is_another_clip() {
    let h = Harness::new();
    let app = h.start();
    let project = super::extend::extending(&h, &app);
    app.set_scene_extends_before(project.id, 1, false).unwrap();
    sent_and_cancelled(&h, &app, &project, 1);
    assert!(paid(&app, &project, 1));
    app.set_scene_extends_before(project.id, 1, true).unwrap();
    assert!(!paid(&app, &project, 1));
}

#[test]
fn an_extension_after_a_scene_back_on_its_still_is_another_clip() {
    assert!(!extension_paid_after(|app, project| {
        app.use_scene_still(project.id, 0).unwrap();
    }));
}
