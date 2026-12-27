use bardo_domain::{
    CostPurpose, CostRepository, JobState, Network, Provider, ProviderFailure, ProviderFailureKind,
    TemplateKind, TextFormat, VideoFormat, VideoMetadataDraft,
};

use crate::ExportView;
use crate::costs::BudgetConsent;
use crate::export::tests::{Setup, rendered, rendered_with, target};
use crate::scenes::tests::{done, wait_done};

const TYPESAFE_KEY: &str = "ts-test-key-0001-abcdef";

const TITLES: [&str; 3] = [
    "The probe nobody found",
    "Where did the lost probe go?",
    "A probe went silent in 1977",
];

fn answer(others: &[&str]) -> String {
    serde_json::json!({ "posts": [
        { "network": "youtube", "title": TITLES[0], "other_titles": others,
          "description": "It went silent.", "tags": ["nasa"] },
        { "network": "tiktok", "title": "", "other_titles": [],
          "description": "The probe nobody found.", "tags": ["space"] },
        { "network": "kick", "title": "The lost probe", "other_titles": ["Another"],
          "description": "", "tags": ["space"] },
    ] })
    .to_string()
}

fn with_engine() -> Setup {
    let mut s = rendered();
    s.app
        .save_provider_key(Provider::TypeSafe, TYPESAFE_KEY)
        .unwrap();
    s
}

fn write(s: &Setup, answer: String) -> ExportView {
    s.h.text.answers.lock().unwrap().push(answer);
    done(
        &s.app,
        s.app
            .generate_metadata(s.project.id, BudgetConsent::Ask)
            .unwrap(),
    );
    s.app.export_view(s.project.id).unwrap()
}

fn title(view: &ExportView) -> &str {
    let youtube = target(view, Network::YouTube);
    youtube.metadata.as_ref().unwrap().title()
}

fn titles(view: &ExportView) -> &[String] {
    let youtube = target(view, Network::YouTube);
    youtube.metadata.as_ref().unwrap().titles()
}

fn wait_until(what: &str, is: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !is() {
        assert!(
            started.elapsed().as_secs() < 30,
            "timed out waiting for {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn picks(s: &Setup) -> usize {
    s.h.db
        .recent_costs(s.app.profile().id, CostPurpose::TitlePick, 10)
        .unwrap()
        .len()
}

#[test]
fn the_engine_picks_the_title_and_the_others_stay_to_pick_from() {
    let s = with_engine();
    *s.h.decisions.choice.lock().unwrap() = "Where did".into();
    let asked = s.h.decisions.calls().len();
    let view = write(&s, answer(&TITLES[1..]));
    assert_eq!(title(&view), TITLES[1]);
    assert_eq!(titles(&view), TITLES);
    let youtube = target(&view, Network::YouTube).metadata.clone().unwrap();
    assert!(!youtube.is_edited(), "writing again asks about nothing");

    // Three titles were asked for, in a field the answer must have.
    let request = s.h.text.requests().pop().unwrap();
    assert!(request.instructions.contains("three titles"));
    let TextFormat::Json { schema } = &request.format else {
        panic!("not JSON");
    };
    assert!(schema.contains("other_titles"));

    // The engine read the audience and the script, and chose among the
    // titles.
    let calls = s.h.decisions.calls();
    assert_eq!(calls.len(), asked + 1);
    let (state, questions) = calls.last().unwrap();
    let script = s.app.script(s.project.id).unwrap().script.unwrap();
    assert!(state.contains(script.text().as_str()), "{state}");
    assert!(state.contains("Audience: "), "{state}");
    assert!(format!("{questions:?}").contains(TITLES[2]));
    assert_eq!(picks(&s), 1);

    // Typing another keeps the three, and writing again replaces them.
    s.app
        .edit_metadata(
            s.project.id,
            Network::YouTube,
            VideoMetadataDraft {
                title: "Mine".into(),
                ..youtube.draft()
            },
        )
        .unwrap();
    let view = s.app.export_view(s.project.id).unwrap();
    assert_eq!(
        (title(&view), titles(&view)),
        ("Mine", &TITLES.map(str::to_owned)[..])
    );
    let view = write(&s, answer(&["A second road", "A third road"]));
    assert_eq!(titles(&view), [TITLES[0], "A second road", "A third road"]);
}

#[test]
fn without_a_pick_the_first_title_stands_and_nothing_stops() {
    let failures = [
        ProviderFailureKind::Rejected,
        ProviderFailureKind::Unexpected,
        ProviderFailureKind::AnswerLost,
    ];
    let s = with_engine();
    *s.h.decisions.choice.lock().unwrap() = "Where did".into();
    for kind in failures {
        *s.h.decisions.failure.lock().unwrap() = Some(ProviderFailure::new(kind, "no"));
        let view = write(&s, answer(&TITLES[1..]));
        assert_eq!(title(&view), TITLES[0], "{kind:?}");
        assert_eq!(titles(&view), TITLES);
        assert_eq!(view.metadata_job.unwrap().state(), JobState::Done);
    }

    // No key: the engine is not asked, nor counted.
    let s = rendered();
    let asked = s.h.decisions.calls().len();
    let view = write(&s, answer(&TITLES[1..]));
    assert_eq!((title(&view), titles(&view).len()), (TITLES[0], 3));
    assert_eq!(s.h.decisions.calls().len(), asked);
}

#[test]
fn one_title_is_a_post_as_before() {
    let s = with_engine();
    let asked = s.h.decisions.calls().len();
    // As a template of the user's own may bring it: no other titles, or an
    // answer without the field.
    for answer in [answer(&[]), crate::export::tests::youtube_and_tiktok()] {
        let view = write(&s, answer);
        assert_eq!(title(&view), TITLES[0]);
        assert!(titles(&view).is_empty());
    }
    assert_eq!(s.h.decisions.calls().len(), asked, "nothing to pick");
}

#[test]
fn only_youtube_takes_titles_to_pick_from() {
    let s = rendered_with(&[Network::Kick]);
    let view = write(&s, answer(&TITLES[1..]));
    let kick = target(&view, Network::Kick).metadata.as_ref().unwrap();
    assert_eq!((kick.title(), kick.titles().len()), ("The lost probe", 0));
}

#[test]
fn an_edit_made_while_the_engine_reads_wins() {
    let s = with_engine();
    *s.h.decisions.choice.lock().unwrap() = "Where did".into();
    let asked = s.h.decisions.calls().len();
    s.h.decisions.gate.hold();
    s.h.text.answers.lock().unwrap().push(answer(&TITLES[1..]));
    let job = s
        .app
        .generate_metadata(s.project.id, BudgetConsent::Ask)
        .unwrap();
    wait_until("the call to start", || s.h.decisions.calls().len() > asked);
    // The texts are kept before the pick, so closing Bardo loses none.
    s.app
        .edit_metadata(
            s.project.id,
            Network::YouTube,
            VideoMetadataDraft {
                title: "Mine".into(),
                description: "It went silent.".into(),
                tags: vec!["nasa".into()],
            },
        )
        .unwrap();
    s.h.decisions.gate.let_go();
    assert_eq!(wait_done(&s.app, job).state(), JobState::Done);
    let view = s.app.export_view(s.project.id).unwrap();
    assert_eq!((title(&view), titles(&view).len()), ("Mine", 3));
}

#[test]
fn the_request_says_the_format_and_the_estimate_counts_the_pick() {
    let mut s = rendered();
    let of = |view: &ExportView| view.estimate.total();
    let alone = of(&s.app.export_view(s.project.id).unwrap());
    s.app
        .save_provider_key(Provider::TypeSafe, TYPESAFE_KEY)
        .unwrap();
    let view = s.app.export_view(s.project.id).unwrap();
    assert!(of(&view) > alone, "the pick has a price");
    assert!(
        of(&view).micros() - alone.micros() < 10_000,
        "about a cent at most"
    );
    for format in VideoFormat::ALL {
        let project = s
            .app
            .set_project_format(s.project.id, Some(format))
            .unwrap();
        let version = s
            .app
            .channel_template(TemplateKind::Metadata, project.channel);
        let values = s
            .app
            .metadata_values(&project, &s.app.export_accounts(&project).unwrap())
            .unwrap();
        let prompt = version.unwrap().body.render(&values).unwrap().prompt;
        assert!(prompt.contains(format.title_context()), "{prompt}");
        assert_eq!(
            s.app.export_view(project.id).unwrap().long,
            format == VideoFormat::Long
        );
    }
}

#[test]
fn a_key_removed_before_the_pick_leaves_the_first_title() {
    let mut s = with_engine();
    s.h.text.hold();
    s.h.text.answers.lock().unwrap().push(answer(&TITLES[1..]));
    let before = s.h.text.requests().len();
    let job = s
        .app
        .generate_metadata(s.project.id, BudgetConsent::Ask)
        .unwrap();
    wait_until("the call to start", || s.h.text.requests().len() > before);
    s.app.remove_provider_key(Provider::TypeSafe).unwrap();
    s.h.text.let_go();
    assert_eq!(wait_done(&s.app, job).state(), JobState::Done);
    assert_eq!(title(&s.app.export_view(s.project.id).unwrap()), TITLES[0]);
}
