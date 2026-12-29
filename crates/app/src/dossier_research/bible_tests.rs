//! The story bible (#437): one call, fiction that waits, and saving a
//! fiction person or place to the World.

use bardo_domain::{
    CostPurpose, CostRepository, EntryDraft, EntryKind, EntryOrigin, EntryState, JobFailureKind,
    JobState, Mark, Marks, TextFormat, WorldKind,
};

use super::*;
use crate::scenes::tests::{Harness, done, project, wait_done};
use crate::{BudgetConsent, DossierError, WorldError};

fn bible_entry(kind: &str, name: &str, when: &str, text: &str) -> serde_json::Value {
    serde_json::json!({ "kind": kind, "name": name, "when": when, "text": text })
}

fn bible(entries: Vec<serde_json::Value>) -> String {
    serde_json::json!({ "entries": entries }).to_string()
}

fn started(app: &Bardo, marks: &[Mark]) -> VideoProject {
    let video = project(app);
    app.start_dossier(video.id, Marks::of(marks)).unwrap();
    video
}

fn dossier(app: &Bardo, video: VideoProjectId) -> Dossier {
    app.dossier_view(video).unwrap().dossier.unwrap()
}

fn typed(app: &Bardo, video: VideoProjectId, mark: Mark, kind: EntryKind, name: &str, text: &str) {
    app.add_dossier_entry(
        video,
        &EntryDraft {
            mark,
            kind,
            name: name.to_owned(),
            when: String::new(),
            text: text.to_owned(),
            address: if mark == Mark::Fiction {
                String::new()
            } else {
                "https://example.org/source".to_owned()
            },
        },
    )
    .unwrap();
}

fn entry_named(app: &Bardo, video: VideoProjectId, name: &str) -> bardo_domain::DossierEntry {
    dossier(app, video)
        .entries()
        .iter()
        .find(|entry| entry.name.as_deref() == Some(name))
        .unwrap()
        .clone()
}

#[test]
fn a_story_bible_writes_fiction_that_waits_and_keeps_the_confirmed_facts() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fact, Mark::Fiction]);
    for meter in [
        bardo_domain::Meter::InputTokens,
        bardo_domain::Meter::OutputTokens,
        bardo_domain::Meter::Searches,
        bardo_domain::Meter::CacheWriteTokens,
        bardo_domain::Meter::CacheReadTokens,
    ] {
        app.save_rate(Provider::Claude, "claude-fake", meter, "1.00")
            .unwrap();
    }
    *h.text.usage.lock().unwrap() = bardo_domain::TokenUsage {
        input_tokens: 3_000,
        output_tokens: 2_000,
        cached_input_tokens: 0,
    };
    typed(
        &app,
        video.id,
        Mark::Fact,
        EntryKind::Event,
        "Launch",
        "The probe launched in 1969.",
    );
    typed(
        &app,
        video.id,
        Mark::Fiction,
        EntryKind::Person,
        "Captain Vega",
        "The probe's last flight controller.",
    );
    h.answer(bible(vec![
        bible_entry(
            "person",
            "Iara",
            "",
            "Vega's daughter, who keeps the logbook.",
        ),
        bible_entry(
            "place",
            "Station Nine",
            "",
            "A listening post on a cold ridge.",
        ),
        bible_entry(
            "event",
            "",
            "Day 3, at dawn",
            "The station hears a voice on the probe's channel.",
        ),
        bible_entry("point", "", "", "No signal travels faster than the dark."),
        // Not a kind a bible writes.
        bible_entry("work", "The Log", "", "A logbook."),
        // Already in the dossier: not added again.
        bible_entry(
            "person",
            "Captain Vega",
            "",
            "the probe's LAST flight controller",
        ),
    ]));

    let job = app
        .write_story_bible(
            video.id,
            "  A controller's last night on shift.  ",
            BudgetConsent::Ask,
        )
        .unwrap();
    let ran = done(&app, job);
    // Jobs says which of the two it was (#975).
    assert_eq!(app.job_name(&ran), Text::DossierBibleTitle);

    // One call with no tools: no web research.
    assert!(h.researcher.requests().is_empty());
    let calls = h.text.requests();
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.instructions, BIBLE_INSTRUCTIONS);
    assert!(
        call.prompt
            .contains("Title: The probe that never came home")
    );
    assert!(
        call.prompt
            .contains("Marks the dossier uses: fact, fiction")
    );
    assert!(call.prompt.contains(
        "<dossier_facts>\nFacts: state these as fact:\n- Event, Launch: The probe launched in 1969."
    ));
    assert!(call.prompt.contains(
        "<story_so_far>\nFiction: invented for this story; tell these as the story:\n- Person, \
         Captain Vega: The probe's last flight controller."
    ));
    assert!(
        call.prompt
            .contains("<wish>\nA controller's last night on shift.\n</wish>")
    );
    let TextFormat::Json { schema } = &call.format else {
        panic!("{:?}", call.format);
    };
    assert!(schema.contains("\"enum\":[\"person\",\"place\",\"event\",\"point\"]"));
    assert!(!schema.contains("sources"));

    let dossier = dossier(&app, video.id);
    let written: Vec<&bardo_domain::DossierEntry> = dossier
        .entries()
        .iter()
        .filter(|entry| entry.origin == EntryOrigin::Model)
        .collect();
    assert_eq!(written.len(), 4);
    for entry in &written {
        assert_eq!(entry.mark, Mark::Fiction);
        assert_eq!(entry.state, EntryState::Suggested);
        assert!(entry.sources.is_empty());
    }
    assert_eq!(written[2].when.as_deref(), Some("Day 3, at dawn"));
    // Nothing waiting reaches a prompt.
    let sent = dossier
        .prompt_text(bardo_domain::DossierUse::Script)
        .unwrap();
    assert!(!sent.contains("Iara"));

    let runs = app.dossier_runs(video.id).unwrap();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert!(run.bible && !run.is_researching() && !run.is_planning());
    let taken = run.taken.unwrap();
    assert_eq!((taken.added, taken.known, taken.dropped), (4, 1, 1));
    assert!(run.cost.is_some_and(|cost| cost > Money::ZERO));
    assert_eq!(
        run.instruction.as_deref(),
        Some("A controller's last night on shift.")
    );
    let owner = app.profile().id;
    assert_eq!(
        h.db.recent_costs(owner, CostPurpose::StoryBible, 10)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_story_bible_is_offered_while_the_video_uses_fiction_and_the_dossier_is_free() {
    let h = Harness::new();
    let app = h.start();
    let facts = started(&app, &[Mark::Fact]);
    assert!(matches!(
        app.write_story_bible(facts.id, "", BudgetConsent::Ask),
        Err(DossierError::NoFiction)
    ));
    assert_eq!(
        DossierError::NoFiction.message(),
        Some(Text::DossierBibleNoFiction)
    );

    let fiction = started(&app, &[Mark::Fiction]);
    assert!(matches!(
        app.write_story_bible(fiction.id, &"x".repeat(301), BudgetConsent::Ask),
        Err(DossierError::InstructionTooLong)
    ));
    // Fiction is never researched.
    assert!(matches!(
        app.research_dossier(fiction.id, ResearchDepth::Quick, "", BudgetConsent::Ask),
        Err(DossierError::NothingToResearch)
    ));
    h.answer(bible(vec![]));
    done(
        &app,
        app.write_story_bible(fiction.id, "", BudgetConsent::Ask)
            .unwrap(),
    );

    // One run at a time, and nothing edits the dossier meanwhile.
    let both = started(&app, &[Mark::Fact, Mark::Fiction]);
    h.text.hold();
    h.answer(bible(vec![]));
    let job = app
        .write_story_bible(both.id, "", BudgetConsent::Ask)
        .unwrap();
    assert!(app.dossier_view(both.id).unwrap().busy);
    assert!(matches!(
        app.write_story_bible(both.id, "", BudgetConsent::Ask),
        Err(DossierError::Busy)
    ));
    assert!(matches!(
        app.research_dossier(both.id, ResearchDepth::Quick, "", BudgetConsent::Ask),
        Err(DossierError::Busy)
    ));
    assert!(matches!(
        app.add_dossier_question(both.id, "Who?"),
        Err(DossierError::Busy)
    ));
    h.text.let_go();
    done(&app, job);
}

#[test]
fn an_unusable_bible_fails_and_its_retry_pays_once() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fiction]);
    h.answer("{\"entries\": 3}".to_owned());
    let job = app
        .write_story_bible(video.id, "", BudgetConsent::Ask)
        .unwrap();
    let failed = wait_done(&app, job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(
        failed.failure().map(|failure| failure.kind),
        Some(JobFailureKind::UnexpectedAnswer)
    );
    let (id, left) = app.dossier_calls_left(&failed).unwrap();
    assert_eq!(id, video.id);
    let purposes: Vec<CostPurpose> = left.iter().map(|call| call.purpose).collect();
    assert_eq!(purposes, [CostPurpose::StoryBible]);
    assert!(left[0].ceiling.is_some());

    h.answer(bible(vec![bible_entry(
        "point",
        "",
        "",
        "Every door in the town opens inward.",
    )]));
    app.retry_job(job).unwrap();
    done(&app, job);
    assert_eq!(h.text.requests().len(), 2);
    assert_eq!(dossier(&app, video.id).entries().len(), 1);
    assert!(app.dossier_calls_left(&wait_done(&app, job)).is_none());
}

#[test]
fn a_bible_retried_once_the_video_no_longer_uses_fiction_pays_nothing() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fact, Mark::Fiction]);
    h.answer("{\"entries\": 3}".to_owned());
    let job = app
        .write_story_bible(video.id, "", BudgetConsent::Ask)
        .unwrap();
    assert_eq!(wait_done(&app, job).state(), JobState::Failed);
    // Nothing of Fiction was kept, so it may be unticked.
    app.set_dossier_marks(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    assert!(app.dossier_calls_left(&wait_done(&app, job)).is_none());

    app.retry_job(job).unwrap();
    let failed = wait_done(&app, job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(h.text.requests().len(), 1);
}

#[test]
fn a_bible_past_the_budget_at_its_ceiling_asks_first() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fiction]);
    let (ceiling, usual) = app.story_bible_estimate(video.id).unwrap();
    let usual = usual.unwrap();
    assert!(
        usual < ceiling.total(),
        "the ceiling is above what a bible uses"
    );

    app.set_budget(Provider::Claude, "0.01").unwrap();
    let error = app
        .write_story_bible(video.id, "", BudgetConsent::Ask)
        .unwrap_err();
    let DossierError::OverBudget(estimate) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(estimate.total(), ceiling.total());
    assert!(h.text.requests().is_empty());
    h.answer(bible(vec![]));
    done(
        &app,
        app.write_story_bible(video.id, "", BudgetConsent::Confirmed)
            .unwrap(),
    );
}

#[test]
fn a_fiction_person_or_place_is_saved_to_the_world_and_linked() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fact, Mark::Fiction]);
    typed(
        &app,
        video.id,
        Mark::Fiction,
        EntryKind::Person,
        "Mara",
        "A lighthouse keeper with salt-grey hair and a red scarf.",
    );
    typed(
        &app,
        video.id,
        Mark::Fiction,
        EntryKind::Place,
        "Harbour",
        "A harbour of grey stone under low cloud.",
    );
    typed(
        &app,
        video.id,
        Mark::Fact,
        EntryKind::Person,
        "Ada Lovelace",
        "Wrote the first published program.",
    );
    let mara = entry_named(&app, video.id, "Mara");
    let saved = app
        .save_dossier_entry_to_world(video.id, mara.id, false)
        .unwrap();
    assert!(saved.picked);
    let character = saved.item;
    assert_eq!(character.kind, WorldKind::Character);
    assert_eq!(character.name(), "Mara");
    assert_eq!(character.details.appearance(), mara.text);
    assert!(character.owner_project.is_some());
    assert_eq!(
        entry_named(&app, video.id, "Mara").world_item,
        Some(character.id)
    );
    let view = app.dossier_view(video.id).unwrap();
    assert_eq!(view.in_world, [mara.id]);
    assert!(view.has_project_world);
    // The video now shows it.
    assert!(app.who_appears(video.id).unwrap().is_picked(character.id));
    // Saved once.
    assert!(matches!(
        app.save_dossier_entry_to_world(video.id, mara.id, false),
        Err(WorldError::NameTaken)
    ));

    let harbour = entry_named(&app, video.id, "Harbour");
    let place = app
        .save_dossier_entry_to_world(video.id, harbour.id, true)
        .unwrap()
        .item;
    assert_eq!(place.kind, WorldKind::Place);
    assert_eq!(place.owner_project, None);

    // A real person never goes to the World.
    let ada = entry_named(&app, video.id, "Ada Lovelace");
    let refused = app
        .save_dossier_entry_to_world(video.id, ada.id, false)
        .unwrap_err();
    assert!(matches!(refused, WorldError::RealPerson));
    assert_eq!(refused.message(), Text::DossierWorldRealPerson);
    // Nor a character invented with a real person's name.
    typed(
        &app,
        video.id,
        Mark::Fiction,
        EntryKind::Person,
        "Young Ada Lovelace",
        "A dream of her.",
    );
    let young = entry_named(&app, video.id, "Young Ada Lovelace");
    assert!(
        !app.dossier_view(video.id)
            .unwrap()
            .saveable
            .contains(&young.id)
    );
    assert!(matches!(
        app.save_dossier_entry_to_world(video.id, young.id, true),
        Err(WorldError::RealPerson)
    ));

    // Deleted from the World: the entry is no longer linked and may be
    // saved again.
    app.set_who_appears(video.id, Vec::new()).unwrap();
    app.delete_world_item(character.id).unwrap();
    assert_eq!(entry_named(&app, video.id, "Mara").world_item, None);
    assert!(
        !app.dossier_view(video.id)
            .unwrap()
            .in_world
            .contains(&mara.id)
    );
    app.save_dossier_entry_to_world(video.id, mara.id, false)
        .unwrap();
}

#[test]
fn a_place_saved_while_the_video_shows_as_many_places_as_it_can_is_not_picked() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fiction]);
    let most = bardo_domain::WorldKind::Place.max_picked();
    for n in 0..=most {
        let name = format!("Harbour {n}");
        typed(
            &app,
            video.id,
            Mark::Fiction,
            EntryKind::Place,
            &name,
            "Grey stone.",
        );
        let saved = app
            .save_dossier_entry_to_world(video.id, entry_named(&app, video.id, &name).id, false)
            .unwrap();
        assert_eq!(saved.picked, n < most, "place {n}");
        assert_eq!(
            app.who_appears(video.id).unwrap().is_picked(saved.item.id),
            n < most
        );
    }
}

#[test]
fn a_waiting_fiction_person_is_confirmed_before_it_goes_to_the_world() {
    let h = Harness::new();
    let app = h.start();
    let video = started(&app, &[Mark::Fiction]);
    h.answer(bible(vec![bible_entry(
        "person",
        "Iara",
        "",
        "Keeps the logbook.",
    )]));
    done(
        &app,
        app.write_story_bible(video.id, "", BudgetConsent::Ask)
            .unwrap(),
    );
    let iara = entry_named(&app, video.id, "Iara");
    assert!(matches!(
        app.save_dossier_entry_to_world(video.id, iara.id, false),
        Err(WorldError::NotFound)
    ));
    app.set_dossier_entry_state(video.id, iara.id, EntryState::Confirmed)
        .unwrap();
    let item = app
        .save_dossier_entry_to_world(video.id, iara.id, false)
        .unwrap()
        .item;
    assert_eq!(item.details.appearance(), "Keeps the logbook.");
}
