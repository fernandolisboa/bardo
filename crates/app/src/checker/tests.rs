//! The AI checks done by a model apart from the one that writes (#787):
//! who is asked, with which key, on which route, and who pays.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ChannelDraft, Checker, ClaudeRoute, ClaudeRouteSwitches, ConnectionSecrets, CostPurpose,
    CostRepository, HaltReason, JobState, KeyOf, LimitReason, PlanIdentity, PlanSession, ProfileId,
    ProjectDraft, ProviderFailure, ProviderFailureKind, RISK_STATEMENT, RunAheadChoices, RunHalt,
    RunState, RunStepKind, SecretText, Stop, TextEffort, TextFormat, TextGenerator, TextModel,
    TextModelRef, TextRequest, TokenGrant, TokenSet, VideoProject,
};

use super::*;
use crate::claude_route::{ClaudeRouteHandle, JobRoutes, RoutedText, for_job};
use crate::costs::BudgetConsent;
use crate::dossier_check::tests::{SCRIPT, with_dossier};
use crate::openai_route::testing::FakeChatGpt;
use crate::plans::testing::{FakePlan, ISSUED_CLIENT, PLAN_SCOPE};
use crate::scenes::tests::{CLAUDE_KEY, GEMINI_KEY, Harness, done, wait_done};
use crate::testing::FakeTextGenerator;
use crate::text_choice::{AiChoice, OtherProviders, TextWriter, main_models, stand_in};
use crate::{ModelFrom, RunOrder, ScriptError, VideoModelsError};

mod custom_scenes;
mod guides;
mod pictures;

const OPENAI_KEY: &str = "sk-proj-test-checker-0001";

/// Every ordered pair of two providers: who writes and who checks.
fn pairs() -> impl Iterator<Item = (TextProvider, TextProvider)> {
    TextProvider::ALL.into_iter().flat_map(|writer| {
        TextProvider::ALL
            .into_iter()
            .filter(move |checker| *checker != writer)
            .map(move |checker| (writer, checker))
    })
}

fn default_of(provider: TextProvider) -> TextModelRef {
    TextModelRef::new(provider, main_models(provider)[0]).unwrap()
}

/// The model an answer of `provider`'s fake says it is.
fn model_answered(provider: TextProvider) -> &'static str {
    match provider {
        TextProvider::Claude => "claude-fake",
        other => main_models(other)[0],
    }
}

fn key_of(provider: TextProvider) -> &'static str {
    match provider {
        TextProvider::Claude => CLAUDE_KEY,
        TextProvider::OpenAi => OPENAI_KEY,
        TextProvider::Google => GEMINI_KEY,
    }
}

/// Who stands for each other provider's default model.
fn writers() -> (
    Vec<TextWriter>,
    Arc<FakeTextGenerator>,
    Arc<FakeTextGenerator>,
) {
    let fake = |provider: TextProvider| {
        Arc::new(FakeTextGenerator::answering_as(
            provider.provider(),
            main_models(provider)[0],
        ))
    };
    let (openai, google) = (fake(TextProvider::OpenAi), fake(TextProvider::Google));
    let writer = |provider: TextProvider, fake: &Arc<FakeTextGenerator>| TextWriter {
        provider,
        main_model: main_models(provider)[0],
        generator: Arc::clone(fake) as _,
    };
    let writers = vec![
        writer(TextProvider::OpenAi, &openai),
        writer(TextProvider::Google, &google),
    ];
    (writers, openai, google)
}

/// Bardo with the three providers' keys saved, each answered by its own
/// fake.
struct Scene {
    h: Harness,
    app: Bardo,
    openai: Arc<FakeTextGenerator>,
    google: Arc<FakeTextGenerator>,
}

impl Scene {
    fn new() -> Self {
        let mut h = Harness::new();
        let (writers, openai, google) = writers();
        h.writers.extend(writers);
        let mut app = h.start();
        app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
        Self {
            h,
            app,
            openai,
            google,
        }
    }

    fn of(&self, provider: TextProvider) -> &FakeTextGenerator {
        match provider {
            TextProvider::Claude => &self.h.text,
            TextProvider::OpenAi => &self.openai,
            TextProvider::Google => &self.google,
        }
    }

    fn asked(&self, provider: TextProvider) -> usize {
        self.of(provider).requests().len()
    }

    /// Settings has `writer` write and `checker` check.
    fn set(&mut self, writer: TextProvider, checker: TextProvider) {
        self.app.set_text_provider(writer).unwrap();
        self.app
            .set_checker(Checker::Model(default_of(checker)))
            .unwrap();
    }

    fn answer(&self, provider: TextProvider, script: &str) {
        self.of(provider)
            .answers
            .lock()
            .unwrap()
            .push(script.to_owned());
    }

    fn write(&self, video: &VideoProject) -> bardo_domain::Job {
        let job = self
            .app
            .generate_script(video.id, BudgetConsent::Ask)
            .unwrap();
        wait_done(&self.app, job)
    }
}

#[test]
fn each_part_of_a_job_goes_to_its_own_provider_with_its_own_key_and_cost_line() {
    for (writer, checker) in pairs() {
        let mut s = Scene::new();
        let video = with_dossier(&s.app);
        s.app.set_text_provider(writer).unwrap();
        let writer_checks = s.app.script(video.id).unwrap().estimate;
        assert_eq!(writer_checks.providers.len(), 1, "{writer} alone");
        s.set(writer, checker);

        // The estimate is the sum of the two, each under who is paid.
        let estimate = s.app.script(video.id).unwrap().estimate;
        let asked: Vec<Provider> = estimate
            .providers
            .iter()
            .map(|part| part.provider)
            .collect();
        assert_eq!(asked.len(), 2, "{writer} and {checker}: {estimate:?}");
        assert!(asked.contains(&writer.provider()) && asked.contains(&checker.provider()));
        s.answer(writer, SCRIPT);
        let job = s.write(&video);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(s.asked(writer), 1);
        assert!(s.of(writer).dossier_check_requests().is_empty());
        assert_eq!(s.of(checker).dossier_check_requests().len(), 1);
        assert_eq!(s.asked(checker), 1);
        let other = TextProvider::ALL
            .into_iter()
            .find(|other| *other != writer && *other != checker)
            .unwrap();
        assert_eq!(s.asked(other), 0);
        for provider in [writer, checker] {
            assert_eq!(*s.of(provider).keys.lock().unwrap(), [key_of(provider)]);
        }

        let view = s.app.script(video.id).unwrap();
        let check = view.dossier_check.unwrap().estimate.unwrap();
        assert_eq!(check.providers.len(), 1);
        assert_eq!(check.providers[0].provider, checker.provider());

        let costs = s.h.db.project_costs(video.id).unwrap();
        assert_eq!(costs.len(), 2);
        let line = |purpose: CostPurpose| {
            let line = costs.iter().find(|line| line.purpose == purpose).unwrap();
            (line.provider, line.model.clone())
        };
        let by =
            |provider: TextProvider| (provider.provider(), model_answered(provider).to_owned());
        assert_eq!(line(CostPurpose::Script), by(writer));
        assert_eq!(line(CostPurpose::DossierCheck), by(checker));

        // The check says who made it, whoever checks from now on.
        let checked_by = |app: &Bardo| {
            let check = app.script(video.id).unwrap().dossier_check.unwrap();
            let current = check.current.unwrap();
            assert!(!current.outdated);
            current.model
        };
        assert_eq!(checked_by(&s.app), model_answered(checker));
        s.app.set_checker(Checker::SameAsWriter).unwrap();
        assert_eq!(checked_by(&s.app), model_answered(checker));
        // Checked again, the one of now does it.
        done(
            &s.app,
            s.app
                .check_script_dossier(video.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(checked_by(&s.app), model_answered(writer));
    }
}

#[test]
fn the_writers_own_model_named_as_checker_asks_for_what_the_writer_asks() {
    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    let before = s.app.script(video.id).unwrap().estimate;
    s.set(TextProvider::Claude, TextProvider::Claude);
    assert_eq!(s.app.script(video.id).unwrap().estimate, before);
}

#[test]
fn who_checks_is_the_videos_answer_then_its_channels_then_settings() {
    let named = |provider| Checker::Model(default_of(provider));
    let (claude, openai, google) = (
        named(TextProvider::Claude),
        named(TextProvider::OpenAi),
        named(TextProvider::Google),
    );
    let writer = Checker::SameAsWriter;
    // Settings', the channel's, the video's, and who checks by which.
    let table = [
        (&writer, None, None, &writer, ModelFrom::Settings),
        (&openai, None, None, &openai, ModelFrom::Settings),
        (&openai, Some(&google), None, &google, ModelFrom::Channel),
        (&openai, Some(&writer), None, &writer, ModelFrom::Channel),
        (&openai, None, Some(&writer), &writer, ModelFrom::Video),
        (&writer, None, Some(&google), &google, ModelFrom::Video),
        (
            &openai,
            Some(&google),
            Some(&claude),
            &claude,
            ModelFrom::Video,
        ),
        (
            &openai,
            Some(&google),
            Some(&writer),
            &writer,
            ModelFrom::Video,
        ),
        (
            &writer,
            Some(&writer),
            Some(&openai),
            &openai,
            ModelFrom::Video,
        ),
    ];
    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    for (at, (settings, channel, own, checks, from)) in table.into_iter().enumerate() {
        s.app.set_checker(settings.clone()).unwrap();
        let of = s
            .app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == video.channel)
            .unwrap();
        let mut draft = ChannelDraft::from(&of.details);
        draft.checker = channel.cloned();
        s.app.update_channel(of.id, draft).unwrap();
        s.app.set_video_checker(video.id, own.cloned()).unwrap();

        let view = s.app.video_models(video.id).unwrap();
        assert_eq!((&view.checker, view.checker_from), (checks, from), "{at}");
        assert_eq!(&view.checker_followed, channel.unwrap_or(settings), "{at}");
        let asked = {
            let _writing = s.app.writing_for(video.id);
            let _checking = s.app.claude_route.choice.checking();
            s.app.claude_route.choice.text()
        };
        let expected = checks
            .model()
            .map_or(TextProvider::Claude, TextModelRef::provider);
        assert_eq!(asked, expected, "{at}");
    }

    // With each video's own models off, its answer is kept and not used.
    s.app.set_models_per_video(false).unwrap();
    let _writing = s.app.writing_for(video.id);
    let _checking = s.app.claude_route.choice.checking();
    assert_eq!(s.app.claude_route.choice.text(), TextProvider::Claude);
    assert!(!checking_now(), "the channel says the writer");
    let kept = bardo_domain::ThemeRepository::own_models(&*s.h.db, video.id).unwrap();
    assert_eq!(kept.checker, Some(openai.clone()));
}

#[test]
fn a_checker_without_its_key_stops_the_start_by_name_and_sends_nothing() {
    for (writer, checker) in pairs() {
        let mut s = Scene::new();
        let video = with_dossier(&s.app);
        s.answer(writer, SCRIPT);
        s.set(writer, checker);
        s.app.remove_provider_key(checker.provider()).unwrap();
        let refused = |error: ScriptError| {
            assert!(
                matches!(
                    error,
                    ScriptError::Checker(CheckerError::MissingKey(provider)) if provider == checker
                ),
                "{writer} and {checker}: {error:?}"
            );
            assert_eq!(error.message(), Text::CheckerMissingKey(checker));
        };
        refused(
            s.app
                .generate_script(video.id, BudgetConsent::Ask)
                .unwrap_err(),
        );
        assert_eq!(s.asked(writer) + s.asked(checker), 0);
        // The places it is picked at say so before anything is started.
        let held = |checker: &Checker| s.app.checker_held(checker, &s.app.checker_options());
        assert_eq!(
            held(&Checker::Model(default_of(checker))),
            Some(CheckerError::MissingKey(checker))
        );
        assert_eq!(held(&Checker::Model(default_of(writer))), None);
        assert_eq!(held(&Checker::SameAsWriter), None);
        let gone = TextModelRef::new(checker, "nobody-offers-this").unwrap();
        assert_eq!(
            held(&Checker::Model(gone)),
            Some(CheckerError::Gone(checker))
        );
        // One way out: the writer checks.
        s.app.set_checker(Checker::SameAsWriter).unwrap();
        assert_eq!(s.write(&video).state(), JobState::Done);
        assert_eq!(s.asked(writer), 2);
        // It is listed and cannot be picked again until its key is there.
        let picked = s
            .app
            .set_video_checker(video.id, Some(Checker::Model(default_of(checker))));
        assert!(
            matches!(picked, Err(VideoModelsError::NeedsKey(provider)) if provider == checker.provider())
        );
    }
}

#[test]
fn a_run_ahead_halts_at_a_checker_that_cannot_check_before_the_script_is_sent() {
    let order = RunOrder {
        choices: RunAheadChoices::default(),
        cap: None,
        accepted: Some(RISK_STATEMENT),
        post_to: Vec::new(),
        posting_accepted: None,
    };
    let halts = |s: &Scene, video: &VideoProject, reason: HaltReason| {
        let expected = RunHalt::at(reason, RunStepKind::WriteScript);
        // The form says it before anything is started.
        let form = s
            .app
            .run_ahead_estimate(video.id, &order.choices, "")
            .unwrap();
        assert_eq!(form.halt, Some(expected.clone()));
        s.app.start_run_ahead(video.id, &order).unwrap();
        let run = s.app.run_ahead(video.id).unwrap().unwrap().run;
        assert_eq!(run.state, RunState::Halted(expected));
        assert!(s.app.jobs().is_empty(), "nothing was queued");
        assert_eq!(s.asked(TextProvider::Claude), 0);
        assert_eq!(s.asked(TextProvider::OpenAi), 0);
    };

    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    s.set(TextProvider::Claude, TextProvider::OpenAi);
    s.app.remove_provider_key(Provider::OpenAi).unwrap();
    let provider = KeyOf(Provider::OpenAi);
    halts(&s, &video, HaltReason::CheckerNoKey { provider });

    // The video's own project pays for the check, whichever is open: with
    // its key saved there it goes on.
    let owner = s.app.open_project().unwrap().unwrap().id;
    s.app
        .save_project_key(owner, Provider::OpenAi, OPENAI_KEY)
        .unwrap();
    let other = s
        .app
        .create_project(ProjectDraft {
            name: "Elsewhere".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    s.app.switch_project(other.id).unwrap();
    s.answer(TextProvider::Claude, SCRIPT);
    // The script is not written before the run ahead has stopped looking:
    // it would go on to the next stage.
    s.app.jobs.pause(true);
    s.app.continue_run_ahead(video.id).unwrap();
    s.app.jobs.pause(false);
    until(|| s.app.jobs().iter().any(|job| job.state() == JobState::Done));
    assert_eq!(s.asked(TextProvider::Claude), 1);
    assert_eq!(s.asked(TextProvider::OpenAi), 1);

    let s = Scene::new();
    let video = with_dossier(&s.app);
    let gone = TextModelRef::new(TextProvider::OpenAi, "gpt-9-gone").unwrap();
    let mut own = s.app.models_of(video.id).unwrap();
    own.checker = Some(Checker::Model(gone));
    bardo_domain::ThemeRepository::set_own_models(&*s.h.db, video.id, &own).unwrap();
    halts(&s, &video, HaltReason::CheckerGone { provider });
}

#[test]
fn a_key_that_goes_after_the_script_was_queued_names_the_checker_and_both_ways_out() {
    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    s.set(TextProvider::Claude, TextProvider::OpenAi);
    s.answer(TextProvider::Claude, SCRIPT);
    s.h.text.hold();
    let job = s.app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    until(|| s.asked(TextProvider::Claude) == 1);
    s.app.remove_provider_key(Provider::OpenAi).unwrap();
    s.h.text.let_go();
    let job = wait_done(&s.app, job);
    let failure = job.failure().unwrap();
    assert_eq!(failure.kind, JobFailureKind::MissingKey);
    assert!(
        failure.detail.contains("openai") && failure.detail.contains("Same as the writer"),
        "{failure:?}"
    );
    assert!(s.app.script(video.id).unwrap().script.is_some(), "kept");
    assert_eq!(s.asked(TextProvider::Claude), 1, "never the writer");
    assert_eq!(s.asked(TextProvider::OpenAi), 0);
}

#[test]
fn a_checker_nobody_offers_is_refused_and_not_even_the_writer_takes_its_place() {
    let s = Scene::new();
    let video = with_dossier(&s.app);
    s.answer(TextProvider::Claude, SCRIPT);
    let gone = TextModelRef::new(TextProvider::OpenAi, "gpt-9-gone").unwrap();
    assert!(matches!(
        s.app
            .set_video_checker(video.id, Some(Checker::Model(gone.clone()))),
        Err(VideoModelsError::NotOffered)
    ));
    // As a copy of Bardo that offered it saved it.
    let mut own = s.app.models_of(video.id).unwrap();
    own.checker = Some(Checker::Model(gone));
    bardo_domain::ThemeRepository::set_own_models(&*s.h.db, video.id, &own).unwrap();
    let error = s
        .app
        .generate_script(video.id, BudgetConsent::Ask)
        .unwrap_err();
    assert!(
        matches!(
            error,
            ScriptError::Checker(CheckerError::Gone(TextProvider::OpenAi))
        ),
        "{error:?}"
    );
    assert_eq!(error.message(), Text::CheckerGone(TextProvider::OpenAi));
    let view = s.app.video_models(video.id).unwrap();
    assert!(!s.app.offers_checker(&view.checker), "said, not replaced");
    assert_eq!(
        s.asked(TextProvider::Claude) + s.asked(TextProvider::OpenAi),
        0
    );
}

#[test]
fn the_checkers_full_budget_asks_before_the_script_is_sent() {
    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    s.set(TextProvider::Claude, TextProvider::OpenAi);
    s.app.set_budget(Provider::OpenAi, "0.01").unwrap();
    s.answer(TextProvider::Claude, SCRIPT);
    // Past its budget, by name.
    let error = s
        .app
        .generate_script(video.id, BudgetConsent::Ask)
        .unwrap_err();
    let ScriptError::OverBudget(estimate) = error else {
        panic!("{error:?}");
    };
    let part = |provider: Provider| {
        estimate
            .providers
            .iter()
            .find(|part| part.provider == provider)
            .unwrap()
    };
    assert_eq!(
        part(Provider::OpenAi).level,
        Some(bardo_domain::BudgetLevel::Reached)
    );
    assert_eq!(part(Provider::Claude).level, None);
    assert_eq!(
        s.asked(TextProvider::Claude) + s.asked(TextProvider::OpenAi),
        0
    );
}

#[test]
fn a_checker_out_of_credits_fails_the_job_keeps_the_script_and_retries_the_check_alone() {
    for (writer, checker) in pairs() {
        let mut s = Scene::new();
        let video = with_dossier(&s.app);
        s.set(writer, checker);
        s.answer(writer, SCRIPT);
        *s.of(checker).dossier_check_failure.lock().unwrap() = Some(
            ProviderFailure::new(ProviderFailureKind::LimitReached, "no credit is left")
                .limited(LimitReason::CreditsUsedUp),
        );
        let job = s.write(&video);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        // By the provider that failed, not the one that writes.
        let name = crate::text_choice::provider_name(checker.provider());
        assert!(
            failure.detail.starts_with(name),
            "{writer} and {checker}: {failure:?}"
        );
        assert_eq!(
            failure.kind.is_google_route(),
            checker == TextProvider::Google
        );
        assert!(s.app.script(video.id).unwrap().script.is_some());
        assert_eq!(s.asked(writer), 1, "the check is not the writer's");

        let left = s.app.script_calls_left(&job).unwrap().1;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].role, Role::Checks);
        {
            let _writing = s.app.writing_for(video.id);
            assert!(s.app.cost_book.answered_by(&left[0], checker));
            assert!(!s.app.cost_book.answered_by(&left[0], writer));
        }

        // The way out offered is the checker's too (this build of the
        // tests offers no ChatGPT plan).
        assert_eq!(
            s.app.claude_route_offer(&job).is_some(),
            checker != TextProvider::OpenAi
        );

        *s.of(checker).dossier_check_failure.lock().unwrap() = None;
        s.app.retry_job(job.id()).unwrap();
        done(&s.app, job.id());
        assert_eq!(s.asked(writer), 1, "the script is not written again");
        assert_eq!(s.asked(checker), 2);
    }
}

/// Waits for `ready` as another thread works.
fn until(ready: impl Fn() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while !ready() {
        assert!(std::time::Instant::now() < end, "it never came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_job_stopped_between_the_script_and_its_check_pays_for_the_check_alone() {
    let mut s = Scene::new();
    let video = with_dossier(&s.app);
    s.set(TextProvider::Claude, TextProvider::OpenAi);
    s.answer(TextProvider::Claude, SCRIPT);
    s.openai.hang.store(true, Ordering::SeqCst);
    let job = s.app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    until(|| s.openai.hanging.load(Ordering::SeqCst));
    // Bardo closes while the checker works.
    let Scene {
        h,
        app,
        openai,
        google: _google,
    } = s;
    drop(app);
    openai.release.store(true, Ordering::SeqCst);
    let app = h.start();
    let ended = wait_done(&app, job);
    if ended.state() == JobState::Failed {
        app.retry_job(job).unwrap();
        done(&app, job);
    }
    assert_eq!(h.text.requests().len(), 1, "written once");
    assert!(
        app.script(video.id)
            .unwrap()
            .dossier_check
            .unwrap()
            .current
            .is_some()
    );
}

#[test]
fn every_choice_of_a_checker_says_what_one_check_costs() {
    let s = Scene::new();
    let options = s.app.checker_options();
    let models: usize = TextProvider::ALL
        .into_iter()
        .map(|provider| main_models(provider).len())
        .sum();
    assert_eq!(options.len(), models);
    assert!(options.iter().all(|option| option.per_check.is_some()));
    let scripts = s.app.text_options();
    assert_ne!(options[0].per_check, scripts[0].per_script);
}

// ---- One job, two providers, each on its own route ----

const PROGRAM: &str = "/bin/plan";

/// The three providers, each with a key and a plan that answer.
struct Routes {
    text: RoutedText,
    claude: Arc<crate::claude_plan::testing::FakeClaudeCode>,
    chatgpt: Arc<FakeChatGpt>,
    agy: Arc<crate::google_plan::testing::FakeAntigravity>,
}

fn routes(writer: TextProvider, checker: TextProvider) -> Routes {
    let secrets = Arc::new(bardo_storage::MemorySecretStore::default());
    let owner = ProfileId::new();
    for provider in [TextProvider::OpenAi, TextProvider::Google] {
        let key = ApiKey::parse(provider.provider(), key_of(provider)).unwrap();
        SecretStore::set(&*secrets, owner, provider.provider(), &key).unwrap();
    }
    let grant = TokenGrant {
        access_token: SecretText::new("plan-access-saved".to_owned()),
        refresh_token: Some(SecretText::new("plan-refresh-saved".to_owned())),
        expires_in: Duration::from_secs(3_600),
        scopes: Vec::new(),
    };
    let session = PlanSession::new(ISSUED_CLIENT, TokenSet::granted(&grant, SystemTime::now()))
        .unwrap()
        .with_sign_in(
            PlanIdentity {
                subject: "user-0001".into(),
                name: String::new(),
            },
            vec!["openid".into(), "resource.invoke".into(), PLAN_SCOPE.into()],
            None,
        )
        .unwrap();
    ConnectionSecrets::set_plan_session(&*secrets, owner, Provider::ChatGptPlan, &session).unwrap();
    let route = ClaudeRouteHandle::default();
    let chatgpt = Arc::new(FakeChatGpt::default());
    let _ = route.chatgpt.set(crate::openai_route::ChatGptRoute {
        writer: Arc::clone(&chatgpt) as _,
        sessions: crate::plans::PlanSessions::for_tests(
            owner,
            Arc::clone(&secrets) as _,
            vec![Arc::new(FakePlan::chatgpt()) as _],
        ),
    });
    let claude = Arc::new(crate::claude_plan::testing::FakeClaudeCode::default());
    claude.answer(
        Path::new(PROGRAM),
        crate::claude_plan::testing::Answers::signed_in(),
    );
    route.set_program(Some(PathBuf::from(PROGRAM)));
    let agy = Arc::new(crate::google_plan::testing::FakeAntigravity::default());
    agy.answer(
        Path::new(PROGRAM),
        crate::google_plan::testing::Answers::signed_in(),
    );
    route.google.set_program(Some(PathBuf::from(PROGRAM)));
    route.google.set_terms(true);
    route.choice.set(AiChoice {
        text: writer,
        checker: Checker::Model(default_of(checker)),
        ..Default::default()
    });
    route.set_key_may_pay(Arc::new(|_, _, _| Ok(())));
    let text = RoutedText {
        api: Arc::new(FakeTextGenerator::default()) as _,
        claude: Arc::clone(&claude) as _,
        agy: Arc::clone(&agy) as _,
        route,
        others: OtherProviders {
            writers: writers().0,
            ..Default::default()
        },
        keys: secrets,
        owner,
    };
    Routes {
        text,
        claude,
        chatgpt,
        agy,
    }
}

impl Routes {
    fn first(&self, provider: TextProvider, route: ClaudeRoute) {
        match provider {
            TextProvider::Claude => self.text.route.set_first(route),
            TextProvider::OpenAi => self.text.route.set_openai_first(route),
            TextProvider::Google => self.text.route.google.set_first(route),
        }
    }

    /// `provider`'s plan refuses its next request for its limit, and its
    /// key may take over.
    fn plan_runs_out(&self, provider: TextProvider) {
        let switches = ClaudeRouteSwitches {
            to_plan: false,
            to_key: true,
        };
        let failure = |by: Provider| {
            ProviderFailure::new(ProviderFailureKind::LimitReached, "the plan's limit")
                .limited(LimitReason::PlanLimit { resets_at: None })
                .by(by)
        };
        match provider {
            TextProvider::Claude => {
                self.text.route.set_switches(switches);
                self.claude
                    .write_failures
                    .lock()
                    .unwrap()
                    .push(Some(failure(Provider::ClaudePlan)));
            }
            TextProvider::OpenAi => {
                self.text.route.set_openai_switches(switches);
                self.chatgpt.failing(failure(Provider::ChatGptPlan));
            }
            TextProvider::Google => {
                self.text.route.google.set_switches(switches);
                self.agy.failing(failure(Provider::GooglePlan));
            }
        }
    }

    /// Who is paid for a text of this thread as it stands.
    fn ask(&self) -> Provider {
        let provider = self.text.route.choice.text();
        let key = stand_in(provider)
            .unwrap_or_else(|| ApiKey::parse(Provider::Claude, CLAUDE_KEY).unwrap());
        let request = TextRequest {
            instructions: "Be brief.".into(),
            prompt: "Say hello.".into(),
            images: Vec::new(),
            format: TextFormat::Prose,
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: None,
        };
        self.text
            .generate_until(&key, &request, &Stop::never())
            .unwrap()
            .provider
    }

    fn check(&self) -> Provider {
        let _checking = self.text.route.choice.checking();
        self.ask()
    }
}

fn paid(provider: TextProvider, route: ClaudeRoute) -> Provider {
    match (provider, route) {
        (provider, ClaudeRoute::ApiKey) => provider.provider(),
        (TextProvider::Claude, ClaudeRoute::Plan) => Provider::ClaudePlan,
        (TextProvider::OpenAi, ClaudeRoute::Plan) => Provider::ChatGptPlan,
        (TextProvider::Google, ClaudeRoute::Plan) => Provider::GooglePlan,
    }
}

#[test]
fn a_route_asked_for_one_provider_never_moves_the_other_ones_request() {
    use ClaudeRoute::{ApiKey as Key, Plan};
    for (writer, checker) in pairs() {
        for asked in [writer, checker] {
            for (first, wanted) in [(Key, Plan), (Plan, Key)] {
                let s = routes(writer, checker);
                s.first(writer, first);
                s.first(checker, first);
                let _job = for_job(JobRoutes::default().with(asked, wanted), true);
                let of = |provider| if provider == asked { wanted } else { first };
                let about = format!("{writer} and {checker}, {asked} asked onto {wanted:?}");
                assert_eq!(s.ask(), paid(writer, of(writer)), "{about}");
                assert_eq!(s.check(), paid(checker, of(checker)), "{about}");
                assert_eq!(s.ask(), paid(writer, of(writer)), "{about}, after");
            }
        }
    }
}

#[test]
fn a_switch_of_one_providers_route_leaves_the_others_alone() {
    use ClaudeRoute::{ApiKey as Key, Plan};
    for (writer, checker) in pairs() {
        for other in [Key, Plan] {
            for switched in [writer, checker] {
                let s = routes(writer, checker);
                s.first(writer, other);
                s.first(checker, other);
                s.first(switched, Plan);
                s.plan_runs_out(switched);
                let _job = for_job(JobRoutes::default(), true);
                let of = |provider| if provider == switched { Key } else { other };
                let about = format!("{writer} and {checker}, {switched} switched");
                assert_eq!(s.ask(), paid(writer, of(writer)), "{about}");
                assert_eq!(s.check(), paid(checker, of(checker)), "{about}");
                // Settled for the job: the plan is not asked again.
                assert_eq!(s.ask(), paid(writer, of(writer)), "{about}, after");
                assert_eq!(s.check(), paid(checker, of(checker)), "{about}, after");
            }
        }
    }
}
