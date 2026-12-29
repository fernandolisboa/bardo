//! Runs ahead through the post texts and the export (#509), over in-memory
//! fakes. Nothing here is posted.

use std::sync::Arc;

use bardo_domain::{
    ExportHold, Network, NetworkAccountDraft, ProductionMode, ReviewKind, VideoCodec,
    VideoMetadataDraft,
};
use bardo_media::ffmpeg::{Encoders, VideoEncoder};
use bardo_storage::MemoryExportFiles;

use super::tests::{
    check, halt, halted_at, neither, of_run, order, priced, ready, to_the_end, wait_until,
};
use super::*;
use crate::PostLack;
use crate::ad_angles::testing::TYPESAFE_KEY;
use crate::ad_scenes::ad_tests::{A_SCREEN_AND_A_PHOTO, answer, narrated_ad, plan_with};
use crate::export::tests::{
    Setup, add_account, for_every_network, generated, rendered, target, unrendered_with,
    youtube_and_tiktok,
};
use crate::render::tests::{account, render_all};
use crate::scenes::tests::{Harness, SCRIPT, cast_answer, done};

pub(super) fn to_publish() -> RunOrder {
    order(RunAheadChoices {
        last: Stage::Publish,
        ..neither()
    })
}

fn held(by: ExportHold) -> RunState {
    halted_at(HaltReason::ExportHeld { by }, RunStepKind::Export)
}

/// The networks exported as they are now.
fn exported(app: &Bardo, video: VideoProjectId) -> Vec<Network> {
    app.export_view(video)
        .unwrap()
        .targets
        .iter()
        .filter(|target| target.last_current)
        .map(|target| target.network)
        .collect()
}

fn of_kind(app: &Bardo, kind: JobKind) -> usize {
    app.jobs().iter().filter(|job| job.kind() == kind).count()
}

/// A video rendered for YouTube and TikTok, with a price for its texts.
fn to_write() -> Setup {
    let s = rendered();
    priced(&s.app);
    s
}

fn posts_unseen(app: &Bardo, video: VideoProjectId) -> Vec<String> {
    let list = app.unseen_list(video).unwrap();
    list.at(Stage::Publish)
        .map(|item| item.label.clone())
        .collect()
}

#[test]
fn a_run_ahead_ends_with_every_network_exported_and_nothing_posted() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    h.answer(cast_answer());
    h.answer(youtube_and_tiktok());
    for network in [Network::YouTube, Network::TikTok] {
        account(&app, &video, network, NetworkAccountDraft::default());
    }
    let said = app
        .run_ahead_estimate(video.id, &to_publish().choices, "")
        .unwrap();
    assert_eq!(said.halt, None);
    assert!(!said.free);
    let to_render = app.run_ahead_estimate(video.id, &neither(), "").unwrap();
    assert!(said.estimate.total() > to_render.estimate.total());

    app.start_run_ahead(video.id, &to_publish()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let kinds: Vec<JobKind> = of_run(&app).iter().map(Job::kind).collect();
    assert_eq!(
        kinds[kinds.len() - 3..],
        [JobKind::Render, JobKind::Metadata, JobKind::Export]
    );
    assert_eq!(
        exported(&app, video.id),
        [Network::YouTube, Network::TikTok]
    );
    assert!(app.publications.publications(video.id).unwrap().is_empty());
    assert!(matches!(
        app.next_of(video.id),
        Some(NextStep::Do(next)) if next.step == StepKind::Post
    ));
    assert!(!app.run_ahead_offered(video.id));

    // Each post is unseen on its own; an edit of the user's is a look.
    assert_eq!(
        posts_unseen(&app, video.id),
        [
            "Post text for YouTube: The probe nobody found",
            "Post text for TikTok: The probe nobody found."
        ]
    );
    let view = app.export_view(video.id).unwrap();
    let draft = target(&view, Network::TikTok)
        .metadata
        .as_ref()
        .unwrap()
        .draft();
    app.edit_metadata(video.id, Network::TikTok, draft.clone())
        .unwrap();
    assert_eq!(posts_unseen(&app, video.id).len(), 2, "nothing changed");
    app.edit_metadata(
        video.id,
        Network::TikTok,
        VideoMetadataDraft {
            description: "Mine now.".into(),
            ..draft
        },
    )
    .unwrap();
    assert_eq!(posts_unseen(&app, video.id).len(), 1);
}

#[test]
fn a_text_the_stage_does_not_show_is_not_listed() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    s.h.answer(youtube_and_tiktok());
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    let run = app.run_ahead(video).unwrap().unwrap().run;
    assert_eq!(
        app.run_reached_hint(&run),
        app.text(Text::RunAheadReachedPublishHint)
    );
    assert_eq!(posts_unseen(app, video).len(), 2);
    // It went past what the YouTube post lacks, and says so.
    let list = app.unseen_list(video).unwrap();
    assert_eq!(list.post_lacks, [PostLack::Thumbnail, PostLack::Chapters]);

    let gone = app
        .network_accounts(s.project.channel.unwrap())
        .unwrap()
        .into_iter()
        .find(|account| account.network == Network::TikTok)
        .unwrap();
    app.remove_network_account(gone.id).unwrap();
    assert_eq!(app.exports.video_metadata(video).unwrap().len(), 2);
    assert_eq!(
        posts_unseen(app, video),
        ["Post text for YouTube: The probe nobody found"]
    );
}

#[test]
fn the_check_of_the_texts_is_counted_not_waited_for_and_its_notes_listed() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    let without = app
        .run_ahead_estimate(video, &to_publish().choices, "")
        .unwrap();
    app.set_video_review(video, ReviewKind::PostTexts, Some(true))
        .unwrap();
    let with = app
        .run_ahead_estimate(video, &to_publish().choices, "")
        .unwrap();
    assert!(with.estimate.total() > without.estimate.total());

    s.h.answer(youtube_and_tiktok());
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    s.h.text.reviews.lock().unwrap().push(
        serde_json::json!({ "findings": [{
            "text": 1, "kind": "broken_promise", "weight": "serious",
            "what": "It was found.", "why": "Viewers feel cheated.", "mend": "Say so.",
        }] })
        .to_string(),
    );
    assert!(app.start_due_reviews());
    let review = app.export_view(video).unwrap().texts_review.unwrap();
    done(app, review.job.unwrap().id());
    assert_eq!(app.unseen_list(video).unwrap().post_findings, 1);
    let posts: Vec<_> = app
        .unseen_list(video)
        .unwrap()
        .at(Stage::Publish)
        .map(|item| item.thing)
        .collect();
    app.mark_seen(video, &posts).unwrap();
    assert_eq!(app.unseen_list(video).unwrap().post_findings, 0);
}

#[test]
fn an_ads_review_halts_it_and_no_item_is_acknowledged() {
    let h = Harness::new();
    let files: Arc<MemoryExportFiles> = Arc::default();
    let mut app = h.start_with_exports(Arc::clone(&files) as _);
    priced(&app);
    app.save_provider_key(Provider::TypeSafe, TYPESAFE_KEY)
        .unwrap();
    let (_, video, _) = narrated_ad(&h, &app, &A_SCREEN_AND_A_PHOTO);
    for network in [Network::YouTube, Network::TikTok] {
        add_account(&app, &video, network, NetworkAccountDraft::default());
    }
    plan_with(
        &h,
        &app,
        &video,
        answer([
            ("drawn", -1),
            ("product_shot", 1),
            ("drawn", -1),
            ("end_card", 0),
        ]),
    );
    done(
        &app,
        app.generate_scene_images(video.id, BudgetConsent::Ask)
            .unwrap(),
    );
    app.open_editor(video.id).unwrap();
    render_all(&app, video.id);
    h.answer(youtube_and_tiktok());
    h.text.check_with(&[(5, "It lasts 3 school years", 3)]);

    app.start_run_ahead(video.id, &to_publish()).unwrap();
    assert_eq!(to_the_end(&app, video.id), held(ExportHold::AdReview));
    // Its texts are written and checked, and nothing went out.
    assert_eq!(of_kind(&app, JobKind::Metadata), 1);
    assert_eq!(of_kind(&app, JobKind::Export), 0);
    let view = app.export_view(video.id).unwrap();
    let ad = view.ad.clone().unwrap();
    assert!(ad.posts.is_some() && !ad.items.is_empty());
    // However often it is taken on.
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), held(ExportHold::AdReview));
    for network in [Network::YouTube, Network::TikTok] {
        let review = app.exports.export_ad_review(video.id, network).unwrap();
        assert!(review.is_none());
        assert!(files.names(&view.package, network).is_empty());
    }

    // The user acknowledges and exports: nothing is left to do.
    let chosen = view.exportable();
    done(
        &app,
        app.start_ad_export(&view, &chosen, &ad.keys()).unwrap(),
    );
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
}

#[test]
fn a_text_over_its_networks_limit_halts_it_once_the_others_are_exported() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    let long = "far too long ".repeat(400);
    s.h.answer(youtube_and_tiktok().replace("The probe nobody found.", &long));
    app.start_run_ahead(video, &to_publish()).unwrap();
    let over = held(ExportHold::Texts {
        networks: vec![Network::TikTok],
    });
    assert_eq!(to_the_end(app, video), over);
    assert_eq!(exported(app, video), [Network::YouTube]);
    let said = app.run_halt_reason(&halt(over));
    assert!(said.contains("TikTok"), "{said}");

    app.edit_metadata(
        video,
        Network::TikTok,
        VideoMetadataDraft {
            description: "Short.".into(),
            ..VideoMetadataDraft::default()
        },
    )
    .unwrap();
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(exported(app, video), [Network::YouTube, Network::TikTok]);
    assert_eq!(of_kind(app, JobKind::Metadata), 1, "written once");
}

#[test]
fn a_network_the_answer_left_out_halts_it_and_no_text_is_written_over() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    s.h.answer(youtube_and_tiktok().replace("\"tiktok\"", "\"kick\""));
    app.start_run_ahead(video, &to_publish()).unwrap();
    let without = held(ExportHold::NoText {
        networks: vec![Network::TikTok],
    });
    assert_eq!(to_the_end(app, video), without);
    assert_eq!(exported(app, video), [Network::YouTube]);
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), without);
    assert_eq!(of_kind(app, JobKind::Metadata), 1);
}

#[test]
fn texts_the_video_has_are_exported_as_they_are() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    generated(&s);
    let ahead = app
        .run_ahead_estimate(video, &to_publish().choices, "")
        .unwrap();
    assert!(ahead.free);
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(exported(app, video), [Network::YouTube, Network::TikTok]);
    assert_eq!(of_kind(app, JobKind::Metadata), 1, "the user's own");
    assert!(posts_unseen(app, video).is_empty());
}

#[test]
fn a_stopped_export_goes_on_only_after_continue() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    generated(&s);
    s.hold_exports(true);
    app.start_run_ahead(video, &to_publish()).unwrap();
    wait_until("it exports", || {
        app.advance_runs_ahead();
        app.export_job(video)
            .is_some_and(|job| job.state() == JobState::Running)
    });
    // An export at work is no post on its way.
    assert_eq!(
        app.run_ahead_form(video).unwrap().refusal,
        Some(RunRefusal::Going)
    );
    let job = app.export_job(video).unwrap().id();
    app.cancel_job(job).unwrap();
    s.hold_exports(false);
    let stopped = halted_at(HaltReason::Stopped, RunStepKind::Export);
    assert_eq!(to_the_end(app, video), stopped);
    for _ in 0..3 {
        assert!(!app.advance_runs_ahead());
    }
    assert_eq!(of_kind(app, JobKind::Export), 1);
    wait_until("the copy ends", || {
        app.export_job(video).is_some_and(|job| !app.at_work(&job))
    });
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(exported(app, video), [Network::YouTube, Network::TikTok]);
}

#[test]
fn failed_texts_are_not_written_again_by_themselves() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    s.h.answer(r#"{"posts":[]}"#.into());
    app.start_run_ahead(video, &to_publish()).unwrap();
    let failed = halted_at(HaltReason::JobFailed, RunStepKind::WritePosts);
    assert_eq!(to_the_end(app, video), failed);
    for _ in 0..3 {
        assert!(!app.advance_runs_ahead());
    }
    assert_eq!(of_kind(app, JobKind::Metadata), 1);
    s.h.answer(youtube_and_tiktok());
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(of_kind(app, JobKind::Metadata), 2);
}

#[test]
fn the_cap_stops_it_before_the_texts() {
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    let capped = RunOrder {
        cap: Some("0.0001".into()),
        ..to_publish()
    };
    let over = halted_at(HaltReason::SpendCap, RunStepKind::WritePosts);
    let said = app
        .run_ahead_estimate(video, &capped.choices, "0.0001")
        .unwrap();
    assert_eq!(said.halt, Some(halt(over.clone())));
    app.start_run_ahead(video, &capped).unwrap();
    assert_eq!(to_the_end(app, video), over);
    assert_eq!(of_kind(app, JobKind::Metadata), 0);
}

#[test]
fn a_file_a_gate_blocks_leaves_the_others_exported() {
    let s = unrendered_with(&[]);
    let (app, video) = (&s.app, s.project.id);
    priced(app);
    app.set_project_production(video, Some(ProductionMode::Economy))
        .unwrap();
    account(
        app,
        &s.project,
        Network::Kick,
        NetworkAccountDraft {
            codec: Some(VideoCodec::Hevc),
            ..NetworkAccountDraft::default()
        },
    );
    // Kick has a file, out of date, and none can take its place.
    render_all(app, video);
    let mut editor = app.open_editor(video).unwrap();
    app.edit(&mut editor, crate::EditAction::ShowCaptions(false))
        .unwrap();
    *s.h.media.encoders.lock().unwrap() = Some(Encoders {
        working: vec![VideoEncoder::OpenH264],
    });
    s.h.answer(for_every_network());
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(exported(app, video), [Network::YouTube, Network::TikTok]);
    let run = app.runs_ahead.latest_run(video).unwrap().unwrap();
    assert_eq!(run.left_out.len(), 1);
    check(app);
}

#[test]
fn a_highlight_runs_ahead_to_its_export() {
    let s = crate::highlight_videos::tests::in_a_channel();
    s.marked();
    let video = s.make();
    s.wait(video);
    priced(&s.app);
    s.h.answer(for_every_network());
    let ahead = s
        .app
        .run_ahead_estimate(video, &to_publish().choices, "")
        .unwrap();
    assert!(!ahead.free);
    assert!(ahead.estimate.total() > Money::ZERO);
    s.app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(&s.app, video), RunState::Reached);
    assert!(!exported(&s.app, video).is_empty());
    assert!(!posts_unseen(&s.app, video).is_empty());
    // Its form asks about its soundtrack, and it takes no chapters (#909).
    let list = s.app.unseen_list(video).unwrap();
    assert!(list.cut_warnings.is_empty(), "{:?}", list.cut_warnings);
    assert!(!list.post_lacks.contains(&PostLack::Chapters));
}

#[test]
fn a_file_that_is_gone_is_rendered_again_before_the_export() {
    use bardo_domain::ProjectFiles as _;
    let s = to_write();
    let (app, video) = (&s.app, s.project.id);
    generated(&s);
    let renders = of_kind(app, JobKind::Render);
    s.h.files.remove(video, "render-tiktok.mp4").unwrap();
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(of_kind(app, JobKind::Render), renders + 1);
    assert_eq!(exported(app, video), [Network::YouTube, Network::TikTok]);
}
