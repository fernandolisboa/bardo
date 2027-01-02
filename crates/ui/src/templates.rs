//! Templates screen: the prompts Bardo sends to the AI, one template per
//! kind (the script, the scene plan's image prompts). The versions are the
//! collection and the editor its inspector: it holds the current version's
//! text; picking an older version loads its text, and saving always creates
//! the next version. On a project's entry it edits the template that
//! project uses, its own or the global one, and says which; on the Global
//! library's tab it edits the global templates (#339).

use bardo_app::bardo_domain::{
    LibraryItem, LibraryKind, ProjectId, TemplateField, TemplateFieldError, TemplateKind,
    TemplateSource, TemplateVersion, TemplateVersionId,
};
use std::rc::Rc;

use bardo_app::{
    BarSaid, Bardo, Control, Destination, MainSave, SaveBar, SaveBlock, TemplateError, Text,
    TourAnchor, default_template,
};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, ScrollHandle, SharedString, Subscription,
    Window, div,
};

use crate::appearance::look;
use crate::kit::{self, Tone};
use crate::kit::{As, Spoken as _, TextRoles as _};
use crate::leaving::{self, Leaving, RecordForm};
use crate::library::{self, LibraryScope};
use crate::parts::{
    Collection, CollectionKind, Form, FormField, FormHeading, Header, Inspector, InspectorSection,
    More, ScreenParts, Tile,
};
use crate::sharing::{self, ImportPanel, SharingEvent, SharingPanel};
use crate::shell::tr;
use crate::{guide, layout};

/// The versions listed before *All versions*: the newest ones.
const VERSIONS_LISTED: usize = 3;

/// The editor's two texts, not saved.
struct Typed {
    instructions: String,
    prompt: String,
    /// The version in use as it was read; none where they were typed over
    /// an older one.
    read: Option<(String, String)>,
}

impl Typed {
    /// The texts for the editor, with `now` the version in use. Typed over
    /// the version in use, a text left as it was follows it when a newer
    /// one was saved elsewhere (#1008). Over an older one, both texts are
    /// the user's choice.
    fn over(self, now: &TemplateVersion) -> (String, String) {
        let Some((instructions, prompt)) = self.read else {
            return (self.instructions, self.prompt);
        };
        let now = texts_of(now);
        let follow = |typed: String, read: String, now: String| match typed.trim() == read {
            true if now != read => now,
            _ => typed,
        };
        (
            follow(self.instructions, instructions, now.0),
            follow(self.prompt, prompt, now.1),
        )
    }
}

fn texts_of(version: &TemplateVersion) -> (String, String) {
    let body = &version.body;
    (body.instructions().to_owned(), body.prompt().to_owned())
}

pub struct TemplatesScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
    bardo: Entity<Bardo>,
    scope: LibraryScope,
    /// The project whose template the screen edits (`None`: the global
    /// one).
    owner: Option<ProjectId>,
    /// A project entry with no project open.
    no_project: bool,
    kind: TemplateKind,
    /// Whose template of `kind` the owner uses.
    source: TemplateSource,
    /// The projects a save of the global template would change, shown
    /// before it goes through.
    confirm: Option<Vec<String>>,
    /// Newest first; the first is the current version.
    versions: Vec<TemplateVersion>,
    /// The version whose text the editor started from.
    base: Option<TemplateVersionId>,
    /// Whether every version is listed, not only the newest few.
    all_versions: bool,
    instructions: Entity<TextareaState>,
    prompt: Entity<TextareaState>,
    errors: Vec<TemplateFieldError>,
    error: Option<Text>,
    /// What the last save said.
    notice: Option<SharedString>,
    /// Scrolls the editor, so a tour can bring its parts into view.
    scroll: ScrollHandle,
    /// The project's own template's sharing, below the editor.
    sharing: Entity<SharingPanel>,
    /// *Import from another project* and *Open item file…*, in the
    /// template's *more* menu; the panel draws what an import opens.
    import: Entity<ImportPanel>,
    _subscriptions: Vec<Subscription>,
}

impl TemplatesScreen {
    /// *Save*, with the question about the projects that use it accepted.
    #[cfg(test)]
    pub(crate) fn accept_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(true, window, cx);
    }

    /// *Save*, before any question is answered.
    #[cfg(test)]
    pub(crate) fn save_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(false, window, cx);
        assert!(self.confirm.is_some() || self.error.is_none());
    }

    /// Two fields of the form.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<TextareaState>, Entity<TextareaState>) {
        (self.instructions.clone(), self.prompt.clone())
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    pub fn new(
        bardo: Entity<Bardo>,
        scope: LibraryScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let instructions = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12));
        let prompt = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 16));
        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "template-sharing"));
        let import = cx.new(|_| {
            ImportPanel::new(bardo.clone(), "template-import", LibraryKind::Template).in_menu()
        });
        let subscriptions = vec![
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
        ];
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            scope,
            owner: None,
            no_project: false,
            kind: TemplateKind::Script,
            source: TemplateSource::Global,
            confirm: None,
            versions: Vec::new(),
            base: None,
            all_versions: false,
            instructions,
            prompt,
            errors: Vec::new(),
            error: None,
            notice: None,
            scroll: ScrollHandle::new(),
            sharing,
            import,
            _subscriptions: subscriptions,
        };
        screen.reload(window, cx);
        screen
    }

    /// Re-reads the versions and puts the current one in the editor.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_again(None, window, cx);
    }

    /// Reads what is saved, into the editor; `typed`, what is typed and not
    /// saved, stays there, with its caret and its scroll.
    fn read_again(&mut self, typed: Option<Typed>, window: &mut Window, cx: &mut Context<Self>) {
        let (owner, no_project) = self.scope.owner(self.bardo.read(cx));
        if owner != self.owner {
            self.notice = None;
        }
        (self.owner, self.no_project) = (owner, no_project);
        self.confirm = None;
        match self.bardo.read(cx).template_in_use(self.kind, self.owner) {
            Ok(in_use) => {
                self.source = in_use.source;
                self.versions = in_use.versions;
                self.error = None;
                if let Some(current) = self.versions.first().cloned() {
                    self.confirm = None;
                    self.base = Some(current.id);
                    let (instructions, prompt) = match typed {
                        Some(typed) => typed.over(&current),
                        None => texts_of(&current),
                    };
                    self.fill(instructions, prompt, window, cx);
                }
            }
            Err(error) => {
                self.versions.clear();
                self.error = Some(match error {
                    bardo_app::TemplateError::Repository(_) => Text::TemplatesNotLoaded,
                    other => other.message(),
                });
            }
        }
        // Only a project's own template takes part in sharing.
        let shown = self
            .owner
            .filter(|_| self.source == TemplateSource::Project)
            .map(|project| (LibraryItem::template(project, self.kind), String::new()));
        self.sharing
            .update(cx, |sharing, cx| sharing.show(shown, cx));
        let project_scope = self.scope == LibraryScope::Project;
        self.import.update(cx, |import, cx| {
            import.set_owner(owner, project_scope, cx);
            import.set_kind(LibraryKind::Template, cx);
        });
        cx.notify();
    }

    /// What the last action said goes, wherever it stands: another begins
    /// (#1078).
    fn quiet(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        sharing::hush(&self.sharing, &self.import, cx);
    }

    /// A sharing change: the template re-reads; an arrived one shows its
    /// kind.
    fn shared_changed(&mut self, event: SharingEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let SharingEvent::Acted(panel) = event {
            self.notice = None;
            sharing::hush_other(panel, &self.sharing, &self.import, cx);
            cx.notify();
            return;
        }
        if let SharingEvent::Show(LibraryItem::Template { kind, .. }) = event {
            let name = tr(self.bardo.read(cx), Text::TemplateKindName(kind));
            let say = sharing::say_again(&self.import, cx);
            let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.kind = kind;
                this.reload(window, cx);
                say(cx);
            };
            leaving::ask(self, Some(name), go, window, cx);
            return;
        }
        // Marking, unlinking or making it global keeps unsaved text.
        self.reload_as_typed(window, cx);
        sharing::heard(&self.sharing, cx);
    }

    /// The place comes back on screen: [`Self::reload`], with what is typed
    /// and not saved kept while the same project is open.
    pub fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // With no project open the editor had the global text, which a first
        // project uses too.
        if self.no_project || self.scope.owner(self.bardo.read(cx)).0 == self.owner {
            self.reload_as_typed(window, cx);
        } else {
            self.reload(window, cx);
        }
    }

    /// [`Self::reload`], with what is typed and not saved kept in the
    /// editor.
    fn reload_as_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edited = self.differs(self.base, cx);
        let typed = edited.then(|| Typed {
            instructions: self.instructions.read(cx).value().to_string(),
            prompt: self.prompt.read(cx).value().to_string(),
            read: (self.versions.first())
                .filter(|version| Some(version.id) == self.base)
                .map(texts_of),
        });
        self.read_again(typed, window, cx);
    }

    /// Whether the version in use is not the newest one read here.
    fn saved_elsewhere(&self, cx: &App) -> bool {
        let in_use = (self.bardo.read(cx)).template_in_use(self.kind, self.owner);
        in_use.is_ok_and(|now| {
            now.versions.first().map(|version| version.id)
                != self.versions.first().map(|version| version.id)
        })
    }

    /// Whether what is typed is another text than `version`'s, as saving
    /// reads both.
    fn differs(&self, version: Option<TemplateVersionId>, cx: &App) -> bool {
        self.versions
            .iter()
            .find(|one| Some(one.id) == version)
            .is_some_and(|one| {
                one.body.instructions() != self.instructions.read(cx).value().trim()
                    || one.body.prompt() != self.prompt.read(cx).value().trim()
            })
    }

    /// Whether a save would make a new version: the text is not the current
    /// one's. An older version's text on show is a change too.
    fn changed(&self, cx: &App) -> bool {
        self.differs(self.versions.first().map(|version| version.id), cx)
    }

    /// What *Save as new version* can do now, as in every form (#975).
    fn bar(&self, cx: &App) -> SaveBar {
        let linked = self.sharing.read(cx).is_linked();
        // A template is always shown as saved (its current version), so
        // only a project entry with none open counts as new (#411).
        let block = SaveBlock::of(self.no_project, false, linked, false);
        SaveBar::of(MainSave::of(block, false), None, self.changed(cx))
            .asking(self.confirm.is_some() || self.leaving.asks())
    }

    /// Whether the template has versions to show: the screen offers its
    /// tour only then.
    pub fn has_content(&self) -> bool {
        !self.versions.is_empty()
    }

    /// Puts `version` in the editor, asking first where that would drop
    /// what was typed. The one the editor started from keeps it.
    fn ask_version(
        &mut self,
        version: TemplateVersion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.base == Some(version.id) && self.unsaved(cx) {
            return;
        }
        let number = version.number.to_string();
        let name = SharedString::from(
            (self.bardo.read(cx)).text_with(Text::TemplateVersionLabel, &[("n", &number)]),
        );
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.quiet(cx);
            this.load(&version, window, cx);
        };
        leaving::ask(self, Some(name), go, window, cx);
    }

    fn load(&mut self, version: &TemplateVersion, window: &mut Window, cx: &mut Context<Self>) {
        // A question about a text no longer there goes with it.
        self.confirm = None;
        self.base = Some(version.id);
        self.fill(
            version.body.instructions().to_owned(),
            version.body.prompt().to_owned(),
            window,
            cx,
        );
    }

    fn fill(
        &mut self,
        instructions: String,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let variables: Vec<String> = (self.kind.variables().iter())
            .map(|variable| variable.placeholder())
            .collect();
        // Setting a text takes its caret and its scroll to the start.
        for (input, text) in [(&self.instructions, instructions), (&self.prompt, prompt)] {
            if input.read(cx).value() != text.as_str() {
                input.update(cx, |input, cx| {
                    // A variable's braces stay on its line (#1021).
                    input.set_value(kit::whole_words(text, &variables), window, cx)
                });
            }
        }
        self.errors.clear();
        cx.notify();
    }

    fn save(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
        if !confirmed {
            self.leaving.forget();
        }
        // An older version on show as it was is saved as it is.
        if self.differs(self.base, cx)
            && self.scope.owner(self.bardo.read(cx)) == (self.owner, self.no_project)
            && self.saved_elsewhere(cx)
        {
            self.reload_as_typed(window, cx);
        }
        let instructions = self.instructions.read(cx).value();
        let prompt = self.prompt.read(cx).value();
        let current = self.versions.first().map(|version| version.id);
        let result = self.bardo.read(cx).save_template_in(
            self.kind,
            self.owner,
            (&instructions, &prompt),
            confirmed,
        );
        self.confirm = None;
        match result {
            Ok(saved) => {
                let bardo = self.bardo.read(cx);
                self.notice = Some(SharedString::from(if Some(saved.id) == current {
                    bardo.text(Text::TemplateUnchanged).into_owned()
                } else {
                    bardo.text_with(Text::TemplateSaved, &[("n", &saved.number.to_string())])
                }));
                self.reload(window, cx);
                // The new version's row moves what is under it.
                kit::show_answer();
            }
            Err(TemplateError::UsedByProjects(projects)) => {
                self.confirm = Some(projects);
                kit::show_question();
                self.notice = None;
            }
            Err(error) if !error.field_errors().is_empty() => {
                self.errors = error.field_errors().to_vec();
                self.notice = None;
                leaving::refused(self, window, cx);
            }
            Err(error) => {
                self.error = Some(error.message());
                self.notice = None;
            }
        }
        cx.notify();
    }

    /// Gives the open project its own template of the kind, from the
    /// global one's latest version.
    fn make_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(project) = self.owner else {
            return;
        };
        let result = self
            .bardo
            .read(cx)
            .make_project_template(self.kind, project);
        match result {
            Ok(_) => {
                self.reload_as_typed(window, cx);
                self.notice = Some(tr(self.bardo.read(cx), Text::TemplateMadeOwn));
            }
            Err(error) => self.error = Some(error.message()),
        }
        cx.notify();
    }

    /// Whose template the screen edits, on a project's entry, with *Make
    /// it this project's own* while it is the global one.
    fn render_source(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.scope != LibraryScope::Project || self.owner.is_none() || self.versions.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let (pill, hint) = match self.source {
            TemplateSource::Project => (
                kit::chip_with(
                    Tone::Info,
                    IconName::Folder,
                    tr(bardo, Text::TemplateSourceProject),
                    cx,
                ),
                Text::TemplateSourceProjectHint,
            ),
            TemplateSource::Global => (
                kit::chip_with(
                    Tone::Info,
                    IconName::Globe,
                    tr(bardo, Text::TemplateSourceGlobal),
                    cx,
                ),
                Text::TemplateSourceGlobalHint,
            ),
        };
        let muted = look(cx).tokens.text2;
        // Where its icon leaves the words no room (Palco's narrow
        // inspector), the button goes without it (#642).
        let make_own = (self.source == TemplateSource::Global).then(|| {
            let forms = [true, false].map(|with_icon| {
                let label = tr(bardo, Text::TemplateMakeOwn);
                let button = if with_icon {
                    kit::button_with_icon(
                        "template-make-own",
                        IconName::Copy,
                        label,
                        kit::Rank::Secondary,
                    )
                } else {
                    kit::button("template-make-own-plain", label, kit::Rank::Secondary)
                };
                h_flex()
                    .child(button.on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.make_own(window, cx)),
                    ))
                    .into_any_element()
            });
            kit::first_fitting(forms.into()).noting_held(layout::note_held)
        });
        Some(
            kit::anchor(
                TourAnchor::Control(Control::TemplateSource),
                v_flex()
                    .gap(kit::scaled(6.))
                    .child(h_flex().child(pill))
                    .child(
                        div()
                            .text_caption()
                            .text_color(muted)
                            .child(tr(bardo, hint)),
                    )
                    .children(make_own),
            )
            .into_any_element(),
        )
    }

    /// The projects a save of the global template changes, with *Save
    /// anyway* and *Cancel*.
    fn render_confirm(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let projects = self.confirm.clone()?;
        let title = tr(self.bardo.read(cx), Text::TemplateGlobalUsedBy);
        let lines = projects
            .iter()
            .map(|name| SharedString::from(format!("• {name}")))
            .collect();
        Some(library::confirm_uses(
            "template-save",
            &self.bardo,
            (title, lines),
            |this: &mut Self, window, cx| {
                this.save(true, window, cx);
                leaving::saved(this, window, cx);
            },
            |this: &mut Self, _, cx| {
                this.confirm = None;
                cx.notify();
            },
            cx,
        ))
    }

    /// The kinds of template as a list (#642): the ones every video uses,
    /// then the ones only ads use, each group under its heading; the
    /// kind shown is the selected row.
    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "template-kinds");
        let bardo = self.bardo.read(cx);
        let (videos, ads): (Vec<TemplateKind>, Vec<TemplateKind>) = TemplateKind::ALL
            .into_iter()
            .partition(|kind| !kind.for_ads());
        let groups = [
            (Text::TemplateGroupVideos, videos),
            (Text::TemplateGroupAds, ads),
        ];
        let mut tiles = Vec::new();
        for (heading, kinds) in groups {
            for (ix, kind) in kinds.into_iter().enumerate() {
                let named = tr(bardo, Text::TemplateKindName(kind));
                let mut tile = Tile::new(
                    SharedString::from(format!("template-kind-{kind}")),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, kind, named.clone(), window, cx)
                    })),
                );
                tile.group = (ix == 0).then(|| tr(bardo, heading));
                tile.selected = kind == self.kind;
                tile.title = Some(tr(bardo, Text::TemplateKindName(kind)));
                tiles.push(tile);
            }
        }
        collection.tiles = tiles;
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// The template's versions, newest first, as rows of a list: the
    /// version the editor started from is the selected one, the newest
    /// says it is current.
    fn render_versions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.versions.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let muted = look(cx).tokens.text2;
        // The newest few, and the one the editor started from: the
        // fields stay in sight however many saves a template has had.
        let listed = |ix: usize, version: &TemplateVersion| {
            self.all_versions || ix < VERSIONS_LISTED || self.base == Some(version.id)
        };
        let hidden = self
            .versions
            .iter()
            .enumerate()
            .filter(|(ix, version)| !listed(*ix, version))
            .count();
        let toggle = (self.all_versions || hidden > 0).then(|| {
            let label = if self.all_versions {
                tr(bardo, Text::TemplateVersionsFewer)
            } else {
                SharedString::from(bardo.text_with(
                    Text::TemplateVersionsAll,
                    &[("n", &self.versions.len().to_string())],
                ))
            };
            h_flex()
                .child(
                    kit::link("template-versions-all", label).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.all_versions = !this.all_versions;
                            cx.notify();
                        },
                    )),
                )
                .into_any_element()
        });
        let rows = self
            .versions
            .iter()
            .enumerate()
            .filter(|(ix, version)| listed(*ix, version))
            .map(|(ix, version)| {
                let picked = version.clone();
                kit::list_row(("template-version", ix), self.base == Some(version.id), cx)
                    .debug_selector(|| format!("template-version-{ix}"))
                    .child(
                        // Where the three do not fit, the mark goes under.
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .flex_wrap()
                            .gap_x_2()
                            .items_center()
                            .child(div().min_w_0().text_body().font_semibold().child(
                                SharedString::from(bardo.text_with(
                                    Text::TemplateVersionLabel,
                                    &[("n", &version.number.to_string())],
                                )),
                            ))
                            .child(kit::dated(
                                "version-made",
                                div()
                                    .debug_selector(move || format!("template-age-{ix}"))
                                    .flex_none()
                                    .max_w_full()
                                    .text_caption()
                                    .text_color(muted)
                                    .child(SharedString::from(bardo.time_ago(version.created_at))),
                                bardo,
                                version.created_at,
                            ))
                            .child(div().flex_1())
                            .children((ix == 0).then(|| {
                                kit::chip_with(
                                    Tone::Success,
                                    IconName::Check,
                                    tr(bardo, Text::TemplateCurrent),
                                    cx,
                                )
                            })),
                    )
                    .on_press(
                        As::Row {
                            chosen: self.base == Some(version.id),
                        },
                        bardo.text_with(
                            Text::TemplateVersionLabel,
                            &[("n", &version.number.to_string())],
                        ),
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.ask_version(picked.clone(), window, cx)
                        }),
                    )
                    .into_any_element()
            });
        let section = InspectorSection::new(tr(bardo, Text::TemplateVersionsTitle))
            .body(v_flex().gap_1().children(rows).children(toggle));
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::TemplateVersions),
                kit::inspector_section(section, 0, Some(&self.scroll), cx),
                Some(&self.scroll),
            )
            .into_any_element(),
        )
    }

    /// The template's own actions, in the *more* menu beside its name
    /// (#642): *Import from another project* and *Open item file…*.
    fn more(&self, cx: &mut Context<Self>) -> More {
        More {
            back: None,
            id: "template-more".into(),
            name: tr(self.bardo.read(cx), Text::FormItemActions),
            items: ImportPanel::menu(&self.import, cx),
        }
    }

    fn render_editor(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let linked = self.sharing.read(cx).is_linked();
        let on_instructions = kit::holds_focus(&self.instructions, window, cx);
        let on_prompt = kit::holds_focus(&self.prompt, window, cx);
        let source = self.render_source(cx);
        let versions = self.render_versions(cx);
        let confirm = self.render_confirm(cx);
        let bar = self.bar(cx);
        let changed = self.changed(cx);
        let shared = self.sharing.read(cx).has_content().then(|| {
            kit::anchor_in(
                TourAnchor::Control(Control::LibrarySharing),
                self.sharing.clone(),
                Some(&self.scroll),
            )
        });
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let base_number = self
            .versions
            .iter()
            .find(|version| Some(version.id) == self.base)
            .map(|version| version.number);
        let next = self
            .versions
            .first()
            .map_or(1, |version| version.number + 1);
        let errors = |field: TemplateField| -> Vec<AnyElement> {
            self.errors
                .iter()
                .filter(|error| error.field == field)
                .map(|error| {
                    kit::notice(
                        Tone::Danger,
                        tr(bardo, Text::TemplateProblem(error.problem)),
                        cx,
                    )
                    .text_caption()
                    .into_any_element()
                })
                .collect()
        };
        let variables: Vec<AnyElement> = self
            .kind
            .variables()
            .iter()
            .map(|variable| {
                // The name over its words where the column does not hold
                // them side by side.
                h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .items_start()
                    .child(
                        div()
                            .min_w(kit::scaled(150.))
                            .max_w_full()
                            .text_caption()
                            .font_semibold()
                            .text_color(look(cx).tokens.accent_text)
                            .child(SharedString::from(variable.placeholder())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(kit::scaled(180.))
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::TemplateVariableHint(*variable))),
                    )
                    .into_any_element()
            })
            .collect();

        let scroll = Some(&self.scroll);
        let said = match (&self.notice, self.error) {
            (_, Some(error)) => Some(library::bar_refused(error, bardo, cx)),
            // What a save said is over once something changes again.
            (Some(notice), None) if !changed => Some((
                BarSaid::Done,
                div()
                    .relative()
                    .child(kit::answer_mark(48.))
                    .child(kit::notice(Tone::Success, notice.clone(), cx))
                    .into_any_element(),
            )),
            _ => None,
        };
        let save = kit::record_bar(
            confirm.into_iter().collect(),
            kit::Save {
                id: "save-template",
                label: tr(bardo, Text::SaveTemplate),
                bar,
                note: tr(bardo, bar.note(false)),
                in_page: true,
            },
            said,
            cx.listener(|this, _: &ClickEvent, window, cx| this.save(false, window, cx)),
            cx,
        );
        v_flex()
            .gap_3()
            .children(
                self.no_project
                    .then(|| kit::notice(Tone::Info, tr(bardo, Text::LibraryNoProject), cx)),
            )
            .children(
                self.import
                    .read(cx)
                    .has_content()
                    .then(|| self.import.clone()),
            )
            .children(source)
            .children(versions)
            .children(base_number.map(|n| {
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(bardo.text_with(
                        Text::TemplateEditing,
                        &[("n", &n.to_string()), ("next", &next.to_string())],
                    )))
            }))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::TemplateFields),
                v_flex()
                    .gap_3()
                    .child(
                        field(
                            bardo,
                            0,
                            tr(bardo, Text::TemplateInstructions),
                            tr(bardo, Text::TemplateInstructionsHint),
                            on_instructions,
                            kit::text_area(&self.instructions)
                                .read_only(linked)
                                .into_any_element(),
                            cx,
                        )
                        .children(errors(TemplateField::Instructions)),
                    )
                    .child(
                        field(
                            bardo,
                            1,
                            tr(bardo, Text::TemplatePrompt),
                            tr(bardo, Text::TemplatePromptHint),
                            on_prompt,
                            kit::text_area(&self.prompt)
                                .read_only(linked)
                                .into_any_element(),
                            cx,
                        )
                        .children(errors(TemplateField::Prompt)),
                    ),
                scroll,
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::TemplateActions),
                v_flex().gap_2().child(save).child(
                    kit::buttons()
                        .children(changed.then(|| {
                            kit::button(
                                "revert-template",
                                tr(bardo, Text::RevertTemplate),
                                kit::Rank::Quiet,
                            )
                            .debug_selector(|| "revert-template".into())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.quiet(cx);
                                    this.reload(window, cx)
                                },
                            ))
                        }))
                        .child(
                            kit::button(
                                "default-template",
                                tr(bardo, Text::DefaultTemplate),
                                kit::Rank::Secondary,
                            )
                            // It fills the fields, which a linked copy's are
                            // not for.
                            .disabled(linked)
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    let body = default_template(this.kind);
                                    this.quiet(cx);
                                    this.fill(
                                        body.instructions().to_owned(),
                                        body.prompt().to_owned(),
                                        window,
                                        cx,
                                    );
                                },
                            )),
                        ),
                ),
                scroll,
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::TemplateVariables),
                v_flex()
                    .pt_3()
                    .mt_1()
                    .gap(kit::scaled(6.))
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::TemplateVariablesTitle)),
                    )
                    .children(variables),
                scroll,
            ))
            .children(shared)
    }
}

/// A field of the template with its hint, which took the info mark's
/// place (#403): under the field while it holds the focus.
fn field(
    bardo: &Bardo,
    ix: usize,
    label: SharedString,
    hint: SharedString,
    focused: bool,
    input: AnyElement,
    cx: &gpui_kit::App,
) -> gpui_kit::Div {
    kit::form_field(
        FormField::new(label, input).hint(guide::hint(
            bardo,
            hint,
            guide::refs::TEMPLATES_FIELDS,
            focused,
        )),
        (0, ix),
        None,
        cx,
    )
}

impl RecordForm for TemplatesScreen {
    type Record = TemplateKind;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<TemplateKind> {
        Some(self.kind)
    }

    fn unsaved(&self, cx: &App) -> bool {
        // A version of before on show is not typed: only what differs from it.
        self.differs(self.base, cx)
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(false, window, cx);
    }

    fn open_record(&mut self, record: TemplateKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind != record {
            self.kind = record;
            self.all_versions = false;
            self.quiet(cx);
            self.confirm = None;
            self.scroll.set_offset(Default::default());
            self.reload(window, cx);
        }
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll.set_offset(Default::default());
        self.reload(window, cx);
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let wrong = |field| self.errors.iter().any(|error| error.field == field);
        if wrong(TemplateField::Instructions) {
            return Some(kit::LeadTo::field(&self.instructions, cx));
        }
        wrong(TemplateField::Prompt).then(|| kit::LeadTo::field(&self.prompt, cx))
    }
}

impl Render for TemplatesScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let editor = self.render_editor(window, cx).into_any_element();
        let more = self.more(cx);
        let bardo = self.bardo.read(cx);
        // The kind's name heads the detail, with the imports behind its
        // *more* menu (#642).
        let form = Form {
            heading: Some(
                FormHeading::new(tr(bardo, Text::TemplateKindName(self.kind)))
                    .more(Some(more), None),
            ),
            notices: Vec::new(),
            groups: Vec::new(),
        };
        let mut header = Header::place(bardo, Destination::Templates, cx);
        header.help.explain(
            tr(bardo, Text::TemplatesHint),
            Some(guide::refs::TEMPLATES_VERSIONS),
        );
        // The variables' info mark went (#403): its text is a sentence
        // of the help menu.
        header.help.explain(
            tr(bardo, Text::TemplateVariablesHint),
            Some(guide::refs::TEMPLATES_VARIABLES),
        );
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        parts.inspector = Some(Inspector::of_form(form, vec![editor], None));
        parts.scroll = Some(self.scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod form_tests;
