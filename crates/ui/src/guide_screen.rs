//! The Guide screen (issue #106): the user guide inside the app. The table
//! of contents (or the search results) is the collection, the page is the
//! content, and "On this page" is the aside, so each layout places it as
//! it places any other screen. The pages are `bardo_app`'s [`Guide`],
//! read from `docs/guide/`; this screen only draws them and follows their
//! links.
//!
//! Ask Bardo (#422, docs/spec/ask-bardo.md) lives here too: the field
//! lists the *Ask Bardo* row over the matching sections, an answer shows
//! in the content as a page of its own, and the contents gain *Your
//! questions*. What the rows are, which one Enter takes and what a
//! conversation shows are `bardo_app`'s (`HelpField`, `HelpPage`); the
//! answer page is drawn in [`answer`].

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    HelpConversationId, HelpModel, HelpQuestionId, JobId, TourId, UiLanguage, VideoProjectId,
};
use bardo_app::{
    AnswerStep, AskRow, AskState, Bardo, BudgetConsent, CatalogPlace, Destination, FieldHighlight,
    FieldPick, FieldRow, GuideLink, GuidePage, GuidePlace, HelpAskError, HelpField, HelpListEntry,
    HelpPage, HelpPending, HelpPendingState, HelpRemoveError, JobActionError, PointerTarget,
    RowKey, SettingsTab, SpendEstimate, Step, Text,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{IconName, Sizable as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ElementId, Entity, EventEmitter, FocusHandle, KeyBinding,
    Pixels, Point, ScrollHandle, SharedString, Subscription, Task, Window, actions, canvas, div,
    point, px, rems,
};

use crate::appearance::look;
use crate::guide;
use crate::kit;
use crate::layout;
use crate::parts::{Collection, CollectionKeys, CollectionKind, Header, ScreenParts, Tile};
use crate::shell::tr;
use crate::spend;

mod answer;

actions!(guide, [OpenGuide, TourThisScreen, AskBardo]);

/// F1 opens the guide from any screen; Shift+F1 starts the screen's tour;
/// Ctrl+F1 opens the guide to ask Bardo, from any screen but the editor.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("f1", OpenGuide, None),
        KeyBinding::new("shift-f1", TourThisScreen, None),
        KeyBinding::new("ctrl-f1", AskBardo, None),
    ]);
}

/// How often the screen looks at the jobs: a question being answered
/// shows its answer when its job ends.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// How many of *Your questions* the contents list until asked for all.
const RECENT_QUESTIONS: usize = 5;

/// The page's Markdown is laid out in the background, section by section,
/// so a move to a section keeps aiming at it until its place has held for
/// `REVEAL_STEADY` frames, for at most `REVEAL_FRAMES` frames.
const REVEAL_FRAMES: u8 = 60;
const REVEAL_STEADY: u8 = 4;

/// What the guide asks of the window around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideScreenEvent {
    /// "Show me", or a tour link: start the tour.
    Tour(TourId),
    /// "Go to …", or a place link: open the place.
    Go(GuidePlace),
    /// A `bardo:show/` link: open the place and light the control (#419).
    Show(PointerTarget),
    /// *Show me* on a step of an answer (#422).
    ShowStep(AnswerStep),
}

/// The rows under the field, for what they were listed for. `stamp` is
/// the screen's: it moves when anything the rows read may have changed.
struct Listed {
    query: String,
    language: UiLanguage,
    place: Option<GuidePlace>,
    video: Option<VideoProjectId>,
    stamp: u64,
    field: Rc<HelpField>,
}

/// A paid step waiting for the user's answer to the budget question.
struct OverBudget {
    what: Paid,
    estimate: SpendEstimate,
    /// The help model the estimate was made for: with another one chosen
    /// since, the question is asked again.
    model: HelpModel,
}

/// What the budget question was asked about.
#[derive(Clone)]
enum Paid {
    Ask {
        typed: String,
        conversation: Option<HelpConversationId>,
    },
    Retry(JobId),
}

/// What *Delete* or *Clear my questions* asks to confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Delete(HelpConversationId),
    Clear,
}

/// A row of the contents: one of *Your questions*, the row that lists
/// them all, or a page.
enum Entry {
    Question(HelpListEntry),
    AllQuestions(usize),
    Page { id: String, title: String },
}

/// A section to bring to the top of the page, the page's top, or its end.
struct Reveal {
    /// The end of the page: a follow-up just asked.
    end: bool,
    section: Option<String>,
    frames: u8,
    /// Frames the target has held still.
    steady: u8,
    /// Where the reveal left the page last frame; any other offset means
    /// the user scrolled, and the reveal gives way.
    left_at: Option<Point<Pixels>>,
}

pub struct GuideScreen {
    bardo: Entity<Bardo>,
    /// The open page's id.
    page: String,
    search: Entity<InputState>,
    /// What the search box holds, as last read.
    query: String,
    /// The row under the field the keyboard is on; at rest it is never
    /// *Ask Bardo*.
    highlight: FieldHighlight,
    /// The conversation shown in the content, over the open page.
    showing: Option<HelpConversationId>,
    /// The follow-up field under an answer, and what it holds.
    follow_up: Entity<InputState>,
    follow_text: String,
    /// The follow-up's price, for the text, conversation and stamp it
    /// was made for.
    follow_row: RefCell<Option<(String, HelpConversationId, u64, AskRow)>>,
    /// Whether *Your questions* lists them all.
    all_questions: bool,
    over_budget: Option<OverBudget>,
    confirm: Option<Confirm>,
    /// The answer last copied.
    copied: Option<HelpQuestionId>,
    /// Why the last action did nothing.
    problem: Option<Text>,
    /// Moves when what the rows, the list or the answer read may have
    /// changed, so each is read again.
    stamp: u64,
    /// The jobs as last seen, and what they said of the question asked.
    revision: u64,
    asking: (AskState, Option<HelpPending>),
    /// The video open when the Guide was opened.
    video: Option<VideoProjectId>,
    /// *Your questions*, for the stamp they were read at.
    questions: RefCell<Option<(u64, Rc<Vec<HelpListEntry>>)>>,
    /// The conversation shown, for the stamp it was read at.
    answer: RefCell<Option<ReadAnswer>>,
    /// Takes ↑/↓ and Enter over the contents.
    keys: FocusHandle,
    list_scroll: ScrollHandle,
    /// The scroll that holds the page.
    scroll: ScrollHandle,
    /// Where each section of the open page was drawn, by id.
    sections: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    reveal: Option<Reveal>,
    /// The language the search box's placeholder is in.
    language: Option<UiLanguage>,
    /// The rows last listed under the field.
    listed: RefCell<Option<Listed>>,
    /// A saved question or conversation could not be read: the next
    /// render says so.
    load_failed: Cell<bool>,
    /// The place the Guide was opened from while it is open: the
    /// ranking lifts that place's page.
    asked_from: Option<GuidePlace>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<GuideScreenEvent> for GuideScreen {}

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
                        // Whatever is typed puts the keyboard back to rest,
                        // off the *Ask Bardo* row.
                        this.highlight = FieldHighlight::Resting;
                        // The budget was asked about another text.
                        this.drop_budget_question(|what| {
                            matches!(
                                what,
                                Paid::Ask {
                                    conversation: None,
                                    ..
                                }
                            )
                        });
                        this.list_scroll.scroll_to_item(0);
                        cx.notify();
                    }
                    // Ctrl+Enter asks; Enter alone takes the row the
                    // keyboard is on, which at rest is never *Ask Bardo*.
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.ctrl_enter(window, cx),
                    InputEvent::PressEnter { shift: false, .. } => this.pick(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &follow_up,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.follow_text = input.read(cx).value().to_string();
                        this.drop_budget_question(|what| {
                            matches!(
                                what,
                                Paid::Ask {
                                    conversation: Some(_),
                                    ..
                                }
                            )
                        });
                        cx.notify();
                    }
                    // A follow-up is paid: Ctrl+Enter or its button.
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.ask_follow_up(window, cx),
                    _ => {}
                },
            ),
            // A key saved, another model, another language: what the rows
            // say is read again.
            cx.observe(&bardo, |this, _, cx| {
                this.stamp = this.stamp.wrapping_add(1);
                cx.notify();
            }),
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
            search,
            query: String::new(),
            highlight: FieldHighlight::Resting,
            showing: None,
            follow_up,
            follow_text: String::new(),
            follow_row: RefCell::default(),
            all_questions: false,
            over_budget: None,
            confirm: None,
            copied: None,
            problem: None,
            stamp: 0,
            revision,
            asking: (AskState::Ready, None),
            video: None,
            questions: RefCell::default(),
            answer: RefCell::default(),
            keys: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            scroll: ScrollHandle::new(),
            sections: Rc::default(),
            reveal: None,
            language: None,
            listed: RefCell::default(),
            load_failed: Cell::new(false),
            asked_from: None,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// A question being answered shows its answer when its job ends. The
    /// jobs change all the time (a render's progress): what was read is
    /// read again only when the question the Guide shows moved on.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let asking = (bardo.help_ask_state(), bardo.help_pending());
        if asking != self.asking {
            self.asking = asking;
            self.stamp = self.stamp.wrapping_add(1);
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
        if self.page != page {
            self.sections.borrow_mut().clear();
        }
        self.page = page.to_owned();
        // A page takes the content from an answer.
        self.showing = None;
        self.confirm = None;
        self.problem = None;
        self.drop_budget_question(|what| {
            !matches!(
                what,
                Paid::Ask {
                    conversation: None,
                    ..
                }
            )
        });
        self.reveal = Some(Reveal {
            end: false,
            section: section.map(str::to_owned),
            frames: REVEAL_FRAMES,
            steady: 0,
            left_at: None,
        });
        cx.notify();
    }

    /// The page again, in place of an answer.
    #[cfg(feature = "showcase")]
    pub(crate) fn leave_answer(&mut self, cx: &mut Context<Self>) {
        self.showing = None;
        self.confirm = None;
        cx.notify();
    }

    /// Remembers where the Guide was opened from: the screen, project
    /// stage, Settings tab or global library tab the user was on, and the
    /// video open there. A question asked says both.
    pub fn set_asked_from(
        &mut self,
        place: Option<GuidePlace>,
        video: Option<VideoProjectId>,
        cx: &mut Context<Self>,
    ) {
        self.asked_from = place;
        self.video = video;
        // The keyboard comes back at rest, never on the *Ask Bardo* row.
        self.highlight = FieldHighlight::Resting;
        // The app may have changed while the Guide was away.
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    /// The project changed under the Guide: the video that was open
    /// belongs to the other one.
    pub fn forget_video(&mut self, cx: &mut Context<Self>) {
        self.video = None;
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    /// Drops the budget question when `gone` says what it asked about is
    /// no longer what the screen shows.
    fn drop_budget_question(&mut self, gone: impl Fn(&Paid) -> bool) {
        if self.over_budget.as_ref().is_some_and(|over| gone(&over.what)) {
            self.over_budget = None;
        }
    }

    /// Shows a saved conversation in the content, at its top.
    pub fn show_answer(
        &mut self,
        conversation: HelpConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_answer_at(conversation, None, window, cx);
    }

    /// Shows a saved conversation in the content, at `question`'s answer
    /// or at its top.
    pub fn show_answer_at(
        &mut self,
        conversation: HelpConversationId,
        question: Option<HelpQuestionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.showing != Some(conversation) {
            self.follow_up
                .update(cx, |field, cx| field.set_value("", window, cx));
            self.follow_text.clear();
            self.copied = None;
            self.sections.borrow_mut().clear();
            // Whatever the budget was asked about belongs to another page.
            self.drop_budget_question(|what| {
                !matches!(
                    what,
                    Paid::Ask {
                        conversation: None,
                        ..
                    }
                )
            });
        }
        self.showing = Some(conversation);
        self.confirm = None;
        self.problem = None;
        self.reveal = Some(Reveal {
            end: false,
            section: question.map(answer::turn_key),
            frames: REVEAL_FRAMES,
            steady: 0,
            left_at: None,
        });
        cx.notify();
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
        self.highlight = FieldHighlight::Resting;
        self.focus_search(window, cx);
    }

    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }

    /// What the field lists for what is typed: a saved answer, the *Ask
    /// Bardo* row, the matching sections. Built on the computer, once per
    /// text, language, place and stamp; typing sends nothing.
    fn field(&self, cx: &App) -> Rc<HelpField> {
        if self.query.trim().is_empty() {
            return Rc::default();
        }
        let bardo = self.bardo.read(cx);
        let language = bardo.ui_language();
        let mut listed = self.listed.borrow_mut();
        if let Some(listed) = &*listed
            && listed.query == self.query
            && listed.language == language
            && listed.place == self.asked_from
            && listed.video == self.video
            && listed.stamp == self.stamp
        {
            return listed.field.clone();
        }
        let field = Rc::new(bardo.help_field(&self.query, self.asked_from, self.video));
        *listed = Some(Listed {
            query: self.query.clone(),
            language,
            place: self.asked_from,
            video: self.video,
            stamp: self.stamp,
            field: field.clone(),
        });
        field
    }

    /// *Your questions*, newest first.
    fn questions(&self, cx: &App) -> Rc<Vec<HelpListEntry>> {
        let mut kept = self.questions.borrow_mut();
        if let Some((stamp, list)) = &*kept
            && *stamp == self.stamp
        {
            return list.clone();
        }
        let list = Rc::new(self.bardo.read(cx).help_list().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the saved help questions");
            self.load_failed.set(true);
            Vec::new()
        }));
        *kept = Some((self.stamp, list.clone()));
        list
    }

    /// The conversation shown; `None` once it holds nothing.
    fn answer_page(&self, cx: &App) -> Option<Rc<HelpPage>> {
        let conversation = self.showing?;
        let mut kept = self.answer.borrow_mut();
        if let Some((of, stamp, page)) = &*kept
            && *of == conversation
            && *stamp == self.stamp
        {
            return page.clone();
        }
        let page = match self.bardo.read(cx).help_page(conversation) {
            Ok(page) => page.map(Rc::new),
            Err(error) => {
                tracing::warn!(%error, "could not read a help conversation");
                self.load_failed.set(true);
                None
            }
        };
        *kept = Some((conversation, self.stamp, page.clone()));
        page
    }

    /// The contents' rows: *Your questions*, then the pages by group. The
    /// name is the group each row starts.
    fn entries(&self, cx: &App) -> Vec<(Option<SharedString>, Entry)> {
        let bardo = self.bardo.read(cx);
        let questions = self.questions(cx);
        let shown = if self.all_questions {
            questions.len()
        } else {
            questions.len().min(RECENT_QUESTIONS)
        };
        let mut entries: Vec<(Option<SharedString>, Entry)> = questions
            .iter()
            .take(shown)
            .enumerate()
            .map(|(ix, entry)| {
                (
                    (ix == 0).then(|| tr(bardo, Text::HelpYourQuestions)),
                    Entry::Question(entry.clone()),
                )
            })
            .collect();
        if shown < questions.len() {
            entries.push((None, Entry::AllQuestions(questions.len())));
        }
        for (group, pages) in bardo.guide().contents() {
            for (ix, page) in pages.into_iter().enumerate() {
                entries.push((
                    (ix == 0).then(|| tr(bardo, Text::GuideGroupName(group))),
                    Entry::Page {
                        id: page.id.clone(),
                        title: page.title.clone(),
                    },
                ));
            }
        }
        entries
    }

    /// Opens what a row of the contents holds.
    fn open_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        match entry {
            Entry::Question(question) => self.show_answer(question.conversation, window, cx),
            Entry::AllQuestions(_) => {
                self.all_questions = true;
                cx.notify();
            }
            Entry::Page { id, .. } => self.open(id, None, cx),
        }
    }

    /// ↑/↓: through the rows under the field while something is typed,
    /// else to the previous or next of the contents (a question, a page).
    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if !self.query.trim().is_empty() {
            let field = self.field(cx);
            self.highlight = field.step(self.highlight, step);
            if let Some(row) = field.row(self.highlight) {
                // The sections sit under a heading row of their own.
                let heading = usize::from(matches!(field.rows[row], FieldRow::Hit(_)));
                self.list_scroll.scroll_to_item(row + heading);
            }
            cx.notify();
            return;
        }
        let entries = self.entries(cx);
        let at = entries
            .iter()
            .position(|(_, entry)| match entry {
                Entry::Question(question) => self.showing == Some(question.conversation),
                Entry::AllQuestions(_) => false,
                Entry::Page { id, .. } => self.showing.is_none() && *id == self.page,
            })
            .unwrap_or(0);
        let to = match step {
            Step::Previous => at.saturating_sub(1),
            Step::Next => (at + 1).min(entries.len().saturating_sub(1)),
        };
        if to == at {
            return;
        }
        // Onto the row that lists them all: they list, and the keyboard
        // is on the next question, which took the row's place.
        let entries = if matches!(entries[to].1, Entry::AllQuestions(_)) {
            self.all_questions = true;
            self.entries(cx)
        } else {
            entries
        };
        let Some((_, entry)) = entries.get(to) else {
            return;
        };
        self.open_entry(entry, window, cx);
        let headings = entries[..=to]
            .iter()
            .filter(|(group, _)| group.is_some())
            .count();
        self.list_scroll.scroll_to_item(to + headings);
    }

    /// Enter: the row the keyboard is on. At rest that is the saved
    /// answer or the first section, never *Ask Bardo*.
    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pick) = self.field(cx).enter(self.highlight) {
            self.act(pick, window, cx);
        }
    }

    /// Ctrl+Enter: asks what is typed, wherever the keyboard is.
    fn ctrl_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pick) = self.field(cx).ctrl_enter() {
            self.act(pick, window, cx);
        }
    }

    /// A click on the row `key` under the field: the row as it is now,
    /// if the rows changed since it was drawn. A click never leaves the
    /// keyboard on the *Ask Bardo* row, where Enter alone would ask.
    fn click_row(&mut self, key: RowKey, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.field(cx);
        let Some(at) = field.keys().iter().position(|row| *row == key) else {
            return;
        };
        if key != RowKey::Ask {
            self.highlight = FieldHighlight::On(key);
        }
        match field.pick(at) {
            Some(pick) => self.act(pick, window, cx),
            None => cx.notify(),
        }
    }

    fn act(&mut self, pick: FieldPick, window: &mut Window, cx: &mut Context<Self>) {
        match pick {
            FieldPick::Open { page, section } => self.open(&page, section.as_deref(), cx),
            FieldPick::Saved(conversation) => self.show_answer(conversation, window, cx),
            FieldPick::Ask => {
                let typed = self.query.clone();
                self.ask(typed, None, BudgetConsent::Ask, window, cx);
            }
            FieldPick::AddKey => {
                cx.emit(GuideScreenEvent::Go(GuidePlace::Settings(
                    SettingsTab::Keys,
                )));
            }
        }
    }

    /// Sends `typed`, as a new question or as a follow-up in
    /// `conversation`: the only step here that reaches the network, taken
    /// by a click, Ctrl+Enter, or Enter with the keyboard put on the row.
    fn ask(
        &mut self,
        typed: String,
        conversation: Option<HelpConversationId>,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (place, video) = (self.asked_from, self.video);
        let asked = self.bardo.update(cx, |bardo, cx| {
            let asked = bardo.ask_help_typed(&typed, place, video, conversation, consent);
            cx.notify();
            asked
        });
        self.over_budget = None;
        self.problem = None;
        self.confirm = None;
        match asked {
            Ok(asked) => match conversation {
                // The field keeps the question: what the guide has on it
                // stays listed beside the answer, and if the answer fails.
                None => {
                    self.highlight = FieldHighlight::Resting;
                    self.show_answer(asked.conversation, window, cx);
                }
                Some(_) => {
                    self.follow_up
                        .update(cx, |field, cx| field.set_value("", window, cx));
                    self.follow_text.clear();
                    self.showing = Some(asked.conversation);
                    self.reveal = Some(Reveal {
                        end: true,
                        section: None,
                        frames: REVEAL_FRAMES,
                        steady: 0,
                        left_at: None,
                    });
                }
            },
            Err(HelpAskError::OverBudget(estimate)) => {
                self.over_budget = Some(OverBudget {
                    what: Paid::Ask {
                        typed,
                        conversation,
                    },
                    estimate,
                    model: self.bardo.read(cx).help_model(),
                });
            }
            Err(HelpAskError::Repository(error)) => {
                tracing::warn!(%error, "could not send a help question");
                self.problem = Some(Text::HelpNotSent);
            }
            // The row says why: no key, a question being answered, a
            // conversation that is full, nothing typed.
            Err(_) => {}
        }
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    fn ask_follow_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conversation) = self.showing else {
            return;
        };
        if self.follow_text.trim().is_empty() {
            return;
        }
        let typed = self.follow_text.clone();
        self.ask(typed, Some(conversation), BudgetConsent::Ask, window, cx);
    }

    /// The budget question's *Generate anyway*.
    fn confirm_paid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(over) = self.over_budget.take() else {
            return;
        };
        // The yes was to the estimate shown: with another model chosen
        // since, the budget is asked about again.
        let consent = if over.model == self.bardo.read(cx).help_model() {
            BudgetConsent::Confirmed
        } else {
            BudgetConsent::Ask
        };
        match over.what {
            Paid::Ask {
                typed,
                conversation,
            } => self.ask(typed, conversation, consent, window, cx),
            Paid::Retry(job) => self.try_again(job, consent, cx),
        }
    }

    /// *Stop*: gives the question up; an answer that arrived whole is
    /// saved all the same.
    fn stop(&mut self, job: JobId, cx: &mut Context<Self>) {
        let stopped = self.bardo.update(cx, |bardo, cx| {
            let stopped = bardo.cancel_job(job);
            cx.notify();
            stopped
        });
        // A question answered in the meantime has nothing left to stop.
        let waits = self.bardo.read(cx).help_pending().is_some_and(|pending| {
            pending.job == job && pending.state == HelpPendingState::Waiting
        });
        self.problem = stopped
            .err()
            .filter(|_| waits)
            .map(|error| error.message());
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    /// *Try again*: goes on from the replies the job keeps.
    fn try_again(&mut self, job: JobId, consent: BudgetConsent, cx: &mut Context<Self>) {
        let retried = self.bardo.update(cx, |bardo, cx| {
            let retried = bardo.retry_job_with(job, consent);
            cx.notify();
            retried
        });
        self.over_budget = None;
        self.problem = match retried {
            Ok(()) => None,
            Err(JobActionError::OverBudget(estimate)) => {
                self.over_budget = Some(OverBudget {
                    what: Paid::Retry(job),
                    estimate: *estimate,
                    model: self.bardo.read(cx).help_model(),
                });
                None
            }
            Err(error) => Some(error.message()),
        };
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    /// *Delete* and *Clear my questions*, once confirmed. The page goes,
    /// and the keyboard to the field.
    fn remove(&mut self, what: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let removed = self.bardo.update(cx, |bardo, cx| {
            let removed = match what {
                Confirm::Delete(conversation) => bardo.delete_help_conversation(conversation),
                Confirm::Clear => bardo.clear_help_questions(),
            };
            cx.notify();
            removed
        });
        self.confirm = None;
        match removed {
            Ok(()) => {
                self.problem = None;
                self.showing = None;
                self.copied = None;
                self.over_budget = None;
                self.focus_search(window, cx);
            }
            Err(HelpRemoveError::Answering) => {
                self.problem = Some(Text::HelpNotRemovedAnswering);
            }
            Err(HelpRemoveError::Repository(error)) => {
                tracing::warn!(%error, "could not remove saved help questions");
                self.problem = Some(Text::HelpNotRemoved);
            }
        }
        self.stamp = self.stamp.wrapping_add(1);
        cx.notify();
    }

    /// *Delete* and *Clear my questions* ask first, at the page's end,
    /// where the question and its two answers show whole.
    fn ask_before(&mut self, confirm: Confirm, cx: &mut Context<Self>) {
        self.confirm = Some(confirm);
        self.reveal = Some(Reveal {
            end: true,
            section: None,
            frames: REVEAL_FRAMES,
            steady: 0,
            left_at: None,
        });
        cx.notify();
    }

    /// *Ask again*: puts `question` back in the field, with the keyboard
    /// in it and at rest. The rows show the *Ask Bardo* row with its
    /// price; asking is still the user's next step, with Ctrl+Enter or a
    /// click, and Enter alone opens the saved answer.
    fn ask_again(&mut self, question: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Setting the field's value tells nobody: the text is kept here.
        self.search
            .update(cx, |search, cx| search.set_value(question, window, cx));
        self.query = question.to_owned();
        self.highlight = FieldHighlight::Resting;
        self.over_budget = None;
        self.list_scroll.scroll_to_item(0);
        self.focus_search(window, cx);
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.query.clear();
        self.highlight = FieldHighlight::Resting;
        self.drop_budget_question(|what| {
            matches!(
                what,
                Paid::Ask {
                    conversation: None,
                    ..
                }
            )
        });
        cx.notify();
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
        let target = match &reveal.section {
            None if reveal.end => Some(point(current.x, -self.scroll.max_offset().y)),
            None => Some(point(current.x, px(0.))),
            Some(section) => self.sections.borrow().get(section).map(|bounds| {
                let viewport = self.scroll.bounds();
                let max = self.scroll.max_offset();
                let y = current.y - (bounds.top() - viewport.top()) + px(8.);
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
        reveal.left_at = Some(target.unwrap_or(current));
        reveal.frames = reveal.frames.saturating_sub(1);
        if reveal.frames == 0 || reveal.steady >= REVEAL_STEADY {
            self.reveal = None;
        }
        cx.notify();
    }

    /// The contents (*Your questions*, then the pages by group), or the
    /// rows for what is typed: a saved answer, *Ask Bardo*, the sections.
    fn collection(&self, page: &GuidePage, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "guide-contents");
        let search = div()
            .w_full()
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.step(Step::Previous, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.step(Step::Next, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if !this.query.is_empty() {
                    this.clear_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                Input::new(&self.search)
                    .small()
                    .cleanable(true)
                    .prefix(gpui_kit::component::Icon::new(IconName::Search).small()),
            );
        collection.controls = vec![search.into_any_element()];

        let this = cx.entity().downgrade();
        let on_step = {
            let this = this.clone();
            Rc::new(move |step: Step, window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| this.step(step, window, cx));
            })
        };
        let on_enter = {
            let this = this.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| this.pick(window, cx));
            })
        };
        let bardo = self.bardo.read(cx);
        collection.keys = Some(CollectionKeys {
            focus: self.keys.clone(),
            on_step,
            on_enter: Some(on_enter),
            hint: Some(guide::keys_hint(
                bardo,
                Text::GuideSearchKeys,
                guide::refs::ASK_BARDO,
            )),
            scroll: self.list_scroll.clone(),
        });

        if self.query.trim().is_empty() {
            for (ix, (group, entry)) in self.entries(cx).into_iter().enumerate() {
                let (title, text, status, selected) =
                    match &entry {
                        Entry::Question(question) => (
                            SharedString::from(answer::one_line(&question.question)),
                            (question.questions > 1).then(|| {
                                SharedString::from(bardo.text_with(
                                    Text::HelpQuestionCount,
                                    &[("count", &question.questions.to_string())],
                                ))
                            }),
                            if question.waiting {
                                Some(
                                    kit::status(
                                        kit::Tone::Info,
                                        tr(bardo, Text::HelpWaitingMark),
                                        cx,
                                    )
                                    .into_any_element(),
                                )
                            } else {
                                question.failed.then(|| {
                                    kit::status(
                                        kit::Tone::Danger,
                                        tr(bardo, Text::HelpFailedMark),
                                        cx,
                                    )
                                    .into_any_element()
                                })
                            },
                            self.showing == Some(question.conversation),
                        ),
                        Entry::AllQuestions(count) => (
                            SharedString::from(bardo.text_with(
                                Text::HelpAllQuestions,
                                &[("count", &count.to_string())],
                            )),
                            None,
                            None,
                            false,
                        ),
                        Entry::Page { id, title } => (
                            SharedString::from(title.clone()),
                            None,
                            None,
                            self.showing.is_none() && *id == page.id,
                        ),
                    };
                let id = match &entry {
                    Entry::Question(_) | Entry::AllQuestions(_) => {
                        ElementId::NamedInteger("guide-question".into(), ix as u64)
                    }
                    Entry::Page { id, .. } => ElementId::Name(format!("guide-page-{id}").into()),
                };
                let mut tile = Tile::new(
                    id,
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.open_entry(&entry, window, cx);
                    })),
                );
                tile.group = group;
                tile.title = Some(title);
                tile.text = text;
                tile.status = status;
                tile.selected = selected;
                collection.tiles.push(tile);
            }
            return collection;
        }

        let field = self.field(cx);
        let on = field.row(self.highlight);
        let mut hits = 0;
        let keys = field.keys();
        for (ix, row) in field.rows.iter().enumerate() {
            let key = keys[ix];
            let mut tile = Tile::new(
                ("guide-row", ix),
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.click_row(key, window, cx);
                })),
            );
            match row {
                FieldRow::Saved(saved) => {
                    tile.title = Some(SharedString::from(answer::one_line(&saved.question)));
                    tile.text = Some(tr(bardo, Text::HelpSavedRow));
                }
                FieldRow::Ask(ask) => {
                    tile.title = Some(tr(bardo, Text::HelpAskRow));
                    tile.text = Some(match ask.state {
                        AskState::Ready => SharedString::from(answer::price_line(bardo, *ask)),
                        AskState::MissingKey => tr(bardo, Text::HelpAskRowAddKey),
                        AskState::Busy => tr(bardo, Text::HelpWaitingMark),
                    });
                }
                FieldRow::Hit(hit) => {
                    let title = match &hit.section_title {
                        Some(section) => format!("{} › {section}", hit.page_title),
                        None => hit.page_title.clone(),
                    };
                    // The sections sit under the guide's name, apart from
                    // the rows that are Ask Bardo's.
                    tile.group = (hits == 0).then(|| tr(bardo, Text::GuideUserGuide));
                    hits += 1;
                    tile.title = Some(SharedString::from(title));
                    tile.text = Some(SharedString::from(hit.snippet.clone()));
                }
            }
            tile.selected = on == Some(ix);
            collection.tiles.push(tile);
        }
        // Why the row cannot send, in full: a row keeps to a line.
        let t = look(cx).tokens;
        let why = field.ask().and_then(|ask| match ask.state {
            AskState::Ready => None,
            AskState::MissingKey => Some(Text::HelpAskRowMissingKey),
            AskState::Busy => Some(Text::HelpAskRowBusy),
        });
        if let Some(why) = why {
            collection.controls.push(
                kit::notice(kit::Tone::Info, tr(bardo, why), cx)
                    .w_full()
                    .text_xs()
                    .into_any_element(),
            );
        }
        if hits == 0 {
            collection.controls.push(
                div()
                    .w_full()
                    .text_xs()
                    .text_color(t.text2)
                    .child(SharedString::from(bardo.text_with(
                        Text::GuideSearchEmpty,
                        &[("query", self.query.trim())],
                    )))
                    .into_any_element(),
            );
        }
        collection
    }

    /// One block of Markdown, following its links here.
    fn markdown(&self, id: String, markdown: &str, cx: &mut Context<Self>) -> TextView {
        let this = cx.entity().downgrade();
        TextView::markdown(ElementId::Name(id.into()), markdown.to_owned())
            .selectable(true)
            .style(TextViewStyle::default().paragraph_gap(rems(0.75)))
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
            let id = section.id.clone();
            // Records where the section was drawn, for links to it.
            let probe = canvas(
                move |bounds, _, _| {
                    sections.borrow_mut().insert(id.clone(), bounds);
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
                    .child(kit::section_heading(SharedString::from(
                        section.title.clone(),
                    )))
                    .child(self.markdown(format!("{key}-{}", section.id), &section.body, cx))
                    .child(probe)
                    .into_any_element(),
            );
        }
        v_flex()
            .gap_6()
            .text_sm()
            .children(blocks)
            .into_any_element()
    }

    /// "On this page": the sections, the page's tour and its place.
    fn aside(&self, page: &GuidePage, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let links = page.sections.iter().map(|section| {
            let (page_id, id) = (page.id.clone(), section.id.clone());
            div()
                .id(ElementId::Name(format!("guide-toc-{id}").into()))
                .px_2()
                .py_1()
                .rounded(t.radius)
                .text_sm()
                .text_color(t.text2)
                .cursor_pointer()
                .hover(|row| row.bg(t.hover).text_color(t.text))
                .child(SharedString::from(section.title.clone()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open(&page_id, Some(&id), cx);
                }))
        });
        let show_me = page.tour.map(|tour| {
            Button::new("guide-show-me")
                .small()
                .primary()
                .icon(IconName::Eye)
                .label(tr(bardo, Text::GuideShowMe))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(GuideScreenEvent::Tour(tour));
                }))
        });
        let go_to = page.place.map(|place| {
            let label = bardo.text_with(Text::GuideGoTo, &[("place", &place_name(bardo, place))]);
            Button::new("guide-go-to")
                .small()
                .outline()
                .label(SharedString::from(label))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(GuideScreenEvent::Go(place));
                }))
        });
        v_flex()
            .gap_3()
            .child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(t.text2)
                            .child(tr(bardo, Text::GuideOnThisPage).to_uppercase()),
                    )
                    .children(links),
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
}

/// A conversation as read: whose, at which stamp, and what it held.
type ReadAnswer = (HelpConversationId, u64, Option<Rc<HelpPage>>);

/// A place's name as the navigation says it: "Settings › API keys".
fn place_name(bardo: &Bardo, place: GuidePlace) -> String {
    bardo.place_name(CatalogPlace::At(place))
}

impl Render for GuideScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = self.bardo.read(cx).ui_language();
        if self.language != Some(language) {
            self.language = Some(language);
            let placeholder = tr(self.bardo.read(cx), Text::GuideSearchPlaceholder);
            self.search.update(cx, |search, cx| {
                search.set_placeholder(placeholder, window, cx)
            });
            let placeholder = tr(self.bardo.read(cx), Text::HelpFollowUpPlaceholder);
            self.follow_up.update(cx, |field, cx| {
                field.set_placeholder(placeholder, window, cx)
            });
        }
        if self.reveal.is_some() {
            let this = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.apply_reveal(cx));
            });
        }
        // A conversation that holds nothing any more (deleted, or its
        // only question stopped) gives the content back to the page.
        let answer = self.answer_page(cx);
        if answer.is_none() && self.showing.is_some() {
            self.showing = None;
            self.confirm = None;
        }
        self.questions(cx);
        if self.load_failed.take() {
            self.problem = Some(Text::HelpNotLoaded);
        }
        let guide = self.bardo.read(cx).guide();
        let page = guide
            .page(&self.page)
            .unwrap_or_else(|| guide.first())
            .clone();
        let bardo = self.bardo.read(cx);
        let guide_name = tr(bardo, Text::DestinationName(Destination::Guide));
        let mut parts = match &answer {
            Some(answer) => {
                let mut header = Header::new(SharedString::from(answer::title(answer)));
                header.trail = vec![
                    guide_name.into_any_element(),
                    tr(bardo, Text::HelpYourQuestions).into_any_element(),
                ];
                ScreenParts::new(header)
            }
            None => {
                let mut header = Header::new(SharedString::from(page.title.clone()));
                header.trail = vec![
                    guide_name.into_any_element(),
                    tr(bardo, Text::GuideGroupName(page.group)).into_any_element(),
                ];
                ScreenParts::new(header)
            }
        };
        let problem = self.problem.map(|problem| {
            kit::notice(kit::Tone::Danger, tr(bardo, problem), cx).into_any_element()
        });
        let over_budget = self.over_budget.as_ref().map(|over| {
            let this = cx.entity().downgrade();
            let cancel = this.clone();
            spend::budget_question(
                "guide-ask-budget",
                bardo,
                &over.estimate,
                cx,
                move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.confirm_paid(window, cx));
                },
                move |_, _, cx| {
                    let _ = cancel.update(cx, |this, cx| {
                        this.over_budget = None;
                        cx.notify();
                    });
                },
            )
        });
        parts.notices = problem.into_iter().chain(over_budget).collect();
        parts.collection = Some(self.collection(&page, cx));
        match &answer {
            Some(answer) => parts.content = vec![self.answer_content(answer, cx)],
            None => {
                parts.content = vec![self.content(&page, cx)];
                parts.aside = vec![self.aside(&page, cx)];
            }
        }
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}
