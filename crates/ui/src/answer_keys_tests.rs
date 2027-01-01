//! The answer page of Ask Bardo with the keyboard alone: once Tab is on one
//! of its buttons the arrows go on from there, and Esc goes back to the
//! field.

use std::time::SystemTime;

use bardo_app::bardo_domain::{HelpConversationId, HelpQuestionId, SavedHelpQuestion, UiLanguage};
use gpui_kit::{FocusHandle, TestAppContext, VisualTestContext, size};

use crate::attention_tests::shell_over;
use crate::{headless, kit};

const ANSWER: &str = r#"{"kind": "answer", "reply": "Two steps.", "steps": [
    {"text": "Open it.", "place": "library/products", "anchor": "new-product"},
    {"text": "Pick it.", "place": "settings/language", "anchor": "appearance-help-model"}],
    "sources": ["products#library"]}"#;

#[gpui_kit::test]
fn the_arrows_and_esc_go_on_from_a_button_of_the_answer(cx: &mut TestAppContext) {
    let repositories = headless::repositories();
    let help = std::sync::Arc::clone(&repositories.help);
    let bardo = headless::over(repositories);
    let conversation = HelpConversationId::new();
    help.save_help_question(&SavedHelpQuestion {
        id: HelpQuestionId::new(),
        owner: bardo.profile().id,
        conversation,
        question: "How do I create a product?".into(),
        asked_from: None,
        language: UiLanguage::EnUs,
        answer: ANSWER.into(),
        model: "a model".into(),
        version: "0.9.0".into(),
        costs: Vec::new(),
        billed: None,
        job: None,
        asked_at: SystemTime::now(),
    })
    .unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    cx.run_until_parked();

    fn press(keys: &str, cx: &mut VisualTestContext) -> Option<FocusHandle> {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        cx.update(|window, cx| window.focused(cx))
    }
    let field = press("f1", cx);
    shell.update(cx, |shell, cx| shell.show_answer(conversation, cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("help-answer-page").is_some(), "the answer");
    let first = press("tab", cx);
    let second = press("tab", cx);
    assert!(first.is_some() && first != field && first != second);
    assert_eq!(press("shift-tab", cx), first);
    assert_eq!(press("down", cx), second, "down from a button");
    assert_eq!(press("up", cx), first, "up from a button");
    // Through the source and Copy to the follow-up field, and past it.
    let follow_up = press("down down down down", cx);
    let past = press("down", cx);
    assert_ne!(past, follow_up, "down goes past the follow-up field");
    // *Clear my questions*, beside the page.
    assert_eq!(press("up", cx), follow_up, "up from beside the page");
    press("down", cx);
    assert_eq!(press("escape", cx), field, "Esc from beside the page");
    press("tab down down down down", cx);
    assert_eq!(press("escape", cx), field, "Esc from the follow-up field");
    assert_eq!(press("tab", cx), first);
    assert_eq!(press("escape", cx), field, "Esc from a button");
}
