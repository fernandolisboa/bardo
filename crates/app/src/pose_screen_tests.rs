use bardo_domain::{
    CopyKind, CostPurpose, LibraryItem, PoseState, ProviderFailure, ProviderFailureKind,
    VisualStyle,
};

use super::*;
use crate::costs::PlannedCall;
use crate::jobs::JobActionError;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::FigureAnswer;
use crate::world::tests::{character, owner};
use crate::{BudgetConsent, UiLanguage};

const ROSA: &str = "A woman in her seventies, white hair in a bun, green wool shawl";
const LOOK: Look = Look::Style(VisualStyle::InkDrawing);
const OPENAI_KEY: &str = "sk-proj-test-picture-key-0001";

fn start() -> (Harness, Bardo, WorldItem) {
    let h = Harness::new();
    let app = h.start();
    crate::scenes::tests::project(&app);
    let rosa = character(&app, owner(&app), "Rosa", ROSA);
    (h, app, rosa)
}

fn screen(app: &Bardo, rosa: &WorldItem) -> PoseScreen {
    app.pose_screen(rosa.id, &LOOK, None).unwrap()
}

fn draw(app: &Bardo, rosa: &WorldItem, slots: &[PoseSlot], again: bool) {
    let job = app.draw_poses(rosa.id, &LOOK, slots, again, BudgetConsent::Ask);
    done(app, job.unwrap());
}

fn keep_plain(app: &Bardo, rosa: &WorldItem) {
    let screen = screen(app, rosa);
    let sheet = screen.sheet.as_ref().unwrap().id;
    app.keep_poses(rosa.id, sheet, &screen.plainly_kept())
        .unwrap();
}

/// The whole starting sheet, drawn and kept.
fn whole(app: &Bardo, rosa: &WorldItem) {
    for step in [
        vec![PoseSlot::FIRST],
        PoseSlot::second_step(),
        PoseSlot::third_step(),
    ] {
        draw(app, rosa, &step, false);
        keep_plain(app, rosa);
    }
}

fn card(screen: &PoseScreen, key: PoseKey) -> &PoseCard {
    screen.card(key).unwrap()
}

#[test]
fn a_look_with_nothing_drawn_offers_only_the_first_step() {
    let (_h, app, rosa) = start();
    let blank = screen(&app, &rosa);
    assert!(blank.is_blank() && blank.poses.is_empty());
    assert!(blank.offered_poses().is_empty() && blank.offered_mouths().is_empty());
    assert!(!blank.takes_own_pose());
    assert_eq!(blank.missing_key, None);
    assert!(blank.model.is_some());
    assert!(app.pose_looks(rosa.id).unwrap().is_empty());
}

#[test]
fn each_step_offers_what_the_one_before_made_possible() {
    let (_h, app, rosa) = start();
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    let waiting = screen(&app, &rosa);
    assert!(!waiting.is_blank() && !waiting.has_first());
    assert!(waiting.offered_poses().is_empty(), "it waits for the user");
    assert_eq!(waiting.plainly_kept().len(), 1);

    keep_plain(&app, &rosa);
    let first = screen(&app, &rosa);
    let offered = first.offered_poses();
    assert_eq!(offered.len(), PoseKey::LISTED.len() - 1);
    let ticked: Vec<_> = offered
        .iter()
        .copied()
        .filter(|slot| PoseScreen::is_ticked_at_first(*slot))
        .collect();
    assert_eq!(ticked, PoseSlot::second_step());
    assert_eq!(first.offered_mouths().len(), Mouth::ALL.len());

    draw(&app, &rosa, &PoseSlot::second_step(), false);
    keep_plain(&app, &rosa);
    let ticked: Vec<_> = screen(&app, &rosa)
        .offered_mouths()
        .into_iter()
        .filter(|slot| PoseScreen::is_ticked_at_first(*slot))
        .collect();
    assert_eq!(ticked.len(), PoseSlot::third_step().len());
    let kept = PoseSlot::second_step().len() + 1;
    assert_eq!(app.pose_looks(rosa.id).unwrap(), [(LOOK, kept)]);
}

#[test]
fn a_pose_the_user_described_is_offered_ticked_under_its_name() {
    let (_h, app, rosa) = start();
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    keep_plain(&app, &rosa);
    let before = screen(&app, &rosa);
    assert!(before.takes_own_pose());
    let sheet = before.sheet.as_ref().unwrap().id;
    app.describe_pose(rosa.id, sheet, "Waving", "the right hand raised")
        .unwrap();
    let after = screen(&app, &rosa);
    let own = *after
        .offered_poses()
        .iter()
        .find(|slot| matches!(slot.pose, PoseKey::Own(_)))
        .unwrap();
    assert!(PoseScreen::is_ticked_at_first(own));
    assert_eq!(app.pose_name(after.sheet.as_ref(), own.pose), "Waving");
    assert_eq!(app.pose_name(None, PoseKey::Rest), "At rest");
}

#[test]
fn a_pose_drawn_again_waits_beside_the_one_in_use_with_its_mouths_at_stake() {
    let (_h, app, rosa) = start();
    whole(&app, &rosa);
    let explain = PoseKey::Explain;
    let stake = card(&screen(&app, &rosa), explain).mouths_at_stake();
    assert!(!stake.is_empty());
    draw(&app, &rosa, &[PoseSlot::pose(explain)], true);
    let after = screen(&app, &rosa);
    let place = &card(&after, explain).place;
    assert!(place.kept.is_some() && place.waiting.is_some());
    assert!(
        after.plainly_kept().is_empty(),
        "keeping it takes the mouths away, so it is asked alone"
    );
    assert_eq!(card(&after, explain).mouths_at_stake(), stake);
}

#[test]
fn the_pose_that_waited_longest_comes_first() {
    let (_h, app, rosa) = start();
    let waiting = || screen(&app, &rosa).waiting_poses();
    assert!(waiting().is_empty());
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    assert_eq!(waiting(), [PoseSlot::FIRST.pose]);
    keep_plain(&app, &rosa);
    assert!(waiting().is_empty(), "what is in use does not wait");

    let step = PoseSlot::second_step();
    draw(&app, &rosa, &step, false);
    draw(&app, &rosa, &[PoseSlot::FIRST], true);
    let left = waiting();
    assert_eq!(left.len(), step.len() + 1);
    assert_eq!(left.last(), Some(&PoseSlot::FIRST.pose));
    let (en, pt) = (UiLanguage::EnUs, UiLanguage::PtBr);
    let line = |language, count| {
        let mut app = _h.start();
        app.set_ui_language(language).unwrap();
        app.poses_waiting_line(count)
    };
    assert_eq!(line(en, 0), None);
    assert_ne!(line(en, 1), line(en, 2));
    assert!(line(pt, 2).unwrap().contains('2'));
}

#[test]
fn a_new_first_pose_marks_the_others_until_new_ones_wait() {
    let (_h, app, rosa) = start();
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    keep_plain(&app, &rosa);
    draw(&app, &rosa, &PoseSlot::second_step(), false);
    keep_plain(&app, &rosa);
    assert!(screen(&app, &rosa).outdated_poses().is_empty());

    draw(&app, &rosa, &[PoseSlot::FIRST], true);
    let waiting = screen(&app, &rosa);
    let first = card(&waiting, PoseKey::Rest).place.waiting.clone().unwrap();
    let sheet = waiting.sheet.as_ref().unwrap().id;
    app.keep_pose(rosa.id, sheet, first.picture.id).unwrap();
    let marked = screen(&app, &rosa);
    assert_eq!(marked.outdated_poses(), PoseSlot::second_step());
    let kept = card(&marked, PoseKey::Point).place.kept.as_ref().unwrap();
    assert_eq!(kept.marks, [PoseMark::OlderFirstPose]);

    draw(&app, &rosa, &marked.outdated_poses(), true);
    assert!(screen(&app, &rosa).outdated_poses().is_empty());
}

#[test]
fn a_refused_and_a_lost_picture_are_shown_as_such() {
    let (h, app, rosa) = start();
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    keep_plain(&app, &rosa);
    let failed = |kind| FigureAnswer::Failed(ProviderFailure::new(kind, "no"));
    h.images.next_figure(failed(ProviderFailureKind::Declined));
    h.images
        .next_figure(failed(ProviderFailureKind::AnswerLost));
    let two = [PoseKey::Explain, PoseKey::Point].map(PoseSlot::pose);
    draw(&app, &rosa, &two, false);
    let after = screen(&app, &rosa);
    for (key, refused) in [(PoseKey::Explain, true), (PoseKey::Point, false)] {
        let missing = card(&after, key).place.missing.clone().unwrap();
        assert!(missing.path.is_none());
        let state = &missing.picture.state;
        assert_eq!(matches!(state, PoseState::Refused(_)), refused, "{state:?}");
        assert!(
            after.offered_poses().contains(&PoseSlot::pose(key)),
            "it can be asked for again"
        );
    }
    assert!(after.stopped.is_none(), "the step went through");
}

#[test]
fn a_step_cancelled_midway_says_so_until_the_next_one() {
    let (h, app, rosa) = start();
    draw(&app, &rosa, &[PoseSlot::FIRST], false);
    keep_plain(&app, &rosa);
    *h.images.hold_figure.lock().unwrap() = Some(1);
    let steps = PoseSlot::second_step();
    let job = app
        .draw_poses(rosa.id, &LOOK, &steps, false, BudgetConsent::Ask)
        .unwrap();
    let at_work = screen(&app, &rosa);
    let work = at_work.work.clone().unwrap();
    assert!(work.here && !work.stopping);
    assert_eq!((work.job, work.total), (job, steps.len()));
    assert_eq!(work.left, steps);
    assert!(
        steps
            .iter()
            .all(|slot| !at_work.offered_poses().contains(slot))
    );
    let other = Look::Style(VisualStyle::Watercolor);
    let elsewhere = app.pose_screen(rosa.id, &other, None).unwrap();
    assert!(!elsewhere.work.unwrap().here);
    app.cancel_job(job).unwrap();
    *h.images.hold_figure.lock().unwrap() = None;
    crate::scenes::tests::wait_done(&app, job);
    // Cancelled, it gives up the request it sent before it is over.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while let Some(work) = screen(&app, &rosa).work {
        assert!(work.stopping && std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let stopped = screen(&app, &rosa);
    assert_eq!(stopped.stopped.unwrap().id(), job);

    let left = app.pose_step(rosa.id, &LOOK, &steps, false).unwrap().draws;
    draw(&app, &rosa, &left, false);
    assert!(screen(&app, &rosa).stopped.is_none());
}

#[test]
fn a_new_description_is_said_and_a_linked_copy_offers_nothing() {
    let (_h, app, _) = start();
    let (space, _sea) = crate::sharing::tests::two_projects(&app);
    let rosa = character(&app, Some(space), "Rosa", ROSA);
    whole(&app, &rosa);
    let item = LibraryItem::World(rosa.id);
    app.set_item_shareable(item, true).unwrap();
    let LibraryItem::World(copy) = app.import_item(item, CopyKind::Linked, None).unwrap() else {
        panic!("a world item");
    };
    let copy = app.world_book.world.character(copy).unwrap().unwrap();
    assert!(!screen(&app, &rosa).older_description);
    let mut draft = bardo_domain::WorldItemDraft::from(&rosa.details);
    draft.appearance = "A boy of ten, red cap, freckles".into();
    app.edit_world_item(rosa.id, draft, true).unwrap();
    assert!(screen(&app, &rosa).older_description);

    let linked = screen(&app, &copy);
    assert!(linked.linked && linked.has_first());
    assert!(linked.offered_poses().is_empty() && linked.offered_mouths().is_empty());
    assert!(linked.plainly_kept().is_empty() && !linked.takes_own_pose());
}

#[test]
fn the_pose_speaks_with_the_mouths_it_has() {
    let (_h, app, rosa) = start();
    whole(&app, &rosa);
    let screen = screen(&app, &rosa);
    let sheet = screen.sheet.as_ref().unwrap();
    let talk = app.pose_talk(rosa.id, sheet, PoseKey::Rest, true).unwrap();
    let faces = talk.faces(200).unwrap();
    assert_eq!(faces.closed.height, 200);
    assert!(!faces.mouths.is_empty());
    for (mouth, frame) in &faces.mouths {
        assert_eq!((frame.width, frame.height), (faces.closed.width, 200));
        assert_ne!(frame.bgra, faces.closed.bgra, "{mouth:?} shows");
    }
    let has = |mouth| faces.mouths.iter().any(|(it, _)| *it == mouth);
    assert!(
        TALK.iter()
            .any(|mouth| nearest_mouth(*mouth, has).is_some())
    );
    assert!(
        app.pose_talk(rosa.id, sheet, PoseKey::Surprise, true)
            .is_none(),
        "nothing was kept there"
    );
}

#[test]
fn a_shape_the_pose_lacks_shows_the_nearest_it_has() {
    let small = |mouth| mouth == Mouth::Small;
    assert_eq!(nearest_mouth(Some(Mouth::Wide), small), Some(Mouth::Small));
    assert_eq!(
        nearest_mouth(Some(Mouth::Wide), |_| true),
        Some(Mouth::Wide)
    );
    assert_eq!(nearest_mouth(Some(Mouth::Wide), |_| false), None);
    assert_eq!(nearest_mouth(None, |_| true), None);
}

#[test]
fn every_error_names_what_it_is_about() {
    let (_h, app, _) = start();
    let said = |error: PoseDrawError| app.pose_error_text(&error);
    let many = said(PoseDrawError::Sheet(PoseSheetError::TooManyPoses));
    assert!(many.contains(&MAX_POSES.to_string()), "{many}");
    let named = said(PoseDrawError::Sheet(PoseSheetError::Own(
        OwnPoseError::HoldsName("Ghibli"),
    )));
    assert!(named.contains("Ghibli"), "{named}");
    let videos = vec!["Tides".to_owned(), "Moons".to_owned()];
    let shown = said(PoseDrawError::World(WorldError::InUse(videos)));
    assert!(shown.contains("Tides, Moons"), "{shown}");
}

fn flare() -> ImageModelRef {
    ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-flare/medium").unwrap()
}

fn pick(app: &Bardo, rosa: &WorldItem, model: &ImageModelRef) -> PoseScreen {
    app.pose_screen(rosa.id, &LOOK, Some(model)).unwrap()
}

/// The first pose, asked for from `model`.
fn first_with(app: &Bardo, rosa: &WorldItem, model: &ImageModelRef) {
    let job = app.draw_poses_with(
        rosa.id,
        &LOOK,
        &[PoseSlot::FIRST],
        true,
        Some(model),
        BudgetConsent::Ask,
    );
    done(app, job.unwrap());
}

#[test]
fn the_first_pose_offers_the_models_and_says_which_were_not_compared() {
    let (h, app, rosa) = start();
    let blank = screen(&app, &rosa);
    let names: Vec<_> = blank.models.iter().map(|m| m.id.model()).collect();
    assert_eq!(
        names,
        [
            bardo_ai::gemini::IMAGE_MODEL,
            "gpt-image-2.6-sunburst/medium",
            "gpt-image-2.6-flare/medium"
        ]
    );
    assert_eq!(blank.model.as_ref(), Some(&blank.models[0].id));
    assert!(blank.not_compared().is_none());

    // Another asks for its own key, and says that nobody compared it.
    let picked = pick(&app, &rosa, &flare());
    assert_eq!(picked.model, Some(flare()));
    assert_eq!(picked.missing_key, Some(Provider::OpenAi));
    assert_eq!(picked.not_compared(), Some(&flare()));
    let refused = app.draw_poses_with(
        rosa.id,
        &LOOK,
        &[PoseSlot::FIRST],
        false,
        Some(&flare()),
        BudgetConsent::Ask,
    );
    assert!(matches!(
        refused,
        Err(PoseDrawError::World(WorldError::MissingKey(
            Provider::OpenAi
        )))
    ));
    assert!(h.images.figures().is_empty());
}

#[test]
fn the_kept_first_pose_settles_the_model_of_the_sheet() {
    let (h, mut app, rosa) = start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    first_with(&app, &rosa, &flare());
    // Waiting, the choice is still open and stands where it was drawn.
    let waiting = screen(&app, &rosa);
    assert_eq!((waiting.models.len(), &waiting.model), (3, &Some(flare())));
    // A model the user turned to draws it again.
    let default = waiting.models[0].id.clone();
    assert!(waiting.waiting_with_another().is_none());
    // Keeping it would settle the sheet on what drew it, whatever is
    // picked now, and the screen has to say so.
    let turned = pick(&app, &rosa, &default);
    assert_eq!(turned.waiting_with_another().unwrap().model, flare());
    assert_eq!(turned.not_compared(), Some(&flare()));
    first_with(&app, &rosa, &default);
    first_with(&app, &rosa, &flare());
    keep_plain(&app, &rosa);

    let kept = screen(&app, &rosa);
    assert!(kept.models.is_empty() && kept.waiting_with.is_none());
    let drawn_with = kept.drawn_with.as_ref().unwrap();
    assert!(drawn_with.model == flare() && drawn_with.not_compared);
    assert_eq!(pick(&app, &rosa, &default).model, Some(flare()));
    let step = app
        .pose_step_with(
            rosa.id,
            &LOOK,
            &PoseSlot::second_step(),
            false,
            Some(&default),
        )
        .unwrap();
    assert_eq!(step.model, flare());
    draw(&app, &rosa, &PoseSlot::second_step(), false);
    let models: Vec<_> = h.images.figures().into_iter().map(|f| f.model).collect();
    assert_eq!(models[1], default.model());
    assert!(models[2..].iter().all(|model| model == flare().model()));
}

/// A first pose on another model, asked for before one was kept, never
/// gets to change what the kept one settled.
#[test]
fn a_first_pose_on_another_model_does_not_unsettle_the_sheet() {
    let (h, mut app, rosa) = start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    first_with(&app, &rosa, &flare());
    let default = screen(&app, &rosa).models[0].id.clone();
    let ask = || {
        let slots = [PoseSlot::FIRST];
        let (picked, consent) = (Some(&default), BudgetConsent::Ask);
        app.draw_poses_with(rosa.id, &LOOK, &slots, true, picked, consent)
            .unwrap()
    };
    let keep = || {
        let now = screen(&app, &rosa);
        let waiting = now.sheet.as_ref().unwrap().waiting(PoseSlot::FIRST);
        app.keep_pose(rosa.id, now.sheet.as_ref().unwrap().id, waiting.unwrap().id)
    };

    // While it is being drawn, the one waiting cannot be kept.
    *h.images.hold_figure.lock().unwrap() = Some(1);
    h.images
        .next_figure(FigureAnswer::Failed(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "no",
        )));
    let job = ask();
    while h.images.figures().len() < 2 {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(matches!(
        keep(),
        Err(PoseDrawError::World(WorldError::Busy))
    ));
    *h.images.hold_figure.lock().unwrap() = None;
    wait_done(&app, job);

    // It failed: the waiting one settles the sheet, and it stays so.
    keep().unwrap();
    assert!(matches!(
        app.retry_job(job),
        Err(JobActionError::PosesMovedOn)
    ));
    assert_eq!(h.images.figures().len(), 2);
    assert_eq!(screen(&app, &rosa).model, Some(flare()));
}

/// A first pose drawn from words alone takes less in than every picture
/// drawn from it.
#[test]
fn a_first_pose_from_words_alone_does_not_make_the_others_look_cheaper() {
    let (_h, mut app, rosa) = start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    let guess = crate::pictures::first_figure(Provider::OpenAi);
    let call = PlannedCall {
        model: flare().model().to_owned().into(),
        ..PlannedCall::new(Provider::OpenAi, CostPurpose::PoseSheet, 1)
    };
    let typical = || app.cost_book.typical(&call).unwrap();
    assert_eq!(typical(), guess);
    first_with(&app, &rosa, &flare());
    assert!(typical().input_tokens >= guess.input_tokens);
}

#[test]
fn each_model_has_its_own_first_estimate() {
    let (_h, app, rosa) = start();
    let price = |model: Option<&ImageModelRef>| {
        let step = app.pose_step_with(rosa.id, &LOOK, &[PoseSlot::FIRST], false, model);
        step.unwrap().estimate.providers[0].amount.unwrap()
    };
    let (default, other) = (price(None), price(Some(&flare())));
    assert!(default != other && other > bardo_domain::Money::default());
}

#[test]
fn a_model_that_is_not_offered_for_poses_is_refused() {
    let (_h, app, rosa) = start();
    let fine = ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-flare/high").unwrap();
    let step = app.pose_step_with(rosa.id, &LOOK, &[PoseSlot::FIRST], false, Some(&fine));
    assert!(matches!(step, Err(PoseDrawError::ModelNotOffered(model)) if model == fine));
    assert_eq!(pick(&app, &rosa, &fine).model, screen(&app, &rosa).model);
}

/// Only a picture model Bardo does not offer for poses is worth saying.
#[test]
fn the_users_own_picture_model_is_named_only_when_poses_cannot_use_it() {
    let (_h, mut app, rosa) = start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    app.set_picture_model(&flare()).unwrap();
    assert_eq!(screen(&app, &rosa).chosen_model, None);
    let fine = ImageModelRef::new(Provider::OpenAi, "gpt-image-2.6-flare/high").unwrap();
    app.set_picture_model(&fine).unwrap();
    assert_eq!(screen(&app, &rosa).chosen_model, Some(fine));
}

/// A model taken out of the catalog's choice: its sheets stay as they are,
/// and grow again from a new first pose.
#[test]
fn a_model_taken_out_leaves_its_sheets_in_use() {
    let (h, mut app, rosa) = start();
    app.save_provider_key(Provider::OpenAi, OPENAI_KEY).unwrap();
    first_with(&app, &rosa, &flare());
    keep_plain(&app, &rosa);
    *h.images.no_figures.lock().unwrap() = Some(flare());

    let out = screen(&app, &rosa);
    assert_eq!(out.retired, Some(flare()));
    assert!(card(&out, PoseKey::Rest).place.kept.is_some() && !out.grows());
    let models: Vec<_> = out.models.iter().map(|m| &m.id).collect();
    assert_eq!(models.len(), 2);
    assert!(!models.contains(&&flare()));
    let more = app.pose_step(rosa.id, &LOOK, &PoseSlot::second_step(), false);
    assert!(matches!(more, Err(PoseDrawError::ModelNotOffered(model)) if model == flare()));

    let other = models[1].clone();
    first_with(&app, &rosa, &other);
    let waiting = screen(&app, &rosa);
    let new = card(&waiting, PoseKey::Rest)
        .place
        .waiting
        .as_ref()
        .unwrap();
    app.keep_pose(rosa.id, waiting.sheet.as_ref().unwrap().id, new.picture.id)
        .unwrap();
    assert!(screen(&app, &rosa).grows());
    assert_eq!(screen(&app, &rosa).model, Some(other));
}
