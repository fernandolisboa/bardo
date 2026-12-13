//! The help job (#421): what a question pays for, what it keeps and what
//! it saves.

use std::sync::{Arc, Mutex};

use bardo_domain::{
    BilledUse, CostPurpose, CostRepository as _, HelpConversationId, JobState, KeyPayer, Metered,
    Money, ProjectColor, ProjectDraft, Provider, ProviderFailure, ProviderFailureKind, TextEffort,
    TextModel, TokenUsage,
};

use super::*;
use crate::costs::BudgetConsent;
use crate::guide::GuideExcerpt;
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::arriving;
use crate::{Bardo, HelpAskError, HelpTurn};

const QUESTION: &str = "How do I create a product?";

fn sent(app: &Bardo, typed: &str) -> HelpSent {
    let situation = app.help_situation(None, None);
    app.help_sent(app.guide(), typed, &situation, Vec::new())
}

/// A source the question sent: the answer cites it.
fn a_source(sent: &HelpSent) -> String {
    sent.units()
        .map(GuideExcerpt::source)
        .find(|source| source.contains('#'))
        .expect("a section was sent")
}

/// A section of the guide the question did not send: a look asks for it.
fn a_section_not_sent(app: &Bardo, sent: &HelpSent) -> String {
    app.guide()
        .pages()
        .iter()
        .flat_map(|page| {
            page.sections
                .iter()
                .map(move |section| GuideExcerpt::of(page, Some(section)))
        })
        .find(|unit| unit.words > 0 && unit.words <= 500 && !sent.was_sent(&unit.source()))
        .map(|unit| unit.source())
        .expect("a section that was not sent")
}

fn answer(sent: &HelpSent) -> String {
    let sources: Vec<String> = sent
        .units()
        .map(GuideExcerpt::source)
        .filter(|source| source.contains('#'))
        .take(1)
        .collect();
    serde_json::json!({
        "kind": "answer",
        "reply": "Products live in the library.",
        "steps": [{"text": "Open the library and add a product.", "place": "", "anchor": ""}],
        "sources": sources,
        "look": [],
    })
    .to_string()
}

fn look(section: &str) -> String {
    serde_json::json!({
        "kind": "look",
        "reply": "",
        "steps": [],
        "sources": [],
        "look": [section],
    })
    .to_string()
}

/// What the second call answers: no look field in its schema.
fn second_answer(sent: &HelpSent) -> String {
    serde_json::json!({
        "kind": "answer",
        "reply": "After the second look: products live in the library.",
        "steps": [],
        "sources": [a_source(sent)],
    })
    .to_string()
}

/// A usual reply's size.
fn usual_usage(h: &Harness) {
    *h.text.usage.lock().unwrap() = TokenUsage {
        input_tokens: 12_480,
        output_tokens: 388,
        cached_input_tokens: 0,
    };
}

fn help_costs(app: &Bardo) -> Vec<bardo_domain::CostRecord> {
    app.cost_book
        .costs
        .recent_costs(app.profile().id, CostPurpose::Help, 50)
        .unwrap()
}

fn billed(records: &[bardo_domain::CostRecord]) -> Money {
    records.iter().map(|record| record.cost.amount()).sum()
}

fn turns(app: &Bardo, conversation: HelpConversationId) -> Vec<HelpTurn> {
    app.help_conversation(conversation).unwrap()
}

#[test]
fn a_question_answered_at_once_pays_one_quick_call_under_help_and_is_saved() {
    let h = Harness::new();
    usual_usage(&h);
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(answer(&sent));
    let bound = app
        .help_bound(&sent)
        .unwrap()
        .expect("the quick model has a rate");

    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);

    let requests = h.text.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].model, TextModel::Quick);
    assert_eq!(requests[0].effort, TextEffort::Lowest);
    let costs = help_costs(&app);
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].model, bardo_ai::claude::QUICK_MODEL);
    assert_eq!((costs[0].channel, costs[0].project), (None, None));
    assert_eq!(costs[0].origin.project, None);
    assert_eq!(costs[0].job, Some(asked.job));
    assert!(billed(&costs) <= bound, "{:?} > {bound:?}", billed(&costs));

    let saved = turns(&app, asked.conversation);
    assert_eq!(saved.len(), 1);
    let turn = &saved[0];
    assert_eq!(turn.question, QUESTION);
    assert_eq!(turn.model, bardo_ai::claude::QUICK_MODEL);
    assert_eq!(turn.billed, Some(billed(&costs)));
    assert!(!turn.older_version);
    let answer = turn.answer.as_ref().expect("the answer reads back");
    assert_eq!(answer.kind, AnswerKind::Answer);
    assert_eq!(answer.reply, "Products live in the library.");
    assert_eq!(answer.sources, [a_source(&sent)]);
    assert_eq!(
        app.help_answer_of_job(asked.job).unwrap().as_ref(),
        Some(turn)
    );
    // Asked again, it is listed first and costs nothing.
    assert_eq!(
        app.saved_help_answer("  how do I CREATE a product? ")
            .unwrap()
            .map(|turn| turn.id),
        Some(turn.id)
    );
    assert_eq!(app.saved_help_answer("Something else?").unwrap(), None);
}

#[test]
fn the_main_model_answers_when_chosen() {
    let h = Harness::new();
    let mut app = h.start();
    app.set_help_model(bardo_domain::HelpModel::Main).unwrap();
    let sent = sent(&app, QUESTION);
    h.answer(answer(&sent));
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    assert_eq!(h.text.requests()[0].model, TextModel::Main);
    assert_eq!(h.text.requests()[0].effort, TextEffort::Lowest);
}

#[test]
fn a_second_look_adds_its_sections_and_a_question_never_takes_more_than_two_calls() {
    let h = Harness::new();
    usual_usage(&h);
    let app = h.start();
    let sent = sent(&app, QUESTION);
    let section = a_section_not_sent(&app, &sent);
    h.answer(look(&section));
    h.answer(second_answer(&sent));
    let bound = app.help_bound(&sent).unwrap().unwrap();

    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);

    let requests = h.text.requests();
    assert_eq!(requests.len(), 2);
    assert!(
        !requests[0]
            .prompt
            .contains("The sections your second look asked for")
    );
    assert!(
        requests[1]
            .prompt
            .contains("The sections your second look asked for")
    );
    assert!(requests[1].prompt.contains("Your second look is spent"));
    let costs = help_costs(&app);
    assert_eq!(costs.len(), 2);
    assert!(billed(&costs) <= bound, "{:?} > {bound:?}", billed(&costs));
    let saved = turns(&app, asked.conversation);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].billed, Some(billed(&costs)));
    assert!(
        saved[0]
            .answer
            .as_ref()
            .unwrap()
            .reply
            .starts_with("After the second look")
    );
}

#[test]
fn the_most_a_question_can_bill_stays_under_its_bound() {
    // Both calls read the first call's whole request and write all
    // their room allows (the second call's request is larger). That the
    // estimate counts real requests high enough is for the real-key
    // checks: here the fake bills what it is told.
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    let estimate = app.help_estimate(&sent);
    assert!(estimate.second.input_tokens >= estimate.first.input_tokens);
    assert_eq!(estimate.second.output_tokens, estimate.first.output_tokens);
    *h.text.usage.lock().unwrap() = TokenUsage {
        input_tokens: estimate.first.input_tokens,
        output_tokens: estimate.first.output_tokens,
        cached_input_tokens: 0,
    };
    h.answer(look(&a_section_not_sent(&app, &sent)));
    h.answer(second_answer(&sent));
    let bound = app.help_bound(&sent).unwrap().unwrap();
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    assert_eq!(h.text.requests().len(), 2);
    assert!(billed(&help_costs(&app)) <= bound);
}

#[test]
fn try_again_after_a_failed_second_call_pays_for_that_call_only_even_after_a_restart() {
    let h = Harness::new();
    usual_usage(&h);
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(look(&a_section_not_sent(&app, &sent)));
    // The second call is refused, and billed for what it read.
    *h.text.failures.lock().unwrap() = vec![
        None,
        Some(ProviderFailure {
            billed: Some(Box::new(BilledUse {
                model: bardo_ai::claude::QUICK_MODEL.to_owned(),
                usage: Metered {
                    input_tokens: 14_000,
                    output_tokens: 20,
                    ..Metered::default()
                },
            })),
            ..ProviderFailure::new(ProviderFailureKind::Declined, "Claude declined to answer")
        }),
    ];
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    let failed = wait_done(&app, asked.job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(h.text.requests().len(), 2);
    // The refusal is billed, the first reply too.
    assert_eq!(help_costs(&app).len(), 2);
    assert_eq!(job::kept_replies(&failed), 1);
    assert!(turns(&app, asked.conversation).is_empty());

    // Bardo closes and starts again: the first reply is still kept.
    drop(app);
    let app = h.start();
    h.answer(second_answer(&sent));
    app.retry_job(asked.job).unwrap();
    done(&app, asked.job);
    let requests = h.text.requests();
    assert_eq!(requests.len(), 3, "only the second call was asked again");
    assert!(requests[2].prompt.contains("Your second look is spent"));
    let costs = help_costs(&app);
    assert_eq!(costs.len(), 3);
    let saved = turns(&app, asked.conversation);
    assert_eq!(saved.len(), 1);
    // The answer shows everything its job was billed, the refusal too.
    assert_eq!(saved[0].billed, Some(billed(&costs)));
}

#[test]
fn an_unreadable_second_answer_keeps_the_first_and_a_cut_one_is_billed() {
    let h = Harness::new();
    usual_usage(&h);
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(look(&a_section_not_sent(&app, &sent)));
    h.answer("not json".to_owned());
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    let failed = wait_done(&app, asked.job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(
        failed.failure().unwrap().kind,
        bardo_domain::JobFailureKind::UnexpectedAnswer
    );
    assert_eq!(job::kept_replies(&failed), 1);

    // Tried again, the second answer is cut at its limit: billed, and
    // the job ends with that reason.
    *h.text.failures.lock().unwrap() = vec![Some(ProviderFailure {
        billed: Some(Box::new(BilledUse {
            model: bardo_ai::claude::QUICK_MODEL.to_owned(),
            usage: Metered {
                input_tokens: 14_000,
                output_tokens: 4_000,
                ..Metered::default()
            },
        })),
        ..ProviderFailure::new(ProviderFailureKind::Unexpected, "the answer was cut")
    })];
    app.retry_job(asked.job).unwrap();
    let failed = wait_done(&app, asked.job);
    assert_eq!(failed.state(), JobState::Failed);
    assert_eq!(h.text.requests().len(), 3);
    let costs = help_costs(&app);
    assert_eq!(costs.len(), 3, "first, unreadable second, cut second");
    assert!(
        costs
            .iter()
            .any(|record| record.usage.output_tokens == 4_000)
    );
}

#[test]
fn an_answer_that_arrives_as_the_question_is_stopped_is_saved_and_never_paid_twice() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(answer(&sent));
    let mut conversation = None;
    let id = arriving::cancelled(&app, &h.text, || {
        let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
        conversation = Some(asked.conversation);
        asked.job
    });
    arriving::retry_refused(&app, id);
    assert!(matches!(
        app.ask_help(&sent, None, BudgetConsent::Ask),
        Err(HelpAskError::Busy)
    ));
    arriving::lands(&app, &h.text, id);
    // Paid for: saved all the same.
    assert_eq!(turns(&app, conversation.unwrap()).len(), 1);
    assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
    assert_eq!(h.text.requests().len(), 1, "never asked again");
    assert_eq!(turns(&app, conversation.unwrap()).len(), 1);
}

#[test]
fn a_second_call_given_up_by_stop_goes_on_from_the_first_reply() {
    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, QUESTION);
    h.answer(look(&a_section_not_sent(&app, &sent)));
    h.answer(second_answer(&sent));
    // Each reply takes a while: the second is stopped on its way.
    *h.text.delay.lock().unwrap() = std::time::Duration::from_secs(2);
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    arriving::wait_until("the second request left", || h.text.requests().len() == 2);
    app.cancel_job(asked.job).unwrap();
    let stopped = arriving::ended(&app, asked.job);
    *h.text.delay.lock().unwrap() = std::time::Duration::ZERO;
    assert_eq!(stopped.state(), JobState::Cancelled);
    assert_eq!(job::kept_replies(&stopped), 1);
    // Given up midway: billed as lost.
    assert_eq!(help_costs(&app).len(), 2);

    h.answer(second_answer(&sent));
    assert_eq!(arriving::retried(&app, asked.job).state(), JobState::Done);
    let requests = h.text.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[2].prompt.contains("Your second look is spent"));
    assert_eq!(turns(&app, asked.conversation).len(), 1);
}

#[test]
fn help_is_paid_with_the_apps_key_even_while_a_project_with_its_own_key_is_open() {
    const OWN_KEY: &str = "sk-ant-api03-own-project-key-0002";
    let h = Harness::new();
    let mut app = h.start();
    let project = app
        .create_project(ProjectDraft {
            name: "Brand".into(),
            color: ProjectColor::Teal,
        })
        .unwrap();
    app.save_project_key(project.id, Provider::Claude, OWN_KEY)
        .unwrap();
    assert_eq!(app.open_project().unwrap().map(|p| p.id), Some(project.id));
    // The project's budget is spent: it does not stop help.
    app.set_project_budget(project.id, Provider::Claude, "0")
        .unwrap();
    let sent = sent(&app, QUESTION);
    h.answer(answer(&sent));
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    assert_eq!(
        *h.text.keys.lock().unwrap(),
        ["sk-ant-api03-test-key-0001"],
        "sent with the app's key"
    );
    let costs = help_costs(&app);
    assert_eq!(costs[0].paid_by, KeyPayer::App);
    assert_eq!(costs[0].origin.project, None);
    assert_eq!((costs[0].channel, costs[0].project), (None, None));
}

#[test]
fn the_apps_claude_budget_asks_first() {
    let h = Harness::new();
    let app = h.start();
    app.set_budget(Provider::Claude, "0").unwrap();
    let sent = sent(&app, QUESTION);
    let Err(HelpAskError::OverBudget(estimate)) = app.ask_help(&sent, None, BudgetConsent::Ask)
    else {
        panic!("not asked first");
    };
    assert!(estimate.asks());
    assert!(h.text.requests().is_empty());
    assert!(app.help_job().is_none());
    h.answer(answer(&sent));
    let asked = app.ask_help(&sent, None, BudgetConsent::Confirmed).unwrap();
    done(&app, asked.job);
}

#[test]
fn asking_needs_the_apps_key_and_words() {
    let h = Harness::new();
    let mut app = h.start();
    assert!(matches!(
        app.ask_help(&sent(&app, "   "), None, BudgetConsent::Ask),
        Err(HelpAskError::Empty)
    ));
    app.remove_provider_key(Provider::Claude).unwrap();
    assert!(matches!(
        app.ask_help(&sent(&app, QUESTION), None, BudgetConsent::Ask),
        Err(HelpAskError::MissingKey)
    ));
}

#[test]
fn follow_ups_join_the_conversation_until_it_is_full_and_delete_and_clear_remove_them() {
    let h = Harness::new();
    let app = h.start();
    let first = sent(&app, QUESTION);
    h.answer(answer(&first));
    let asked = app.ask_help(&first, None, BudgetConsent::Ask).unwrap();
    done(&app, asked.job);
    let conversation = asked.conversation;

    for n in 1..MAX_CONVERSATION {
        let earlier = app.help_earlier(conversation).unwrap();
        assert_eq!(earlier.len(), n);
        assert_eq!(earlier[0].question, QUESTION);
        assert!(
            earlier[0]
                .answer
                .starts_with("Products live in the library.")
        );
        let situation = app.help_situation(None, None);
        let follow_up = app.help_sent(app.guide(), "And after that?", &situation, earlier);
        h.answer(answer(&follow_up));
        let asked = app
            .ask_help(&follow_up, Some(conversation), BudgetConsent::Ask)
            .unwrap();
        assert_eq!(asked.conversation, conversation);
        done(&app, asked.job);
    }
    assert_eq!(turns(&app, conversation).len(), MAX_CONVERSATION);
    assert!(matches!(
        app.ask_help(&first, Some(conversation), BudgetConsent::Ask),
        Err(HelpAskError::ConversationFull)
    ));

    h.answer(answer(&first));
    let other = app.ask_help(&first, None, BudgetConsent::Ask).unwrap();
    done(&app, other.job);
    let list = app.help_conversations().unwrap();
    assert_eq!(
        list.iter().map(|c| c.id).collect::<Vec<_>>(),
        [other.conversation, conversation]
    );
    assert_eq!(list[1].questions, MAX_CONVERSATION);

    app.delete_help_conversation(conversation).unwrap();
    assert!(turns(&app, conversation).is_empty());
    assert_eq!(app.help_conversations().unwrap().len(), 1);
    app.clear_help_questions().unwrap();
    assert!(app.help_conversations().unwrap().is_empty());
}

#[test]
fn a_saved_answer_reads_back_after_an_update_with_what_it_no_longer_has_as_text() {
    let saved = serde_json::json!({
        "kind": "answer",
        "reply": "Do this.",
        "steps": [
            {"text": "Here.", "place": "library/products", "anchor": "new-product"},
            {"text": "Gone place.", "place": "no-such-place", "anchor": "new-product"},
            {"text": "Gone anchor.", "place": "library/products", "anchor": "no-such-anchor"},
            {"text": "A place alone.", "place": "library/products"},
        ],
        "sources": ["products#library"],
    })
    .to_string();
    let answer = HelpAnswer::from_saved(&saved).unwrap();
    assert!(answer.steps[0].pointer.unwrap().anchor.is_some());
    assert_eq!(answer.steps[1].pointer, None);
    // Gone after an update: shown as text, not as a *Show me* that would
    // light something else (#422).
    assert_eq!(answer.steps[2].pointer, None);
    // No anchor at all: *Show me* opens the place and lights nothing.
    assert_eq!(answer.steps[3].pointer.unwrap().anchor, None);
    assert_eq!(HelpAnswer::from_saved(&answer.to_saved()).unwrap(), answer);
    assert!(HelpAnswer::from_saved("{}").is_err());
}

/// Everything logged by every thread, from the test that installs it on.
#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_question_is_never_written_to_the_log() {
    const SECRET_WORDS: &str = "zebra-quartz-7731";
    let log = LogBuffer::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .finish();
    // Jobs run on threads of their own: only a global subscriber sees
    // them. No other test installs one.
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        // Another test installed one first: this check cannot see.
        return;
    }

    let h = Harness::new();
    let app = h.start();
    let sent = sent(&app, &format!("Where is the {SECRET_WORDS} lever?"));
    // A failed answer that echoes the question, then a good one: every
    // path that logs.
    h.answer(serde_json::json!({ "kind": ["Where is the", SECRET_WORDS] }).to_string());
    let asked = app.ask_help(&sent, None, BudgetConsent::Ask).unwrap();
    assert_eq!(wait_done(&app, asked.job).state(), JobState::Failed);
    h.answer(answer(&sent));
    app.retry_job(asked.job).unwrap();
    done(&app, asked.job);
    drop(app);

    let log = log.0.lock().unwrap().clone();
    let text = String::from_utf8_lossy(&log);
    assert!(
        text.contains(&asked.job.to_string()),
        "the job's failure was logged"
    );
    assert!(!text.contains(SECRET_WORDS), "{text}");
}
