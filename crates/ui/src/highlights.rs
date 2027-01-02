//! Highlights screen (#705, `docs/spec/highlights.md`): the source videos
//! of the open project, or of *No project*, as a collection, and the
//! picked one's file, range, channel, link and credit as its inspector.
//! A saved one has two more tabs: its highlights (#707) and its transcript
//! (#706).
//! A video file dropped anywhere on the screen starts a new source. Files
//! are read, and links' networks asked, on background tasks; how a source
//! is checked, credited and kept lives in `bardo_app`.

mod batch;
mod finding;
mod matching;
pub(crate) mod posting;
mod transcript;

pub(crate) use finding::{Choice, Picker};
pub(crate) use transcript::{Player, called, how_it_goes, in_sight, open_keys, reveal};

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    ChannelId, CreditField, CreditFound, LookupError, SourceFile, SourceLink, SourceVideoId,
};
use bardo_app::{
    Bardo, Control, Destination, SourceField, SourceReadingState, SourceVideoError,
    SourceVideoForm, SourceVideoRow, Text, TourAnchor, lookup_message, origin_text,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ExternalPaths, FocusHandle, ObjectFit,
    PathPromptOptions, ScrollHandle, SharedString, Subscription, Task, Window, div, img,
};

use crate::batches::BatchesMoved;
use crate::empties;
use crate::icons::{self, Lucide};
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{self, Leaving, RecordForm};
use crate::miniatures::MiniatureLoader;
use crate::overview::OpenVideo;
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Form, FormField, FormGroup, FormHeading,
    Header, Inspector, More, MoreItem, ScreenParts, ShownPlace, Tile,
};
use crate::shell::tr;
use crate::{guide, layout};
use batch::Batch;
use finding::Finding;
use matching::Matching;
use posting::Posting;
use transcript::{SourceTab, Transcript};

/// How long the link's field rests, while an address is typed letter by
/// letter, before its network is asked: an address half typed may be
/// another video's. A pasted one is asked about at once.
const LINK_RESTS: Duration = Duration::from_millis(1500);

/// How often a reading in progress is looked at.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// "4 suggested", under a source in the list.
fn suggested_text(bardo: &Bardo, count: usize) -> SharedString {
    let text = if count == 1 {
        Text::HighlightCountOne
    } else {
        Text::HighlightCountMany
    };
    bardo
        .text_with(text, &[("count", &count.to_string())])
        .into()
}

/// The group a dropped file lights.
const DROP_GROUP: &str = "source-drop";

/// What the form footer says after the last action.
enum Notice {
    Done(Text),
    Quiet(Text),
    Problem(Text),
}

/// One channel of the picker, or none yet.
#[derive(Clone, PartialEq)]
struct ChannelChoice {
    value: Option<ChannelId>,
    title: SharedString,
}

impl SearchableListItem for ChannelChoice {
    type Value = Option<ChannelId>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &Option<ChannelId> {
        &self.value
    }
}

type ChannelSelect = Entity<SelectState<SearchableVec<ChannelChoice>>>;

/// A link whose network is being asked.
struct Lookup {
    /// Two may be about the same link: a saved source's and the form's.
    id: u64,
    link: SourceLink,
    /// The saved source it is for; `None` while its form is not saved.
    source: Option<SourceVideoId>,
    _task: Task<()>,
}

/// What a link's network said last.
struct Answered {
    link: SourceLink,
    /// Whether every field came, or why none did.
    whole: Result<bool, LookupError>,
}

/// A file being read, and what it is for.
enum Reading {
    /// The form's file, taken when the form is saved.
    Form,
    /// The file of a saved source, taken at once when it is the same one.
    Locate(SourceVideoId),
}

pub struct HighlightsScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
    bardo: Entity<Bardo>,
    /// Neither a project nor *No project* is open: nothing to show.
    no_place: bool,
    /// Whether the screen shows a project's sources: they may have a
    /// channel.
    in_project: bool,
    rows: Vec<SourceVideoRow>,
    load_failed: bool,
    /// The list was read again: its files are looked for, and its
    /// miniatures asked for, when it is next drawn.
    unchecked: bool,
    /// A search filled the open source's credit: the form shows it when it
    /// is next drawn.
    credit_moved: bool,
    missing: HashSet<SourceVideoId>,
    miniatures: MiniatureLoader,
    form: SourceVideoForm,
    /// The form as it was filled.
    pristine: SourceVideoForm,
    form_scroll: ScrollHandle,
    /// A source, or its *Highlights*, just opened: the *Keep* that leads
    /// comes into view.
    opened: Rc<kit::Reveal>,
    link: Entity<InputState>,
    author: Entity<InputState>,
    title: Entity<InputState>,
    address: Entity<InputState>,
    range_start: Entity<InputState>,
    range_end: Entity<InputState>,
    channel: ChannelSelect,
    channels: Vec<ChannelChoice>,
    lookups: Vec<Lookup>,
    /// How many lookups there have been.
    asked: u64,
    answered: Option<Answered>,
    error: Option<SourceVideoError>,
    notice: Option<Notice>,
    /// A file that is not the one the source had, waiting for the user's
    /// answer.
    another: Option<SourceFile>,
    confirm_remove: bool,
    /// The link leads to another video now, and highlights were found at
    /// the old one: waiting for the user's answer.
    other_link: Option<(usize, usize)>,
    /// The file dialog, or the file being read after it.
    dialog: Option<Task<()>>,
    reading: bool,
    checking: Vec<Task<()>>,
    /// The link's field was changed and rests: it is ahead of the form.
    resting: Option<Task<()>>,
    /// The characters in the link's field when it was last looked at.
    link_length: usize,
    /// The tab a saved source is shown on.
    tab: SourceTab,
    /// The user picked the tab: it stays from one source to the next.
    tab_picked: bool,
    transcript: Transcript,
    finding: Finding,
    matching: Matching,
    batch: Batch,
    posting: Posting,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OpenVideo> for HighlightsScreen {}
impl EventEmitter<BatchesMoved> for HighlightsScreen {}

impl HighlightsScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let [link, author, title, address, range_start, range_end] =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let channel = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let mut subscriptions = vec![
            cx.subscribe_in(&link, window, |this, _, event, window, cx| {
                this.link_typed(event, window, cx)
            }),
            cx.subscribe(
                &channel,
                |this, _, event: &SelectEvent<SearchableVec<ChannelChoice>>, cx| {
                    let SelectEvent::Confirm(channel) = event;
                    this.form.channel = channel.flatten();
                    this.touched(Some(SourceField::Channel), cx);
                },
            ),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
        ];
        for (input, field) in [
            (&author, CreditField::Author),
            (&title, CreditField::Title),
            (&address, CreditField::Address),
        ] {
            subscriptions.push(cx.subscribe(input, move |this, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value();
                    this.form.type_credit(field, &text);
                    this.touched(None, cx);
                }
            }));
        }
        for input in [&range_start, &range_end] {
            subscriptions.push(cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.form.range_start = this.range_start.read(cx).value().to_string();
                    this.form.range_end = this.range_end.read(cx).value().to_string();
                    this.touched(Some(SourceField::Range), cx);
                }
            }));
        }
        let transcript = Transcript::new(window, cx);
        let finding = Finding::new(window, cx);
        let batch = Batch::new(bardo.clone(), window, cx);
        let posting = Posting::new(window, cx);
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this
                    .update(cx, |this: &mut Self, cx| this.poll_reading(cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            no_place: false,
            in_project: false,
            rows: Vec::new(),
            load_failed: false,
            unchecked: true,
            credit_moved: false,
            missing: HashSet::new(),
            miniatures: MiniatureLoader::default(),
            form: SourceVideoForm::default(),
            pristine: SourceVideoForm::default(),
            form_scroll: ScrollHandle::new(),
            opened: Rc::default(),
            link,
            author,
            title,
            address,
            range_start,
            range_end,
            channel,
            channels: Vec::new(),
            lookups: Vec::new(),
            asked: 0,
            answered: None,
            error: None,
            notice: None,
            another: None,
            confirm_remove: false,
            other_link: None,
            dialog: None,
            reading: false,
            checking: Vec::new(),
            resting: None,
            link_length: 0,
            tab: SourceTab::default(),
            tab_picked: false,
            transcript,
            finding,
            matching: Matching::default(),
            batch,
            posting,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.reload_list(cx);
        screen.relabel(window, cx);
        screen.open_first(window, cx);
        screen
    }

    /// Another project may be open: its sources, and the first one.
    pub fn project_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.relabel(window, cx);
        self.open_first(window, cx);
        cx.notify();
    }

    /// A video of a batch stands otherwise than it did.
    pub fn batches_moved(&mut self, cx: &mut Context<Self>) {
        if cx.try_global::<ShownPlace>() == Some(&ShownPlace(Destination::Highlights)) {
            self.load_batch(cx);
        }
    }

    /// Re-reads the sources and looks for their files again. What is
    /// being typed stays.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.relabel(window, cx);
        match self.form.id() {
            // One with changes not saved stays, though a project that opened
            // by itself lists others (#1007).
            Some(id) if !self.changed(cx) && !self.rows.iter().any(|row| row.id == id) => {
                self.open_first(window, cx)
            }
            _ => self.refresh_form(window, cx),
        }
        // Moments may have come since the place was last on screen.
        if self.suggestions_wait() && !self.changed(cx) {
            self.open_tab(window, cx);
        }
        self.show_tabs(window, cx);
        cx.notify();
    }

    /// Shows the open source as it is saved now, unless the user is
    /// changing it.
    fn refresh_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.form.id()
            && !self.changed(cx)
            && let Ok(form) = self.bardo.read(cx).source_video_form(id)
            && form != self.form
        {
            self.fill(form, window, cx);
        }
    }

    fn reload_list(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.in_project = bardo.open_project().ok().flatten().is_some();
        self.no_place = !self.in_project && !bardo.loose_open();
        match bardo.source_videos() {
            Ok(rows) => {
                self.rows = rows;
                self.load_failed = false;
            }
            Err(error) => {
                tracing::warn!("the source videos were not read: {error}");
                self.rows.clear();
                self.load_failed = true;
            }
        }
        self.unchecked = true;
    }

    /// Looks for the listed files and asks for their miniatures, in the
    /// background: a file may be on a disk that takes its time.
    fn check_files(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.unchecked) {
            return;
        }
        let pictures: Vec<(PathBuf, Duration)> = self
            .rows
            .iter()
            .filter_map(|row| Some((row.path.clone()?, row.miniature_at())))
            .collect();
        let bardo = self.bardo.clone();
        self.miniatures
            .want_frames(pictures, &bardo, |this: &mut Self| &mut this.miniatures, cx);
        let worker = bardo.read(cx).source_worker();
        self.missing
            .retain(|id| (self.rows.iter()).any(|row| row.id == *id && !row.awaits_file));
        // Each on its own: one on a disk that does not answer holds back
        // no other.
        self.checking = self
            .rows
            .iter()
            // One that was never given a file has none to look for.
            .filter(|row| !row.awaits_file)
            .map(|row| {
                let (id, path, worker) = (row.id, row.path.clone(), worker.clone());
                cx.spawn(async move |this, cx| {
                    let missing = cx
                        .background_executor()
                        .spawn(async move { worker.is_missing(path.as_deref()) })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        let changed = if missing {
                            this.missing.insert(id)
                        } else {
                            this.missing.remove(&id)
                        };
                        if changed {
                            cx.notify();
                        }
                    });
                })
            })
            .collect();
    }

    /// Whether there are sources to show: the screen offers its tour only
    /// then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.rows.is_empty()
    }

    fn is_missing(&self) -> bool {
        self.form.id().is_some_and(|id| self.missing.contains(&id))
    }

    /// Placeholders and the channels follow the interface language and
    /// the open project.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let placeholder = tr(bardo, Text::SourceLinkPlaceholder);
        let search = tr(bardo, Text::ReadingSearch);
        let mut channels = vec![ChannelChoice {
            value: None,
            title: tr(bardo, Text::SourceChannelNone),
        }];
        channels.extend(bardo.source_channels().unwrap_or_default().into_iter().map(
            |(id, name)| ChannelChoice {
                value: Some(id),
                title: name.into(),
            },
        ));
        for input in [&self.link, &self.address] {
            input.update(cx, |input, cx| {
                input.set_placeholder(placeholder.clone(), window, cx)
            });
        }
        self.transcript.relabel(search, window, cx);
        self.finding.relabel(&self.bardo, window, cx);
        self.batch.relabel(&self.bardo, window, cx);
        if channels != self.channels {
            let items = SearchableVec::new(channels.clone());
            let chosen = self.form.channel;
            self.channel.update(cx, |select, cx| {
                select.set_items(items, window, cx);
                select.set_selected_value(&chosen, window, cx);
            });
            self.channels = channels;
        }
        cx.notify();
    }

    fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows.first() {
            Some(first) => self.edit(first.id, window, cx),
            None => self.start_new(window, cx),
        }
    }

    fn edit(&mut self, id: SourceVideoId, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.bardo.read(cx).source_video_form(id);
        match form {
            Ok(form) => {
                self.opened.ask();
                self.open_form(form, window, cx)
            }
            Err(error) => self.notice = Some(Notice::Problem(error.message())),
        }
        cx.notify();
    }

    /// Shows a source on its *Highlights* tab: the one a video was cut from.
    pub fn show_source(&mut self, id: SourceVideoId, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.id() == Some(id) {
            self.pick_tab(SourceTab::Highlights, window, cx);
            return;
        }
        let name = (self.rows.iter().find(|row| row.id == id))
            .map(|row| SharedString::from(row.title.clone()))
            .unwrap_or_default();
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.edit(id, window, cx);
            this.pick_tab(SourceTab::Highlights, window, cx);
        };
        leaving::ask(self, Some(name), go, window, cx);
    }

    /// Whether the open source has suggested moments to go through.
    fn suggestions_wait(&self) -> bool {
        let open = self.form.id();
        (self.rows.iter()).any(|row| Some(row.id) == open && row.suggested > 0)
    }

    /// The tab a source opens on (#968): the one the user picked, else
    /// *Highlights* while its moments wait for a choice, else *Details*.
    fn open_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab_picked || self.form.id().is_none() {
            return;
        }
        let tab = if self.suggestions_wait() {
            SourceTab::Highlights
        } else {
            SourceTab::Details
        };
        self.pick_tab(tab, window, cx);
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = SourceTab::Details;
        let form = self.bardo.read(cx).new_source_video();
        self.open_form(form, window, cx);
        cx.notify();
    }

    /// Shows another form: what the one before it was waiting for no
    /// longer lands here.
    fn open_form(&mut self, form: SourceVideoForm, window: &mut Window, cx: &mut Context<Self>) {
        self.fill(form, window, cx);
        self.open_tab(window, cx);
        self.show_tabs(window, cx);
        self.lookups.retain(|lookup| lookup.source.is_some());
        self.answered = None;
        self.error = None;
        self.notice = None;
        self.another = None;
        self.confirm_remove = false;
        self.other_link = None;
        self.drop_held(window, cx);
        self.dialog = None;
        self.reading = false;
        self.form_scroll.set_offset(Default::default());
    }

    fn fill(&mut self, form: SourceVideoForm, window: &mut Window, cx: &mut Context<Self>) {
        self.resting = None;
        self.pristine = form.clone();
        self.form = form;
        self.show_form(window, cx);
        let channel = self.form.channel;
        self.channel.update(cx, |select, cx| {
            select.set_selected_value(&channel, window, cx)
        });
    }

    /// Puts what the form holds in its fields, leaving alone the ones
    /// that say it already: the user may be typing in one. A link the form
    /// has not taken yet stays as it is.
    fn show_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let credit = self.form.credit();
        let link = if self.resting.is_some() {
            self.link.read(cx).value()
        } else {
            SharedString::from(self.form.link_text().to_owned())
        };
        self.link_length = link.chars().count();
        let texts = [
            (&self.link, link.as_str()),
            (&self.author, credit.text(CreditField::Author)),
            (&self.title, credit.text(CreditField::Title)),
            (&self.address, credit.text(CreditField::Address)),
            (&self.range_start, self.form.range_start.as_str()),
            (&self.range_end, self.form.range_end.as_str()),
        ]
        .map(|(input, text)| (input.clone(), text.to_owned()));
        for (input, text) in texts {
            input.update(cx, |input, cx| {
                if input.value().trim() != text.trim() {
                    input.set_value(text, window, cx);
                }
            });
        }
    }

    /// Something in the form changed: what was said about it goes.
    fn touched(&mut self, field: Option<SourceField>, cx: &mut Context<Self>) {
        if field.is_some() && self.error.as_ref().and_then(SourceVideoError::field) == field {
            self.error = None;
        }
        self.notice = None;
        self.confirm_remove = false;
        self.other_link = None;
        self.leaving.forget();
        cx.notify();
    }

    /// Whether the form holds something the saved source does not.
    fn changed(&self, cx: &App) -> bool {
        self.form != self.pristine
            || self.link.read(cx).value().trim() != self.form.link_text().trim()
    }

    // The link.

    fn link_typed(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                self.touched(Some(SourceField::Link), cx);
                let length = self.link.read(cx).value().chars().count();
                let pasted = length > self.link_length + 1;
                self.link_length = length;
                if pasted {
                    self.take_link(window, cx);
                    return;
                }
                self.resting = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(LINK_RESTS).await;
                    let _ = this.update_in(cx, |this, window, cx| this.take_link(window, cx));
                }));
            }
            InputEvent::PressEnter { .. } | InputEvent::Blur => self.take_link(window, cx),
            _ => {}
        }
    }

    /// Takes the text of the link's field into the form, and asks its
    /// network when it is a new link of one Bardo knows.
    fn take_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resting = None;
        let text = self.link.read(cx).value();
        if text.trim() == self.form.link_text().trim() {
            return;
        }
        let before = self.form.link().cloned();
        let ask = self.form.set_link(&text);
        if self.form.link() != before.as_ref() {
            self.answered = None;
            self.lookups.retain(|lookup| lookup.source.is_some());
        }
        if let Some(link) = ask {
            self.ask(link, window, cx);
        }
        self.show_form(window, cx);
        cx.notify();
    }

    fn ask(&mut self, link: SourceLink, window: &mut Window, cx: &mut Context<Self>) {
        let worker = self.bardo.read(cx).source_worker();
        self.answered = None;
        // One about the same link for a source saved meanwhile goes on.
        self.lookups
            .retain(|lookup| lookup.source.is_some() || lookup.link != link);
        self.asked += 1;
        let id = self.asked;
        let asked = link.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { worker.look_up(&asked) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.link_answered(id, answer, window, cx)
            });
        });
        self.lookups.push(Lookup {
            id,
            link,
            source: None,
            _task: task,
        });
    }

    fn link_answered(
        &mut self,
        asked: u64,
        answer: Result<CreditFound, LookupError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.lookups.iter().position(|lookup| lookup.id == asked) else {
            return;
        };
        let lookup = self.lookups.swap_remove(at);
        let link = &lookup.link;
        if let (Some(id), Ok(found)) = (lookup.source, &answer) {
            // Saved before the answer came.
            let saved = self
                .bardo
                .update(cx, |bardo, _| bardo.credit_answered(id, link, found));
            match saved {
                Ok(true) => self.reload_list(cx),
                Ok(false) => {}
                Err(error) => tracing::warn!("a source's credit was not filled in: {error}"),
            }
            if self.form.id() == Some(id) {
                self.pristine.answered(link, found);
            }
        }
        if (lookup.source.is_none() || lookup.source == self.form.id())
            && self.form.link() == Some(link)
        {
            if let Ok(found) = &answer {
                self.form.answered(link, found);
                self.show_form(window, cx);
            }
            let whole = answer.map(|found| found.author.is_some() && found.title.is_some());
            self.answered = Some(Answered {
                link: link.clone(),
                whole,
            });
        }
        cx.notify();
    }

    // The file.

    /// Opens the file dialog, for the form's file or for a saved source's.
    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::SourceDialog)),
        });
        self.touched(Some(SourceField::File), cx);
        self.matching.forget_asker();
        self.dialog = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.read(path, window, cx));
        }));
    }

    /// Reads the file at `path` in the background, for what the form is
    /// about.
    fn read(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let reading = match self.form.id() {
            Some(id) => Reading::Locate(id),
            None => Reading::Form,
        };
        let worker = self.bardo.read(cx).source_worker();
        self.reading = true;
        self.another = None;
        self.touched(Some(SourceField::File), cx);
        self.dialog = Some(cx.spawn_in(window, async move |this, cx| {
            let file = cx
                .background_executor()
                .spawn(async move { worker.inspect(&path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.reading = false;
                match (file, reading) {
                    (Ok(file), Reading::Form) => {
                        this.form.set_file(file);
                        this.error = None;
                        this.show_form(window, cx);
                    }
                    (Ok(file), Reading::Locate(id)) => this.locate(id, file, false, window, cx),
                    (Err(error), _) => {
                        tracing::info!("the chosen file is no source: {error}");
                        this.error = Some(error);
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Gives the saved source its file: at once when it is the one it had,
    /// after the user's answer otherwise.
    fn locate(
        &mut self,
        id: SourceVideoId,
        file: SourceFile,
        accepts: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.awaits_file() {
            match self.hold_file(&file, window, cx) {
                // The user lines it up first.
                Ok(true) => return,
                Ok(false) => {}
                Err(error) => {
                    self.fail(error);
                    cx.notify();
                    return;
                }
            }
            let given = self.bardo.update(cx, |bardo, _| {
                bardo.locate_source_video(id, file.clone(), false)
            });
            match given {
                Ok(_) => self.file_given(file, Text::SourceFileGiven, window, cx),
                Err(error) => self.fail(error),
            }
            cx.notify();
            return;
        }
        let located = self.bardo.update(cx, |bardo, _| {
            bardo.locate_source_video(id, file.clone(), accepts)
        });
        match located {
            Ok(located) => {
                self.missing.remove(&id);
                let said = match (accepts, located.range_changed) {
                    (false, _) => Text::SourceLocated,
                    (true, false) => Text::SourceReplaced,
                    (true, true) => Text::SourceReplacedRange,
                };
                self.file_given(file, said, window, cx);
            }
            Err(SourceVideoError::AnotherFile) => {
                self.another = Some(file);
                kit::show_question();
            }
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    /// The open source has `file` now: its form and its tabs show it.
    fn file_given(
        &mut self,
        file: SourceFile,
        said: Text,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let untouched = !self.changed(cx);
        self.error = None;
        self.notice = Some(Notice::Done(said));
        self.reload_list(cx);
        if let Some(id) = self.form.id()
            && let Ok(saved) = self.bardo.read(cx).source_video_form(id)
        {
            if untouched {
                self.fill(saved, window, cx);
            } else {
                // What was being typed stays, over the new file.
                self.pristine = saved;
                self.form.set_file(file);
                self.show_form(window, cx);
            }
        }
        // The player has the file it was opened with.
        self.close_player(window, cx);
        self.show_tabs(window, cx);
    }

    /// Files dropped on the screen: one starts a new source, or is the
    /// file of the one being added, or of one that has only its link.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if self.no_place {
            return;
        }
        let [path] = paths.paths() else {
            self.notice = Some(Notice::Problem(Text::SourceOneAtATime));
            cx.notify();
            return;
        };
        let path = path.clone();
        if self.awaits_file() {
            // What comes of it shows there.
            self.pick_tab(SourceTab::Details, window, cx);
            self.matching.forget_asker();
        } else if self.form.id().is_some() {
            let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.start_new(window, cx);
                this.read(path.clone(), window, cx);
            };
            leaving::ask(self, None, go, window, cx);
            return;
        }
        self.read(path, window, cx);
    }

    // Saving and removing.

    fn fail(&mut self, error: SourceVideoError) {
        if error.field().is_none() {
            self.notice = Some(Notice::Problem(error.message()));
            self.error = None;
        } else {
            self.notice = None;
            self.error = Some(error);
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What the file being read is, is not known yet.
        if self.reading {
            return;
        }
        self.take_link(window, cx);
        self.confirm_remove = false;
        let new = self.form.id().is_none();
        let form = self.form.clone();
        let saved = self
            .bardo
            .update(cx, |bardo, _| bardo.save_source_video(&form));
        match saved {
            Ok(id) => {
                for lookup in &mut self.lookups {
                    if lookup.source.is_none() {
                        lookup.source = Some(id);
                    }
                }
                self.error = None;
                self.reload_list(cx);
                match self.bardo.read(cx).source_video_form(id) {
                    Ok(form) => self.fill(form, window, cx),
                    Err(error) => tracing::warn!("a saved source was not read: {error}"),
                }
                self.show_tabs(window, cx);
                self.notice = Some(Notice::Done(if new {
                    Text::SourceAdded
                } else {
                    Text::SourceSaved
                }));
            }
            Err(SourceVideoError::AnotherVideo { highlights, kept }) => {
                self.notice = None;
                self.other_link = Some((highlights, kept));
                kit::show_question();
            }
            Err(error) => {
                tracing::info!("the source was not saved: {error}");
                self.fail(error);
            }
        }
        cx.notify();
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.form.id() else {
            return;
        };
        let removed = self
            .bardo
            .update(cx, |bardo, _| bardo.remove_source_video(id));
        match removed {
            Ok(()) => {
                self.lookups.retain(|lookup| lookup.source != Some(id));
                self.reload_list(cx);
                self.open_first(window, cx);
                self.notice = Some(Notice::Quiet(Text::SourceRemoved));
            }
            Err(error) => {
                self.confirm_remove = false;
                self.fail(error);
            }
        }
        cx.notify();
    }

    /// The list of videos that are files here, before any miniature of it
    /// is made.
    #[cfg(test)]
    pub(crate) fn forget_pictures_for_tests(&mut self, cx: &mut Context<Self>) {
        self.rows.retain(|row| !row.awaits_file);
        self.missing.clear();
        self.miniatures = MiniatureLoader::default();
        cx.notify();
    }

    /// The files of the listed videos turn out to be gone.
    #[cfg(test)]
    pub(crate) fn lose_files_for_tests(&mut self, cx: &mut Context<Self>) {
        self.missing = self.rows.iter().map(|row| row.id).collect();
        cx.notify();
    }

    // Drawing.

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "source-list");
        collection.pictured = true;
        let bardo = self.bardo.read(cx);
        collection.tiles = self
            .rows
            .iter()
            .enumerate()
            .map(|(ix, row)| {
                let id = row.id;
                let named = SharedString::from(row.title.clone());
                let missing = self.missing.contains(&id);
                let mut tile = Tile::new(
                    ("source", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
                    })),
                );
                tile.selected = self.form.id() == Some(id);
                tile.title_lines = Some(1);
                tile.status_under = true;
                tile.title = Some(row.title.clone().into());
                tile.time = (!row.awaits_file).then(|| bardo.clock(row.length.as_secs()).into());
                tile.text = Some(if !row.author.is_empty() {
                    row.author.clone().into()
                } else if row.credited {
                    SharedString::default()
                } else {
                    tr(bardo, Text::SourceAddCredit)
                })
                .filter(|text| !text.is_empty());
                tile.picture = self
                    .miniatures
                    .ready_at(row.path.as_deref(), row.miniature_at())
                    .map(|picture| {
                        img(picture)
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    })
                    .or_else(|| {
                        // Bardo takes no picture of a video at a link.
                        row.awaits_file.then(|| {
                            h_flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .text_color(cx.theme().muted_foreground)
                                .child(Icon::new(Lucide::Link))
                                .into_any_element()
                        })
                    });
                let (tone, state) = if missing {
                    (Tone::Warning, tr(bardo, Text::SourceStateMissing))
                } else {
                    match row.reading {
                        _ if row.awaits_file => {
                            (Tone::Neutral, tr(bardo, Text::SourceStateAwaiting))
                        }
                        SourceReadingState::NotRead => {
                            (Tone::Neutral, tr(bardo, Text::SourceStateNotRead))
                        }
                        SourceReadingState::Reading(progress) => (
                            Tone::Info,
                            bardo
                                .text_with(
                                    Text::ReadingStateReading,
                                    &[("percent", &format!("{}%", progress.percent()))],
                                )
                                .into(),
                        ),
                        SourceReadingState::Stopping => {
                            (Tone::Neutral, tr(bardo, Text::ReadingStateStopping))
                        }
                        // Of a silent file only the shots are left.
                        SourceReadingState::Partly if row.silent => {
                            (Tone::Neutral, tr(bardo, Text::SourceStateSilent))
                        }
                        SourceReadingState::Partly => {
                            (Tone::Neutral, tr(bardo, Text::ReadingStatePartly))
                        }
                        SourceReadingState::Read => {
                            (Tone::Success, tr(bardo, Text::ReadingStateRead))
                        }
                    }
                };
                let reading = matches!(
                    row.reading,
                    SourceReadingState::Reading(_) | SourceReadingState::Stopping
                );
                // What was found says more than that it was read.
                let (tone, state) = match (missing || reading, row.suggested) {
                    (false, _) if row.finding => {
                        (Tone::Info, tr(bardo, Text::HighlightStateFinding))
                    }
                    (false, count @ 1..) => (Tone::Info, suggested_text(bardo, count)),
                    _ => (tone, state),
                };
                tile.attention = missing;
                tile.status = Some(kit::chip(tone, state, cx).into_any_element());
                tile
            })
            .collect();
        collection.empty = Some(if self.load_failed {
            kit::notice(Tone::Danger, tr(bardo, Text::SourceNotLoaded), cx).into_any_element()
        } else {
            let empty = EmptyState::new(
                icons::destination(Destination::Highlights),
                tr(bardo, Text::SourceEmpty),
            )
            .why(tr(bardo, Text::SourceEmptyWhy));
            kit::empty_state(empty, cx).into_any_element()
        });
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    fn error_in(&self, field: SourceField, bardo: &Bardo) -> Option<SharedString> {
        self.error
            .as_ref()
            .filter(|error| error.field() == Some(field))
            .map(|error| tr(bardo, error.message()))
    }

    fn file_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let missing = self.is_missing();
        let awaited = self.form.awaited_video().is_some();
        let choose = match (self.form.file(), missing) {
            (None, _) => Text::SourceChoose,
            (Some(_), true) => Text::SourceLocate,
            (Some(_), false) => Text::SourceChooseAnother,
        };
        let button = kit::button(
            "choose-source-file",
            tr(bardo, choose),
            // A link stands for it: there is no hurry.
            kit::lead_if(
                (self.form.file().is_none() && !awaited) || missing,
                kit::Lead::Decision,
            ),
        )
        .loading(self.reading)
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.choose(window, cx)));
        let described = self.form.file().map(|file| {
            let facts = bardo.text_with(
                Text::SourceFileFacts,
                &[
                    ("length", &bardo.clock(file.facts.length.as_secs())),
                    ("width", &file.facts.width.to_string()),
                    ("height", &file.facts.height.to_string()),
                    ("size", &bardo.size_text(file.size)),
                ],
            );
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_body()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(file.name.clone())),
                )
                .child(kit::field_note(facts, cx))
        });
        let reading = self
            .reading
            .then(|| kit::field_note(tr(bardo, Text::SourceFileReading), cx).into_any_element());
        let lost = missing.then(|| {
            kit::notice(
                Tone::Warning,
                SharedString::from(format!(
                    "{}. {}",
                    bardo.text(Text::SourceFileMissing),
                    bardo.text(Text::SourceFileMissingHint)
                )),
                cx,
            )
            .into_any_element()
        });
        let where_it_is = self
            .form
            .file()
            .and_then(|file| file.path.as_ref())
            .map(|path| {
                kit::field_note(path.display().to_string(), cx)
                    .truncate()
                    .into_any_element()
            });
        let mut field = FormField::new(
            tr(bardo, Text::SourceFile),
            v_flex()
                .min_w_0()
                .gap_2()
                .children(described)
                .children(where_it_is)
                .child(h_flex().child(button)),
        )
        .error(self.error_in(SourceField::File, bardo))
        .after(reading.into_iter().chain(lost))
        .wide()
        .anchor(TourAnchor::Control(Control::SourceFile));
        if self.form.file().is_none() {
            let (text, section) = if awaited {
                (Text::SourceFileAwaited, guide::refs::HIGHLIGHTS_FROM_LINK)
            } else {
                (Text::SourceFileHint, guide::refs::HIGHLIGHTS_FILE)
            };
            field = field.hint(guide::hint(bardo, tr(bardo, text), section, true));
        }
        field
    }

    /// What is happening with the link: its network being asked, what it
    /// said, or what is left to type.
    fn link_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let link = self.form.link()?;
        let bardo = self.bardo.read(cx);
        let Some(network) = link.network() else {
            return Some(kit::field_note(tr(bardo, Text::SourceLinkOther), cx).into_any_element());
        };
        let say =
            |text: Text| SharedString::from(bardo.text_with(text, &[("network", network.name())]));
        let asking = |lookup: &Lookup| {
            lookup.link == *link && (lookup.source.is_none() || lookup.source == self.form.id())
        };
        if self.lookups.iter().any(asking) {
            return Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(kit::field_note(say(Text::SourceLinkAsking), cx))
                    .into_any_element(),
            );
        }
        let answered = self
            .answered
            .as_ref()
            .filter(|answered| answered.link == *link)?;
        Some(match &answered.whole {
            Ok(true) => kit::field_note(say(Text::SourceLinkAnswered), cx).into_any_element(),
            // Something is left for the user to type.
            Ok(false) => {
                kit::notice(Tone::Warning, say(Text::SourceLinkPartly), cx).into_any_element()
            }
            Err(error) => {
                let note = kit::notice(Tone::Warning, say(lookup_message(error)), cx);
                let link = link.clone();
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(note)
                    .child(
                        kit::link("ask-source-link-again", tr(bardo, Text::SourceLinkAgain))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.ask(link.clone(), window, cx);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
        })
    }

    fn credit_field(
        &self,
        field: CreditField,
        label: Text,
        input: &Entity<InputState>,
        cx: &App,
    ) -> FormField {
        let bardo = self.bardo.read(cx);
        let origin = self
            .form
            .credit()
            .get(field)
            .map(|held| kit::field_note(tr(bardo, origin_text(held.origin)), cx));
        FormField::new(tr(bardo, label), kit::input(input)).after(origin)
    }

    /// A question over *Save*: its title, what follows from it, and the
    /// two answers.
    fn question(
        &self,
        tone: gpui_kit::Hsla,
        title: String,
        text: String,
        answers: [AnyElement; 2],
        cx: &App,
    ) -> AnyElement {
        kit::asking(
            "source-asks",
            kit::card(cx)
                .p_4()
                .gap_2()
                .border_color(tone)
                .child(
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(SharedString::from(title)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(text)),
                )
                .child(h_flex().flex_wrap().gap_2().pt_1().children(answers)),
        )
        .into_any_element()
    }

    fn ask_another(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let file = self.another.clone()?;
        let id = self.form.id()?;
        let bardo = self.bardo.read(cx);
        let title = bardo.text(Text::SourceOtherTitle).into_owned();
        let text = bardo.text_with(Text::SourceOtherAsk, &[("name", &file.name)]);
        let answers = [
            kit::button(
                "use-another-file",
                tr(bardo, Text::SourceOtherUse),
                kit::Rank::Secondary,
            )
            .answers()
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.another = None;
                this.locate(id, file.clone(), true, window, cx);
            }))
            .into_any_element(),
            kit::button(
                "keep-source-file",
                tr(bardo, Text::SourceCancel),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.another = None;
                cx.notify();
            }))
            .into_any_element(),
        ];
        Some(self.question(cx.theme().warning, title, text, answers, cx))
    }

    /// Before a link to another video takes the highlights of the old one.
    fn ask_other_link(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (highlights, kept) = self.other_link?;
        let bardo = self.bardo.read(cx);
        let title = bardo.text(Text::SourceOtherLinkTitle).into_owned();
        let ask = if highlights == 1 {
            Text::SourceOtherLinkAskOne
        } else {
            Text::SourceOtherLinkAsk
        };
        let mut said = vec![bardo.text_with(ask, &[("total", &highlights.to_string())])];
        if kept > 0 {
            said.push(bardo.text_with(Text::SourceOtherLinkKept, &[("kept", &kept.to_string())]));
        }
        said.push(bardo.text(Text::SourceOtherLinkPaid).into_owned());
        let text = said.join(" ");
        let answers = [
            kit::button(
                "use-another-link",
                tr(bardo, Text::SourceOtherLinkUse),
                kit::Rank::Secondary,
            )
            .answers()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.other_link = None;
                this.form.accept_another_video();
                this.save(window, cx);
                leaving::saved(this, window, cx);
            }))
            .into_any_element(),
            kit::button(
                "keep-source-link",
                tr(bardo, Text::SourceCancel),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.other_link = None;
                this.leaving.forget();
                cx.notify();
            }))
            .into_any_element(),
        ];
        Some(self.question(cx.theme().warning, title, text, answers, cx))
    }

    fn ask_remove(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.confirm_remove {
            return None;
        }
        let row = self
            .rows
            .iter()
            .find(|row| Some(row.id) == self.form.id())?;
        let bardo = self.bardo.read(cx);
        let title = bardo.text_with(Text::SourceRemoveTitle, &[("title", &row.title)]);
        let text = bardo.text(Text::SourceRemoveAsk).into_owned();
        let answers = [
            kit::button(
                "confirm-remove-source",
                tr(bardo, Text::SourceRemoveConfirm),
                kit::Rank::Danger,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.remove(window, cx)))
            .into_any_element(),
            kit::button(
                "cancel-remove-source",
                tr(bardo, Text::SourceCancel),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.confirm_remove = false;
                cx.notify();
            }))
            .into_any_element(),
        ];
        Some(self.question(cx.theme().danger, title, text, answers, cx))
    }

    /// The source's own actions, behind its *more* button.
    fn more(&self, cx: &mut Context<Self>) -> Option<More> {
        self.form.id()?;
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        Some(More {
            back: None,
            id: "source-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items: vec![MoreItem::new(
                tr(bardo, Text::SourceRemove),
                None,
                // Asks first: the question shows over *Save*, on *Details*.
                move |window, cx| {
                    let _ = screen.update(cx, |this, cx| {
                        this.pick_tab(SourceTab::Details, window, cx);
                        this.confirm_remove = true;
                        this.another = None;
                        this.notice = None;
                        cx.notify();
                    });
                },
            )],
        })
    }

    /// The open source's name, whole, over its tabs, as every record has
    /// (#971), with its menu.
    fn heading(&self, cx: &mut Context<Self>) -> FormHeading {
        let open = self.form.id();
        let name = (self.rows.iter().find(|row| Some(row.id) == open))
            .map(|row| SharedString::from(row.title.clone()))
            .unwrap_or_default();
        // A file being lined up takes the place of what the menu asks.
        let more = self.more(cx).filter(|_| !self.lines_up());
        let anchor = TourAnchor::Control(Control::SourceActions);
        FormHeading::new(name).whole().more(more, Some(anchor))
    }

    /// The form in groups and the bar that keeps *Save* in sight; `None`
    /// with nothing open, where the list says to open a project.
    fn form(&self, window: &Window, cx: &mut Context<Self>) -> Option<(Form, AnyElement)> {
        if self.no_place {
            return None;
        }
        let asks: Vec<AnyElement> = self
            .ask_another(cx)
            .into_iter()
            .chain(self.ask_other_link(cx))
            .chain(self.ask_remove(cx))
            .collect();
        let file = self.file_field(cx);
        let link_status = self.link_status(cx);
        let changed = self.changed(cx);
        let [on_link, on_channel, on_range] = [
            kit::holds_focus(&self.link, window, cx),
            kit::holds_focus(&self.channel, window, cx),
            kit::holds_focus(&self.range_start, window, cx)
                || kit::holds_focus(&self.range_end, window, cx),
        ];
        let [author, title, address] = [
            (CreditField::Author, Text::SourceAuthor, &self.author),
            (CreditField::Title, Text::SourceTitle, &self.title),
            (CreditField::Address, Text::SourceAddress, &self.address),
        ]
        .map(|(field, label, input)| self.credit_field(field, label, input, cx));
        let bardo = self.bardo.read(cx);
        // A saved one has its name over its tabs.
        let rights = tr(bardo, Text::SourceRights);
        let (heading, rights, action) = match self.form.id() {
            Some(_) => (None, Some(kit::field_note(rights, cx)), Text::SourceSave),
            None => {
                let heading = FormHeading::new(tr(bardo, Text::SourceNewTitle)).note(rights);
                (Some(heading), None, Text::SourceAdd)
            }
        };
        let mut first = FormGroup::unnamed().field(file).field(
            FormField::new(tr(bardo, Text::SourceLink), kit::input(&self.link))
                .error(self.error_in(SourceField::Link, bardo).or_else(|| {
                    self.form
                        .link_unreadable()
                        .then(|| tr(bardo, Text::SourceLinkUnreadable))
                }))
                .hint(guide::hint(
                    bardo,
                    tr(bardo, Text::SourceLinkHint),
                    guide::refs::HIGHLIGHTS_LINK,
                    on_link,
                ))
                .after(link_status)
                .wide()
                .anchor(TourAnchor::Control(Control::SourceLink)),
        );
        if self.in_project {
            first = first.field(
                FormField::new(
                    tr(bardo, Text::SourceChannel),
                    kit::select(&self.channel).search_placeholder(tr(bardo, Text::SelectSearch)),
                )
                .error(self.error_in(SourceField::Channel, bardo))
                .hint(guide::hint(
                    bardo,
                    tr(bardo, Text::SourceChannelHint),
                    guide::refs::HIGHLIGHTS_CHANNEL,
                    on_channel,
                ))
                .wide(),
            );
        }
        let credit = FormGroup::new(tr(bardo, Text::SourceCreditGroup))
            .field(author)
            .field(title)
            .field(address.wide())
            .anchor(TourAnchor::Control(Control::SourceCredit));
        // Of a video at a link a part is watched, not read, and nobody
        // knows how long it is.
        let awaited = self.form.awaited_video().is_some();
        let [part, from, until, hint] = if awaited {
            [
                Text::SourceRangeLink,
                Text::SourceRangeLinkStart,
                Text::SourceRangeLinkEnd,
                Text::SourceRangeLinkHint,
            ]
        } else {
            [
                Text::SourceRangeGroup,
                Text::SourceRangeStart,
                Text::SourceRangeEnd,
                Text::SourceRangeHint,
            ]
        };
        let range = FormGroup::new(tr(bardo, part))
            .field(
                FormField::new(tr(bardo, from), kit::input(&self.range_start))
                    .error(self.error_in(SourceField::Range, bardo))
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, hint),
                        guide::refs::HIGHLIGHTS_RANGE,
                        on_range,
                    )),
            )
            .field(FormField::new(
                tr(bardo, until),
                kit::input(&self.range_end),
            ));
        let notice = self.notice.as_ref().map(|notice| {
            let (tone, text) = match notice {
                Notice::Done(text) => (Tone::Success, *text),
                Notice::Quiet(text) => (Tone::Neutral, *text),
                Notice::Problem(text) => (Tone::Danger, *text),
            };
            kit::said(tone, text, bardo, cx).into_any_element()
        });
        let save = kit::button(
            "save-source",
            tr(bardo, action),
            kit::lead_if(
                changed
                    && (self.form.file().is_some() || awaited)
                    && self.other_link.is_none()
                    && !self.leaving.asks(),
                kit::Lead::Decision,
            ),
        )
        .disabled(self.reading)
        .saves()
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)));
        let bar = kit::save_bar(asks, save, notice, None).into_any_element();
        Some((
            Form {
                heading,
                notices: rights
                    .map(IntoElement::into_any_element)
                    .into_iter()
                    .collect(),
                groups: vec![first, credit, range],
            },
            bar,
        ))
    }
}

#[cfg(test)]
impl HighlightsScreen {
    pub(crate) fn tab_for_tests(&self) -> usize {
        self.tab as usize
    }

    /// Presses the tab at `ix`, as the user does.
    pub(crate) fn press_tab_for_tests(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs = [
            SourceTab::Details,
            SourceTab::Highlights,
            SourceTab::Transcript,
        ];
        self.choose_tab(tabs[ix], window, cx);
    }

    /// Opens the first source with moments suggested, or without any.
    pub(crate) fn open_for_tests(
        &mut self,
        suggested: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = (self.rows.iter())
            .find(|row| (row.suggested > 0) == suggested)
            .map(|row| row.id);
        self.edit(id.expect("a source like it"), window, cx);
    }

    /// Plays the open source from where it is.
    #[cfg(test)]
    pub(crate) fn play_for_tests(&mut self, cx: &mut Context<Self>) {
        self.toggle_playing(cx);
    }

    /// Whether a file was read for the form of a new source (one that does
    /// not exist is refused there), and what the screen says.
    #[cfg(test)]
    pub(crate) fn form_for_tests(&self) -> (bool, Option<Text>) {
        let said = self.notice.as_ref().and_then(|notice| match notice {
            Notice::Problem(text) => Some(*text),
            _ => None,
        });
        (self.form.id().is_none() && self.error.is_some(), said)
    }

    /// How many moments of the source shown wait for a decision.
    pub(crate) fn suggested_for_tests(&self) -> usize {
        self.finding.suggested()
    }

    /// How many of its moments are kept and not a video yet.
    pub(crate) fn kept_for_tests(&self) -> usize {
        self.batch_count()
    }

    /// Whether the form that makes them is open.
    pub(crate) fn asks_batch_for_tests(&self) -> bool {
        self.asks_batch()
    }
}

impl RecordForm for HighlightsScreen {
    type Record = SourceVideoId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<SourceVideoId> {
        self.form.id()
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.changed(cx)
    }

    fn save_held(&self, _: &App) -> Option<Text> {
        None
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Its question or its refusal shows on *Details*.
        self.pick_tab(SourceTab::Details, window, cx);
        self.save(window, cx);
    }

    fn open_record(&mut self, record: SourceVideoId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
    }

    fn show_words(&mut self, cx: &mut Context<Self>) {
        self.tab = SourceTab::Details;
        cx.notify();
    }

    /// What it refuses is a file or a link, said beside *Save*.
    fn to_fix(&self, _: &App) -> Option<kit::LeadTo> {
        None
    }
}

impl Render for HighlightsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.check_files(cx);
        if std::mem::take(&mut self.credit_moved) {
            self.refresh_form(window, cx);
        }
        // A lit control shows on the tab that holds it.
        if let Some(TourAnchor::Control(control)) = self.bardo.read(cx).lit_anchor()
            && let Some(tab) = SourceTab::holding(control)
        {
            self.pick_tab(tab, window, cx);
        }
        let collection = self.collection(cx);
        let tabs = self.source_tabs(cx);
        let tab = tabs.as_ref().map_or(SourceTab::Details, |_| self.tab);
        let mut inspector = match tab {
            SourceTab::Highlights => self.highlights_inspector(window, cx),
            SourceTab::Transcript => self.transcript_inspector(window, cx),
            // A file being lined up takes the form's place.
            SourceTab::Details => match self.match_inspector(window, cx) {
                Some(inspector) => inspector,
                None => match self.form(window, cx) {
                    // The video, then its credit and the part of it to use.
                    Some((form, bar)) => {
                        Inspector::of_form(form, Vec::new(), Some(bar)).second_from(1)
                    }
                    None => Inspector::new(Vec::new()),
                },
            },
        };
        inspector.title = tabs.map(|tabs| {
            let named = kit::form_heading(self.heading(cx), None, cx);
            let title = v_flex().w_full().gap_3().child(named).child(tabs);
            title.into_any_element()
        });
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Highlights, cx);
        header.help.explain(
            tr(bardo, Text::HighlightsHint),
            Some(guide::refs::HIGHLIGHTS_SOURCES),
        );
        header.actions.push(
            Action::on(
                "new-source",
                tr(bardo, Text::SourceNew),
                kit::lead_if(!self.suggestions_wait(), kit::Lead::Create),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    leaving::ask(this, None, Self::start_new, window, cx)
                }),
            )
            .held(self.no_place),
        );
        let mut parts = ScreenParts::new(header);
        if self.no_place && !self.load_failed {
            // With no project open there is no list and nothing beside it.
            let empty =
                empties::no_project(bardo, Destination::Highlights, Text::SourceOpenProject);
            parts.content = vec![empties::page(empty, cx)];
        } else {
            parts.collection = Some(collection);
            inspector.scroll = Some(self.form_scroll.clone());
            parts.inspector = Some(inspector);
            parts.scroll = Some(self.form_scroll.clone());
        }
        parts.overlay = leaving::question(self, cx);
        div()
            .group(DROP_GROUP)
            .relative()
            .size_full()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.dropped(paths, window, cx)
            }))
            .child(layout::screen(parts, cx))
            // Lit while a file is held over the screen.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .invisible()
                    .border_2()
                    .border_color(cx.theme().ring)
                    .bg(cx.theme().ring.opacity(0.08))
                    .group_drag_over::<ExternalPaths>(DROP_GROUP, |style| style.visible()),
            )
    }
}
