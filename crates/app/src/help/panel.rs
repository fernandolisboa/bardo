//! The Ask panel (#423, docs/spec/ask-bardo.md, "Where it shows"): Ask
//! Bardo over the screen the user is on, opened from the help button's
//! menu or Ctrl+F1. It holds the Guide's field, results, answer and
//! follow-up, on the same conversations; the window draws it, and this
//! module keeps what it is doing.
//!
//! The panel stays open while the user follows an answer's steps and moves
//! between places. While a step's pointer shows, and in a window under 960
//! wide while a step is followed, it folds to a bar with the step's number
//! and *Next step*, so it never covers what it points at. It is not
//! offered over the editor, whose keys are its own, nor over the Guide,
//! which shows the same thing already; a tour that starts closes it.

use bardo_domain::HelpConversationId;

use crate::help::view::HelpPage;
use crate::{Bardo, PlaceState, PointerError, PointerMove, WindowClass};

/// What the window shows under the help button when Ask Bardo is asked
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskGround {
    /// Any screen but the two below: the panel opens over it.
    Screen,
    /// The Guide: its own field takes the keyboard.
    Guide,
    /// The editor: the Guide opens over it, as F1 does.
    Editor,
}

/// The answer's step the user follows from the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Following {
    pub conversation: HelpConversationId,
    /// The turn and the step, as the conversation's page lists them.
    pub turn: usize,
    pub step: usize,
    /// How many steps the turn has.
    pub steps: usize,
    /// The step's text, with `**` marks taken out.
    pub text: String,
}

impl Following {
    /// Whether the turn has a step after this one.
    pub fn has_next(&self) -> bool {
        self.step + 1 < self.steps
    }
}

/// The panel, as the window draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskPanelView {
    /// The whole panel at the window's side; with the step followed, if
    /// any, marked over the answer.
    Open(Option<Following>),
    /// A bar with the step's number, its text and *Next step*.
    Folded(Following),
}

/// Where the folded bar goes: away from what the pointer lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarEdge {
    Top,
    Bottom,
}

/// The folded bar's edge, in a window `height` tall, when the pointer
/// lights something from `lit.0` to `lit.1` (top and bottom): the bottom,
/// unless what is lit reaches into the window's lower half.
pub fn folded_bar_edge(height: f32, lit: Option<(f32, f32)>) -> BarEdge {
    match lit {
        Some((_, bottom)) if bottom > height / 2. => BarEdge::Top,
        _ => BarEdge::Bottom,
    }
}

/// The panel while it is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AskPanel {
    following: Option<Following>,
}

impl Bardo {
    /// Whether Ask Bardo opens the panel over `ground`.
    pub fn ask_panel_offered(&self, ground: AskGround) -> bool {
        ground == AskGround::Screen
    }

    /// Opens the panel over `ground`, if it is offered there. Whether it
    /// opened.
    pub fn open_ask_panel(&mut self, ground: AskGround) -> bool {
        if !self.ask_panel_offered(ground) {
            return false;
        }
        if self.tours.ask_panel.is_none() {
            self.tours.ask_panel = Some(AskPanel::default());
        }
        true
    }

    /// Esc or the panel's close button: the panel goes, and with it a
    /// pointer of the step it followed.
    pub fn close_ask_panel(&mut self) {
        let Some(panel) = self.tours.ask_panel.take() else {
            return;
        };
        if let Some(following) = panel.following
            && self.pointer_of(following.conversation)
        {
            self.close_pointer();
        }
    }

    /// The panel goes and leaves the pointer of its step lit: the step
    /// opened a place the panel is not offered over (the editor, the
    /// Guide).
    pub fn leave_ask_panel(&mut self) {
        self.tours.ask_panel = None;
    }

    pub fn ask_panel_is_open(&self) -> bool {
        self.tours.ask_panel.is_some()
    }

    /// The panel as a window of `class` draws it; `None` while it is
    /// closed, and while a pointer that is not its step's shows (a link's
    /// in an answer): the panel steps aside rather than cover what is lit.
    pub fn ask_panel(&self, class: WindowClass) -> Option<AskPanelView> {
        let panel = self.tours.ask_panel.as_ref()?;
        match &panel.following {
            Some(following)
                if self.pointer_of(following.conversation) || class == WindowClass::Narrow =>
            {
                Some(AskPanelView::Folded(following.clone()))
            }
            _ if self.pointer().is_some() => None,
            following => Some(AskPanelView::Open(following.clone())),
        }
    }

    /// Whether the pointer on screen is a step of `conversation`.
    fn pointer_of(&self, conversation: HelpConversationId) -> bool {
        self.pointer()
            .is_some_and(|pointer| pointer.answer == Some(conversation))
    }

    /// *Show me* on step `step` of turn `turn` of `page`, from the panel:
    /// the panel follows the step and folds, and the step's pointer
    /// starts. A step with no pointer is followed as text: nothing lights,
    /// and a pointer of another step goes. Returns what the window opens;
    /// `None` when nothing does (the panel is closed, the step is not on
    /// the page, or it has no pointer).
    pub fn follow_panel_step(
        &mut self,
        page: &HelpPage,
        turn: usize,
        step: usize,
        state: PlaceState,
        missed_posts_open: bool,
    ) -> Result<Option<PointerMove>, PointerError> {
        if self.tours.ask_panel.is_none() {
            return Ok(None);
        }
        let Some(steps) = page.turns.get(turn).map(|turn| &turn.steps) else {
            return Ok(None);
        };
        let Some(shown) = steps.get(step) else {
            return Ok(None);
        };
        let moved = match shown.pointer {
            Some(pointer) => Some(self.show_help_step(
                pointer,
                &shown.text,
                page.conversation,
                state,
                missed_posts_open,
            )?),
            None => {
                if self.pointer_of(page.conversation) {
                    self.close_pointer();
                }
                None
            }
        };
        if let Some(panel) = &mut self.tours.ask_panel {
            panel.following = Some(Following {
                conversation: page.conversation,
                turn,
                step,
                steps: steps.len(),
                text: shown.text.replace("**", ""),
            });
        }
        Ok(moved)
    }

    /// *Next step*: the step after the one followed, as
    /// [`Bardo::follow_panel_step`] shows it. Nothing on the last step.
    pub fn next_panel_step(
        &mut self,
        page: &HelpPage,
        state: PlaceState,
        missed_posts_open: bool,
    ) -> Result<Option<PointerMove>, PointerError> {
        let Some(following) = self
            .tours
            .ask_panel
            .as_ref()
            .and_then(|panel| panel.following.clone())
            .filter(|following| following.conversation == page.conversation)
        else {
            return Ok(None);
        };
        if !following.has_next() {
            return Ok(None);
        }
        self.follow_panel_step(
            page,
            following.turn,
            following.step + 1,
            state,
            missed_posts_open,
        )
    }

    /// *Back to the answer*: the whole panel again, the step's pointer
    /// gone.
    pub fn unfold_ask_panel(&mut self) {
        let Some(panel) = &mut self.tours.ask_panel else {
            return;
        };
        if let Some(following) = panel.following.take()
            && self.pointer_of(following.conversation)
        {
            self.close_pointer();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{HelpQuestionId, TourId, UiLanguage};

    use super::*;
    use crate::help::view::{FollowUp, StepView, TurnView};
    use crate::help::{AnswerKind, HelpPointer};
    use crate::place_catalog::CatalogPlace;
    use crate::scenes::tests::Harness;
    use crate::{Control, Destination, GuidePlace, Spot, TourAnchor};

    const NOTHING_OPEN: PlaceState = PlaceState {
        project_open: false,
        video_open: false,
    };

    fn step(text: &str, pointer: Option<HelpPointer>) -> StepView {
        StepView {
            text: text.to_owned(),
            pointer,
        }
    }

    fn costs() -> HelpPointer {
        HelpPointer {
            place: CatalogPlace::At(GuidePlace::Screen(Destination::Costs)),
            anchor: None,
        }
    }

    fn switcher() -> HelpPointer {
        HelpPointer {
            place: CatalogPlace::EveryScreen,
            anchor: Some(TourAnchor::Control(Control::OpenProject)),
        }
    }

    /// A conversation of one answer whose steps are `steps`.
    fn page(steps: Vec<StepView>) -> HelpPage {
        HelpPage {
            conversation: HelpConversationId::new(),
            turns: vec![TurnView {
                id: HelpQuestionId::new(),
                question: "How do I create a product?".into(),
                language: UiLanguage::EnUs,
                kind: Some(AnswerKind::Answer),
                reply: "Products live in the library.".into(),
                steps,
                sources: Vec::new(),
                unconfirmed: false,
                unknown_names: false,
                model: "claude-haiku-5-5".into(),
                billed: None,
                asked_at: SystemTime::now(),
                older_version: false,
                text: String::new(),
            }],
            pending: None,
            follow_up: FollowUp::Open,
        }
    }

    fn three_steps() -> HelpPage {
        page(vec![
            step("Open the **project switcher**.", Some(switcher())),
            step("Pick a project.", None),
            step("Open **Costs**.", Some(costs())),
        ])
    }

    #[test]
    fn the_panel_opens_over_a_screen_and_never_over_the_editor_or_the_guide() {
        let h = Harness::new();
        let mut app = h.start();
        assert!(!app.open_ask_panel(AskGround::Editor));
        assert!(!app.open_ask_panel(AskGround::Guide));
        assert!(!app.ask_panel_is_open());
        assert!(app.open_ask_panel(AskGround::Screen));
        assert_eq!(
            app.ask_panel(WindowClass::Wide),
            Some(AskPanelView::Open(None))
        );
        // Closed, it shows nowhere.
        app.close_ask_panel();
        assert_eq!(app.ask_panel(WindowClass::Wide), None);
    }

    #[test]
    fn show_me_from_the_panel_folds_it_while_the_pointer_shows_and_next_step_moves_on() {
        let h = Harness::new();
        let mut app = h.start();
        let page = three_steps();
        app.open_ask_panel(AskGround::Screen);

        let moved = app
            .follow_panel_step(&page, 0, 0, NOTHING_OPEN, false)
            .unwrap();
        assert_eq!(
            moved,
            Some(PointerMove::Stay),
            "the switcher is on every screen"
        );
        let Some(AskPanelView::Folded(bar)) = app.ask_panel(WindowClass::Wide) else {
            panic!("folded while the pointer shows");
        };
        assert_eq!((bar.step, bar.steps), (0, 3));
        assert_eq!(bar.text, "Open the project switcher.");
        assert!(bar.has_next());
        let lit = TourAnchor::Control(Control::OpenProject);
        assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(lit)));
        assert_eq!(app.pointer().unwrap().answer, Some(page.conversation));

        // A step with no pointer: the switcher's pointer goes; in a wide
        // window the panel opens again on the step, in a narrow one it
        // stays a bar.
        let moved = app.next_panel_step(&page, NOTHING_OPEN, false).unwrap();
        assert_eq!(moved, None);
        assert!(app.pointer().is_none());
        let Some(AskPanelView::Open(Some(following))) = app.ask_panel(WindowClass::Wide) else {
            panic!("open on the step");
        };
        assert_eq!(following.step, 1);
        assert!(matches!(
            app.ask_panel(WindowClass::Narrow),
            Some(AskPanelView::Folded(_))
        ));

        // The last step opens its place; nothing comes after it.
        let moved = app.next_panel_step(&page, NOTHING_OPEN, false).unwrap();
        assert_eq!(
            moved,
            Some(PointerMove::Open(GuidePlace::Screen(Destination::Costs)))
        );
        let Some(AskPanelView::Folded(bar)) = app.ask_panel(WindowClass::Wide) else {
            panic!("folded");
        };
        assert!(!bar.has_next());
        assert_eq!(
            app.next_panel_step(&page, NOTHING_OPEN, false).unwrap(),
            None
        );
        assert_eq!(
            app.ask_panel(WindowClass::Wide),
            Some(AskPanelView::Folded(bar))
        );
    }

    #[test]
    fn the_pointer_closing_by_a_click_opens_the_panel_again_in_a_wide_window_only() {
        let h = Harness::new();
        let mut app = h.start();
        let page = three_steps();
        app.open_ask_panel(AskGround::Screen);
        app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, false)
            .unwrap();
        // The first press anywhere closes the pointer.
        app.close_pointer();
        assert!(matches!(
            app.ask_panel(WindowClass::Wide),
            Some(AskPanelView::Open(Some(_)))
        ));
        assert!(matches!(
            app.ask_panel(WindowClass::Medium),
            Some(AskPanelView::Open(Some(_)))
        ));
        assert!(matches!(
            app.ask_panel(WindowClass::Narrow),
            Some(AskPanelView::Folded(_))
        ));
    }

    #[test]
    fn back_to_the_answer_unfolds_and_closing_takes_its_pointer_along() {
        let h = Harness::new();
        let mut app = h.start();
        let page = three_steps();
        app.open_ask_panel(AskGround::Screen);
        app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, false)
            .unwrap();
        app.unfold_ask_panel();
        assert!(app.pointer().is_none());
        assert_eq!(
            app.ask_panel(WindowClass::Narrow),
            Some(AskPanelView::Open(None))
        );

        app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, false)
            .unwrap();
        app.close_ask_panel();
        assert!(app.pointer().is_none());
        assert!(!app.ask_panel_is_open());

        // A link's pointer is not the panel's: the panel steps aside while
        // it shows, and closing the panel leaves it.
        app.open_ask_panel(AskGround::Screen);
        app.show_pointer(crate::PointerTarget::switcher(), NOTHING_OPEN, false)
            .unwrap();
        assert_eq!(app.ask_panel(WindowClass::Wide), None);
        assert!(app.ask_panel_is_open());
        app.close_ask_panel();
        assert!(app.pointer().is_some());
    }

    #[test]
    fn a_step_that_opens_the_editor_or_the_guide_leaves_its_pointer_lit() {
        let h = Harness::new();
        let mut app = h.start();
        let page = three_steps();
        app.open_ask_panel(AskGround::Screen);
        app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, false)
            .unwrap();
        app.leave_ask_panel();
        assert!(!app.ask_panel_is_open());
        assert_eq!(app.pointer().unwrap().answer, Some(page.conversation));
    }

    #[test]
    fn show_me_waits_for_the_open_panel_and_never_starts_over_a_tour() {
        let h = Harness::new();
        let mut app = h.start();
        let page = three_steps();
        // Closed: the Guide's Show me is not the panel's.
        assert_eq!(
            app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, false),
            Ok(None)
        );
        app.open_ask_panel(AskGround::Screen);
        assert_eq!(
            app.follow_panel_step(&page, 0, 0, NOTHING_OPEN, true),
            Err(PointerError::MissedPostsOpen)
        );
        assert_eq!(
            app.ask_panel(WindowClass::Wide),
            Some(AskPanelView::Open(None)),
            "nothing followed"
        );
        // A step that is not on the page.
        assert_eq!(
            app.follow_panel_step(&page, 0, 9, NOTHING_OPEN, false),
            Ok(None)
        );
        assert_eq!(
            app.follow_panel_step(&page, 4, 0, NOTHING_OPEN, false),
            Ok(None)
        );

        // A tour takes over: the panel closes.
        app.start_tour(TourId::Welcome, Destination::Overview, false)
            .unwrap();
        assert!(!app.ask_panel_is_open());
    }

    #[test]
    fn the_folded_bar_keeps_away_from_what_is_lit() {
        assert_eq!(folded_bar_edge(700., None), BarEdge::Bottom);
        assert_eq!(folded_bar_edge(700., Some((40., 80.))), BarEdge::Bottom);
        assert_eq!(folded_bar_edge(700., Some((500., 540.))), BarEdge::Top);
        // Something that runs down the whole side reaches the lower half.
        assert_eq!(folded_bar_edge(700., Some((40., 690.))), BarEdge::Top);
    }
}
