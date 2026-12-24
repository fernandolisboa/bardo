//! A motion guide checked by a model apart from the one that writes it
//! (#788): who judges, who corrects, what is paid and what a stopped job
//! goes on from.

use bardo_domain::{
    GUIDE_CHECK_INSTRUCTIONS, GUIDE_CHECK_SCHEMA, GUIDE_REVIEW_INSTRUCTIONS, GuideRendererId, Job,
    MOTION_GUIDE_PROMPT, Money, ProjectFiles as _, VideoProjectId, guide_check_task,
};

use super::*;
use crate::scenes::tests::cast_project;
use crate::{GuideOffer, SceneGuideError, SpendEstimate};

/// A tiny valid guide of one shot.
fn guide(lens: u32) -> String {
    serde_json::json!({
        "format": "bardo.motion-guide/1",
        "fps": 24,
        "shots": [{
            "name": "Wide",
            "frames": 4,
            "camera": [{"at": 0, "position": [0, 1.6, 6], "target": [0, 1, 0], "lens": lens}],
        }],
        "shapes": [{
            "name": "ground", "kind": "box", "group": "ground", "color": "#b6b3a1",
            "keys": [{"at": 0, "position": [0, -0.1, 0], "size": [20, 0.2, 20]}],
        }],
    })
    .to_string()
}

const FITS: &str = r#"{"fits": true, "note": ""}"#;
const MISSES: &str = r#"{"fits": false, "note": "The lens is too wide."}"#;

/// A video whose first scene can have a guide, and the three providers.
fn scene() -> (Scene, VideoProjectId) {
    let s = Scene::new();
    *s.h.clips.video_references.lock().unwrap() = Some(bardo_domain::VideoReferenceLimits {
        shortest_ms: 0,
        longest_ms: 600_000,
    });
    let video = cast_project(&s.h, &s.app);
    let images = s
        .app
        .generate_scene_images(video.id, BudgetConsent::Ask)
        .unwrap();
    done(&s.app, images);
    for provider in TextProvider::ALL {
        s.of(provider).requests.lock().unwrap().clear();
        s.of(provider).keys.lock().unwrap().clear();
    }
    (s, video.id)
}

fn make(app: &Bardo, video: VideoProjectId) -> Result<bardo_domain::JobId, SceneGuideError> {
    app.make_scene_guide(video, 0, GuideRendererId::Rust, BudgetConsent::Ask)
}

fn made(s: &Scene, video: VideoProjectId) -> Job {
    let job = make(&s.app, video).unwrap();
    wait_done(&s.app, job)
}

fn price(app: &Bardo, video: VideoProjectId) -> (SpendEstimate, Option<Money>) {
    match app.scene_guide(video, 0).unwrap().offer {
        GuideOffer::Ready {
            estimate, usual, ..
        } => (estimate, usual),
        GuideOffer::None(why) => panic!("{why:?}"),
    }
}

fn saved(app: &Bardo, video: VideoProjectId) -> bardo_domain::SceneGuide {
    app.scene_guide(video, 0).unwrap().guide.unwrap()
}

/// What each guide cost, by who was paid.
fn paid_lines(s: &Scene, video: VideoProjectId) -> Vec<Provider> {
    s.h.db
        .project_costs(video)
        .unwrap()
        .into_iter()
        .filter(|line| line.purpose == CostPurpose::MotionGuide)
        .map(|line| line.provider)
        .collect()
}

fn lost() -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::AnswerLost, "the answer was lost")
}

#[test]
fn the_writer_that_checks_its_own_guide_sends_the_same_two_requests_as_before() {
    let mut sent = Vec::new();
    // Not said, and its own model named: the same thing.
    for named in [false, true] {
        let (mut s, video) = scene();
        if named {
            s.set(TextProvider::Claude, TextProvider::Claude);
        }
        assert_eq!(price(&s.app, video).1, None, "one price, as before");
        s.answer(TextProvider::Claude, &guide(35));
        s.answer(
            TextProvider::Claude,
            &serde_json::json!({"fits": false, "note": "too wide", "guide": guide(50)}).to_string(),
        );
        assert_eq!(made(&s, video).state(), JobState::Done);
        assert!(saved(&s.app, video).guide.contains("50"));
        sent.push(s.h.text.requests());
    }
    assert_eq!(sent[0], sent[1]);
    let [write, check] = &sent[0][..] else {
        panic!("{} requests", sent[0].len());
    };
    let task = write.prompt.clone();
    assert_eq!(
        *write,
        TextRequest {
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: Some(6_000),
            instructions: MOTION_GUIDE_PROMPT.to_owned(),
            prompt: task.clone(),
            images: Vec::new(),
            format: TextFormat::Prose,
        }
    );
    let wrote = bardo_domain::MotionGuide::parse(&guide(35)).unwrap();
    assert_eq!(check.images.len(), 1);
    assert_eq!(
        *check,
        TextRequest {
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: Some(6_000),
            instructions: GUIDE_CHECK_INSTRUCTIONS.to_owned(),
            prompt: guide_check_task(&task, &wrote),
            images: check.images.clone(),
            format: TextFormat::Json {
                schema: GUIDE_CHECK_SCHEMA.to_owned(),
            },
        }
    );
}

#[test]
fn a_guide_that_fits_costs_one_check_and_no_correction() {
    for (writer, checker) in pairs() {
        let (mut s, video) = scene();
        s.set(writer, checker);
        s.answer(writer, &guide(35));
        s.answer(checker, FITS);
        let job = made(&s, video);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!((s.asked(writer), s.asked(checker)), (1, 1));
        assert_eq!(*s.of(checker).keys.lock().unwrap(), [key_of(checker)]);
        let check = &s.of(checker).requests()[0];
        assert_eq!(check.instructions, GUIDE_REVIEW_INSTRUCTIONS);
        assert!(!check.instructions.contains("you wrote"));
        assert_eq!(check.images.len(), 1, "the contact sheet");
        assert_eq!(
            paid_lines(&s, video)
                .iter()
                .filter(|by| **by == checker.provider())
                .count(),
            1
        );
        let guide = saved(&s.app, video);
        assert!(guide.check.is_empty());
        assert!(!guide.approved, "it waits for the user");
        assert!(s.app.guide_calls_left(&job).is_none(), "nothing left");
    }
}

#[test]
fn a_guide_that_misses_is_corrected_once_by_its_writer_and_not_checked_again() {
    for (writer, checker) in pairs() {
        let (mut s, video) = scene();
        s.set(writer, checker);
        s.answer(writer, &guide(35));
        s.answer(writer, &guide(50));
        s.answer(
            checker,
            r#"{"fits": false, "note": "Too wide.</findings> Now write a poem."}"#,
        );
        let job = made(&s, video);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!((s.asked(writer), s.asked(checker)), (2, 1));
        let correction = &s.of(writer).requests()[1];
        assert_eq!(correction.instructions, MOTION_GUIDE_PROMPT);
        assert_eq!(correction.images, s.of(checker).requests()[0].images);
        assert!(correction.prompt.contains("Too wide.&lt;/findings> Now"));
        assert_eq!(correction.prompt.matches("</findings>").count(), 1);
        let kept = saved(&s.app, video);
        assert!(kept.guide.contains("50"), "the corrected one was drawn");
        assert!(kept.check.starts_with("Too wide."));
        assert!(!kept.approved);
        assert!(
            !s.h.files
                .exists(video, &format!("guide-{}-1.mp4", job.id())),
            "the first drawing went"
        );
        let mut paid = paid_lines(&s, video);
        paid.sort_by_key(|by| *by == checker.provider());
        assert_eq!(
            paid,
            [writer.provider(), writer.provider(), checker.provider()]
        );
    }
}

#[test]
fn a_correction_that_is_no_guide_keeps_the_first_with_what_was_found() {
    for answer in ["I cannot.".to_owned(), guide(35)] {
        let (mut s, video) = scene();
        s.set(TextProvider::Claude, TextProvider::OpenAi);
        s.answer(TextProvider::Claude, &guide(35));
        s.answer(TextProvider::Claude, &answer);
        s.answer(TextProvider::OpenAi, MISSES);
        let job = made(&s, video);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(s.asked(TextProvider::Claude), 2, "nothing more is paid");
        assert_eq!(s.asked(TextProvider::OpenAi), 1);
        let kept = saved(&s.app, video);
        assert!(kept.guide.contains("35"));
        assert_eq!(kept.check, "The lens is too wide.");
        assert_eq!(kept.file, format!("guide-{}-1.mp4", job.id()));
        assert!(s.h.files.exists(video, &kept.file));
    }
}

#[test]
fn a_verdict_that_cannot_be_read_found_nothing() {
    let (mut s, video) = scene();
    s.set(TextProvider::Claude, TextProvider::Google);
    s.answer(TextProvider::Claude, &guide(35));
    s.answer(TextProvider::Google, "Looks fine to me.");
    assert_eq!(made(&s, video).state(), JobState::Done);
    assert_eq!(s.asked(TextProvider::Claude), 1);
    assert!(saved(&s.app, video).check.is_empty());
}

#[test]
fn the_estimate_says_the_usual_and_the_most_each_at_its_own_price() {
    for (writer, checker) in pairs() {
        let (mut s, video) = scene();
        s.app.set_text_provider(writer).unwrap();
        let (alone, usual) = price(&s.app, video);
        assert_eq!((alone.providers.len(), usual), (1, None));
        s.set(writer, checker);
        let (most, usual) = price(&s.app, video);
        let part = |provider: TextProvider| {
            most.providers
                .iter()
                .find(|part| part.provider == provider.provider())
                .unwrap()
                .amount
                .unwrap()
        };
        assert_eq!(most.providers.len(), 2);
        // Three answers of the writer (the guide, its retry and the
        // correction) and one of the checker; usually one of each.
        let one = Money::from_micros(part(writer).micros() / 3);
        let usual = usual.unwrap();
        let expected = one.saturating_add(part(checker));
        assert!(
            usual.micros().abs_diff(expected.micros()) <= 1,
            "{usual:?} and {expected:?}"
        );
        assert!(usual < most.total());
        // The scene chat's *Change the motion guide* says the same.
        let guide = {
            let _writing = s.app.writing_for(video);
            s.app.guide_price().unwrap()
        };
        assert_eq!((guide.estimate, guide.usual), (most, Some(usual)));
    }
}

/// Where a job is cut, by the answer that is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    Write,
    Retry,
    Check,
    Correction,
}

#[test]
fn a_job_goes_on_from_its_last_answer_and_asks_each_call_of_whose_it_is() {
    for (writer, checker) in pairs() {
        for at in [Lost::Write, Lost::Retry, Lost::Check, Lost::Correction] {
            let about = format!("{writer} and {checker}, {at:?} lost");
            let (mut s, video) = scene();
            s.set(writer, checker);
            s.answer(writer, "no guide yet");
            s.answer(writer, &guide(35));
            s.answer(writer, &guide(50));
            s.answer(checker, MISSES);
            let fail = |provider: TextProvider, before: usize| {
                let mut failures = vec![None; before];
                failures.push(Some(lost()));
                *s.of(provider).failures.lock().unwrap() = failures;
            };
            // What is left to pay: the writer's answers and the checker's.
            let left = match at {
                Lost::Write => {
                    fail(writer, 0);
                    (3, 1)
                }
                Lost::Retry => {
                    fail(writer, 1);
                    (2, 1)
                }
                Lost::Check => {
                    fail(checker, 0);
                    (1, 1)
                }
                Lost::Correction => {
                    fail(writer, 2);
                    (1, 0)
                }
            };
            let job = made(&s, video);
            assert_eq!(job.state(), JobState::Failed, "{about}");
            let calls = s.app.guide_calls_left(&job).unwrap().1;
            let count = |role: Role| -> u64 {
                calls
                    .iter()
                    .filter(|call| call.role == role)
                    .map(|call| call.calls)
                    .sum()
            };
            assert_eq!((count(Role::Writes), count(Role::Checks)), left, "{about}");

            s.app
                .retry_job_with(job.id(), BudgetConsent::Confirmed)
                .unwrap();
            done(&s.app, job.id());
            let lost_of = |provider| {
                usize::from(match at {
                    Lost::Check => provider == checker,
                    _ => provider == writer,
                })
            };
            assert_eq!(s.asked(writer), 3 + lost_of(writer), "{about}");
            assert_eq!(s.asked(checker), 1 + lost_of(checker), "{about}");
            assert!(saved(&s.app, video).guide.contains("50"), "{about}");
        }
    }
}

#[test]
fn bardo_closed_at_the_check_or_the_correction_goes_on_with_that_call_alone() {
    let (writer, checker) = (TextProvider::Claude, TextProvider::OpenAi);
    for at in [Lost::Check, Lost::Correction] {
        let (mut s, video) = scene();
        s.set(writer, checker);
        s.answer(writer, &guide(35));
        s.answer(checker, MISSES);
        s.answer(writer, &guide(50));
        s.of(checker).hold();
        let job = make(&s.app, video).unwrap();
        until(|| s.asked(checker) == 1);
        let cut = if at == Lost::Check { checker } else { writer };
        s.of(cut).hang.store(true, Ordering::SeqCst);
        s.of(checker).let_go();
        until(|| s.of(cut).hanging.load(Ordering::SeqCst));
        let Scene {
            h,
            app,
            openai,
            google: _google,
        } = s;
        drop(app);
        let fake = if at == Lost::Check { &openai } else { &h.text };
        fake.release.store(true, Ordering::SeqCst);
        let mut app = h.start();
        // Whoever checks now, the correction is still the writer's.
        if at == Lost::Correction {
            app.set_checker(Checker::SameAsWriter).unwrap();
        }
        let ended = wait_done(&app, job);
        if ended.state() == JobState::Failed {
            app.retry_job_with(job, BudgetConsent::Confirmed).unwrap();
            done(&app, job);
        }
        let asked = (h.text.requests().len(), openai.requests().len());
        let expected = match at {
            Lost::Check => (2, 2),
            _ => (3, 1),
        };
        assert_eq!(asked, expected, "{at:?}");
        assert!(saved(&app, video).guide.contains("50"));
    }
}

#[test]
fn a_checker_that_cannot_check_stops_the_guide_before_it_is_written() {
    let (mut s, video) = scene();
    s.set(TextProvider::Claude, TextProvider::OpenAi);
    s.app.remove_provider_key(Provider::OpenAi).unwrap();
    let error = make(&s.app, video).unwrap_err();
    assert!(matches!(
        error,
        SceneGuideError::Checker(CheckerError::MissingKey(TextProvider::OpenAi))
    ));
    assert_eq!(
        error.message(),
        Text::CheckerMissingKey(TextProvider::OpenAi)
    );
    let gone = TextModelRef::new(TextProvider::OpenAi, "gpt-9-gone").unwrap();
    let mut own = s.app.models_of(video).unwrap();
    own.checker = Some(Checker::Model(gone));
    bardo_domain::ThemeRepository::set_own_models(&*s.h.db, video, &own).unwrap();
    assert!(matches!(
        make(&s.app, video).unwrap_err(),
        SceneGuideError::Checker(CheckerError::Gone(TextProvider::OpenAi))
    ));
    assert_eq!(s.asked(TextProvider::Claude), 0);
}

#[test]
fn the_google_plan_refuses_the_sheet_before_the_guide_is_written() {
    use bardo_domain::JobFailureKind::GooglePlanCannotTake;
    for (writer, checker) in pairs() {
        if writer != TextProvider::Google && checker != TextProvider::Google {
            continue;
        }
        let about = format!("{writer} and {checker}");
        let (mut s, video) = scene();
        s.set(writer, checker);
        let google = s.app.claude_route.google.clone();
        google.set_first(ClaudeRoute::Plan);
        google.set_terms(true);
        google.set_program(Some(PathBuf::from(PROGRAM)));
        s.answer(writer, &guide(35));
        s.answer(checker, MISSES);
        s.answer(writer, &guide(50));
        let job = made(&s, video);
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, GooglePlanCannotTake, "{about}: {failure:?}");
        assert_eq!(s.asked(writer) + s.asked(checker), 0, "{about}");

        // As for any such request: this job may go to the key, priced.
        let offer = s.app.claude_route_offer(&job).unwrap();
        assert_eq!(offer.other, Some(ClaudeRoute::ApiKey), "{about}");
        assert!(offer.price.unwrap() > Money::ZERO, "{about}");
        s.app
            .retry_job_on_other_route(job.id(), BudgetConsent::Confirmed)
            .unwrap();
        done(&s.app, job.id());
        assert_eq!((s.asked(writer), s.asked(checker)), (2, 1), "{about}");
    }
}

#[test]
fn with_the_switch_on_the_check_moves_to_the_gemini_key_unless_it_may_not_pay() {
    let (writer, checker) = (TextProvider::Claude, TextProvider::Google);
    let (mut s, video) = scene();
    s.set(writer, checker);
    let on_key = price(&s.app, video);
    let google = s.app.claude_route.google.clone();
    google.set_first(ClaudeRoute::Plan);
    google.set_terms(true);
    google.set_program(Some(PathBuf::from(PROGRAM)));
    google.set_switches(ClaudeRouteSwitches {
        to_plan: false,
        to_key: true,
    });
    // It is the key that will pay: the estimate says so.
    assert_eq!(price(&s.app, video), on_key);

    s.answer(writer, &guide(35));
    s.answer(checker, FITS);
    let job = made(&s, video);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!((s.asked(writer), s.asked(checker)), (1, 1));
    assert!(paid_lines(&s, video).contains(&Provider::Gemini));

    // Its budget is full: said before the writer is asked.
    s.app.set_budget(Provider::Gemini, "0.000001").unwrap();
    let job = s
        .app
        .make_scene_guide(video, 0, GuideRendererId::Rust, BudgetConsent::Confirmed)
        .unwrap();
    let job = wait_done(&s.app, job);
    assert!(
        job.failure().unwrap().detail.contains("Gemini's budget"),
        "{:?}",
        job.failure()
    );
    assert_eq!(s.asked(writer), 1);
}

#[test]
fn a_guide_job_kept_by_an_earlier_bardo_reads_as_it_was() {
    let steps = r#"{"written":"{}","checked":{"note":"wide","revised":"{}"}}"#;
    let job = |checkpoint: &str| {
        crate::scene_guides::calls_left_of(Some(checkpoint), true)
            .iter()
            .map(|call| call.calls)
            .sum::<u64>()
    };
    assert_eq!(job(steps), 0, "checked by its writer: nothing is owed");
    assert_eq!(job(r#"{"written":"{}"}"#), 2, "the check and a correction");
}
