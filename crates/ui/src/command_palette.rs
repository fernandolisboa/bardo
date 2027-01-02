//! *Search or go to…* (issue #407): the field in the title bar's centre,
//! also on Ctrl+K, and the list it opens under the bar, built on the
//! component library's command list.
//!
//! What it lists is `bardo_app`'s ([`Bardo::command_list`]): this file
//! draws the rows, keeps the keyboard, and runs the row picked. It tells
//! the shell where to go ([`PaletteEvent`]) and runs the rest itself: an
//! Appearance choice through the same pieces the Appearance panel uses,
//! and a screen's action as a click on the screen's own control, so the
//! screen asks what it always asks before anything is paid.
//!
//! The screen's actions reach it as data. Every screen is drawn from its
//! parts by [`crate::layout::screen`], which hands the header's and the
//! toolbar's actions to [`offer`] frame by frame; the palette reads the
//! last frame drawn when it opens, when its query changes and again
//! before it clicks, so an action that left the screen or stopped being
//! possible while the list was open is not run.

use std::cell::RefCell;

use bardo_app::bardo_domain::ThemeMode;
use bardo_app::{
    Bardo, CommandGround, CommandList, CommandRow, CommandTarget, Control, Destination, GuidePlace,
    ScreenCommand, Text, TourAnchor,
};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{Disableable as _, Icon, IconName, IndexPath, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, KeyBinding,
    KeyDownEvent, MouseButton, Pixels, Point, SharedString, Subscription, Window, actions, canvas,
    deferred, div, fill, relative,
};

use crate::appearance::{self, look};
use crate::appearance_choices;
use crate::icons::{self, Lucide};
use crate::kit::{self, TextRoles as _};
use crate::parts::{OnClick, OnKey, ScreenParts};
use crate::shell::tr;

actions!(command_palette, [OpenPalette]);

/// Ctrl+K, on every screen and over the editor.
pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("ctrl-k", OpenPalette, None)]);
}

/// The field's width in the title bar, and the least it shrinks to
/// before the window is narrow enough for its icon alone, in px at 100%.
const FIELD_WIDTH: f32 = 340.;
const FIELD_MIN_WIDTH: f32 = 160.;
/// How much sooner than its neighbours the field gives up width: it is
/// at its least before the project's name is cut short.
const FIELD_SHRINK: f32 = 100.;
/// The list's width and the most its rows take in height, in px at 100%.
const WIDTH: f32 = 560.;
const LIST_HEIGHT: f32 = 372.;
/// The most of a row its detail takes when the label gives way to it.
const DETAIL_MOST: f32 = 0.6;
/// Over the screens' own popovers (the library draws those at 100),
/// under a tooltip.
const PRIORITY: usize = 150;

/// The icons of the rows that are no place: an action with none of its own
/// on a screen the catalog has not, a project, no project, an Appearance
/// choice and a question.
#[cfg(test)]
pub(crate) const ICONS: [Lucide; 5] = [ACTION, PROJECT, NO_PROJECT, APPEARANCE, ASK];
const ACTION: Lucide = Lucide::Circle;
const PROJECT: Lucide = Lucide::Folder;
const NO_PROJECT: Lucide = Lucide::Inbox;
const APPEARANCE: Lucide = Lucide::Contrast;
const ASK: Lucide = Lucide::CircleQuestionMark;

/// What an offered action runs.
#[derive(Clone)]
enum Run {
    /// A button of the header or of the toolbar.
    Click(OnClick),
    /// A row of the header's *more* menu.
    Row(OnKey),
}

/// An action the screen on display offers.
#[derive(Clone)]
struct Offer {
    label: SharedString,
    icon: Option<Icon>,
    estimate: Option<SharedString>,
    paid: bool,
    /// A row of the header's *more* menu.
    in_menu: bool,
    disabled: Option<SharedString>,
    run: Run,
}

thread_local! {
    /// The actions of the frame being drawn. Bardo has one window, drawn
    /// on this thread.
    static OFFERED: RefCell<Vec<Offer>> = const { RefCell::new(Vec::new()) };
}

/// Starts a frame: the screen about to be drawn offers its own actions.
pub(crate) fn begin_frame() {
    OFFERED.with_borrow_mut(Vec::clear);
}

/// Takes the actions `parts` gives as data: the header's buttons, the
/// rows of its *more* menu and the toolbar's buttons. One held back by
/// what is on screen (an open dialog) is left out.
pub(crate) fn offer(parts: &ScreenParts) {
    let buttons = parts
        .header
        .actions
        .iter()
        .chain(parts.tools.iter().flat_map(|tools| tools.actions.iter()))
        .filter(|action| !action.held)
        .map(|action| Offer {
            label: action.label.clone(),
            icon: action.icon.clone(),
            estimate: action.price.as_ref().map(crate::parts::Price::whole),
            paid: action
                .price
                .as_ref()
                .is_some_and(crate::parts::Price::spends),
            in_menu: false,
            disabled: action.disabled.clone(),
            run: Run::Click(action.on_click.clone()),
        });
    let rows = parts
        .header
        .more
        .iter()
        .flat_map(|more| more.items.iter())
        .map(|item| Offer {
            label: item.label.clone(),
            icon: item.icon.clone().map(Icon::new),
            estimate: None,
            paid: false,
            in_menu: true,
            disabled: item.disabled.clone(),
            run: Run::Row(item.on_click.clone()),
        });
    let offered: Vec<Offer> = buttons.chain(rows).collect();
    OFFERED.with_borrow_mut(|all| all.extend(offered));
}

/// Where the action listed at `ix` is among the actions offered `now`,
/// each a label and whether it can run. It is the one at the same
/// position when that one still has its label, and then only if it can
/// run; when the screen's actions moved, the one with that label, if
/// exactly one has it and it can run. Never another action.
fn offered_now<L: PartialEq>(listed: &[(L, bool)], ix: usize, now: &[(L, bool)]) -> Option<usize> {
    let (label, _) = listed.get(ix)?;
    if let Some((same, runs)) = now.get(ix)
        && same == label
    {
        return runs.then_some(ix);
    }
    let mut named = now
        .iter()
        .enumerate()
        .filter(|(_, (other, _))| other == label);
    let (at, (_, runs)) = named.next()?;
    (named.next().is_none() && *runs).then_some(at)
}

/// Runs `then` once the frame after this one is drawn: a frame's own
/// callbacks run before it draws.
pub(crate) fn after_draw(window: &mut Window, then: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(move |window, _| window.on_next_frame(then));
}

/// The actions of the last frame drawn. Read between frames (as a key or
/// a click is handled), when that frame is whole.
fn offered() -> Vec<Offer> {
    OFFERED.with_borrow(Clone::clone)
}

/// What the shell does for the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteEvent {
    /// The field was clicked: the shell opens the list with where the
    /// user is.
    Asked,
    /// A row the shell runs: a place, a video, the Appearance panel, Ask
    /// Bardo, a guide section, another project or *No project*.
    Run(CommandTarget),
}

/// Where the user is, as the shell knows it; the palette adds the
/// screen's actions and the mode showing.
#[derive(Debug, Clone, Default)]
pub struct Where {
    pub place: Option<bardo_app::GuidePlace>,
    pub video: Option<bardo_app::bardo_domain::VideoProjectId>,
    pub stages: Vec<bardo_app::StageOffered>,
    pub over_editor: bool,
}

/// The field of the title bar and the list it opens.
pub struct CommandPalette {
    bardo: Entity<Bardo>,
    state: Entity<CommandState>,
    open: bool,
    place: Where,
    /// What the list holds, and the actions its *On this screen* rows
    /// name, as they were offered when it was made.
    list: CommandList,
    offers: Vec<Offer>,
    /// Where the keyboard was before the list opened.
    back: Option<FocusHandle>,
    /// The row picked could not run.
    problem: Option<Text>,
    over_editor: bool,
    /// Something was typed and the first row is not lit yet: which time it
    /// was, so an older lighting does not answer for a newer list.
    settling: Option<usize>,
    typings: usize,
    /// Where the pointer was when the first row was last lit, until a key
    /// moves the light: a row drawn under a pointer at rest is not picked.
    resting: Option<Point<Pixels>>,
    /// Holds the list and its field: the keyboard gone out of it (to a
    /// panel of the title bar, by Tab) closes the list, which has
    /// nothing left to listen with.
    within: FocusHandle,
    _left: Subscription,
    _keys: Subscription,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl CommandPalette {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        let within = cx.focus_handle();
        let left = cx.on_focus_out(&within, window, |this, _, _, cx| this.dismiss(cx));
        // Before the list's own keys, which no listener here hears.
        let this = cx.entity().downgrade();
        let keys = cx.intercept_keystrokes(move |event, _, cx| {
            if matches!(event.keystroke.key.as_str(), "up" | "down") {
                let _ = this.update(cx, |this, _| this.resting = None);
            }
        });
        Self {
            bardo,
            state,
            open: false,
            place: Where::default(),
            list: CommandList::default(),
            offers: Vec::new(),
            back: None,
            problem: None,
            over_editor: false,
            settling: None,
            typings: 0,
            resting: None,
            within,
            _left: left,
            _keys: keys,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> Option<String> {
        self.open.then(|| self.state.read(cx).query(cx).to_string())
    }

    /// Whether the editor is what the window shows: the title bar wears
    /// its palette there.
    pub fn set_over_editor(&mut self, over: bool, cx: &mut Context<Self>) {
        if self.over_editor != over {
            self.over_editor = over;
            cx.notify();
        }
    }

    /// Opens the list from `place`, the keyboard in its field; open
    /// already, it closes, as a second Ctrl+K does.
    pub fn toggle(&mut self, place: Where, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(window, cx);
            return;
        }
        self.back = window.focused(cx);
        self.place = place;
        self.open = true;
        self.problem = None;
        self.settling = None;
        self.resting = Some(window.mouse_position());
        // A list of its own each time: nothing typed, the first row lit,
        // scrolled to the top.
        self.state = cx.new(|cx| CommandState::new(window, cx));
        self.state.update(cx, |state, cx| state.focus(window, cx));
        self.refresh(window, cx);
        cx.notify();
    }

    /// Closes the list and leaves the keyboard where it is: the Guide, a
    /// tour or Ask Bardo was asked for over it.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.back = None;
        self.problem = None;
        self.list = CommandList::default();
        self.offers.clear();
        cx.notify();
    }

    /// Lights the first row that can run, once the list for what was
    /// just typed is drawn: the library keeps the lit row's position
    /// from the list before, which may be a lower one.
    fn light_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typings += 1;
        let typing = self.typings;
        self.settling = Some(typing);
        self.resting = Some(window.mouse_position());
        let this = cx.entity().downgrade();
        after_draw(window, move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                if this.settling != Some(typing) {
                    return;
                }
                this.settling = None;
                let first = this.first();
                this.state.update(cx, |state, cx| {
                    state.set_selected_index(first, window, cx);
                });
            });
        });
    }

    /// Puts the light back on the first row when the one just lit only
    /// came to be under a pointer at rest: Enter would run it instead of
    /// what was typed for.
    fn keep_first(&mut self, lit: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.first();
        if self.resting == Some(window.mouse_position()) && first != Some(lit) {
            self.state.update(cx, |state, cx| {
                state.set_selected_index(first, window, cx);
            });
        }
    }

    /// Where the row Enter runs until another is picked is.
    fn first(&self) -> Option<IndexPath> {
        let (section, row) = self.list.lit()?;
        Some(IndexPath::default().section(section).row(row))
    }

    /// Runs what was confirmed. Enter pressed right after a letter comes
    /// before the first row is lit, while the library still holds the
    /// position of the list before: the first row is what it meant. A
    /// click says which row by itself, however soon it comes.
    fn confirm(&mut self, path: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let path = match self.settling {
            Some(_) if window.last_input_was_keyboard() => self.first(),
            _ => Some(path),
        };
        if let Some(path) = path {
            self.run(path, window, cx);
        }
    }

    /// The row lit now.
    #[cfg(test)]
    pub fn lit(&self, cx: &App) -> Option<CommandRow> {
        let at = self.state.read(cx).selected_index()?;
        self.list.get(at.section, at.row).cloned()
    }

    /// Gives every row listed the name `label`.
    #[cfg(test)]
    pub fn name_rows(&mut self, label: &str, cx: &mut Context<Self>) {
        for row in self
            .list
            .sections
            .iter_mut()
            .flat_map(|held| &mut held.rows)
        {
            row.label = label.into();
        }
        cx.notify();
    }

    /// Closes the list and gives the keyboard back to where it was.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.problem = None;
        self.list = CommandList::default();
        self.offers.clear();
        if let Some(back) = self.back.take() {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    /// Closes the list with nothing given back: for the showcase walk,
    /// which moves on to another place.
    #[cfg(any(test, feature = "showcase"))]
    pub fn put_away(&mut self, cx: &mut Context<Self>) {
        self.dismiss(cx);
    }

    /// The list for what is typed now, from the screen as last drawn.
    fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.offers = offered();
        let ground = CommandGround {
            place: self.place.place,
            video: self.place.video,
            stages: self.place.stages.clone(),
            over_editor: self.place.over_editor,
            mode: self.mode_showing(window, cx),
            actions: self
                .offers
                .iter()
                .map(|offer| ScreenCommand {
                    label: offer.label.to_string(),
                    estimate: offer.estimate.as_ref().map(ToString::to_string),
                    paid: offer.paid,
                    in_menu: offer.in_menu,
                    disabled: offer.disabled.as_ref().map(ToString::to_string),
                })
                .collect(),
        };
        let typed = self.state.read(cx).query(cx);
        self.list = match self.bardo.read(cx).command_list(&typed, &ground) {
            Ok(list) => list,
            Err(error) => {
                tracing::warn!("could not list the commands: {error}");
                CommandList::default()
            }
        };
        cx.notify();
    }

    /// The mode on screen: the chosen one, or Windows' under *Windows*.
    fn mode_showing(&self, window: &Window, cx: &App) -> ThemeMode {
        self.bardo
            .read(cx)
            .ui_theme()
            .showing(appearance::system_mode(window))
    }

    /// Runs the row at `path`, as Enter or a click on it does.
    fn run(&mut self, path: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.list.get(path.section, path.row).cloned() else {
            return;
        };
        if !self.open || row.blocked.is_some() {
            return;
        }
        self.problem = None;
        let bardo = self.bardo.clone();
        let saved = |saved: Result<(), Text>| saved.err();
        let failed = match row.target {
            CommandTarget::Screen(ix) => {
                let Some(run) = self.still_offered(ix) else {
                    // The screen moved on under the list: what it offers
                    // now, and nothing run.
                    self.problem = Some(Text::CommandNotDone);
                    self.refresh(window, cx);
                    return;
                };
                self.close(window, cx);
                // The screen's own click, after the palette let go.
                window.defer(cx, move |window, cx| match &run {
                    Run::Click(click) => click(&ClickEvent::default(), window, cx),
                    Run::Row(row) => row(window, cx),
                });
                return;
            }
            CommandTarget::Style(style) => saved(appearance_choices::set_style(&bardo, style, cx)),
            CommandTarget::Mode(mode) => {
                saved(appearance_choices::set_mode(&bardo, mode, window, cx))
            }
            CommandTarget::Theme(theme) => saved(appearance_choices::set_theme_of_mode(
                &bardo, theme, window, cx,
            )),
            CommandTarget::Accent(accent) => {
                saved(appearance_choices::set_accent(&bardo, accent, window, cx))
            }
            CommandTarget::Size(size) => {
                saved(appearance_choices::set_size(&bardo, size, window, cx))
            }
            CommandTarget::Density(density) => {
                saved(appearance_choices::set_density(&bardo, density, window, cx))
            }
            target @ (CommandTarget::Place(_)
            | CommandTarget::Entry(_)
            | CommandTarget::Video(_)
            | CommandTarget::Idea(_)
            | CommandTarget::Project(_)
            | CommandTarget::NoProject
            | CommandTarget::AppearancePanel
            | CommandTarget::Ask(_)
            | CommandTarget::Guide { .. }) => {
                self.close(window, cx);
                cx.emit(PaletteEvent::Run(target));
                return;
            }
        };
        match failed {
            Some(problem) => {
                self.problem = Some(problem);
                cx.notify();
            }
            None => self.close(window, cx),
        }
    }

    /// What the action listed at `ix` runs, when the screen as last drawn
    /// still offers it and it can run.
    fn still_offered(&self, ix: usize) -> Option<Run> {
        let now = offered();
        let known = |offers: &[Offer]| -> Vec<(SharedString, bool)> {
            offers
                .iter()
                .map(|offer| (offer.label.clone(), offer.disabled.is_none()))
                .collect()
        };
        let at = offered_now(&known(&self.offers), ix, &known(&now))?;
        Some(now[at].run.clone())
    }

    /// The icon of `row`: a place's is the navigation's, and an action's
    /// its button's, or its screen's when the button has none.
    fn icon(&self, row: &CommandRow) -> Icon {
        let place = |place| match place {
            GuidePlace::Screen(screen) => icons::destination(screen),
            GuidePlace::Stage(_) => icons::destination(Destination::Videos),
            GuidePlace::Settings(tab) => crate::settings::place_icon(tab),
            GuidePlace::Library(tab) => icons::destination(tab.place()),
        };
        let icon = match &row.target {
            CommandTarget::Screen(ix) => {
                let own = self.offers.get(*ix).and_then(|offer| offer.icon.clone());
                if let Some(own) = own {
                    return own;
                }
                self.place.place.map_or(ACTION, place)
            }
            CommandTarget::Place(at) => place(*at),
            CommandTarget::Entry(entry) => icons::entry(entry.places()[0]),
            CommandTarget::Idea(_) => icons::destination(Destination::Themes),
            CommandTarget::Video(_) => icons::destination(Destination::Videos),
            CommandTarget::Project(_) => PROJECT,
            CommandTarget::NoProject => NO_PROJECT,
            CommandTarget::AppearancePanel
            | CommandTarget::Style(_)
            | CommandTarget::Mode(_)
            | CommandTarget::Theme(_)
            | CommandTarget::Accent(_)
            | CommandTarget::Density(_)
            | CommandTarget::Size(_) => APPEARANCE,
            CommandTarget::Ask(_) => ASK,
            CommandTarget::Guide { .. } => icons::destination(Destination::Guide),
        };
        Icon::new(icon)
    }

    /// The field: a search icon, *Search or go to…* and the keys; the
    /// icon alone in a window too narrow for the words.
    fn field(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let name = tr(bardo, Text::CommandSearch);
        let tip = tr(bardo, Text::CommandSearchTip);
        // Over the editor the title bar wears the editor's palette.
        let colors = if self.over_editor {
            crate::title_bar::Colors::editor(cx)
        } else {
            crate::title_bar::Colors::interface(cx)
        };
        let ask = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PaletteEvent::Asked));
        if narrow {
            return div()
                .id("command-field-tip")
                .flex_none()
                .child(
                    kit::button_holding("command-field", name, kit::Rank::Quiet)
                        .child(
                            Icon::new(IconName::Search)
                                .size(kit::scaled(14.))
                                .text_color(colors.text),
                        )
                        .on_click(ask),
                )
                .when(!self.open, |boxed| boxed.tooltip(kit::tip(tip)))
                .into_any_element();
        }
        let corner = kit::control_radius(&look(cx).tokens);
        kit::press_on(h_flex(), "command-field", name.clone())
            .ringed(colors.ring, corner)
            .w_full()
            .h(kit::scaled(24.))
            .px_2()
            .gap(kit::scaled(6.))
            .items_center()
            .rounded(corner)
            .border(colors.border_width)
            .border_color(colors.border)
            .text_color(colors.text2)
            .cursor_pointer()
            .hover(move |field| field.bg(colors.hover).text_color(colors.text))
            .when(self.open, |field| {
                field.bg(colors.hover).text_color(colors.text)
            })
            .child(
                Icon::new(IconName::Search)
                    .size(kit::scaled(14.))
                    .flex_none(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_caption()
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .px(kit::scaled(4.))
                    .rounded(kit::fixed(4.))
                    .border(colors.border_width)
                    .border_color(colors.border)
                    .text_caption()
                    .child("Ctrl+K"),
            )
            .on_click(ask)
            .into_any_element()
    }

    /// The list under the title bar, over everything the screen shows;
    /// `None` while it is closed. A press outside it closes it.
    pub fn layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.open {
            return None;
        }
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let this = cx.entity().downgrade();
        let on_query = this.clone();
        let on_select = this.clone();
        let on_confirm = this.clone();
        let on_cancel = this.clone();
        let empty = tr(bardo, Text::CommandEmpty);
        let mut command = Command::new(&self.state)
            .filterable(false)
            .bordered(false)
            .placeholder(tr(bardo, Text::CommandSearch))
            .max_h(kit::scaled(LIST_HEIGHT))
            .on_query(move |_, window, cx| {
                let _ = on_query.update(cx, |this, cx| {
                    this.problem = None;
                    this.refresh(window, cx);
                    this.light_first(window, cx);
                });
            })
            .on_select(move |path, window, cx| {
                let _ = on_select.update(cx, |this, cx| this.keep_first(path, window, cx));
            })
            .on_confirm(move |path, window, cx| {
                let _ = on_confirm.update(cx, |this, cx| this.confirm(path, window, cx));
            })
            .on_cancel(move |window, cx| {
                let _ = on_cancel.update(cx, |this, cx| this.close(window, cx));
            })
            .empty(move |_, _, cx| {
                div()
                    .w_full()
                    .p_4()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(empty.clone())
            });
        for (at, section) in self.list.sections.iter().enumerate() {
            command = command.group(
                CommandGroup::new()
                    .label(tr(bardo, Text::CommandGroupName(section.group)))
                    .items(section.rows.iter().enumerate().map(|(ix, row)| {
                        let path = IndexPath::default().section(at).row(ix);
                        item(row, self.icon(row), self.state.clone(), path)
                    })),
            );
        }
        let keys = tr(bardo, Text::CommandKeys);
        let problem = self.problem.map(|problem| tr(bardo, problem));
        let close = cx.listener(|this, _, window, cx| this.close(window, cx));
        let panel = kit::overlay(cx)
            .id("command-palette")
            .track_focus(&self.within)
            .w(kit::scaled(WIDTH))
            .max_w_full()
            .overflow_hidden()
            .occlude()
            // A press inside is the list's own.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(
                cx.listener(|this, event: &gpui_kit::ScrollWheelEvent, _, _| {
                    // A turn of nothing only closes a tooltip.
                    let turned = event.delta.pixel_delta(kit::fixed(1.));
                    if turned != gpui_kit::Point::default() {
                        this.resting = None;
                    }
                }),
            )
            // Esc closes the list and nothing under it.
            .on_key_down(|event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                }
            })
            .child(kit::over_the_text_floor(command, cx))
            .children(
                problem.map(|problem| div().px_3().pb_2().child(kit::field_error(problem, cx))),
            )
            .child(
                div()
                    .px_3()
                    .py(kit::scaled(6.))
                    .border_t(t.border_width)
                    .border_color(t.border)
                    .text_caption()
                    .text_color(t.text2)
                    .child(keys),
            );
        let layer = div()
            .id("command-palette-layer")
            .absolute()
            .top(crate::title_bar::height())
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .justify_center()
            .items_start()
            .px_4()
            .pt(kit::scaled(6.))
            .occlude()
            .on_mouse_down(MouseButton::Left, close)
            .child(panel);
        Some(deferred(layer).with_priority(PRIORITY).into_any_element())
    }
}

/// A row: its icon, its label, the check of a choice in use, and beside or under
/// it what says more (an estimate, a channel, why it cannot run). The one
/// of `list` lit at `path` has a mark at its start.
fn item(row: &CommandRow, icon: Icon, list: Entity<CommandState>, path: IndexPath) -> CommandItem {
    let label = SharedString::from(row.label.clone());
    let detail = row.detail.clone().map(SharedString::from);
    let whole = row.detail_whole;
    let blocked = row.blocked.clone().map(SharedString::from);
    let checked = row.checked;
    let disabled = blocked.is_some();
    CommandItem::new()
        .label(label.clone())
        .disabled(disabled)
        .child(move |window, cx| {
            let t = look(cx).tokens;
            let first = h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(kit::row_name(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .truncate()
                        .text_body()
                        .child(label.clone()),
                    label.clone(),
                ))
                .children(detail.clone().map(|detail| {
                    div()
                        .map(|beside| match whole {
                            true => beside
                                .debug_selector(|| "command-whole-detail".into())
                                .flex_none()
                                .max_w(relative(DETAIL_MOST)),
                            false => beside.flex_1().min_w_0(),
                        })
                        .truncate()
                        .text_caption()
                        .text_color(t.text2)
                        .child(detail)
                }))
                .when(checked, |first| {
                    first.child(
                        Icon::new(IconName::Check)
                            .size(kit::scaled(14.))
                            .flex_none()
                            .ml_auto(),
                    )
                });
            let words = v_flex()
                .flex_1()
                .min_w_0()
                .child(first)
                .children(blocked.clone().map(|reason| {
                    div()
                        .w_full()
                        .text_caption()
                        .text_color(t.text2)
                        .child(reason)
                }));
            let list = list.clone();
            // The icon stands by the name, whatever is said under it.
            h_flex()
                .relative()
                .flex_1()
                .min_w_0()
                .gap_2()
                .items_start()
                .child(
                    h_flex()
                        .flex_none()
                        .h(window.line_height())
                        .child(icon.clone().size(kit::scaled(16.)).text_color(t.text2)),
                )
                .child(words)
                .child(lit_mark(list, path))
        })
}

/// The bar at the start of the lit row, in the focus's color: the ground
/// the library gives the row is a shade off the list's in most themes, and
/// the keyboard has no other sign (#940). The row is drawn from inside
/// `list`, so which one is lit is asked as it is painted.
fn lit_mark(list: Entity<CommandState>, path: IndexPath) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if list.read(cx).selected_index() != Some(path) {
                return;
            }
            #[cfg(test)]
            LIT_MARKS.with_borrow_mut(|marks| marks.push(bounds));
            let t = look(cx).tokens;
            window.paint_quad(fill(bounds, t.focus).corner_radii(bounds.size.width / 2.));
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    // In the room the library leaves before the row's icon.
    .left(-kit::scaled(6.))
    .w(kit::scaled(3.))
}

#[cfg(test)]
thread_local! {
    /// The marks painted since the last time a test took them.
    static LIT_MARKS: RefCell<Vec<gpui_kit::Bounds<gpui_kit::Pixels>>> =
        const { RefCell::new(Vec::new()) };
}

/// Where the marks painted since the last call are.
#[cfg(test)]
pub(crate) fn take_lit_marks() -> Vec<gpui_kit::Bounds<gpui_kit::Pixels>> {
    LIT_MARKS.with_borrow_mut(std::mem::take)
}

impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Under 960 px of window the field shows its icon only.
        let narrow = !crate::layout::window_class(cx).navigation_whole();
        let field = kit::anchor(
            TourAnchor::Control(Control::SearchField),
            self.field(narrow, cx),
        );
        if narrow {
            return field.flex_none();
        }
        // The field narrows in a window short of room, never under what
        // its words need.
        field
            .w(kit::scaled(FIELD_WIDTH))
            .min_w(kit::scaled(FIELD_MIN_WIDTH))
            .flex_shrink(FIELD_SHRINK)
    }
}

#[cfg(test)]
mod tests {
    use super::offered_now;

    const RUNS: bool = true;
    const BLOCKED: bool = false;

    #[test]
    fn an_action_still_in_its_place_is_the_one_run() {
        let listed = [("Draw", RUNS), ("Export", RUNS)];
        assert_eq!(offered_now(&listed, 1, &listed), Some(1));
    }

    #[test]
    fn an_action_that_can_no_longer_run_is_not_run() {
        let listed = [("Draw", RUNS), ("Export", RUNS)];
        let now = [("Draw", BLOCKED), ("Export", RUNS)];
        assert_eq!(offered_now(&listed, 0, &now), None);
        // Not even when another control has its label.
        let now = [("Draw", BLOCKED), ("Draw", RUNS)];
        assert_eq!(offered_now(&listed, 0, &now), None);
    }

    #[test]
    fn an_action_that_moved_is_found_by_its_label() {
        let listed = [("Draw", RUNS), ("Export", RUNS)];
        let now = [("Plan again", RUNS), ("Draw", RUNS), ("Export", RUNS)];
        assert_eq!(offered_now(&listed, 0, &now), Some(1));
        assert_eq!(offered_now(&listed, 1, &now), Some(2));
        let now = [("Plan again", RUNS), ("Draw", BLOCKED)];
        assert_eq!(offered_now(&listed, 0, &now), None);
    }

    #[test]
    fn an_action_gone_or_named_twice_elsewhere_runs_nothing() {
        let listed = [("Draw", RUNS), ("Export", RUNS)];
        assert_eq!(offered_now(&listed, 0, &[("Export", RUNS)]), None);
        assert_eq!(offered_now(&listed, 1, &[]), None);
        assert_eq!(offered_now(&listed, 5, &listed), None);
        let now = [("Plan again", RUNS), ("Draw", RUNS), ("Draw", RUNS)];
        assert_eq!(offered_now(&listed, 0, &now), None);
    }
}
