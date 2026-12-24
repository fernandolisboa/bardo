//! The media review (#441): batches of twelve labelled thumbnails with the
//! terms and the confirmed names, reviews kept once, a run resumed without
//! paying a batch twice, the plan and its estimate, the Pixabay rule, the
//! watermark-hidden list, the ranking, the look line and its checks, and
//! the model chosen in Settings › Dossier.

use bardo_domain::{
    BankCode, CandidateState, CostPurpose, EntryDraft, EntryKind, JobState, LookProblem, Mark,
    Marks, PoolError, ProviderFailure, ProviderFailureKind, VideoProject,
};

use super::*;
use crate::media_pool::testing::{FakeBank, result};
use crate::scenes::tests::{Harness, done, project, wait_done};
use bardo_domain::CostRepository as _;

/// A harness with one bank, kept so the test can set its answers.
fn with_bank(code: BankCode) -> (Harness, Arc<FakeBank>) {
    let mut h = Harness::new();
    let bank = Arc::new(FakeBank::new(code));
    h.banks = vec![Arc::clone(&bank) as _];
    (h, bank)
}

/// A video whose dossier searches "moon" and confirms a named event, and
/// whose pool holds `count` candidates found in `bank`.
fn with_pool(
    app: &Bardo,
    bank: &FakeBank,
    count: u32,
    licence: &str,
) -> (VideoProject, DossierEntryId) {
    let video = project(app);
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    app.add_dossier_media_term(video.id, "moon", "the Moon's surface")
        .unwrap();
    let (_, entry) = app
        .add_dossier_entry(
            video.id,
            &EntryDraft {
                mark: Mark::Fact,
                kind: EntryKind::Event,
                name: "Apollo 11".into(),
                when: "1969".into(),
                text: "The first crewed landing on the Moon.".into(),
                address: String::new(),
            },
        )
        .unwrap();
    bank.answer(
        "moon",
        (1..=count).map(|n| result(bank.code, n, licence)).collect(),
    );
    if bank.code == BankCode::Pixabay {
        app.save_bank_key(BankCode::Pixabay, "pixabay-key-12345")
            .unwrap();
    }
    done(app, app.search_media_banks(video.id, &[]).unwrap());
    assert_eq!(
        app.media_pool(video.id).unwrap().shown.len(),
        count as usize
    );
    (video, entry)
}

/// A batch's answer: one review per thumbnail, numbered from 1, each with
/// its fit, illustrating entry 1, with `warnings`.
fn answer(fits: &[u8], warnings: &[&[&str]]) -> String {
    let reviews: Vec<_> = fits
        .iter()
        .enumerate()
        .map(|(at, fit)| {
            serde_json::json!({
                "thumbnail": at + 1,
                "summary": format!("Picture {}", at + 1),
                "look": "1960s colour photo, grainy",
                "fit": fit,
                "reason": "Shows the landing",
                "entries": [1],
                "warnings": warnings.get(at).copied().unwrap_or_default(),
            })
        })
        .collect();
    serde_json::json!({ "reviews": reviews }).to_string()
}

fn review_requests(h: &Harness) -> Vec<TextRequest> {
    h.text
        .requests()
        .into_iter()
        .filter(|request| request.instructions.starts_with("You review pictures"))
        .collect()
}

#[test]
fn a_review_reads_labelled_thumbnails_in_batches_and_keeps_what_it_wrote() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, entry) = with_pool(&app, &bank, 14, "cc-by-4.0");
    let plan = app.media_review_plan(video.id).unwrap().unwrap();
    assert_eq!((plan.candidates, plan.batches, plan.left), (14, 2, 0));
    assert!(plan.estimate.total() > bardo_domain::Money::ZERO);

    h.text.answers.lock().unwrap().extend([
        answer(&[10; 12], &[]),
        answer(&[90, 40], &[&["watermark"], &["logo", "person"]]),
    ]);
    let job = app.review_candidates(video.id, BudgetConsent::Ask).unwrap();
    done(&app, job);

    let requests = review_requests(&h);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].images.len(), 12);
    assert_eq!(requests[1].images.len(), 2);
    assert_eq!(requests[0].images[2].label.as_deref(), Some("Thumbnail 3:"));
    assert_eq!(requests[0].model, bardo_domain::TextModel::Quick);
    assert!(requests[0].instructions.contains("in American English"));
    assert!(requests[0].prompt.contains("- moon: the Moon's surface"));
    assert!(requests[0].prompt.contains("1. Apollo 11"));
    assert!(requests[0].prompt.contains("Thumbnail 1 to Thumbnail 12"));
    // The thumbnails the search kept, as they were kept.
    assert!(
        String::from_utf8_lossy(&requests[0].images[0].bytes).starts_with("thumbnail of https://")
    );
    let costs =
        h.db.recent_costs(app.profile().id, CostPurpose::MediaReview, 10)
            .unwrap();
    assert_eq!(costs.len(), 2, "one record a batch");

    let pool = app.media_pool(video.id).unwrap();
    // The one warned of a watermark is hidden; the best fit leads.
    assert_eq!(pool.watermarked.len(), 1);
    assert_eq!(pool.shown.len(), 13);
    let best = &pool.shown[0];
    let review = best.candidate.review.as_ref().unwrap();
    assert_eq!(review.fit, 40);
    assert_eq!(review.illustrates, vec![entry]);
    assert_eq!(best.illustrates, vec!["Apollo 11".to_owned()]);
    assert_eq!(review.model, bardo_ai::claude::QUICK_MODEL);
    assert_eq!(
        best.candidate.warnings(),
        vec![bardo_domain::Warning::Logo, bardo_domain::Warning::Person]
    );
    assert!(
        pool.shown
            .iter()
            .all(|item| item.candidate.review.is_some())
    );
    assert_eq!(app.media_review_plan(video.id).unwrap(), None);
    assert!(matches!(
        app.review_candidates(video.id, BudgetConsent::Ask),
        Err(MediaReviewError::NothingToReview)
    ));
}

#[test]
fn a_run_taken_up_again_never_pays_for_a_batch_it_holds() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 13, "cc-by-4.0");
    // The first batch answers; the second answers out of shape.
    h.text
        .answers
        .lock()
        .unwrap()
        .extend([answer(&[50; 12], &[]), "not json".to_owned()]);
    let job = app.review_candidates(video.id, BudgetConsent::Ask).unwrap();
    let failed = wait_done(&app, job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(review_requests(&h).len(), 2);
    let reviewed = |app: &Bardo| {
        app.media_pool(video.id)
            .unwrap()
            .shown
            .iter()
            .filter(|item| item.candidate.review.is_some())
            .count()
    };
    assert_eq!(reviewed(&app), 12, "the first batch was kept");

    // What a retry still pays for: the second batch alone.
    let (of, left) = app.media_review_calls_left(&failed).unwrap();
    assert_eq!(of, video.id);
    assert_eq!(left.len(), 1);

    h.text.answers.lock().unwrap().push(answer(&[70], &[]));
    app.retry_job(job).unwrap();
    done(&app, job);
    let requests = review_requests(&h);
    assert_eq!(requests.len(), 3, "only the second batch again");
    assert_eq!(requests[2].images.len(), 1);
    assert_eq!(reviewed(&app), 13);
    assert_eq!(
        h.db.recent_costs(app.profile().id, CostPurpose::MediaReview, 10)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn a_missing_thumbnail_is_fetched_again_and_one_that_cannot_be_had_is_left() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    // The search keeps no thumbnail: the bank did not give them then.
    *bank.thumbnail_failing.lock().unwrap() = Some(bardo_domain::BankError::Gone);
    let (video, _) = with_pool(&app, &bank, 2, "cc-by-4.0");
    assert_eq!(app.media_pool(video.id).unwrap().missing_thumbnails, 2);
    // Still none: nothing is sent, nothing paid, and both wait.
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert!(review_requests(&h).is_empty());
    assert!(
        h.db.recent_costs(app.profile().id, CostPurpose::MediaReview, 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        app.media_review_plan(video.id).unwrap().unwrap().candidates,
        2
    );
    // The bank gives them now: the review fetches and keeps them.
    *bank.thumbnail_failing.lock().unwrap() = None;
    h.text.answers.lock().unwrap().push(answer(&[60, 30], &[]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert_eq!(review_requests(&h)[0].images.len(), 2);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.missing_thumbnails, 0, "kept for the grid too");
    assert!(
        pool.shown
            .iter()
            .all(|item| item.candidate.review.is_some())
    );
}

#[test]
fn a_pixabay_picture_is_approved_once_reviewed_and_never_with_a_logo() {
    let (h, bank) = with_bank(BankCode::Pixabay);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 2, "pixabay");
    let pool = app.media_pool(video.id).unwrap();
    assert!(
        pool.shown
            .iter()
            .all(|item| item.not_approvable == Some(PoolError::NeedsReview))
    );
    let ids: Vec<_> = pool.shown.iter().map(|item| item.candidate.id).collect();
    assert!(matches!(
        app.approve_candidate(video.id, ids[0]),
        Err(MediaPoolError::Pool(PoolError::NeedsReview))
    ));
    h.text
        .answers
        .lock()
        .unwrap()
        .push(answer(&[80, 70], &[&["logo"], &["text"]]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert!(matches!(
        app.approve_candidate(video.id, ids[0]),
        Err(MediaPoolError::Pool(PoolError::WarnedOfLogo))
    ));
    app.approve_candidate(video.id, ids[1]).unwrap();
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].candidate.id, ids[1], "approved first");
    assert_eq!(pool.shown[0].candidate.state, CandidateState::Approved);
    assert_eq!(pool.shown[1].not_approvable, Some(PoolError::WarnedOfLogo));
}

#[test]
fn a_card_that_cannot_be_approved_says_why_where_approve_would_stand() {
    use crate::{Download, Standing, Text};
    let (h, bank) = with_bank(BankCode::Pixabay);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 2, "pixabay");
    let pool = app.media_pool(video.id).unwrap();
    for item in &pool.shown {
        assert_eq!(item.standing(), Standing::Blocked(Text::PoolWaitsReview));
        assert!(
            item.rejectable(),
            "a blocked candidate can still be set aside"
        );
    }
    let ids: Vec<_> = pool.shown.iter().map(|item| item.candidate.id).collect();
    h.text
        .answers
        .lock()
        .unwrap()
        .push(answer(&[80, 70], &[&["logo"], &["text"]]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    let pool = app.media_pool(video.id).unwrap();
    let of = |id| pool.item(id).unwrap().standing();
    assert_eq!(of(ids[0]), Standing::Blocked(Text::PoolWarnedLogoState));
    assert_eq!(of(ids[1]), Standing::Approve);
    // Approved with no download yet: the file's state stands there.
    let mut held = app.pool_candidate(video.id, ids[1]).unwrap();
    held.approve(false).unwrap();
    app.media_pool.update_candidate(&held).unwrap();
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(
        pool.item(ids[1]).unwrap().standing(),
        Standing::File(Download::Wanted)
    );
    assert!(pool.item(ids[1]).unwrap().retryable());
}

#[test]
fn a_rejected_candidate_is_not_paid_for_and_a_second_review_waits_for_the_first() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 3, "cc-by-4.0");
    let ids: Vec<_> = app
        .media_pool(video.id)
        .unwrap()
        .shown
        .iter()
        .map(|item| item.candidate.id)
        .collect();
    app.reject_candidate(video.id, ids[0]).unwrap();
    assert_eq!(
        app.media_review_plan(video.id).unwrap().unwrap().candidates,
        2
    );
    h.text.hold();
    h.text.answers.lock().unwrap().push(answer(&[20, 30], &[]));
    let job = app.review_candidates(video.id, BudgetConsent::Ask).unwrap();
    crate::testing::arriving::wait_until("the review is out", || !review_requests(&h).is_empty());
    assert!(matches!(
        app.review_candidates(video.id, BudgetConsent::Ask),
        Err(MediaReviewError::Reviewing)
    ));
    assert!(app.media_pool(video.id).unwrap().reviewing.is_some());
    h.text.let_go();
    done(&app, job);
    assert_eq!(review_requests(&h)[0].images.len(), 2);
    let pool = app.media_pool(video.id).unwrap();
    assert!(pool.rejected[0].candidate.review.is_none());
    assert!(pool.reviewing.is_none());
}

#[test]
fn a_cancelled_run_still_in_its_call_holds_a_new_one_and_a_run_sends_what_it_priced() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 2, "cc-by-4.0");
    h.text.hold();
    h.text.answers.lock().unwrap().push(answer(&[20, 30], &[]));
    let job = app.review_candidates(video.id, BudgetConsent::Ask).unwrap();
    crate::testing::arriving::wait_until("the review is out", || !review_requests(&h).is_empty());
    // An entry confirmed and a term added after the run was priced.
    app.add_dossier_media_term(video.id, "rover", "a rover on the dunes")
        .unwrap();
    app.add_dossier_entry(
        video.id,
        &EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Event,
            name: "Apollo 12".into(),
            when: "1969".into(),
            text: "The second crewed landing.".into(),
            address: String::new(),
        },
    )
    .unwrap();
    app.cancel_job(job).unwrap();
    assert!(
        matches!(
            app.review_candidates(video.id, BudgetConsent::Ask),
            Err(MediaReviewError::Reviewing)
        ),
        "a cancelled run still in its paid call holds a new one"
    );
    h.text.let_go();
    crate::testing::arriving::wait_until("the cancelled run lets go", || {
        !matches!(
            app.review_candidates(video.id, BudgetConsent::Ask),
            Err(MediaReviewError::Reviewing)
        )
    });
    let first = &review_requests(&h)[0];
    assert!(!first.prompt.contains("rover") && !first.prompt.contains("Apollo 12"));
}

#[test]
fn the_look_line_is_edited_within_its_length_and_marked_when_it_names_someone() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 1, "cc-by-4.0");
    app.add_dossier_entry(
        video.id,
        &EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Person,
            name: "Ada Harwick".into(),
            when: String::new(),
            text: "The mission's flight director.".into(),
            address: String::new(),
        },
    )
    .unwrap();
    let id = app.media_pool(video.id).unwrap().shown[0].candidate.id;
    assert!(matches!(
        app.edit_look_line(video.id, id, "grainy"),
        Err(MediaPoolError::NotReviewed)
    ));
    h.text.answers.lock().unwrap().push(answer(&[60], &[]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert_eq!(
        app.media_pool(video.id).unwrap().shown[0].look_problem,
        None
    );

    app.edit_look_line(
        video.id,
        id,
        "portrait of Ada  Harwick\nhttps://x.example/a",
    )
    .unwrap();
    let item = app.media_pool(video.id).unwrap().shown[0].clone();
    assert_eq!(
        item.candidate.review.as_ref().unwrap().look,
        "portrait of Ada Harwick"
    );
    assert_eq!(
        item.look_problem,
        Some(LookProblem::RealPerson("Ada Harwick".into()))
    );
    app.edit_look_line(video.id, id, "in the manner of Van Gogh")
        .unwrap();
    assert!(matches!(
        app.media_pool(video.id).unwrap().shown[0].look_problem,
        Some(LookProblem::FloorName(_))
    ));
    assert!(matches!(
        app.edit_look_line(video.id, id, &"a".repeat(LOOK_LINE_MAX + 1)),
        Err(MediaPoolError::LookTooLong)
    ));
}

#[test]
fn the_main_model_reads_when_chosen_and_the_estimate_follows_it() {
    let (h, bank) = with_bank(BankCode::Commons);
    let mut app = h.start();
    let (video, _) = with_pool(&app, &bank, 12, "cc-by-4.0");
    assert_eq!(app.media_review_model(), ReviewModel::Quick);
    let quick = app.media_review_plan(video.id).unwrap().unwrap().estimate;
    app.set_media_review_model(ReviewModel::Main).unwrap();
    let main = app.media_review_plan(video.id).unwrap().unwrap().estimate;
    assert!(main.total() > quick.total());
    h.text.answers.lock().unwrap().push(answer(&[5; 12], &[]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert_eq!(review_requests(&h)[0].model, bardo_domain::TextModel::Main);
    let records =
        h.db.recent_costs(app.profile().id, CostPurpose::MediaReview, 10)
            .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].model, "claude-fake", "the main model answered");
}

#[test]
fn a_review_needs_a_claude_key_and_answers_a_lost_call_without_sending_it_again() {
    let (h, bank) = with_bank(BankCode::Commons);
    let app = h.start();
    let (video, _) = with_pool(&app, &bank, 1, "cc-by-4.0");
    h.text
        .failures
        .lock()
        .unwrap()
        .push(Some(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "cut",
        )));
    let job = app.review_candidates(video.id, BudgetConsent::Ask).unwrap();
    assert_eq!(wait_done(&app, job).state(), JobState::Failed);
    assert_eq!(review_requests(&h).len(), 1, "not sent again by itself");
    assert_eq!(
        h.db.recent_costs(app.profile().id, CostPurpose::MediaReview, 10)
            .unwrap()
            .len(),
        1,
        "a lost answer is recorded"
    );
    let mut app = app;
    app.remove_provider_key(bardo_domain::Provider::Claude)
        .unwrap();
    assert!(matches!(
        app.review_candidates(video.id, BudgetConsent::Ask),
        Err(MediaReviewError::MissingKey)
    ));
}

#[test]
fn a_batch_is_priced_at_the_most_its_request_can_use() {
    let brief = ReviewBrief {
        terms: vec![("moon".into(), "the Moon's surface".into())],
        names: vec![(DossierEntryId::new(), "Apollo 11".into())],
    };
    let call = brief.call(ReviewModel::Quick, UiLanguage::PtBr, REVIEW_BATCH);
    assert_eq!(call.model, bardo_ai::claude::QUICK_MODEL);
    assert_eq!(call.purpose, CostPurpose::MediaReview);
    let most = call.ceiling.unwrap();
    let request = brief.request(
        ReviewModel::Quick,
        UiLanguage::PtBr,
        vec![vec![0xFF; 4]; REVIEW_BATCH],
    );
    // All the room the request gives its answer, thought included.
    assert_eq!(
        most.output_tokens,
        u64::from(bardo_ai::claude::max_tokens(
            request.effort,
            request.answer_tokens
        ))
    );
    // Every thumbnail at its largest, and every character of the text.
    let labels: usize = request
        .images
        .iter()
        .map(|image| image.label.as_ref().unwrap().len())
        .sum();
    let chars = request.instructions.chars().count() + request.prompt.chars().count() + labels;
    assert!(
        most.input_tokens
            >= REVIEW_BATCH as u64 * THUMBNAIL_TOKENS_MAX
                + (chars as u64).div_ceil(crate::costs::CHARS_PER_TOKEN)
    );
    assert!(request.instructions.contains("in Brazilian Portuguese"));
    assert_eq!(request.effort, TextEffort::Lowest);
}

#[test]
fn a_review_writes_its_summary_and_reason_in_the_interfaces_language_and_its_look_in_english() {
    let brief = ReviewBrief {
        terms: vec![("moon".into(), "the Moon's surface".into())],
        names: Vec::new(),
    };
    for (language, name) in [
        (UiLanguage::PtBr, "Brazilian Portuguese"),
        (UiLanguage::EnUs, "American English"),
    ] {
        let request = brief.request(ReviewModel::Quick, language, vec![vec![0xFF; 4]]);
        let instructions = &request.instructions;
        assert!(
            instructions.contains(&format!(
                "summary: what it shows, in at most 200 characters, in {name}."
            )),
            "{instructions}"
        );
        assert!(instructions.contains(&format!(
            "reason: why, in at most 200 characters, in {name}."
        )));
        // The look line goes into drawing prompts, which are English.
        assert!(instructions.contains("look: one sentence in English"));
        assert!(!instructions.contains("{language}"));
    }
}

#[test]
fn the_checkers_provider_reads_the_thumbnails_and_says_so() {
    use bardo_domain::{Checker, Provider, TextModelRef, TextProvider};
    let (mut h, bank) = with_bank(BankCode::Commons);
    let sol = "gpt-6.2-sol";
    let checker = Arc::new(crate::testing::FakeTextGenerator::answering_as(
        Provider::OpenAi,
        sol,
    ));
    h.writers.push(crate::text_choice::TextWriter {
        provider: TextProvider::OpenAi,
        main_model: sol,
        generator: Arc::clone(&checker) as _,
    });
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, "sk-proj-test-review-0001")
        .unwrap();
    app.set_checker(Checker::Model(
        TextModelRef::new(TextProvider::OpenAi, sol).unwrap(),
    ))
    .unwrap();
    app.set_media_review_model(ReviewModel::Main).unwrap();
    let (video, _) = with_pool(&app, &bank, 1, "cc-by-4.0");
    let plan = app.media_review_plan(video.id).unwrap().unwrap();
    assert_eq!(plan.estimate.providers.len(), 1);
    assert_eq!(plan.estimate.providers[0].provider, Provider::OpenAi);

    checker.answers.lock().unwrap().push(answer(&[70], &[]));
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert!(review_requests(&h).is_empty(), "nothing goes to the writer");
    assert_eq!(checker.requests().len(), 1);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].candidate.review.as_ref().unwrap().model, sol);
    let costs = h.db.project_costs(video.id).unwrap();
    assert_eq!(costs.len(), 1);
    assert_eq!(
        (costs[0].provider, costs[0].model.as_str()),
        (Provider::OpenAi, sol)
    );

    app.remove_provider_key(Provider::OpenAi).unwrap();
    bank.answer("moon", vec![result(bank.code, 2, "cc-by-4.0")]);
    done(&app, app.search_media_banks(video.id, &[]).unwrap());
    let refused = app
        .review_candidates(video.id, BudgetConsent::Ask)
        .unwrap_err();
    assert!(
        matches!(
            refused,
            MediaReviewError::Checker(crate::CheckerError::MissingKey(TextProvider::OpenAi))
        ),
        "{refused:?}"
    );
}
