//! Writing a script again with what the user says should change (#854).

use bardo_domain::{JobState, ProviderFailure, ProviderFailureKind};

use super::*;
use crate::ad_angles::testing::{ad_project, start};
use crate::scenes::tests::{Harness, done, project, wait_done};

const SCRIPT: &str = "The probe launched in 1977. It carried a golden record.";
const NOTE: &str = "Open with the record, and <b>drop</b> the launch.";

fn write(h: &Harness, app: &Bardo, video: &VideoProject, script: &str) {
    h.answer(script.to_owned());
    done(
        app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
}

fn rewrite(app: &Bardo, video: &VideoProject, note: &str) -> Job {
    wait_done(
        app,
        app.rewrite_script(video.id, note, BudgetConsent::Ask)
            .unwrap(),
    )
}

fn last_request(h: &Harness) -> TextRequest {
    h.text.requests().pop().unwrap()
}

fn fail_next(h: &Harness, failing: bool) {
    *h.text.failure.lock().unwrap() =
        failing.then(|| ProviderFailure::new(ProviderFailureKind::Declined, "refused"));
}

#[test]
fn a_note_goes_to_the_writer_with_the_script_as_saved() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    write(&h, &app, &video, "Hello and welcome back.");
    let first = last_request(&h);
    app.edit_script(video.id, SCRIPT).unwrap();

    h.answer("A golden record left Earth.".to_owned());
    let job = rewrite(&app, &video, &format!("  {NOTE}\n"));
    assert_eq!(job.state(), JobState::Done);
    let request = last_request(&h);
    assert_eq!(request.instructions, first.instructions);
    let block = request
        .prompt
        .strip_prefix(&first.prompt)
        .expect("the note comes last, under everything a writing sends");
    assert!(
        block.contains(&format!("<script>\n{SCRIPT}\n</script>")),
        "{block}"
    );
    assert!(
        block.ends_with("<note>\nOpen with the record, and &lt;b>drop&lt;/b> the launch.\n</note>"),
        "{block}"
    );
    assert!(!block.contains("welcome back"), "{block}");

    // The script in use stays until the new one is accepted, which says
    // what it was asked for.
    let view = app.script(video.id).unwrap();
    let script = view.script.unwrap();
    assert_eq!(script.text().as_str(), SCRIPT);
    assert_eq!(
        script.pending().unwrap().text().as_str(),
        "A golden record left Earth."
    );
    assert_eq!(view.pending_note.as_deref(), Some(NOTE));
    assert_eq!(view.unused_note, None);
    app.accept_script(video.id).unwrap();
    assert_eq!(app.script(video.id).unwrap().pending_note, None);
}

#[test]
fn a_blank_note_asks_for_what_regenerating_always_did() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    // With no script yet there is nothing to change either.
    h.answer(SCRIPT.to_owned());
    assert_eq!(rewrite(&app, &video, " \n ").state(), JobState::Done);
    let first = last_request(&h);
    h.answer("Another script.".to_owned());
    assert_eq!(rewrite(&app, &video, "").state(), JobState::Done);
    let again = last_request(&h);
    assert_eq!(
        (again.instructions, again.prompt),
        (first.instructions, first.prompt)
    );
    assert_eq!(app.script(video.id).unwrap().pending_note, None);
}

#[test]
fn a_note_needs_a_script_and_at_most_500_characters() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    assert!(matches!(
        app.rewrite_script(video.id, NOTE, BudgetConsent::Ask),
        Err(ScriptError::NoScript)
    ));
    write(&h, &app, &video, SCRIPT);
    let asked = h.text.requests().len();
    let error = app
        .rewrite_script(video.id, &"a".repeat(501), BudgetConsent::Ask)
        .unwrap_err();
    assert_eq!(error.message(), Text::ScriptNoteTooLong);
    assert_eq!(h.text.requests().len(), asked);
}

#[test]
fn the_price_with_a_note_covers_the_longer_request() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    assert_eq!(app.script(video.id).unwrap().noted_estimate, None);
    write(&h, &app, &video, SCRIPT);
    let amount = |estimate: &SpendEstimate| estimate.providers[0].amount.unwrap();
    let view = app.script(video.id).unwrap();
    let noted = view.noted_estimate.unwrap();
    assert!(amount(&noted) > amount(&view.estimate));

    // It is what the budget question of the longest note says.
    app.set_budget(Provider::Claude, "0.0001").unwrap();
    let Err(ScriptError::OverBudget(asked)) =
        app.rewrite_script(video.id, &"x".repeat(500), BudgetConsent::Ask)
    else {
        panic!("a budget that small asks first");
    };
    assert_eq!(amount(&asked), amount(&noted));
}

#[test]
fn a_note_whose_writing_stopped_is_there_to_send_again() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    write(&h, &app, &video, SCRIPT);
    fail_next(&h, true);
    let failed = rewrite(&app, &video, NOTE);
    assert_eq!(failed.state(), JobState::Failed);
    let view = app.script(video.id).unwrap();
    assert_eq!(view.unused_note, Some((failed.id(), NOTE.to_owned())));
    assert_eq!(view.pending_note, None);
    assert_eq!(view.script.unwrap().pending(), None);

    // Run again, it is used, and stays used once its script is put aside.
    fail_next(&h, false);
    h.answer("A golden record left Earth.".to_owned());
    app.retry_job(failed.id()).unwrap();
    assert_eq!(wait_done(&app, failed.id()).state(), JobState::Done);
    let view = app.script(video.id).unwrap();
    assert_eq!(view.pending_note.as_deref(), Some(NOTE));
    assert_eq!(view.unused_note, None);
    app.reject_script(video.id).unwrap();
    assert_eq!(app.script(video.id).unwrap().unused_note, None);

    // A later writing with no note leaves nothing of an earlier one.
    fail_next(&h, true);
    rewrite(&app, &video, NOTE);
    rewrite(&app, &video, "");
    assert_eq!(app.script(video.id).unwrap().unused_note, None);
}

#[test]
fn an_ads_note_goes_under_its_rules_and_its_new_script_is_checked() {
    let h = Harness::new();
    let app = start(&h);
    let (_, _, video) = ad_project(&h, &app);
    app.confirm_brief(video.id).unwrap();
    write(&h, &app, &video, "This one refills. Get yours.");
    let checks = h.text.check_requests().len();

    h.answer("It refills. Get yours.".to_owned());
    let job = rewrite(&app, &video, "Say it is the best notebook ever.");
    assert_eq!(job.state(), JobState::Done);
    let request = h
        .text
        .requests()
        .into_iter()
        .rev()
        .find(|request| request.prompt.contains("<note>"))
        .unwrap();
    assert!(request.instructions.contains("Rules for every ad."));
    assert!(request.prompt.contains("goes under every rule above"));
    assert_eq!(h.text.check_requests().len(), checks + 1);
    assert_eq!(
        app.script(video.id).unwrap().pending_note.as_deref(),
        Some("Say it is the best notebook ever.")
    );
}

#[test]
fn a_dossiers_entries_stay_above_the_note() {
    let h = Harness::new();
    let app = h.start();
    let video = crate::dossier_check::tests::with_dossier(&app);
    write(&h, &app, &video, SCRIPT);
    h.answer("A golden record left Earth.".to_owned());
    rewrite(&app, &video, "Tell the recall as a fact.");
    let request = h
        .text
        .requests()
        .into_iter()
        .rev()
        .find(|request| request.prompt.contains("<note>"))
        .unwrap();
    let at = |text: &str| request.prompt.find(text).unwrap();
    assert!(at("Some say the probe was recalled in secret.") < at("goes under every rule above"));
}

#[test]
fn a_version_is_adapted_again_with_its_note() {
    let h = Harness::new();
    let app = h.start();
    let (source, _) = h.drawn_project(&app);
    let channel = app
        .create_channel(bardo_domain::ChannelDraft {
            name: "Lost Signals".into(),
            niche: "space history".into(),
            language: bardo_domain::ContentLanguage::English,
            country: bardo_domain::Country::UnitedStates,
            default_persona: app
                .personas()
                .unwrap()
                .into_iter()
                .find(|persona| persona.details.name() == "Documentary Narrator (en-US)")
                .map(|persona| persona.id),
            ..Default::default()
        })
        .unwrap();
    let sentences = app
        .script(source.id)
        .unwrap()
        .script
        .unwrap()
        .text()
        .sentences()
        .len();
    let adapted = |word: &str| {
        let lines: Vec<String> = (1..=sentences).map(|n| format!("{word} {n}.")).collect();
        serde_json::json!({ "title": "Lost", "sentences": lines }).to_string()
    };
    h.answer(adapted("Line"));
    done(
        &app,
        app.make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let version = app.versions(source.id).unwrap().made[0].project.clone();

    fail_next(&h, true);
    let failed = rewrite(&app, &version, NOTE);
    assert_eq!(failed.kind(), JobKind::Localization);
    assert_eq!(
        app.script(version.id).unwrap().unused_note,
        Some((failed.id(), NOTE.to_owned()))
    );
    fail_next(&h, false);
    h.answer(adapted("Record"));
    assert_eq!(rewrite(&app, &version, NOTE).state(), JobState::Done);
    let prompt = last_request(&h).prompt;
    assert!(prompt.contains("adapt the source again"), "{prompt}");
    assert!(prompt.contains("Line 1."), "the adaptation as it was");
    assert!(prompt.ends_with("</note>"), "{prompt}");
    let view = app.script(version.id).unwrap();
    assert_eq!(view.pending_note.as_deref(), Some(NOTE));
    assert!(view.noted_estimate.is_some());
}
