//! What is said of a script's length and of what nobody checked (#853).

use bardo_domain::{Marks, PersonaDraft, VideoFormat, VideoLength};

use super::*;
use crate::dossier_check::tests::with_dossier;
use crate::scenes::tests::{Harness, done, project};
use crate::{BudgetConsent, PicturesConsent};

fn words(n: usize) -> String {
    vec!["word"; n].join(" ")
}

fn scripted(h: &Harness, app: &Bardo, video: &VideoProject, text: String) {
    h.answer(text);
    done(
        app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
}

fn narrated(app: &Bardo, video: &VideoProject) {
    done(
        app,
        app.generate_narration(video.id, PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap(),
    );
}

/// A Short, whatever its channel makes.
fn short(app: &Bardo) -> VideoProject {
    let video = project(app);
    app.set_project_format(video.id, Some(VideoFormat::Short))
        .unwrap()
}

/// The lengths the Script stage and the Narration stage show.
fn lengths(app: &Bardo, video: &VideoProject) -> (ScriptLength, ScriptLength) {
    let view = app.script(video.id).unwrap();
    let text = view.script.unwrap().text().as_str().to_owned();
    (
        view.pace.of(&text),
        app.narration(video.id).unwrap().length.unwrap(),
    )
}

#[test]
fn a_script_reads_short_on_target_or_long_on_both_stages_whatever_the_video_aims_at() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    scripted(&h, &app, &video, words(48));
    let formats = VideoFormat::ALL.map(|format| (format, None));
    let own = VideoLength::ALL.map(|length| (VideoFormat::Short, Some(length)));
    for (format, length) in formats.into_iter().chain(own) {
        app.set_project_format(video.id, Some(format)).unwrap();
        app.set_project_length(video.id, length).unwrap();
        let target = app.script(video.id).unwrap().pace.target;
        let of = |share: f64| (target.to.as_secs_f64() * share * 2.5) as usize;
        for (n, expected) in [(of(0.5), "short"), (of(1.), "near"), (of(1.5), "long")] {
            app.edit_script(video.id, &words(n)).unwrap();
            let (script, narration) = lengths(&app, &video);
            assert_eq!(script, narration, "{format} {length:?}");
            assert_eq!(script.words, n);
            let reads = match script.fit {
                LengthFit::Short(_) => "short",
                LengthFit::Near => "near",
                LengthFit::Long(_) => "long",
            };
            assert_eq!(reads, expected, "{format} {length:?}: {n} words");
            assert_eq!(
                app.script_length_warning(&script).is_some(),
                expected != "near"
            );
        }
    }
}

#[test]
fn a_short_script_says_by_how_much_and_holds_nothing_back() {
    let h = Harness::new();
    let app = h.start();
    let video = short(&app);
    scripted(&h, &app, &video, words(48));
    let (length, _) = lengths(&app, &video);
    assert_eq!(
        app.script_length_text(&length),
        "48 words · about 0:20 · aims at 0:45 to 1:00"
    );
    let warning = app.script_length_warning(&length).unwrap();
    assert!(
        warning.contains("about 0:20, which is 0:25 under") && warning.contains("0:45 to 1:00"),
        "{warning}"
    );
    // The narration is made all the same.
    narrated(&app, &video);
}

#[test]
fn a_recorded_narration_is_measured_until_the_script_changes() {
    let h = Harness::new();
    let app = h.start();
    let video = short(&app);
    scripted(&h, &app, &video, words(48));
    *h.speech.length.lock().unwrap() = Duration::from_secs(50);
    narrated(&app, &video);
    let (script, narration) = lengths(&app, &video);
    assert_eq!(script.fit, LengthFit::Short(Duration::from_secs(25)));
    // A slow narrator made it fit: no warning over a narration that does.
    assert_eq!(narration.runs, Duration::from_secs(50));
    assert_eq!(narration.fit, LengthFit::Near);

    app.edit_script(video.id, &words(50)).unwrap();
    let (script, narration) = lengths(&app, &video);
    assert_eq!(script, narration);
}

#[test]
fn the_narrators_speed_counts_where_the_voices_model_uses_it() {
    let h = Harness::new();
    let mut app = h.start();
    let video = short(&app);
    let persona = app.narrator(&video).unwrap().unwrap();
    let mut draft = PersonaDraft::from(&persona.details);
    draft.presets.speed = 120;
    app.update_persona(persona.id, draft, true).unwrap();
    let pace = |app: &Bardo| app.script(video.id).unwrap().pace;
    assert_eq!(pace(&app).speed, 120);
    assert_eq!(pace(&app).of(&words(150)).runs, Duration::from_secs(50));
    // Eleven v4 has no speed.
    app.set_narration_model(NarrationModel::V4).unwrap();
    assert_eq!(pace(&app).speed, 100);
}

#[test]
fn a_script_nothing_reads_the_statements_of_says_so_before_its_narration() {
    let h = Harness::new();
    let app = h.start();
    let unread = |video: &VideoProject| app.narration(video.id).unwrap().states_unread;

    let bare = project(&app);
    assert!(!unread(&bare), "no script states anything yet");
    scripted(&h, &app, &bare, words(120));
    assert!(unread(&bare));
    // A dossier with nothing confirmed gives no check anything to read.
    app.start_dossier(bare.id, Marks::of(&[Mark::Fact, Mark::Fiction]))
        .unwrap();
    assert!(unread(&bare));

    let fiction = project(&app);
    scripted(&h, &app, &fiction, words(120));
    app.start_dossier(fiction.id, Marks::of(&[Mark::Fiction]))
        .unwrap();
    assert!(!unread(&fiction));

    let backed = with_dossier(&app);
    scripted(&h, &app, &backed, words(120));
    assert!(!unread(&backed));
}

#[test]
fn an_ad_aims_at_its_own_length_and_its_claims_are_read() {
    let h = Harness::new();
    let app = crate::ad_angles::testing::start(&h);
    let (_, _, video) = crate::ad_angles::testing::ad_project(&h, &app);
    let video = app
        .set_project_length(video.id, Some(VideoLength::Seconds15))
        .unwrap();
    assert!(!app.states_unread(&video).unwrap());
    let pace = app.script(video.id).unwrap().pace;
    assert_eq!(pace.target.to, Duration::from_secs(13));
}
