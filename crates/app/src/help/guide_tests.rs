//! Ask Bardo in the Guide (#422): the field's rows and what Enter does,
//! the answer page, *Your questions*, and an answer's *Show me*.

use std::time::SystemTime;

use bardo_domain::{
    HelpConversationId, HelpModel, HelpQuestionId, JobFailureKind, JobState, Money, Provider,
    ProviderFailure, ProviderFailureKind, SavedHelpQuestion, UiLanguage,
};

use super::*;
use crate::costs::BudgetConsent;
use crate::guide::GuideExcerpt;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::arriving;
use crate::{
    AnswerStep, Bardo, CatalogPlace, Control, Destination, GuidePlace, HelpAskError, LibraryTab,
    PlaceBlock, PlaceState, PointerMove, Spot, Step, TourAnchor,
};

/// The question the feature was asked for (docs/spec/ask-bardo.md,
/// "Goal").
const MOTIVATING: &str = "I want an ad for a product, why can't I create one?";
const QUESTION: &str = "How do I create a product?";
const PRODUCTS: Option<GuidePlace> = Some(GuidePlace::Screen(Destination::Products));
const NOTHING_OPEN: PlaceState = PlaceState {
    project_open: false,
    video_open: false,
};

fn an_answer(sent: &HelpSent) -> String {
    let source = sent
        .units()
        .map(GuideExcerpt::source)
        .find(|source| source.contains('#'))
        .expect("a section was sent");
    serde_json::json!({
        "kind": "answer",
        "reply": "Products live in the library.",
        "steps": [{"text": "Open the library and add a product.", "place": "", "anchor": ""}],
        "sources": [source],
        "look": [],
    })
    .to_string()
}

/// Asks `typed` as the Guide does and waits for the fake's answer.
fn asked(h: &Harness, app: &Bardo, typed: &str) -> HelpAsked {
    let sent = app.help_draft(typed, None, None, None).unwrap();
    h.answer(an_answer(&sent));
    let asked = app
        .ask_help_typed(typed, None, None, None, BudgetConsent::Ask)
        .unwrap();
    done(app, asked.job);
    asked
}

fn hit(page: &str) -> crate::GuideHit {
    crate::GuideHit {
        page: page.to_owned(),
        section: None,
        page_title: page.to_owned(),
        section_title: None,
        snippet: String::new(),
    }
}

fn ask_row(state: AskState) -> AskRow {
    AskRow {
        model: HelpModel::Quick,
        bound: Some(Money::from_cents(1)),
        state,
    }
}

fn saved_row() -> SavedRow {
    SavedRow {
        conversation: HelpConversationId::new(),
        question: QUESTION.to_owned(),
        asked_at: SystemTime::now(),
    }
}

#[test]
fn typing_lists_the_ask_row_over_the_guides_sections_and_sends_nothing() {
    let h = Harness::new();
    let app = h.start();
    assert!(app.help_field("   ", PRODUCTS, None).rows.is_empty());
    let mut typed = String::new();
    for c in MOTIVATING.chars() {
        typed.push(c);
        let field = app.help_field(&typed, PRODUCTS, None);
        // The row is above the results, never among them.
        assert!(matches!(field.rows[0], FieldRow::Ask(_)), "{typed:?}");
        assert!(
            field.rows[1..]
                .iter()
                .all(|row| matches!(row, FieldRow::Hit(_)))
        );
    }
    let field = app.help_field(MOTIVATING, PRODUCTS, None);
    let ask = field.ask().unwrap();
    assert_eq!(ask.model, HelpModel::Quick);
    assert_eq!(ask.state, AskState::Ready);
    // The bound of the request asking now would send.
    let sent = app.help_draft(MOTIVATING, PRODUCTS, None, None).unwrap();
    assert_eq!(ask.bound, app.help_bound(&sent).unwrap());
    assert!(ask.bound.is_some());
    assert!(field.rows.len() > 1, "the guide's sections list under it");

    assert!(h.text.requests().is_empty(), "typing reached the network");
    assert!(app.help_job().is_none());
    assert!(app.help_conversations().unwrap().is_empty());
}

#[test]
fn enter_alone_never_asks() {
    let h = Harness::new();
    let app = h.start();
    // With sections listed, Enter opens the first, as it always did.
    let field = app.help_field(MOTIVATING, PRODUCTS, None);
    let FieldRow::Hit(first) = &field.rows[1] else {
        panic!("no section listed");
    };
    assert_eq!(
        field.enter(FieldHighlight::Resting),
        Some(FieldPick::Open {
            page: first.page.clone(),
            section: first.section.clone(),
        })
    );
    // With nothing but the Ask Bardo row, Enter does nothing.
    let alone = app.help_field("zzzqqq xkcdwv", PRODUCTS, None);
    assert_eq!(alone.rows.len(), 1);
    assert_eq!(alone.resting(), None);
    assert_eq!(alone.enter(FieldHighlight::Resting), None);
    // Whatever rows there are, the row at rest is never Ask Bardo.
    for field in [
        HelpField::new(None, Some(ask_row(AskState::Ready)), Vec::new()),
        HelpField::new(None, Some(ask_row(AskState::Ready)), vec![hit("a")]),
        HelpField::new(Some(saved_row()), Some(ask_row(AskState::Ready)), vec![]),
        HelpField::new(
            Some(saved_row()),
            Some(ask_row(AskState::Ready)),
            vec![hit("a"), hit("b")],
        ),
    ] {
        assert_ne!(field.enter(FieldHighlight::Resting), Some(FieldPick::Ask));
        if let Some(at) = field.resting() {
            assert!(!matches!(field.rows[at], FieldRow::Ask(_)));
        }
    }
    assert!(h.text.requests().is_empty());
    assert!(app.help_job().is_none());
}

#[test]
fn the_arrows_a_click_and_ctrl_enter_reach_the_ask_row() {
    let field = HelpField::new(
        None,
        Some(ask_row(AskState::Ready)),
        vec![hit("a"), hit("b")],
    );
    // At rest on the first section; ↑ moves onto the row above it.
    assert_eq!(field.row(FieldHighlight::Resting), Some(1));
    let up = field.step(FieldHighlight::Resting, Step::Previous);
    assert_eq!(up, FieldHighlight::On(RowKey::Ask));
    assert_eq!(field.enter(up), Some(FieldPick::Ask));
    // It stays at the top, and ↓ goes back down the sections.
    assert_eq!(field.step(up, Step::Previous), up);
    let down = field.step(up, Step::Next);
    assert_eq!(down, FieldHighlight::On(RowKey::Hit(0)));
    let last = field.step(field.step(down, Step::Next), Step::Next);
    assert_eq!(last, FieldHighlight::On(RowKey::Hit(1)));
    assert_eq!(
        field.enter(last),
        Some(FieldPick::Open {
            page: "b".to_owned(),
            section: None
        })
    );
    // A click on the row, and Ctrl+Enter wherever the keyboard is.
    assert_eq!(field.pick(0), Some(FieldPick::Ask));
    assert_eq!(field.ctrl_enter(), Some(FieldPick::Ask));

    // With only the row listed, either arrow moves onto it.
    let alone = HelpField::new(None, Some(ask_row(AskState::Ready)), Vec::new());
    for step in [Step::Previous, Step::Next] {
        let on = alone.step(FieldHighlight::Resting, step);
        assert_eq!(on, FieldHighlight::On(RowKey::Ask));
        assert_eq!(alone.enter(on), Some(FieldPick::Ask));
    }
    assert_eq!(
        HelpField::default().step(FieldHighlight::Resting, Step::Next),
        FieldHighlight::Resting
    );
}

#[test]
fn the_keyboard_stays_on_its_row_when_the_rows_around_it_change() {
    let before = HelpField::new(None, Some(ask_row(AskState::Ready)), vec![hit("a")]);
    let on_hit = before.step(FieldHighlight::Resting, Step::Next);
    assert_eq!(on_hit, FieldHighlight::On(RowKey::Hit(0)));
    // A saved answer appears first: the first section is one row lower,
    // and Enter still opens it rather than asking.
    let saved = saved_row();
    let after = HelpField::new(
        Some(saved.clone()),
        Some(ask_row(AskState::Ready)),
        vec![hit("a")],
    );
    assert_eq!(after.row(on_hit), Some(2));
    assert_eq!(
        after.enter(on_hit),
        Some(FieldPick::Open {
            page: "a".to_owned(),
            section: None
        })
    );
    // A row that is gone puts the keyboard back to rest, never on Ask.
    let on_saved = FieldHighlight::On(RowKey::Saved);
    assert_eq!(
        after.enter(on_saved),
        Some(FieldPick::Saved(saved.conversation))
    );
    assert_eq!(before.row(on_saved), before.resting());
    let gone = FieldHighlight::On(RowKey::Hit(7));
    assert_eq!(before.row(gone), before.resting());
    assert_ne!(before.enter(gone), Some(FieldPick::Ask));
}

#[test]
fn without_the_apps_claude_key_the_row_says_so_and_a_projects_key_is_not_used() {
    let h = Harness::new();
    let mut app = h.start();
    app.remove_provider_key(Provider::Claude).unwrap();
    let project = app
        .create_project(bardo_domain::ProjectDraft {
            name: "Brand".into(),
            color: bardo_domain::ProjectColor::Teal,
        })
        .unwrap();
    app.save_project_key(
        project.id,
        Provider::Claude,
        "sk-ant-api03-own-project-key-0002",
    )
    .unwrap();
    let field = app.help_field(QUESTION, PRODUCTS, None);
    let ask = field.ask().unwrap();
    assert_eq!(ask.state, AskState::MissingKey);
    // The row leads to Settings › API keys; nothing asks.
    assert_eq!(field.pick(0), Some(FieldPick::AddKey));
    assert_eq!(field.ctrl_enter(), None);
    assert!(matches!(
        app.ask_help_typed(QUESTION, PRODUCTS, None, None, BudgetConsent::Ask),
        Err(HelpAskError::MissingKey)
    ));
    // The guide's sections still list and open.
    assert!(matches!(
        field.enter(FieldHighlight::Resting),
        Some(FieldPick::Open { .. })
    ));
    assert!(h.text.requests().is_empty());
}

#[test]
fn while_a_question_is_answered_the_row_is_disabled_and_the_page_offers_stop() {
    let h = Harness::new();
    let app = h.start();
    let sent = app.help_draft(QUESTION, None, None, None).unwrap();
    h.answer(an_answer(&sent));
    *h.text.delay.lock().unwrap() = std::time::Duration::from_secs(5);
    let asked = app
        .ask_help_typed(QUESTION, None, None, None, BudgetConsent::Ask)
        .unwrap();
    arriving::wait_until("the request left", || h.text.requests().len() == 1);

    let field = app.help_field("Another question about channels", None, None);
    assert_eq!(field.ask().unwrap().state, AskState::Busy);
    assert_eq!(field.pick(0), None);
    assert_eq!(field.ctrl_enter(), None);
    let on_ask = field.step(FieldHighlight::Resting, Step::Previous);
    assert_eq!(field.enter(on_ask), None);

    // The page shows the question and waits; the list leads with it.
    let page = app.help_page(asked.conversation).unwrap().unwrap();
    assert!(page.turns.is_empty());
    let pending = page.pending.unwrap();
    assert_eq!(pending.job, asked.job);
    assert_eq!(pending.question, QUESTION);
    assert_eq!(pending.state, HelpPendingState::Waiting);
    assert_eq!(page.follow_up, FollowUp::Open(AskState::Busy));
    let list = app.help_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].conversation, asked.conversation);
    assert!(list[0].waiting);
    assert_eq!(list[0].questions, 0);

    // Stop gives the request up: nothing of it stays in the Guide.
    app.cancel_job(asked.job).unwrap();
    let stopped = arriving::ended(&app, asked.job);
    *h.text.delay.lock().unwrap() = std::time::Duration::ZERO;
    assert_eq!(stopped.state(), JobState::Cancelled);
    assert_eq!(app.help_pending(), None);
    assert_eq!(app.help_page(asked.conversation).unwrap(), None);
    assert!(app.help_list().unwrap().is_empty());
    assert_eq!(
        app.help_field(QUESTION, None, None).ask().unwrap().state,
        AskState::Ready
    );
}

#[test]
fn a_failure_shows_its_reason_and_try_again_answers() {
    let h = Harness::new();
    let app = h.start();
    let sent = app.help_draft(QUESTION, None, None, None).unwrap();
    *h.text.failures.lock().unwrap() = vec![Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "Claude declined to answer",
    ))];
    let asked = app
        .ask_help_typed(QUESTION, None, None, None, BudgetConsent::Ask)
        .unwrap();
    assert_eq!(wait_done(&app, asked.job).state(), JobState::Failed);

    let page = app.help_page(asked.conversation).unwrap().unwrap();
    let pending = page.pending.unwrap();
    let HelpPendingState::Failed { kind, detail } = &pending.state else {
        panic!("not failed: {:?}", pending.state);
    };
    assert_eq!(*kind, JobFailureKind::Declined);
    assert!(detail.contains("declined"));
    assert!(!detail.contains(QUESTION));
    // A failed question is not one of Your questions, and the row is free
    // again.
    assert!(app.help_list().unwrap().is_empty());
    assert_eq!(page.follow_up, FollowUp::Open(AskState::Ready));

    h.answer(an_answer(&sent));
    app.retry_job(pending.job).unwrap();
    done(&app, pending.job);
    let page = app.help_page(asked.conversation).unwrap().unwrap();
    assert_eq!(page.pending, None);
    assert_eq!(page.turns.len(), 1);
    assert_eq!(page.turns[0].turn.question, QUESTION);
}

#[test]
fn a_saved_answer_is_listed_first_and_shows_again_with_no_call() {
    let h = Harness::new();
    let app = h.start();
    let first = asked(&h, &app, QUESTION);
    assert_eq!(h.text.requests().len(), 1);

    // The same question, typed again in other letters.
    let field = app.help_field("  how do I CREATE a product?  ", None, None);
    let FieldRow::Saved(saved) = &field.rows[0] else {
        panic!("the saved answer is not first: {:?}", field.rows[0]);
    };
    assert_eq!(saved.conversation, first.conversation);
    assert_eq!(saved.question, QUESTION);
    assert!(matches!(field.rows[1], FieldRow::Ask(_)));
    // Enter shows it; asking again stays a deliberate, paid choice.
    assert_eq!(
        field.enter(FieldHighlight::Resting),
        Some(FieldPick::Saved(first.conversation))
    );
    assert_eq!(field.ctrl_enter(), Some(FieldPick::Ask));

    let page = app.help_page(first.conversation).unwrap().unwrap();
    assert_eq!(page.pending, None);
    assert_eq!(page.follow_up, FollowUp::Open(AskState::Ready));
    let turn = &page.turns[0];
    assert_eq!(turn.turn.question, QUESTION);
    let answer = turn.turn.answer.as_ref().unwrap();
    assert_eq!(answer.reply, "Products live in the library.");
    assert_eq!(turn.turn.model, bardo_ai::claude::QUICK_MODEL);
    assert!(turn.turn.billed.is_some());
    assert!(!turn.turn.older_version);
    // Its source names the page and the section as the guide does.
    assert_eq!(turn.sources.len(), 1);
    let source = &turn.sources[0];
    let page_of = app.guide().page(&source.page).unwrap();
    let section = page_of.section(source.section.as_deref().unwrap()).unwrap();
    assert_eq!(
        source.title,
        Some(format!("{} › {}", page_of.title, section.title))
    );
    assert_eq!(h.text.requests().len(), 1, "shown again with no call");

    let list = app.help_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].question, QUESTION);
    assert_eq!((list[0].questions, list[0].waiting), (1, false));
}

/// A question saved by another version of Bardo, whose guide and catalog
/// had things this one has not.
fn save_old_question(app: &Bardo) -> HelpConversationId {
    let conversation = HelpConversationId::new();
    let answer = serde_json::json!({
        "kind": "answer",
        "reply": "Do **this**.",
        "steps": [
            {"text": "Here.", "place": "library/products", "anchor": "new-product"},
            {"text": "A place that is gone.", "place": "no-such-place", "anchor": "new-product"},
            {"text": "An anchor that is gone.", "place": "library/products", "anchor": "no-such-anchor"},
        ],
        "sources": ["products#library", "products#no-such-section", "no-such-page#intro"],
    })
    .to_string();
    app.help
        .save_help_question(&SavedHelpQuestion {
            id: HelpQuestionId::new(),
            owner: app.profile().id,
            conversation,
            question: "Where do products live?".to_owned(),
            asked_from: Some("no-such-place".to_owned()),
            language: UiLanguage::EnUs,
            answer,
            model: "claude-haiku-5-5".to_owned(),
            version: "0.0.1".to_owned(),
            costs: Vec::new(),
            billed: Some(Money::from_micros(2_100)),
            job: None,
            asked_at: SystemTime::now(),
        })
        .unwrap();
    conversation
}

#[test]
fn a_saved_answer_shows_its_dead_pointers_and_sources_as_text_and_says_it_is_older() {
    let h = Harness::new();
    let app = h.start();
    let conversation = save_old_question(&app);
    let page = app.help_page(conversation).unwrap().unwrap();
    let turn = &page.turns[0];
    assert!(turn.turn.older_version, "it offers Ask again");
    let steps = &turn.turn.answer.as_ref().unwrap().steps;
    assert!(steps[0].pointer.is_some_and(|p| p.anchor.is_some()));
    // The place is gone: the step is its text. The anchor is gone: Show me
    // opens the place and lights nothing.
    assert_eq!(steps[1].pointer, None);
    assert_eq!(steps[1].text, "A place that is gone.");
    assert!(steps[2].pointer.is_some_and(|p| p.anchor.is_none()));
    let titles: Vec<_> = turn.sources.iter().map(|s| s.title.is_some()).collect();
    assert_eq!(titles, [true, false, false]);
    assert_eq!(turn.sources[1].source, "products#no-such-section");
    assert!(h.text.requests().is_empty());
    // Copy gives the answer without its marks.
    assert_eq!(
        turn.turn.answer.as_ref().unwrap().as_plain_text(),
        "Do this.\n1. Here.\n2. A place that is gone.\n3. An anchor that is gone."
    );
}

#[test]
fn with_no_project_open_the_motivating_question_gets_the_reason_and_both_pointers() {
    let h = Harness::new();
    let mut app = h.start();
    let sent = app.help_draft(MOTIVATING, PRODUCTS, None, None).unwrap();
    assert!(!sent.state.project_open);
    let anchor_name = |place: &str, anchor: &str| {
        let place = sent
            .sent_place(place)
            .unwrap_or_else(|| panic!("{place} not sent"));
        place
            .anchors
            .iter()
            .find(|(code, _)| code == anchor)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| panic!("{anchor} not sent"))
    };
    let switcher = anchor_name("app", "open-project");
    let new_product = anchor_name("library/products", "new-product");
    let source = sent
        .units()
        .map(GuideExcerpt::source)
        .find(|source| source.starts_with("products#"))
        .expect("a section of the Products page was sent");
    h.answer(
        serde_json::json!({
            "kind": "answer",
            "reply": "No project is open, and a product belongs to a project.",
            "steps": [
                {
                    "text": format!("Open or create a project: **{switcher}**."),
                    "place": "app",
                    "anchor": "open-project",
                },
                {
                    "text": format!("Or create a global product with **{new_product}**."),
                    "place": "library/products",
                    "anchor": "new-product",
                },
            ],
            "sources": [source],
            "look": [],
        })
        .to_string(),
    );
    let asked = app
        .ask_help_typed(MOTIVATING, PRODUCTS, None, None, BudgetConsent::Ask)
        .unwrap();
    done(&app, asked.job);
    assert_eq!(h.text.requests().len(), 1);

    let page = app.help_page(asked.conversation).unwrap().unwrap();
    let turn = page.turns[0].turn.clone();
    assert_eq!(turn.asked_from.as_deref(), Some("products"));
    let answer = turn.answer.unwrap();
    assert_eq!(answer.kind, AnswerKind::Answer);
    assert!(answer.reply.starts_with("No project is open"));
    assert!(!answer.unconfirmed && !answer.unknown_names);
    assert_eq!(answer.steps.len(), 2);

    // Show me on the first step lights the project switcher, where the
    // user is; its card says the step and leads back to the answer.
    let step = |n: usize| AnswerStep {
        conversation: asked.conversation,
        question: turn.id,
        step: n,
    };
    let first = answer.steps[0].pointer.unwrap();
    assert_eq!(first.place, CatalogPlace::EveryScreen);
    let moved = app.show_answer_step(step(0), first, &answer.steps[0].text, NOTHING_OPEN, false);
    assert_eq!(moved, Ok(PointerMove::Stay));
    let open_project = TourAnchor::Control(Control::OpenProject);
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(open_project)));
    let card = app.pointer().unwrap();
    assert_eq!(card.from_answer, Some(step(0)));
    assert_eq!(card.blocked, None);
    assert_eq!(app.pointer_step_text(), Some(answer.steps[0].text.as_str()));

    // The second opens Global library › Products and lights New product,
    // with no project open.
    let second = answer.steps[1].pointer.unwrap();
    let moved = app.show_answer_step(step(1), second, &answer.steps[1].text, NOTHING_OPEN, false);
    assert_eq!(
        moved,
        Ok(PointerMove::Open(GuidePlace::Library(LibraryTab::Products)))
    );
    let lit = TourAnchor::Control(Control::NewProduct);
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(lit)));
    assert_eq!(app.lit_anchor(), Some(lit));
    assert_eq!(app.pointer().unwrap().from_answer, Some(step(1)));
    assert_eq!(app.pointer_step_text(), Some(answer.steps[1].text.as_str()));
    app.close_pointer();
    assert_eq!(app.pointer_step_text(), None);
    assert_eq!(h.text.requests().len(), 1, "pointing asks nothing");
}

#[test]
fn an_answers_step_to_a_place_that_cannot_be_used_says_why_and_still_leads_back() {
    let h = Harness::new();
    let mut app = h.start();
    let from = AnswerStep {
        conversation: HelpConversationId::new(),
        question: HelpQuestionId::new(),
        step: 2,
    };
    let products = CatalogPlace::At(GuidePlace::Screen(Destination::Products));
    // A step that names the place alone, with no project open.
    let place_only = HelpPointer {
        place: products,
        anchor: None,
    };
    let moved = app.show_answer_step(from, place_only, "Open Products.", NOTHING_OPEN, false);
    assert_eq!(moved, Ok(PointerMove::Stay), "no empty screen opens");
    let card = app.pointer().unwrap();
    assert_eq!(card.blocked, Some(PlaceBlock::NoProject));
    assert_eq!((card.anchor, card.title), (None, None));
    assert_eq!(card.from_answer, Some(from));
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Center));
    assert_eq!(app.pointer_step_text(), Some("Open Products."));
    // It offers the switcher, and no same control elsewhere.
    let [fix, instead] = card.offers;
    assert_eq!(instead, None);
    let offer = fix.unwrap();
    // The offer's card is about the switcher, not the step, and still
    // leads back to the answer.
    let moved = app.follow_pointer_offer(offer.target, NOTHING_OPEN, false);
    assert_eq!(moved, Ok(PointerMove::Stay));
    let card = app.pointer().unwrap();
    assert_eq!(card.from_answer, Some(from));
    assert_eq!(card.target(), Some(offer.target));
    assert_eq!(app.pointer_step_text(), None);

    // With a project open, the same step opens the place, lights nothing
    // and keeps the card in the middle.
    let open = PlaceState {
        project_open: true,
        video_open: false,
    };
    let moved = app.show_answer_step(from, place_only, "Open Products.", open, false);
    assert_eq!(
        moved,
        Ok(PointerMove::Open(GuidePlace::Screen(Destination::Products)))
    );
    assert_eq!(app.pointer_spot(|_| true), Some(Spot::Center));
    assert_eq!(app.lit_anchor(), None);
    // A plain pointer has no answer to go back to.
    let target = crate::PointerTarget::switcher();
    app.show_pointer(target, NOTHING_OPEN, false).unwrap();
    assert_eq!(app.pointer().unwrap().from_answer, None);
    assert_eq!(app.pointer_step_text(), None);
    // Never over a tour, as any pointer.
    app.start_tour(bardo_domain::TourId::Welcome, Destination::Overview, false)
        .unwrap();
    assert!(
        app.show_answer_step(from, place_only, "Open Products.", open, false)
            .is_err()
    );
}

#[test]
fn a_follow_up_joins_its_conversation_and_after_ten_questions_a_new_one_starts() {
    let h = Harness::new();
    let app = h.start();
    let first = asked(&h, &app, QUESTION);
    for n in 1..MAX_CONVERSATION {
        let page = app.help_page(first.conversation).unwrap().unwrap();
        assert_eq!(page.turns.len(), n);
        assert_eq!(page.follow_up, FollowUp::Open(AskState::Ready));
        let typed = format!("And after that, step {n}?");
        let follow_up = Some(first.conversation);
        // The follow-up's own price, with the conversation sent along.
        let row = app.help_ask_row(&typed, None, None, follow_up);
        let sent = app.help_draft(&typed, None, None, follow_up).unwrap();
        assert_eq!(sent.earlier.len(), n);
        assert_eq!(row.bound, app.help_bound(&sent).unwrap());
        h.answer(an_answer(&sent));
        let asked = app
            .ask_help_typed(&typed, None, None, follow_up, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(asked.conversation, first.conversation);
        done(&app, asked.job);
    }
    let page = app.help_page(first.conversation).unwrap().unwrap();
    assert_eq!(page.turns.len(), MAX_CONVERSATION);
    assert_eq!(page.follow_up, FollowUp::Full);
    let list = app.help_list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].question, QUESTION, "named after its first question");
    assert_eq!(list[0].questions, MAX_CONVERSATION);

    // Delete removes it; Clear my questions removes all.
    let other = asked(&h, &app, "How do I add a channel?");
    assert_eq!(app.help_list().unwrap()[0].conversation, other.conversation);
    app.delete_help_conversation(first.conversation).unwrap();
    assert_eq!(app.help_page(first.conversation).unwrap(), None);
    assert_eq!(app.help_list().unwrap().len(), 1);
    app.clear_help_questions().unwrap();
    assert!(app.help_list().unwrap().is_empty());
    assert_eq!(app.help_page(other.conversation).unwrap(), None);
}

#[test]
fn the_rows_price_is_never_less_than_the_bound() {
    for language in UiLanguage::ALL {
        let texts = crate::Catalog::load(language);
        // Below a cent it says so; from a cent up it rounds up, so what
        // is billed never passes what was shown.
        let under = texts.help_bound(Some(Money::from_micros(2_100)));
        assert!(under.contains("0.01") || under.contains("0,01"), "{under}");
        let cent = texts.help_bound(Some(Money::from_cents(1)));
        assert_ne!(cent, under, "{language}: a whole cent is not under a cent");
        let up_to = texts.help_bound(Some(Money::from_micros(151_000)));
        assert!(up_to.contains("0.16") || up_to.contains("0,16"), "{up_to}");
        let exact = texts.help_bound(Some(Money::from_cents(16)));
        assert_eq!(exact, up_to);
        assert!(!texts.help_bound(None).is_empty());
    }
}

#[test]
fn ctrl_f1_and_ctrl_enter_are_listed_with_the_shortcuts() {
    let guide: Vec<&[&str]> = crate::SHORTCUTS
        .iter()
        .filter(|group| group.name == crate::Text::ShortcutGroup("guide"))
        .flat_map(|group| group.shortcuts)
        .map(|shortcut| shortcut.keys)
        .collect();
    assert!(guide.contains(&["Ctrl+F1"].as_slice()));
    assert!(guide.contains(&["Ctrl+Enter"].as_slice()));
}
