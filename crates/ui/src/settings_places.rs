//! Settings as a list of places (issue #906): the places in five groups
//! with a search over their options, beside the place that is open. In a
//! narrow window the list is the page, and a place opens over it with a
//! way back.

use std::rc::Rc;
use std::time::Duration;

use bardo_app::{Destination, SettingsHit, SettingsTab, Step, Text, TourAnchor, step_selection};
use gpui_kit::component::input::{Escape, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, Entity, FocusHandle, KeyDownEvent,
    ScrollHandle, SharedString, Subscription, Task, Window, div, point, px,
};

use super::SettingsScreen;
use crate::appearance::look;
use crate::icons::Lucide;
use crate::kit::{self, TextRoles as _};
use crate::layout;
use crate::parts::{Collection, CollectionKeys, CollectionKind, Header, ListRoom, OnClick, Tile};
use crate::shell::tr;

/// How long what a search led to keeps its ring.
const SOUGHT_FOR: Duration = Duration::from_millis(2500);

/// What the list of places holds of its own.
pub(super) struct Places {
    search: Entity<InputState>,
    /// What the search holds, as last read.
    query: String,
    /// The result the keyboard is on.
    cursor: usize,
    /// Takes ↑/↓ and Enter over the list.
    keys: FocusHandle,
    scroll: ScrollHandle,
    /// The whole screen: what holds the keyboard as a place opens, so Tab
    /// goes on into it.
    pub(super) screen: FocusHandle,
    /// Whether a place is open over the list, where the window has room
    /// for one of the two.
    open: bool,
    /// Lets go of what the last result led to.
    seeking: Option<Task<()>>,
}

impl Places {
    pub(super) fn new(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<SettingsScreen>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &search,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.places.query = input.read(cx).value().to_string();
                    this.places.cursor = 0;
                    this.places.scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                _ => {}
            },
        ));
        Self {
            search,
            query: String::new(),
            cursor: 0,
            keys: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: ScrollHandle::new(),
            screen: cx.focus_handle(),
            open: false,
            seeking: None,
        }
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }
}

/// The icon a place has in the list.
pub(crate) fn icon(tab: SettingsTab) -> Lucide {
    match tab {
        SettingsTab::Appearance => Lucide::Palette,
        SettingsTab::Language => Lucide::Languages,
        SettingsTab::Storage => Lucide::HardDrive,
        SettingsTab::Backup => Lucide::Archive,
        SettingsTab::About => Lucide::Info,
        SettingsTab::Keys => Lucide::KeyRound,
        SettingsTab::Work => Lucide::Bot,
        SettingsTab::Checks => Lucide::ListChecks,
        SettingsTab::Dossier => Lucide::NotebookText,
        SettingsTab::MediaBanks => Lucide::Image,
        SettingsTab::MotionGuides => Lucide::Route,
        SettingsTab::CustomScenes => Lucide::Code,
        SettingsTab::ThreeD => Lucide::Box,
        SettingsTab::Networks => Lucide::Share2,
        SettingsTab::Publishing => Lucide::CalendarClock,
        SettingsTab::Metrics => Lucide::TrendingUp,
        SettingsTab::Project => Lucide::Folder,
    }
}

/// The row of `tab` in the list, whose groups' names are rows too.
fn row_of(tab: SettingsTab) -> usize {
    let mut row = 0;
    let mut group = None;
    for place in SettingsTab::ALL.into_iter() {
        if group.replace(place.group()) != Some(place.group()) {
            row += 1;
        }
        if place == tab {
            break;
        }
        row += 1;
    }
    row
}

impl SettingsScreen {
    pub(super) fn relabel_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = tr(self.bardo.read(cx), Text::SettingsSearch);
        self.places.search.update(cx, |search, cx| {
            search.set_placeholder(placeholder, window, cx)
        });
    }

    /// The list, with the keyboard on it: what a pick of Settings in the
    /// navigation shows. Where the window has room, the place stays open
    /// beside it.
    pub fn open_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.places.open = false;
        self.places.scroll.scroll_to_item(row_of(self.tab));
        self.places.keys.focus(window, cx);
        cx.notify();
    }

    /// Whether the list is all that is on screen: no place was opened over
    /// it, or a tour is showing the list.
    pub(super) fn lists_places(&self, cx: &App) -> bool {
        let shown = || self.bardo.read(cx).lit_anchor() == Some(TourAnchor::Collection);
        !layout::place_beside(cx) && (!self.places.open || shown())
    }

    /// A place is what the screen shows, over the list where the window
    /// has no room for both; the list brings its row into view.
    pub(super) fn open_over_list(&mut self) {
        self.places.open = true;
        if !self.places.searching() {
            self.places.scroll.scroll_to_item(row_of(self.tab));
        }
    }

    /// Opens `tab` from the list, with the keyboard where the place starts
    /// if the list gave way to it.
    fn open_place(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) {
        self.show_tab(tab, cx);
        if !layout::place_beside(cx) {
            self.places.screen.focus(window, cx);
        }
    }

    /// Esc: closes what is open over the place, then the place itself.
    pub(super) fn on_escape(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        if stroke.key != "escape" || stroke.modifiers.modified() {
            return;
        }
        if self.setup.is_some() {
            self.close_setup(cx);
            self.places.screen.focus(window, cx);
        } else if self.close_row(window, cx) {
        } else if !layout::place_beside(cx) && self.places.open {
            self.open_list(window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn hits(&self, cx: &App) -> Vec<SettingsHit> {
        self.bardo.read(cx).find_settings(&self.places.query)
    }

    /// ↑/↓, Home and End: through the results while searching, else through the places.
    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        kit::stepped();
        let to = |at: usize, count: usize| {
            let shown: Vec<usize> = (0..count).collect();
            step_selection(&shown, Some(at), step).unwrap_or(0)
        };
        if self.places.searching() {
            self.places.cursor = to(self.places.cursor, self.hits(cx).len());
            self.places.scroll.scroll_to_item(self.places.cursor);
            cx.notify();
            return;
        }
        let tabs: Vec<SettingsTab> = SettingsTab::ALL.into_iter().collect();
        let at = tabs.iter().position(|tab| *tab == self.tab).unwrap_or(0);
        let tab = tabs[to(at, tabs.len())];
        if tab == self.tab {
            return;
        }
        if self.lists_places(cx) {
            // Only marked: Enter opens it.
            self.tab = tab;
            self.places.scroll.scroll_to_item(row_of(tab));
            cx.notify();
        } else {
            self.show_tab(tab, cx);
        }
    }

    /// Enter in the search or on the list.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.places.searching() {
            if let Some(hit) = self.hits(cx).into_iter().nth(self.places.cursor) {
                self.follow_hit(hit, window, cx);
            }
        } else {
            self.open_place(self.tab, window, cx);
        }
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.places
            .search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.places.query.clear();
        self.places.cursor = 0;
        cx.notify();
    }

    /// Opens the place a result is in, at the option it names.
    pub(super) fn follow_hit(
        &mut self,
        hit: SettingsHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_search(window, cx);
        self.show_tab(hit.tab, cx);
        self.places.screen.focus(window, cx);
        let Some(option) = hit.option else {
            return;
        };
        if hit.tab == SettingsTab::Keys {
            self.open_row_named(&option, window, cx);
        }
        kit::seek(option, cx);
        self.places.seeking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SOUGHT_FOR).await;
            let _ = this.update(cx, |this, cx| {
                this.places.seeking = None;
                kit::stop_seeking(cx);
                cx.notify();
            });
        }));
    }

    fn search_field(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(Step::Previous, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                // Down into the list, or through the results.
                if this.places.searching() {
                    this.step(Step::Next, cx);
                } else {
                    this.places.keys.focus(window, cx);
                }
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if !this.places.query.is_empty() {
                    this.clear_search(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                kit::input(&self.places.search)
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small()),
            )
            .into_any_element()
    }

    /// The places by group, or what the search found.
    pub(super) fn places_list(&self, cx: &mut Context<Self>) -> Collection {
        let mut list = Collection::new(CollectionKind::List, "settings-places");
        list.room = if layout::place_beside(cx) {
            ListRoom::Names
        } else {
            ListRoom::Page
        };
        list.controls = vec![self.search_field(cx)];
        let this = cx.entity().downgrade();
        list.keys = Some(CollectionKeys {
            focus: self.places.keys.clone(),
            on_step: {
                let this = this.clone();
                Rc::new(move |step: Step, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.step(step, cx));
                })
            },
            on_enter: Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| this.enter(window, cx));
            })),
            hint: None,
            scroll: Some(self.places.scroll.clone()),
            ringed: None,
            across: false,
            on_space: None,
        });
        if self.places.searching() {
            self.list_hits(&mut list, cx);
            return list;
        }
        let bardo = self.bardo.read(cx);
        let mut group = None;
        for tab in SettingsTab::ALL.into_iter() {
            let mut tile = Tile::new(
                ElementId::Name(format!("settings-place-{}", tab.code()).into()),
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_place(tab, window, cx);
                })),
            );
            if group.replace(tab.group()) != Some(tab.group()) {
                tile.group = Some(tr(bardo, tab.group().label()));
            }
            tile.icon = Some(icon(tab));
            tile.title = Some(tr(bardo, tab.label()));
            tile.selected = tab == self.tab;
            list.tiles.push(tile);
        }
        list
    }

    fn list_hits(&self, list: &mut Collection, cx: &mut Context<Self>) {
        let hits = self.hits(cx);
        let bardo = self.bardo.read(cx);
        if hits.is_empty() {
            list.empty = Some(
                div()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(SharedString::from(bardo.text_with(
                        Text::SettingsSearchNothing,
                        &[("query", self.places.query.trim())],
                    )))
                    .into_any_element(),
            );
        }
        for (ix, hit) in hits.into_iter().enumerate() {
            let group = bardo.text(hit.tab.group().label());
            let place = bardo.text(hit.tab.label());
            let (title, text) = match &hit.option {
                Some(option) => (option.clone(), format!("{group}{}{place}", kit::SEPARATOR)),
                None => (place.into_owned(), group.into_owned()),
            };
            let icon = icon(hit.tab);
            let on_click: OnClick =
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.follow_hit(hit.clone(), window, cx);
                }));
            let mut tile = Tile::new(("settings-hit", ix), on_click);
            tile.icon = Some(icon);
            tile.title = Some(title.into());
            tile.text = Some(text.into());
            tile.selected = ix == self.places.cursor;
            list.tiles.push(tile);
        }
    }

    /// The header: Settings alone over the list; over a place, its name
    /// after its group's, or after the way back to the list.
    pub(super) fn header(&self, cx: &mut Context<Self>) -> Header {
        let bardo = self.bardo.read(cx);
        let settings = tr(bardo, Text::DestinationName(Destination::Settings));
        if self.lists_places(cx) {
            return Header::new(settings);
        }
        let place = tr(bardo, self.tab.label());
        let mut header = Header::new(place.clone());
        if layout::place_beside(cx) {
            // A group named as its place is said once.
            let group = Some(tr(bardo, self.tab.group().label())).filter(|group| *group != place);
            header.trail = std::iter::once(settings)
                .chain(group)
                .map(IntoElement::into_any_element)
                .collect();
        } else {
            // An arrow alone, as in a video: the title has the room (#970).
            header.back = Some(
                kit::icon_line_start(
                    kit::icon_button(
                        "settings-back",
                        IconName::ChevronLeft,
                        settings,
                        kit::Rank::Quiet,
                    )
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.open_list(window, cx)),
                    ),
                )
                .into_any_element(),
            );
        }
        header
    }

    /// At its top, when another place comes on screen.
    pub(super) fn to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// The control a tour or a pointer lights.
    pub(super) fn lit(&self, cx: &App) -> Option<bardo_app::Control> {
        match self.bardo.read(cx).lit_anchor() {
            Some(TourAnchor::Control(control)) => Some(control),
            _ => None,
        }
    }
}
