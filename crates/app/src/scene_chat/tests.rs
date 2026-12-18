use bardo_domain::{CostRepository, JobState};

use super::*;
use crate::scenes::tests::{Harness, done, plan_answer, wait_done};

const WHITE_CUP: &str = "Make the cup white";

/// Claude's answer proposing to edit the image: a white cup. A second
/// edit, a cream cup, is one way too many and is left out.
fn proposal_answer() -> String {
    serde_json::json!({
        "reply": "I'll make the cup on the console white and keep the rest.",
        "kind": "proposal",
        "options": [
            {
                "kind": "edit_image",
                "instruction": "Make the cup on the console white. Keep everything else the same.",
                "prompt": "A control room after the signal is lost, a white cup on the console",
            },
            {
                "kind": "edit_image",
                "instruction": "Make the cup on the console cream. Keep everything else the same.",
                "prompt": "A control room after the signal is lost, a cream cup on the console",
            },
        ],
        "recommended": 1,
    })
    .to_string()
}

fn question_answer() -> String {
    serde_json::json!({
        "reply": "Which cup: the one on the console or the one in his hand?",
        "kind": "question",
        "options": [],
        "recommended": 0,
    })
    .to_string()
}

/// Sends `text` about scene 2 (the lost signal), answered with `answer`,
/// and waits for the reply.
fn ask(h: &Harness, app: &Bardo, project: VideoProjectId, text: &str, answer: String) -> JobId {
    h.answer(answer);
    let job = app
        .send_scene_chat(project, 2, ChatTarget::Image, text, BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    job
}

fn last_reply(app: &Bardo, project: VideoProjectId) -> SceneChatMessage {
    app.scene_chat(project, 2)
        .unwrap()
        .lines
        .into_iter()
        .rev()
        .find(|line| !line.message.is_request())
        .unwrap()
        .message
}

fn applied(app: &Bardo, project: VideoProjectId) -> Option<AppliedState> {
    app.scene_chat(project, 2)
        .unwrap()
        .lines
        .into_iter()
        .rev()
        .find(|line| !line.message.is_request())
        .unwrap()
        .applied
}

#[test]
fn a_request_pays_only_for_claudes_reply_which_sees_the_scene_and_its_image() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = h.drawn_project(&app);
    let drawn = h.images.prompts().len();
    let asked = h.text.requests().len();

    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.availability, ChatAvailability::Open);
    assert!(view.lines.is_empty());

    let job = ask(&h, &app, project.id, WHITE_CUP, proposal_answer());

    // One Claude call, with the scene's image, and no picture drawn.
    let requests = h.text.requests();
    assert_eq!(requests.len(), asked + 1);
    let request = requests.last().unwrap();
    assert_eq!(request.images.len(), 1, "the scene's image");
    assert!(request.prompt.contains(WHITE_CUP));
    assert!(
        request
            .prompt
            .contains("A control room after the signal is lost")
    );
    assert!(request.prompt.contains("Scene 3 of 3"));
    assert!(matches!(request.format, TextFormat::Json { .. }));
    assert_eq!(h.images.prompts().len(), drawn, "nothing drawn yet");
    let paid =
        h.db.recent_costs(app.profile().id, CostPurpose::SceneChat, 10)
            .unwrap();
    assert_eq!(paid.len(), 1);
    assert_eq!(paid[0].job, Some(job));

    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.lines.len(), 2);
    assert!(view.lines[0].message.is_request());
    assert_eq!(view.lines[0].message.text, WHITE_CUP);
    let reply = &view.lines[1];
    let proposal = reply.message.proposal().unwrap();
    assert_eq!(proposal.options().len(), 1, "one option per way");
    assert!(proposal.options()[0].instruction.contains("white"));
    assert_eq!(proposal.recommended(), 0);
    assert_eq!(
        proposal.image(),
        plan.scenes()[2].image().unwrap().generation.id
    );
    assert!(reply.applies);
    assert_eq!(reply.applied, None);
    assert!(!view.is_answering());
    assert_eq!(view.failure(), None);
    // The other scenes keep their own chats.
    assert!(app.scene_chat(project.id, 1).unwrap().lines.is_empty());
}

#[test]
fn applying_an_option_edits_the_current_image_which_waits_for_review() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = h.drawn_project(&app);
    let current = plan.scenes()[2].image().unwrap().clone();
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);

    let job = app
        .apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);

    let request = h.images.requests.lock().unwrap().last().unwrap().clone();
    let bytes = h.files.read(project.id, &current.file).unwrap();
    assert_eq!(
        request.references.last().unwrap().bytes,
        bytes,
        "the current image goes last"
    );
    assert_eq!(request.references.len(), 1, "no other shots");
    assert!(
        request
            .prompt
            .contains("Make the cup on the console white.")
    );
    assert!(
        request
            .prompt
            .contains(&format!("Reference {}", request.references.len()))
    );
    let scene = app.scenes(project.id).unwrap().plan.unwrap().scenes()[2].clone();
    assert_eq!(scene.image(), Some(&current), "kept until reviewed");
    assert!(scene.pending().is_some());
    assert_eq!(applied(&app, project.id), Some(AppliedState::Review));
    assert!(
        !app.scene_chat(project.id, 2).unwrap().lines[1].applies,
        "an option applied waits for its review"
    );
}

#[test]
fn using_the_edited_image_makes_its_prompt_the_scenes() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );

    let plan = app.accept_scene_image(project.id, 2).unwrap();

    assert_eq!(
        plan.scenes()[2].prompt().as_str(),
        "A control room after the signal is lost, a white cup on the console"
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::Used));
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::Apply(ChatApplyError::AlreadyUsed))
    ));
}

#[test]
fn keeping_the_old_image_leaves_the_prompt_and_the_options_open() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = h.drawn_project(&app);
    let prompt = plan.scenes()[2].prompt().clone();
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );

    let plan = app.reject_scene_image(project.id, 2).unwrap();

    assert_eq!(plan.scenes()[2].prompt(), &prompt);
    assert_eq!(applied(&app, project.id), Some(AppliedState::Kept));
    assert!(app.scene_chat(project.id, 2).unwrap().lines[1].applies);
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::Review));
}

#[test]
fn an_option_proposed_for_an_older_image_no_longer_applies() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.regenerate_scene_image(project.id, 2, BudgetConsent::Ask)
            .unwrap(),
    );
    app.accept_scene_image(project.id, 2).unwrap();
    let drawn = h.images.prompts().len();

    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::Apply(ChatApplyError::OutOfDate))
    ));
    assert_eq!(h.images.prompts().len(), drawn);
}

#[test]
fn a_question_proposes_nothing_to_apply() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, "Change the cup", question_answer());
    let reply = last_reply(&app, project.id);

    assert!(reply.proposal().is_none());
    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::Apply(ChatApplyError::NotAProposal))
    ));

    // The next request sends the conversation so far.
    ask(
        &h,
        &app,
        project.id,
        "The one on the console",
        proposal_answer(),
    );
    let prompt = h.text.requests().last().unwrap().prompt.clone();
    assert!(prompt.contains("User: Change the cup"));
    assert!(prompt.contains("You: Which cup"));
}

#[test]
fn a_scene_without_an_image_takes_no_request() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.planned_project(&app);
    let asked = h.text.requests().len();

    assert_eq!(
        app.scene_chat(project.id, 2).unwrap().availability,
        ChatAvailability::NoImage
    );
    assert!(matches!(
        app.send_scene_chat(
            project.id,
            2,
            ChatTarget::Image,
            WHITE_CUP,
            BudgetConsent::Ask
        ),
        Err(SceneChatError::NoImage)
    ));
    assert_eq!(h.text.requests().len(), asked);
}

#[test]
fn an_empty_or_long_request_is_refused_before_anything_is_paid() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let asked = h.text.requests().len();

    let empty = app
        .send_scene_chat(project.id, 2, ChatTarget::Image, "   ", BudgetConsent::Ask)
        .unwrap_err();
    assert_eq!(empty.message(), Text::SceneChatEmpty);
    let long = "a".repeat(bardo_domain::MAX_CHAT_REQUEST_CHARS + 1);
    let long = app
        .send_scene_chat(project.id, 2, ChatTarget::Image, &long, BudgetConsent::Ask)
        .unwrap_err();
    assert_eq!(long.message(), Text::SceneChatTooLong);
    assert_eq!(h.text.requests().len(), asked);
    assert!(app.scene_chat(project.id, 2).unwrap().lines.is_empty());
}

#[test]
fn a_reply_on_its_way_holds_the_next_request_and_one_that_arrives_as_it_is_cancelled_is_shown() {
    use crate::testing::arriving;

    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let asked = h.text.requests().len();
    h.answer(proposal_answer());
    let id = arriving::cancelled(&app, &h.text, || {
        app.send_scene_chat(
            project.id,
            2,
            ChatTarget::Image,
            WHITE_CUP,
            BudgetConsent::Ask,
        )
        .unwrap()
    });

    assert!(matches!(
        app.send_scene_chat(
            project.id,
            2,
            ChatTarget::Image,
            "And the walls",
            BudgetConsent::Ask
        ),
        Err(SceneChatError::Busy)
    ));
    // Another scene's chat is free.
    assert!(app.scene_chat(project.id, 1).unwrap().job.is_none());
    arriving::retry_refused(&app, id);

    arriving::lands(&app, &h.text, id);
    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.lines.len(), 2, "the paid reply is shown");
    assert!(view.lines[1].message.proposal().is_some());

    // Run again, the job finds its reply: Claude is not asked twice.
    assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
    assert_eq!(h.text.requests().len(), asked + 1);
    assert_eq!(app.scene_chat(project.id, 2).unwrap().lines.len(), 2);
    let paid =
        h.db.recent_costs(app.profile().id, CostPurpose::SceneChat, 10)
            .unwrap();
    assert_eq!(paid.len(), 1);
}

#[test]
fn an_unusable_answer_fails_the_reply_and_a_retry_asks_again() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    h.answer("not json".to_owned());
    let job = app
        .send_scene_chat(
            project.id,
            2,
            ChatTarget::Image,
            WHITE_CUP,
            BudgetConsent::Ask,
        )
        .unwrap();
    let failed = wait_done(&app, job);
    assert_eq!(failed.state(), JobState::Failed);

    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.lines.len(), 1, "only the request");
    assert_eq!(
        view.failure().map(|failure| failure.kind),
        Some(JobFailureKind::UnexpectedAnswer)
    );

    let asked = h.text.requests().len();
    h.answer(proposal_answer());
    app.retry_job(job).unwrap();
    done(&app, job);
    assert_eq!(h.text.requests().len(), asked + 1);
    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.lines.len(), 2);
    assert_eq!(view.failure(), None);
}

#[test]
fn planning_the_scenes_again_takes_their_chats_away() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);

    h.answer(plan_answer());
    done(
        &app,
        app.plan_scenes(project.id, true, BudgetConsent::Ask)
            .unwrap(),
    );

    assert!(app.scene_chat(project.id, 2).unwrap().lines.is_empty());
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::MessageNotFound)
    ));
}

#[test]
fn the_reply_is_written_in_the_apps_language() {
    let h = Harness::new();
    let mut app = h.start();
    let (project, _) = h.drawn_project(&app);
    app.set_ui_language(bardo_domain::UiLanguage::PtBr).unwrap();
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let request = h.text.requests().last().unwrap().clone();
    let all = format!("{}\n{}", request.instructions, request.prompt);
    assert!(all.contains("Brazilian Portuguese"), "{all}");
}

#[test]
fn an_option_is_not_applied_over_a_new_image_waiting_for_review() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.regenerate_scene_image(project.id, 2, BudgetConsent::Ask)
            .unwrap(),
    );
    let drawn = h.images.prompts().len();

    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);
    let refused = app
        .apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
        .unwrap_err();
    assert!(matches!(refused, SceneChatError::Pending), "{refused:?}");
    assert_eq!(refused.message(), Text::SceneChatPending);
    assert_eq!(h.images.prompts().len(), drawn, "the waiting image stays");

    // Keeping the current image lets the option apply again.
    app.reject_scene_image(project.id, 2).unwrap();
    assert!(app.scene_chat(project.id, 2).unwrap().lines[1].applies);
}

#[test]
fn a_prompt_the_user_edited_after_the_proposal_is_kept_when_the_edit_is_used() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    ask(&h, &app, project.id, WHITE_CUP, proposal_answer());
    let reply = last_reply(&app, project.id);
    let mine = "A control room at night, my own words";
    app.edit_scene_prompt(project.id, 2, mine).unwrap();
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );

    let plan = app.accept_scene_image(project.id, 2).unwrap();

    assert_eq!(plan.scenes()[2].prompt().as_str(), mine);
    assert_eq!(applied(&app, project.id), Some(AppliedState::Used));
}

// The clip (#369).

const SLOWER: &str = "Slower camera";
const NEW_MOTION: &str = "A very slow push in on the console";

/// A drawn project whose scene 2 (the lost signal) has a clip in use,
/// clips priced at US$0.10 a second.
fn animated_project(h: &Harness, app: &Bardo) -> (VideoProject, ScenePlan) {
    let (project, _) = h.drawn_project(app);
    app.save_rate(
        Provider::Higgsfield,
        "fake/",
        bardo_domain::Meter::VideoSeconds,
        "0.10",
    )
    .unwrap();
    done(
        app,
        app.generate_scene_clip(project.id, 2, BudgetConsent::Ask)
            .unwrap(),
    );
    let plan = app.accept_scene_clip(project.id, 2).unwrap();
    (project, plan)
}

/// Claude's answer to a request about the clip: both ways, the new clip
/// recommended, and an image edit, which a clip request does not offer.
fn clip_answer() -> String {
    serde_json::json!({
        "reply": "I'll slow the camera down and keep the rest.",
        "kind": "proposal",
        "options": [
            {
                "kind": "edit_image",
                "instruction": "Make the cup white. Keep everything else the same.",
                "prompt": "A control room, a white cup",
                "motion": "",
            },
            {
                "kind": "new_clip",
                "instruction": "",
                "prompt": "",
                "motion": NEW_MOTION,
            },
            {
                "kind": "edit_image_then_clip",
                "instruction": "Make the cup on the console white. Keep everything else the same.",
                "prompt": "A control room after the signal is lost, a white cup on the console",
                "motion": "",
            },
        ],
        "recommended": 1,
    })
    .to_string()
}

fn ask_clip(h: &Harness, app: &Bardo, project: VideoProjectId, answer: String) -> JobId {
    h.answer(answer);
    let job = app
        .send_scene_chat(project, 2, ChatTarget::Clip, SLOWER, BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    job
}

/// What the costs of `job` add up to.
fn paid_by(h: &Harness, project: &VideoProject, jobs: &[JobId]) -> bardo_domain::Money {
    h.db.project_costs(project.id)
        .unwrap()
        .into_iter()
        .filter(|record| record.job.is_some_and(|job| jobs.contains(&job)))
        .map(|record| record.cost.amount())
        .fold(bardo_domain::Money::ZERO, |sum, amount| {
            sum.saturating_add(amount)
        })
}

#[test]
fn a_request_about_the_clip_shows_claude_its_frames_and_motion_and_pays_for_no_clip() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let clip = plan.scenes()[2].clip().unwrap().clone();
    let sent = h.clips.submissions().len();

    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.clip_availability, ChatAvailability::Open);
    assert!(view.takes(ChatTarget::Clip));
    let seconds = u64::from(clip.seconds);
    assert_eq!(
        view.clip_estimate.as_ref().unwrap().total(),
        bardo_domain::Money::from_cents(seconds * 10),
        "one clip of the scene's length at its model's rate"
    );
    assert_eq!(
        view.edit_then_clip_estimate.as_ref().unwrap().total(),
        view.edit_estimate
            .total()
            .saturating_add(view.clip_estimate.as_ref().unwrap().total())
    );

    ask_clip(&h, &app, project.id, clip_answer());

    let request = h.text.requests().last().unwrap().clone();
    assert_eq!(request.images.len(), 4, "the image and three clip frames");
    let frames = h.media.frames.lock().unwrap().clone();
    let at: Vec<Duration> = frames.iter().map(|(_, at, _)| *at).collect();
    let length = clip.recorded();
    assert_eq!(
        at,
        [
            Duration::ZERO,
            length / 2,
            length - Duration::from_millis(100)
        ],
        "first, middle and last"
    );
    assert!(frames[0].0.ends_with(&clip.file));
    assert!(
        request
            .prompt
            .contains(plan.scenes()[2].motion_prompt().as_str())
    );
    assert!(request.prompt.contains("`new_clip`"));
    assert!(request.prompt.contains("`edit_image_then_clip`"));
    assert!(!request.prompt.contains("`edit_image` ("));
    assert!(request.prompt.contains("is not a reference shot"));
    assert_eq!(h.clips.submissions().len(), sent, "no clip made yet");

    let reply = last_reply(&app, project.id);
    let proposal = reply.proposal().unwrap();
    let kinds: Vec<_> = proposal
        .options()
        .iter()
        .map(|option| option.kind)
        .collect();
    assert_eq!(
        kinds,
        [ChatOptionKind::NewClip, ChatOptionKind::EditImageThenClip],
        "an image edit is no way to change a clip"
    );
    assert_eq!(proposal.recommended(), 0, "the new clip, as Claude said");
    assert_eq!(proposal.clip(), Some(clip.generation.id));
    assert_eq!(
        proposal.from_motion(),
        Some(plan.scenes()[2].motion_prompt().as_str())
    );
    assert!(app.scene_chat(project.id, 2).unwrap().lines[1].applies);
}

#[test]
fn a_clip_whose_file_is_gone_is_asked_about_with_the_image_only() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let clip = plan.scenes()[2].clip().unwrap().clone();
    h.files.remove(project.id, &clip.file).unwrap();

    ask_clip(&h, &app, project.id, clip_answer());

    let request = h.text.requests().last().unwrap().clone();
    assert_eq!(request.images.len(), 1, "the scene's image only");
    assert!(h.media.frames.lock().unwrap().is_empty());
    assert!(last_reply(&app, project.id).proposal().is_some());
}

#[test]
fn a_scene_without_a_clip_takes_no_request_about_it() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.availability, ChatAvailability::Open);
    assert_eq!(view.clip_availability, ChatAvailability::NoClip);
    let asked = h.text.requests().len();
    assert!(matches!(
        app.send_scene_chat(project.id, 2, ChatTarget::Clip, SLOWER, BudgetConsent::Ask),
        Err(SceneChatError::NoClip)
    ));
    assert_eq!(h.text.requests().len(), asked);
}

#[test]
fn a_new_clip_animates_the_same_image_with_the_new_motion_at_the_price_shown() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let image = plan.scenes()[2].image().unwrap().clone();
    let motion = plan.scenes()[2].motion_prompt().clone();
    ask_clip(&h, &app, project.id, clip_answer());
    let reply = last_reply(&app, project.id);
    let price = app
        .scene_chat(project.id, 2)
        .unwrap()
        .clip_estimate
        .unwrap()
        .total();
    let drawn = h.images.prompts().len();

    let job = app
        .apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);

    let sent = h.clips.submissions().last().unwrap().clone();
    assert_eq!(sent.prompt, NEW_MOTION);
    assert_eq!(
        sent.first_frame.bytes,
        h.files.read(project.id, &image.file).unwrap()
    );
    assert_eq!(h.images.prompts().len(), drawn, "nothing drawn");
    assert_eq!(
        paid_by(&h, &project, &[job]),
        price,
        "the price shown is the price recorded"
    );
    let plan = app.scenes(project.id).unwrap().plan.unwrap();
    assert_eq!(
        plan.scenes()[2].motion_prompt(),
        &motion,
        "the motion prompt waits for the clip's review"
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::ClipReview));
    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);

    let plan = app.accept_scene_clip(project.id, 2).unwrap();
    assert_eq!(plan.scenes()[2].motion_prompt().as_str(), NEW_MOTION);
    assert_eq!(applied(&app, project.id), Some(AppliedState::Used));
}

#[test]
fn keeping_the_current_clip_leaves_the_motion_prompt_and_the_options_open() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let motion = plan.scenes()[2].motion_prompt().clone();
    ask_clip(&h, &app, project.id, clip_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );
    // While the new clip waits, no option applies.
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 1, BudgetConsent::Ask),
        Err(SceneChatError::PendingClip)
    ));

    let plan = app.reject_scene_clip(project.id, 2).unwrap();
    assert_eq!(plan.scenes()[2].motion_prompt(), &motion);
    assert_eq!(applied(&app, project.id), Some(AppliedState::Kept));
    assert!(app.scene_chat(project.id, 2).unwrap().lines[1].applies);
}

#[test]
fn the_two_step_option_never_animates_an_image_the_user_did_not_use() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    ask_clip(&h, &app, project.id, clip_answer());
    let reply = last_reply(&app, project.id);
    let sent = h.clips.submissions().len();

    let job = app
        .apply_scene_chat_option(project.id, reply.id, 1, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);
    let edit = h.images.prompts().last().unwrap().clone();
    assert!(edit.contains("Make the cup on the console white"));
    assert_eq!(applied(&app, project.id), Some(AppliedState::Review));
    assert_eq!(
        h.clips.submissions().len(),
        sent,
        "no clip before the image is used"
    );

    app.reject_scene_image(project.id, 2).unwrap();
    assert_eq!(applied(&app, project.id), Some(AppliedState::Kept));
    assert_eq!(
        h.clips.submissions().len(),
        sent,
        "the kept image ends the option"
    );
    assert!(
        app.jobs()
            .iter()
            .all(|job| job.kind() != JobKind::SceneClips || !job.state().is_active())
    );
}

#[test]
fn the_two_step_option_animates_the_used_image_at_the_clip_price_shown() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    ask_clip(&h, &app, project.id, clip_answer());
    let reply = last_reply(&app, project.id);
    let clip_price = app
        .scene_chat(project.id, 2)
        .unwrap()
        .clip_estimate
        .unwrap()
        .total();

    let image_job = app
        .apply_scene_chat_option(project.id, reply.id, 1, BudgetConsent::Ask)
        .unwrap();
    done(&app, image_job);
    let plan = app.accept_scene_image(project.id, 2).unwrap();
    let used = plan.scenes()[2].image().unwrap().clone();
    assert_eq!(
        plan.scenes()[2].prompt().as_str(),
        "A control room after the signal is lost, a white cup on the console"
    );

    // Its clip started by itself, from the image just used.
    let message = last_reply(&app, project.id);
    let clip_job = message.applied().unwrap().then.expect("the clip job");
    done(&app, clip_job);
    let sent = h.clips.submissions().last().unwrap().clone();
    assert_eq!(
        sent.first_frame.bytes,
        h.files.read(project.id, &used.file).unwrap()
    );
    assert_eq!(
        sent.prompt,
        plan.scenes()[2].motion_prompt().as_str(),
        "an empty motion keeps the scene's"
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::ClipReview));
    // The option's price is the edit's and the clip's (the first test);
    // the clip records what it showed. (The fake image model has no rate
    // here: an edit's own price is that of *Edit this image*, #368.)
    assert_eq!(paid_by(&h, &project, &[clip_job]), clip_price);

    app.accept_scene_clip(project.id, 2).unwrap();
    assert_eq!(applied(&app, project.id), Some(AppliedState::Used));
}

#[test]
fn a_clip_option_proposed_for_an_older_clip_no_longer_applies() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    ask_clip(&h, &app, project.id, clip_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.generate_scene_clip(project.id, 2, BudgetConsent::Ask)
            .unwrap(),
    );
    app.accept_scene_clip(project.id, 2).unwrap();

    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::Apply(ChatApplyError::OutOfDate))
    ));
}

#[test]
fn the_two_step_clip_does_not_start_at_a_higher_price_than_agreed() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    let mut answer: serde_json::Value = serde_json::from_str(&clip_answer()).unwrap();
    answer["options"][2]["motion"] = NEW_MOTION.into();
    ask_clip(&h, &app, project.id, answer.to_string());
    let reply = last_reply(&app, project.id);
    let image_job = app
        .apply_scene_chat_option(project.id, reply.id, 1, BudgetConsent::Ask)
        .unwrap();
    done(&app, image_job);
    let submitted = h.clips.submissions().len();

    // The clip's rate went up while the new image waited for review.
    app.save_rate(
        Provider::Higgsfield,
        "fake/",
        bardo_domain::Meter::VideoSeconds,
        "0.50",
    )
    .unwrap();
    let plan = app.accept_scene_image(project.id, 2).unwrap();

    assert_eq!(h.clips.submissions().len(), submitted, "no clip was sent");
    assert_eq!(applied(&app, project.id), Some(AppliedState::ImageOnly));
    // Animating again makes the clip that was asked for.
    assert_eq!(plan.scenes()[2].motion_prompt().as_str(), NEW_MOTION);
    let saved = h.db.scene_plan(project.id).unwrap().unwrap();
    assert_eq!(saved.scenes()[2].motion_prompt().as_str(), NEW_MOTION);
}

#[test]
fn an_option_without_the_text_it_sends_is_left_out_of_a_paid_reply() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    let mut answer: serde_json::Value = serde_json::from_str(&clip_answer()).unwrap();
    answer["options"][1]["motion"] = "".into();
    ask_clip(&h, &app, project.id, answer.to_string());

    let reply = last_reply(&app, project.id);
    let proposal = reply.proposal().expect("a proposal");
    let kinds: Vec<_> = proposal
        .options()
        .iter()
        .map(|option| option.kind)
        .collect();
    assert_eq!(kinds, [ChatOptionKind::EditImageThenClip]);
}

const WHITE_CUP_EDIT: &str = "Make the cup on the console white. Keep everything else the same.";

/// Claude's answer to a request about the clip that edits it, recommended,
/// or makes a new one.
fn clip_edit_answer() -> String {
    serde_json::json!({
        "reply": "I'll make the cup white in the clip and keep the rest.",
        "kind": "proposal",
        "options": [
            {
                "kind": "edit_clip",
                "instruction": WHITE_CUP_EDIT,
                "prompt": "",
                "motion": "",
            },
            {
                "kind": "new_clip",
                "instruction": "",
                "prompt": "",
                "motion": NEW_MOTION,
            },
        ],
        "recommended": 0,
    })
    .to_string()
}

/// The fake clip provider edits clips, and the clips it makes read as
/// `width` by `height`, `length` long.
fn clips_read_as(h: &Harness, width: u32, height: u32, length: Duration) {
    use bardo_media::ffmpeg::{MediaInfo, VideoStream};
    h.clips.edit_clips();
    h.media.probes.lock().unwrap().insert(
        String::from_utf8_lossy(crate::testing::CLIP).into_owned(),
        MediaInfo {
            duration: length,
            video: Some(VideoStream {
                codec: "h264".into(),
                width,
                height,
                frame_rate: (24, 1),
            }),
            audio: None,
        },
    );
}

fn kinds(reply: &SceneChatMessage) -> Vec<ChatOptionKind> {
    reply
        .proposal()
        .unwrap()
        .options()
        .iter()
        .map(|option| option.kind)
        .collect()
}

#[test]
fn editing_the_clip_is_offered_only_for_a_short_clip_of_a_video_shape() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let clip = plan.scenes()[2].clip().unwrap().clone();
    let estimate = |app: &Bardo| app.scene_chat(project.id, 2).unwrap().edit_clip_estimate;

    // No provider edits clips: Claude is not offered it, and an edit it
    // proposes anyway is left out.
    assert!(estimate(&app).is_none());
    ask_clip(&h, &app, project.id, clip_edit_answer());
    assert!(
        !h.text
            .requests()
            .last()
            .unwrap()
            .prompt
            .contains("`edit_clip`")
    );
    assert_eq!(
        kinds(&last_reply(&app, project.id)),
        [ChatOptionKind::NewClip]
    );

    clips_read_as(&h, 1000, 1000, clip.recorded());
    assert!(estimate(&app).is_none(), "a square clip");
    clips_read_as(&h, 1280, 720, Duration::from_secs(16));
    assert!(estimate(&app).is_none(), "longer than 15 seconds");
    h.media.probes.lock().unwrap().clear();
    assert!(estimate(&app).is_none(), "a clip that does not read");

    clips_read_as(&h, 1280, 720, clip.recorded());
    assert_eq!(
        estimate(&app).unwrap().total(),
        bardo_domain::Money::from_cents(u64::from(clip.seconds) * 10),
        "the clip's seconds at the rate of its model"
    );
    ask_clip(&h, &app, project.id, clip_edit_answer());
    let prompt = h.text.requests().last().unwrap().prompt.clone();
    assert!(prompt.contains("`edit_clip`"), "{prompt}");
    let reply = last_reply(&app, project.id);
    assert_eq!(
        kinds(&reply),
        [ChatOptionKind::EditClip, ChatOptionKind::NewClip]
    );
    assert_eq!(reply.proposal().unwrap().recommended(), 0);
}

#[test]
fn editing_the_clip_sends_it_with_claudes_change_at_the_price_shown_and_keeps_the_rest() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let scene = plan.scenes()[2].clone();
    let clip = scene.clip().unwrap().clone();
    clips_read_as(&h, 1280, 720, clip.recorded());
    ask_clip(&h, &app, project.id, clip_edit_answer());
    let reply = last_reply(&app, project.id);
    let price = app
        .scene_chat(project.id, 2)
        .unwrap()
        .edit_clip_estimate
        .unwrap()
        .total();
    let animated = h.clips.submissions().len();
    let drawn = h.images.prompts().len();

    let job = app
        .apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);

    let edits = h.clips.edits();
    assert_eq!(edits.len(), 1, "sent once");
    assert_eq!(edits[0].instruction, WHITE_CUP_EDIT);
    assert_eq!(edits[0].aspect, bardo_domain::AspectRatio::Landscape);
    assert_eq!(edits[0].seconds, clip.seconds);
    assert_eq!(
        edits[0].clip.bytes,
        h.files.read(project.id, &clip.file).unwrap()
    );
    assert_eq!(h.clips.submissions().len(), animated + 1, "the edit only");
    assert_eq!(h.images.prompts().len(), drawn, "nothing drawn");
    assert_eq!(
        paid_by(&h, &project, &[job]),
        price,
        "the price shown is the price recorded"
    );
    assert!(
        h.db.project_costs(project.id)
            .unwrap()
            .iter()
            .any(|record| record.job == Some(job) && record.purpose == CostPurpose::ClipEdit)
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::ClipReview));
    assert!(!app.scene_chat(project.id, 2).unwrap().lines[1].applies);

    let plan = app.accept_scene_clip(project.id, 2).unwrap();
    let after = &plan.scenes()[2];
    assert_ne!(after.clip().unwrap().generation.id, clip.generation.id);
    assert_eq!(after.motion_prompt(), scene.motion_prompt(), "motion kept");
    assert_eq!(after.prompt(), scene.prompt());
    assert_eq!(
        after.image().unwrap().generation.id,
        scene.image().unwrap().generation.id,
        "the image stays"
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::Used));
}

#[test]
fn keeping_the_current_clip_after_an_edit_leaves_the_scene_as_it_was() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let clip = plan.scenes()[2].clip().unwrap().clone();
    clips_read_as(&h, 1280, 720, clip.recorded());
    ask_clip(&h, &app, project.id, clip_edit_answer());
    let reply = last_reply(&app, project.id);
    done(
        &app,
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
            .unwrap(),
    );

    let plan = app.reject_scene_clip(project.id, 2).unwrap();
    assert_eq!(
        plan.scenes()[2].clip().unwrap().generation.id,
        clip.generation.id
    );
    assert_eq!(applied(&app, project.id), Some(AppliedState::Kept));
    assert!(app.scene_chat(project.id, 2).unwrap().lines[1].applies);
}

#[test]
fn an_edit_of_a_clip_that_no_longer_reads_as_editable_is_refused_before_it_is_paid() {
    let h = Harness::new();
    let app = h.start();
    let (project, plan) = animated_project(&h, &app);
    let clip = plan.scenes()[2].clip().unwrap().clone();
    clips_read_as(&h, 1280, 720, clip.recorded());
    ask_clip(&h, &app, project.id, clip_edit_answer());
    let reply = last_reply(&app, project.id);

    h.media.probes.lock().unwrap().clear();
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::ClipNotEditable)
    ));
    assert!(h.clips.edits().is_empty());
}

/// A valid motion guide of two shots, the second with `lens`.
fn two_shot_guide(lens: u32) -> String {
    serde_json::json!({
        "format": "bardo.motion-guide/1",
        "fps": 24,
        "shots": [
            {"name": "Wide", "frames": 48,
             "camera": [{"at": 0, "position": [0, 1.6, 6], "target": [0, 1, 0], "lens": 24}]},
            {"name": "Close", "frames": 48,
             "camera": [{"at": 0, "position": [0, 1.6, 2], "target": [0, 1, 0], "lens": lens}]},
        ],
    })
    .to_string()
}

/// Scene 2 of a drawn project with an approved motion guide and no clip.
fn guided_project(h: &Harness, app: &Bardo) -> VideoProject {
    let (project, _) = h.drawn_project(app);
    h.answer(two_shot_guide(50));
    h.answer(serde_json::json!({"fits": true, "note": "", "guide": ""}).to_string());
    let job = app
        .make_scene_guide(
            project.id,
            2,
            bardo_domain::GuideRendererId::Rust,
            BudgetConsent::Ask,
        )
        .unwrap();
    done(app, job);
    app.approve_scene_guide(project.id, 2).unwrap();
    project
}

fn guide_answer() -> String {
    serde_json::json!({
        "reply": "Vou usar uma lente mais longa no segundo plano.",
        "kind": "proposal",
        "options": [
            {
                "kind": "new_clip",
                "instruction": "",
                "prompt": "",
                "motion": NEW_MOTION,
            },
            {
                "kind": "change_guide",
                "instruction": "Use an 85 mm lens in the close shot.",
                "prompt": "ignored",
                "motion": "ignored",
            },
        ],
        "recommended": 1,
    })
    .to_string()
}

#[test]
fn the_chat_changes_a_guide_before_any_clip_and_the_change_waits_for_approval() {
    let h = Harness::new();
    *h.clips.video_references.lock().unwrap() = Some(bardo_domain::VideoReferenceLimits {
        shortest_ms: 0,
        longest_ms: 600_000,
    });
    let app = h.start();
    let project = guided_project(&h, &app);
    let first = app.scene_guide(project.id, 2).unwrap().guide.unwrap();
    let sent = h.clips.submissions().len();

    // No clip yet: the chat takes requests about the clip for its guide.
    let view = app.scene_chat(project.id, 2).unwrap();
    assert_eq!(view.clip_availability, ChatAvailability::Open);
    assert!(view.guide_estimate.is_some());
    ask_clip(&h, &app, project.id, guide_answer());

    let request = h.text.requests().last().unwrap().clone();
    assert!(request.prompt.contains("`change_guide`"));
    assert!(request.prompt.contains("no clip yet"));
    assert!(
        !request.prompt.contains("`new_clip` ("),
        "no clip to make anew"
    );
    assert!(request.prompt.contains("- Close (2.0-4.0 s)"));
    assert_eq!(request.images.len(), 2, "the image and the contact sheet");
    assert_eq!(request.images[1].format, ImageFormat::Png);

    let reply = last_reply(&app, project.id);
    let proposal = reply.proposal().unwrap();
    assert_eq!(proposal.options().len(), 1, "a new clip needs a clip");
    let change = &proposal.options()[0];
    assert_eq!(change.kind, ChatOptionKind::ChangeGuide);
    assert!(change.prompt.is_empty() && change.motion.is_empty());
    assert_eq!(proposal.guide(), Some(first.fingerprint().as_str()));

    h.answer(two_shot_guide(85));
    h.answer(serde_json::json!({"fits": true, "note": "", "guide": ""}).to_string());
    let job = app
        .apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);
    let asked = h.text.requests();
    assert!(
        asked[asked.len() - 2]
            .prompt
            .contains("<change>\nUse an 85 mm lens in the close shot.\n</change>")
    );
    let changed = app.scene_guide(project.id, 2).unwrap().guide.unwrap();
    assert!(!changed.approved);
    assert_ne!(changed.fingerprint(), first.fingerprint());
    assert_eq!(applied(&app, project.id), Some(AppliedState::GuideReview));
    assert!(
        !app.scene_chat(project.id, 2).unwrap().lines[1].applies,
        "proposed for the guide it replaced"
    );
    assert!(matches!(
        app.apply_scene_chat_option(project.id, reply.id, 0, BudgetConsent::Ask),
        Err(SceneChatError::Apply(ChatApplyError::OutOfDate))
    ));

    app.approve_scene_guide(project.id, 2).unwrap();
    assert_eq!(applied(&app, project.id), Some(AppliedState::GuideApproved));
    assert_eq!(h.clips.submissions().len(), sent, "no clip was paid for");
}

#[test]
fn a_reply_about_a_clip_without_a_guide_offers_no_guide_change() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = animated_project(&h, &app);
    assert!(
        app.scene_chat(project.id, 2)
            .unwrap()
            .guide_estimate
            .is_none()
    );
    ask_clip(&h, &app, project.id, guide_answer());
    let request = h.text.requests().last().unwrap().clone();
    assert!(!request.prompt.contains("`change_guide`"));
    let kinds: Vec<_> = last_reply(&app, project.id)
        .proposal()
        .unwrap()
        .options()
        .iter()
        .map(|option| option.kind)
        .collect();
    assert_eq!(kinds, [ChatOptionKind::NewClip]);
}
