//! What the Guide shows of Ask Bardo (#422): the field's rows and keys,
//! the *Ask Bardo* row's offer, the answer page, *Show me*, and deleting.

use std::time::Duration;

use bardo_domain::{
    HelpConversationId, JobFailureKind, JobState, ProviderFailure, ProviderFailureKind,
};

use super::*;
use crate::costs::BudgetConsent;
use crate::guide::GuideExcerpt;
use crate::place_catalog::CatalogPlace;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::arriving;
use crate::{
    Bardo, Control, Destination, GuidePlace, LibraryTab, PlaceState, PointerMove, Spot, Step,
    TourAnchor,
};

const QUESTION: &str = "How do I create a product?";
/// The question that motivated the feature, in words the guide does not
/// use for it.
const MOTIVATING: &str = "I want an ad for a product, why can't I create one?";

const NOTHING_OPEN: PlaceState = PlaceState {
    project_open: false,
    video_open: false,
};

fn sent(app: &Bardo, typed: &str) -> HelpSent {
    let situation = app.help_situation(None, None);
    app.help_sent(app.guide(), typed, &situation, Vec::new())
}

fn first_source(sent: &HelpSent) -> String {
    sent.units()
        .map(GuideExcerpt::source)
        .find(|source| source.contains('#'))
        .expect("a section was sent")
}

fn answer_with(sent: &HelpSent, steps: serde_json::Value) -> String {
    serde_json::json!({
        "kind": "answer",
        "reply": "Products live in the library.",
        "steps": steps,
        "sources": [first_source(sent)],
        "look": [],
    })
    .to_string()
}

fn plain_answer(sent: &HelpSent) -> String {
    answer_with(
        sent,
        serde_json::json!([{"text": "Add a product.", "place": "", "anchor": ""}]),
    )
}

// The field: typing sends nothing, Enter alone never asks.

const ROWS: AskRows = AskRows {
    saved: false,
    ask: true,
    hits: 3,
};

#[test]
fn the_ask_row_is_never_the_row_enter_picks_before_the_arrows_move() {
    let mut cursor = AskCursor::default();
    cursor.typed();
    assert_eq!(ROWS.rows()[0], AskRow::Ask, "listed above the results");
    assert_eq!(cursor.highlight(ROWS), Some(1), "the first section");
    assert_eq!(cursor.enter(ROWS), AskPick::Hit(0));

    // Nothing found: Enter does nothing rather than ask.
    let none = AskRows { hits: 0, ..ROWS };
    assert_eq!(cursor.highlight(none), None);
    assert_eq!(cursor.enter(none), AskPick::Nothing);

    // A saved answer is listed first and is what Enter shows when no
    // section matches: it costs nothing.
    let saved = AskRows {
        saved: true,
        hits: 0,
        ..ROWS
    };
    assert_eq!(saved.rows(), [AskRow::Saved, AskRow::Ask]);
    assert_eq!(cursor.enter(saved), AskPick::Saved);
    let both = AskRows {
        saved: true,
        ..ROWS
    };
    assert_eq!(cursor.enter(both), AskPick::Hit(0));
}

#[test]
fn ctrl_enter_or_the_arrows_onto_the_row_ask_and_typing_puts_the_highlight_back() {
    let mut cursor = AskCursor::default();
    assert_eq!(cursor.ctrl_enter(ROWS), AskPick::Ask);
    // ↑ from the first section lands on the row; Enter then asks.
    cursor.step(ROWS, Step::Previous);
    assert_eq!(cursor.highlight(ROWS), Some(0));
    assert_eq!(cursor.enter(ROWS), AskPick::Ask);
    // ↓ moves on through the sections.
    cursor.step(ROWS, Step::Next);
    cursor.step(ROWS, Step::Next);
    assert_eq!(cursor.enter(ROWS), AskPick::Hit(1));
    // A letter more: back to the first section, whatever was highlighted.
    cursor.put(AskRow::Ask);
    cursor.typed();
    assert_eq!(cursor.enter(ROWS), AskPick::Hit(0));
    // Nothing typed: no row, nothing asked.
    let empty = AskRows {
        saved: false,
        ask: false,
        hits: 0,
    };
    assert_eq!(cursor.ctrl_enter(empty), AskPick::Nothing);
    assert!(empty.is_empty());
    // With only the row, ↓ reaches it.
    let alone = AskRows { hits: 0, ..ROWS };
    cursor.step(alone, Step::Next);
    assert_eq!(cursor.enter(alone), AskPick::Ask);
}

#[test]
fn typing_and_pricing_a_question_send_nothing() {
    let h = Harness::new();
    let app = h.start();
    for typed in ["H", "How do", QUESTION, MOTIVATING] {
        let sent = sent(&app, typed);
        let offer = app.ask_offer(&sent);
        assert_eq!(offer.state, AskState::Ready);
        assert!(offer.bound.is_some());
        let _ = app.saved_help_answer(typed).unwrap();
        let _ = app.guide().ranked(typed, None);
    }
    assert!(h.text.requests().is_empty());
    assert!(app.help_job().is_none());
}

#[test]
fn the_ask_row_names_the_model_and_says_when_it_cannot_send() {
    let h = Harness::new();
    let mut app = h.start();
    let sent = sent(&app, QUESTION);
    let offer = app.ask_offer(&sent);
    assert_eq!(offer.model, bardo_domain::HelpModel::Quick);
    assert_eq!(offer.bound, app.help_bound(&sent).unwrap());
    app.set_help_model(bardo_domain::HelpModel::Main).unwrap();
    let main = app.ask_offer(&sent);
    assert_eq!(main.model, bardo_domain::HelpModel::Main);
    assert!(main.bound > offer.bound, "the main model costs more");

    // While a question is answered, the row waits.
    h.answer(plain_answer(&sent));
    *h.text.delay.lock().unwrap() = Duration::from_secs(1);
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    assert_eq!(app.ask_offer(&sent).state, AskState::Busy);
    done(&app, asked.job);
    *h.text.delay.lock().unwrap() = Duration::ZERO;
    assert_eq!(app.ask_offer(&sent).state, AskState::Ready);

    app.remove_provider_key(bardo_domain::Provider::Claude)
        .unwrap();
    assert_eq!(app.ask_offer(&sent).state, AskState::NoKey);
}

// The answer page.

#[test]
fn an_answer_shows_its_steps_sources_and_cost_and_a_follow_up_joins_it() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(answer_with(
        &sent,
        serde_json::json!([
            {"text": "Open **Global library**.", "place": "library/products", "anchor": "new-product"},
            {"text": "Fill in the brief.", "place": "", "anchor": ""},
        ]),
    ));
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    // While it is answered: the question shows, waiting, and *Stop*.
    let page = app.help_page(asked.conversation).unwrap();
    if let Some(pending) = &page.pending {
        assert_eq!(pending.question, QUESTION);
        assert_eq!(pending.job, asked.job);
    }
    done(&app, asked.job);

    let page = app.help_page(asked.conversation).unwrap();
    assert_eq!(page.pending, None);
    assert_eq!(page.follow_up, FollowUp::Open);
    let [turn] = page.turns.as_slice() else {
        panic!("one turn: {page:?}");
    };
    assert_eq!(turn.question, QUESTION);
    assert_eq!(turn.kind, Some(crate::AnswerKind::Answer));
    assert_eq!(turn.reply, "Products live in the library.");
    let library = CatalogPlace::At(GuidePlace::Library(LibraryTab::Products));
    assert_eq!(
        turn.steps[0].pointer,
        Some(crate::HelpPointer {
            place: library,
            anchor: Some(TourAnchor::Control(Control::NewProduct)),
        })
    );
    assert_eq!(turn.steps[1].pointer, None);
    let source = &turn.sources[0];
    assert_eq!(source.source, first_source(&sent));
    assert!(source.link.is_some());
    assert!(source.title.contains(" › "), "{}", source.title);
    assert!(turn.billed.is_some());
    // Everything on the page is reachable from the keyboard, in order.
    assert_eq!(
        page.actions(),
        [
            AnswerAction::ShowMe { turn: 0, step: 0 },
            AnswerAction::Source { turn: 0, source: 0 },
            AnswerAction::Copy { turn: 0 },
            AnswerAction::FollowUp,
            AnswerAction::Delete,
            AnswerAction::Clear,
        ]
    );
    assert_eq!(turn.model, bardo_ai::claude::QUICK_MODEL);
    assert!(!turn.older_version);
    assert_eq!(
        turn.text,
        "Products live in the library.\n1. Open Global library.\n2. Fill in the brief."
    );

    // A follow-up joins the conversation.
    let follow = app.help_sent(
        app.guide(),
        "And after that?",
        &app.help_situation(None, None),
        app.help_earlier(asked.conversation).unwrap(),
    );
    h.answer(plain_answer(&follow));
    let again = app
        .ask_help(&follow, Some(asked.conversation), BudgetConsent::Ask)
        .unwrap();
    assert_eq!(again.conversation, asked.conversation);
    done(&app, again.job);
    assert_eq!(app.help_page(asked.conversation).unwrap().turns.len(), 2);
}

#[test]
fn a_failed_or_stopped_question_shows_its_reason_and_try_again_pays_it_once() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    *h.text.failures.lock().unwrap() = vec![Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "Claude declined to answer",
    ))];
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    assert_eq!(wait_done(&app, asked.job).state(), JobState::Failed);
    let page = app.help_page(asked.conversation).unwrap();
    assert_eq!(
        page.actions(),
        [
            AnswerAction::TryAgain,
            AnswerAction::FollowUp,
            AnswerAction::Clear
        ]
    );
    let pending = page.pending.expect("the question shows");
    assert_eq!(pending.question, QUESTION);
    assert!(
        matches!(pending.state, PendingState::Failed(kind) if kind != JobFailureKind::Unexpected)
    );
    assert_eq!(page.follow_up, FollowUp::Open);
    // The free results stay; nothing was saved.
    assert!(page.turns.is_empty());

    h.answer(plain_answer(&sent));
    app.retry_job(pending.job).unwrap();
    done(&app, asked.job);
    let page = app.help_page(asked.conversation).unwrap();
    assert_eq!(page.pending, None);
    assert_eq!(page.turns.len(), 1);
    assert_eq!(h.text.requests().len(), 2);

    // Stopped while waiting: *Try again*.
    *h.text.delay.lock().unwrap() = Duration::from_secs(5);
    let other = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    arriving::wait_until("the request left", || h.text.requests().len() == 3);
    assert_eq!(
        app.help_page(other.conversation).unwrap().follow_up,
        FollowUp::Waiting
    );
    app.cancel_job(other.job).unwrap();
    arriving::ended(&app, other.job);
    *h.text.delay.lock().unwrap() = Duration::ZERO;
    let page = app.help_page(other.conversation).unwrap();
    assert_eq!(
        page.pending.map(|pending| pending.state),
        Some(PendingState::Stopped)
    );
}

#[test]
fn a_conversation_of_ten_questions_offers_a_new_one() {
    let h = Harness::new();
    let app = h.start();
    let mut conversation = None;
    for at in 0..crate::help::MAX_CONVERSATION {
        let earlier = match conversation {
            Some(conversation) => app.help_earlier(conversation).unwrap(),
            None => Vec::new(),
        };
        let typed = format!("Question {at} about products?");
        let sent = app.help_sent(
            app.guide(),
            &typed,
            &app.help_situation(None, None),
            earlier,
        );
        h.answer(plain_answer(&sent));
        let asked = app
            .ask_help(&sent, conversation, BudgetConsent::Ask)
            .unwrap();
        done(&app, asked.job);
        conversation = Some(asked.conversation);
    }
    let page = app.help_page(conversation.unwrap()).unwrap();
    assert_eq!(page.turns.len(), crate::help::MAX_CONVERSATION);
    assert_eq!(page.follow_up, FollowUp::Full);
    assert_eq!(page.actions().last(), Some(&AnswerAction::Clear));
    assert!(page.actions().contains(&AnswerAction::Delete));
    assert!(page.actions().contains(&AnswerAction::NewQuestion));
    assert!(!page.actions().contains(&AnswerAction::FollowUp));
}

#[test]
fn a_saved_answer_shows_again_with_no_call_and_what_is_gone_as_text() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(answer_with(
        &sent,
        serde_json::json!([{"text": "Here.", "place": "library/products", "anchor": "new-product"}]),
    ));
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    let calls = h.text.requests().len();
    let shown = app.help_page(asked.conversation).unwrap();
    let again = app.help_page(asked.conversation).unwrap();
    assert_eq!(shown, again);
    assert_eq!(h.text.requests().len(), calls, "shown again with no call");

    // A source the guide no longer has is text.
    let gone = super::view::source_view(app.guide(), "products#no-such-section");
    assert_eq!(gone.link, None);
    assert_eq!(gone.title, "products#no-such-section");
}

// Show me.

#[test]
fn with_no_project_open_the_motivating_question_points_at_the_switcher_and_the_global_library() {
    let h = Harness::new();
    let mut app = h.start();
    assert_eq!(app.open_project().unwrap(), None);
    let sent = sent(&app, MOTIVATING);
    let codes: Vec<String> = sent.places.iter().map(|place| place.place.code()).collect();
    for place in ["app", "library/products"] {
        assert!(
            codes.iter().any(|code| code == place),
            "{place} not sent: {codes:?}"
        );
    }
    h.answer(answer_with(
        &sent,
        serde_json::json!([
            {"text": "Open or create a project in the **project switcher**.", "place": "app", "anchor": "open-project"},
            {"text": "Or create a global product on **Global library** › **Products**.", "place": "library/products", "anchor": "new-product"},
        ]),
    ));
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    let page = app.help_page(asked.conversation).unwrap();
    let steps = &page.turns[0].steps;
    assert_eq!(steps.len(), 2);

    // The switcher: lit on every screen, the card holding the step.
    let switcher = steps[0].pointer.unwrap();
    let moved = app
        .show_help_step(
            switcher,
            &steps[0].text,
            asked.conversation,
            NOTHING_OPEN,
            false,
        )
        .unwrap();
    assert_eq!(moved, PointerMove::Stay);
    let card = app.pointer().unwrap();
    assert_eq!(card.answer, Some(asked.conversation), "Back to the answer");
    assert_eq!(card.blocked, None);
    assert_eq!(app.pointer_step(), Some(steps[0].text.as_str()));
    let anchor = TourAnchor::Control(Control::OpenProject);
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(anchor)));

    // Global library › Products needs no project: it opens and lights.
    let library = steps[1].pointer.unwrap();
    let moved = app
        .show_help_step(
            library,
            &steps[1].text,
            asked.conversation,
            NOTHING_OPEN,
            false,
        )
        .unwrap();
    assert_eq!(
        moved,
        PointerMove::Open(GuidePlace::Library(LibraryTab::Products))
    );
    let anchor = TourAnchor::Control(Control::NewProduct);
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(anchor)));
    assert_eq!(app.pointer_step(), Some(steps[1].text.as_str()));
    app.close_pointer();
    assert_eq!(app.pointer_step(), None);
}

#[test]
fn a_step_with_a_place_alone_opens_it_and_lights_nothing_and_a_blocked_one_says_why() {
    let h = Harness::new();
    let mut app = h.start();
    let conversation = HelpConversationId::new();
    let costs = crate::HelpPointer {
        place: CatalogPlace::At(GuidePlace::Screen(Destination::Costs)),
        anchor: None,
    };
    let moved = app
        .show_help_step(costs, "Open Costs.", conversation, NOTHING_OPEN, false)
        .unwrap();
    assert_eq!(
        moved,
        PointerMove::Open(GuidePlace::Screen(Destination::Costs))
    );
    let card = app.pointer().unwrap();
    assert_eq!((card.anchor, card.title), (None, None));
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Center));
    assert_eq!(app.lit_anchor(), None);

    // Products needs an open project: the reason, and the switcher.
    let products = crate::HelpPointer {
        place: CatalogPlace::At(GuidePlace::Screen(Destination::Products)),
        anchor: Some(TourAnchor::Control(Control::NewProduct)),
    };
    let moved = app
        .show_help_step(
            products,
            "Click New product.",
            conversation,
            NOTHING_OPEN,
            false,
        )
        .unwrap();
    assert_eq!(moved, PointerMove::Stay, "no empty screen opens");
    let card = app.pointer().unwrap();
    assert_eq!(card.blocked, Some(crate::PlaceBlock::NoProject));
    assert!(card.offers[0].is_some());
    // A link's pointer has no step and no way back.
    app.show_pointer(crate::PointerTarget::switcher(), NOTHING_OPEN, false)
        .unwrap();
    assert_eq!(app.pointer().unwrap().answer, None);
    assert_eq!(app.pointer_step(), None);
}

#[test]
fn show_me_never_starts_during_a_tour() {
    let h = Harness::new();
    let mut app = h.start();
    app.start_tour(bardo_domain::TourId::Welcome, Destination::Overview, false)
        .unwrap();
    let pointer = crate::HelpPointer {
        place: CatalogPlace::EveryScreen,
        anchor: Some(TourAnchor::Control(Control::OpenProject)),
    };
    assert_eq!(
        app.show_help_step(pointer, "x", HelpConversationId::new(), NOTHING_OPEN, false),
        Err(crate::PointerError::TourRunning)
    );
}

// Delete and Clear.

#[test]
fn delete_waits_for_an_answer_on_its_way_and_takes_what_the_job_kept() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(plain_answer(&sent));
    *h.text.delay.lock().unwrap() = Duration::from_secs(1);
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    assert!(matches!(
        app.delete_help_conversation(asked.conversation),
        Err(HelpDeleteError::Busy)
    ));
    assert!(matches!(
        app.clear_help_questions(),
        Err(HelpDeleteError::Busy)
    ));
    done(&app, asked.job);
    *h.text.delay.lock().unwrap() = Duration::ZERO;

    app.delete_help_conversation(asked.conversation).unwrap();
    assert!(app.help_page(asked.conversation).unwrap().is_empty());
    // The queue reads the jobs again on its next tick.
    let job = || {
        app.jobs()
            .into_iter()
            .find(|job| job.id() == asked.job)
            .unwrap()
    };
    arriving::wait_until("the job's copy is read again", || job().payload() == "{}");
    assert_eq!(job().checkpoint(), None);
}
