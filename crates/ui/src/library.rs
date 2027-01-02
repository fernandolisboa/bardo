//! What the Narrators, Products and Templates screens share as library
//! screens (#339): each shows the open project's items (with the global
//! ones it uses, tagged *Global*) on its project entry, or the global
//! library's on the Global library's tab. Editing a used global item lists
//! its uses before saving; *Bring into the project* copies a global item
//! into the open project under a name the user may change. Rules live in
//! `bardo_app`; this file holds the pieces the screens draw alike.

use bardo_app::bardo_domain::{LibraryItem, ProjectId};
use bardo_app::{BarSaid, Bardo, LibraryUse, MainSave, Text};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, ElementId, Entity, SharedString, Window, div};

use crate::appearance::look;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// Whose items a library screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryScope {
    /// The open project's own, with the global ones it uses.
    Project,
    /// The global library's, on its tab.
    Global,
}

impl LibraryScope {
    /// The owner the screen lists and creates in (`None`: the global
    /// library), and whether a project scope has no project open.
    pub fn owner(self, bardo: &Bardo) -> (Option<ProjectId>, bool) {
        match self {
            LibraryScope::Global => (None, false),
            LibraryScope::Project => {
                let open = bardo
                    .open_project()
                    .ok()
                    .flatten()
                    .map(|project| project.id);
                (open, open.is_none())
            }
        }
    }
}

/// Asks the shell to show an item on the Global library's tab: one just
/// created there from a project entry with no project open (#411).
pub struct ShowGlobal(pub LibraryItem);

/// A section of an item's screen (its look, poses, sheet, pictures) began
/// an action: what the screen last said goes, as with one of its own
/// (#1078).
pub struct Began;

/// What the last action said, for the bar of a form ([`kit::record_bar`]).
pub fn bar_said(tone: Tone, text: impl Into<SharedString>, cx: &App) -> (BarSaid, AnyElement) {
    let how = match tone {
        Tone::Danger => BarSaid::Failed,
        _ => BarSaid::Done,
    };
    (how, kit::notice(tone, text, cx).into_any_element())
}

/// [`bar_said`] for a save that was refused, with the way out of it.
#[track_caller]
pub fn bar_refused(text: Text, bardo: &Bardo, cx: &App) -> (BarSaid, AnyElement) {
    let said = kit::said(Tone::Danger, text, bardo, cx);
    (BarSaid::Failed, said.into_any_element())
}

/// At the top of a form whose main button creates in the global library
/// because no project is open: where it goes, and how to create it in a
/// project instead (#464).
pub fn main_save_notice(bardo: &Bardo, main: MainSave, cx: &App) -> Option<AnyElement> {
    main.notice()
        .map(|text| kit::said(Tone::Info, text, bardo, cx).into_any_element())
}

/// The open project's id and name, when one is open: where *Bring into
/// the project* copies to.
pub fn open_project(bardo: &Bardo) -> Option<(ProjectId, String)> {
    bardo
        .open_project()
        .ok()
        .flatten()
        .map(|project| (project.id, project.details.name().to_owned()))
}

/// One use as a line: `Project › Channel`, or `Project › Channel › Video`.
pub fn use_line(item: &LibraryUse) -> SharedString {
    SharedString::from(format!("• {}", item.line()))
}

/// The *Global* tag a project's list shows on a global item.
pub fn global_tag(bardo: &Bardo, cx: &App) -> AnyElement {
    kit::chip_with(
        Tone::Info,
        IconName::Globe,
        tr(bardo, Text::LibraryGlobalTag),
        cx,
    )
    .into_any_element()
}

/// A row's `words` with *Global* after them, where another chip took the
/// place of [`global_tag`].
pub fn with_global(bardo: &Bardo, words: &str) -> String {
    format!("{words} · {}", bardo.text(Text::LibraryGlobalTag))
}

/// The card that lists where a global item is used before a save goes
/// through, with *Save anyway* and *Cancel*.
pub fn confirm_uses<T: 'static>(
    id: &'static str,
    bardo: &Entity<Bardo>,
    (title, lines): (SharedString, Vec<SharedString>),
    on_confirm: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    on_cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> AnyElement {
    let warning = look(cx).tokens.warning;
    let (save, cancel) = {
        let bardo = bardo.read(cx);
        (
            tr(bardo, Text::LibrarySaveAnyway),
            tr(bardo, Text::LibraryCancel),
        )
    };
    kit::asking(
        SharedString::from(format!("{id}-asks")),
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(warning)
            .debug_selector(|| "save-asks".into())
            .child(div().text_heading().font_semibold().child(title))
            .children(lines.into_iter().map(|line| div().text_body().child(line)))
            .child(
                kit::buttons()
                    .pt_1()
                    .child(
                        kit::button(
                            ElementId::Name(format!("{id}-confirm").into()),
                            save,
                            kit::Rank::Secondary,
                        )
                        .warning()
                        .answers()
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| on_confirm(this, window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            ElementId::Name(format!("{id}-cancel").into()),
                            cancel,
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| on_cancel(this, window, cx),
                        )),
                    ),
            ),
    )
    .into_any_element()
}

/// *Bring into the project* in progress: the copy's name, and why the last
/// try was refused.
pub struct BringForm {
    pub name: Entity<InputState>,
    pub error: Option<Text>,
}

impl BringForm {
    /// A form starting from `name`.
    pub fn new<T: 'static>(name: &str, window: &mut Window, cx: &mut Context<T>) -> Self {
        let value = name.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        Self {
            name: input,
            error: None,
        }
    }

    /// The typed name, trimmed.
    pub fn typed(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }
}

/// The *Bring into the project* card: what it does, the copy's name, and
/// *Bring it* / *Cancel*.
pub fn render_bring<T: 'static>(
    id: &'static str,
    bardo: &Entity<Bardo>,
    (form, project): (&BringForm, &str),
    on_confirm: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    on_cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> AnyElement {
    let tokens = &look(cx).tokens;
    let (muted, danger) = (tokens.text2, tokens.danger);
    let (title, hint, name, error, confirm, cancel) = {
        let bardo = bardo.read(cx);
        (
            SharedString::from(bardo.text_with(Text::LibraryBringTitle, &[("project", project)])),
            tr(bardo, Text::LibraryBringHint),
            tr(bardo, Text::LibraryBringName),
            form.error.map(|error| tr(bardo, error)),
            tr(bardo, Text::LibraryBringConfirm),
            tr(bardo, Text::LibraryCancel),
        )
    };
    // Full width, so beside the import row it takes a line of its own.
    kit::card(cx)
        .w_full()
        .p_4()
        .gap_2()
        .child(div().text_heading().font_semibold().child(title))
        .child(div().text_body().text_color(muted).child(hint))
        .child(kit::field(
            name,
            None,
            kit::input(&form.name).into_any_element(),
            error.map(|error| {
                div()
                    .text_caption()
                    .text_color(danger)
                    .child(error)
                    .into_any_element()
            }),
        ))
        .child(
            kit::buttons()
                .pt_1()
                .child(
                    kit::button(
                        ElementId::Name(format!("{id}-confirm").into()),
                        confirm,
                        kit::Lead::Decision,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| on_confirm(this, window, cx),
                    )),
                )
                .child(
                    kit::button(
                        ElementId::Name(format!("{id}-cancel").into()),
                        cancel,
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| on_cancel(this, window, cx),
                    )),
                ),
        )
        .into_any_element()
}
