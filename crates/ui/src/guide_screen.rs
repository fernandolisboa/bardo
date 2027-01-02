//! The Guide screen (issue #106): the user guide inside the app. The table
//! of contents (or the search results) is the collection, the page is the
//! content, and "On this page" is the aside, so each interface style places it as
//! it places any other screen. The pages are `bardo_app`'s [`Guide`],
//! read from `docs/guide/`; this screen only draws them and follows their
//! links.
//!
//! Ask Bardo (#422) lives here too: the field searches the guide or asks a
//! question. Typing lists the guide's sections, free, under the *Ask
//! Bardo* row, which names the model and the most the question can cost.
//! Enter never asks: Ctrl+Enter does, or a click on the row, or the arrows
//! onto it and Enter ([`AskCursor`]). An answer opens in the content as a
//! page of its own; the saved ones are listed under *Your questions*.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    HelpConversationId, HelpConversationSummary, HelpModel, JobId, Money, TourId, UiLanguage,
    VideoProjectId,
};
use bardo_app::{
    AnswerAction, AnswerKind, AskCursor, AskOffer, AskPick, AskRow, AskRows, AskState, Bardo,
    BudgetConsent, CatalogPlace, Destination, FollowUp, Following, GuideHit, GuideLink, GuidePage,
    GuidePlace, HelpAskError, HelpDeleteError, HelpPage, HelpPointer, HelpSent, HelpTurn, KeyState,
    PendingState, PointerTarget, SettingsTab, SpendEstimate, Step, Text, TurnView,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{Escape, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{Disableable as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ClipboardItem, Div, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable as _, KeyBinding, KeyDownEvent, Pixels, Point, ScrollHandle,
    SharedString, StyleRefinement, Subscription, Task, Window, actions, canvas, div, point, px,
    rems,
};

use crate::appearance::look;
use crate::guide;
use crate::kit::Scrolls as _;
use crate::kit::{self, TextRoles as _, Tone};
use crate::layout;
use crate::parts::{
    Collection, CollectionKeys, CollectionKind, Header, OnClick, PageRoom, ScreenParts, Tile,
};
use crate::shell::tr;
use crate::spend::budget_question;

actions!(guide, [OpenGuide, TourThisScreen, AskBardo]);

/// F1 opens the guide from any screen; Shift+F1 starts the screen's tour;
/// Ctrl+F1 opens Ask Bardo.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("f1", OpenGuide, None),
        KeyBinding::new("shift-f1", TourThisScreen, None),
        KeyBinding::new("ctrl-f1", AskBardo, None),
    ]);
}

/// The page's Markdown is laid out in the background, section by section,
/// so a move to a section keeps aiming at it until its place has held for
/// `REVEAL_STEADY` frames, for at most `REVEAL_FRAMES` frames.
const REVEAL_FRAMES: u8 = 60;
const REVEAL_STEADY: u8 = 4;

/// How near the top of the page a section's title is to be the one being
/// read, in px at 100%: a link leaves it 8 under the top.
const READ_FROM: f32 = 24.;

/// How often the screen looks whether a help job moved.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The lines a page's name takes in the index: the longest are whole in two
/// (#975).
const TITLE_LINES: usize = 2;

/// The most of a question a header or a list row shows.
const TITLE_CHARS: usize = 80;

/// What the guide asks of the window around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideScreenEvent {
    /// "Show me", or a tour link: start the tour.
    Tour(TourId),
    /// "Go to …", or a place link: open the place.
    Go(GuidePlace),
    /// A `bardo:show/` link: open the place and light the control (#419).
    Show(PointerTarget),
    /// An answer's *Show me* (#422): the step's pointer, its text, and the
    /// conversation *Back to the answer* returns to; the turn and the step,
    /// for the Ask panel's *Next step* (#423).
    ShowStep {
        pointer: HelpPointer,
        text: String,
        conversation: HelpConversationId,
        turn: usize,
        step: usize,
    },
    /// From the Ask panel (#423): a section of the guide was picked; the
    /// Guide shows it, and the panel closes.
    ShowGuide,
    /// The Ask panel's close button, or Esc in it.
    ClosePanel,
    /// The Ask panel's *Next step*, over the conversation on screen.
    NextStep,
}

/// What the content shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Page,
    Answer(HelpConversationId),
}

/// A search's results, for the query, language and place they answer.
struct Found {
    query: String,
    language: UiLanguage,
    place: Option<GuidePlace>,
    hits: Rc<Vec<GuideHit>>,
}

/// What the *Ask Bardo* row shows for a question, and the saved answer to
/// it; built again when the question, the place, a job or a setting
/// changes.
struct Offered {
    key: OfferKey,
    sent: Rc<HelpSent>,
    offer: AskOffer,
    saved: Option<HelpTurn>,
}

#[derive(Clone, PartialEq)]
struct OfferKey {
    query: String,
    conversation: Option<HelpConversationId>,
    language: UiLanguage,
    place: Option<GuidePlace>,
    video: Option<VideoProjectId>,
    revision: u64,
    model: HelpModel,
    /// The text provider's app key: saved or removed in Settings.
    keys: KeyState,
    /// Who writes, and with which model (#570).
    writer: bardo_app::AiChoice,
}

/// A section to bring to the top of the page, or the page's top.
struct Reveal {
    section: Option<String>,
    frames: u8,
    /// Frames the target has held still.
    steady: u8,
    /// Where the reveal left the page last frame; any other offset means
    /// the user scrolled, and the reveal gives way.
    left_at: Option<Point<Pixels>>,
}

/// A question that waits on the budget's answer.
struct BudgetAsk {
    /// What the budget's *Go ahead* sends.
    then: AfterBudget,
    estimate: Box<SpendEstimate>,
}

/// What waits on the budget's question.
enum AfterBudget {
    /// A question typed, new or a follow-up in a conversation.
    Ask {
        typed: String,
        conversation: Option<HelpConversationId>,
    },
    /// *Try again* on this job, whatever page is open by then.
    Retry(JobId),
}

pub struct GuideScreen {
    bardo: Entity<Bardo>,
    /// The open page's id.
    page: String,
    view: View,
    search: Entity<InputState>,
    /// What the search box holds, as last read.
    query: String,
    /// The row under the field the keyboard is on.
    cursor: AskCursor,
    /// Takes ↑/↓ and Enter over the contents.
    keys: FocusHandle,
    list_scroll: ScrollHandle,
    /// The scroll that holds the page.
    scroll: ScrollHandle,
    /// Where each section of the open page was drawn, by id.
    sections: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// How far the page was scrolled as they were drawn.
    sections_at: Rc<Cell<Pixels>>,
    /// The section the page was opened at, and where that left the page:
    /// one near the end never comes to the top, and is the one being read
    /// until the page moves.
    opened_at: Option<(String, Point<Pixels>)>,
    /// The page changed under the pointer: what it rests on lights up once
    /// it moves, not before.
    pointer_rests: bool,
    reveal: Option<Reveal>,
    /// The language the search box's placeholder is in.
    language: Option<UiLanguage>,
    /// The last search's results, for its query and language.
    found: RefCell<Option<Found>>,
    /// The *Ask Bardo* row for the field's question.
    offered: RefCell<Option<Offered>>,
    /// The follow-up field's price, for its question.
    follow_offered: RefCell<Option<Offered>>,
    /// The place the Guide was opened from while it is open: the
    /// ranking lifts that place's page, and a question says it.
    asked_from: Option<GuidePlace>,
    /// The video open when the Guide was opened, for a question's
    /// situation.
    open_video: Option<VideoProjectId>,
    /// The saved conversations, as of a jobs revision.
    questions: RefCell<Option<(u64, Rc<Vec<HelpConversationSummary>>)>>,
    /// The answer page, as of a jobs revision.
    answer: RefCell<Option<(u64, HelpConversationId, Rc<HelpPage>)>>,
    /// Takes the keyboard over the answer page.
    answer_keys: FocusHandle,
    /// The scroll of the Ask panel's body (#423).
    panel_scroll: ScrollHandle,
    follow_up: Entity<InputState>,
    follow_text: String,
    /// The language the follow-up field's placeholder is in.
    follow_language: Option<UiLanguage>,
    budget: Option<BudgetAsk>,
    /// What went wrong with the last action on Ask Bardo.
    problem: Option<Text>,
    /// The turn whose answer was copied last.
    copied: Option<usize>,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<GuideScreenEvent> for GuideScreen {}

/// `text` on one line, cut at `most` characters.
fn one_line(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let mut cut: String = line.chars().take(most.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// A field's outline, its focus ring and the caret, over its padding, in
/// px at 100% interface size.
const FIELD_EDGE: f32 = 12.;

impl GuideScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let follow_up = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &search,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.query = input.read(cx).value().to_string();
                        this.cursor.typed();
                        this.budget = None;
                        this.problem = None;
                        this.list_scroll.scroll_to_item(0);
                        cx.notify();
                    }
                    InputEvent::PressEnter { secondary, .. } => {
                        let pick = this.picked(*secondary, cx);
                        this.run_pick(pick, window, cx);
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &follow_up,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.follow_text = input.read(cx).value().to_string();
                        cx.notify();
                    }
                    // Enter alone never pays: Ctrl+Enter or the button.
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.ask_follow_up(BudgetConsent::Ask, window, cx),
                    _ => {}
                },
            ),
        ];
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let page = bardo.read(cx).guide().first().id.clone();
        let revision = bardo.read(cx).jobs_revision();
        Self {
            bardo,
            page,
            view: View::Page,
            search,
            query: String::new(),
            cursor: AskCursor::default(),
            keys: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            scroll: ScrollHandle::new(),
            sections: Rc::default(),
            sections_at: Rc::default(),
            opened_at: None,
            pointer_rests: false,
            reveal: None,
            language: None,
            found: RefCell::default(),
            offered: RefCell::default(),
            follow_offered: RefCell::default(),
            asked_from: None,
            open_video: None,
            questions: RefCell::default(),
            answer: RefCell::default(),
            answer_keys: cx.focus_handle(),
            panel_scroll: ScrollHandle::new(),
            follow_up,
            follow_text: String::new(),
            follow_language: None,
            budget: None,
            problem: None,
            copied: None,
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Draws again when a job moved: a question answered shows its answer.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision != self.revision {
            self.revision = revision;
            cx.notify();
        }
    }

    /// Opens `page`, at `section` or at its top. A page the guide does not
    /// have leaves the open one.
    pub fn open(&mut self, page: &str, section: Option<&str>, cx: &mut Context<Self>) {
        let Some(found) = self.bardo.read(cx).guide().page(page) else {
            tracing::warn!(page, "no such guide page");
            return;
        };
        let section = section.filter(|section| found.section(section).is_some());
        if self.page != page || self.view != View::Page {
            self.sections.borrow_mut().clear();
        }
        self.page = page.to_owned();
        self.view = View::Page;
        // The budget's question was about what this page offered.
        self.budget = None;
        self.opened_at = None;
        self.pointer_rests = true;
        self.reveal = Some(Reveal {
            section: section.map(str::to_owned),
            frames: REVEAL_FRAMES,
            steady: 0,
            left_at: None,
        });
        cx.notify();
    }

    /// Shows a conversation's answer page.
    pub fn open_answer(&mut self, conversation: HelpConversationId, cx: &mut Context<Self>) {
        if self.view != View::Answer(conversation) {
            self.budget = None;
            self.copied = None;
            self.follow_text.clear();
            self.follow_offered.replace(None);
        }
        self.view = View::Answer(conversation);
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// *Back to the answer*: the conversation's page, with the keyboard
    /// on it.
    pub fn back_to_answer(
        &mut self,
        conversation: HelpConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_answer(conversation, cx);
        self.answer_keys.focus(window, cx);
    }

    /// Remembers where the Guide was opened from: the screen, project
    /// stage, Settings tab or global library tab the user was on, and the
    /// video open there.
    pub fn set_asked_from(
        &mut self,
        place: Option<GuidePlace>,
        video: Option<VideoProjectId>,
        cx: &mut Context<Self>,
    ) {
        if self.asked_from != place || self.open_video != video {
            self.asked_from = place;
            self.open_video = video;
            cx.notify();
        }
    }

    /// F1: the page for `place` (else its screen's, else the first), with
    /// the keyboard in the search box.
    pub fn open_at(
        &mut self,
        place: Option<GuidePlace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = self.bardo.read(cx).guide().page_at(place).id.clone();
        self.open(&page, None, cx);
        self.focus_search(window, cx);
    }

    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }

    /// Ctrl+F1 or the menu's *Ask Bardo…*: the keyboard in the field, the
    /// page under it as it was.
    pub fn ask_bardo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What went wrong on the Guide is not news in the panel, nor the
        // other way round.
        self.budget = None;
        self.problem = None;
        self.focus_search(window, cx);
        cx.notify();
    }

    /// The command palette's *Ask Bardo* row (#407): `question` typed in
    /// the field and not sent, the keyboard after it. The results and the
    /// Ask Bardo row with its price show as if it had been typed here;
    /// asking stays the user's Ctrl+Enter or their press on that row.
    pub fn type_question(&mut self, question: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.budget = None;
        self.problem = None;
        self.search.update(cx, |search, cx| {
            search.set_value(question.to_owned(), window, cx);
            search.focus(window, cx);
        });
        self.query = question.to_owned();
        self.cursor.typed();
        self.list_scroll.scroll_to_item(0);
        cx.notify();
    }

    /// The newest saved conversation in the interface's language (else the
    /// newest), with nothing typed: what the look job's walk photographs
    /// in the Ask panel.
    #[cfg(any(test, feature = "showcase"))]
    pub fn show_newest_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        let language = self.bardo.read(cx).ui_language();
        let questions = self.saved_questions(cx);
        let newest = questions
            .iter()
            .find(|summary| summary.language == language)
            .or_else(|| questions.first())
            .map(|summary| summary.id);
        if let Some(conversation) = newest {
            self.open_answer(conversation, cx);
        }
    }

    /// The search's results, ranked for the whole question and the place
    /// the Guide was opened from; run once per query, language and place.
    fn hits(&self, cx: &App) -> Rc<Vec<GuideHit>> {
        if self.query.trim().is_empty() {
            return Rc::default();
        }
        let guide = self.bardo.read(cx).guide();
        let mut found = self.found.borrow_mut();
        if let Some(found) = &*found
            && found.query == self.query
            && found.language == guide.language()
            && found.place == self.asked_from
        {
            return found.hits.clone();
        }
        let hits = Rc::new(guide.ranked(&self.query, self.asked_from));
        *found = Some(Found {
            query: self.query.clone(),
            language: guide.language(),
            place: self.asked_from,
            hits: hits.clone(),
        });
        hits
    }

    /// What `typed` sends, as the *Ask Bardo* row prices it, in
    /// `conversation` for a follow-up; cached in `cache`. Nothing is sent.
    fn offered(
        &self,
        typed: &str,
        conversation: Option<HelpConversationId>,
        cache: &RefCell<Option<Offered>>,
        cx: &App,
    ) -> Option<(Rc<HelpSent>, AskOffer, Option<HelpTurn>)> {
        if typed.trim().is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let key = OfferKey {
            query: typed.to_owned(),
            conversation,
            language: bardo.ui_language(),
            place: self.asked_from,
            video: self.open_video,
            revision: bardo.jobs_revision(),
            model: bardo.help_model(),
            keys: bardo.provider_key(bardo.ai_choice().text.provider()).state,
            writer: bardo.ai_choice(),
        };
        let mut cached = cache.borrow_mut();
        if let Some(offered) = &*cached
            && offered.key == key
        {
            return Some((offered.sent.clone(), offered.offer, offered.saved.clone()));
        }
        let situation = bardo.help_situation(self.asked_from, self.open_video);
        let earlier = conversation
            .and_then(|conversation| bardo.help_earlier(conversation).ok())
            .unwrap_or_default();
        let sent = Rc::new(bardo.help_sent(bardo.guide(), typed, &situation, earlier));
        let offer = bardo.ask_offer(&sent);
        // A follow-up is a question of its own: no saved answer stands in.
        let saved = match conversation {
            None => bardo.saved_help_answer(typed).ok().flatten(),
            Some(_) => None,
        };
        *cached = Some(Offered {
            key,
            sent: sent.clone(),
            offer,
            saved: saved.clone(),
        });
        Some((sent, offer, saved))
    }

    /// The rows under the field, for the query typed.
    fn rows(&self, cx: &App) -> AskRows {
        if self.query.trim().is_empty() {
            return AskRows {
                saved: false,
                ask: false,
                hits: 0,
            };
        }
        let saved = self
            .offered(&self.query, None, &self.offered, cx)
            .is_some_and(|(_, _, saved)| saved.is_some());
        AskRows {
            saved,
            ask: true,
            hits: self.hits(cx).len(),
        }
    }

    /// The pages in the contents' order.
    fn page_order(&self, cx: &App) -> Vec<String> {
        self.bardo
            .read(cx)
            .guide()
            .contents()
            .into_iter()
            .flat_map(|(_, pages)| pages)
            .map(|page| page.id.clone())
            .collect()
    }

    /// The contents' row of `page`, counting each group's heading row.
    fn contents_row(&self, page: &str, cx: &App) -> usize {
        let mut row = 0;
        for (_, pages) in self.bardo.read(cx).guide().contents() {
            row += 1;
            match pages.iter().position(|entry| entry.id == page) {
                Some(at) => return row + at,
                None => row += pages.len(),
            }
        }
        0
    }

    /// ↑/↓: through the rows under the field while searching, else to the
    /// previous or next page.
    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        kit::stepped();
        if self.query.trim().is_empty() {
            // The panel lists no pages to move through.
            if self.in_panel(cx) {
                return;
            }
            // The pages, then *Your questions*, as the contents list them.
            let pages = self.page_order(cx);
            let questions = self.saved_questions(cx);
            let count = pages.len() + questions.len();
            if count == 0 {
                return;
            }
            let at = match self.view {
                View::Page => pages.iter().position(|id| *id == self.page).unwrap_or(0),
                View::Answer(id) => questions
                    .iter()
                    .position(|summary| summary.id == id)
                    .map_or(0, |at| pages.len() + at),
            };
            let shown: Vec<usize> = (0..count).collect();
            let to = bardo_app::step_selection(&shown, Some(at), step);
            let Some(to) = to.filter(|to| *to != at) else {
                return;
            };
            match pages.get(to) {
                Some(page) => {
                    let page = page.clone();
                    self.open(&page, None, cx);
                    self.list_scroll
                        .scroll_to_item(self.contents_row(&page, cx));
                }
                None => {
                    let at = to - pages.len();
                    self.open_answer(questions[at].id, cx);
                    let rows: usize = self
                        .bardo
                        .read(cx)
                        .guide()
                        .contents()
                        .iter()
                        .map(|(_, pages)| 1 + pages.len())
                        .sum();
                    self.list_scroll.scroll_to_item(rows + 1 + at);
                }
            }
            return;
        }
        let rows = self.rows(cx);
        self.cursor.step(rows, step);
        if let Some(at) = self.cursor.highlight(rows) {
            self.list_scroll.scroll_to_item(at);
        }
        cx.notify();
    }

    /// What Enter (Ctrl+Enter with `secondary`) does in the field.
    fn picked(&self, secondary: bool, cx: &App) -> AskPick {
        let rows = self.rows(cx);
        if secondary {
            self.cursor.ctrl_enter(rows)
        } else {
            self.cursor.enter(rows)
        }
    }

    fn run_pick(&mut self, pick: AskPick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            AskPick::Hit(at) => {
                let hits = self.hits(cx);
                if let Some(hit) = hits.get(at) {
                    self.open(&hit.page, hit.section.as_deref(), cx);
                    self.show_guide_from_panel(cx);
                }
            }
            AskPick::Saved => {
                let saved = self
                    .offered(&self.query, None, &self.offered, cx)
                    .and_then(|(_, _, saved)| saved);
                if let Some(saved) = saved {
                    if self.in_panel(cx) {
                        self.clear_search(window, cx);
                    }
                    self.open_answer(saved.conversation, cx);
                }
            }
            AskPick::Ask => {
                // Without the app's key the row is a way to Settings ›
                // API keys, from the keyboard as from a click.
                let no_key = self
                    .offered(&self.query, None, &self.offered, cx)
                    .is_some_and(|(_, offer, _)| offer.state == AskState::NoKey);
                if no_key {
                    cx.emit(GuideScreenEvent::Go(GuidePlace::Settings(
                        SettingsTab::Keys,
                    )));
                    return;
                }
                let typed = self.query.clone();
                self.ask(typed, None, BudgetConsent::Ask, window, cx);
            }
            AskPick::Nothing => {}
        }
    }

    /// Sends `typed`, a new question or a follow-up in `conversation`:
    /// the only way a question reaches the network.
    fn ask(
        &mut self,
        typed: String,
        conversation: Option<HelpConversationId>,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.problem = None;
        self.budget = None;
        let cache = if conversation.is_some() {
            &self.follow_offered
        } else {
            &self.offered
        };
        let Some((sent, _, _)) = self.offered(&typed, conversation, cache, cx) else {
            return;
        };
        let asked = self.bardo.read(cx).ask_help(&sent, conversation, consent);
        match asked {
            Ok(asked) => {
                // The row is no longer under the keyboard: a later Enter
                // in the field opens a section again, never a second ask.
                self.cursor.typed();
                // The panel shows the rows or the answer, not both: the
                // question asked leaves the field.
                if conversation.is_none() && self.in_panel(cx) {
                    self.clear_search(window, cx);
                }
                if conversation.is_some() {
                    self.follow_up
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    self.follow_text.clear();
                }
                self.open_answer(asked.conversation, cx);
                self.answer_keys.focus(window, cx);
            }
            Err(HelpAskError::OverBudget(estimate)) => {
                self.budget = Some(BudgetAsk {
                    then: AfterBudget::Ask {
                        typed,
                        conversation,
                    },
                    estimate: Box::new(estimate),
                });
            }
            Err(HelpAskError::Empty) => {}
            Err(HelpAskError::MissingKey) => self.problem = Some(Text::AskNoKey),
            Err(HelpAskError::Busy) => self.problem = Some(Text::AskBusy),
            Err(HelpAskError::ConversationFull) => {
                self.problem = Some(Text::AskConversationFull);
            }
            Err(HelpAskError::Repository(error)) => {
                tracing::warn!(%error, "could not send a help question");
                self.problem = Some(Text::AskNotSent);
            }
        }
        cx.notify();
    }

    fn ask_follow_up(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let View::Answer(conversation) = self.view else {
            return;
        };
        let typed = self.follow_text.clone();
        self.ask(typed, Some(conversation), consent, window, cx);
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.query.clear();
        self.cursor.typed();
        cx.notify();
    }

    /// Whether the field, results and answers are drawn in the Ask panel
    /// over another screen (#423) rather than on the Guide.
    fn in_panel(&self, cx: &App) -> bool {
        self.bardo.read(cx).ask_panel_is_open()
    }

    /// A page of the guide opened from the Ask panel shows on the Guide.
    fn show_guide_from_panel(&self, cx: &mut Context<Self>) {
        if self.in_panel(cx) {
            cx.emit(GuideScreenEvent::ShowGuide);
        }
    }

    /// The field's placeholder, in the interface's language.
    fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = self.bardo.read(cx).ui_language();
        if self.language != Some(language) {
            self.language = Some(language);
            let placeholder = tr(self.bardo.read(cx), Text::GuideSearchPlaceholder);
            self.search.update(cx, |search, cx| {
                search.set_placeholder(placeholder, window, cx)
            });
        }
    }

    /// The conversation on screen, if any; a deleted one, or one cleared
    /// elsewhere, leaves its page.
    fn shown_answer(&mut self, cx: &App) -> Option<Rc<HelpPage>> {
        let answer = match self.view {
            View::Answer(conversation) => self
                .help_page(conversation, cx)
                .filter(|answer| !answer.is_empty()),
            View::Page => None,
        };
        if matches!(self.view, View::Answer(_)) && answer.is_none() {
            self.view = View::Page;
        }
        answer
    }

    /// The field, with the keys it takes over the rows under it: ↑/↓
    /// through them, Esc clears it, and Tab goes on to the answer.
    fn search_field(&self, answer_open: bool, cx: &mut Context<Self>) -> gpui_kit::Div {
        div()
            .w_full()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(Step::Previous, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(Step::Next, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if !this.query.is_empty() {
                    this.clear_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            // Tab goes on to the answer page.
            .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                if answer_open && stroke.key == "tab" && !stroke.modifiers.shift {
                    this.answer_keys.focus(window, cx);
                }
            }))
            .child(
                kit::input(&self.search)
                    .cleanable(true)
                    .prefix(gpui_kit::component::Icon::new(IconName::Search).small()),
            )
    }

    /// Follows a link clicked in a page.
    fn follow(&mut self, url: &str, cx: &mut Context<Self>) {
        match GuideLink::parse(url, &self.page) {
            Some(GuideLink::Page { page, section }) => self.open(&page, section.as_deref(), cx),
            Some(GuideLink::Tour(tour)) => cx.emit(GuideScreenEvent::Tour(tour)),
            Some(GuideLink::Go(place)) => cx.emit(GuideScreenEvent::Go(place)),
            Some(GuideLink::Show(target)) => cx.emit(GuideScreenEvent::Show(target)),
            Some(GuideLink::External(url)) => cx.open_url(&url),
            None => tracing::warn!(url, page = self.page, "a guide link leads nowhere"),
        }
    }

    /// Brings the section asked for to the top of the page, once its place
    /// is known.
    fn apply_reveal(&mut self, cx: &mut Context<Self>) {
        let Some(reveal) = &mut self.reveal else {
            return;
        };
        let current = self.scroll.offset();
        if reveal.left_at.is_some_and(|left_at| left_at != current) {
            self.reveal = None;
            return;
        }
        let max = self.scroll.max_offset();
        let target = match &reveal.section {
            None => Some(point(current.x, px(0.))),
            Some(section) => self.sections.borrow().get(section).map(|bounds| {
                let viewport = self.scroll.bounds();
                let y = current.y - (bounds.top() - viewport.top()) + kit::scaled_px(8.);
                point(current.x, y.clamp(-max.y, px(0.)))
            }),
        };
        match target {
            Some(target) if target != current => {
                self.scroll.set_offset(target);
                reveal.steady = 0;
            }
            Some(_) => reveal.steady += 1,
            // Not laid out yet.
            None => {}
        }
        let left_at = target.unwrap_or(current);
        reveal.left_at = Some(left_at);
        self.opened_at = reveal.section.clone().map(|section| (section, left_at));
        reveal.frames = reveal.frames.saturating_sub(1);
        if reveal.frames == 0 || reveal.steady >= REVEAL_STEADY {
            self.reveal = None;
        }
        cx.notify();
    }

    /// The saved conversations, newest first.
    fn saved_questions(&self, cx: &App) -> Rc<Vec<HelpConversationSummary>> {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        let mut cached = self.questions.borrow_mut();
        if let Some((at, list)) = &*cached
            && *at == revision
        {
            return list.clone();
        }
        let list = Rc::new(bardo.help_conversations().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the saved questions");
            Vec::new()
        }));
        *cached = Some((revision, list.clone()));
        list
    }

    /// The conversation's page, as of the last job move.
    fn help_page(&self, conversation: HelpConversationId, cx: &App) -> Option<Rc<HelpPage>> {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        let mut cached = self.answer.borrow_mut();
        if let Some((at, id, page)) = &*cached
            && *at == revision
            && *id == conversation
        {
            return Some(page.clone());
        }
        match bardo.help_page(conversation) {
            Ok(page) => {
                let page = Rc::new(page);
                *cached = Some((revision, conversation, page.clone()));
                Some(page)
            }
            Err(error) => {
                tracing::warn!(%error, "could not read a help conversation");
                None
            }
        }
    }

    /// Forgets what was read of the saved questions: one was deleted.
    fn forget_reads(&self) {
        self.questions.replace(None);
        self.answer.replace(None);
        self.offered.replace(None);
    }

    /// *Delete* the conversation on screen. Not while one of its
    /// questions is answered.
    fn delete(&mut self, cx: &mut Context<Self>) {
        let View::Answer(conversation) = self.view else {
            return;
        };
        match self.bardo.read(cx).delete_help_conversation(conversation) {
            Ok(()) => {
                self.forget_reads();
                self.problem = None;
                let page = self.page.clone();
                self.open(&page, None, cx);
            }
            Err(HelpDeleteError::Busy) => self.problem = Some(Text::HelpAnswerDeleteBusy),
            Err(HelpDeleteError::Repository(error)) => {
                tracing::warn!(%error, "could not delete a help conversation");
                self.problem = Some(Text::HelpAnswerNotDeleted);
            }
        }
        cx.notify();
    }

    /// *Clear my questions*.
    fn clear_questions(&mut self, cx: &mut Context<Self>) {
        match self.bardo.read(cx).clear_help_questions() {
            Ok(()) => {
                self.forget_reads();
                self.problem = None;
                if matches!(self.view, View::Answer(_)) {
                    let page = self.page.clone();
                    self.open(&page, None, cx);
                }
            }
            Err(HelpDeleteError::Busy) => self.problem = Some(Text::HelpAnswerDeleteBusy),
            Err(HelpDeleteError::Repository(error)) => {
                tracing::warn!(%error, "could not clear the help questions");
                self.problem = Some(Text::HelpAnswerNotDeleted);
            }
        }
        cx.notify();
    }

    /// Runs one of the answer page's actions.
    fn act(&mut self, action: AnswerAction, window: &mut Window, cx: &mut Context<Self>) {
        let View::Answer(conversation) = self.view else {
            return;
        };
        let Some(page) = self.help_page(conversation, cx) else {
            return;
        };
        match action {
            AnswerAction::ShowMe { turn, step } => {
                let Some(shown) = page.turns.get(turn).and_then(|view| view.steps.get(step)) else {
                    return;
                };
                if let Some(pointer) = shown.pointer {
                    cx.emit(GuideScreenEvent::ShowStep {
                        pointer,
                        text: shown.text.clone(),
                        conversation,
                        turn,
                        step,
                    });
                }
            }
            AnswerAction::Source { turn, source } => {
                let link = page
                    .turns
                    .get(turn)
                    .and_then(|turn| turn.sources.get(source))
                    .and_then(|source| source.link.clone());
                if let Some((page, section)) = link {
                    self.open(&page, section.as_deref(), cx);
                    self.show_guide_from_panel(cx);
                }
            }
            AnswerAction::AskAgain { turn } => {
                // A new, paid question: typed in the field for the user
                // to send.
                let Some(question) = page.turns.get(turn).map(|turn| turn.question.clone()) else {
                    return;
                };
                self.search.update(cx, |search, cx| {
                    search.set_value(question.clone(), window, cx)
                });
                self.query = question;
                // Typed, not sent: Ctrl+Enter or the row asks.
                self.cursor.typed();
                self.focus_search(window, cx);
            }
            AnswerAction::Copy { turn } => {
                if let Some(turn_view) = page.turns.get(turn) {
                    cx.write_to_clipboard(ClipboardItem::new_string(format!(
                        "{}\n\n{}",
                        turn_view.question, turn_view.text
                    )));
                    self.copied = Some(turn);
                }
            }
            AnswerAction::Stop => {
                if let Some(pending) = &page.pending
                    && let Err(error) = self.bardo.read(cx).cancel_job(pending.job)
                {
                    tracing::warn!(%error, "could not stop a help question");
                }
            }
            AnswerAction::TryAgain => {
                if let Some(pending) = &page.pending {
                    self.try_again(pending.job, BudgetConsent::Ask, cx);
                }
            }
            AnswerAction::FollowUp => {
                self.follow_up
                    .update(cx, |input, cx| input.focus(window, cx));
            }
            AnswerAction::NewQuestion => {
                self.clear_search(window, cx);
                self.focus_search(window, cx);
            }
            AnswerAction::Delete => self.delete(cx),
            AnswerAction::Clear => self.clear_questions(cx),
        }
        cx.notify();
    }

    /// *Try again*: the question's job runs again, paying only what it
    /// did not keep.
    fn try_again(&mut self, job: JobId, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.problem = None;
        match self.bardo.read(cx).retry_job_with(job, consent) {
            Ok(()) => {}
            Err(bardo_app::JobActionError::OverBudget(estimate)) => {
                self.budget = Some(BudgetAsk {
                    then: AfterBudget::Retry(job),
                    estimate,
                });
            }
            Err(error) => {
                tracing::warn!(%error, "could not try a help question again");
                self.problem = Some(Text::AskNotSent);
            }
        }
        cx.notify();
    }

    /// ↑/↓ over the answer page go through its buttons, as Tab does, and
    /// Esc goes back to the field.
    fn on_answer_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keys typed in the follow-up field are the field's.
        if event.keystroke.modifiers.modified()
            || self.follow_up.focus_handle(cx).is_focused(window)
        {
            return;
        }
        match event.keystroke.key.as_str() {
            "down" => kit::tab(false, window, cx),
            "up" => kit::tab(true, window, cx),
            "escape" => self.focus_search(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The contents by group, with the saved questions; or the rows under
    /// the field.
    fn collection(&self, page: &GuidePage, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "guide-contents");
        let answer_open = matches!(self.view, View::Answer(_));
        let search = self.search_field(answer_open, cx);
        collection.controls = vec![search.into_any_element()];

        let this = cx.entity().downgrade();
        let on_step = {
            let this = this.clone();
            Rc::new(move |step: Step, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| this.step(step, cx));
            })
        };
        let on_enter = {
            let this = this.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    let pick = this.picked(false, cx);
                    this.run_pick(pick, window, cx);
                });
            })
        };
        collection.keys = Some(CollectionKeys {
            focus: self.keys.clone(),
            on_step,
            on_enter: Some(on_enter),
            hint: Some(guide::keys_hint(
                self.bardo.read(cx),
                Text::GuideSearchKeys,
                guide::refs::SHORTCUTS_GUIDE,
            )),
            scroll: Some(self.list_scroll.clone()),
            ringed: None,
            across: false,
            on_space: None,
        });

        if self.query.trim().is_empty() {
            let bardo = self.bardo.read(cx);
            for (group, pages) in bardo.guide().contents() {
                for (ix, entry) in pages.into_iter().enumerate() {
                    let id = entry.id.clone();
                    let mut tile = Tile::new(
                        ElementId::Name(format!("guide-page-{id}").into()),
                        Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open(&id, None, cx);
                        })),
                    );
                    tile.group = (ix == 0).then(|| tr(bardo, Text::GuideGroupName(group)));
                    tile.title = Some(SharedString::from(entry.title.clone()));
                    tile.title_lines = Some(TITLE_LINES);
                    tile.selected = self.view == View::Page && entry.id == page.id;
                    collection.tiles.push(tile);
                }
            }
            let questions = self.saved_questions(cx);
            let bardo = self.bardo.read(cx);
            for (ix, summary) in questions.iter().enumerate() {
                let id = summary.id;
                let mut tile = Tile::new(
                    ElementId::Name(format!("guide-question-{id}").into()),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_answer(id, cx);
                    })),
                );
                tile.group = (ix == 0).then(|| tr(bardo, Text::GuideYourQuestions));
                tile.title = Some(SharedString::from(one_line(&summary.question, TITLE_CHARS)));
                tile.title_lines = Some(TITLE_LINES);
                tile.text = Some(SharedString::from(bardo.time_ago(summary.last_asked)));
                tile.text_tip = Some(bardo.exact_time(summary.last_asked).into());
                tile.selected = self.view == View::Answer(id);
                collection.tiles.push(tile);
            }
            return collection;
        }

        let rows = self.rows(cx);
        let highlight = self.cursor.highlight(rows);
        let hits = self.hits(cx);
        let offered = self.offered(&self.query, None, &self.offered, cx);
        let mut ask_tile = rows
            .rows()
            .contains(&AskRow::Ask)
            .then(|| self.ask_tile(offered.as_ref().map(|(_, offer, _)| *offer), cx));
        let bardo = self.bardo.read(cx);
        for (at, row) in rows.rows().into_iter().enumerate() {
            let on_click: OnClick =
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.cursor.put(row);
                    this.run_pick(AskPick::from(row), window, cx);
                }));
            let mut tile = match row {
                AskRow::Saved => {
                    let mut tile = Tile::new("guide-saved-answer", on_click);
                    tile.title = Some(tr(bardo, Text::AskSaved));
                    tile.text = offered
                        .as_ref()
                        .and_then(|(_, _, saved)| saved.as_ref())
                        .map(|saved| SharedString::from(one_line(&saved.question, TITLE_CHARS)));
                    tile
                }
                AskRow::Ask => match ask_tile.take() {
                    Some(tile) => tile,
                    None => continue,
                },
                AskRow::Hit(ix) => {
                    let hit = &hits[ix];
                    let title = match &hit.section_title {
                        Some(section) => format!("{} › {section}", hit.page_title),
                        None => hit.page_title.clone(),
                    };
                    let mut tile = Tile::new(("guide-hit", ix), on_click);
                    tile.title = Some(SharedString::from(title));
                    tile.text = Some(SharedString::from(hit.snippet.clone()));
                    tile
                }
            };
            tile.selected = highlight == Some(at);
            collection.tiles.push(tile);
        }
        if hits.is_empty() {
            collection.controls.push(
                div()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(SharedString::from(bardo.text_with(
                        Text::GuideSearchEmpty,
                        &[("query", self.query.trim())],
                    )))
                    .into_any_element(),
            );
        }
        collection
    }

    /// The *Ask Bardo* row: the model and the bound, or why it cannot
    /// send now.
    fn ask_tile(&self, offer: Option<AskOffer>, cx: &mut Context<Self>) -> Tile {
        let bardo = self.bardo.read(cx);
        let state = offer.map_or(AskState::Ready, |offer| offer.state);
        let on_click: OnClick = match state {
            AskState::Ready => Rc::new(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.cursor.put(AskRow::Ask);
                this.run_pick(AskPick::Ask, window, cx);
            })),
            // Settings › Keys and plans.
            AskState::NoKey => Rc::new(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(GuideScreenEvent::Go(GuidePlace::Settings(
                    SettingsTab::Keys,
                )));
            })),
            AskState::Busy => Rc::new(|_: &ClickEvent, _: &mut Window, _: &mut App| {}),
        };
        let mut tile = Tile::new("guide-ask-bardo", on_click);
        tile.title = Some(tr(bardo, Text::AskRow));
        tile.text = Some(SharedString::from(match (state, offer) {
            (AskState::NoKey, _) => {
                let keys =
                    bardo.place_name(CatalogPlace::At(GuidePlace::Settings(SettingsTab::Keys)));
                format!(
                    "{} {}",
                    bardo.text(Text::AskNoKey),
                    bardo.text_with(Text::AskOpenKeys, &[("place", &keys)])
                )
            }
            (AskState::Busy, _) => bardo.text(Text::AskBusy).into_owned(),
            (AskState::Ready, Some(offer)) => format!(
                "{} · {} · Ctrl+Enter",
                bardo.text(Text::HelpModelName(offer.model)),
                bound_text(bardo, offer.bound)
            ),
            (AskState::Ready, None) => String::new(),
        }));
        tile.attention = state == AskState::Ready;
        tile.marks = vec![
            gpui_kit::component::Icon::new(IconName::Bot)
                .small()
                .into_any_element(),
        ];
        tile
    }

    /// One block of Markdown, following its links here.
    fn markdown(&self, id: String, markdown: &str, cx: &mut Context<Self>) -> TextView {
        let this = cx.entity().downgrade();
        // Five columns fit in the narrowest window, where the component's
        // own width for a cell cuts the last one.
        let cell = StyleRefinement::default();
        let cell = match layout::room(cx).class() {
            bardo_app::WindowClass::Narrow => cell.min_w(rems(3.)).px_1(),
            // A short column beside two long ones keeps its words whole
            // (a network's name).
            _ => cell.min_w(rems(7.)),
        };
        // The guide's own pictures (the finishes' test cards) go inline.
        TextView::markdown(
            ElementId::Name(id.into()),
            bardo_app::with_pictures(markdown).into_owned(),
        )
        .selectable(true)
        .style(
            TextViewStyle::default()
                .paragraph_gap(rems(0.75))
                .table_cell(cell),
        )
        .on_link_click(move |url, _, _, cx| {
            let url = url.to_string();
            let _ = this.update(cx, |this, cx| this.follow(&url, cx));
        })
    }

    /// The page: its introduction, then each section under its heading.
    fn content(&self, page: &GuidePage, cx: &mut Context<Self>) -> AnyElement {
        let language = self.bardo.read(cx).ui_language();
        let key = format!("guide-{language}-{}", page.id);
        let mut blocks: Vec<AnyElement> = Vec::new();
        if !page.intro.is_empty() {
            blocks.push(
                self.markdown(format!("{key}-intro"), &page.intro, cx)
                    .into_any_element(),
            );
        }
        for section in &page.sections {
            let sections = Rc::clone(&self.sections);
            let (sections_at, scroll) = (Rc::clone(&self.sections_at), self.scroll.clone());
            let id = section.id.clone();
            // Records where the section was drawn, for links to it.
            let probe = canvas(
                move |bounds, _, _| {
                    sections.borrow_mut().insert(id.clone(), bounds);
                    sections_at.set(scroll.offset().y);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();
            blocks.push(
                v_flex()
                    .relative()
                    .gap_2()
                    .child(section_title(&section.title))
                    .child(self.markdown(format!("{key}-{}", section.id), &section.body, cx))
                    .child(probe)
                    .into_any_element(),
            );
        }
        v_flex()
            .gap_6()
            .text_body()
            .children(blocks)
            .into_any_element()
    }

    /// A button on the answer page.
    fn action_button(
        &self,
        action: AnswerAction,
        button: Button,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // *Delete* and *Clear my questions* stand outside the page's text.
        div()
            .on_key_down(cx.listener(Self::on_answer_key))
            .child(
                button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.act(action, window, cx);
                })),
            )
            .into_any_element()
    }

    /// One saved question and its answer.
    fn turn(&self, ix: usize, turn: &TurnView, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let mut body: Vec<AnyElement> = vec![question_bubble(&turn.question, cx)];
        let kind_line = match turn.kind {
            None => Some((Tone::Warning, Text::HelpAnswerUnreadable)),
            Some(AnswerKind::NotCovered) => Some((Tone::Info, Text::HelpAnswerNotCovered)),
            Some(AnswerKind::OutOfScope) => Some((Tone::Info, Text::HelpAnswerOutOfScope)),
            Some(AnswerKind::Question) => Some((Tone::Info, Text::HelpAnswerQuestionBack)),
            Some(AnswerKind::Answer) => None,
        };
        if let Some((tone, text)) = kind_line {
            body.push(kit::said(tone, text, bardo, cx).into_any_element());
        }
        if turn.older_version && turn.kind.is_some() {
            body.push(
                kit::notice(Tone::Warning, tr(bardo, Text::HelpAnswerOlder), cx).into_any_element(),
            );
        }
        if !turn.reply.is_empty() {
            body.push(
                self.markdown(format!("help-reply-{}", turn.id), &turn.reply, cx)
                    .into_any_element(),
            );
        }
        let steps: Vec<AnyElement> = turn
            .steps
            .iter()
            .enumerate()
            .map(|(number, step)| {
                let show = step.pointer.map(|_| {
                    let button = kit::button_with_icon(
                        ElementId::Name(format!("help-show-{ix}-{number}").into()),
                        IconName::Eye,
                        tr(self.bardo.read(cx), Text::GuideShowMe),
                        kit::Rank::Secondary,
                    );
                    self.action_button(
                        AnswerAction::ShowMe {
                            turn: ix,
                            step: number,
                        },
                        button,
                        cx,
                    )
                });
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .flex_none()
                            .size(rems(1.5))
                            .rounded_full()
                            .bg(t.selected)
                            .text_color(t.text)
                            .text_caption()
                            .font_semibold()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(SharedString::from((number + 1).to_string())),
                    )
                    // *Show me* under the step's text, so a narrow window
                    // keeps the text its width.
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(kit::scaled(6.))
                            .items_start()
                            .child(self.markdown(
                                format!("help-step-{}-{number}", turn.id),
                                &step.text,
                                cx,
                            ))
                            .children(show),
                    )
                    .into_any_element()
            })
            .collect();
        if !steps.is_empty() {
            body.push(v_flex().gap_3().children(steps).into_any_element());
        }
        let bardo = self.bardo.read(cx);
        if turn.unconfirmed {
            body.push(
                kit::notice(Tone::Warning, tr(bardo, Text::HelpAnswerUnconfirmed), cx)
                    .into_any_element(),
            );
        }
        if turn.unknown_names {
            body.push(
                kit::notice(Tone::Warning, tr(bardo, Text::HelpAnswerUnknownNames), cx)
                    .into_any_element(),
            );
        }
        if !turn.sources.is_empty() {
            let sources: Vec<AnyElement> = turn
                .sources
                .iter()
                .enumerate()
                .map(|(number, source)| match &source.link {
                    Some(_) => {
                        let button = source_button(
                            ElementId::Name(format!("help-source-{ix}-{number}").into()),
                            &source.title,
                        );
                        self.action_button(
                            AnswerAction::Source {
                                turn: ix,
                                source: number,
                            },
                            button,
                            cx,
                        )
                    }
                    // Gone after an update: its name, as text.
                    None => div()
                        .px_2()
                        .text_body()
                        .text_color(look(cx).tokens.text2)
                        .child(SharedString::from(source.title.clone()))
                        .into_any_element(),
                })
                .collect();
            let bardo = self.bardo.read(cx);
            body.push(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::HelpAnswerSources).to_uppercase()),
                    )
                    .children(sources)
                    .into_any_element(),
            );
        }
        // What it cost and who answered; *Copy* and *Ask again*.
        let bardo = self.bardo.read(cx);
        let cost = match turn.billed {
            Some(billed) => bardo.text_with(
                Text::HelpAnswerCost,
                &[("model", &turn.model), ("price", &bardo.money(billed))],
            ),
            None => bardo.text_with(Text::HelpAnswerCostUnknown, &[("model", &turn.model)]),
        };
        let copy_label = tr(
            bardo,
            if self.copied == Some(ix) {
                Text::HelpAnswerCopied
            } else {
                Text::HelpAnswerCopy
            },
        );
        let copy = turn.kind.map(|_| {
            let button = kit::button_with_icon(
                ElementId::Name(format!("help-copy-{ix}").into()),
                IconName::Copy,
                copy_label,
                kit::Rank::Quiet,
            );
            self.action_button(AnswerAction::Copy { turn: ix }, button, cx)
        });
        let ask_again = turn.older_version.then(|| {
            let button = kit::button(
                ElementId::Name(format!("help-ask-again-{ix}").into()),
                tr(self.bardo.read(cx), Text::HelpAnswerAskAgain),
                kit::Rank::Secondary,
            );
            self.action_button(AnswerAction::AskAgain { turn: ix }, button, cx)
        });
        body.push(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(kit::dated(
                    ("answer-asked", ix),
                    div()
                        .min_w_0()
                        .text_caption()
                        .text_color(t.text2)
                        .child(SharedString::from(format!(
                            "{cost} · {}",
                            self.bardo.read(cx).time_ago(turn.asked_at)
                        ))),
                    self.bardo.read(cx),
                    turn.asked_at,
                ))
                .children(ask_again)
                .children(copy)
                .into_any_element(),
        );
        v_flex()
            .gap_3()
            .pb_4()
            .border_b(t.border_width)
            .border_color(t.border)
            .children(body)
            .into_any_element()
    }

    /// The answer page: the conversation's questions and answers, the one
    /// on its way, and the follow-up field.
    fn answer_content(
        &mut self,
        page: &HelpPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut blocks: Vec<AnyElement> = Vec::new();
        for (ix, turn) in page.turns.iter().enumerate() {
            blocks.push(self.turn(ix, turn, cx));
        }
        if let Some(pending) = &page.pending {
            let bardo = self.bardo.read(cx);
            let mut pending_blocks = vec![question_bubble(&pending.question, cx)];
            let (line, action, label) = match pending.state {
                PendingState::Waiting => (
                    kit::notice(Tone::Info, tr(bardo, Text::HelpAnswerWaiting), cx),
                    AnswerAction::Stop,
                    Text::HelpAnswerStop,
                ),
                PendingState::Stopped => (
                    kit::notice(Tone::Neutral, tr(bardo, Text::HelpAnswerStopped), cx),
                    AnswerAction::TryAgain,
                    Text::HelpAnswerTryAgain,
                ),
                PendingState::Failed(kind) => (
                    kit::notice(
                        Tone::Danger,
                        bardo.text_with(
                            Text::HelpAnswerFailed,
                            &[("reason", &bardo.text(Text::JobFailureKindName(kind)))],
                        ),
                        cx,
                    ),
                    AnswerAction::TryAgain,
                    Text::HelpAnswerTryAgain,
                ),
            };
            // Stop and Try again are told apart, so a double press on
            // Stop is never a paid Try again.
            let id = match action {
                AnswerAction::Stop => "help-stop",
                _ => "help-try-again",
            };
            let button = kit::button(id, tr(bardo, label), kit::Rank::Secondary);
            pending_blocks.push(line.into_any_element());
            pending_blocks.push(self.action_button(action, button, cx));
            blocks.push(
                v_flex()
                    .gap_3()
                    .items_start()
                    .children(pending_blocks)
                    .into_any_element(),
            );
        }
        blocks.push(self.follow_up_part(page, window, cx));
        // *Stop* goes as the answer comes: the page's keys go on.
        if self.answer_keys.contains_focused(window, cx) {
            kit::falls_back_to(&self.answer_keys);
        }
        v_flex()
            .id("help-answer-page")
            .debug_selector(|| "help-answer-page".into())
            .track_focus(&self.answer_keys)
            .on_key_down(cx.listener(Self::on_answer_key))
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.follow_up.focus_handle(cx).is_focused(window) {
                        this.answer_keys.focus(window, cx);
                    }
                }),
            )
            .gap_6()
            .text_body()
            .children(blocks)
            .into_any_element()
    }

    /// The follow-up field with its own price, or *New question*.
    fn follow_up_part(
        &mut self,
        page: &HelpPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        match page.follow_up {
            FollowUp::Full => {
                let line = div()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(tr(bardo, Text::HelpAnswerFull));
                let button = kit::button(
                    "help-new-question",
                    tr(bardo, Text::HelpAnswerNewQuestion),
                    kit::Rank::Secondary,
                );
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(line)
                    .child(self.action_button(AnswerAction::NewQuestion, button, cx))
                    .into_any_element()
            }
            FollowUp::Waiting | FollowUp::Open => {
                let waiting = page.follow_up == FollowUp::Waiting;
                let offered = self.offered(
                    &self.follow_text,
                    Some(page.conversation),
                    &self.follow_offered,
                    cx,
                );
                let bardo = self.bardo.read(cx);
                let price = offered
                    .as_ref()
                    .map(|(_, offer, _)| bound_text(bardo, offer.bound));
                let ready = !waiting
                    && offered
                        .as_ref()
                        .is_some_and(|(_, offer, _)| offer.state == AskState::Ready);
                let label = match &price {
                    Some(price) => {
                        bardo.text_with(Text::HelpAnswerFollowUpAsk, &[("price", price)])
                    }
                    None => bardo.text(Text::AskRow).into_owned(),
                };
                let language = bardo.ui_language();
                if self.follow_language != Some(language) {
                    let placeholder = tr(bardo, Text::HelpAnswerFollowUp);
                    self.follow_language = Some(language);
                    self.follow_up.update(cx, |input, cx| {
                        input.set_placeholder(placeholder, window, cx)
                    });
                }
                let t = look(cx).tokens;
                // The field keeps its placeholder whole: where the panel
                // does not hold the button beside it, it goes under (#880).
                let rem = window.rem_size();
                let asks = kit::text_width(
                    &tr(self.bardo.read(cx), Text::HelpAnswerFollowUp),
                    bardo_app::TextRole::Body,
                    gpui_kit::FontWeight::NORMAL,
                    None,
                    window,
                    cx,
                ) + t.control_pad.to_pixels(rem) * 2.
                    + kit::scaled(FIELD_EDGE).to_pixels(rem);
                let field = div()
                    .flex_grow(1.)
                    .flex_basis(asks)
                    .min_w_0()
                    .rounded(t.radius)
                    .capture_action(|_: &MoveDown, window, cx| {
                        kit::tab(false, window, cx);
                        cx.stop_propagation();
                    })
                    .capture_action(|_: &MoveUp, window, cx| {
                        kit::tab(true, window, cx);
                        cx.stop_propagation();
                    })
                    .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                        this.focus_search(window, cx);
                        cx.stop_propagation();
                    }))
                    .child(kit::input(&self.follow_up).disabled(waiting));
                let send = kit::button(
                    "help-follow-up-ask",
                    SharedString::from(label),
                    kit::lead_if(ready, kit::Lead::Decision),
                )
                .disabled(!ready)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.ask_follow_up(BudgetConsent::Ask, window, cx);
                }));
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(field)
                    .child(send)
                    .into_any_element()
            }
        }
    }

    /// The section being read: the one the page was opened at, while it
    /// stays there, else the last whose title went by the top of the page.
    fn section_read(&self, page: &GuidePage) -> Option<String> {
        let at = self.scroll.offset();
        // Scrolled since they were drawn, they are that much further.
        let top = self.scroll.bounds().top() + kit::scaled_px(READ_FROM)
            - (at.y - self.sections_at.get());
        let sections = self.sections.borrow();
        if let Some((section, left_at)) = &self.opened_at
            && *left_at == at
            // At the page's end, or at its top still: the text may have
            // moved as the window changed size.
            && (at.y <= -self.scroll.max_offset().y
                || (sections.get(section)).is_some_and(|bounds| {
                    bounds.top() <= top && bounds.bottom() > self.scroll.bounds().top()
                }))
        {
            return Some(section.clone());
        }
        let drawn = page.sections.iter().take_while(|section| {
            (sections.get(&section.id)).is_some_and(|bounds| bounds.top() <= top)
        });
        drawn.last().map(|section| section.id.clone())
    }

    /// What the frame after one drawn does: a test's window has no frames
    /// of its own.
    #[cfg(test)]
    pub(crate) fn next_frame_for_tests(&mut self, cx: &mut Context<Self>) {
        self.apply_reveal(cx);
    }

    /// Whether what the pointer rests on is not to light up.
    #[cfg(test)]
    pub(crate) fn rests_for_tests(&self) -> bool {
        self.pointer_rests
    }

    #[cfg(test)]
    pub(crate) fn read_for_tests(&self, cx: &App) -> Option<String> {
        let page = self.bardo.read(cx).guide().page(&self.page).cloned();
        self.section_read(&page?)
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    /// "On this page": the sections, the page's tour and its place.
    fn aside(&self, page: &GuidePage, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let read = self.section_read(page);
        let rests = self.pointer_rests;
        let links = page.sections.iter().map(|section| {
            let (page_id, id) = (page.id.clone(), section.id.clone());
            let read = read.as_ref() == Some(&id);
            kit::press(
                ElementId::Name(format!("guide-toc-{id}").into()),
                section.title.clone(),
            )
            .px_2()
            .py_1()
            .rounded(t.radius)
            .text_body()
            .text_color(if read { t.text } else { t.text2 })
            .cursor_pointer()
            .when(read, |row| row.bg(t.selected))
            .when(!read && !rests, |row| {
                row.hover(|row| row.bg(t.hover).text_color(t.text))
            })
            .child(SharedString::from(section.title.clone()))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open(&page_id, Some(&id), cx);
            }))
        });
        let show_me = page.tour.map(|tour| {
            kit::button_with_icon(
                "guide-show-me",
                IconName::Eye,
                tr(bardo, Text::GuideShowMe),
                kit::Lead::NextStep,
            )
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(GuideScreenEvent::Tour(tour));
            }))
        });
        let go_to = page.place.map(|place| {
            let label = bardo.text_with(Text::GuideGoTo, &[("place", &place_name(bardo, place))]);
            kit::button(
                "guide-go-to",
                SharedString::from(label),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(GuideScreenEvent::Go(place));
            }))
        });
        v_flex()
            .gap_3()
            .when(rests, |aside| {
                aside.on_mouse_move(cx.listener(|this, _, _, cx| {
                    this.pointer_rests = false;
                    cx.notify();
                }))
            })
            .child(
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_caption()
                            .font_semibold()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::GuideOnThisPage).to_uppercase()),
                    )
                    .child(kit::grouped(
                        kit::Ways::Column,
                        v_flex().gap(kit::scaled(2.)).children(links),
                    )),
            )
            .when(show_me.is_some() || go_to.is_some(), |aside| {
                aside.child(
                    v_flex()
                        .gap_2()
                        .pt_3()
                        .border_t(t.border_width)
                        .border_color(t.border)
                        .children(show_me)
                        .children(go_to),
                )
            })
            .into_any_element()
    }

    /// Beside an answer: where questions are kept, and *Clear my
    /// questions*.
    fn answer_aside(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let clear = kit::button(
            "help-clear-questions",
            tr(bardo, Text::HelpAnswerClear),
            kit::Rank::Secondary,
        );
        let clear = self.action_button(AnswerAction::Clear, clear, cx);
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_3()
            .items_start()
            .child(
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::HelpAnswerKept)),
            )
            .child(clear)
            .into_any_element()
    }

    /// What waits above the content: the budget's question, or what went
    /// wrong.
    fn notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notices = Vec::new();
        if let Some(budget) = &self.budget {
            let bardo = self.bardo.read(cx);
            notices.push(budget_question(
                "help-budget",
                bardo,
                &budget.estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    let Some(budget) = this.budget.take() else {
                        return;
                    };
                    match budget.then {
                        AfterBudget::Retry(job) => {
                            this.try_again(job, BudgetConsent::Confirmed, cx);
                        }
                        AfterBudget::Ask {
                            typed,
                            conversation,
                        } => this.ask(typed, conversation, BudgetConsent::Confirmed, window, cx),
                    }
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.budget = None;
                    cx.notify();
                }),
            ));
        }
        if let Some(problem) = self.problem {
            let bardo = self.bardo.read(cx);
            notices.push(kit::said(Tone::Warning, problem, bardo, cx).into_any_element());
        }
        notices
    }
}

/// The most a question can cost, as the row says it: `under US$ 0.01`,
/// `up to US$ 0.16`, rounded up to the cent.
fn bound_text(bardo: &Bardo, bound: Option<Money>) -> String {
    let Some(bound) = bound else {
        return bardo.text(Text::AskPriceUnknown).into_owned();
    };
    if bound == Money::ZERO {
        return bardo.text(Text::AskOnPlan).into_owned();
    }
    let cent = Money::from_cents(1);
    if bound < cent {
        return bardo.money(Money::from_micros(1));
    }
    let cents = bound.micros().div_ceil(cent.micros());
    bardo.text_with(
        Text::AskUpTo,
        &[("amount", &bardo.money(Money::from_cents(cents)))],
    )
}

/// A section's title over its text. It stands alone, on as many lines as
/// it needs: in [`kit::section_heading`]'s row, made for what goes beside
/// a heading, a long title ran past the window's edge instead.
fn section_title(title: &str) -> Div {
    div()
        .text_heading()
        .font_semibold()
        .child(SharedString::from(title.to_owned()))
}

/// The button to a section an answer used, "Page › Section": as wide as
/// the answer, the name on as many lines as it needs.
fn source_button(id: ElementId, title: &str) -> Button {
    let title = SharedString::from(title.to_owned());
    let t = crate::appearance::tokens();
    kit::button_holding(id, title.clone(), kit::Rank::Quiet)
        .icon(IconName::BookOpen)
        .h_auto()
        .min_h(t.control)
        .w_full()
        .py_1()
        .justify_start()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_body()
                .child(title),
        )
}

/// The user's question, set apart.
fn question_bubble(question: &str, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    div()
        .px_3()
        .py_2()
        .rounded(t.radius_lg)
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .text_body()
        .font_semibold()
        .text_color(t.text)
        .child(SharedString::from(question.to_owned()))
        .into_any_element()
}

/// A place's name as the navigation says it: "Settings › Keys and plans".
fn place_name(bardo: &Bardo, place: GuidePlace) -> String {
    bardo.place_name(CatalogPlace::At(place))
}

/// The most saved questions the Ask panel lists before one is asked.
const PANEL_QUESTIONS: usize = 5;

impl GuideScreen {
    /// The Ask panel's body (#423): the field, the rows under it while
    /// something is typed, else the conversation on screen, else the
    /// latest saved questions; above them the step followed, with *Next
    /// step*. The same field, rows, answers and follow-up as the Guide's,
    /// on the same conversations.
    pub fn panel(
        &mut self,
        following: Option<Following>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_placeholder(window, cx);
        let t = look(cx).tokens;
        let answer = self.shown_answer(cx);
        let bardo = self.bardo.read(cx);
        let open_in_guide = kit::icon_button(
            "ask-panel-open-in-guide",
            IconName::BookOpen,
            tr(bardo, Text::AskPanelOpenInGuide),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.emit(GuideScreenEvent::ShowGuide);
        }));
        let close = kit::icon_button(
            "ask-panel-close",
            IconName::Close,
            tr(bardo, Text::AskPanelClose),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.emit(GuideScreenEvent::ClosePanel);
        }));
        let head = h_flex()
            .gap_2()
            .items_center()
            .child(
                // One line beside its two buttons, in every style: where
                // the heading's size does not fit whole, the body's (#638).
                div().flex_1().min_w_0().child(kit::first_fitting(
                    [
                        div().text_heading(),
                        div()
                            .text_body()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    ]
                    .into_iter()
                    .map(|title| {
                        title
                            .font_semibold()
                            .child(tr(bardo, Text::AskRow))
                            .into_any_element()
                    })
                    .collect(),
                )),
            )
            .child(open_in_guide)
            .child(close);
        let field = self.search_field(answer.is_some(), cx);

        let mut body: Vec<AnyElement> = Vec::new();
        if !self.query.trim().is_empty() {
            let guide = self.bardo.read(cx).guide();
            let page = guide
                .page(&self.page)
                .unwrap_or_else(|| guide.first())
                .clone();
            let collection = self.collection(&page, cx);
            // The line that says nothing was found, after the field.
            body.extend(collection.controls.into_iter().skip(1));
            body.extend(
                collection
                    .tiles
                    .into_iter()
                    .map(|tile| layout::tile_row(tile, cx)),
            );
        } else if let Some(answer) = &answer {
            body.push(self.answer_content(answer, window, cx));
            // What the Guide shows in the header and beside the page, so
            // the keyboard's order reaches nothing unseen.
            let actions = answer.actions();
            // Whichever comes first starts the line, as `kit::line_start`.
            let start = kit::scaled(kit::START_PAD);
            let delete = actions.contains(&AnswerAction::Delete).then(|| {
                let button = kit::button_with_icon(
                    "help-delete",
                    IconName::Delete,
                    tr(self.bardo.read(cx), Text::HelpAnswerDelete),
                    kit::Rank::Quiet,
                )
                .px(start);
                self.action_button(AnswerAction::Delete, button, cx)
            });
            let clear = kit::button(
                "help-clear-questions",
                tr(self.bardo.read(cx), Text::HelpAnswerClear),
                kit::Rank::Quiet,
            )
            .px(start);
            let clear = self.action_button(AnswerAction::Clear, clear, cx);
            body.push(
                h_flex()
                    .pt_3()
                    .ml(-start)
                    .gap_2()
                    .flex_wrap()
                    .children(delete)
                    .child(clear)
                    .into_any_element(),
            );
        } else {
            let questions = self.saved_questions(cx);
            let bardo = self.bardo.read(cx);
            body.push(
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::AskPanelHint))
                    .into_any_element(),
            );
            if !questions.is_empty() {
                body.push(
                    div()
                        .pt_2()
                        .text_caption()
                        .font_semibold()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::GuideYourQuestions).to_uppercase())
                        .into_any_element(),
                );
            }
            for summary in questions.iter().take(PANEL_QUESTIONS) {
                let id = summary.id;
                let mut tile = Tile::new(
                    ElementId::Name(format!("ask-panel-question-{id}").into()),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_answer(id, cx);
                    })),
                );
                let bardo = self.bardo.read(cx);
                tile.title = Some(SharedString::from(one_line(&summary.question, TITLE_CHARS)));
                tile.title_lines = Some(TITLE_LINES);
                tile.text = Some(SharedString::from(bardo.time_ago(summary.last_asked)));
                tile.text_tip = Some(bardo.exact_time(summary.last_asked).into());
                body.push(layout::tile_row(tile, cx));
            }
        }

        // The step followed, while its conversation is the one shown.
        let shown = match self.view {
            View::Answer(conversation) if self.query.trim().is_empty() => Some(conversation),
            _ => None,
        };
        let step = following
            .filter(|following| Some(following.conversation) == shown)
            .map(|following| self.following_line(&following, cx));
        let notices = self.notices(cx);
        v_flex()
            .id("ask-panel")
            .size_full()
            .min_h_0()
            .gap_3()
            .child(head)
            .child(field)
            .children(notices)
            .children(step)
            .child(
                div()
                    .id("ask-panel-body")
                    .flex_1()
                    .min_h_0()
                    .scrolls_y()
                    .track_scroll(&self.panel_scroll)
                    // Rows keep their height and the body scrolls.
                    .child(v_flex().gap_1().children(body)),
            )
            .into_any_element()
    }

    /// The step followed, over the answer: its number and text, and *Next
    /// step* while there is one.
    fn following_line(&self, following: &Following, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let number = bardo.text_with(
            Text::AskPanelStep,
            &[
                ("number", &(following.step + 1).to_string()),
                ("steps", &following.steps.to_string()),
            ],
        );
        let next = following.has_next().then(|| {
            kit::button_with_icon(
                "ask-panel-next-step",
                IconName::ArrowRight,
                tr(bardo, Text::AskPanelNextStep),
                kit::Lead::NextStep,
            )
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(GuideScreenEvent::NextStep);
            }))
        });
        kit::well(cx)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_caption()
                                    .font_semibold()
                                    .text_color(t.text2)
                                    .child(SharedString::from(number)),
                            )
                            .child(SharedString::from(following.text.clone())),
                    )
                    .children(next),
            )
            .into_any_element()
    }
}

impl Render for GuideScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_placeholder(window, cx);
        if self.reveal.is_some() {
            let this = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.apply_reveal(cx));
            });
        }
        let guide = self.bardo.read(cx).guide();
        let page = guide
            .page(&self.page)
            .unwrap_or_else(|| guide.first())
            .clone();
        let answer = self.shown_answer(cx);
        let bardo = self.bardo.read(cx);
        let mut parts = match &answer {
            Some(answer) => {
                let first = answer
                    .turns
                    .first()
                    .map(|turn| turn.question.as_str())
                    .or(answer
                        .pending
                        .as_ref()
                        .map(|pending| pending.question.as_str()))
                    .unwrap_or_default();
                let mut header = Header::new(SharedString::from(one_line(first, TITLE_CHARS)));
                header.trail = vec![
                    tr(bardo, Text::DestinationName(Destination::Guide)).into_any_element(),
                    tr(bardo, Text::GuideYourQuestions).into_any_element(),
                ];
                let actions = answer.actions();
                if actions.contains(&AnswerAction::Delete) {
                    let button = kit::button_with_icon(
                        "help-delete",
                        IconName::Delete,
                        tr(bardo, Text::HelpAnswerDelete),
                        kit::Rank::Quiet,
                    );
                    header.controls = vec![self.action_button(AnswerAction::Delete, button, cx)];
                }
                let mut parts = ScreenParts::new(header);
                parts.content = vec![self.answer_content(answer, window, cx)];
                parts.aside = vec![self.answer_aside(cx)];
                parts
            }
            None => {
                let mut header = Header::new(SharedString::from(page.title.clone()));
                header.trail = vec![
                    tr(bardo, Text::DestinationName(Destination::Guide)).into_any_element(),
                    tr(bardo, Text::GuideGroupName(page.group)).into_any_element(),
                ];
                let mut parts = ScreenParts::new(header);
                parts.content = vec![self.content(&page, cx)];
                parts.aside = vec![self.aside(&page, cx)];
                parts
            }
        };
        parts.notices = self.notices(cx);
        parts.room = PageRoom::Read;
        parts.collection = Some(self.collection(&page, cx));
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::Guide;
    use bardo_app::bardo_domain::{UiStyle, UiTheme, UiThemePreference};
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::appearance;

    /// The narrowest a page is drawn: Palco at 640 px.
    const NARROWEST: f32 = 264.;
    /// How many section names of each language are drawn.
    const COUNT: usize = 24;

    thread_local! {
        /// The size each probe was drawn at in the last frame, by name.
        static DRAWN: RefCell<HashMap<String, (f32, f32)>> = RefCell::default();
    }

    /// `element`, noting under `key` the size it was drawn at.
    fn probed(key: String, element: impl IntoElement) -> Div {
        div().flex_none().relative().child(element).child(
            canvas(
                move |bounds: Bounds<Pixels>, _, _| {
                    let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    DRAWN.with_borrow_mut(|drawn| drawn.insert(key, size));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    fn drawn(key: String) -> (f32, f32) {
        DRAWN.with_borrow(|drawn| drawn[&key])
    }

    /// Each section's title and source button in a column as narrow as
    /// the page gets, and each text on one line, for its length.
    struct Titles(Vec<(String, String)>);

    impl Render for Titles {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let column = |key: String, element: AnyElement| {
                probed(key, v_flex().w(kit::fixed(NARROWEST)).child(element))
            };
            let line = |key: String, text: Div| {
                h_flex().child(probed(key, text.flex_none().whitespace_nowrap()))
            };
            v_flex().children(self.0.iter().enumerate().flat_map(|(ix, (title, source))| {
                [
                    line(
                        format!("title-line-{ix}"),
                        div().text_heading().font_semibold().child(title.clone()),
                    ),
                    column(
                        format!("title-{ix}"),
                        section_title(title).into_any_element(),
                    ),
                    line(
                        format!("source-line-{ix}"),
                        // A button's lines are this close.
                        div()
                            .text_body()
                            .line_height(gpui_kit::relative(1.25))
                            .child(source.clone()),
                    ),
                    column(
                        format!("source-{ix}"),
                        source_button(ElementId::from(("source", ix)), source).into_any_element(),
                    ),
                ]
            }))
        }
    }

    /// Issue #843: at 640 px a long section title, and the button to
    /// that section under an answer, ran past the window's edge.
    #[gpui_kit::test]
    fn a_long_section_name_takes_the_lines_it_needs(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
        });
        for &style in UiStyle::ALL {
            for language in UiLanguage::ALL {
                cx.update(|cx| {
                    let paper = UiThemePreference::fixed(UiTheme::Paper);
                    appearance::init(style, appearance::Choices::themed(paper), cx);
                });
                let mut names: Vec<(String, String)> = Guide::load(language)
                    .pages()
                    .iter()
                    .flat_map(|page| {
                        page.sections.iter().map(|section| {
                            let source = format!("{} › {}", page.title, section.title);
                            (section.title.clone(), source)
                        })
                    })
                    .collect();
                // The longest are the ones at risk, and quick to draw.
                names.sort_by_key(|(title, _)| std::cmp::Reverse(title.chars().count()));
                names.truncate(COUNT);
                let (_, cx) = cx.add_window_view(|_, _| Titles(names.clone()));
                cx.update(|window, cx| window.draw(cx).clear(cx));
                for kind in ["title", "source"] {
                    let mut long = 0;
                    for (ix, name) in names.iter().enumerate() {
                        let (length, line) = drawn(format!("{kind}-line-{ix}"));
                        let (_, height) = drawn(format!("{kind}-{ix}"));
                        let lines = (length / NARROWEST).ceil();
                        long += usize::from(lines > 1.);
                        assert!(
                            height + 0.5 >= lines * line,
                            "{style:?} {language:?}: {name:?} is {length} long and {height} high",
                        );
                    }
                    assert!(long > 0, "{style:?} {language:?}: no long {kind} to check");
                }
            }
        }
    }
}
