use std::sync::Arc;

use bardo_domain::{
    ChannelDraft, ClipModelRef, CostRepository, GuideRendererId, ImageModelRef, JobState,
    ProductionMode, Provider, TextModelRef, TextProvider, VideoProject,
};

use super::*;
use crate::costs::BudgetConsent;
use crate::scenes::tests::{Harness, done, project, wait_done};
use crate::testing::FakeTextGenerator;
use crate::text_choice::TextWriter;

const OPENAI_KEY: &str = "sk-proj-test-video-models-0001";
const ASTRA: &str = "gpt-6.3-astra";
const SOL: &str = "gpt-6.2-sol";
const OPENAI_SCRIPT: &str = "Texto escrito pela OpenAI. Tem duas frases.";

/// A harness whose OpenAI writers answer as themselves, and Astra's.
fn harness() -> (Harness, Arc<FakeTextGenerator>, Arc<FakeTextGenerator>) {
    let mut h = Harness::new();
    let [sol, astra] = [SOL, ASTRA].map(|model| {
        let writer = Arc::new(FakeTextGenerator::answering_as(Provider::OpenAi, model));
        h.writers.push(TextWriter {
            provider: TextProvider::OpenAi,
            main_model: model,
            generator: Arc::clone(&writer) as _,
        });
        writer
    });
    (h, sol, astra)
}

fn astra() -> TextModelRef {
    TextModelRef::new(TextProvider::OpenAi, ASTRA).unwrap()
}

fn sol() -> TextModelRef {
    TextModelRef::new(TextProvider::OpenAi, SOL).unwrap()
}

fn fake_clip(model: &str) -> ClipModelRef {
    ClipModelRef::new(Provider::Higgsfield, model).unwrap()
}

fn change_channel(app: &Bardo, video: &VideoProject, change: impl FnOnce(&mut ChannelDraft)) {
    let channel = app
        .channels()
        .unwrap()
        .into_iter()
        .find(|channel| Some(channel.id) == video.channel)
        .unwrap();
    let mut draft = ChannelDraft::from(&channel.details);
    change(&mut draft);
    app.update_channel(channel.id, draft).unwrap();
}

fn writes(app: &Bardo, video: &VideoProject) -> (TextModelRef, ModelFrom) {
    let view = app.video_models(video.id).unwrap();
    (view.text, view.text_from)
}

#[test]
fn a_video_with_its_own_text_model_is_priced_written_and_recorded_with_it() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    let other = project(&app);
    let before = app.script(video.id).unwrap().estimate;
    assert_eq!(before.providers[0].provider, Provider::Claude);

    app.set_video_text_model(video.id, Some(astra())).unwrap();
    let after = app.script(video.id).unwrap().estimate;
    assert_eq!(after.providers[0].provider, Provider::OpenAi);
    assert_ne!(after.total(), before.total());
    assert_eq!(app.script(other.id).unwrap().estimate, before);

    writer
        .answers
        .lock()
        .unwrap()
        .push(OPENAI_SCRIPT.to_owned());
    let job = app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    done(&app, job);
    assert_eq!(writer.requests().len(), 1);
    assert!(h.text.requests().is_empty(), "Claude wrote nothing");
    let costs = h.db.project_costs(video.id).unwrap();
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].provider, Provider::OpenAi);
    assert_eq!(costs[0].model, ASTRA);
    let script = app.script(video.id).unwrap().script.unwrap();
    let generation = script.generation().unwrap();
    assert_eq!(generation.provider, Provider::OpenAi);
    assert_eq!(generation.model, ASTRA);

    // The other video is written by Claude, as before.
    h.answer("Texto escrito por Claude.".to_owned());
    done(
        &app,
        app.generate_script(other.id, BudgetConsent::Ask).unwrap(),
    );
    assert_eq!(h.text.requests().len(), 1);
    assert_eq!(writer.requests().len(), 1);
}

#[test]
fn text_follows_the_video_then_its_channel_then_settings() {
    let (h, ..) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    let claude = TextModelRef::new(TextProvider::Claude, bardo_ai::claude::MODEL).unwrap();
    assert_eq!(writes(&app, &video), (claude, ModelFrom::Settings));
    change_channel(&app, &video, |draft| draft.text_model = Some(sol()));
    assert_eq!(writes(&app, &video), (sol(), ModelFrom::Channel));
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    assert_eq!(writes(&app, &video), (astra(), ModelFrom::Video));
    assert_eq!(app.video_models(video.id).unwrap().text_followed, sol());
    // Outside the video's work, Settings' choice stands.
    assert_eq!(app.ai_choice().text, TextProvider::Claude);
    {
        let _writing = app.writing_for(video.id);
        assert_eq!(app.ai_choice().main_model(), ASTRA);
    }
    assert_eq!(app.ai_choice().text, TextProvider::Claude);
    app.set_video_text_model(video.id, None).unwrap();
    assert_eq!(writes(&app, &video), (sol(), ModelFrom::Channel));
    // Kept across starts.
    drop(app);
    let app = h.start();
    assert_eq!(writes(&app, &video), (sol(), ModelFrom::Channel));
}

#[test]
fn a_model_without_its_key_is_listed_and_cannot_be_picked() {
    let (h, ..) = harness();
    let mut app = h.start();
    let video = project(&app);
    let options = app.video_models(video.id).unwrap().texts;
    let of = |options: &[TextOption], model: &TextModelRef| {
        options
            .iter()
            .find(|option| option.model == *model)
            .unwrap()
            .clone()
    };
    assert!(options[0].ready && options[0].per_script.is_some());
    assert!(!of(&options, &astra()).ready);
    assert!(matches!(
        app.set_video_text_model(video.id, Some(astra())),
        Err(VideoModelsError::NeedsKey(Provider::OpenAi))
    ));
    let picture = ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-sunburst/high").unwrap();
    assert!(matches!(
        app.set_video_picture_model(video.id, Some(picture)),
        Err(VideoModelsError::NeedsKey(Provider::OpenAi))
    ));
    let unknown = TextModelRef::new(TextProvider::OpenAi, "o3").unwrap();
    assert!(matches!(
        app.set_video_text_model(video.id, Some(unknown)),
        Err(VideoModelsError::NotOffered)
    ));
    assert!(matches!(
        app.set_video_clip_model(video.id, Some(fake_clip("fake/none"))),
        Err(VideoModelsError::NotOffered)
    ));
    assert!(app.models_of(video.id).unwrap().is_empty());

    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let options = app.text_options();
    assert!(of(&options, &astra()).ready);
    assert!(of(&options, &astra()).per_script > of(&options, &sol()).per_script);
}

#[test]
fn a_video_whose_text_key_is_gone_says_which_and_writes_with_no_other() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    app.remove_provider_key(Provider::OpenAi).unwrap();
    assert!(matches!(
        app.generate_script(video.id, BudgetConsent::Ask),
        Err(crate::ScriptError::MissingKey(_))
    ));
    let said = {
        let _writing = app.writing_for(video.id);
        app.text(Text::ScriptMissingKey).into_owned()
    };
    assert!(said.contains("OpenAI"), "{said}");
    assert!(app.text(Text::ScriptMissingKey).contains("Claude"));
    assert!(h.text.requests().is_empty());
    assert!(writer.requests().is_empty());
}

#[test]
fn a_text_model_nobody_offers_any_more_is_named_and_no_other_writes() {
    let (h, sol, astra) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    let gone = TextModelRef::new(TextProvider::OpenAi, "gpt-9-gone").unwrap();
    let own = VideoModels {
        text: Some(gone.clone()),
        ..VideoModels::default()
    };
    app.themes.set_own_models(video.id, &own).unwrap();
    assert_eq!(writes(&app, &video), (gone.clone(), ModelFrom::Video));
    assert!(!app.offers_text_model(&gone));

    let job = app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    let ran = wait_done(&app, job);
    assert_eq!(ran.state(), JobState::Failed);
    let detail = &ran.failure().unwrap().detail;
    assert!(detail.contains("gpt-9-gone"), "{detail}");
    for writer in [&h.text, &sol, &astra] {
        assert!(writer.requests().is_empty());
    }
    assert!(h.db.project_costs(video.id).unwrap().is_empty());
}

#[test]
fn with_the_setting_off_every_video_is_made_with_its_channels_models() {
    let (h, ..) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    let pro = ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO).unwrap();
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    app.set_video_picture_model(video.id, Some(pro.clone()))
        .unwrap();
    app.set_video_clip_model(video.id, Some(fake_clip("fake/choices")))
        .unwrap();
    // Settings draws with the other renderer.
    app.set_guide_renderers(bardo_domain::GuideRendererSettings::new(
        true,
        true,
        bardo_domain::GuideDefault::Renderer(GuideRendererId::Cpp),
    ))
    .unwrap();
    app.set_video_guide_renderer(video.id, Some(GuideRendererId::Rust))
        .unwrap();
    let picked = app.video_models(video.id).unwrap();
    assert_eq!(picked.picture, Some(pro.clone()));
    assert_eq!(picked.clip, Some(fake_clip("fake/choices")));

    app.set_models_per_video(false).unwrap();
    let off = app.video_models(video.id).unwrap();
    assert!(!off.allowed);
    assert_eq!(off.text_from, ModelFrom::Settings);
    assert_eq!(off.picture, off.picture_followed);
    assert_eq!(off.clip, off.clip_followed);
    assert_eq!(off.own, picked.own, "kept");
    assert_eq!(
        app.guide_pick_for(video.id).unwrap(),
        bardo_domain::GuidePick::Use(GuideRendererId::Cpp)
    );
    assert!(matches!(
        app.set_video_text_model(video.id, None),
        Err(VideoModelsError::Off)
    ));

    app.set_models_per_video(true).unwrap();
    assert_eq!(app.video_models(video.id).unwrap(), picked);
    assert_eq!(
        app.guide_pick_for(video.id).unwrap(),
        bardo_domain::GuidePick::Use(GuideRendererId::Rust)
    );
}

#[test]
fn a_videos_picture_model_draws_what_is_queued_after_it() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    let pro = ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO).unwrap();
    app.set_video_picture_model(video.id, Some(pro.clone()))
        .unwrap();
    let job = app
        .generate_scene_images(video.id, BudgetConsent::Ask)
        .unwrap();
    // Changed while the job is queued or running: it keeps its model.
    app.set_video_picture_model(video.id, None).unwrap();
    assert_eq!(wait_done(&app, job).state(), JobState::Done);
    let requests = h.images.requests.lock().unwrap().clone();
    assert!(!requests.is_empty());
    assert!(requests.iter().all(|asked| asked.model == pro.model()));
    // Run again, it is priced with the model it draws with.
    let ran = app.jobs().into_iter().find(|ran| ran.id() == job).unwrap();
    assert_eq!(app.retry_picture_model(&ran, video.id), pro);
}

#[test]
fn a_videos_clip_model_comes_after_a_scenes_and_before_the_modes_and_the_channels() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let models = |app: &Bardo| {
        app.scenes(video.id)
            .unwrap()
            .clips
            .scenes
            .iter()
            .map(|scene| scene.model.as_ref().unwrap().id.clone())
            .collect::<Vec<_>>()
    };
    change_channel(&app, &video, |draft| {
        draft.clip_model = Some(fake_clip("fake/range"));
    });
    for mode in [ProductionMode::ChannelModel, ProductionMode::Premium] {
        app.set_project_production(video.id, Some(mode)).unwrap();
        app.set_video_clip_model(video.id, None).unwrap();
        assert!(
            models(&app)
                .iter()
                .all(|model| *model == fake_clip("fake/range"))
        );
        let followed = app.production(video.id).unwrap();
        app.set_video_clip_model(video.id, Some(fake_clip("fake/choices")))
            .unwrap();
        assert!(
            models(&app)
                .iter()
                .all(|model| *model == fake_clip("fake/choices")),
            "{mode:?}"
        );
        // What the whole video costs is priced with it too.
        assert_ne!(
            app.production(video.id).unwrap().estimate(mode),
            followed.estimate(mode)
        );
    }
    app.set_scene_clip_model(video.id, 0, Some(fake_clip("fake/range")))
        .unwrap();
    let now = models(&app);
    assert_eq!(now[0], fake_clip("fake/range"));
    assert_eq!(now[1], fake_clip("fake/choices"));
}

#[test]
fn what_is_already_made_stays_when_a_model_changes() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let (video, plan) = h.drawn_project(&app);
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    app.set_video_picture_model(
        video.id,
        Some(ImageModelRef::new(Provider::Gemini, bardo_ai::gemini::NANO_BANANA_PRO).unwrap()),
    )
    .unwrap();
    let view = app.scenes(video.id).unwrap();
    assert_eq!(view.plan, Some(plan));
    assert!(writer.requests().is_empty());
    assert_eq!(
        app.script(video.id)
            .unwrap()
            .script
            .unwrap()
            .generation()
            .unwrap()
            .provider,
        Provider::Claude
    );
}

#[test]
fn a_guard_gives_back_the_writer_before_it() {
    assert_eq!(crate::text_choice::writing_now(), None);
    let outer = writing_with(Some(astra()));
    {
        let _inner = writing_with(None);
        assert_eq!(crate::text_choice::writing_now(), None);
    }
    assert_eq!(crate::text_choice::writing_now(), Some(astra()));
    drop(outer);
    assert_eq!(crate::text_choice::writing_now(), None);
}

#[test]
fn a_loose_video_picks_its_own_models_too() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = app
        .start_loose_video(crate::LooseVideoDraft {
            title: "Uma ideia solta".into(),
            ..Default::default()
        })
        .unwrap();
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    writer
        .answers
        .lock()
        .unwrap()
        .push(OPENAI_SCRIPT.to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert_eq!(writer.requests().len(), 1);
}

#[test]
fn a_job_names_its_video_by_its_payload() {
    let id = VideoProjectId::new();
    assert_eq!(
        video_of_payload(&format!(r#"{{"project":"{id}"}}"#)),
        Some(id)
    );
    for none in [r#"{"channel":"x"}"#, r#"{"project":7}"#, "", "[]"] {
        assert_eq!(video_of_payload(none), None);
    }
}

/// A reply already in a chat keeps the name of who wrote it (#1055).
#[test]
fn a_reply_of_the_scenes_chat_is_signed_by_who_wrote_it() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let (video, _) = h.drawn_project(&app);
    let answer = || {
        serde_json::json!({
            "reply": "Which cup?",
            "kind": "question",
            "options": [],
            "recommended": 0,
        })
        .to_string()
    };
    let ask = || {
        let job = app.send_scene_chat(
            video.id,
            2,
            bardo_domain::ChatTarget::Image,
            "Make the cup white",
            BudgetConsent::Ask,
        );
        done(&app, job.unwrap());
    };
    h.answer(answer());
    ask();
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    writer.answers.lock().unwrap().push(answer());
    ask();
    let by: Vec<_> = app
        .scene_chat(video.id, 2)
        .unwrap()
        .lines
        .iter()
        .map(|line| line.by)
        .collect();
    assert_eq!(
        by,
        [
            None,
            Some(TextProvider::Claude),
            None,
            Some(TextProvider::OpenAi)
        ]
    );
}

#[test]
fn an_answer_that_cannot_be_used_is_led_by_who_gave_it() {
    let (h, _, writer) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let (video, _) = h.drawn_project(&app);
    app.set_video_text_model(video.id, Some(astra())).unwrap();
    writer.answers.lock().unwrap().push("not JSON".to_owned());
    let job = app
        .send_scene_chat(
            video.id,
            2,
            bardo_domain::ChatTarget::Image,
            "Make the cup white",
            BudgetConsent::Ask,
        )
        .unwrap();
    wait_done(&app, job);
    let view = app.scene_chat(video.id, 2).unwrap();
    let failure = view.failure().unwrap();
    assert!(
        failure
            .detail
            .starts_with("OpenAI: the reply is not usable"),
        "{}",
        failure.detail
    );
    // Told by who failed, even with another writing now.
    app.set_video_text_model(video.id, None).unwrap();
    let _writing = app.writing_for(video.id);
    let busy = || app.text(crate::Text::ThumbnailWrite).into_owned();
    assert_eq!(busy(), "Write with Claude");
    let named = crate::naming_who_failed(failure);
    assert_eq!(busy(), "Write with OpenAI");
    drop(named);
    assert_eq!(busy(), "Write with Claude");
}

#[test]
fn a_video_names_who_draws_its_pictures_and_who_bills_them() {
    let (h, ..) = harness();
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let video = project(&app);
    let (pictures, biller) = app.picture_maker(Some(video.id));
    assert!(pictures.starts_with("Nano Banana"), "{pictures}");
    assert_eq!(biller, "Gemini");
}
