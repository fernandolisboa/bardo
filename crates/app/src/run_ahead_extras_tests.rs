//! Runs ahead that compose the music and make the thumbnail (#865), over
//! in-memory fakes.

use bardo_domain::{
    ChannelDraft, Network, NetworkAccountDraft, ProviderFailure, ProviderFailureKind,
    ThumbnailBackground,
};

use super::publish_tests::to_publish;
use super::tests::{
    check, halt, halted_at, neither, of_run, order, priced, ready, state, to_the_end, wait_until,
};
use super::*;
use crate::export::tests::{Setup, rendered, youtube_and_tiktok};
use crate::render::tests::account;
use crate::scenes::tests::{Harness, SCRIPT, cast_answer, done};
use crate::thumbnails::tests::saved_thumbnail;
use crate::{BudgetConsent, ExtraLack, RunExtra, ThumbnailEdit};

const MUSIC: &str = "Slow ambient synth pads, 70 BPM, hopeful, no drums.";

const OFFERED: Option<RunExtra> = Some(RunExtra { lacks: None });

/// Both on, through Publish.
fn with_both() -> RunOrder {
    order(RunAheadChoices {
        last: Stage::Publish,
        ..RunAheadChoices::default()
    })
}

/// Only the thumbnail, through Publish.
fn with_thumbnail() -> RunOrder {
    order(RunAheadChoices {
        thumbnail: true,
        ..to_publish().choices
    })
}

/// Only the music, through the render.
fn with_music() -> RunOrder {
    order(RunAheadChoices {
        music: true,
        ..neither()
    })
}

fn thumbnail_answer() -> String {
    serde_json::json!({
        "text": "Nobody came back",
        "background_prompt": "A lone probe over a dark planet",
    })
    .to_string()
}

/// A long video with a YouTube account, whose next step is its script.
fn to_script() -> (Harness, Bardo, VideoProjectId) {
    let (h, app, video) = ready();
    account(
        &app,
        &video,
        Network::YouTube,
        NetworkAccountDraft::default(),
    );
    (h, app, video.id)
}

/// A drawn video with a YouTube account, whose next step is its render.
fn to_render() -> (Harness, Bardo, VideoProjectId) {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    account(
        &app,
        &video,
        Network::YouTube,
        NetworkAccountDraft::default(),
    );
    app.set_project_production(video.id, Some(bardo_domain::ProductionMode::Economy))
        .unwrap();
    (h, app, video.id)
}

/// A rendered video, whose next step is its post texts.
fn to_export() -> Setup {
    let s = rendered();
    priced(&s.app);
    s
}

fn kinds(app: &Bardo) -> Vec<JobKind> {
    of_run(app).iter().map(Job::kind).collect()
}

fn of_kind(app: &Bardo, kind: JobKind) -> usize {
    app.jobs().iter().filter(|job| job.kind() == kind).count()
}

fn channel_of(app: &Bardo, video: VideoProjectId) -> Option<bardo_domain::ChannelId> {
    app.themes.project(video).unwrap().unwrap().channel
}

fn has_music(app: &Bardo, video: VideoProjectId) -> bool {
    let timeline = app.editor_view(video).unwrap().timeline.unwrap();
    !timeline.music().is_empty()
}

fn unseen(app: &Bardo, video: VideoProjectId, kind: UnseenKind) -> Vec<UnseenItem> {
    let list = app.unseen_list(video).unwrap();
    list.items
        .into_iter()
        .filter(|item| item.thing.kind == kind)
        .collect()
}

fn without(app: &Bardo, video: VideoProjectId) -> Vec<Text> {
    app.run_ahead(video).unwrap().unwrap().without
}

fn refused(kind: ProviderFailureKind) -> Option<ProviderFailure> {
    Some(ProviderFailure::new(kind, "the request was refused"))
}

/// Writes a music prompt and composes a track, as the user does.
fn composed(h: &Harness, app: &Bardo, video: VideoProjectId) -> MediaAssetId {
    h.answer(MUSIC.into());
    done(
        app,
        app.generate_music_prompt(video, BudgetConsent::Ask)
            .unwrap(),
    );
    done(
        app,
        app.generate_music(video, Provider::ElevenLabs, BudgetConsent::Ask)
            .unwrap(),
    );
    app.music_tracks(video).unwrap().in_review.unwrap().asset.id
}

#[test]
fn a_long_video_ends_with_music_and_a_thumbnail_nobody_touched_each_paid_once() {
    let (h, app, video) = to_script();
    let form = app.run_ahead_form(video).unwrap();
    assert_eq!((form.music, form.thumbnail), (OFFERED, OFFERED));
    let choices = form.with_extras(with_both().choices);
    assert!(choices.music && choices.thumbnail);
    let priced = |choices: &RunAheadChoices| {
        let said = app.run_ahead_estimate(video, choices, "").unwrap();
        assert_eq!(said.halt, None);
        said.estimate.total()
    };
    let bare = priced(&to_publish().choices);
    let music = priced(&RunAheadChoices {
        thumbnail: false,
        ..choices
    });
    let thumbnail = priced(&RunAheadChoices {
        music: false,
        ..choices
    });
    assert!(music > bare && thumbnail > bare);
    assert!(priced(&choices) > music.max(thumbnail));

    for answer in [
        SCRIPT.to_owned(),
        cast_answer(),
        MUSIC.to_owned(),
        youtube_and_tiktok(),
        thumbnail_answer(),
    ] {
        h.answer(answer);
    }
    app.start_run_ahead(video, &with_both()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(
        kinds(&app),
        [
            JobKind::ScriptGeneration,
            JobKind::Narration,
            JobKind::ScenePlan,
            JobKind::SceneImages,
            JobKind::SceneClips,
            JobKind::MusicPrompt,
            JobKind::Music,
            JobKind::Render,
            JobKind::Metadata,
            JobKind::Thumbnail,
            JobKind::ThumbnailImage,
            JobKind::Export,
        ]
    );

    // In the cut that was rendered, and in the export.
    assert!(has_music(&app, video));
    assert_eq!(h.music.requests().len(), 1);
    assert_eq!(h.music.requests()[0].prompt, MUSIC);
    let thumbnail = app.thumbnail(video).unwrap();
    assert!(thumbnail.picture.is_some());
    assert_eq!(thumbnail.thumbnail.design.text, "Nobody came back");
    let export = app.export_view(video).unwrap();
    assert!(export.targets.iter().all(|target| target.last_current));
    assert!(without(&app, video).is_empty());

    // Listed for a look, each once, and the list no longer says they lack.
    let list = app.unseen_list(video).unwrap();
    assert!(!list.post_lacks.contains(&crate::PostLack::Thumbnail));
    assert!(!list.cut_warnings.contains(&app.gate_text(&Gate::NoMusic)));
    let track = unseen(&app, video, UnseenKind::Music);
    let picture = unseen(&app, video, UnseenKind::Thumbnail);
    assert_eq!((track.len(), picture.len()), (1, 1));
    assert!(track[0].cost.is_some());
    assert!(picture[0].picture.is_some());
    app.mark_seen(video, &[track[0].thing, picture[0].thing])
        .unwrap();
    assert!(unseen(&app, video, UnseenKind::Music).is_empty());
    assert!(unseen(&app, video, UnseenKind::Thumbnail).is_empty());
}

#[test]
fn with_both_off_it_makes_neither() {
    let (h, app, video) = to_script();
    for answer in [SCRIPT.to_owned(), cast_answer(), youtube_and_tiktok()] {
        h.answer(answer);
    }
    app.start_run_ahead(video, &to_publish()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    for kind in [
        JobKind::MusicPrompt,
        JobKind::Music,
        JobKind::Thumbnail,
        JobKind::ThumbnailImage,
    ] {
        assert_eq!(of_kind(&app, kind), 0, "{kind:?}");
    }
    assert!(!has_music(&app, video));
    assert!(app.thumbnail(video).unwrap().picture.is_none());
    // It was asked for neither, so it went without nothing.
    assert!(without(&app, video).is_empty());
}

#[test]
fn a_choice_is_asked_only_where_its_stage_is_reached() {
    let (_h, app, video) = to_script();
    let form = app.run_ahead_form(video).unwrap();
    assert_eq!(form.music_through(Stage::Clips), None);
    assert_eq!(form.music_through(Stage::Render), OFFERED);
    assert_eq!(form.thumbnail_through(Stage::Render), None);
    assert_eq!(form.thumbnail_through(Stage::Publish), OFFERED);
    let through = |last| {
        form.with_extras(RunAheadChoices {
            last,
            ..RunAheadChoices::default()
        })
    };
    assert!(!through(Stage::Clips).music && !through(Stage::Clips).thumbnail);
    assert!(through(Stage::Render).music && !through(Stage::Render).thumbnail);

    // A choice the form did not ask costs nothing either.
    let clips = RunAheadChoices {
        last: Stage::Clips,
        ..RunAheadChoices::default()
    };
    let total = |choices: &RunAheadChoices| {
        let said = app.run_ahead_estimate(video, choices, "").unwrap();
        said.estimate.total()
    };
    assert_eq!(
        total(&clips),
        total(&RunAheadChoices {
            last: Stage::Clips,
            ..neither()
        })
    );
}

#[test]
fn a_choice_is_remembered_for_the_channel_unless_the_form_did_not_ask_it() {
    let (h, app, video) = to_script();
    h.answer(SCRIPT.into());
    // Through Script it asks neither: both stay on for the next time.
    app.start_run_ahead(video, &super::tests::script_only())
        .unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    let choices = app.run_ahead_form(video).unwrap().choices;
    assert!(choices.music && choices.thumbnail);

    h.answer(cast_answer());
    app.start_run_ahead(video, &with_music_off_through_render())
        .unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    let kept = app
        .runs_ahead
        .last_run_choices(app.profile().id, channel_of(&app, video))
        .unwrap()
        .unwrap();
    assert!(!kept.music, "turned off by the user");
    assert!(kept.thumbnail, "not asked through Render");
}

fn with_music_off_through_render() -> RunOrder {
    order(RunAheadChoices {
        thumbnail: true,
        ..neither()
    })
}

#[test]
fn without_a_key_the_form_says_so_and_starts_with_the_choice_off() {
    let (_h, mut app, video) = to_script();
    app.remove_provider_key(Provider::Gemini).unwrap();
    let form = app.run_ahead_form(video).unwrap();
    let lack = ExtraLack::Key(Provider::Gemini);
    assert_eq!(form.thumbnail, Some(RunExtra { lacks: Some(lack) }));
    assert!(!form.choices.thumbnail && form.choices.music);
    assert!(app.extra_lack_text(lack).contains("Gemini"));
    // It cannot be ticked: the choice of a window left open is dropped.
    assert!(!form.with_extras(with_both().choices).thumbnail);

    app.remove_provider_key(Provider::ElevenLabs).unwrap();
    let form = app.run_ahead_form(video).unwrap();
    assert_eq!(
        form.music,
        Some(RunExtra {
            lacks: Some(ExtraLack::Key(Provider::ElevenLabs))
        })
    );
    assert!(!form.choices.music);
}

#[test]
fn a_key_that_may_not_compose_is_known_from_its_last_answer() {
    let (h, app, video) = to_render();
    h.answer(MUSIC.into());
    *h.music.failure.lock().unwrap() = refused(ProviderFailureKind::NotAllowed);
    app.start_run_ahead(video, &with_music()).unwrap();
    assert_eq!(
        to_the_end(&app, video),
        halted_at(HaltReason::JobFailed, RunStepKind::ComposeMusic)
    );
    let view = app.run_ahead(video).unwrap().unwrap();
    let RunState::Halted(halt) = &view.run.state else {
        panic!("it halted");
    };
    assert_eq!(
        app.run_halt_detail(halt, view.job.as_deref()),
        app.text(Text::RunAdviceMusicNotAllowed)
    );
    app.close_run_ahead(video).unwrap();
    let form = app.run_ahead_form(video).unwrap();
    let lack = ExtraLack::MusicNotAllowed;
    assert_eq!(form.music, Some(RunExtra { lacks: Some(lack) }));
    assert!(!form.choices.music);
    // The key may have been given the permission since: it can be ticked.
    assert!(form.with_extras(with_music().choices).music);
    *h.music.failure.lock().unwrap() = None;
    app.start_run_ahead(video, &with_music()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert!(has_music(&app, video));
}

#[test]
fn the_spend_cap_counts_them_and_continue_makes_them_after_all() {
    let (h, app, video) = to_render();
    let said = |choices: &RunAheadChoices, cap: &str| {
        app.run_ahead_estimate(video, choices, cap)
            .unwrap()
            .halt
            .map(|halt| halt.at)
    };
    let spent = app.project_spend(video).unwrap();
    let micros = spent.micros() + 1;
    let tight = format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000);
    assert_eq!(said(&neither(), &tight), None, "rendering is free");
    assert_eq!(
        said(&with_music().choices, &tight),
        Some(Some(RunStepKind::WriteMusicPrompt))
    );

    h.answer(MUSIC.into());
    app.set_spend_cap(video, &tight).unwrap();
    app.start_run_ahead(video, &with_music()).unwrap();
    let halted = halt(to_the_end(&app, video));
    assert!(matches!(halted.reason, HaltReason::SpendCap));
    assert!(h.music.requests().is_empty(), "nothing was paid");
    app.set_spend_cap(video, "20").unwrap();
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(h.music.requests().len(), 1);
    assert_eq!(of_kind(&app, JobKind::MusicPrompt), 1);
}

#[test]
fn a_failed_track_halts_it_and_continue_goes_on_without_and_says_so() {
    let (h, app, video) = to_render();
    h.answer(MUSIC.into());
    *h.music.failure.lock().unwrap() = refused(ProviderFailureKind::Rejected);
    app.start_run_ahead(video, &with_music()).unwrap();
    let halted = halt(to_the_end(&app, video));
    assert_eq!(
        (halted.reason.clone(), halted.at),
        (HaltReason::JobFailed, Some(RunStepKind::ComposeMusic))
    );
    assert!(without(&app, video).is_empty(), "not decided yet");
    let asked = h.music.requests().len();
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(h.music.requests().len(), asked, "never paid for again");
    assert_eq!(without(&app, video), [Text::RunAheadNoMusic]);
    assert!(!has_music(&app, video));
    let list = app.unseen_list(video).unwrap();
    assert!(list.cut_warnings.contains(&app.gate_text(&Gate::NoMusic)));
}

#[test]
fn a_step_that_could_not_start_names_what_it_was_to_make() {
    let app = Harness::new().start();
    for step in RunStepKind::ALL {
        let said = app.run_halt_reason(&RunHalt::at(HaltReason::NotStarted, step));
        let expected = if step.is_of_music() {
            "the music could not be made"
        } else if step.is_of_thumbnail() {
            "the thumbnail could not be made"
        } else {
            "the next step could not start"
        };
        assert_eq!(said, expected, "{step:?}");
    }
}

#[test]
fn a_failed_thumbnail_does_not_keep_the_export() {
    let s = to_export();
    let (app, video) = (&s.app, s.project.id);
    s.h.answer(youtube_and_tiktok());
    s.h.answer(thumbnail_answer());
    *s.h.images.failure.lock().unwrap() = refused(ProviderFailureKind::Rejected);
    app.start_run_ahead(video, &with_thumbnail()).unwrap();
    assert_eq!(
        to_the_end(app, video),
        halted_at(HaltReason::JobFailed, RunStepKind::DrawThumbnail)
    );
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(of_kind(app, JobKind::ThumbnailImage), 1);
    assert_eq!(without(app, video), [Text::RunAheadNoThumbnail]);
    assert!(unseen(app, video, UnseenKind::Thumbnail).is_empty());
}

#[test]
fn a_job_retried_by_the_user_is_the_one_the_thumbnail_is_made_of() {
    let s = to_export();
    let (app, video) = (&s.app, s.project.id);
    s.h.answer(youtube_and_tiktok());
    s.h.answer(thumbnail_answer());
    *s.h.images.failure.lock().unwrap() = refused(ProviderFailureKind::Rejected);
    app.start_run_ahead(video, &with_thumbnail()).unwrap();
    to_the_end(app, video);
    *s.h.images.failure.lock().unwrap() = None;
    let job = of_run(app)
        .into_iter()
        .rfind(|job| job.kind() == JobKind::ThumbnailImage)
        .unwrap();
    app.retry_job(job.id()).unwrap();
    done(app, job.id());
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert!(app.thumbnail(video).unwrap().picture.is_some());
    assert_eq!(unseen(app, video, UnseenKind::Thumbnail).len(), 1);
    assert!(without(app, video).is_empty());
}

#[test]
fn what_the_user_made_is_neither_offered_nor_replaced() {
    // Music in use, and a track of the user's that waits for a yes.
    let (h, app, video) = to_render();
    let track = composed(&h, &app, video);
    assert_eq!(app.run_ahead_form(video).unwrap().music, None);
    app.start_run_ahead(video, &with_music()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(h.music.requests().len(), 1);
    assert!(!has_music(&app, video), "still theirs to use");
    assert!(unseen(&app, video, UnseenKind::Music).is_empty());
    app.use_music_track(video, track).unwrap();
    assert_eq!(app.run_ahead_form(video).unwrap().music, None);

    // A thumbnail that was saved.
    let s = to_export();
    let (app, video) = (&s.app, s.project.id);
    let file = saved_thumbnail(app, video);
    assert_eq!(app.run_ahead_form(video).unwrap().thumbnail, None);
    s.h.answer(youtube_and_tiktok());
    app.start_run_ahead(video, &with_thumbnail()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(of_kind(app, JobKind::Thumbnail), 0);
    let view = app.thumbnail(video).unwrap();
    assert_eq!(view.thumbnail.design.file_name(), file);
    assert!(unseen(app, video, UnseenKind::Thumbnail).is_empty());
}

#[test]
fn a_design_the_user_started_is_saved_as_it_is_and_one_of_words_only_is_left() {
    let s = to_export();
    let (app, video) = (&s.app, s.project.id);
    let view = app.thumbnail(video).unwrap();
    let words = ThumbnailEdit {
        text: "Mine".into(),
        ..ThumbnailEdit::of(&view.thumbnail)
    };
    app.edit_thumbnail(video, words.clone()).unwrap();
    assert_eq!(
        app.run_ahead_form(video).unwrap().thumbnail,
        None,
        "writing it would write over the text"
    );
    let background: ThumbnailBackground = view.backgrounds[0].background.clone();
    app.edit_thumbnail(
        video,
        ThumbnailEdit {
            background: Some(background),
            ..words
        },
    )
    .unwrap();
    assert_eq!(app.run_ahead_form(video).unwrap().thumbnail, OFFERED);
    s.h.answer(youtube_and_tiktok());
    app.start_run_ahead(video, &with_thumbnail()).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    let made = app.thumbnail(video).unwrap();
    assert!(made.picture.is_some());
    assert_eq!(made.thumbnail.design.text, "Mine");
    assert_eq!(of_kind(app, JobKind::Thumbnail), 0);
    assert_eq!(of_kind(app, JobKind::ThumbnailImage), 0);
}

#[test]
fn a_change_of_the_users_is_a_look() {
    let (h, app, video) = to_render();
    for answer in [MUSIC.to_owned(), youtube_and_tiktok(), thumbnail_answer()] {
        h.answer(answer);
    }
    app.start_run_ahead(video, &with_both()).unwrap();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    assert_eq!(unseen(&app, video, UnseenKind::Thumbnail).len(), 1);
    let view = app.thumbnail(video).unwrap();
    app.edit_thumbnail(
        video,
        ThumbnailEdit {
            text: "Lost for good".into(),
            ..ThumbnailEdit::of(&view.thumbnail)
        },
    )
    .unwrap();
    assert!(unseen(&app, video, UnseenKind::Thumbnail).is_empty());

    assert_eq!(unseen(&app, video, UnseenKind::Music).len(), 1);
    let track = app.music_tracks(video).unwrap().in_use.unwrap();
    app.use_music_track(video, track.asset.id).unwrap();
    assert!(unseen(&app, video, UnseenKind::Music).is_empty());
}

#[test]
fn a_short_an_ad_and_a_highlight_are_offered_only_what_they_take() {
    let (_h, app, video) = to_script();
    let channel = channel_of(&app, video).unwrap();
    let details = app
        .channels()
        .unwrap()
        .into_iter()
        .find(|one| one.id == channel)
        .unwrap()
        .details;
    app.update_channel(
        channel,
        ChannelDraft {
            format: bardo_domain::VideoFormat::Short,
            ..ChannelDraft::from(&details)
        },
    )
    .unwrap();
    let form = app.run_ahead_form(video).unwrap();
    assert_eq!((form.music, form.thumbnail), (OFFERED, None));
}

#[test]
fn a_run_ahead_from_before_makes_neither() {
    let mut json: serde_json::Value = serde_json::from_str(&with_both().choices.to_json()).unwrap();
    let fields = json.as_object_mut().unwrap();
    assert!(fields.remove("music").is_some() && fields.remove("thumbnail").is_some());
    let stored = RunAheadChoices::of_run_json(&json.to_string());
    assert!(!stored.music && !stored.thumbnail);
    // The next form starts with both on, though.
    let remembered = RunAheadChoices::from_json(&json.to_string());
    assert!(remembered.music && remembered.thumbnail);
}

#[test]
fn a_bardo_closed_between_steps_pays_for_nothing_twice() {
    let (h, app, video) = to_render();
    for answer in [MUSIC.to_owned(), youtube_and_tiktok(), thumbnail_answer()] {
        h.answer(answer);
    }
    app.start_run_ahead(video, &with_both()).unwrap();
    // Closed with the track composed and not yet in the cut.
    wait_until("the track is composed", || {
        if h.music.requests().is_empty() {
            app.advance_runs_ahead();
            check(&app);
        }
        app.jobs()
            .iter()
            .any(|job| job.kind() == JobKind::Music && job.state() == JobState::Done)
    });
    drop(app);
    let app = h.start();
    priced(&app);
    // And again with the background drawn and no picture made of it.
    wait_until("the background is drawn", || {
        if of_kind(&app, JobKind::ThumbnailImage) == 0 {
            app.advance_runs_ahead();
            check(&app);
        }
        app.jobs()
            .iter()
            .any(|job| job.kind() == JobKind::ThumbnailImage && job.state() == JobState::Done)
    });
    assert_eq!(state(&app, video), RunState::Going);
    drop(app);
    let app = h.start();
    assert_eq!(to_the_end(&app, video), RunState::Reached);
    for kind in [
        JobKind::MusicPrompt,
        JobKind::Music,
        JobKind::Thumbnail,
        JobKind::ThumbnailImage,
    ] {
        assert_eq!(of_kind(&app, kind), 1, "{kind:?}");
    }
    assert!(has_music(&app, video));
    assert!(app.thumbnail(video).unwrap().picture.is_some());
    assert_eq!(unseen(&app, video, UnseenKind::Music).len(), 1);
    assert_eq!(unseen(&app, video, UnseenKind::Thumbnail).len(), 1);
}
