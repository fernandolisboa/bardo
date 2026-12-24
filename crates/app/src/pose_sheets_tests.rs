use std::time::{Duration, Instant};

use bardo_domain::{
    BilledUse, CopyKind, CostRepository, JobState, LibraryItem, Metered, ProviderFailure,
    VisualStyle,
};

use super::*;
use crate::jobs::JobActionError;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::{FigureAnswer, figure_png};
use crate::world::tests::{character, owner};

const ROSA: &str = "A woman in her seventies, white hair in a bun, green wool shawl";
const LOOK: Look = Look::Style(VisualStyle::InkDrawing);

fn start() -> (Harness, Bardo, WorldItem) {
    let h = Harness::new();
    let app = h.start();
    crate::scenes::tests::project(&app);
    let rosa = character(&app, owner(&app), "Rosa", ROSA);
    (h, app, rosa)
}

fn ask(app: &Bardo, rosa: &WorldItem, slots: &[PoseSlot]) -> Result<JobId, PoseDrawError> {
    app.draw_poses(rosa.id, &LOOK, slots, false, BudgetConsent::Ask)
}

fn again(app: &Bardo, rosa: &WorldItem, slots: &[PoseSlot]) -> Result<JobId, PoseDrawError> {
    app.draw_poses(rosa.id, &LOOK, slots, true, BudgetConsent::Ask)
}

fn sheet(app: &Bardo, rosa: &WorldItem) -> PoseSheet {
    let mut sheets = app.pose_sheets(rosa.id).unwrap();
    assert_eq!(sheets.len(), 1);
    sheets.remove(0)
}

fn keep_all(app: &Bardo, rosa: &WorldItem) {
    let sheet = sheet(app, rosa);
    for picture in sheet.pictures.iter().filter(|picture| picture.is_waiting()) {
        app.keep_pose(rosa.id, sheet.id, picture.id).unwrap();
    }
}

fn first_kept(app: &Bardo, rosa: &WorldItem) {
    done(app, ask(app, rosa, &[PoseSlot::FIRST]).unwrap());
    keep_all(app, rosa);
}

/// The whole starting sheet, drawn and kept.
fn whole(app: &Bardo, rosa: &WorldItem) {
    first_kept(app, rosa);
    for step in [PoseSlot::second_step(), PoseSlot::third_step()] {
        done(app, ask(app, rosa, &step).unwrap());
        keep_all(app, rosa);
    }
}

fn asked(h: &Harness) -> usize {
    h.images.figures().len()
}

fn costs(h: &Harness, app: &Bardo) -> usize {
    h.db.recent_costs(app.profile().id, CostPurpose::PoseSheet, 50)
        .unwrap()
        .len()
}

fn failed(kind: ProviderFailureKind) -> FigureAnswer {
    FigureAnswer::Failed(ProviderFailure::new(kind, "no"))
}

fn file_there(app: &Bardo, item: &WorldItem, picture: &PosePicture) -> bool {
    let folder = app.world_book.folder(item.owner_project);
    app.world_book
        .files
        .read(&folder, &picture.drawing().unwrap().file)
        .is_ok()
}

fn wait_for(what: &str, met: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !met() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn each_step_waits_for_the_one_before_to_be_kept() {
    let (h, app, rosa) = start();
    let point = PoseSlot::pose(PoseKey::Point);
    let mouth = PoseSlot::mouth(PoseKey::Point, Mouth::Wide);
    let refused = |slot| match ask(&app, &rosa, &[slot]) {
        Err(PoseDrawError::Sheet(error)) => error,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused(point), PoseSheetError::NoFirstPose);
    done(&app, ask(&app, &rosa, &[PoseSlot::FIRST]).unwrap());
    assert_eq!(refused(point), PoseSheetError::NoFirstPose, "it waits");
    assert_eq!(asked(&h), 1, "nothing followed by itself");
    keep_all(&app, &rosa);
    assert_eq!(refused(mouth), PoseSheetError::PoseNotKept(PoseKey::Point));
    done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
    assert_eq!(refused(mouth), PoseSheetError::PoseNotKept(PoseKey::Point));
    keep_all(&app, &rosa);
    done(&app, ask(&app, &rosa, &PoseSlot::third_step()).unwrap());
    keep_all(&app, &rosa);

    let sheet = sheet(&app, &rosa);
    assert_eq!(sheet.pictures.len(), 10);
    assert_eq!((asked(&h), costs(&h, &app)), (10, 10));
    assert!(
        h.images.requests.lock().unwrap().is_empty(),
        "no picture went the other way"
    );
    let first = sheet.first().unwrap();
    for picture in &sheet.pictures {
        let drawing = picture.drawing().unwrap();
        assert!(file_there(&app, &rosa, picture));
        assert!(!sheet.not_the_same_size(picture));
        match (picture.slot.mouth, picture.slot.pose) {
            (Some(_), _) => {
                let found = drawing.mouth.unwrap();
                assert!(found.patch.is_some() && !found.doubtful, "{found:?}");
            }
            (None, PoseKey::Rest) => assert_eq!(drawing.from, None),
            (None, _) => assert_eq!(drawing.from, Some(first.number)),
        }
    }
    let record = &h
        .db
        .recent_costs(app.profile().id, CostPurpose::PoseSheet, 1)
        .unwrap()[0];
    assert_eq!(record.origin.project, owner(&app));
    assert_eq!(record.project, None, "no video asked");
}

#[test]
fn the_first_pose_is_asked_alone_and_nothing_without_a_key() {
    let (h, mut app, rosa) = start();
    assert!(matches!(
        ask(
            &app,
            &rosa,
            &[PoseSlot::FIRST, PoseSlot::pose(PoseKey::Point)]
        ),
        Err(PoseDrawError::FirstPoseAlone)
    ));
    assert!(matches!(
        ask(&app, &rosa, &[]),
        Err(PoseDrawError::NothingToDraw)
    ));
    app.remove_provider_key(bardo_domain::Provider::Gemini)
        .unwrap();
    assert!(matches!(
        ask(&app, &rosa, &[PoseSlot::FIRST]),
        Err(PoseDrawError::World(WorldError::MissingKey(_)))
    ));
    assert!(app.pose_sheets(rosa.id).unwrap().is_empty());
    assert_eq!(asked(&h), 0);
}

#[test]
fn the_step_says_what_it_draws_and_what_it_costs() {
    let (_h, app, rosa) = start();
    let step = app
        .pose_step(rosa.id, &LOOK, &[PoseSlot::FIRST], false)
        .unwrap();
    assert_eq!(step.draws, [PoseSlot::FIRST]);
    assert_eq!(step.model.model(), bardo_ai::gemini::IMAGE_MODEL);
    let one = step.estimate.providers[0].amount.unwrap();
    first_kept(&app, &rosa);
    let explain = PoseSlot::pose(PoseKey::Explain);
    done(&app, ask(&app, &rosa, &[explain]).unwrap());
    let step = app
        .pose_step(rosa.id, &LOOK, &PoseSlot::second_step(), false)
        .unwrap();
    assert_eq!((step.draws.len(), step.there), (2, vec![explain]));
    assert!(step.estimate.providers[0].amount.unwrap() > one);
    let step = app
        .pose_step(rosa.id, &LOOK, &PoseSlot::second_step(), true)
        .unwrap();
    assert_eq!(step.draws.len(), 3);
}

/// Stopped at each of its pictures in turn by a failure of the key, the
/// step asks once for each that came.
#[test]
fn a_step_stopped_at_any_picture_pays_for_none_twice() {
    for stopped_at in 0..3 {
        let (h, app, rosa) = start();
        first_kept(&app, &rosa);
        for _ in 0..stopped_at {
            h.images.next_figure(FigureAnswer::Drawn(figure_png(0)));
        }
        h.images.next_figure(failed(ProviderFailureKind::Rejected));
        let id = ask(&app, &rosa, &PoseSlot::second_step()).unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(costs(&h, &app), 1 + stopped_at);
        assert_eq!(
            app.pose_calls_left(&job).unwrap()[0].calls,
            3 - stopped_at as u64
        );
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(asked(&h), 1 + 3 + 1, "only the refused key's twice");
        assert_eq!(costs(&h, &app), 1 + 3);
        assert_eq!(sheet(&app, &rosa).pictures.len(), 4);
    }
}

/// The step started again beside the job that stopped: what either drew,
/// the other leaves.
#[test]
fn a_step_started_again_and_the_old_job_retried_pay_once() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    h.images.next_figure(FigureAnswer::Drawn(figure_png(0)));
    h.images.next_figure(failed(ProviderFailureKind::Rejected));
    let old = ask(&app, &rosa, &PoseSlot::second_step()).unwrap();
    wait_done(&app, old);
    done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
    assert_eq!(costs(&h, &app), 4);
    app.retry_job(old).unwrap();
    done(&app, old);
    assert_eq!(costs(&h, &app), 4);
    assert!(matches!(
        ask(&app, &rosa, &PoseSlot::second_step()),
        Err(PoseDrawError::NothingToDraw)
    ));
    // Drawn again on purpose, each is asked for once more and waits.
    keep_all(&app, &rosa);
    done(&app, again(&app, &rosa, &PoseSlot::second_step()).unwrap());
    assert_eq!(costs(&h, &app), 7);
    let sheet = sheet(&app, &rosa);
    assert_eq!(sheet.pictures.len(), 7, "beside those kept");
}

/// Bardo closed while each of the step's pictures in turn was being drawn.
#[test]
fn a_close_during_any_picture_never_sends_it_again_by_itself() {
    for held in 1..=3 {
        let h = Harness {
            closing_wait: Some(Duration::from_millis(20)),
            ..Harness::new()
        };
        let app = h.start();
        crate::scenes::tests::project(&app);
        let rosa = character(&app, owner(&app), "Rosa", ROSA);
        first_kept(&app, &rosa);
        *h.images.hold_figure.lock().unwrap() = Some(held);
        let id = ask(&app, &rosa, &PoseSlot::second_step()).unwrap();
        wait_for("the picture to be asked for", || asked(&h) == held + 1);
        drop(app);

        let app = h.start();
        let job = wait_done(&app, id);
        assert_eq!(
            job.failure().map(|failure| failure.kind),
            Some(JobFailureKind::AnswerLost)
        );
        assert_eq!(asked(&h), held + 1, "nothing was sent by itself");
        assert_eq!(costs(&h, &app), held + 1, "what it may have cost counts");
        assert_eq!(sheet(&app, &rosa).pictures.len(), held);

        // Starting the step again draws only what is not there, and the
        // old job has nothing left to ask for.
        done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
        assert_eq!(asked(&h), 1 + 3 + 1);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(asked(&h), 1 + 3 + 1);
        assert_eq!(sheet(&app, &rosa).pictures.len(), 4);
        *h.images.hold_figure.lock().unwrap() = None;
    }
}

#[test]
fn a_refused_or_lost_picture_is_kept_as_such_and_the_others_go_on() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    h.images.next_figure(failed(ProviderFailureKind::Declined));
    h.images
        .next_figure(failed(ProviderFailureKind::AnswerLost));
    done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
    let drawn = sheet(&app, &rosa);
    let states: Vec<&PoseState> = PoseSlot::second_step()
        .iter()
        .map(|slot| {
            &drawn
                .pictures
                .iter()
                .find(|picture| picture.slot == *slot)
                .unwrap()
                .state
        })
        .collect();
    assert!(matches!(
        states[..],
        [
            PoseState::Refused(_),
            PoseState::Lost(_),
            PoseState::Waiting(_)
        ]
    ));
    // The lost one counts as spent, the refused one does not.
    assert_eq!(costs(&h, &app), 1 + 2);

    // Each has a way on: the step again asks for those two alone.
    done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
    assert_eq!(asked(&h), 1 + 3 + 2);
    assert!(
        sheet(&app, &rosa)
            .pictures
            .iter()
            .all(|picture| !picture.is_missing())
    );
}

#[test]
fn a_paid_answer_with_no_figure_in_it_is_recorded_and_not_asked_again() {
    let (h, app, rosa) = start();
    let mut nothing = ProviderFailure::new(ProviderFailureKind::Declined, "no picture");
    nothing.billed = Some(Box::new(BilledUse {
        model: bardo_ai::gemini::IMAGE_MODEL.into(),
        usage: Metered {
            input_tokens: 900,
            output_tokens: 300,
            ..Metered::default()
        },
    }));
    h.images.next_figure(FigureAnswer::Failed(nothing));
    done(&app, ask(&app, &rosa, &[PoseSlot::FIRST]).unwrap());
    h.images
        .next_figure(FigureAnswer::Drawn(b"not a picture".to_vec()));
    assert!(matches!(
        sheet(&app, &rosa).pictures[0].state,
        PoseState::Lost(_)
    ));
    done(&app, ask(&app, &rosa, &[PoseSlot::FIRST]).unwrap());
    let sheet = sheet(&app, &rosa);
    assert!(matches!(sheet.pictures[..], [ref lost] if lost.is_missing()));
    assert_eq!((asked(&h), costs(&h, &app)), (2, 2));
}

#[test]
fn a_first_pose_is_drawn_from_the_portrait_kept_in_its_look() {
    let (h, app, rosa) = start();
    done(
        &app,
        app.draw_world_picture(rosa.id, LOOK, BudgetConsent::Ask)
            .unwrap(),
    );
    let portrait = &app.world_book.world.pictures(rosa.id).unwrap()[0];
    app.keep_world_picture(rosa.id, portrait.id).unwrap();
    first_kept(&app, &rosa);
    let explain = PoseSlot::pose(PoseKey::Explain);
    done(&app, ask(&app, &rosa, &[explain]).unwrap());
    let figures = h.images.figures();
    assert_eq!(figures[0].references[0].bytes, crate::testing::LOOK_IMAGE);
    assert!(figures[0].prompt.contains("the character's face"));
    assert_eq!(figures[1].references.len(), 1);
    assert_eq!(figures[1].references[0].bytes, figure_png(0));
    assert!(
        figures
            .iter()
            .all(|figure| !figure.prompt.contains("background"))
    );
    assert_eq!(h.images.requests.lock().unwrap().len(), 1, "the portrait");
}

#[test]
fn keeping_a_pose_drawn_again_drops_its_mouths_and_their_files() {
    let (h, app, rosa) = start();
    whole(&app, &rosa);
    let before = sheet(&app, &rosa);
    let point = PoseSlot::pose(PoseKey::Point);
    done(&app, again(&app, &rosa, &[point]).unwrap());
    let beside = sheet(&app, &rosa);
    assert_eq!(beside.pictures.len(), 11);
    assert_eq!(beside.kept(point), before.kept(point), "still in use");
    keep_all(&app, &rosa);
    let after = sheet(&app, &rosa);
    assert_eq!(after.pictures.len(), 8);
    for gone in before
        .pictures
        .iter()
        .filter(|old| after.picture(old.id).is_none())
    {
        assert_eq!(gone.slot.pose, PoseKey::Point);
        assert!(!file_there(&app, &rosa, gone));
    }
    assert_eq!(asked(&h), 11);
}

#[test]
fn a_retry_that_would_draw_from_a_replaced_pose_is_refused() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    h.images.next_figure(failed(ProviderFailureKind::Rejected));
    let old = ask(&app, &rosa, &PoseSlot::second_step()).unwrap();
    wait_done(&app, old);
    done(&app, again(&app, &rosa, &[PoseSlot::FIRST]).unwrap());
    keep_all(&app, &rosa);
    assert!(matches!(
        app.retry_job(old),
        Err(JobActionError::PosesMovedOn)
    ));
    assert_eq!(asked(&h), 3);
}

#[test]
fn what_a_job_draws_from_stays_until_it_is_over() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    done(&app, again(&app, &rosa, &[PoseSlot::FIRST]).unwrap());
    let waiting = sheet(&app, &rosa);
    let other = waiting.waiting(PoseSlot::FIRST).unwrap().id;
    *h.images.hold_figure.lock().unwrap() = Some(2);
    let id = ask(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)]).unwrap();
    wait_for("the pose to be asked for", || asked(&h) == 3);
    let busy = |result: Result<(), PoseDrawError>| {
        matches!(result, Err(PoseDrawError::World(WorldError::Busy)))
    };
    assert!(busy(app.keep_pose(rosa.id, waiting.id, other)));
    assert!(busy(app.remove_pose_sheet(rosa.id, waiting.id)));
    assert!(busy(
        ask(&app, &rosa, &[PoseSlot::pose(PoseKey::Think)]).map(|_| ())
    ));
    *h.images.hold_figure.lock().unwrap() = None;
    done(&app, id);
    app.keep_pose(rosa.id, waiting.id, other).unwrap();
}

#[test]
fn a_new_description_or_look_leaves_the_sheet_as_it_was() {
    let (h, app, rosa) = start();
    whole(&app, &rosa);
    let before = sheet(&app, &rosa);
    let mut draft = bardo_domain::WorldItemDraft::from(&rosa.details);
    draft.appearance = "A boy of ten, red cap, freckles".into();
    let changed = app.edit_world_item(rosa.id, draft, true).unwrap();
    let after = sheet(&app, &rosa);
    assert_eq!(after, before);
    assert!(after.older_description(changed.details.appearance()));
    // Another look is another sheet, with a first pose of its own.
    let other = Look::Style(VisualStyle::Manga);
    assert!(matches!(
        app.pose_step(rosa.id, &other, &PoseSlot::second_step(), false),
        Err(PoseDrawError::Sheet(PoseSheetError::NoFirstPose))
    ));
    assert_eq!(asked(&h), 10);
}

#[test]
fn own_poses_are_described_drawn_and_removed() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    let id = sheet(&app, &rosa).id;
    let key = app
        .describe_pose(rosa.id, id, "Waving", "Waving with the left hand")
        .unwrap();
    done(&app, ask(&app, &rosa, &[PoseSlot::pose(key)]).unwrap());
    assert!(
        h.images.figures()[1]
            .prompt
            .contains("Waving with the left hand")
    );
    keep_all(&app, &rosa);
    let drawn = sheet(&app, &rosa);
    let picture = drawn.kept(PoseSlot::pose(key)).unwrap();
    assert!(matches!(
        app.discard_pose(rosa.id, id, picture.id),
        Err(PoseDrawError::World(WorldError::NothingWaiting))
    ));
    app.remove_pose(rosa.id, id, key).unwrap();
    assert!(!file_there(&app, &rosa, picture));
    assert!(sheet(&app, &rosa).own.is_empty());
    assert!(matches!(
        app.remove_pose(rosa.id, id, PoseKey::Rest),
        Err(PoseDrawError::Sheet(PoseSheetError::FirstPose))
    ));
    app.remove_pose_sheet(rosa.id, id).unwrap();
    assert!(app.pose_sheets(rosa.id).unwrap().is_empty());
}

#[test]
fn a_duplicate_takes_copies_of_the_kept_pictures_and_a_deletion_their_files() {
    let (_h, app, rosa) = start();
    whole(&app, &rosa);
    done(
        &app,
        again(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)]).unwrap(),
    );
    let copy = app.duplicate_world_item(rosa.id).unwrap();
    let (theirs, own) = (sheet(&app, &rosa), sheet(&app, &copy));
    assert_eq!(own.pictures.len(), 10, "not the one that waits");
    app.delete_world_item(rosa.id).unwrap();
    for picture in &theirs.pictures {
        assert!(!file_there(&app, &rosa, picture));
    }
    for picture in &own.pictures {
        assert!(file_there(&app, &copy, picture));
    }
    assert!(
        own.first().is_some()
            && !own.older_first_pose(own.kept(PoseSlot::pose(PoseKey::Point)).unwrap())
    );
}

#[test]
fn a_linked_copy_follows_the_kept_poses_and_draws_none() {
    let (h, app, _) = start();
    let (space, _sea) = crate::sharing::tests::two_projects(&app);
    let rosa = character(&app, Some(space), "Rosa", ROSA);
    first_kept(&app, &rosa);
    let item = LibraryItem::World(rosa.id);
    app.set_item_shareable(item, true).unwrap();
    let LibraryItem::World(copy) = app.import_item(item, CopyKind::Linked, None).unwrap() else {
        panic!("a world item");
    };
    let copy = app.world_book.world.character(copy).unwrap().unwrap();
    assert!(matches!(
        ask(&app, &copy, &PoseSlot::second_step()),
        Err(PoseDrawError::World(WorldError::Linked))
    ));
    done(&app, ask(&app, &rosa, &PoseSlot::second_step()).unwrap());
    assert_eq!(sheet(&app, &copy).pictures.len(), 1, "what waits stays");
    keep_all(&app, &rosa);
    let followed = sheet(&app, &copy);
    assert_eq!(followed.pictures.len(), 4);
    assert!(
        followed
            .pictures
            .iter()
            .all(|picture| file_there(&app, &copy, picture))
    );
    // A pose replaced leaves the copy's folder too.
    let point = PoseSlot::pose(PoseKey::Point);
    done(&app, again(&app, &rosa, &[point]).unwrap());
    keep_all(&app, &rosa);
    assert!(!file_there(&app, &copy, followed.kept(point).unwrap()));
    // Its original gone, it is a character of its own, with every file.
    app.delete_world_item(rosa.id).unwrap();
    let own = sheet(&app, &copy);
    assert_eq!(own.pictures.len(), 4);
    assert!(
        own.pictures
            .iter()
            .all(|picture| file_there(&app, &copy, picture))
    );
    done(&app, ask(&app, &copy, &PoseSlot::third_step()).unwrap());
    assert_eq!(asked(&h), 11);
}

#[test]
fn a_character_made_global_takes_its_poses_even_the_one_being_drawn() {
    let (h, app, rosa) = start();
    first_kept(&app, &rosa);
    *h.images.hold_figure.lock().unwrap() = Some(1);
    let id = ask(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)]).unwrap();
    wait_for("the pose to be asked for", || asked(&h) == 2);
    app.make_item_global(LibraryItem::World(rosa.id), None, true)
        .unwrap();
    *h.images.hold_figure.lock().unwrap() = None;
    done(&app, id);
    let global = app.world_book.world.character(rosa.id).unwrap().unwrap();
    assert_eq!(global.owner_project, None);
    let sheet = sheet(&app, &rosa);
    assert_eq!(sheet.pictures.len(), 2);
    for picture in &sheet.pictures {
        assert!(file_there(&app, &global, picture));
        assert!(!file_there(&app, &rosa, picture));
    }
}

#[test]
fn a_step_past_the_budget_asks_first_and_so_does_its_retry() {
    let (h, app, rosa) = start();
    app.set_budget(bardo_domain::Provider::Gemini, "0.0001")
        .unwrap();
    assert!(matches!(
        ask(&app, &rosa, &[PoseSlot::FIRST]),
        Err(PoseDrawError::World(WorldError::OverBudget(_)))
    ));
    assert!(app.pose_sheets(rosa.id).unwrap().is_empty());
    h.images.next_figure(failed(ProviderFailureKind::Rejected));
    let id = app
        .draw_poses(
            rosa.id,
            &LOOK,
            &[PoseSlot::FIRST],
            false,
            BudgetConsent::Confirmed,
        )
        .unwrap();
    wait_done(&app, id);
    assert!(matches!(
        app.retry_job(id),
        Err(JobActionError::OverBudget(_))
    ));
    app.retry_job_with(id, BudgetConsent::Confirmed).unwrap();
    done(&app, id);
    assert_eq!(asked(&h), 2);
}

/// The job saved its picture between the two halves of a move.
#[test]
fn a_picture_saved_while_its_character_moves_is_not_left_behind() {
    let (_h, app, rosa) = start();
    first_kept(&app, &rosa);
    let book = &app.world_book;
    let moved = book
        .move_pictures(rosa.id, rosa.owner_project, None)
        .unwrap();
    done(
        &app,
        ask(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)]).unwrap(),
    );
    book.forget_files(rosa.id, (rosa.owner_project, None), &moved);
    let global = WorldItem {
        owner_project: None,
        ..rosa.clone()
    };
    let sheet = sheet(&app, &rosa);
    assert_eq!(sheet.pictures.len(), 2);
    for picture in &sheet.pictures {
        assert!(file_there(&app, &global, picture));
        assert!(!file_there(&app, &rosa, picture));
    }
}
