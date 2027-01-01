//! The review of a narration (#795): what it sends, what it keeps, and
//! what it says.

use bardo_domain::{
    ChannelDraft, CostRecord, CostRepository, FindingKind, JobState, ProviderFailure,
    ProviderFailureKind,
};

use super::*;
use crate::PicturesConsent;
use crate::narration_import::Recording;
use crate::narration_import::tests::{import, silent_wav, user_file};
use crate::narrations::tests::{Harness, SCRIPT, narrate, project, wait_done, with_google_voice};

/// [`SCRIPT`] with its number in words, a word replaced and its end gone.
const HEARD: &str = "Era uma vez, em mil novecentos e sessenta e nove, uma nave. Ela partiu";

const STEP: Duration = Duration::from_millis(100);

fn check_of(app: &Bardo, video: VideoProjectId) -> NarrationCheck {
    app.narration(video).unwrap().check.unwrap()
}

fn check_now(app: &Bardo, video: VideoProjectId) -> Job {
    let id = app.check_narration(video, BudgetConsent::Ask).unwrap();
    wait_done(app, id)
}

fn kinds(check: &NarrationCheck) -> Vec<Option<FindingKind>> {
    let review = check.review.as_ref().unwrap();
    review.open.iter().map(|finding| finding.kind).collect()
}

fn paid(h: &Harness, video: VideoProjectId) -> Vec<CostRecord> {
    let costs = h.db.project_costs(video).unwrap();
    costs
        .into_iter()
        .filter(|cost| cost.purpose == CostPurpose::NarrationReview)
        .collect()
}

/// Its channel has every narration reviewed by itself.
fn switch_on(app: &Bardo, video: &VideoProject) {
    let channel = app.channels.get(video.channel.unwrap()).unwrap().unwrap();
    let mut draft = ChannelDraft::from(&channel.details);
    draft.reviews = draft.reviews.with(ReviewKind::Narration, true);
    app.update_channel(channel.id, draft).unwrap();
}

fn review_jobs(app: &Bardo) -> Vec<Job> {
    app.jobs()
        .into_iter()
        .filter(|job| job.kind() == bardo_domain::JobKind::ContentReview)
        .collect()
}

/// Imports `seconds` of a recording as the video's narration.
fn recorded(app: &Bardo, video: &VideoProject, seconds: u32) -> Job {
    let dir = tempfile::tempdir().unwrap();
    let recording = Recording::open(&user_file(&dir, "take.wav", &silent_wav(seconds))).unwrap();
    import(app, video.id, &recording)
}

#[test]
fn a_google_narrations_review_sends_nothing() {
    let h = Harness::new();
    h.google_transcriber.hears(
        "Era uma vez, em 1969, uma nave. Ela partiu e nunca voltou.",
        STEP,
    );
    let mut app = h.start();
    let video = project(&app);
    with_google_voice(&mut app);
    let narration = narrate(&app, &video);
    let asked = h.google_transcriber.requests.lock().unwrap().len();
    let costs = h.db.project_costs(video.id).unwrap().len();
    assert_eq!(check_of(&app, video.id).hearing, None);
    // Not even a key is asked for.
    app.remove_provider_key(Provider::Gemini).unwrap();
    app.remove_provider_key(Provider::ElevenLabs).unwrap();

    assert_eq!(check_now(&app, video.id).state(), JobState::Done);

    let check = check_of(&app, video.id);
    let review = check.review.as_ref().unwrap();
    assert_eq!(kinds(&check), [Some(FindingKind::SaidOtherwise)]);
    let finding = &review.open[0];
    assert_eq!(finding.what, "sonda.");
    assert_eq!(
        finding.sentence.as_ref().unwrap().1,
        "Era uma vez, em 1969, uma sonda."
    );
    let heard = finding.heard.as_ref().unwrap();
    assert_eq!((heard.from, heard.words.as_str()), (STEP * 6, "nave."));
    assert_eq!(review.model, bardo_ai::gemini_transcribe::MODEL);
    assert_eq!(
        h.google_transcriber.requests.lock().unwrap().len(),
        asked,
        "nothing more is heard"
    );
    assert!(h.transcriber.requests.lock().unwrap().is_empty());
    assert_eq!(h.db.project_costs(video.id).unwrap().len(), costs);
    // The narration is what it was.
    assert_eq!(app.narration(video.id).unwrap().narration, Some(narration));
}

#[test]
fn an_imported_narration_is_heard_once_at_the_price_of_its_length() {
    let h = Harness::new();
    h.transcriber.hears(HEARD, STEP);
    let app = h.start();
    let video = project(&app);
    recorded(&app, &video, 90);
    let hearing = check_of(&app, video.id).hearing.unwrap();
    assert_eq!(hearing.provider, Provider::ElevenLabs);

    assert_eq!(check_now(&app, video.id).state(), JobState::Done);

    let check = check_of(&app, video.id);
    assert_eq!(
        kinds(&check),
        [
            Some(FindingKind::SaidOtherwise),
            Some(FindingKind::SentenceCut)
        ]
    );
    assert_eq!(check.hearing, None, "what was heard is kept");
    let costs = paid(&h, video.id);
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].usage, Metered::audio_seconds(90));
    assert_eq!(costs[0].cost.amount(), hearing.estimate.total());
    assert_eq!(
        *h.transcriber.requests.lock().unwrap(),
        [("0 90000".len(), Some("pt".to_owned()))]
    );

    // Compared again, for free.
    check_now(&app, video.id);
    assert_eq!(h.transcriber.requests.lock().unwrap().len(), 1);
    assert_eq!(paid(&h, video.id).len(), 1);
}

#[test]
fn a_long_narration_is_heard_in_parts_and_each_is_kept() {
    let h = Harness::new();
    h.google_transcriber.hears(SCRIPT, STEP);
    let mut app = h.start();
    let video = project(&app);
    with_google_voice(&mut app);
    app.set_transcription_provider(TranscriptionProvider::Google)
        .unwrap();
    // Google's stand-in takes 870 seconds at once, and the pause is ten
    // seconds before that.
    recorded(&app, &video, 1_000);
    *h.google_transcriber.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "not this one",
    ));
    *h.google_transcriber.fails_from.lock().unwrap() = 1;
    let job = check_now(&app, video.id);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(check_of(&app, video.id).review, None);
    assert_eq!(
        job.progress().permille(),
        817,
        "cutting the next part's sound puts nothing back"
    );
    assert_eq!(paid(&h, video.id)[0].usage, Metered::audio_seconds(860));
    let left = app.narration_review_left(&ReviewPayload::of(&job).unwrap(), video.id);
    assert_eq!(left.unwrap()[0].audio_seconds, Some(140));

    *h.google_transcriber.failure.lock().unwrap() = None;
    app.retry_job(job.id()).unwrap();
    assert_eq!(wait_done(&app, job.id()).state(), JobState::Done);
    let seconds: Vec<u64> = paid(&h, video.id)
        .iter()
        .map(|cost| cost.usage.audio_seconds)
        .collect();
    assert_eq!(seconds.iter().sum::<u64>(), 1_000, "no second paid twice");
    let narration = app.narration(video.id).unwrap().narration.unwrap();
    let heard = heard_of(&*h.files, video.id, &narration.audio_file);
    let ends: Vec<u64> = heard.parts.iter().map(|part| part.end.as_secs()).collect();
    assert_eq!(ends, [860, 1_000]);
    let first = SCRIPT.split_whitespace().count();
    assert_eq!(heard.words()[first].start, Duration::from_secs(860));
}

#[test]
fn another_narration_makes_the_review_out_of_date_and_another_script_does_not() {
    let h = Harness::new();
    h.transcriber.hears(HEARD, STEP);
    let app = h.start();
    let video = project(&app);
    let first = narrate(&app, &video);
    check_now(&app, video.id);
    let kept = heard_file(&first.audio_file);
    assert!(h.files.exists(video.id, &kept));

    // The script changed: the review compared it with the text it read.
    app.edit_script(video.id, "Outra coisa.").unwrap();
    let view = app.narration(video.id).unwrap();
    assert!(view.stale);
    let review = view.check.unwrap().review.unwrap();
    assert!(!review.outdated);
    assert_eq!(
        review.open[0].sentence.as_ref().unwrap().1,
        "Era uma vez, em 1969, uma sonda."
    );

    narrate(&app, &video);
    let check = check_of(&app, video.id);
    assert!(check.review.unwrap().outdated);
    assert_eq!(check.job, None, "it was about the one before");
    assert!(check.hearing.is_some());
    assert!(!h.files.exists(video.id, &kept), "it went with its audio");
    assert_eq!(app.open_narration_findings(video.id).unwrap(), 0);
}

#[test]
fn a_review_follows_a_narration_by_itself_and_joins_its_estimate() {
    let h = Harness::new();
    h.transcriber.hears(SCRIPT, STEP);
    let mut app = h.start();
    let video = project(&app);
    let without = app.narration(video.id).unwrap().estimate.unwrap();
    narrate(&app, &video);
    assert!(!app.start_due_reviews(), "off unless switched on");

    switch_on(&app, &video);
    let view = app.narration(video.id).unwrap();
    assert!(view.check_follows);
    assert!(view.estimate.unwrap().total() > without.total());
    let narration = narrate(&app, &video);
    assert!(app.start_due_reviews());
    let job = wait_done(&app, review_jobs(&app)[0].id());
    assert_eq!(job.state(), JobState::Done);
    let check = check_of(&app, video.id);
    assert_eq!(kinds(&check), []);
    assert!(narration.job.is_some());
    assert!(!app.start_due_reviews(), "once");

    // Without the key that hears, the narration is made and the review says
    // why it did not start.
    app.save_provider_key(Provider::Gemini, "AIzaSyBardoTestKey00000000000000000000")
        .unwrap();
    app.set_transcription_provider(TranscriptionProvider::Google)
        .unwrap();
    app.remove_provider_key(Provider::Gemini).unwrap();
    assert!(!app.narration(video.id).unwrap().check_follows);
    narrate(&app, &video);
    app.start_due_reviews();
    assert_eq!(review_jobs(&app).len(), 1);
    assert_eq!(check_of(&app, video.id).held, Some(ReviewHeld::NoKey));
    assert!(matches!(
        app.check_narration(video.id, BudgetConsent::Ask),
        Err(NarrationError::MissingTranscriptionKey(
            TranscriptionProvider::Google
        ))
    ));
}

#[test]
fn a_google_voices_review_follows_for_free() {
    let h = Harness::new();
    h.google_transcriber.hears(SCRIPT, STEP);
    let mut app = h.start();
    let video = project(&app);
    with_google_voice(&mut app);
    let without = app.narration(video.id).unwrap().estimate;
    switch_on(&app, &video);
    assert_eq!(app.narration(video.id).unwrap().estimate, without);
    narrate(&app, &video);
    // What hears an audio nobody heard has no key: this one was heard.
    app.remove_provider_key(Provider::ElevenLabs).unwrap();
    assert!(app.start_due_reviews());
    let job = wait_done(&app, review_jobs(&app)[0].id());
    assert_eq!(job.state(), JobState::Done);
    assert!(paid(&h, video.id).is_empty());
}

#[test]
fn an_import_estimate_holds_the_review_and_its_budget_is_asked_about() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    let dir = tempfile::tempdir().unwrap();
    let recording = Recording::open(&user_file(&dir, "take.wav", &silent_wav(3_600))).unwrap();
    let without = app.import_estimate(video.id, &recording).unwrap().total();
    switch_on(&app, &video);
    let with = app.import_estimate(video.id, &recording).unwrap().total();
    assert!(with > without);
    import(&app, video.id, &recording);
    app.set_budget(Provider::ElevenLabs, "0.21").unwrap();
    app.start_due_reviews();
    assert_eq!(check_of(&app, video.id).held, Some(ReviewHeld::Budget));
    assert!(matches!(
        app.check_narration(video.id, BudgetConsent::Ask),
        Err(NarrationError::OverBudget(_))
    ));
    assert!(matches!(
        app.import_narration(
            video.id,
            &recording,
            PicturesConsent::Ask,
            BudgetConsent::Ask
        ),
        Err(NarrationError::OverBudget(_))
    ));
    h.transcriber.hears(SCRIPT, STEP);
    let id = app
        .check_narration(video.id, BudgetConsent::Confirmed)
        .unwrap();
    assert_eq!(wait_done(&app, id).state(), JobState::Done);
    assert_eq!(check_of(&app, video.id).held, None);
}

#[test]
fn a_dismissed_finding_goes_aside_and_a_billed_failure_waits_for_the_user() {
    let h = Harness::new();
    h.transcriber.hears(HEARD, STEP);
    let app = h.start();
    let video = project(&app);
    assert!(matches!(
        app.check_narration(video.id, BudgetConsent::Ask),
        Err(NarrationError::NoNarration)
    ));
    narrate(&app, &video);
    *h.transcriber.failure.lock().unwrap() = Some(
        ProviderFailure::new(ProviderFailureKind::ProviderDown, "gone")
            .billed("scribe_v3".to_owned(), Metered::audio_seconds(1)),
    );
    assert_eq!(check_now(&app, video.id).state(), JobState::Failed);
    assert_eq!(h.transcriber.requests.lock().unwrap().len(), 1, "sent once");
    *h.transcriber.failure.lock().unwrap() = None;
    check_now(&app, video.id);
    let review = check_of(&app, video.id).review.unwrap();
    let open = review.open.len();
    assert!(
        app.dismiss_narration_finding(video.id, review.reviewed_at, 0, true)
            .unwrap()
    );
    let review = check_of(&app, video.id).review.unwrap();
    assert_eq!((review.open.len(), review.dismissed.len()), (open - 1, 1));
    assert_eq!(app.open_narration_findings(video.id).unwrap(), open - 1);
}

#[test]
fn a_player_starts_a_moment_before_what_it_is_asked_for() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    narrate(&app, &video);
    let mut player = app.play_narration(video.id).unwrap();
    player.play_at(Duration::from_millis(400)).unwrap();
    assert!(player.is_playing());
    assert_eq!(player.position(), Duration::ZERO);
    assert_eq!(
        h.audio.state.lock().unwrap().position,
        Duration::ZERO,
        "never before the start"
    );
}
