//! The project switcher (issue #333): in the title bar, beside Bardo's
//! mark, the open project's color and name, and a popover that opens
//! another one. The popover searches the projects and lists the
//! favorites (in the user's order, each with a star and a way up),
//! the recent ones and all the others by name, then *New project…*,
//! whose name and color form opens the new project.
//!
//! What is done to the open project (its folder, keys, *Export project…*,
//! *Archive project…*, *Delete project…*) is in the menu of its own row
//! (#880), and *Archived projects*, while there are any, lists them to
//! bring back or delete (issue #336, the dialog in `removal`).
//!
//! *Export project…* writes the open project's package, *Import a project
//! package…*, under *Open or import…*, brings one in as a new project after
//! a dialog that names it and shows what it holds, and *Open a project from a folder…* relinks a
//! moved project or brings a deleted one back (issue #342).
//!
//! The list and its rules live in `bardo_app` (`project_list`,
//! `switch_project`, `create_project`); this file draws them and tells
//! the shell when the open project changed, so the screens re-read it.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    Project, ProjectColor, ProjectDraft, ProjectId, TemplateKind, package_file_name,
};
use bardo_app::{
    ArchivedProject, Bardo, Control, FolderOpened, PackageChoice, PackageOffer, Removable, Text,
    TourAnchor,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Entity, EventEmitter, FocusHandle, PathPromptOptions,
    SharedString, Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::kit::Scrolls as _;
use crate::kit::{self, Spoken as _, TextRoles as _};
use crate::leaving::{self, Away};
use crate::parts::{More, MoreItem};
use crate::removal::{RemovalEvent, RemovalMode, RemovalPanel};
use crate::shell::tr;

/// Width of the open popover.
const WIDTH: f32 = 320.;

/// The corner of the ring on a color, more than round, in px.
const SWATCH_CORNER: f32 = 99.;

/// The open project changed: the screens re-read what they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectSwitched;

/// The new project form, while it is open in the popover.
struct NewProject {
    /// The id the project will have, so its folder's name is shown as it
    /// will be made.
    id: ProjectId,
    name: Entity<InputState>,
    color: ProjectColor,
    /// Where its folder goes; the base folder when `None`.
    place: Option<PathBuf>,
    error: Option<Text>,
    _subscription: Subscription,
}

/// The import dialog, once a package was picked and read.
struct ImportForm {
    offer: PackageOffer,
    /// The id the new project will have, so its folder is shown as it
    /// will be made.
    id: ProjectId,
    name: Entity<InputState>,
    color: ProjectColor,
    place: Option<PathBuf>,
    /// The carried global templates ticked to come in as the project's
    /// own.
    templates: Vec<TemplateKind>,
    error: Option<Text>,
    _subscription: Subscription,
}

pub struct ProjectSwitcher {
    bardo: Entity<Bardo>,
    open: bool,
    /// What holds the keyboard while it is open.
    focus: FocusHandle,
    /// Closed while the shell asks about words not saved: a new project's
    /// form is there again when the popover is.
    aside: bool,
    search: Entity<InputState>,
    query: String,
    form: Option<NewProject>,
    /// The import dialog, while open.
    import: Option<ImportForm>,
    /// What the last export, import or open did, when it went well.
    notice: Option<String>,
    /// What went wrong with the last switch, star, move or locate.
    problem: Option<Text>,
    /// A folder dialog in flight.
    picking: Option<Task<()>>,
    /// *Archived projects* is open instead of the list.
    archived: bool,
    /// A menu of the list is open: a click on it, outside the popover, does
    /// not close the popover.
    menu_open: bool,
    /// The archive or delete dialog, while open.
    removal: Option<(Entity<RemovalPanel>, Subscription)>,
    /// The archived project whose deletion was called off, whose row takes
    /// the keyboard back.
    kept: Option<ProjectId>,
    /// Set as the dialog closes over the list: what it was opened from takes
    /// the keyboard the next time it is drawn.
    back: Rc<Cell<bool>>,
    /// The same for *Archived projects*, as its list goes back.
    archived_back: Rc<Cell<bool>>,
    /// The folder the new project or import form shows.
    preview: FolderPreview,
    _subscriptions: Vec<Subscription>,
}

/// The folder a new or imported project gets, as its form shows it: named
/// away from the window's thread, since a name taken on the disk is read
/// there (#348).
#[derive(Default)]
struct FolderPreview {
    /// The name, place and id it was asked for.
    asked: Option<(String, Option<PathBuf>, ProjectId)>,
    /// The folder, once named.
    shown: Option<PathBuf>,
    reading: Option<Task<()>>,
}

impl EventEmitter<ProjectSwitched> for ProjectSwitcher {}

impl ProjectSwitcher {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = tr(bardo.read(cx), Text::SwitcherSearch);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = vec![cx.subscribe_in(
            &search,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.query = input.read(cx).value().to_string();
                    cx.notify();
                }
                // Enter opens the first project that matches.
                InputEvent::PressEnter { .. } => {
                    let first = this.list(cx).and_then(|list| {
                        list.favorites
                            .into_iter()
                            .chain(list.recent)
                            .chain(list.all)
                            .next()
                    });
                    if let Some(project) = first {
                        this.switch(project.id, window, cx);
                    }
                }
                _ => {}
            },
        )];
        Self {
            bardo,
            open: false,
            focus: cx.focus_handle(),
            aside: false,
            search,
            query: String::new(),
            form: None,
            import: None,
            notice: None,
            problem: None,
            picking: None,
            archived: false,
            menu_open: false,
            removal: None,
            kept: None,
            back: Rc::default(),
            archived_back: Rc::default(),
            preview: FolderPreview::default(),
            _subscriptions: subscriptions,
        }
    }

    fn list(&self, cx: &App) -> Option<bardo_app::bardo_domain::ProjectList> {
        self.bardo.read(cx).project_list(&self.query).ok()
    }

    /// Opens the list of projects, as a click on the switcher does.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(true, window, cx);
    }

    /// Closes the list and what is open in it, as a press outside does:
    /// *Search or go to…* opens over it.
    pub fn put_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(false, window, cx);
    }

    /// Whether the keyboard is in the open list.
    #[cfg(test)]
    pub fn has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the project called `name`, as its row does.
    #[cfg(test)]
    pub fn open_for_tests(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        let projects = self.bardo.read(cx).projects().unwrap();
        let named = projects.iter().find(|project| project.name() == name);
        self.switch(named.expect("the project").id, window, cx);
    }

    /// Creates `name`, as its form does.
    #[cfg(test)]
    pub fn create_for_tests(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.start_new(window, cx);
        let form = self.form.as_ref().expect("the form");
        form.name
            .update(cx, |input, cx| input.set_value(name.to_owned(), window, cx));
        self.create(window, cx);
    }

    /// The form of a new project, as the list's *New project…* opens it.
    #[cfg(test)]
    pub fn new_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        self.start_new(window, cx);
    }

    /// The name in the form of a new project, while there is one.
    #[cfg(test)]
    pub fn new_name_for_tests(&self, cx: &App) -> Option<String> {
        let form = self.form.as_ref()?;
        Some(form.name.read(cx).value().to_string())
    }

    /// The color in the form of a new project.
    #[cfg(test)]
    pub fn color_for_tests(&self) -> ProjectColor {
        self.form.as_ref().expect("the form").color
    }

    /// Starts archiving the open project, as the menu of its row does.
    #[cfg(test)]
    pub fn archive_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(window, cx);
        let open = self.bardo.read(cx).open_project().unwrap().unwrap();
        self.start_archive(open.id, open.name().to_owned(), window, cx);
    }

    /// What is typed in the open dialog.
    #[cfg(test)]
    pub fn typed_for_tests(&self, cx: &App) -> Option<String> {
        let (panel, _) = self.removal.as_ref()?;
        Some(panel.read(cx).typed_for_tests(cx))
    }

    #[cfg(test)]
    pub fn removes_for_tests(&self) -> bool {
        self.removal.is_some()
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let aside = std::mem::take(&mut self.aside);
        if self.open == open && !aside {
            return;
        }
        self.open = open;
        if open
            && aside
            && let Some(form) = &self.form
        {
            form.name.update(cx, |name, cx| name.focus(window, cx));
            cx.notify();
            return;
        }
        self.form = None;
        self.import = None;
        self.notice = None;
        self.problem = None;
        self.archived = false;
        self.menu_open = false;
        self.removal = None;
        self.back.set(false);
        self.archived_back.set(false);
        if open {
            // A drive plugged in or out since: the list says so.
            self.bardo.read(cx).check_folders();
            self.query.clear();
            let placeholder = tr(self.bardo.read(cx), Text::SwitcherSearch);
            self.search.update(cx, |search, cx| {
                search.set_value("", window, cx);
                search.set_placeholder(placeholder, window, cx);
                search.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// Runs `go`, which changes the open project, once no form holds words
    /// it would drop (#1004).
    fn leave(
        &mut self,
        away: Away,
        go: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let go = Rc::new(go);
        let (this, later) = (cx.entity().downgrade(), Rc::clone(&go));
        let answered = move |window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| later(this, window, cx));
        };
        if leaving::project_asks(away, answered, cx) {
            self.open = false;
            self.menu_open = false;
            self.aside = true;
            cx.notify();
        } else {
            go(self, window, cx);
        }
    }

    /// The popover again as it was, to say what came of an answer.
    fn come_back(&mut self) {
        self.open = true;
        self.aside = false;
    }

    /// Opens project `id`.
    pub fn switch(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.bardo.read(cx).open_project().ok().flatten();
        if open.is_some_and(|open| open.id == id) {
            self.set_open(false, window, cx);
            return;
        }
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.switch_now(id, window, cx)
        };
        let projects = self.bardo.read(cx).projects().unwrap_or_default();
        let name = projects.into_iter().find(|project| project.id == id);
        let name = name.map(|project| SharedString::from(project.name().to_owned()));
        self.leave(Away::Open(name), go, window, cx);
    }

    fn switch_now(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        match self.bardo.read(cx).switch_project(id) {
            Ok(_) => {
                self.set_open(false, window, cx);
                cx.emit(ProjectSwitched);
            }
            Err(error) => {
                self.come_back();
                self.problem = Some(error.message());
                cx.notify();
            }
        }
    }

    /// Opens *No project*: the loose videos (#341).
    pub fn open_loose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bardo.read(cx).loose_open() {
            self.set_open(false, window, cx);
            return;
        }
        let name = tr(self.bardo.read(cx), Text::LooseSwitcherRow);
        self.leave(Away::Open(Some(name)), Self::open_loose_now, window, cx);
    }

    fn open_loose_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.bardo.read(cx).open_loose_videos() {
            Ok(()) => {
                self.set_open(false, window, cx);
                cx.emit(ProjectSwitched);
            }
            Err(_) => {
                self.come_back();
                self.problem = Some(Text::LooseNotSaved);
                cx.notify();
            }
        }
    }

    /// *No project*, after the projects: how many loose videos there are.
    fn loose_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let selected = bardo.loose_open();
        kit::press_on(
            h_flex(),
            "project-row-loose",
            tr(bardo, Text::LooseSwitcherRow),
        )
        .chosen(selected)
        .px_2()
        .py_1()
        .gap_2()
        .items_center()
        .rounded(t.radius)
        .cursor_pointer()
        .text_body()
        .when(selected, |row| row.bg(t.selected))
        .when(!selected, |row| row.hover(|row| row.bg(t.hover)))
        .child(Icon::new(IconName::Inbox).size(kit::scaled(12.)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .when(selected, |name| name.font_semibold())
                        .child(tr(bardo, Text::LooseSwitcherRow)),
                )
                .child(div().text_caption().text_color(t.text2).truncate().child(
                    SharedString::from(loose_count_text(bardo, bardo.loose_video_count())),
                )),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.open_loose(window, cx);
        }))
        .into_any_element()
    }

    fn star(&mut self, id: ProjectId, starred: bool, cx: &mut Context<Self>) {
        self.problem = self
            .bardo
            .read(cx)
            .star_project(id, starred)
            .err()
            .map(|error| error.message());
        cx.notify();
    }

    fn move_up(&mut self, id: ProjectId, to: usize, cx: &mut Context<Self>) {
        self.problem = self
            .bardo
            .read(cx)
            .move_favorite(id, to)
            .err()
            .map(|error| error.message());
        cx.notify();
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let placeholder = tr(bardo, Text::ProjectNamePlaceholder);
        let color = bardo.next_project_color();
        // What was typed in the search box is the likeliest name.
        let typed = self.query.trim().to_owned();
        let name = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(placeholder);
            input.set_value(typed, window, cx);
            input
        });
        let subscription = cx.subscribe_in(
            &name,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.create(window, cx),
                InputEvent::Change => {
                    if let Some(form) = &mut this.form {
                        form.error = None;
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        name.update(cx, |name, cx| name.focus(window, cx));
        self.form = Some(NewProject {
            id: ProjectId::new(),
            name,
            color,
            place: None,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Asks for a folder, then hands it to `chosen`.
    fn ask_folder(
        &mut self,
        prompt: Text,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.ask_path(false, prompt, window, cx, chosen);
    }

    /// Asks for a file (`file`) or a folder, then hands it to `chosen`.
    fn ask_path(
        &mut self,
        file: bool,
        prompt: Text,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: file,
            directories: !file,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), prompt)),
        });
        self.picking = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = match asked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next().map(Ok),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(_)) => Some(Err(())),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.picking = None;
                match picked {
                    Some(Ok(path)) => chosen(this, path, window, cx),
                    Some(Err(())) => this.problem = Some(Text::FileDialogFailed),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    /// Picks where the new project's folder goes.
    fn choose_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_folder(
            Text::ProjectFolderChoose,
            window,
            cx,
            |this, place, _, _| {
                if let Some(form) = &mut this.form {
                    form.place = Some(place.clone());
                    form.error = None;
                }
                if let Some(form) = &mut this.import {
                    form.place = Some(place);
                    form.error = None;
                }
            },
        );
    }

    /// Points a project whose folder cannot be found at its folder.
    fn locate(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.ask_folder(
            Text::LocateFolderPrompt,
            window,
            cx,
            move |this, folder, _, cx| {
                this.at_desk(cx, move |desk| {
                    desk.locate(id, &folder).err().map(|error| error.message())
                });
            },
        );
    }

    /// Names the folder the open form shows, in the background, when its
    /// name or place changed since.
    fn want_folder_preview(&mut self, cx: &mut Context<Self>) {
        let typed = |name: &Entity<InputState>, cx: &App| {
            let typed = name.read(cx).value().trim().to_owned();
            if typed.is_empty() {
                "…".to_owned()
            } else {
                typed
            }
        };
        let asked = match (&self.form, &self.import) {
            (Some(form), _) => (typed(&form.name, cx), form.place.clone(), form.id),
            (None, Some(form)) => (typed(&form.name, cx), form.place.clone(), form.id),
            (None, None) => return,
        };
        // One name at a time: a share that hangs keeps one lookup waiting,
        // not one per key typed. The next is asked once it answers.
        if self.preview.asked.as_ref() == Some(&asked) || self.preview.reading.is_some() {
            return;
        }
        let namer = self.bardo.read(cx).folder_namer(asked.1.as_deref());
        let (name, id) = (asked.0.clone(), asked.2);
        self.preview.asked = Some(asked.clone());
        self.preview.reading = Some(cx.spawn(async move |this, cx| {
            let folder = cx
                .background_executor()
                .spawn(async move { namer.name(&name, id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.preview.asked.as_ref() == Some(&asked) {
                    this.preview.shown = Some(folder);
                }
                this.preview.reading = None;
                // What was typed meanwhile.
                this.want_folder_preview(cx);
                cx.notify();
            });
        }));
    }

    /// The folder the form shows: the last one named, while the next is.
    fn preview_folder(&self) -> PathBuf {
        self.preview
            .shown
            .clone()
            .unwrap_or_else(|| PathBuf::from("…"))
    }

    /// Gives a project whose folder is gone for good a new, empty folder
    /// where the user picks (#348).
    fn make_new_folder(&mut self, id: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.ask_folder(
            Text::NewProjectFolderPrompt,
            window,
            cx,
            move |this, place, _, cx| {
                this.at_desk(cx, move |desk| {
                    desk.make_new(id, &place).err().map(|error| error.message())
                });
            },
        );
    }

    /// Locates or makes a project's folder in the background, since both
    /// read the disk (#348), then shows what went wrong, if anything.
    fn at_desk(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(bardo_app::FolderDesk) -> Option<Text> + Send + 'static,
    ) {
        let desk = self.bardo.read(cx).folder_desk();
        self.picking = Some(cx.spawn(async move |this, cx| {
            let problem = cx
                .background_executor()
                .spawn(async move { work(desk) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.picking = None;
                this.bardo.update(cx, |bardo, cx| {
                    bardo.folders_changed();
                    cx.notify();
                });
                this.problem = problem;
                cx.notify();
            });
        }));
    }

    fn pick_color(&mut self, color: ProjectColor, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.form {
            form.color = color;
        }
        cx.notify();
    }

    fn cancel_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            let name = form.name.read(cx).value().trim().to_owned();
            let name = (!name.is_empty()).then(|| SharedString::from(name));
            self.leave(Away::Open(name), Self::create_now, window, cx);
        }
    }

    fn create_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.form else {
            return;
        };
        let draft = ProjectDraft {
            name: form.name.read(cx).value().to_string(),
            color: form.color,
        };
        let (id, place) = (form.id, form.place.clone());
        match self
            .bardo
            .read(cx)
            .create_project_in(draft, id, place.as_deref())
        {
            Ok(_) => {
                self.set_open(false, window, cx);
                cx.emit(ProjectSwitched);
            }
            Err(error) => {
                self.come_back();
                if let Some(form) = &mut self.form {
                    form.error = Some(error.message());
                }
                cx.notify();
            }
        }
    }

    /// Asks where to save the open project's package, then queues writing
    /// it.
    fn export(&mut self, project: ProjectId, name: &str, cx: &mut Context<Self>) {
        self.problem = None;
        self.notice = None;
        let chosen =
            cx.prompt_for_new_path(&bardo_app::backup_folder(), Some(&package_file_name(name)));
        let name = name.to_owned();
        self.picking = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.picking = None;
                match chosen {
                    Ok(Ok(Some(path))) => {
                        let started = this.bardo.update(cx, |bardo, cx| {
                            let started = bardo.export_project_package(project, path);
                            cx.notify();
                            started
                        });
                        match started {
                            Ok(_) => {
                                let bardo = this.bardo.read(cx);
                                this.notice = Some(
                                    bardo.text_with(Text::PackageExportStarted, &[("name", &name)]),
                                );
                            }
                            Err(error) => this.problem = Some(error.message()),
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => this.problem = Some(Text::FileDialogFailed),
                }
                cx.notify();
            });
        }));
    }

    /// Asks for a package, reads it, and opens the import dialog.
    fn start_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.notice = None;
        self.ask_path(
            true,
            Text::PackageImportPrompt,
            window,
            cx,
            |this, package, window, cx| {
                let offer = this.bardo.read(cx).inspect_package(&package);
                match offer {
                    Ok(offer) => this.open_import(offer, window, cx),
                    Err(error) => this.problem = Some(error.message()),
                }
            },
        );
    }

    fn open_import(&mut self, offer: PackageOffer, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = tr(self.bardo.read(cx), Text::ProjectNamePlaceholder);
        let typed = offer.name.clone();
        let name = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(placeholder);
            input.set_value(typed, window, cx);
            input
        });
        let subscription = cx.subscribe_in(
            &name,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.import(window, cx),
                InputEvent::Change => {
                    if let Some(form) = &mut this.import {
                        form.error = None;
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        name.update(cx, |name, cx| name.focus(window, cx));
        self.import = Some(ImportForm {
            color: offer.manifest.color,
            offer,
            id: ProjectId::new(),
            name,
            place: None,
            templates: Vec::new(),
            error: None,
            _subscription: subscription,
        });
    }

    fn tick_template(&mut self, kind: TemplateKind, ticked: bool, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.import {
            form.templates.retain(|other| *other != kind);
            if ticked {
                form.templates.push(kind);
            }
        }
        cx.notify();
    }

    /// Puts the dialog away, the keyboard back in the list.
    fn close_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.import = None;
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    /// Queues the import chosen in the dialog.
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.import else {
            return;
        };
        let choice = PackageChoice {
            id: form.id,
            package: form.offer.package.clone(),
            name: form.name.read(cx).value().trim().to_owned(),
            color: form.color,
            place: form.place.clone(),
            templates: form.templates.clone(),
        };
        let name = choice.name.clone();
        let queued = self.bardo.update(cx, |bardo, cx| {
            let queued = bardo.import_package(choice);
            cx.notify();
            queued
        });
        match queued {
            Ok(_) => {
                self.close_import(window, cx);
                let bardo = self.bardo.read(cx);
                self.notice = Some(bardo.text_with(Text::PackageImportStarted, &[("name", &name)]));
            }
            Err(error) => {
                if let Some(form) = &mut self.import {
                    form.error = Some(error.message());
                }
            }
        }
        cx.notify();
    }

    /// Asks for a project's folder, then relinks it or brings it back,
    /// and opens it.
    fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.notice = None;
        self.ask_folder(
            Text::OpenFolderPrompt,
            window,
            cx,
            |this, folder, window, cx| {
                // Asked before the folder is read: that alone brings a
                // deleted project back.
                let go = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    this.open_folder_now(&folder, cx)
                };
                this.leave(Away::Open(None), go, window, cx);
            },
        );
    }

    fn open_folder_now(&mut self, folder: &std::path::Path, cx: &mut Context<Self>) {
        self.come_back();
        cx.notify();
        let opened = self.bardo.update(cx, |bardo, cx| {
            let opened = bardo.open_project_folder(folder);
            cx.notify();
            opened
        });
        let (id, said) = match opened {
            Ok(FolderOpened::Relinked(id)) => (id, Text::FolderRelinked),
            Ok(FolderOpened::Imported(imported)) => (imported.project, Text::FolderReopened),
            Err(error) => {
                self.problem = Some(error.message());
                return;
            }
        };
        // It opens, and the list stays up to say what happened. An archived
        // one stays archived.
        let bardo = self.bardo.read(cx);
        let Some(project) = bardo
            .projects()
            .ok()
            .and_then(|all| all.into_iter().find(|project| project.id == id))
        else {
            self.problem = Some(Text::ProjectNotFoundAny);
            return;
        };
        let name = project.name().to_owned();
        if !project.is_active() {
            self.notice = Some(bardo.text_with(Text::FolderOpenedArchived, &[("name", &name)]));
            return;
        }
        if let Err(error) = bardo.switch_project(id) {
            self.problem = Some(error.message());
            return;
        }
        self.notice = Some(bardo.text_with(said, &[("name", &name)]));
        cx.emit(ProjectSwitched);
    }

    /// The archive dialog for the open project, once its words are settled.
    fn start_archive(
        &mut self,
        project: ProjectId,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.come_back();
            this.start_removal(project, name.clone(), RemovalMode::Archive, window, cx);
        };
        self.leave(Away::Archive, go, window, cx);
    }

    /// Opens the archive or delete dialog for `project`.
    fn start_removal(
        &mut self,
        project: ProjectId,
        name: String,
        mode: RemovalMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.clone();
        let target = Removable::Project(project);
        let panel = cx.new(|cx| RemovalPanel::new(bardo, target, mode, name, window, cx));
        let subscription = cx.subscribe_in(
            &panel,
            window,
            move |this, _, event: &RemovalEvent, window, cx| match event {
                RemovalEvent::Done(_) => {
                    this.removal = None;
                    if this.archived {
                        // Its row is gone.
                        this.kept = None;
                        this.back.set(true);
                        cx.notify();
                    } else {
                        this.set_open(false, window, cx);
                    }
                    // The open project may have changed.
                    cx.emit(ProjectSwitched);
                }
                RemovalEvent::Cancelled => {
                    this.removal = None;
                    this.kept = Some(project);
                    this.back.set(true);
                    cx.notify();
                }
            },
        );
        self.problem = None;
        self.removal = Some((panel, subscription));
        cx.notify();
    }

    fn show_archived(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.archived = shown;
        self.problem = None;
        // What was pressed is gone: the keyboard starts on *Back*, and
        // coming back on the button that led there.
        self.kept = None;
        let any = (self.bardo.read(cx).archived_projects()).is_ok_and(|all| !all.is_empty());
        self.back.set(shown || !any);
        self.archived_back.set(!shown && any);
        cx.notify();
    }

    fn unarchive(&mut self, id: ProjectId, cx: &mut Context<Self>) {
        let unarchived = self.bardo.update(cx, |bardo, cx| {
            let unarchived = bardo.unarchive_project(id);
            cx.notify();
            unarchived
        });
        match unarchived {
            // Back now: it is in the list again.
            Ok(None) => {
                self.problem = None;
                cx.emit(ProjectSwitched);
            }
            // Back once its media is unpacked.
            Ok(Some(_)) => self.problem = Some(Text::UnarchiveUnpacking),
            Err(error) => self.problem = Some(error.message()),
        }
        cx.notify();
    }

    /// The button the popover hangs from: the open project's color and
    /// name, or that there is none yet.
    fn trigger(&self, open: Option<&Project>, narrow: bool, cx: &App) -> Button {
        let bardo = self.bardo.read(cx);
        let label = match open {
            Some(project) => SharedString::from(project.name().to_owned()),
            None if bardo.loose_open() => tr(bardo, Text::LooseSwitcherRow),
            None => tr(bardo, Text::SwitcherNoProject),
        };
        kit::button_holding(
            "project-switcher",
            tr(bardo, Text::SwitcherOpen),
            kit::Rank::Quiet,
        )
        .child(
            h_flex()
                .gap(kit::scaled(6.))
                .items_center()
                // In a narrow window the name gives way to the title
                // bar's drag area, and ends in "…" sooner.
                .max_w(kit::scaled(if narrow { 160. } else { 260. }))
                .children(open.map(|project| kit::project_swatch(project.details.color(), 10.)))
                .child(div().truncate().text_body().font_semibold().child(label))
                .child(Icon::new(IconName::ChevronsUpDown).size(kit::scaled(12.))),
        )
    }

    /// How many channels the open project has (how many loose videos
    /// there are, on those), said beside the button.
    fn channel_count(&self, cx: &App) -> Option<SharedString> {
        let bardo = self.bardo.read(cx);
        if bardo.loose_open() {
            return Some(SharedString::from(loose_count_text(
                bardo,
                bardo.loose_video_count(),
            )));
        }
        let open = bardo.open_project().ok().flatten()?;
        let count = bardo
            .project_channels(open.id)
            .map(|c| c.len())
            .unwrap_or(0);
        Some(SharedString::from(channel_count_text(bardo, count)))
    }

    /// One project row: its color, name, channels and when it was opened;
    /// a star on favorites and recent ones, and a way up on favorites.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        project: &Project,
        count: usize,
        open: Option<ProjectId>,
        favorite_at: Option<usize>,
        starrable: bool,
        unreachable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let id = project.id;
        let starred = project.favorite.is_some();
        let selected = open == Some(id);
        let key = id.to_string();
        let star = starrable.then(|| {
            let (icon, label) = if starred {
                (IconName::StarFill, Text::SwitcherUnstar)
            } else {
                (IconName::Star, Text::SwitcherStar)
            };
            kit::icon_button(
                SharedString::from(format!("project-star-{key}")),
                icon,
                tr(bardo, label),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.star(id, !starred, cx);
            }))
            .into_any_element()
        });
        let up = favorite_at.filter(|at| *at > 0).map(|at| {
            kit::icon_button(
                SharedString::from(format!("project-up-{key}")),
                IconName::ArrowUp,
                tr(bardo, Text::SwitcherMoveUp),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.move_up(id, at - 1, cx);
            }))
            .into_any_element()
        });
        let opened = match project.opened_at {
            Some(_) => None,
            None => Some(tr(bardo, Text::ProjectNeverOpened)),
        };
        let lost = unreachable.then(|| {
            h_flex()
                .gap_1()
                .items_center()
                .text_caption()
                .text_color(t.warning)
                .child(Icon::new(IconName::TriangleAlert).size(kit::scaled(12.)))
                .child(tr(bardo, Text::FolderNotFound))
        });
        kit::press_on(
            h_flex(),
            SharedString::from(format!("project-row-{key}")),
            project.name().to_owned(),
        )
        .chosen(selected)
        .px_2()
        .py_1()
        .gap_2()
        .items_center()
        .rounded(t.radius)
        .cursor_pointer()
        .text_body()
        .when(selected, |row| row.bg(t.selected))
        .when(!selected, |row| row.hover(|row| row.bg(t.hover)))
        .child(kit::project_swatch(project.details.color(), 10.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .when(selected, |name| name.font_semibold())
                        .child(SharedString::from(project.name().to_owned())),
                )
                .child(div().text_caption().text_color(t.text2).truncate().child(
                    SharedString::from(match opened {
                        Some(never) => {
                            format!("{} · {never}", channel_count_text(bardo, count))
                        }
                        None => channel_count_text(bardo, count),
                    }),
                ))
                .children(lost),
        )
        .children(up)
        .children(star)
        .children(selected.then(|| self.open_project_menu(project, unreachable, cx)))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.switch(id, window, cx);
        }))
        .into_any_element()
    }

    /// Keeps the popover open while a menu of it is.
    fn while_menu_open(&self, cx: &mut Context<Self>) -> kit::OnOpen {
        let this = cx.entity().downgrade();
        Rc::new(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.menu_open = open;
                cx.notify();
            });
        })
    }

    /// What is done to the open project, on its row.
    fn open_project_menu(
        &self,
        project: &Project,
        unreachable: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on_open = self.while_menu_open(cx);
        let weak = cx.entity().downgrade();
        let run = move |act: fn(&mut Self, ProjectId, String, &mut Window, &mut Context<Self>)| {
            let (this, id, name) = (weak.clone(), project.id, project.name().to_owned());
            move |window: &mut Window, cx: &mut App| {
                let name = name.clone();
                let _ = this.update(cx, |this, cx| act(this, id, name, window, cx));
            }
        };
        let bardo = self.bardo.read(cx);
        let folder = bardo.project_folder(project.id).filter(|_| !unreachable);
        let exporting = bardo.project_export_job(project.id).is_some();
        let mut items = Vec::new();
        if let Some(folder) = folder {
            items.push(MoreItem::new(
                tr(bardo, Text::ShowFolder),
                IconName::FolderOpen,
                move |_, cx| cx.open_with_system(&folder),
            ));
        }
        items.extend([
            MoreItem::new(
                tr(bardo, Text::SwitcherProjectKeys),
                IconName::Settings,
                run(|this, _, _, window, cx| {
                    this.set_open(false, window, cx);
                    crate::guide::go(
                        bardo_app::GuidePlace::Settings(bardo_app::SettingsTab::Project),
                        window,
                        cx,
                    );
                }),
            ),
            MoreItem::new(
                tr(bardo, Text::SwitcherExportProject),
                IconName::ArrowUp,
                run(|this, id, name, _, cx| this.export(id, &name, cx)),
            )
            .disabled(exporting.then(|| tr(bardo, Text::SwitcherExporting))),
            MoreItem::new(
                tr(bardo, Text::SwitcherArchiveProject),
                IconName::Inbox,
                run(|this, id, name, window, cx| this.start_archive(id, name, window, cx)),
            ),
            MoreItem::new(
                tr(bardo, Text::SwitcherDeleteProject),
                IconName::Delete,
                run(|this, id, name, window, cx| {
                    this.start_removal(id, name, RemovalMode::Delete, window, cx)
                }),
            )
            .separated(),
        ]);
        let menu = kit::more_menu_in_panel(
            More {
                back: Some(Rc::clone(&self.back)),
                id: "project-more".into(),
                name: tr(bardo, Text::VideoMoreActions),
                items,
            },
            on_open,
        );
        // The row opens its project on a click; its menu does not.
        div()
            .id("project-more-box")
            .debug_selector(|| "project-more".into())
            .flex_none()
            .keeps_presses()
            .child(menu)
            .into_any_element()
    }

    /// *Open or import…*: a project from its folder or from a package.
    fn open_or_import(&self, cx: &mut Context<Self>) -> Div {
        let on_open = self.while_menu_open(cx);
        let this = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let folder = tr(bardo, Text::SwitcherOpenFolder);
        let package = tr(bardo, Text::SwitcherImportPackage);
        let button = kit::button_with_icon(
            "project-open-or-import",
            IconName::FolderOpen,
            tr(bardo, Text::SwitcherOpenOrImport),
            kit::Rank::Quiet,
        )
        .disabled(self.picking.is_some());
        kit::menu_line_start(
            kit::menu_button(
                button,
                "project-open-or-import",
                tr(bardo, Text::SwitcherOpenOrImportTip),
                move |menu, _, _| {
                    let (from_folder, from_package) = (this.clone(), this.clone());
                    menu.item(
                        kit::menu_item(folder.clone()).on_click(move |_, window, cx| {
                            let _ = from_folder.update(cx, |this, cx| this.open_folder(window, cx));
                        }),
                    )
                    .item(
                        kit::menu_item(package.clone()).on_click(move |_, window, cx| {
                            let _ =
                                from_package.update(cx, |this, cx| this.start_import(window, cx));
                        }),
                    )
                },
            )
            .on_open(on_open),
        )
    }

    fn group(&self, title: Text, rows: Vec<AnyElement>, cx: &App) -> Option<AnyElement> {
        if rows.is_empty() {
            return None;
        }
        Some(
            v_flex()
                .gap(kit::scaled(2.))
                .child(
                    div()
                        .px_2()
                        .pt_1()
                        .text_caption()
                        .font_semibold()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(self.bardo.read(cx), title)),
                )
                .child(v_flex().gap(kit::scaled(2.)).children(rows))
                .into_any_element(),
        )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let open = bardo
            .open_project()
            .ok()
            .flatten()
            .map(|project| project.id);
        let list = match bardo.project_list(&self.query) {
            Ok(list) => list,
            Err(_) => {
                return kit::notice(kit::Tone::Danger, tr(bardo, Text::ProjectListNotLoaded), cx)
                    .into_any_element();
            }
        };
        let none_at_all = bardo.projects().map(|all| all.is_empty()).unwrap_or(true);
        // Counted once for every row, rather than reading the channels per row.
        let mut counts: HashMap<ProjectId, usize> = HashMap::new();
        for channel in bardo.all_channels().unwrap_or_default() {
            *counts.entry(channel.project).or_default() += 1;
        }
        let count = |id: ProjectId| counts.get(&id).copied().unwrap_or(0);
        let unreachable: HashSet<ProjectId> = bardo.unreachable_projects();
        let lost = |id: ProjectId| unreachable.contains(&id);
        let favorites: Vec<AnyElement> = list
            .favorites
            .iter()
            .enumerate()
            // Reordering only makes sense on the whole list.
            .map(|(at, project)| {
                let at = self.query.trim().is_empty().then_some(at);
                self.row(
                    project,
                    count(project.id),
                    open,
                    at,
                    true,
                    lost(project.id),
                    cx,
                )
            })
            .collect();
        let recent: Vec<AnyElement> = list
            .recent
            .iter()
            .map(|project| {
                self.row(
                    project,
                    count(project.id),
                    open,
                    None,
                    true,
                    lost(project.id),
                    cx,
                )
            })
            .collect();
        let all: Vec<AnyElement> = list
            .all
            .iter()
            .map(|project| {
                self.row(
                    project,
                    count(project.id),
                    open,
                    None,
                    true,
                    lost(project.id),
                    cx,
                )
            })
            .collect();
        // *No project* closes the list, unless a search narrows it.
        let loose = self.query.trim().is_empty().then(|| self.loose_row(cx));
        let bardo = self.bardo.read(cx);
        let empty = if none_at_all {
            Some(tr(bardo, Text::SwitcherEmpty))
        } else if list.is_empty() {
            Some(tr(bardo, Text::SwitcherNoMatch))
        } else {
            None
        };
        let problem = self
            .problem
            .map(|problem| kit::said(kit::Tone::Danger, problem, bardo, cx));
        let notice = self
            .notice
            .clone()
            .map(|notice| kit::notice(kit::Tone::Info, notice, cx));
        let new_label = tr(bardo, Text::SwitcherNewProject);
        let missing = open
            .filter(|id| lost(*id))
            .and_then(|id| Some((id, bardo.project_folder(id)?)));
        let missing_part = missing.map(|(id, folder)| {
            v_flex()
                .gap_2()
                .child(kit::notice(
                    kit::Tone::Warning,
                    bardo.text_with(
                        Text::FolderNotFoundHint,
                        &[("folder", &folder.display().to_string())],
                    ),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            kit::button(
                                "project-locate",
                                tr(bardo, Text::LocateFolder),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.locate(id, window, cx);
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "project-make-new-folder",
                                tr(bardo, Text::NewProjectFolder),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.make_new_folder(id, window, cx);
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::NewProjectFolderHint)),
                )
        });
        let archived_count = bardo
            .archived_projects()
            .map(|archived| archived.len())
            .unwrap_or(0);
        let archived_label = SharedString::from(bardo.text_with(
            Text::SwitcherArchivedProjects,
            &[("n", &archived_count.to_string())],
        ));
        v_flex()
            .gap_2()
            .child(kit::input(&self.search).cleanable(true))
            .child(
                v_flex()
                    .id("project-switcher-list")
                    .max_h(kit::scaled(380.))
                    .scrolls_y()
                    .gap_2()
                    // In the list's own room: under it, a long path left
                    // what follows below the window.
                    .children(missing_part)
                    // One list, whatever its headings: the arrows go on from
                    // one to the next.
                    .child(kit::grouped(
                        kit::Ways::Column,
                        v_flex()
                            .gap_2()
                            .children(self.group(Text::SwitcherFavorites, favorites, cx))
                            .children(self.group(Text::SwitcherRecent, recent, cx))
                            .children(self.group(Text::SwitcherAll, all, cx))
                            .children(loose),
                    ))
                    .children(empty.map(|text| {
                        div()
                            .px_2()
                            .py_1()
                            .text_body()
                            .text_color(t.text2)
                            .child(text)
                    })),
            )
            .children(problem)
            .children(notice)
            .child(div().h(t.border_width).bg(t.border))
            .child(
                v_flex()
                    .items_start()
                    .child(kit::line_start(
                        kit::button_with_icon(
                            "project-new",
                            IconName::Plus,
                            new_label,
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.start_new(window, cx);
                            },
                        )),
                    ))
                    .child(self.open_or_import(cx))
                    .children((archived_count > 0).then(|| {
                        kit::line_start(
                            kit::button_with_icon(
                                "project-archived",
                                IconName::Inbox,
                                archived_label,
                                kit::Rank::Quiet,
                            )
                            .taking_focus(&self.archived_back)
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.show_archived(true, cx);
                                },
                            )),
                        )
                        .debug_selector(|| "project-archived".into())
                    })),
            )
            .into_any_element()
    }

    /// *Archived projects*: each with its color and name, whether its
    /// media is compressed, and *Unarchive* and *Delete…*.
    fn render_archived(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let archived = bardo.archived_projects().unwrap_or_default();
        let rows: Vec<AnyElement> = archived
            .into_iter()
            .map(|archived| self.archived_row(archived, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let empty = rows.is_empty().then(|| {
            div()
                .px_2()
                .text_body()
                .text_color(t.text2)
                .child(tr(bardo, Text::ArchivedProjectsEmpty))
        });
        let problem = self
            .problem
            .map(|problem| kit::said(kit::Tone::Info, problem, bardo, cx));
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div().debug_selector(|| "project-back".into()).child(
                            kit::icon_button(
                                "project-archived-back",
                                IconName::ChevronLeft,
                                tr(bardo, Text::SwitcherBack),
                                kit::Rank::Quiet,
                            )
                            .with_button(|button| match self.kept {
                                Some(_) => button,
                                None => button.taking_focus(&self.back),
                            })
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.show_archived(false, cx);
                                },
                            )),
                        ),
                    )
                    .child(kit::section_heading(tr(bardo, Text::ArchivedProjectsTitle))),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::ArchivedProjectsHint)),
            )
            .child(
                v_flex()
                    .id("project-archived-list")
                    .max_h(kit::scaled(380.))
                    .scrolls_y()
                    .gap_1()
                    .child(kit::grouped(
                        kit::Ways::Column,
                        v_flex().gap_1().children(rows),
                    ))
                    .children(empty),
            )
            .children(problem)
            .into_any_element()
    }

    fn archived_row(&self, archived: ArchivedProject, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let ArchivedProject {
            project,
            packed,
            busy,
        } = archived;
        let (id, name) = (project.id, project.name().to_owned());
        let key = id.to_string();
        let state = if busy {
            Some(tr(bardo, Text::ArchivedBusy))
        } else if packed {
            Some(tr(bardo, Text::ArchivedPacked))
        } else {
            None
        };
        h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .items_center()
            .rounded(t.radius)
            .text_body()
            .child(kit::project_swatch(project.details.color(), 10.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(SharedString::from(name.clone())))
                    .children(
                        state.map(|state| div().text_caption().text_color(t.text2).child(state)),
                    ),
            )
            .child(
                kit::button_with_icon(
                    SharedString::from(format!("project-unarchive-{key}")),
                    IconName::Undo,
                    tr(bardo, Text::Unarchive),
                    kit::Rank::Quiet,
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.unarchive(id, cx);
                })),
            )
            .child(
                div().debug_selector(|| "project-delete".into()).child(
                    kit::icon_button(
                        SharedString::from(format!("project-delete-{key}")),
                        IconName::Delete,
                        tr(bardo, Text::DeleteAction),
                        kit::Rank::Quiet,
                    )
                    .with_button(|button| match self.kept == Some(id) {
                        true => button.taking_focus(&self.back),
                        false => button,
                    })
                    .disabled(busy)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.start_removal(id, name.clone(), RemovalMode::Delete, window, cx);
                        },
                    )),
                ),
            )
            .into_any_element()
    }

    fn render_form(&self, form: &NewProject, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let swatches: Vec<AnyElement> = ProjectColor::ALL
            .into_iter()
            .map(|color| {
                let picked = form.color == color;
                kit::press(
                    SharedString::from(format!("project-color-{}", color.code())),
                    tr(bardo, Text::ProjectColorName(color)),
                )
                .chosen(picked)
                .tipped()
                .ringed(t.text, kit::fixed(SWATCH_CORNER))
                .p(kit::scaled(3.))
                .rounded_full()
                .border_2()
                .border_color(if picked {
                    t.focus
                } else {
                    gpui_kit::transparent_black()
                })
                .cursor_pointer()
                .child(kit::project_swatch(color, 16.))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.pick_color(color, cx);
                }))
                .into_any_element()
            })
            .collect();
        let error = form
            .error
            .map(|error| kit::field_refusal(error, bardo, cx).into_any_element());
        let folder = self.preview_folder();
        let folder_field = kit::field(
            tr(bardo, Text::ProjectFolderLabel),
            None,
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_caption()
                                .text_color(t.text2)
                                .truncate()
                                .child(SharedString::from(folder.display().to_string())),
                        )
                        .child(
                            kit::button(
                                "project-new-folder",
                                tr(bardo, Text::ProjectFolderChoose),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.choose_place(window, cx);
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::ProjectFolderHint)),
                )
                .into_any_element(),
            None,
        );
        v_flex()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::NewProjectTitle)))
            .child(
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::NewProjectHint)),
            )
            .child(kit::field(
                tr(bardo, Text::ProjectNameLabel),
                None,
                kit::input(&form.name).into_any_element(),
                error,
            ))
            .child(kit::field(
                tr(bardo, Text::ProjectColorLabel),
                None,
                kit::grouped(
                    kit::Ways::Both,
                    h_flex().gap_1().flex_wrap().children(swatches),
                ),
                None,
            ))
            .child(folder_field)
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "project-new-cancel",
                            tr(bardo, Text::ProjectFormCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.cancel_new(window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "project-new-create",
                            tr(bardo, Text::CreateProject),
                            kit::Lead::Dialog,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.create(window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The import dialog: the new project's name, color and folder, what
    /// the package holds, and which of its global templates come in as
    /// the project's own.
    fn render_import(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = &self.import else {
            return div().into_any_element();
        };
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let manifest = &form.offer.manifest;
        let error = form
            .error
            .map(|error| kit::field_refusal(error, bardo, cx).into_any_element());
        let folder = self.preview_folder();
        let swatches: Vec<AnyElement> = ProjectColor::ALL
            .into_iter()
            .map(|color| {
                let picked = form.color == color;
                kit::press(
                    SharedString::from(format!("project-import-color-{}", color.code())),
                    tr(bardo, Text::ProjectColorName(color)),
                )
                .chosen(picked)
                .tipped()
                .ringed(t.text, kit::fixed(SWATCH_CORNER))
                .p(kit::scaled(3.))
                .rounded_full()
                .border_2()
                .border_color(if picked {
                    t.focus
                } else {
                    gpui_kit::transparent_black()
                })
                .cursor_pointer()
                .child(kit::project_swatch(color, 16.))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(form) = &mut this.import {
                        form.color = color;
                    }
                    cx.notify();
                }))
                .into_any_element()
            })
            .collect();
        let templates: Vec<AnyElement> = manifest
            .contents
            .global_templates
            .iter()
            .map(|&kind| {
                kit::checkbox(
                    SharedString::from(format!("project-import-template-{}", kind.code())),
                    tr(bardo, Text::TemplateKindName(kind)),
                    form.templates.contains(&kind),
                )
                .on_click(cx.listener(move |this, ticked: &bool, _, cx| {
                    this.tick_template(kind, *ticked, cx);
                }))
                .into_any_element()
            })
            .collect();
        let templates_field = (!templates.is_empty()).then(|| {
            kit::field(
                tr(bardo, Text::ImportPackageTemplates),
                None,
                v_flex()
                    .gap_1()
                    .children(templates)
                    .child(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::ImportPackageTemplatesHint)),
                    )
                    .into_any_element(),
                None,
            )
        });
        let title = bardo.text_with(Text::ImportPackageTitle, &[("name", &manifest.name)]);
        let asked = v_flex()
            .id("project-import")
            .gap_3()
            .max_h(kit::scaled(460.))
            .scrolls_y()
            .child(kit::section_heading(title))
            .child(
                v_flex()
                    .gap_1()
                    .text_caption()
                    .text_color(t.text2)
                    .child(SharedString::from(bardo.package_from_text(manifest)))
                    .child(SharedString::from(bardo.package_contents_text(manifest)))
                    .child(tr(bardo, Text::ImportPackageHint)),
            )
            .child(kit::field(
                tr(bardo, Text::ProjectNameLabel),
                None,
                kit::input(&form.name).into_any_element(),
                error,
            ))
            .child(kit::field(
                tr(bardo, Text::ProjectColorLabel),
                None,
                kit::grouped(
                    kit::Ways::Both,
                    h_flex().gap_1().flex_wrap().children(swatches),
                ),
                None,
            ))
            .child(kit::field(
                tr(bardo, Text::ProjectFolderLabel),
                None,
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_caption()
                            .text_color(t.text2)
                            .truncate()
                            .child(SharedString::from(folder.display().to_string())),
                    )
                    .child(
                        kit::button(
                            "project-import-folder",
                            tr(bardo, Text::ProjectFolderChoose),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.choose_place(window, cx);
                            },
                        )),
                    )
                    .into_any_element(),
                None,
            ))
            .children(templates_field);
        // The buttons stay in sight, whatever the package brings.
        v_flex()
            .gap_3()
            .child(asked)
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "project-import-cancel",
                            tr(bardo, Text::ProjectFormCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.close_import(window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "project-import-confirm",
                            tr(bardo, Text::ImportPackageConfirm),
                            kit::Lead::Dialog,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.import(window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The popover's content: the list, or the new project form.
    fn render_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let body = match (&self.removal, &self.form) {
            (Some((panel, _)), _) => panel.clone().into_any_element(),
            (None, Some(form)) => self.render_form(form, cx),
            (None, None) if self.import.is_some() => self.render_import(cx),
            (None, None) if self.archived => self.render_archived(cx),
            (None, None) => self.render_list(cx),
        };
        // Tab goes round inside it, both ways: out of it, the keyboard was
        // on what the list still lay over.
        let panel = div()
            .id("project-switcher-panel")
            .key_context(kit::IN_POPOVER)
            .w(kit::scaled(WIDTH))
            .child(body);
        kit::dialog(panel, &self.focus)
    }
}

/// "No loose video", "1 loose video", "3 loose videos".
fn loose_count_text(bardo: &Bardo, count: usize) -> String {
    match count {
        0 => bardo.text(Text::LooseCountNone).into_owned(),
        1 => bardo.text(Text::LooseCountOne).into_owned(),
        n => bardo.text_with(Text::LooseCountMany, &[("n", &n.to_string())]),
    }
}

/// "No channel", "1 channel", "3 channels".
fn channel_count_text(bardo: &Bardo, count: usize) -> String {
    match count {
        0 => bardo.text(Text::ProjectChannelsNone).into_owned(),
        1 => bardo.text(Text::ProjectChannelsOne).into_owned(),
        n => bardo.text_with(Text::ProjectChannelsMany, &[("n", &n.to_string())]),
    }
}

impl Render for ProjectSwitcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open_project = self.bardo.read(cx).open_project().ok().flatten();
        // Under 960 px of window the title bar has no room for the count
        // beside the name: it goes in the button's tooltip.
        let narrow = !crate::layout::window_class(cx).navigation_whole();
        let trigger = self.trigger(open_project.as_ref(), narrow, cx);
        let name = tr(self.bardo.read(cx), Text::SwitcherOpen);
        let count = self.channel_count(cx);
        // The tooltip says the count too: the bar may have no room for it.
        let (name, count) = match count {
            Some(count) if narrow => (SharedString::from(format!("{name} · {count}")), None),
            Some(count) => (SharedString::from(format!("{name} · {count}")), Some(count)),
            None => (name, None),
        };
        // Whole or not at all: where the bar is short, the count leaves
        // before the name shortens, never cut to half a word (#638).
        let count = count.map(|count| {
            kit::whole_or_none(
                div()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .whitespace_nowrap()
                    .child(count),
            )
        });
        let this = cx.entity();
        let on_change = cx.entity().downgrade();
        let popover = Popover::new("project-switcher-popover")
            .open(self.open)
            .overlay_closable(!self.menu_open)
            .on_open_change(move |open, window, cx| {
                let open = *open;
                let _ = on_change.update(cx, |this, cx| this.set_open(open, window, cx));
            })
            .trigger(trigger)
            .content(move |_, _, cx| {
                this.update(cx, |this, cx| {
                    this.want_folder_preview(cx);
                    this.render_panel(cx)
                })
            });
        kit::anchor(
            TourAnchor::Control(Control::OpenProject),
            h_flex()
                .gap_2()
                .items_center()
                // The trigger is the popover's own button, so the box
                // around it says what it opens.
                .child(
                    div()
                        .id("project-switcher-tip")
                        .child(popover)
                        .when(!self.open, |boxed| boxed.tooltip(kit::tip(name))),
                )
                .children(count),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

    use super::*;

    /// The switcher open over the showcase's projects, one of them open.
    fn open<'a>(
        folder: &std::path::Path,
        cx: &'a mut TestAppContext,
    ) -> (Entity<ProjectSwitcher>, &'a mut VisualTestContext) {
        let bardo = crate::headless::showcase(folder);
        cx.update(|cx| {
            gpui_kit::init(cx);
            let choices = crate::appearance::Choices::of(&bardo);
            crate::appearance::init(bardo_app::bardo_domain::UiStyle::Bancada, choices, cx);
            crate::layout::follow(&bardo, cx);
        });
        let (switcher, cx) = cx.add_window_view(|window, cx| {
            let bardo = cx.new(|_| bardo);
            ProjectSwitcher::new(bardo, window, cx)
        });
        switcher.update_in(cx, |this, window, cx| this.set_open(true, window, cx));
        cx.run_until_parked();
        (switcher, cx)
    }

    /// Issue #880: the list ended in nine buttons of one weight, *Archived
    /// projects (0)* among them.
    #[gpui_kit::test]
    fn the_archived_projects_are_offered_while_there_are_some(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (switcher, cx) = open(folder.path(), cx);
        assert!(cx.debug_bounds("project-archived").is_none());

        switcher.update(cx, |this, cx| {
            this.bardo.update(cx, |bardo, cx| {
                let id = bardo.open_project().unwrap().unwrap().id;
                bardo.archive_project(id, false).unwrap();
                cx.notify();
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("project-archived").is_some());
    }

    #[gpui_kit::test]
    fn the_open_projects_menu_keeps_the_list_open(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (switcher, cx) = open(folder.path(), cx);
        let more = cx.debug_bounds("project-more").expect("the row's menu");
        cx.simulate_click(more.center(), Modifiers::default());
        cx.run_until_parked();
        switcher.read_with(cx, |this, _| assert!(this.open && this.menu_open));

        // Closing the menu leaves the list as it was.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        switcher.read_with(cx, |this, _| assert!(this.open && !this.menu_open));
    }

    /// A project whose folder is gone says so over the list, which gives it
    /// the room: what comes after the list stays in the window.
    #[gpui_kit::test]
    fn a_lost_folder_keeps_the_ways_out_in_the_window(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (shell, cx) = crate::attention_tests::shell_on(folder.path(), cx);
        let (bardo, switcher) =
            shell.read_with(cx, |shell, _| (shell.bardo(), shell.switcher_for_tests()));
        bardo.read_with(cx, |bardo, _| {
            let open = bardo.open_project().unwrap().unwrap().id;
            let kept = bardo.project_folder(open).unwrap();
            std::fs::rename(&kept, kept.with_extension("moved")).unwrap();
            bardo.check_folders_now();
            assert!(bardo.unreachable_projects().contains(&open));
        });
        for style in bardo_app::bardo_domain::UiStyle::ALL {
            cx.update(|_, cx| crate::layout::show(*style, style.scenes(), cx));
            for (width, height) in [(1260., 780.), (640., 600.)] {
                cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(height)));
                switcher.update_in(cx, |it, window, cx| it.show(window, cx));
                cx.run_until_parked();
                for id in ["project-locate", "project-new"] {
                    let at = cx.debug_bounds(id).expect(id);
                    let said = format!("{style:?} at {width}: {id} at {at:?}");
                    assert!(at.bottom() <= kit::fixed(height), "{said}");
                }
                switcher.update_in(cx, |it, window, cx| it.put_away(window, cx));
            }
        }
    }
}
