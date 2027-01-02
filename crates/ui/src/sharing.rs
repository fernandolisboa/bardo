//! Sharing library items between projects (#340), as the World,
//! Narrators, Products and Templates screens show it alike. The
//! [`SharingPanel`] sits under an edited item: *Shareable*, what a linked
//! copy follows (with *Unlink*), the note once its original is lost,
//! *Export to another project*, *Make global* and *Save to file…*. The
//! [`ImportPanel`] sits above the list: *Import from another project* (as
//! a linked or an independent copy) and *Open item file…*. The rules
//! live in `bardo_app` (`item_sharing`, `import_item`, `export_item`,
//! `unlink_item`, `make_item_global`, `save_item_file`, `open_item_file`).

use crate::kit::Leading as _;
use crate::kit::TextRoles as _;
use std::path::PathBuf;
use std::time::Duration;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    CopyKind, LibraryItem, LibraryKind, ProjectId, ProjectState, ShareableItem,
};
use bardo_app::{Bardo, ItemSharing, PictureFollowing, SharingError, Text, persona_package_folder};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, EventEmitter, PathPromptOptions, SharedString,
    Task, Window, div,
};

use crate::appearance::look;
use crate::icons::Lucide;
use crate::kit::{self, Tone};
use crate::leaving::{self, RecordForm};
use crate::parts::MoreItem;
use crate::shell::tr;

/// How often a linked world item whose pictures are on their way is
/// looked at again.
const FOLLOW_EVERY: Duration = Duration::from_secs(2);

/// What changed, for the screen to re-read its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingEvent {
    /// The shown item's sharing changed (marked, unlinked, made global):
    /// the list re-reads, keeping the selection.
    Changed,
    /// A new item arrived (imported or opened from a file): the list
    /// re-reads and shows it.
    Show(LibraryItem),
    /// An action of this panel began: what the screen and its other panel
    /// last said is about another one, and goes (#1078).
    Acted(Panel),
}

/// Which of a screen's two panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Sharing,
    Import,
}

/// What both panels of a screen last said goes: another action began, and
/// it would read as if it were about that one (#1078).
pub fn hush(sharing: &Entity<SharingPanel>, import: &Entity<ImportPanel>, cx: &mut App) {
    sharing.update(cx, |sharing, cx| sharing.hush(cx));
    import.update(cx, |import, cx| import.hush(cx));
}

/// As [`hush`], for an action of `panel`, which put its own words right as
/// it began.
pub fn hush_other(
    panel: Panel,
    sharing: &Entity<SharingPanel>,
    import: &Entity<ImportPanel>,
    cx: &mut App,
) {
    match panel {
        Panel::Sharing => import.update(cx, |import, cx| import.hush(cx)),
        Panel::Import => sharing.update(cx, |sharing, cx| sharing.hush(cx)),
    }
}

/// Opens `record`, called `name`, which the import panel brought: what it
/// says of it stays under the item that opens, also when words not saved
/// were asked about, and saved, in between.
pub fn open_brought<S: RecordForm>(
    screen: &mut S,
    record: S::Record,
    name: SharedString,
    import: &Entity<ImportPanel>,
    window: &mut Window,
    cx: &mut Context<S>,
) {
    let say = say_again(import, cx);
    let go = move |screen: &mut S, window: &mut Window, cx: &mut Context<S>| {
        screen.open_record(record, window, cx);
        say(cx);
    };
    leaving::ask(screen, Some(name), go, window, cx);
}

/// Puts back what the import panel says now.
pub fn say_again(import: &Entity<ImportPanel>, cx: &App) -> impl Fn(&mut App) + use<> {
    let said = import.read(cx).notice.clone();
    let import = import.clone();
    move |cx| {
        import.update(cx, |import, cx| {
            import.notice.clone_from(&said);
            cx.notify();
        });
    }
}

/// As [`hush`] as the user types, which leaves an error where it is.
pub fn hush_done(sharing: &Entity<SharingPanel>, import: &Entity<ImportPanel>, cx: &mut App) {
    sharing.update(cx, |sharing, cx| {
        if matches!(sharing.notice, Some((Tone::Success, _))) {
            sharing.hush(cx);
        }
    });
    import.update(cx, |import, cx| {
        if import.notice.take().is_some() {
            cx.notify();
        }
    });
}

/// The screen read again what the sharing panel changed: what the panel says
/// of it goes with the next action.
pub fn heard(sharing: &Entity<SharingPanel>, cx: &mut App) {
    sharing.update(cx, |sharing, _| sharing.keep_notice = false);
}

/// A form open under the item.
enum Form {
    Export {
        to: Option<ProjectId>,
        name: Entity<InputState>,
        error: Option<Text>,
    },
    Global {
        name: Entity<InputState>,
        /// The projects that use the global template, once asked.
        users: Vec<String>,
        error: Option<Text>,
    },
}

/// The sharing of the edited item.
pub struct SharingPanel {
    bardo: Entity<Bardo>,
    id: &'static str,
    item: Option<(LibraryItem, String)>,
    state: Option<ItemSharing>,
    form: Option<Form>,
    notice: Option<(Tone, SharedString)>,
    dialog: Option<Task<()>>,
    follow: Option<Task<()>>,
    /// The notice outlives what the screen does as it hears of the change
    /// it is about: reading the list again, or opening another item where
    /// *Make global* moved this one out of it. [`heard`] ends it.
    keep_notice: bool,
    /// The screen offers the panel's actions in the item's *more* menu
    /// ([`SharingPanel::menu`], #402): the panel draws no button for them.
    in_menu: bool,
}

impl EventEmitter<SharingEvent> for SharingPanel {}

impl SharingPanel {
    pub fn new(bardo: Entity<Bardo>, id: &'static str) -> Self {
        Self {
            bardo,
            id,
            item: None,
            state: None,
            form: None,
            notice: None,
            dialog: None,
            follow: None,
            keep_notice: false,
            in_menu: false,
        }
    }

    /// A panel whose actions wait in the item's *more* menu (#402): it
    /// keeps what it says and the form an action opens.
    pub fn in_menu(mut self) -> Self {
        self.in_menu = true;
        self
    }

    /// The panel's actions as rows of the item's *more* menu, under the
    /// labels its buttons have: *Unlink* for a linked copy; *Export to
    /// another project* and *Make global* for the user's own item; *Save
    /// to file…*.
    pub fn menu(panel: &Entity<Self>, cx: &App) -> Vec<MoreItem> {
        let this = panel.read(cx);
        let Some(state) = &this.state else {
            return Vec::new();
        };
        let bardo = this.bardo.read(cx);
        let linked = state.sharing.is_linked();
        let mut items = Vec::new();
        if state.sharing.following.is_some() && state.sharing.lost().is_none() {
            let panel = panel.clone();
            items.push(MoreItem::new(
                tr(bardo, Text::SharingUnlink),
                None,
                move |_, cx| panel.update(cx, |this, cx| this.unlink(cx)),
            ));
        }
        if state.own && !linked {
            let export = panel.clone();
            items.push(MoreItem::new(
                tr(bardo, Text::SharingExport),
                None,
                move |window, cx| export.update(cx, |this, cx| this.start_export(window, cx)),
            ));
            let global = panel.clone();
            items.push(MoreItem::new(
                tr(bardo, Text::SharingMakeGlobal),
                IconName::Globe,
                move |window, cx| global.update(cx, |this, cx| this.start_global(window, cx)),
            ));
        }
        let save = panel.clone();
        items.push(MoreItem::new(
            tr(bardo, Text::SharingSaveFile),
            None,
            move |_, cx| {
                save.update(cx, |this, cx| {
                    // One file dialog at a time.
                    if this.dialog.is_none() {
                        this.save_file(cx);
                    }
                })
            },
        ));
        items
    }

    /// Whether a form an action opened waits for an answer: the screen
    /// shows the panel at the top of the item while it does (#402).
    pub fn form_open(&self) -> bool {
        self.form.is_some()
    }

    /// Whether the panel goes under the item's heading, where its menu's
    /// actions are asked for: a form waits there, and what one did shows
    /// where it was asked, not at the form's end.
    pub fn on_top(&self) -> bool {
        self.form_open() || self.notice.is_some()
    }

    /// What the panel's last action said, alone: a screen that shows the
    /// panel on one of the item's tabs shows this on the others, where
    /// the whole card would repeat *Shareable* (#554).
    pub fn said(&self, cx: &App) -> Option<AnyElement> {
        self.notice
            .clone()
            .map(|(tone, text)| kit::notice(tone, text, cx).into_any_element())
    }

    /// Whether the panel, with its actions in the menu, still draws
    /// something: what a copy follows, *Shareable*, an open form, a
    /// notice.
    pub fn has_card(&self) -> bool {
        match &self.state {
            Some(state) => {
                state.sharing.following.is_some()
                    || (state.own && !state.sharing.is_linked())
                    || self.form.is_some()
                    || self.notice.is_some()
            }
            None => self.notice.is_some(),
        }
    }

    /// Shows `item`, named `name` (`None`: nothing is edited).
    pub fn show(&mut self, item: Option<(LibraryItem, String)>, cx: &mut Context<Self>) {
        if self.item.as_ref().map(|(item, _)| *item) != item.as_ref().map(|(item, _)| *item) {
            self.form = None;
            if !self.keep_notice {
                self.notice = None;
            }
        }
        self.item = item;
        self.refresh(cx);
    }

    /// Whether the panel has anything to show: an item, or what became
    /// of the one that left.
    pub fn has_content(&self) -> bool {
        self.state.is_some() || self.notice.is_some()
    }

    #[cfg(test)]
    pub(crate) fn share_for_tests(&mut self, shareable: bool, cx: &mut Context<Self>) {
        self.set_shareable(shareable, cx);
    }

    #[cfg(test)]
    pub(crate) fn unlink_for_tests(&mut self, cx: &mut Context<Self>) {
        self.unlink(cx);
    }

    /// Whether the shown item is a linked copy: its screen keeps it
    /// read-only.
    pub fn is_linked(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|state| state.sharing.is_linked())
    }

    /// Reads the shown item's sharing again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let was_waiting = self
            .state
            .as_ref()
            .is_some_and(|state| state.pictures != PictureFollowing::Current);
        self.state = self
            .item
            .as_ref()
            .and_then(|(item, _)| self.bardo.read(cx).item_sharing(*item).ok());
        let waiting = self
            .state
            .as_ref()
            .is_some_and(|state| state.pictures != PictureFollowing::Current);
        if was_waiting && !waiting {
            // The pictures arrived: the screen shows them.
            self.changed(cx);
        }
        if waiting && self.follow.is_none() {
            self.follow = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FOLLOW_EVERY).await;
                let _ = this.update(cx, |this, cx| {
                    this.follow = None;
                    this.refresh(cx);
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// An action of the panel begins.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.emit(SharingEvent::Acted(Panel::Sharing));
    }

    /// The screen is to read the item again, and what the panel says now is
    /// about that.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.keep_notice = true;
        cx.emit(SharingEvent::Changed);
    }

    pub(crate) fn hush(&mut self, cx: &mut Context<Self>) {
        if !self.keep_notice && self.notice.take().is_some() {
            cx.notify();
        }
    }

    fn item(&self) -> Option<LibraryItem> {
        self.item.as_ref().map(|(item, _)| *item)
    }

    fn failed(&mut self, error: &SharingError, cx: &mut Context<Self>) {
        let text = error.message();
        match &mut self.form {
            Some(Form::Export { error, .. } | Form::Global { error, .. }) => *error = Some(text),
            None => self.notice = Some((Tone::Danger, tr(self.bardo.read(cx), text))),
        }
    }

    fn set_shareable(&mut self, shareable: bool, cx: &mut Context<Self>) {
        let Some(item) = self.item() else { return };
        self.begin(cx);
        if let Err(error) = self.bardo.read(cx).set_item_shareable(item, shareable) {
            self.failed(&error, cx);
        }
        self.refresh(cx);
        self.changed(cx);
    }

    fn unlink(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.item() else { return };
        self.begin(cx);
        if let Err(error) = self.bardo.read(cx).unlink_item(item) {
            self.failed(&error, cx);
        }
        self.refresh(cx);
        self.changed(cx);
    }

    fn dismiss_lost(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.item() else { return };
        self.begin(cx);
        if let Err(error) = self.bardo.read(cx).dismiss_unlinked(item) {
            self.failed(&error, cx);
        }
        self.refresh(cx);
        self.changed(cx);
    }

    fn named(&self) -> bool {
        !matches!(self.item(), Some(LibraryItem::Template { .. }))
    }

    fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .item
            .as_ref()
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(value));
        self.begin(cx);
        self.form = Some(Form::Export {
            to: None,
            name,
            error: None,
        });
        cx.notify();
    }

    fn start_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .item
            .as_ref()
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(value));
        self.begin(cx);
        self.form = Some(Form::Global {
            name,
            users: Vec::new(),
            error: None,
        });
        cx.notify();
    }

    fn typed(&self, name: &Entity<InputState>, cx: &App) -> Option<String> {
        self.named()
            .then(|| name.read(cx).value().trim().to_owned())
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(cx);
        let (Some(item), Some(Form::Export { to, name, .. })) = (self.item(), &self.form) else {
            return;
        };
        let Some(to) = *to else { return };
        let typed = self.typed(name, cx);
        let bardo = self.bardo.read(cx);
        match bardo.export_item(item, to, typed.as_deref()) {
            Ok(_) => {
                let project = project_name(bardo, to);
                let text = bardo.text_with(Text::SharingExportDone, &[("project", &project)]);
                self.form = None;
                self.notice = Some((Tone::Success, text.into()));
            }
            Err(SharingError::NameClash { suggestion }) => {
                if let Some(Form::Export { name, error, .. }) = &mut self.form {
                    name.update(cx, |name, cx| name.set_value(suggestion, window, cx));
                    *error = Some(Text::SharingNameClash);
                }
            }
            Err(error) => self.failed(&error, cx),
        }
        cx.notify();
    }

    fn make_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin(cx);
        let (Some(item), Some(Form::Global { name, users, .. })) = (self.item(), &self.form) else {
            return;
        };
        let confirmed = !users.is_empty();
        let typed = self.typed(name, cx);
        match self
            .bardo
            .read(cx)
            .make_item_global(item, typed.as_deref(), confirmed)
        {
            Ok(()) => {
                self.form = None;
                self.notice = Some((
                    Tone::Success,
                    tr(self.bardo.read(cx), Text::SharingMadeGlobal),
                ));
                self.refresh(cx);
                self.changed(cx);
            }
            Err(SharingError::UsedByProjects(projects)) => {
                if let Some(Form::Global { users, error, .. }) = &mut self.form {
                    *users = projects;
                    *error = None;
                }
            }
            Err(SharingError::NameClash { suggestion }) => {
                if let Some(Form::Global { name, error, .. }) = &mut self.form {
                    name.update(cx, |name, cx| name.set_value(suggestion, window, cx));
                    *error = Some(Text::SharingNameClash);
                }
            }
            Err(error) => self.failed(&error, cx),
        }
        cx.notify();
    }

    /// Asks where to save the item's file, then writes it.
    fn save_file(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.item() else { return };
        self.begin(cx);
        let name = match self.bardo.read(cx).item_file_name(item) {
            Ok(name) => name,
            Err(error) => {
                self.failed(&error, cx);
                cx.notify();
                return;
            }
        };
        let chosen = cx.prompt_for_new_path(&persona_package_folder(), Some(&name));
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match chosen {
                    Ok(Ok(Some(path))) => match this.bardo.read(cx).save_item_file(item, &path) {
                        Ok(()) => {
                            let bardo = this.bardo.read(cx);
                            let mut text = bardo.text_with(
                                Text::SharingSaved,
                                &[("path", &path.display().to_string())],
                            );
                            if let LibraryItem::World(id) = item
                                && bardo.pose_looks(id).is_ok_and(|looks| !looks.is_empty())
                            {
                                text.push(' ');
                                text.push_str(&bardo.text(Text::SharingFileLeavesPoses));
                            }
                            this.notice = Some((Tone::Success, text.into()));
                        }
                        Err(error) => this.failed(&error, cx),
                    },
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => {
                        this.notice = Some((
                            Tone::Danger,
                            tr(this.bardo.read(cx), Text::FileDialogFailed),
                        ));
                    }
                }
                cx.notify();
            });
        }));
    }

    fn render_following(&self, state: &ItemSharing, cx: &mut Context<Self>) -> Option<AnyElement> {
        let following = state.sharing.following.as_ref()?;
        let bardo = self.bardo.read(cx);
        let template = following.name.is_empty();
        let muted = look(cx).tokens.text2;
        if state.sharing.lost().is_some() {
            let text = if template {
                bardo.text_with(
                    Text::SharingLostTemplate,
                    &[("project", &following.project)],
                )
            } else {
                bardo.text_with(
                    Text::SharingLost,
                    &[("name", &following.name), ("project", &following.project)],
                )
            };
            let id = self.id;
            return Some(
                v_flex()
                    .gap_2()
                    .child(kit::notice(Tone::Warning, text, cx))
                    .child(
                        h_flex().child(
                            kit::long_button(
                                ElementId::Name(format!("{id}-lost-ok").into()),
                                tr(bardo, Text::SharingLostOk),
                                kit::Rank::Secondary,
                            )
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.dismiss_lost(cx)),
                            ),
                        ),
                    )
                    .into_any_element(),
            );
        }
        let follows = if template {
            bardo.text_with(
                Text::SharingFollowsTemplate,
                &[("project", &following.project)],
            )
        } else {
            bardo.text_with(
                Text::SharingFollows,
                &[("name", &following.name), ("project", &following.project)],
            )
        };
        let pictures = match state.pictures {
            PictureFollowing::Current => None,
            PictureFollowing::Updating => {
                Some(kit::chip(Tone::Info, tr(bardo, Text::SharingUpdating), cx))
            }
            PictureFollowing::WaitingForFolder => Some(kit::chip(
                Tone::Warning,
                tr(bardo, Text::SharingWaitingForFolder),
                cx,
            )),
        };
        let id = self.id;
        Some(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(kit::chip_with(Tone::Info, Lucide::Link, follows, cx))
                        .children(pictures),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(muted)
                        .child(tr(bardo, Text::SharingLinkedHint)),
                )
                .when(!self.in_menu, |following| {
                    following.child(
                        h_flex().child(
                            kit::long_button(
                                ElementId::Name(format!("{id}-unlink").into()),
                                tr(bardo, Text::SharingUnlink),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.unlink(cx))),
                        ),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_export(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(Form::Export { to, name, error }) = &self.form else {
            return None;
        };
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let muted = tokens.text2;
        let own = self
            .item()
            .and_then(owner_of)
            .or_else(|| crate::library::open_project(bardo).map(|(id, _)| id));
        let projects: Vec<(ProjectId, String)> = bardo
            .projects()
            .unwrap_or_default()
            .into_iter()
            .filter(|project| Some(project.id) != own)
            .map(|project| {
                let name = project.details.name().to_owned();
                let name = if project.state == ProjectState::Archived {
                    bardo.text_with(Text::SharingArchivedProject, &[("project", &name)])
                } else {
                    name
                };
                (project.id, name)
            })
            .collect();
        let id = self.id;
        let chosen = *to;
        let ids: Vec<ProjectId> = projects.iter().map(|(project, _)| *project).collect();
        // The project picked is told as chosen, not as an action.
        let picks = kit::one_of(
            format!("{id}-export"),
            projects.iter().map(|(_, label)| label.clone()),
            ids.iter().position(|project| chosen == Some(*project)),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let (Some(Form::Export { to, error, .. }), Some(project)) =
                    (&mut this.form, ids.get(*picked))
                {
                    *to = Some(*project);
                    *error = None;
                }
                cx.notify();
            }),
            cx,
        );
        let confirm_label = chosen
            .and_then(|chosen| projects.iter().find(|(project, _)| *project == chosen))
            .map(|(_, label)| bardo.text_with(Text::SharingExportTo, &[("project", label)]))
            .map(SharedString::from)
            .unwrap_or_else(|| tr(bardo, Text::SharingExport));
        Some(
            kit::well(cx)
                .p_3()
                .gap_2()
                .child(
                    div()
                        .font_semibold()
                        .child(tr(bardo, Text::SharingExportTitle)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(muted)
                        .child(tr(bardo, Text::SharingExportHint)),
                )
                .child(if projects.is_empty() {
                    div()
                        .text_body()
                        .text_color(muted)
                        .child(tr(bardo, Text::SharingNoOtherProject))
                        .into_any_element()
                } else {
                    h_flex().max_w_full().child(picks).into_any_element()
                })
                .when(self.named(), |well| {
                    well.child(kit::field(
                        tr(bardo, Text::SharingNameLabel),
                        None,
                        kit::input(name).into_any_element(),
                        None,
                    ))
                })
                .children(error.map(|error| kit::field_refusal(error, bardo, cx)))
                .child(
                    kit::buttons()
                        .child(
                            kit::long_button(
                                ElementId::Name(format!("{id}-export-confirm").into()),
                                confirm_label,
                                kit::lead_if(!chosen.is_none(), kit::Lead::Decision),
                            )
                            .disabled(chosen.is_none())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.export(window, cx),
                            )),
                        )
                        .child(cancel_button(id, tr(bardo, Text::LibraryCancel), cx)),
                )
                .into_any_element(),
        )
    }

    fn render_global(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(Form::Global { name, users, error }) = &self.form else {
            return None;
        };
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let muted = tokens.text2;
        let hint = if self.named() {
            Text::SharingMakeGlobalHint
        } else {
            Text::SharingMakeGlobalTemplateHint
        };
        let id = self.id;
        Some(
            kit::well(cx)
                .p_3()
                .gap_2()
                .child(
                    div()
                        .font_semibold()
                        .child(tr(bardo, Text::SharingMakeGlobalTitle)),
                )
                .child(div().text_body().text_color(muted).child(tr(bardo, hint)))
                .when(self.named(), |well| {
                    well.child(kit::field(
                        tr(bardo, Text::SharingGlobalName),
                        None,
                        kit::input(name).into_any_element(),
                        None,
                    ))
                })
                .when(!users.is_empty(), |well| {
                    well.child(kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::SharingGlobalUsedBy),
                        cx,
                    ))
                    .children(users.iter().map(|user| {
                        div()
                            .text_body()
                            .child(SharedString::from(format!("• {user}")))
                    }))
                })
                .children(error.map(|error| kit::field_refusal(error, bardo, cx)))
                .child(
                    kit::buttons()
                        .child({
                            let button = kit::long_button(
                                ElementId::Name(format!("{id}-global-confirm").into()),
                                tr(bardo, Text::SharingMakeGlobal),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.make_global(window, cx),
                            ));
                            if users.is_empty() {
                                button.leading(
                                    ElementId::Name(format!("{id}-global-confirm").into()),
                                    kit::Lead::Decision,
                                )
                            } else {
                                button.warning()
                            }
                        })
                        .child(cancel_button(id, tr(bardo, Text::LibraryCancel), cx)),
                )
                .into_any_element(),
        )
    }
}

fn cancel_button(id: &'static str, label: SharedString, cx: &mut Context<SharingPanel>) -> Button {
    kit::long_button(
        ElementId::Name(format!("{id}-form-cancel").into()),
        label,
        kit::Rank::Quiet,
    )
    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
        this.form = None;
        cx.notify();
    }))
}

/// The project that owns `item`, as far as its value tells.
fn owner_of(item: LibraryItem) -> Option<ProjectId> {
    match item {
        LibraryItem::Template { project, .. } => project,
        _ => None,
    }
}

fn project_name(bardo: &Bardo, id: ProjectId) -> String {
    bardo
        .projects()
        .unwrap_or_default()
        .into_iter()
        .find(|project| project.id == id)
        .map(|project| project.details.name().to_owned())
        .unwrap_or_default()
}

impl Render for SharingPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(state) = self.state.clone() else {
            // The item left (made global): what happened stays in view.
            return match self.notice.clone() {
                Some((tone, text)) => kit::card(cx)
                    .p_4()
                    .child(kit::notice(tone, text, cx))
                    .into_any_element(),
                None => div().into_any_element(),
            };
        };
        let following = self.render_following(&state, cx);
        let export = self.render_export(cx);
        let global = self.render_global(cx);
        let bardo = self.bardo.read(cx);
        let muted = look(cx).tokens.text2;
        let id = self.id;
        let linked = state.sharing.is_linked();
        let own = state.own && !linked;
        // The actions wait in the item's *more* menu on a screen that
        // asked for it.
        let idle = self.form.is_none() && !self.in_menu;
        if self.in_menu && !self.has_card() {
            return div().into_any_element();
        }
        let notice = self
            .notice
            .clone()
            .map(|(tone, text)| kit::notice(tone, text, cx));
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::SharingTitle)))
            .children(following)
            .when(own, |card| {
                card.child(
                    v_flex()
                        .gap_1()
                        .child(
                            kit::checkbox(
                                ElementId::Name(format!("{id}-shareable").into()),
                                tr(bardo, Text::SharingShareable),
                                state.sharing.shareable,
                            )
                            .on_click(cx.listener(
                                |this, checked: &bool, _, cx| this.set_shareable(*checked, cx),
                            )),
                        )
                        .child(
                            div()
                                .text_body()
                                .text_color(muted)
                                .child(tr(bardo, Text::SharingShareableHint)),
                        ),
                )
            })
            .children(export)
            .children(global)
            .when(idle, |card| {
                card.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .when(own, |row| {
                            row.child(
                                kit::long_button(
                                    ElementId::Name(format!("{id}-export").into()),
                                    tr(bardo, Text::SharingExport),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.start_export(window, cx)
                                    },
                                )),
                            )
                            .child(
                                kit::long_button_with_icon(
                                    ElementId::Name(format!("{id}-global").into()),
                                    IconName::Globe,
                                    tr(bardo, Text::SharingMakeGlobal),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.start_global(window, cx)
                                    },
                                )),
                            )
                        })
                        .child(
                            kit::long_button(
                                ElementId::Name(format!("{id}-save-file").into()),
                                tr(bardo, Text::SharingSaveFile),
                                kit::Rank::Secondary,
                            )
                            .disabled(self.dialog.is_some())
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.save_file(cx)),
                            ),
                        ),
                )
            })
            .children(notice)
            .into_any_element()
    }
}

/// A row the import list offers, with a name the user may change after
/// a clash.
struct Clash {
    row: usize,
    copy: CopyKind,
    name: Entity<InputState>,
}

/// *Import from another project* and *Open item file…* for a screen.
pub struct ImportPanel {
    bardo: Entity<Bardo>,
    id: &'static str,
    kind: LibraryKind,
    /// Where an item file opens (`None`: the global library), and whether
    /// a project is the screen's owner (import is offered only then).
    into: Option<ProjectId>,
    project_scope: bool,
    open: bool,
    rows: Vec<ShareableItem>,
    clash: Option<Clash>,
    error: Option<Text>,
    notice: Option<SharedString>,
    /// A file waiting for the user's confirmation: of the use of a
    /// product's pictures (`None`), or of the projects a new global
    /// template version changes.
    pending: Option<(PathBuf, Option<Vec<String>>)>,
    confirmed: bool,
    dialog: Option<Task<()>>,
    /// The screen offers the panel's actions in the item's *more* menu
    /// ([`ImportPanel::menu`], #402): the panel draws no button for them.
    in_menu: bool,
}

impl EventEmitter<SharingEvent> for ImportPanel {}

impl ImportPanel {
    pub fn new(bardo: Entity<Bardo>, id: &'static str, kind: LibraryKind) -> Self {
        Self {
            bardo,
            id,
            kind,
            into: None,
            project_scope: false,
            open: false,
            rows: Vec::new(),
            clash: None,
            error: None,
            notice: None,
            pending: None,
            confirmed: false,
            dialog: None,
            in_menu: false,
        }
    }

    /// A panel whose actions wait in the item's *more* menu (#402): it
    /// keeps the list an import opens and what it says.
    pub fn in_menu(mut self) -> Self {
        self.in_menu = true;
        self
    }

    /// The panel's actions as rows of the item's *more* menu, under the
    /// labels its buttons have: *Import from another project* (checked
    /// while its list is open) and *Open item file…*.
    pub fn menu(panel: &Entity<Self>, cx: &App) -> Vec<MoreItem> {
        let this = panel.read(cx);
        if !this.usable() {
            return Vec::new();
        }
        let bardo = this.bardo.read(cx);
        let mut items = Vec::new();
        if this.project_scope {
            let import = panel.clone();
            items.push(
                MoreItem::new(
                    tr(bardo, Text::SharingImport),
                    IconName::Plus,
                    move |_, cx| import.update(cx, |this, cx| this.toggle(cx)),
                )
                .checked(this.open),
            );
        }
        let open = panel.clone();
        items.push(MoreItem::new(
            tr(bardo, Text::SharingOpenFile),
            None,
            move |_, cx| {
                open.update(cx, |this, cx| {
                    // One file dialog at a time.
                    if this.dialog.is_none() {
                        this.choose_file(cx);
                    }
                })
            },
        ));
        items
    }

    /// Presses *Linked copy*, or *Independent copy*, of the first item
    /// another project shares.
    #[cfg(test)]
    pub(crate) fn import_for_tests(
        &mut self,
        copy: CopyKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle(cx);
        self.import(0, copy, window, cx);
    }

    /// Whether the panel, with its actions in the menu, draws something:
    /// the open list, a file that waits for a confirmation, an error or
    /// what an import did.
    pub fn has_content(&self) -> bool {
        self.usable()
            && (self.open
                || self.pending.is_some()
                || self.error.is_some()
                || self.notice.is_some())
    }

    /// Where items go: the screen's owner, and whether it is a project's
    /// (`into` is `None` for the global library, or a project scope with
    /// no project open, then nothing is offered).
    pub fn set_owner(
        &mut self,
        into: Option<ProjectId>,
        project_scope: bool,
        cx: &mut Context<Self>,
    ) {
        if (self.into, self.project_scope) != (into, project_scope) {
            self.reset();
        }
        self.into = into;
        self.project_scope = project_scope;
        cx.notify();
    }

    /// The kind of item the screen shows now.
    pub fn set_kind(&mut self, kind: LibraryKind, cx: &mut Context<Self>) {
        if self.kind != kind {
            self.kind = kind;
            self.reset();
            cx.notify();
        }
    }

    /// Forgets what was in progress or said.
    fn reset(&mut self) {
        self.open = false;
        self.clash = None;
        self.error = None;
        self.notice = None;
        self.pending = None;
        self.confirmed = false;
    }

    /// Whether the panel draws anything: in a project's entry it needs an
    /// open project to import into.
    pub fn usable(&self) -> bool {
        !self.project_scope || self.into.is_some()
    }

    /// An action of the panel begins.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        self.error = None;
        cx.emit(SharingEvent::Acted(Panel::Import));
    }

    pub(crate) fn hush(&mut self, cx: &mut Context<Self>) {
        // What waits for an answer, or stands in the open list, stays.
        if !self.open {
            self.error = None;
        }
        self.notice = None;
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        self.clash = None;
        self.begin(cx);
        if let (true, Some(into)) = (self.open, self.into) {
            match self.bardo.read(cx).importable_items_for(self.kind, into) {
                Ok(rows) => self.rows = rows,
                Err(error) => {
                    self.rows.clear();
                    self.error = Some(error.message());
                }
            }
        }
        cx.notify();
    }

    fn import(&mut self, row: usize, copy: CopyKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(into) = self.into else {
            return;
        };
        self.begin(cx);
        let Some(shared) = self.rows.get(row) else {
            return;
        };
        let item = shared.item;
        let name = self
            .clash
            .as_ref()
            .filter(|clash| clash.row == row)
            .map(|clash| clash.name.read(cx).value().trim().to_owned());
        let bardo = self.bardo.read(cx);
        match bardo.import_item_into(item, into, copy, name.as_deref()) {
            Ok(copied) => {
                let label = if shared.name.is_empty() {
                    row_title(bardo, shared)
                } else {
                    name.unwrap_or_else(|| shared.name.clone())
                };
                self.notice = Some(
                    bardo
                        .text_with(Text::SharingImported, &[("name", &label)])
                        .into(),
                );
                self.open = false;
                self.clash = None;
                self.error = None;
                cx.emit(SharingEvent::Show(copied));
            }
            Err(SharingError::NameClash { suggestion }) => {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(suggestion));
                self.clash = Some(Clash {
                    row,
                    copy,
                    name: input,
                });
                self.error = Some(Text::SharingNameClash);
            }
            Err(error) => self.error = Some(error.message()),
        }
        cx.notify();
    }

    fn choose_file(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::SharingOpenFile)),
        });
        self.begin(cx);
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.confirmed = false;
                            this.pending = None;
                            this.open_file(path, cx);
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => this.error = Some(Text::FileDialogFailed),
                }
                cx.notify();
            });
        }));
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        match bardo.open_item_file_as(&path, self.kind, self.into, self.confirmed) {
            Ok(item) => {
                self.pending = None;
                self.confirmed = false;
                self.notice = Some(tr(bardo, Text::SharingOpened));
                cx.emit(SharingEvent::Show(item));
            }
            Err(SharingError::NotConfirmed) => {
                self.pending = Some((path, None));
                self.error = None;
            }
            Err(SharingError::UsedByProjects(users)) => {
                self.pending = Some((path, Some(users)));
                self.error = None;
            }
            Err(error) => {
                self.pending = None;
                self.error = Some(error.message());
            }
        }
        cx.notify();
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let muted = look(cx).tokens.text2;
        let id = self.id;
        let rows = self.rows.iter().enumerate().map(|(ix, row)| {
            let project = if row.archived_project {
                bardo.text_with(
                    Text::SharingArchivedProject,
                    &[("project", &row.project_name)],
                )
            } else {
                row.project_name.clone()
            };
            // A template is named by its kind, its project below.
            let title = if row.name.is_empty() {
                row_title(bardo, row)
            } else {
                row.name.clone()
            };
            let clash = self.clash.as_ref().filter(|clash| clash.row == ix);
            let button = |copy: CopyKind, label: Text| {
                // One per item of the file: none leads the screen. Where a
                // name is taken, the copy asked for keeps its frame and the
                // other steps back.
                let rank = match clash {
                    Some(clash) if clash.copy != copy => kit::Rank::Quiet,
                    _ => kit::Rank::Secondary,
                };
                kit::long_button(
                    ElementId::Name(format!("{id}-import-{ix}-{}", copy_code(copy)).into()),
                    tr(bardo, label),
                    rank,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.import(ix, copy, window, cx)
                }))
            };
            v_flex()
                .gap_1()
                .py_1()
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_body()
                                        .font_semibold()
                                        .child(SharedString::from(title)),
                                )
                                .child(
                                    div()
                                        .text_body()
                                        .text_color(muted)
                                        .child(SharedString::from(project)),
                                ),
                        )
                        .child(button(CopyKind::Linked, Text::SharingImportLinked))
                        .child(button(
                            CopyKind::Independent,
                            Text::SharingImportIndependent,
                        )),
                )
                .children(clash.map(|clash| {
                    kit::field(
                        tr(bardo, Text::SharingNameLabel),
                        None,
                        kit::input(&clash.name).into_any_element(),
                        None,
                    )
                }))
        });
        let empty = self.rows.is_empty().then(|| {
            div()
                .text_body()
                .text_color(muted)
                .child(tr(bardo, Text::SharingImportEmpty))
        });
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::SharingImport)),
            )
            .child(
                div()
                    .text_body()
                    .text_color(muted)
                    .child(tr(bardo, Text::SharingImportHint)),
            )
            .children(empty)
            .children(rows)
            .into_any_element()
    }
}

/// A row's title: the item's name, or a template's kind.
fn row_title(bardo: &Bardo, row: &ShareableItem) -> String {
    match row.item {
        LibraryItem::Template { kind, .. } => bardo.text(Text::TemplateKindName(kind)).into_owned(),
        _ => row.name.clone(),
    }
}

fn copy_code(copy: CopyKind) -> &'static str {
    match copy {
        CopyKind::Linked => "linked",
        CopyKind::Independent => "independent",
    }
}

impl Render for ImportPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.usable() {
            return div().into_any_element();
        }
        let list = self.open.then(|| self.render_list(cx));
        let bardo = self.bardo.read(cx);
        let id = self.id;
        let pending = self.pending.as_ref().map(|(_, users)| {
            let open = kit::long_button(
                ElementId::Name(format!("{id}-open-confirmed").into()),
                tr(bardo, Text::SharingOpenFile),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some((path, users)) = this.pending.clone() {
                    // The projects were shown: opening goes ahead.
                    if users.is_some() {
                        this.confirmed = true;
                    }
                    this.open_file(path, cx);
                }
            }));
            match users {
                None => v_flex()
                    .gap_2()
                    .child(kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::SharingConfirmPictures),
                        cx,
                    ))
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                kit::checkbox(
                                    ElementId::Name(format!("{id}-confirm-pictures").into()),
                                    tr(bardo, Text::SharingConfirmPicturesCheck),
                                    self.confirmed,
                                )
                                .on_click(cx.listener(
                                    |this, checked: &bool, _, cx| {
                                        this.confirmed = *checked;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                open.leading(
                                    ElementId::Name(format!("{id}-confirm-pictures-open").into()),
                                    kit::lead_if(self.confirmed, kit::Lead::Decision),
                                )
                                .disabled(!self.confirmed),
                            ),
                    ),
                Some(users) => v_flex()
                    .gap_2()
                    .child(kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::SharingGlobalUsedBy),
                        cx,
                    ))
                    .children(users.iter().map(|user| {
                        div()
                            .text_body()
                            .child(SharedString::from(format!("• {user}")))
                    }))
                    .child(h_flex().child(open.warning())),
            }
        });
        let error = self.error.map(|error| kit::field_refusal(error, bardo, cx));
        let notice = self
            .notice
            .clone()
            .map(|text| kit::notice(Tone::Success, text, cx));
        v_flex()
            .gap_2()
            .when(!self.in_menu, |panel| {
                panel.child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .when(self.project_scope, |row| {
                            row.child(
                                kit::long_button_with_icon(
                                    ElementId::Name(format!("{id}-import").into()),
                                    IconName::Plus,
                                    tr(
                                        bardo,
                                        if self.open {
                                            Text::SharingClose
                                        } else {
                                            Text::SharingImport
                                        },
                                    ),
                                    kit::Rank::Secondary,
                                )
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.toggle(cx)),
                                ),
                            )
                        })
                        .child(
                            kit::long_button(
                                ElementId::Name(format!("{id}-open-file").into()),
                                tr(bardo, Text::SharingOpenFile),
                                kit::Rank::Secondary,
                            )
                            .disabled(self.dialog.is_some())
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.choose_file(cx)),
                            ),
                        ),
                )
            })
            .children(list)
            .children(pending)
            .children(error)
            .children(notice)
            .into_any_element()
    }
}

/// The tag a list shows on a linked copy, or on a shareable item.
pub fn sharing_tag(
    bardo: &Bardo,
    sharing: &bardo_app::bardo_domain::Sharing,
    cx: &App,
) -> Option<AnyElement> {
    if sharing.is_linked() {
        Some(
            kit::chip_with(
                Tone::Info,
                Lucide::Link,
                tr(bardo, Text::SharingLinkedTag),
                cx,
            )
            .into_any_element(),
        )
    } else if sharing.shareable {
        Some(
            kit::chip_with(
                Tone::Info,
                Lucide::Share2,
                tr(bardo, Text::SharingShareableTag),
                cx,
            )
            .into_any_element(),
        )
    } else {
        None
    }
}

/// How each item of `kind` that `owner` holds takes part in sharing, for
/// a list's tags; empty when it cannot be read.
pub fn sharing_map(
    bardo: &Bardo,
    owner: Option<ProjectId>,
    kind: LibraryKind,
) -> std::collections::HashMap<LibraryItem, bardo_app::bardo_domain::Sharing> {
    bardo
        .sharing_in(owner, kind)
        .unwrap_or_default()
        .into_iter()
        .collect()
}
