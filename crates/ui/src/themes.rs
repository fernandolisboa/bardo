//! Themes screen: pick a channel and niche, have ideas proposed and ranked,
//! then edit, discard or approve each one; approving starts a video
//! project, and *Approve and run ahead…* opens its run form. Proposing and
//! ranking run as jobs in `bardo_app`; this view polls the job revision and
//! re-reads the ideas when it moves.

use crate::empties;
use crate::icons;
use crate::parts::Fact;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    Channel, ChannelId, JobKind, JobState, LearnedStyleId, Niche, PerformanceEvidence, Reason,
    Theme, ThemeFieldError, ThemeId, ThemeIdea, ThemeStatus, VideoFormat, VideoProject,
    VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, GuidePlace, NicheStanding, SUGGESTIONS_PER_RUN,
    SpendEstimate, Text, ThemeError, ThemesView, TourAnchor,
};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, MouseButton, ScrollHandle,
    SharedString, Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::kit::{self, Tone};
use crate::kit::{TextRoles as _, Tipped as _};
use crate::leaving::{self, Leaving, RecordForm};
use crate::overview::OpenVideo;
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Header, Inspector, ScreenParts,
};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};
use crate::{guide, layout};

/// How often the screen checks the job queue for changes.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// The narrowest an idea's title gets beside its tags; narrower, the tags go
/// under it.
const IDEA_TITLE_MIN_WIDTH: f32 = 200.;
/// The least a reason of a ranking takes, so that those of two rows stand
/// in the same columns.
const REASON_MIN_WIDTH: f32 = 100.;

/// *Approve and run ahead…* (#511) started this video: open it with its run
/// form.
pub struct OpenRunForm(pub VideoProjectId);

/// The niche was not researched for the format picked here (#859): open
/// Research on it.
pub struct OpenResearch {
    pub channel: ChannelId,
    pub format: VideoFormat,
}

/// The video the last approval started.
struct Started {
    video: VideoProjectId,
    title: String,
    /// *Open video* is the screen's leading button: until the user does
    /// something else here.
    leads: bool,
}

/// One option of a select.
#[derive(Clone)]
struct Choice<T> {
    value: T,
    title: SharedString,
}

impl<T: Clone + PartialEq> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &T {
        &self.value
    }
}

type ChoiceSelect<T> = Entity<SelectState<SearchableVec<Choice<T>>>>;

/// *Write my own idea*, while open (#341).
struct OwnIdea {
    title: Entity<InputState>,
    angle: Entity<InputState>,
    /// The first line of its video, which it may have or not (#859).
    first_line: Entity<TextareaState>,
    /// Which channel the idea is for, when the project has more than one.
    channel: ChoiceSelect<ChannelId>,
    error: Option<Text>,
}

/// The texts of an idea as typed: title, angle and first line.
type Typed = [SharedString; 3];

/// Why an idea of `typed` cannot be saved.
fn wrong_with(typed: &Typed) -> Option<Text> {
    first_wrong(typed).map(Text::ThemeFieldError)
}

fn first_wrong([title, angle, first_line]: &Typed) -> Option<ThemeFieldError> {
    let errors = ThemeIdea::opening_with(title, angle, first_line).err()?;
    errors.first().copied()
}

/// A run the screen can start.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    /// *Suggest ideas*: propose and rank.
    Suggest,
    /// *Rank again*: rank the ideas waiting.
    Rank,
    /// *Suggest in the line of a style* (#391), from this learned style.
    InLine(LearnedStyleId),
}

/// The idea being edited, and what was wrong with the last save.
struct Editing {
    id: ThemeId,
    /// Its texts as the editor opened.
    was: Typed,
    errors: Vec<ThemeFieldError>,
}

pub struct ThemesScreen {
    bardo: Entity<Bardo>,
    /// How far the ideas and the inspector are scrolled, so a tour brings
    /// what it lights into view.
    list_scroll: ScrollHandle,
    panel_scroll: ScrollHandle,
    channels: Vec<Channel>,
    channel_select: ChoiceSelect<ChannelId>,
    niche_select: ChoiceSelect<String>,
    selected: Option<ChannelId>,
    /// The niche label shown; `None` until the view picks one.
    niche: Option<String>,
    /// The format to suggest for when it is not the channel's own.
    other_format: Option<VideoFormat>,
    view: Option<ThemesView>,
    editing: Option<Editing>,
    title: Entity<InputState>,
    angle: Entity<TextareaState>,
    first_line: Entity<TextareaState>,
    error: Option<Text>,
    started: Option<Started>,
    /// The line of [`Self::started`], where the keyboard waits for *Open
    /// video* to be drawn.
    started_keys: FocusHandle,
    /// Who appears in the video the last approval started (#337), shown
    /// under its notice.
    who_appears: Entity<crate::who_appears::WhoAppearsPanel>,
    /// Approved ideas whose video was deleted, which may start another
    /// (#336).
    without_video: std::collections::HashSet<ThemeId>,
    /// A run held back at a budget, and what it would cost.
    budget_ask: Option<(Run, SpendEstimate)>,
    /// *Suggest in the line of a style*'s style pick, while open.
    in_line: Option<ChoiceSelect<LearnedStyleId>>,
    /// *Write my own idea*, while open.
    own_idea: Option<OwnIdea>,
    /// The idea the user wrote last, while it waits for a ranking as it was
    /// added.
    own_saved: Option<ThemeId>,
    /// The question before another channel, niche or idea takes the place
    /// of what was typed (#1007).
    leaving: Leaving<Self>,
    /// The editor, or *Write my own idea*, comes into view in the next
    /// frame.
    reveal_edit: Rc<Cell<bool>>,
    reveal_own: Rc<Cell<bool>>,
    revision: u64,
    /// The idea looked for in *Search or go to…*, and the keyboard's place on
    /// its card (#1019).
    sought: Option<ThemeId>,
    sought_keys: FocusHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OpenRunForm> for ThemesScreen {}
impl EventEmitter<OpenResearch> for ThemesScreen {}
impl EventEmitter<OpenVideo> for ThemesScreen {}

/// Whether `idea` waits to be approved or discarded.
fn waits(idea: &Theme) -> bool {
    idea.status() == ThemeStatus::Suggested
}

impl ThemesScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let channel_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let niche_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let title = cx.new(|cx| InputState::new(window, cx));
        let angle = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let first_line = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 4));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &channel_select,
                window,
                |this, _, event: &SelectEvent<SearchableVec<Choice<ChannelId>>>, window, cx| {
                    let SelectEvent::Confirm(Some(id)) = event else {
                        return;
                    };
                    this.show_channel(*id, window, cx);
                },
            ),
            cx.subscribe_in(
                &niche_select,
                window,
                |this, _, event: &SelectEvent<SearchableVec<Choice<String>>>, window, cx| {
                    let SelectEvent::Confirm(Some(label)) = event else {
                        return;
                    };
                    if this.niche.as_ref() != Some(label) {
                        this.ask_niche(label.clone(), window, cx);
                    }
                },
            ),
        ];
        let revision = bardo.read(cx).jobs_revision();
        let who_appears = cx.new(|_| crate::who_appears::WhoAppearsPanel::new(bardo.clone()));
        let mut screen = Self {
            bardo,
            list_scroll: ScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
            channels: Vec::new(),
            channel_select,
            niche_select,
            selected: None,
            niche: None,
            other_format: None,
            view: None,
            editing: None,
            title,
            angle,
            first_line,
            error: None,
            started: None,
            started_keys: cx.focus_handle(),
            sought: None,
            sought_keys: cx.focus_handle(),
            who_appears,
            without_video: Default::default(),
            budget_ask: None,
            in_line: None,
            own_idea: None,
            own_saved: None,
            leaving: Leaving::new(cx),
            reveal_edit: Rc::default(),
            reveal_own: Rc::default(),
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.reload_channels(window, cx);
        screen
    }

    /// Re-reads the channels (they change on the channels screen) and the
    /// niches (they change on the research screen), keeping the selection
    /// when it still exists.
    pub fn reload_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.started = None;
        self.channels = self.bardo.read(cx).channels().unwrap_or_default();
        let choices = SearchableVec::new(
            self.channels
                .iter()
                .map(|channel| Choice {
                    value: channel.id,
                    title: SharedString::from(channel.details.name().to_owned()),
                })
                .collect::<Vec<_>>(),
        );
        let keep = self
            .selected
            .filter(|id| self.channels.iter().any(|c| c.id == *id));
        let target = keep.or_else(|| self.channels.first().map(|c| c.id));
        self.channel_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            if let Some(id) = target {
                select.set_selected_value(&id, window, cx);
            }
        });
        match target {
            Some(id) if keep.is_some() => {
                self.selected = Some(id);
                self.load(cx);
                self.sync_niches(window, cx);
            }
            Some(id) => self.select(id, window, cx),
            None => {
                self.selected = None;
                self.view = None;
            }
        }
        cx.notify();
    }

    /// Whether an idea on screen waits to be approved or discarded.
    #[cfg(test)]
    pub(crate) fn shows_waiting_for_tests(&self) -> bool {
        (self.view.iter().flat_map(|view| &view.themes)).any(waits)
    }

    #[cfg(test)]
    pub(crate) fn shown_channel(&self) -> Option<ChannelId> {
        self.selected
    }

    /// Shows the ideas of `channel`, picked here or over the list of videos
    /// (#901); asks first where that would drop what was typed.
    pub fn show_channel(
        &mut self,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected == Some(channel) {
            return;
        }
        let name = self.channel_name(channel);
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.open_record(channel, window, cx)
        };
        leaving::ask(self, name, go, window, cx);
        self.keep_picks(window, cx);
    }

    /// Came for the ideas that wait: turns to where one does when none
    /// does on screen. What was typed or opened here stays as it was.
    pub fn show_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unsaved(cx) || self.editing.is_some() || self.own_idea.is_some() {
            return;
        }
        let shown = self.selected.zip(self.niche.as_deref());
        let Ok(Some((channel, niche))) = self.bardo.read(cx).where_ideas_wait(shown) else {
            return;
        };
        if self.selected != Some(channel) {
            self.open_record(channel, window, cx);
        }
        if self.niche.as_deref() != Some(niche.as_str()) {
            self.pick_niche(niche, cx);
            self.sync_niches(window, cx);
        }
    }

    fn channel_name(&self, channel: ChannelId) -> Option<SharedString> {
        (self.channels.iter())
            .find(|it| it.id == channel)
            .map(|it| SharedString::from(it.details.name().to_owned()))
    }

    /// While the question is up, the two lists name what is still on
    /// screen.
    fn keep_picks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.leaving.asks() {
            return;
        }
        if let Some(id) = self.selected {
            self.channel_select
                .update(cx, |select, cx| select.set_selected_value(&id, window, cx));
        }
        self.sync_niches(window, cx);
    }

    /// Shows the niche `label`, picked in the list; asks first where that
    /// would drop an idea being edited.
    fn ask_niche(&mut self, label: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.edited(cx) {
            self.pick_niche(label, cx);
            return;
        }
        let name = SharedString::from(label.clone());
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.pick_niche(label.clone(), cx);
            this.sync_niches(window, cx);
        };
        leaving::ask(self, Some(name), go, window, cx);
        self.keep_picks(window, cx);
    }

    /// Shows `channel`, `niche` and `format`, picked on Research (#857). What is
    /// typed or open here stays when they are already on screen; else the
    /// user is asked first.
    pub fn show_niche(
        &mut self,
        channel: ChannelId,
        niche: &Niche,
        format: VideoFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let another = self.selected != Some(channel);
        let drops = another || (self.niche.as_deref() != Some(niche.label()) && self.edited(cx));
        let label = niche.label().to_owned();
        let name = if another {
            self.channel_name(channel)
        } else {
            Some(SharedString::from(label.clone()))
        };
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this.selected != Some(channel) {
                this.open_record(channel, window, cx);
            }
            if this.niche.as_deref() != Some(label.as_str()) {
                this.pick_niche(label.clone(), cx);
                this.sync_niches(window, cx);
            }
            if this.view.as_ref().map(|view| view.format) != Some(format) {
                this.pick_format(format, cx);
            }
            // Asked for from *Suggest ideas*, which is in the inspector.
            layout::show_in_inspector(Destination::Themes, cx);
        };
        if drops {
            leaving::ask(self, name, go, window, cx);
        } else {
            go(self, window, cx);
        }
    }

    /// Shows the idea `id` among those of its niche, with the keyboard on its
    /// card: the next Tab goes to its first control. Asks first where going
    /// there would drop what was typed. One that is gone, or decided meanwhile, leaves the
    /// screen as it is.
    pub fn show_idea(&mut self, id: ThemeId, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(idea) = self.bardo.read(cx).theme(id) else {
            return;
        };
        if idea.status() != ThemeStatus::Suggested {
            return;
        }
        let another = self.selected != Some(idea.channel);
        let elsewhere = (self.view.as_ref())
            .and_then(|view| view.niche.as_ref())
            .is_none_or(|niche| niche.key() != idea.niche.key());
        let drops = another || (elsewhere && self.edited(cx));
        let title = SharedString::from(idea.idea().title().to_owned());
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this.selected != Some(idea.channel) {
                this.open_record(idea.channel, window, cx);
            }
            let niche = this.view.as_ref().and_then(|view| view.niche.as_ref());
            if niche.is_none_or(|niche| niche.key() != idea.niche.key()) {
                // By the name the list of niches gives it.
                let listed = (this.view.iter())
                    .flat_map(|view| &view.niches)
                    .find(|niche| niche.key() == idea.niche.key());
                let label = listed.unwrap_or(&idea.niche).label().to_owned();
                this.pick_niche(label, cx);
                this.sync_niches(window, cx);
            }
            this.leave_started();
            // It would lie over the idea in a narrow window.
            layout::put_inspector_away(Destination::Themes, cx);
            this.sought = Some(id);
            kit::lead_to(kit::LeadTo::Field(this.sought_keys.clone()), window, cx);
            cx.notify();
        };
        if drops {
            leaving::ask(self, Some(title), go, window, cx);
            self.keep_picks(window, cx);
        } else {
            go(self, window, cx);
        }
    }

    /// The format ideas are asked for from now on. The channel's own is
    /// kept as no pick, so it follows the channel.
    fn pick_format(&mut self, format: VideoFormat, cx: &mut Context<Self>) {
        self.leave_started();
        let own = self.view.as_ref().map(|view| view.channel_format);
        self.other_format = Some(format).filter(|format| Some(*format) != own);
        self.budget_ask = None;
        self.error = None;
        self.load(cx);
        cx.notify();
    }

    /// Picks `channel` in the list, as a click on it does.
    #[cfg(test)]
    pub(crate) fn pick_channel_for_tests(
        &self,
        channel: ChannelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.channel_select.update(cx, |select, cx| {
            select.set_selected_value(&channel, window, cx);
            cx.emit(SelectEvent::Confirm(Some(channel)));
        });
    }

    /// Picks `niche` in the list, as a click on it does.
    #[cfg(test)]
    pub(crate) fn pick_niche_for_tests(
        &self,
        niche: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let niche = niche.to_owned();
        self.niche_select.update(cx, |select, cx| {
            select.set_selected_value(&niche, window, cx);
            cx.emit(SelectEvent::Confirm(Some(niche)));
        });
    }

    #[cfg(test)]
    pub(crate) fn niches_for_tests(&self) -> Vec<String> {
        let view = self.view.as_ref();
        let niches = view.into_iter().flat_map(|view| &view.niches);
        niches.map(|niche| niche.label().to_owned()).collect()
    }

    /// Whether an idea on screen is called `title`.
    #[cfg(test)]
    pub(crate) fn has_for_tests(&self, title: &str) -> bool {
        let view = self.view.as_ref();
        let mut ideas = view.into_iter().flat_map(|view| &view.themes);
        ideas.any(|idea| idea.idea().title() == title)
    }

    #[cfg(test)]
    pub(crate) fn title_for_tests(&self) -> Entity<InputState> {
        self.title.clone()
    }

    /// Opens *Write my own idea* with a title and an angle.
    #[cfg(test)]
    pub(crate) fn write_own_for_tests(
        &mut self,
        [title, angle]: [&str; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_own_idea(window, cx);
        let form = self.own_idea.as_ref().expect("the form");
        for (input, text) in [(&form.title, title), (&form.angle, angle)] {
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        }
    }

    #[cfg(test)]
    pub(crate) fn own_title_for_tests(&self) -> Entity<InputState> {
        self.own_idea.as_ref().expect("the form").title.clone()
    }

    /// The titles typed in the editor and under *Write my own idea*, of
    /// those that are open.
    #[cfg(test)]
    pub(crate) fn titles_for_tests(&self, cx: &App) -> (Option<String>, Option<String>) {
        let edit = (self.editing.as_ref()).map(|_| self.title.read(cx).value().to_string());
        let own = (self.own_idea.as_ref()).map(|form| form.title.read(cx).value().to_string());
        (edit, own)
    }

    /// The channel and niche picked in the two lists.
    #[cfg(test)]
    pub fn shown(&self, cx: &App) -> (Option<ChannelId>, Option<String>) {
        (
            self.channel_select.read(cx).selected_value().copied(),
            self.niche_select.read(cx).selected_value().cloned(),
        )
    }

    /// The format ideas are asked for.
    #[cfg(test)]
    pub fn format(&self) -> Option<VideoFormat> {
        self.view.as_ref().map(|view| view.format)
    }

    fn pick_niche(&mut self, label: String, cx: &mut Context<Self>) {
        self.leave_started();
        self.own_saved = None;
        self.niche = Some(label);
        self.editing = None;
        self.budget_ask = None;
        self.error = None;
        self.load(cx);
        cx.notify();
    }

    fn select(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        self.budget_ask = None;
        self.in_line = None;
        self.own_idea = None;
        self.own_saved = None;
        self.selected = Some(id);
        self.niche = None;
        self.other_format = None;
        self.editing = None;
        self.error = None;
        self.started = None;
        self.load(cx);
        self.sync_niches(window, cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        match self
            .bardo
            .read(cx)
            .themes(id, self.niche.as_deref(), self.other_format)
        {
            Ok(view) => {
                self.niche = view.niche.as_ref().map(|niche| niche.label().to_owned());
                // The edited idea may have been approved meanwhile, or
                // discarded by another screen.
                if let Some(editing) = &self.editing
                    && !view.themes.iter().any(|theme| {
                        theme.id == editing.id && theme.status() == ThemeStatus::Suggested
                    })
                {
                    self.editing = None;
                }
                // Ranked or approved, it no longer waits.
                self.own_saved = self.own_saved.filter(|id| {
                    view.themes.iter().all(|theme| {
                        theme.id != *id
                            || (theme.status() == ThemeStatus::Suggested
                                && theme.ranking().is_none())
                    })
                });
                self.view = Some(view);
                self.without_video = self
                    .bardo
                    .read(cx)
                    .themes_without_video(id)
                    .unwrap_or_default();
            }
            Err(_) => {
                self.view = None;
                self.error = Some(Text::ThemesNotLoaded);
            }
        }
    }

    /// The user went on to something else here: *Open video* stays, and
    /// leads no more.
    fn leave_started(&mut self) {
        if let Some(started) = &mut self.started {
            started.leads = false;
        }
    }

    fn sync_niches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let niches: Vec<Choice<String>> = self
            .view
            .iter()
            .flat_map(|view| view.niches.iter())
            .map(|niche| Choice {
                value: niche.label().to_owned(),
                title: SharedString::from(niche.label().to_owned()),
            })
            .collect();
        let current = self.niche.clone();
        self.niche_select.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(niches), window, cx);
            if let Some(label) = &current {
                select.set_selected_value(label, window, cx);
            }
        });
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision != self.revision {
            self.revision = revision;
            self.load(cx);
            cx.notify();
        }
    }

    /// Whether the niche has ideas to show: the screen offers its tour
    /// only then.
    pub fn has_content(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| !view.themes.is_empty())
    }

    fn running(&self) -> bool {
        self.view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active())
    }

    fn suggest(&mut self, run: Run, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.budget_ask = None;
        let (Some(id), Some(niche)) = (self.selected, self.niche.clone()) else {
            self.error = Some(Text::ThemesPickNiche);
            cx.notify();
            return;
        };
        let bardo = self.bardo.read(cx);
        let result = match run {
            Run::Rank => bardo.rank_themes(id, &niche, consent),
            Run::Suggest => bardo.suggest_themes(id, &niche, self.other_format, consent),
            Run::InLine(style) => {
                bardo.suggest_themes_in_line_of(id, &niche, self.other_format, style, consent)
            }
        };
        self.error = match result {
            Ok(_) => {
                self.in_line = None;
                None
            }
            Err(ThemeError::OverBudget(estimate)) => {
                self.budget_ask = Some((run, estimate));
                None
            }
            Err(error) => Some(error.message()),
        };
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    /// The three texts of the editor.
    fn in_editor(&self, cx: &App) -> Typed {
        [
            self.title.read(cx).value(),
            self.angle.read(cx).value(),
            self.first_line.read(cx).value(),
        ]
    }

    /// Whether the idea being edited holds words not saved.
    fn edited(&self, cx: &App) -> bool {
        (self.editing.as_ref()).is_some_and(|editing| {
            let typed = self.in_editor(cx);
            (typed.iter().zip(&editing.was)).any(|(typed, was)| typed.trim() != was.trim())
        })
    }

    /// What is typed under *Write my own idea*; none while nothing is.
    fn own_typed(&self, cx: &App) -> Option<Typed> {
        let form = self.own_idea.as_ref()?;
        let typed = [
            form.title.read(cx).value(),
            form.angle.read(cx).value(),
            form.first_line.read(cx).value(),
        ];
        (typed.iter().any(|text| !text.trim().is_empty())).then_some(typed)
    }

    /// Opens the editor of `theme`; asks first where that would drop what
    /// was typed in another idea's.
    fn ask_edit(&mut self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) {
        if !self.edited(cx) {
            self.start_edit(theme, window, cx);
            return;
        }
        let name = SharedString::from(theme.idea().title().to_owned());
        let theme = theme.clone();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.start_edit(&theme, window, cx)
        };
        leaving::ask(self, Some(name), go, window, cx);
    }

    fn start_edit(&mut self, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) {
        let (title, angle) = (theme.idea().title(), theme.idea().angle());
        let first_line = theme.idea().first_line().unwrap_or_default();
        self.title.update(cx, |input, cx| {
            input.set_value(title.to_owned(), window, cx)
        });
        self.angle.update(cx, |input, cx| {
            input.set_value(angle.to_owned(), window, cx)
        });
        let placeholder = tr(self.bardo.read(cx), Text::ThemeFirstLinePlaceholder);
        self.first_line.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(first_line.to_owned(), window, cx)
        });
        self.leave_started();
        self.editing = Some(Editing {
            id: theme.id,
            was: [title, angle, first_line].map(|text| SharedString::from(text.to_owned())),
            errors: Vec::new(),
        });
        self.error = None;
        // Where the controls lie over the ideas they would cover the editor.
        if layout::inspector_lies_over(cx) {
            layout::close_inspector(cx);
        }
        self.title.update(cx, |title, cx| title.focus(window, cx));
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [title, angle, first_line] = self.in_editor(cx);
        let Some(editing) = &mut self.editing else {
            return;
        };
        let saved = self
            .bardo
            .read(cx)
            .edit_theme(editing.id, &title, &angle, &first_line);
        match saved {
            Ok(_) => {
                self.own_saved = self.own_saved.filter(|id| *id != editing.id);
                self.editing = None;
                self.error = None;
            }
            Err(error) if !error.field_errors().is_empty() => {
                editing.errors = error.field_errors().to_vec();
                leaving::refused(self, window, cx);
            }
            // The editor stays with its words; loading puts it away when
            // the idea is gone.
            Err(error) => self.error = Some(error.message()),
        }
        self.load(cx);
        cx.notify();
    }

    fn discard(&mut self, id: ThemeId, cx: &mut Context<Self>) {
        self.error = match self.bardo.read(cx).discard_theme(id) {
            Ok(_) => {
                self.own_saved = self.own_saved.filter(|own| *own != id);
                None
            }
            Err(error) => Some(error.message()),
        };
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    /// Says that `video` started, with the way to it and who appears in it.
    fn video_started(&mut self, video: VideoProject, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.who_appears
            .update(cx, |panel, cx| panel.show(Some(video.id), window, cx));
        self.started = Some(Started {
            video: video.id,
            title: video.title,
            leads: true,
        });
        // The line and *Who appears* open above the ideas and push them
        // down: from further down the list, neither way to the video would
        // be in view.
        self.list_scroll.set_offset(gpui_kit::Point::default());
        // The button pressed is gone, and the keyboard would go with it: it
        // goes on from *Open video*, the first stop after its line.
        self.started_keys.focus(window, cx);
    }

    /// Saves an instruction typed under *Who appears*, before that panel
    /// goes. One that cannot be saved stays, with the reason brought into
    /// view. Says whether nothing is left to save.
    fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // With nothing started the panel is not on screen.
        let kept = self.started.is_none()
            || self
                .who_appears
                .update(cx, |panel, cx| panel.save_typed(window, cx));
        if !kept {
            if layout::inspector_lies_over(cx) {
                layout::close_inspector(cx);
            }
            self.list_scroll.set_offset(gpui_kit::Point::default());
            cx.notify();
        }
        kept
    }

    /// Opens `video` on Videos.
    fn open_video(&mut self, video: VideoProjectId, window: &mut Window, cx: &mut Context<Self>) {
        if self.keep_typed(window, cx) {
            cx.emit(OpenVideo { video, stage: None });
        }
    }

    /// Starts the idea's video, and returns it.
    fn approve(
        &mut self,
        id: ThemeId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<VideoProjectId> {
        if !self.keep_typed(window, cx) {
            return None;
        }
        let video = match self.bardo.read(cx).approve_theme(id) {
            Ok(project) => {
                let video = project.id;
                self.video_started(project, window, cx);
                Some(video)
            }
            Err(error) => {
                self.error = Some(error.message());
                None
            }
        };
        self.load(cx);
        cx.notify();
        video
    }

    /// *Approve and run ahead…*: the same video, with its run form open.
    /// Nothing runs until the form's *Start*.
    fn approve_and_run(&mut self, id: ThemeId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(video) = self.approve(id, window, cx) {
            cx.emit(OpenRunForm(video));
        }
    }

    /// Starts another video from an approved idea whose video was deleted.
    fn start_again(&mut self, id: ThemeId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.keep_typed(window, cx) {
            return;
        }
        match self.bardo.read(cx).restart_theme(id) {
            Ok(project) => self.video_started(project, window, cx),
            Err(error) => self.error = Some(error.message()),
        }
        self.load(cx);
        cx.notify();
    }

    /// Opens *Write my own idea*, for the channel on screen.
    fn start_own_idea(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let title_placeholder = tr(bardo, Text::LooseIdeaTitlePlaceholder);
        let angle_placeholder = tr(bardo, Text::LooseIdeaAnglePlaceholder);
        let line_placeholder = tr(bardo, Text::ThemeFirstLinePlaceholder);
        let choices = SearchableVec::new(
            self.channels
                .iter()
                .map(|channel| Choice {
                    value: channel.id,
                    title: SharedString::from(channel.details.name().to_owned()),
                })
                .collect::<Vec<_>>(),
        );
        let selected = self.selected;
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(title_placeholder));
        let angle = cx.new(|cx| InputState::new(window, cx).placeholder(angle_placeholder));
        let first_line = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .placeholder(line_placeholder)
        });
        let channel = cx.new(|cx| {
            let mut select = SelectState::new(choices, None, window, cx);
            if let Some(id) = selected {
                select.set_selected_value(&id, window, cx);
            }
            select
        });
        title.update(cx, |title, cx| title.focus(window, cx));
        // It may open below what is on screen.
        self.reveal_own.set(true);
        self.leave_started();
        self.own_saved = None;
        self.own_idea = Some(OwnIdea {
            title,
            angle,
            first_line,
            channel,
            error: None,
        });
        cx.notify();
    }

    /// Adds the typed idea to the channel's ideas in the niche on screen.
    /// `follow`: one for another channel brings that channel on screen.
    fn save_own_idea(&mut self, follow: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.own_idea else {
            return;
        };
        let Some(channel) = form
            .channel
            .read(cx)
            .selected_value()
            .copied()
            .or(self.selected)
        else {
            return;
        };
        let title = form.title.read(cx).value().to_string();
        let angle = form.angle.read(cx).value().to_string();
        let first_line = form.first_line.read(cx).value().to_string();
        // The niche and format on screen, when the idea is for the channel
        // on screen.
        let (niche, format) = if Some(channel) == self.selected {
            (self.niche.clone().unwrap_or_default(), self.other_format)
        } else {
            (String::new(), None)
        };
        let written =
            self.bardo
                .read(cx)
                .write_theme(channel, &niche, format, &title, &angle, &first_line);
        match written {
            Ok(idea) => {
                self.own_idea = None;
                self.own_saved = Some(idea.id);
                if Some(channel) != self.selected {
                    if follow {
                        let name = self.channel_name(channel);
                        let go =
                            move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                                this.open_record(channel, window, cx);
                                this.own_saved = Some(idea.id);
                            };
                        // An idea being edited may hold words too.
                        leaving::ask(self, name, go, window, cx);
                    }
                } else {
                    self.load(cx);
                    self.sync_niches(window, cx);
                }
            }
            Err(error) => {
                if let Some(form) = &mut self.own_idea {
                    form.error = Some(error.message());
                }
                leaving::refused(self, window, cx);
            }
        }
        cx.notify();
    }

    fn render_own_idea(&self, form: &OwnIdea, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let error = form
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        v_flex()
            .relative()
            .gap_2()
            .p_3()
            .rounded(look(cx).tokens.radius)
            .border_1()
            .border_color(cx.theme().border)
            .child(kit::reveal_once(
                Rc::clone(&self.reveal_own),
                Some(&self.panel_scroll),
            ))
            .child(kit::section_heading(tr(bardo, Text::OwnIdeaTitle)))
            .child(muted(cx, tr(bardo, Text::OwnIdeaHint)))
            .when(self.channels.len() > 1, |form_el| {
                form_el.child(field(
                    tr(bardo, Text::OwnIdeaChannel),
                    kit::select(&form.channel).into_any_element(),
                ))
            })
            .child(field(
                tr(bardo, Text::ThemeTitle),
                kit::input(&form.title).into_any_element(),
            ))
            .child(field(
                tr(bardo, Text::ThemeAngle),
                kit::input(&form.angle).into_any_element(),
            ))
            .child(field(
                tr(bardo, Text::ThemeFirstLine),
                kit::text_area(&form.first_line).into_any_element(),
            ))
            .children(error)
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "own-idea-save",
                            tr(bardo, Text::OwnIdeaSave),
                            kit::lead_if(!self.leaving.asks(), kit::Lead::Decision),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_own_idea(true, window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "own-idea-cancel",
                            tr(bardo, Text::OwnIdeaCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.own_idea = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Opens *Suggest in the line of a style* on the channel's default
    /// style, or the first one on offer.
    fn open_in_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.view else {
            return;
        };
        let choices = SearchableVec::new(
            view.line_styles
                .iter()
                .map(|style| Choice {
                    value: style.id,
                    title: SharedString::from(style.name.clone()),
                })
                .collect::<Vec<_>>(),
        );
        let first = view
            .line_default
            .or_else(|| view.line_styles.first().map(|style| style.id));
        self.leave_started();
        self.in_line = Some(cx.new(|cx| {
            let mut select = SelectState::new(choices, None, window, cx);
            if let Some(id) = first {
                select.set_selected_value(&id, window, cx);
            }
            select
        }));
        self.budget_ask = None;
        cx.notify();
    }

    /// *Suggest in the line of a style*: its button, or the style pick
    /// with Suggest and Cancel while open.
    fn render_in_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let info = || {
            guide::info(
                bardo,
                "themes-in-line-info",
                SharedString::from(bardo.text_with(
                    Text::SuggestInLineHint,
                    &[("n", &SUGGESTIONS_PER_RUN.to_string())],
                )),
                guide::refs::THEMES_IN_LINE,
            )
        };
        let Some(select) = &self.in_line else {
            // The whole label beside its mark, or the short one where the
            // column is too narrow for that, the whole in its tooltip (#636).
            let form = |id: &'static str, label: Text| {
                kit::with_mark(
                    kit::button(id, tr(bardo, label), kit::Rank::Secondary)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.open_in_line(window, cx)
                        }))
                        .max_w_full(),
                    info(),
                )
            };
            return kit::first_fitting(vec![
                form("suggest-in-line", Text::SuggestInLine).into_any_element(),
                form("suggest-in-line-short", Text::SuggestInLineShort)
                    .id("suggest-in-line-tip")
                    .tooltip(kit::tip(tr(bardo, Text::SuggestInLine)))
                    .into_any_element(),
            ])
            .into_any_element();
        };
        v_flex()
            .gap_2()
            .p_3()
            .rounded(look(cx).tokens.radius)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::SuggestInLine)))
                    .child(info()),
            )
            .child(field(
                tr(bardo, Text::InLineStyle),
                kit::select(select).into_any_element(),
            ))
            .child(
                kit::buttons().child(
                    kit::paid(
                        "in-line-start",
                        tr(bardo, Text::InLineStart),
                        kit::Lead::Decision,
                        self.view
                            .as_ref()
                            .and_then(|view| usual_price(bardo, &view.suggest_estimate)),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        // Read when clicked: picking a style
                        // redraws the pick, not this screen.
                        let style = this
                            .in_line
                            .as_ref()
                            .and_then(|select| select.read(cx).selected_value().copied());
                        if let Some(style) = style {
                            this.suggest(Run::InLine(style), BudgetConsent::Ask, cx)
                        }
                    }))
                    .beside(
                        kit::button(
                            "in-line-cancel",
                            tr(bardo, Text::InLineCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.in_line = None;
                                this.budget_ask = None;
                                cx.notify();
                            },
                        )),
                    ),
                ),
            )
            .into_any_element()
    }

    /// The format ideas are suggested for, and what research says of the
    /// niche in it, or the way to research it.
    fn render_format(&self, view: &ThemesView, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let brief = bardo.text(Text::VideoFormatBrief(view.format));
        let args = [("format", &*brief)];
        let research = match view.research {
            Some(standing) => Some(research_tags(bardo, standing, view.format, cx)),
            None if view.not_researched => Some(
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(SharedString::from(
                                bardo.text_with(Text::ThemesNotResearched, &args),
                            )),
                    )
                    .child(
                        kit::button(
                            "research-format-of-themes",
                            SharedString::from(bardo.text_with(Text::ThemesResearchFormat, &args)),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                if let (Some(channel), Some(view)) = (this.selected, &this.view) {
                                    let format = view.format;
                                    cx.emit(OpenResearch { channel, format });
                                }
                            },
                        )),
                    )
                    .into_any_element(),
            ),
            // Researched, with too few uploads to score.
            None => None,
        };
        v_flex()
            .gap_3()
            .child(field(
                tr(bardo, Text::ThemesFormat),
                kit::segmented(
                    "themes-format",
                    VideoFormat::ALL.map(|format| tr(bardo, Text::VideoFormatBrief(format))),
                    VideoFormat::ALL
                        .iter()
                        .position(|format| *format == view.format),
                    cx.listener(|this, picked: &usize, _, cx| {
                        if let Some(format) = VideoFormat::ALL.get(*picked) {
                            this.pick_format(*format, cx);
                        }
                    }),
                    cx,
                )
                .into_any_element(),
            ))
            .children(research)
            .into_any_element()
    }

    fn render_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.as_ref();
        let has_niche = view.is_some_and(|view| view.niche.is_some());
        let running = self.running();
        // Offered once a learned style has a Themes section (#391).
        let in_line = (has_niche
            && !running
            && view.is_some_and(|view| !view.line_styles.is_empty()))
        .then(|| {
            kit::anchor(
                TourAnchor::Control(Control::ThemesInLine),
                self.render_in_line(cx),
            )
        });
        let bardo = self.bardo.read(cx);
        let unranked = view.map_or(0, |view| view.unranked);
        let before_history = view.map_or(0, |view| view.before_history);
        let waiting = unranked + before_history;

        let pick = v_flex()
            .gap_3()
            .child(field(
                tr(bardo, Text::ThemesChannel),
                kit::channel_pick(kit::select(&self.channel_select), &self.channels, cx),
            ))
            .child(if has_niche {
                field(
                    tr(bardo, Text::ThemesNiche),
                    kit::select(&self.niche_select).into_any_element(),
                )
                .into_any_element()
            } else {
                muted(cx, tr(bardo, Text::ThemesNoNiche))
            })
            .when(has_niche, |pick| {
                pick.children(view.map(|view| self.render_format(view, cx)))
            });

        v_flex()
            .gap_3()
            .child(kit::anchor(TourAnchor::Control(Control::ThemesPick), pick))
            .when(has_niche, |panel| {
                panel.child(past_performance(
                    bardo,
                    cx,
                    view.and_then(|view| view.past.as_ref()),
                ))
            })
            // Nothing to suggest for without a niche; a running job shows
            // its progress instead of the buttons.
            .when(has_niche && !running, |panel| {
                let suggest = kit::paid(
                    "suggest-themes",
                    tr(bardo, Text::SuggestThemes),
                    // Before the first idea the list's own button leads,
                    // and with one that waits its *Approve* does (#1021).
                    kit::lead_if(
                        view.is_some_and(|view| {
                            !view.themes.is_empty() && !view.themes.iter().any(waits)
                        }),
                        kit::Lead::NextStep,
                    ),
                    view.and_then(|view| usual_price(bardo, &view.suggest_estimate)),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.suggest(Run::Suggest, BudgetConsent::Ask, cx)
                }));
                let rank = (waiting > 0).then(|| {
                    kit::paid(
                        "rank-themes",
                        tr(bardo, Text::RankThemes),
                        kit::Rank::Secondary,
                        view.and_then(|view| view.rank_estimate.as_ref())
                            .and_then(|estimate| usual_price(bardo, estimate)),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.suggest(Run::Rank, BudgetConsent::Ask, cx)
                    }))
                });
                let info = guide::info(
                    bardo,
                    "suggest-themes-info",
                    SharedString::from(bardo.text_with(
                        Text::SuggestThemesHint,
                        &[("n", &SUGGESTIONS_PER_RUN.to_string())],
                    )),
                    guide::refs::THEMES_SUGGEST,
                );
                // The mark stays beside the last button: where the row
                // wraps they go to the next line together (#636).
                let row = h_flex().gap_2().flex_wrap();
                let row = match rank {
                    Some(rank) => row.child(suggest).child(rank.mark(info)),
                    None => row.child(suggest.mark(info)),
                };
                let learns_from = view.map_or(0, |view| view.learns_from);
                panel.child(kit::anchor(
                    TourAnchor::Control(Control::ThemesSuggest),
                    v_flex()
                        .gap_2()
                        .child(row)
                        .children(learning(bardo, cx, learns_from)),
                ))
            })
            .children(in_line)
            .when(unranked > 0, |panel| {
                panel.child(kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::ThemesUnranked, &[("n", &unranked.to_string())]),
                    cx,
                ))
            })
            .when(before_history > 0, |panel| {
                panel.child(kit::notice(
                    Tone::Info,
                    match before_history {
                        1 => bardo.text(Text::ThemesBeforeHistoryOne).into_owned(),
                        n => bardo.text_with(Text::ThemesBeforeHistory, &[("n", &n.to_string())]),
                    },
                    cx,
                ))
            })
            .children(self.budget_ask.as_ref().map(|(run, estimate)| {
                let run = *run;
                budget_question(
                    "themes-budget",
                    bardo,
                    estimate,
                    cx,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.suggest(run, BudgetConsent::Confirmed, cx)
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.budget_ask = None;
                        cx.notify();
                    }),
                )
            }))
            .children(
                self.error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
            )
            .children(self.render_job(cx))
            .child(kit::anchor(
                TourAnchor::Control(Control::OwnIdea),
                match &self.own_idea {
                    Some(form) => self.render_own_idea(form, cx),
                    None => v_flex()
                        .gap_2()
                        .items_start()
                        .child(
                            kit::button(
                                "own-idea",
                                tr(self.bardo.read(cx), Text::OwnIdea),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.start_own_idea(window, cx),
                            )),
                        )
                        .when(self.own_saved.is_some(), |column| {
                            let saved = tr(self.bardo.read(cx), Text::OwnIdeaSaved);
                            column.child(
                                kit::notice(Tone::Success, saved, cx)
                                    .debug_selector(|| "own-idea-saved".into()),
                            )
                        })
                        .into_any_element(),
                },
            ))
    }

    /// Progress of a running job, or why the last one stopped.
    fn render_job(&self, cx: &App) -> Option<AnyElement> {
        let job = self.view.as_ref()?.job.as_ref()?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        match job.state() {
            JobState::Queued | JobState::Running => {
                let percent = job.progress().percent();
                let label = match job.kind() {
                    JobKind::ThemeRanking => tr(bardo, Text::JobKindName(JobKind::ThemeRanking)),
                    _ => tr(bardo, Text::ThemesRunning),
                };
                Some(
                    v_flex()
                        .gap_1()
                        .child(div().text_body().child(label))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().child(kit::progress(
                                    "themes-progress",
                                    f32::from(percent),
                                    None,
                                    cx,
                                )))
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(theme.muted_foreground)
                                        .child(SharedString::from(format!("{percent}%"))),
                                ),
                        )
                        .into_any_element(),
                )
            }
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(
                            Tone::Danger,
                            tr(bardo, Text::ThemesStopped),
                            cx,
                        ))
                        .child(kit::failure(
                            "themes-failure-details",
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Cancelled | JobState::Done => None,
        }
    }

    /// The channel's ideas, ranked, as a feed of cards.
    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let themes: Vec<Theme> = self
            .view
            .iter()
            .flat_map(|view| view.themes.iter().cloned())
            .collect();
        // The tour's review step lights the first idea that can still be
        // approved, edited or discarded.
        let reviewable = themes.iter().position(|idea| {
            waits(idea)
                && self
                    .editing
                    .as_ref()
                    .is_none_or(|editing| editing.id != idea.id)
        });
        let cards: Vec<AnyElement> = themes
            .iter()
            .enumerate()
            .map(|(ix, idea)| self.render_theme(ix, idea, reviewable == Some(ix), cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let discarded = self.view.as_ref().map_or(0, |view| view.discarded);
        let mut collection = Collection::new(CollectionKind::Feed, "themes-ideas");
        // The page's title and its tab name the list already (#879).
        if discarded > 0 {
            let line = bardo.text_with(
                Text::counted(discarded, Text::ThemesDiscardedOne, Text::ThemesDiscarded),
                &[("n", &discarded.to_string())],
            );
            collection.controls = vec![
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(line))
                    .into_any_element(),
            ];
        }
        if cards.is_empty() {
            collection.empty = self.view.as_ref().map(|view| self.no_ideas(view, cx));
        }
        collection.cards = cards;
        collection
    }

    /// What the list says before its first idea (#869): the button that
    /// asks for some, or the way to what an idea needs.
    fn no_ideas(&self, view: &ThemesView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let icon = icons::destination(Destination::Themes);
        let empty = if view.niche.is_none() {
            EmptyState::new(icon, tr(bardo, Text::ThemesNoNicheTitle))
                .why(tr(bardo, Text::ThemesNoNicheWhy))
                .action(empties::open(
                    bardo,
                    Text::ThemesOpenResearch,
                    GuidePlace::Screen(Destination::Research),
                ))
        } else if self.running() {
            EmptyState::new(icon, tr(bardo, Text::ThemesEmpty))
                .why(tr(bardo, Text::ThemesEmptyRunning))
        } else {
            EmptyState::new(icon, tr(bardo, Text::ThemesEmpty))
                .why(bardo.text_with(
                    Text::ThemesEmptyWhy,
                    &[("n", &SUGGESTIONS_PER_RUN.to_string())],
                ))
                .action(
                    Action::on(
                        "suggest-first-themes",
                        tr(bardo, Text::SuggestThemes),
                        kit::Lead::NextStep,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.suggest(Run::Suggest, BudgetConsent::Ask, cx)
                        }),
                    )
                    .price(usual_price(bardo, &view.suggest_estimate)),
                )
        };
        empties::page(empty, cx)
    }

    /// An idea's card; the first one's parts and the first `reviewable`
    /// one's actions are tagged for the tour.
    fn render_theme(
        &self,
        ix: usize,
        idea: &Theme,
        reviewable: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let editing = self
            .editing
            .as_ref()
            .filter(|editing| editing.id == idea.id);
        let approved = idea.status() == ThemeStatus::Approved;

        // The format its video is for (#859), which one from before has
        // not, then where it stands.
        let format = idea
            .format
            .map(|format| Fact::new(tr(bardo, Text::VideoFormatBrief(format))));
        let standing = idea.ranking().map(|ranking| {
            let priority = ranking.priority().value().to_string();
            let confidence = format!("{}%", ranking.confidence().percent());
            [
                Fact::labeled(tr(bardo, Text::ThemePriority), priority).figure(),
                Fact::labeled(tr(bardo, Text::ThemeConfidence), confidence).figure(),
            ]
        });
        let facts: Vec<Fact> = format
            .into_iter()
            .chain(standing.into_iter().flatten())
            .collect();
        let tags = h_flex()
            .gap_1()
            .flex_none()
            .when(approved, |tags| {
                tags.child(kit::chip(Tone::Success, tr(bardo, Text::ThemeApproved), cx))
            })
            .when(!facts.is_empty(), |tags| tags.child(kit::facts(&facts, cx)));

        // The rank in a badge, then the title with its tags; in a narrow
        // card the tags go under the title rather than squeeze it to a word
        // per line. The title keeps its own minimum width (no flex basis),
        // so the card measures the same wrapped inside the tour's anchor
        // as outside it (#328).
        let t = &look(cx).tokens;
        let (badge_ink, badge_tint) = if approved {
            (t.success, t.success_bg)
        } else if idea.ranking().is_some() {
            (t.accent_text, t.selected)
        } else {
            (t.text2, t.sunken)
        };
        let badge = div()
            .flex_none()
            .size(kit::scaled(28.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(badge_tint)
            .text_color(badge_ink)
            .text_body()
            .font_semibold()
            .child(SharedString::from((ix + 1).to_string()));
        let header = h_flex().w_full().gap_3().items_start().child(badge).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_x_3()
                        .gap_y_1()
                        .items_start()
                        .child(
                            div()
                                .flex_1()
                                .min_w(kit::scaled(IDEA_TITLE_MIN_WIDTH))
                                .text_heading()
                                .font_semibold()
                                .child(SharedString::from(idea.idea().title().to_owned())),
                        )
                        .child(tags),
                )
                .when(!idea.idea().angle().is_empty(), |text| {
                    text.child(
                        div()
                            .w_full()
                            .text_body()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(idea.idea().angle().to_owned())),
                    )
                })
                .child(first_line(bardo, idea, cx))
                // The learned style it was suggested in the line of (#391).
                .children(idea.in_line_of.as_deref().map(|style| {
                    div()
                        .w_full()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(
                            bardo.text_with(Text::ThemeInLineOf, &[("style", style)]),
                        ))
                })),
        );

        // What an approved idea was ranked by is history, and the lack of
        // it nothing to act on.
        let reasons: Option<AnyElement> = match idea.ranking() {
            Some(ranking) => {
                let cell = |label, of| {
                    div()
                        .min_w(kit::scaled(REASON_MIN_WIDTH))
                        .child(reason(bardo, cx, label, of))
                };
                let sure = [
                    ranking.hook.map(|hook| (Text::ThemeHook, hook)),
                    Some((Text::ThemeFit, ranking.fit)),
                    Some((Text::ThemeTrend, ranking.trend)),
                    Some((Text::ThemeCompetition, ranking.competition)),
                    ranking
                        .performance
                        .map(|past| (Text::ThemePerformance, past.reason)),
                ]
                .into_iter()
                .flatten()
                .map(|(label, of)| sureness(bardo, label, &of));
                let details = kit::details_line_start(
                    ("theme-ranking-details", ix),
                    tr(bardo, Text::Details),
                    // The numbers past performance was judged on, as they
                    // were then, how sure each answer was, and who ranked
                    // it when.
                    ranking
                        .performance
                        .map(|performance| {
                            SharedString::from(bardo.performance_evidence(&performance.evidence))
                        })
                        .into_iter()
                        .chain(sure)
                        .chain([SharedString::from(format!(
                            "{} · {}",
                            bardo.text_with(Text::ThemeRankedBy, &[("model", &ranking.model)]),
                            bardo.exact_time(ranking.ranked_at)
                        ))])
                        .collect(),
                );
                let row = h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .gap_y_2()
                    .children(ranking.hook.map(|hook| cell(Text::ThemeHook, hook)))
                    .child(cell(Text::ThemeFit, ranking.fit))
                    .child(cell(Text::ThemeTrend, ranking.trend))
                    .child(cell(Text::ThemeCompetition, ranking.competition))
                    .children(
                        ranking
                            .performance
                            .map(|past| cell(Text::ThemePerformance, past.reason)),
                    );
                Some(
                    v_flex()
                        .gap_1()
                        .child(row)
                        .child(details)
                        .into_any_element(),
                )
            }
            None if approved => None,
            // A sentence, so a line that wraps and not a chip.
            None => {
                let waits = kit::notice(Tone::Warning, tr(bardo, Text::ThemeNotRanked), cx)
                    .debug_selector(move || format!("theme-not-ranked-{ix}"));
                Some(waits.into_any_element())
            }
        };

        let body: AnyElement = match editing {
            Some(editing) => self.render_editor(editing, cx),
            // Its video was deleted: it may start another (#336).
            None if approved && self.without_video.contains(&idea.id) => {
                let id = idea.id;
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            ("start-theme-again", ix),
                            tr(bardo, Text::ThemeStartAgain),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.start_again(id, window, cx)
                            },
                        )),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::ThemeNoVideo)),
                    )
                    .into_any_element()
            }
            None if approved => {
                let video = self
                    .view
                    .iter()
                    .flat_map(|view| &view.projects)
                    .find(|video| video.theme == Some(idea.id))
                    .map(|video| video.id);
                h_flex()
                    .children(video.map(|video| {
                        kit::button(
                            ("open-theme-video", ix),
                            tr(bardo, Text::OverviewOpenVideo),
                            kit::Rank::Secondary,
                        )
                        .debug_selector(move || format!("open-theme-video-{ix}"))
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.open_video(video, window, cx)
                            },
                        ))
                    }))
                    .into_any_element()
            }
            None => {
                let id = idea.id;
                let edited = idea.clone();
                kit::buttons()
                    .child(
                        kit::button(
                            ("approve-theme", ix),
                            tr(bardo, Text::ApproveTheme),
                            // What waits leads (#1020), the first of it.
                            kit::lead_if(reviewable && self.editing.is_none(), kit::Lead::NextStep),
                        )
                        .debug_selector(move || format!("approve-theme-{ix}"))
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.approve(id, window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            ("approve-and-run-theme", ix),
                            tr(bardo, Text::ApproveThemeAndRun),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.approve_and_run(id, window, cx)
                        }))
                        // The kit's own, which wraps in a narrow window.
                        .tip_as(
                            ("approve-and-run-tip", ix),
                            tr(bardo, Text::ApproveThemeAndRunHint),
                        ),
                    )
                    .child(
                        kit::button(
                            ("edit-theme", ix),
                            tr(bardo, Text::EditTheme),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.ask_edit(&edited, window, cx)
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            ("discard-theme", ix),
                            tr(bardo, Text::DiscardTheme),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.discard(id, cx)),
                        ),
                    )
                    .into_any_element()
            }
        };

        // The tour's wrappers take the card's full width, so what they
        // hold lays out as it does on every other card.
        let tagged = |anchor: TourAnchor, part: AnyElement| -> AnyElement {
            if ix == 0 {
                kit::anchor(anchor, part).w_full().into_any_element()
            } else {
                part
            }
        };
        let header = tagged(
            TourAnchor::Control(Control::ThemeIdea),
            header.into_any_element(),
        );
        let reasons =
            reasons.map(|reasons| tagged(TourAnchor::Control(Control::ThemeReasons), reasons));
        let body = if reviewable {
            kit::anchor(TourAnchor::Control(Control::ThemeActions), body)
                .w_full()
                .into_any_element()
        } else {
            body
        };
        // Reasons and actions line up under the title, past the badge; an
        // approved idea's card has a success border.
        let sought = self.sought == Some(idea.id);
        kit::about(kit::card(cx), ("theme", ix), idea.idea().title().to_owned())
            .debug_selector(move || format!("theme-{ix}"))
            .when(sought, |card| {
                card.relative()
                    .track_focus(&self.sought_keys)
                    .child(kit::focus_ring_while(
                        self.sought_keys.clone(),
                        t.focus,
                        true,
                    ))
            })
            .when(approved, |card| card.border_color(t.success))
            .p_4()
            .gap_3()
            .child(header)
            .child(
                v_flex()
                    .pl(kit::scaled(40.))
                    .gap_3()
                    .children(reasons)
                    .child(body),
            )
            .into_any_element()
    }

    fn render_editor(&self, editing: &Editing, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let errors = |fields: &[ThemeFieldError]| -> Vec<AnyElement> {
            editing
                .errors
                .iter()
                .filter(|error| fields.contains(error))
                .map(|error| {
                    kit::notice(Tone::Danger, tr(bardo, Text::ThemeFieldError(*error)), cx)
                        .text_caption()
                        .into_any_element()
                })
                .collect()
        };

        v_flex()
            .relative()
            .gap_2()
            .child(kit::reveal_once(
                Rc::clone(&self.reveal_edit),
                Some(&self.list_scroll),
            ))
            // A click in here picks no idea: in a narrow window it would
            // bring the controls back over what is being written.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                field(
                    tr(bardo, Text::ThemeTitle),
                    kit::input(&self.title).into_any_element(),
                )
                .children(errors(&[
                    ThemeFieldError::TitleRequired,
                    ThemeFieldError::TitleTooLong,
                ])),
            )
            .child(
                field(
                    tr(bardo, Text::ThemeAngle),
                    kit::text_area(&self.angle).into_any_element(),
                )
                .children(errors(&[ThemeFieldError::AngleTooLong])),
            )
            .child(
                field(
                    tr(bardo, Text::ThemeFirstLine),
                    kit::text_area(&self.first_line).into_any_element(),
                )
                .children(errors(&[ThemeFieldError::FirstLineTooLong])),
            )
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "save-theme",
                            tr(bardo, Text::SaveTheme),
                            kit::lead_if(!self.leaving.asks(), kit::Lead::Decision),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_edit(window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "cancel-theme",
                            tr(bardo, Text::CancelThemeEdit),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.editing = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The video the last approval started, one press away.
    fn render_started(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let started = self.started.as_ref()?;
        let bardo = self.bardo.read(cx);
        let video = started.video;
        // An open form, or an instruction typed and not saved, has a button
        // of its own that leads.
        let form = self.own_idea.is_some() || self.editing.is_some() || self.in_line.is_some();
        let leads = started.leads && !form && !self.who_appears.read(cx).dirty(cx);
        Some(
            h_flex()
                .track_focus(&self.started_keys)
                .w_full()
                .flex_wrap()
                .gap_3()
                .items_center()
                .child(
                    kit::notice(
                        Tone::Success,
                        bardo.text_with(Text::ProjectStarted, &[("title", &started.title)]),
                        cx,
                    )
                    .flex_1()
                    .min_w(kit::scaled(IDEA_TITLE_MIN_WIDTH)),
                )
                .child(
                    kit::button(
                        "open-started-video",
                        tr(bardo, Text::OverviewOpenVideo),
                        kit::lead_if(leads, kit::Lead::Decision),
                    )
                    .debug_selector(|| "open-started-video".into())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| this.open_video(video, window, cx),
                    )),
                )
                .into_any_element(),
        )
    }

    /// The channel's videos, each a row that opens it.
    fn render_projects(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let videos: Vec<VideoProject> = self
            .view
            .iter()
            .flat_map(|view| view.projects.iter().cloned())
            .collect();
        let count = videos.len();
        let rows: Vec<AnyElement> = videos
            .into_iter()
            .enumerate()
            .map(|(ix, video)| {
                let id = video.id;
                let bardo = self.bardo.read(cx);
                let started = kit::dated(
                    ("themes-video-started", ix),
                    div().child(SharedString::from(bardo.time_ago(video.created_at))),
                    bardo,
                    video.created_at,
                )
                .into_any_element();
                let screen = cx.entity().downgrade();
                let row = kit::choice_row(
                    ("themes-video", ix),
                    video.title,
                    Some(SharedString::from(video.niche.label().to_owned())),
                    Some(started),
                    move |window, cx| {
                        let _ = screen.update(cx, |this, cx| this.open_video(id, window, cx));
                    },
                    window,
                    cx,
                )
                .debug_selector(move || format!("themes-video-{ix}"));
                kit::in_group(row, ix, count).w_full().into_any_element()
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let empty = rows.is_empty();

        let list = v_flex()
            .gap_2()
            .child(kit::section_heading(tr(bardo, Text::ProjectsTitle)))
            .when(empty, |list| {
                list.child(muted(cx, tr(bardo, Text::ProjectsEmpty)))
            })
            .child(v_flex().w_full().gap_1().children(rows));
        v_flex()
            .pt_3()
            .border_t_1()
            .border_color(theme.border)
            .child(kit::anchor(
                TourAnchor::Control(Control::ThemesProjects),
                list,
            ))
    }
}

fn field(label: SharedString, input: AnyElement) -> gpui_kit::Div {
    v_flex()
        .gap_1()
        .child(div().text_body().font_semibold().child(label.clone()))
        .child(kit::with_label(label, input))
}

fn muted(cx: &App, text: SharedString) -> AnyElement {
    div()
        .text_body()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// The first line of the idea's video, in quotes under its name, or that
/// the idea has none (#859).
fn first_line(bardo: &Bardo, idea: &Theme, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let caption = |text| div().w_full().text_caption().text_color(muted).child(text);
    match idea.idea().first_line() {
        Some(line) => v_flex()
            .w_full()
            .pt_1()
            .child(caption(tr(bardo, Text::ThemeFirstLine)))
            .child(
                div()
                    .w_full()
                    .text_body()
                    .child(SharedString::from(format!("\u{201c}{line}\u{201d}"))),
            )
            .into_any_element(),
        None if idea.status() == ThemeStatus::Suggested => {
            caption(tr(bardo, Text::ThemeNoFirstLineYet)).into_any_element()
        }
        None => div().into_any_element(),
    }
}

/// How sure the engine was of one answer behind a ranking, for *Details*:
/// what is ranked shows the confidence of the whole (#879).
pub(crate) fn sureness(bardo: &Bardo, label: Text, reason: &Reason) -> SharedString {
    let sure = bardo.text_with(
        Text::CutsConfidence,
        &[("n", &reason.confidence.percent().to_string())],
    );
    format!("{}: {sure}", bardo.text(label)).into()
}

/// One reason behind a ranking: its score.
pub(crate) fn reason(bardo: &Bardo, cx: &App, label: Text, reason: Reason) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap(kit::scaled(2.))
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, label)),
        )
        .child(
            div()
                .text_body()
                .font_semibold()
                .child(SharedString::from(reason.score.value().to_string())),
        )
}

/// What the channel's published videos say about the niche, or when they
/// will start to.
fn past_performance(
    bardo: &Bardo,
    cx: &App,
    evidence: Option<&PerformanceEvidence>,
) -> impl IntoElement {
    let theme = cx.theme();
    let line = match evidence {
        Some(evidence) => div()
            .text_body()
            .child(SharedString::from(bardo.performance_evidence(evidence))),
        None => div()
            .text_body()
            .text_color(theme.muted_foreground)
            .child(tr(bardo, Text::ThemesNoHistory)),
    };
    v_flex()
        .gap(kit::scaled(2.))
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::ThemePerformance)),
        )
        .child(line)
}

/// That new ideas take the channel's last results into account (#860), and
/// of how many videos; nothing while no video has any.
fn learning(bardo: &Bardo, cx: &App, videos: usize) -> Option<impl IntoElement> {
    let line = match videos {
        0 => return None,
        1 => tr(bardo, Text::ThemesLearnFromOne),
        n => SharedString::from(bardo.text_with(Text::ThemesLearnFrom, &[("n", &n.to_string())])),
    };
    Some(
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(line),
    )
}

/// The niche's research scores, as on the research screen, and which
/// uploads they measured. `format` is the one ideas are asked for.
fn research_tags(
    bardo: &Bardo,
    standing: NicheStanding,
    format: VideoFormat,
    cx: &App,
) -> AnyElement {
    let scores = standing.scores;
    let fact = |label: Text, value: u8| Fact::labeled(tr(bardo, label), value.to_string()).figure();
    v_flex()
        .gap_1()
        .child(kit::facts(
            &[
                fact(Text::ResearchOpportunity, scores.opportunity().value()),
                fact(Text::ResearchCompetition, scores.competition.value()),
                fact(Text::ResearchTrend, scores.trend.value()),
            ],
            cx,
        ))
        .child(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(crate::research::measured(bardo, standing.format, format)),
        )
        .into_any_element()
}

/// The channel on screen is the record, for the question before another one
/// takes the place of an idea being written or edited (#1007).
impl RecordForm for ThemesScreen {
    type Record = ChannelId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<ChannelId> {
        self.selected
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.edited(cx) || self.own_typed(cx).is_some()
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        let edit = self.edited(cx).then(|| self.in_editor(cx));
        (edit.as_ref().and_then(wrong_with))
            .or_else(|| self.own_typed(cx).as_ref().and_then(wrong_with))
    }

    /// Saves the idea being edited, then the one being written. The channel
    /// on screen stays: what waits says what shows next.
    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edited(cx) {
            self.save_edit(window, cx);
            if self.edited(cx) {
                return;
            }
        }
        if self.own_typed(cx).is_some() {
            self.save_own_idea(false, window, cx);
        }
    }

    fn open_record(&mut self, channel: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        self.channel_select.update(cx, |select, cx| {
            select.set_selected_value(&channel, window, cx)
        });
        self.select(channel, window, cx);
    }

    fn drop_words(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.own_idea = None;
        cx.notify();
    }

    /// The editor is among the ideas, and *Write my own idea* is in the
    /// panel, which may lie over them.
    fn show_words(&mut self, cx: &mut Context<Self>) {
        let own = self.own_typed(cx);
        let edit = self.edited(cx)
            && (own.is_none()
                || wrong_with(&self.in_editor(cx)).is_some()
                || own.as_ref().and_then(wrong_with).is_none());
        if edit {
            layout::put_inspector_away(Destination::Themes, cx);
            self.reveal_edit.set(true);
        } else {
            layout::show_in_inspector(Destination::Themes, cx);
            self.reveal_own.set(true);
        }
        cx.notify();
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let edit = self.edited(cx).then(|| self.in_editor(cx));
        if let Some(wrong) = edit.as_ref().and_then(first_wrong) {
            return Some(match wrong {
                ThemeFieldError::TitleRequired | ThemeFieldError::TitleTooLong => {
                    kit::LeadTo::field(&self.title, cx)
                }
                ThemeFieldError::AngleTooLong => kit::LeadTo::field(&self.angle, cx),
                ThemeFieldError::FirstLineTooLong => kit::LeadTo::field(&self.first_line, cx),
            });
        }
        let wrong = self.own_typed(cx).as_ref().and_then(first_wrong)?;
        let form = self.own_idea.as_ref()?;
        Some(match wrong {
            ThemeFieldError::TitleRequired | ThemeFieldError::TitleTooLong => {
                kit::LeadTo::field(&form.title, cx)
            }
            ThemeFieldError::AngleTooLong => kit::LeadTo::field(&form.angle, cx),
            ThemeFieldError::FirstLineTooLong => kit::LeadTo::field(&form.first_line, cx),
        })
    }
}

impl Render for ThemesScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // An idea was just approved: on to *Open video*, once this frame is
        // drawn and the button is a stop.
        if self.started_keys.is_focused(window) {
            let keys = self.started_keys.clone();
            window.defer(cx, move |window, cx| {
                if keys.is_focused(window) {
                    window.focus_next(cx);
                }
            });
        }
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Themes, cx);
        // The mark beside the list's title went (#403): how ideas are
        // ranked is a sentence of the help menu.
        header.help.explain(
            tr(bardo, Text::ThemesRankingHint),
            Some(guide::refs::THEMES_REASONS),
        );
        let mut parts = ScreenParts::new(header);
        if self.channels.is_empty() {
            let empty = empties::no_channel(bardo, Destination::Themes, Text::ThemesNoChannels);
            parts.content = vec![empties::page(empty, cx)];
            return layout::screen(parts, cx);
        }
        parts.notices.extend(self.render_started(cx));
        // The video just started: who appears in it, before its scenes.
        if self.started.is_some() {
            parts
                .notices
                .push(self.who_appears.clone().into_any_element());
        }
        // What went wrong with an idea is said over the ideas while the
        // inspector, which says it too, is put away.
        if layout::inspector_lies_over(cx) && layout::inspector_closed(cx) {
            parts.notices.extend(
                self.error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx))
                    .map(IntoElement::into_any_element),
            );
        }
        let opener = tr(bardo, Text::InspectorThemes);
        parts.collection = Some(self.collection(cx));
        parts.scroll = Some(self.list_scroll.clone());
        let mut inspector = Inspector::new(vec![
            self.render_controls(cx).into_any_element(),
            self.render_projects(window, cx).into_any_element(),
        ])
        .opened_by(opener);
        inspector.scroll = Some(self.panel_scroll.clone());
        parts.inspector = Some(inspector);
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod own_idea_tests;
#[cfg(test)]
mod started_tests;
