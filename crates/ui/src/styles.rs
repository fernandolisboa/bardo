//! Styles screen (#382): the catalog of visual styles to browse, and the
//! learned styles (ways of making videos written down as text) as a
//! collection with the picked one as its inspector, under three tabs
//! (#461): its text (name, render line, six sections) with *Save* pinned
//! at the foot, its reference videos, and where it is used and shared. A
//! new style starts on two ways in: learn from videos, or write by hand.
//! The same screen shows the open project's styles on Styles and the
//! global library's on its Styles tab. Text Bardo wrote from reference
//! videos (#385) waits below its field as pending text, to edit, accept
//! or discard; the style's names and suggested settings show beside the
//! sections. Rules, the names check and the name floor live in
//! `bardo_app` and `bardo_domain`; this file maps the form to a
//! `LearnedStyleDraft` and results back to the screen.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleText, LibraryItem, LibraryKind,
    MotionPattern, PendingChange, PendingText, ProjectId, ReferenceVideoDraft, Sharing,
    StyleChoice, StyleField, StyleFieldError, StyleProblem, StyleSection, TourId, VisualStyle,
    field_problem,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, LearnedStyleError, LearnedStyleUse, LearningError,
    LookUse, MainSave, NewStyleStep, PendingReview, SaveBar, SaveBlock, SharingError, StyleTab,
    Text, Tour, TourAnchor, waiting_fields,
};
use gpui_kit::component::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Div, Entity, EventEmitter, Pixels, ScrollHandle,
    SharedString, Subscription, Window, canvas, div, point, px,
};

use crate::kit::{self, Tone};
use crate::library::{self, BringForm, LibraryScope, ShowGlobal};
use crate::parts::{Collection, CollectionKind, Header, Inspector, ScreenParts, Tile};
use crate::sharing::{self, ImportPanel, SharingEvent, SharingPanel};
use crate::shell::tr;
use crate::style_reference::{ReferenceEvent, ReferenceSection};
use crate::{guide, layout};

/// The two parts of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The catalog of visual styles, to browse.
    Visual,
    /// The learned styles, to write and edit.
    Learned,
}

impl Part {
    const ALL: [Part; 2] = [Part::Visual, Part::Learned];

    fn label(self) -> Text {
        match self {
            Part::Visual => Text::StylesPartVisual,
            Part::Learned => Text::StylesPartLearned,
        }
    }
}

/// What waits on the user before a render line changes (#387).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineChange {
    /// Saving the form.
    Save,
    /// Accepting the field's pending text.
    Accept(StyleField),
}

/// What the form footer says after the last action.
enum Notice {
    Saved,
    Deleted(String),
    /// The copy's name and the project it went to.
    Brought(String, String),
    /// Pending text accepted or discarded.
    Done(Text),
    Error(Text),
}

/// The fields that take pending text, in the order of
/// [`PendingText::fields`]: the render line, then the six sections.
const PENDING_FIELDS: usize = 7;

/// The widths the style's parts start from: the fields and what sits
/// beside them share a row where both fit and stack where they do not.
const FIELDS_BASIS: f32 = 540.;
const SIDE_BASIS: f32 = 240.;
const LEARN_BASIS: f32 = 380.;
/// The widest the fields grow with nothing beside them.
const FIELDS_ALONE: f32 = 720.;
/// The room left over a field *go to* scrolls to.
const SPOT_MARGIN: f32 = 16.;

fn pending_ix(field: StyleField) -> Option<usize> {
    PendingText::fields()
        .iter()
        .position(|known| *known == field)
}

impl EventEmitter<ShowGlobal> for StylesScreen {}

pub struct StylesScreen {
    bardo: Entity<Bardo>,
    scope: LibraryScope,
    /// The project whose styles show; `None` for the global library (and,
    /// on Styles, while no project is open).
    owner: Option<ProjectId>,
    /// Styles with no open project: nothing to show.
    no_project: bool,
    part: Part,
    /// The tab the edited style shows (#461).
    tab: StyleTab,
    /// On a new style: the user chose to write it by hand.
    by_hand: bool,
    /// Where each field that takes pending text was drawn last, in the
    /// order of [`PendingText::fields`]: the line that counts the texts
    /// waiting scrolls to them.
    pending_spots: Rc<RefCell<[Option<Bounds<Pixels>>; PENDING_FIELDS]>>,
    /// The catalog style whose words show.
    browsing: VisualStyle,
    styles: Vec<LearnedStyle>,
    load_failed: bool,
    form_scroll: ScrollHandle,
    /// The style being edited; `None` while writing a new one.
    editing: Option<LearnedStyleId>,
    name: Entity<InputState>,
    render_line: Entity<TextareaState>,
    sections: [Entity<TextareaState>; 6],
    /// The saved text the form was filled from; `None` for a new one.
    filled: Option<LearnedStyleText>,
    field_errors: Vec<StyleFieldError>,
    notice: Option<Notice>,
    /// The delete card is open, with where the style is used.
    confirm_delete: Option<Vec<LearnedStyleUse>>,
    /// Where the edited style is used.
    uses: Vec<LearnedStyleUse>,
    /// What is drawn in the edited style's learned look, read with its
    /// uses for the delete card (#387).
    look_use: LookUse,
    /// A save or an accept that changes the render line waits for the
    /// user, who sees what is drawn in the look first (#387).
    confirm_line: Option<(LineChange, LookUse)>,
    /// *Bring into the project* in progress for the edited global style.
    bring: Option<BringForm>,
    /// The edited style's sharing, on its own tab.
    sharing: Entity<SharingPanel>,
    /// The edited style's reference videos, on their own tab (#384).
    reference: Entity<ReferenceSection>,
    /// The edited style's pending text, field by field (#385).
    pending: Vec<PendingReview>,
    /// The pending text of each field as the user edits it, in the order
    /// of [`PendingText::fields`].
    pending_areas: [Entity<TextareaState>; PENDING_FIELDS],
    /// The style the pending text was read for.
    pending_of: Option<LearnedStyleId>,
    /// What the names check says of each field's pending text as edited.
    pending_problems: [Option<StyleProblem>; PENDING_FIELDS],
    /// *Import from another project* and *Open item file…*.
    import: Entity<ImportPanel>,
    /// How the listed styles take part in sharing, for their tags.
    shared: HashMap<LibraryItem, Sharing>,
    _subscriptions: Vec<Subscription>,
}

impl StylesScreen {
    pub fn new(
        bardo: Entity<Bardo>,
        scope: LibraryScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let render_line = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let sections =
            StyleSection::ALL.map(|_| cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10)));
        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "style-sharing"));
        let import =
            cx.new(|_| ImportPanel::new(bardo.clone(), "style-import", LibraryKind::Style));
        let form_scroll = ScrollHandle::new();
        let reference = cx.new(|cx| {
            ReferenceSection::new(bardo.clone(), form_scroll.clone(), name.clone(), window, cx)
        });
        let pending_areas: [Entity<TextareaState>; PENDING_FIELDS] =
            std::array::from_fn(|_| cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10)));
        let mut subscriptions = vec![
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&reference, window, |this, _, event, window, cx| {
                this.reference_event(event, window, cx)
            }),
            cx.subscribe(&name, |this, _, event, cx| {
                this.edited(StyleField::Name, event, cx)
            }),
            cx.subscribe(&render_line, |this, _, event, cx| {
                this.edited(StyleField::RenderLine, event, cx)
            }),
        ];
        for (section, area) in StyleSection::ALL.into_iter().zip(&sections) {
            subscriptions.push(cx.subscribe(area, move |this, _, event, cx| {
                this.edited(StyleField::Section(section), event, cx)
            }));
        }
        for (field, area) in PendingText::fields().into_iter().zip(&pending_areas) {
            subscriptions.push(cx.subscribe(area, move |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.check_pending(field, cx);
                }
            }));
        }
        let mut screen = Self {
            bardo,
            scope,
            owner: None,
            no_project: false,
            part: Part::Learned,
            tab: StyleTab::Text,
            by_hand: false,
            pending_spots: Rc::default(),
            browsing: VisualStyle::ALL[0],
            styles: Vec::new(),
            load_failed: false,
            form_scroll,
            editing: None,
            name,
            render_line,
            sections,
            filled: None,
            field_errors: Vec::new(),
            notice: None,
            confirm_delete: None,
            uses: Vec::new(),
            look_use: LookUse::default(),
            confirm_line: None,
            bring: None,
            sharing,
            reference,
            pending: Vec::new(),
            pending_areas,
            pending_of: None,
            pending_problems: Default::default(),
            import,
            shared: HashMap::new(),
            _subscriptions: subscriptions,
        };
        (screen.owner, screen.no_project) = scope.owner(screen.bardo.read(cx));
        screen.reload_list(cx);
        if let Some(first) = screen.first_listed() {
            screen.edit(first, window, cx);
        }
        screen
    }

    /// Re-reads the styles: another project may be open, or a restored
    /// backup may have changed them.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner;
        // Read only when the screen reloads, so a form is never saved into
        // a project opened meanwhile.
        (self.owner, self.no_project) = self.scope.owner(self.bardo.read(cx));
        self.reload_list(cx);
        let stored = self
            .editing
            .and_then(|id| self.style(id))
            .map(|style| style.text.clone());
        match (self.editing, stored) {
            _ if owner != self.owner => match self.first_listed() {
                Some(first) => self.edit(first, window, cx),
                None => self.start_new(window, cx),
            },
            (Some(id), Some(stored))
                if self.filled.as_ref() != Some(&stored) && !self.dirty(cx) =>
            {
                self.edit(id, window, cx)
            }
            (Some(_), None) => self.start_new(window, cx),
            _ => {
                self.show_sharing(cx);
                self.read_uses(cx);
            }
        }
        cx.notify();
    }

    /// A sharing change: the list re-reads, and shows an arrived style.
    fn shared_changed(&mut self, event: SharingEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SharingEvent::Changed => self.reload(window, cx),
            SharingEvent::Show(LibraryItem::Style(id)) => {
                self.reload_list(cx);
                self.part = Part::Learned;
                self.edit(id, window, cx);
            }
            SharingEvent::Show(_) => self.reload(window, cx),
        }
    }

    fn reload_list(&mut self, cx: &mut Context<Self>) {
        let owner = self.owner;
        let project_scope = self.scope == LibraryScope::Project;
        self.import
            .update(cx, |import, cx| import.set_owner(owner, project_scope, cx));
        self.shared = sharing::sharing_map(self.bardo.read(cx), owner, LibraryKind::Style);
        self.sharing.update(cx, |sharing, cx| sharing.refresh(cx));
        if self.no_project {
            self.styles.clear();
            self.load_failed = false;
            return;
        }
        match self.bardo.read(cx).learned_styles(owner) {
            Ok(styles) => {
                self.styles = styles;
                self.load_failed = false;
            }
            Err(_) => self.load_failed = true,
        }
    }

    fn style(&self, id: LearnedStyleId) -> Option<&LearnedStyle> {
        self.styles.iter().find(|style| style.id == id)
    }

    fn edited_style(&self) -> Option<&LearnedStyle> {
        self.editing.and_then(|id| self.style(id))
    }

    fn first_listed(&self) -> Option<LearnedStyleId> {
        self.styles.first().map(|style| style.id)
    }

    /// Whether there are learned styles to show: the screen offers its
    /// tour only then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.styles.is_empty()
    }

    fn edited(&mut self, field: StyleField, event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.field_errors.retain(|error| error.field != field);
        if !matches!(self.notice, Some(Notice::Error(_)) | None) {
            self.notice = None;
        }
        self.confirm_delete = None;
        self.confirm_line = None;
        cx.notify();
    }

    fn fill(&mut self, draft: &LearnedStyleDraft, window: &mut Window, cx: &mut Context<Self>) {
        let name = draft.name.clone();
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        let line = draft.render_line.clone();
        self.render_line
            .update(cx, |area, cx| area.set_value(line, window, cx));
        for (area, value) in self.sections.iter().zip(&draft.sections) {
            let value = value.clone();
            area.update(cx, |area, cx| area.set_value(value, window, cx));
        }
    }

    fn draft(&self, cx: &App) -> LearnedStyleDraft {
        LearnedStyleDraft {
            name: self.name.read(cx).value().to_string(),
            render_line: self.render_line.read(cx).value().to_string(),
            sections: std::array::from_fn(|ix| self.sections[ix].read(cx).value().to_string()),
        }
    }

    /// Whether the form differs from the saved text it was filled from.
    fn dirty(&self, cx: &App) -> bool {
        match (&self.filled, LearnedStyleText::validate(self.draft(cx))) {
            (Some(filled), Ok(now)) => *filled != now,
            (None, _) => self.draft(cx) != LearnedStyleDraft::default(),
            _ => true,
        }
    }

    fn reset_feedback(&mut self) {
        self.field_errors.clear();
        self.notice = None;
        self.confirm_delete = None;
        self.confirm_line = None;
        self.bring = None;
    }

    fn read_uses(&mut self, cx: &App) {
        self.uses = self
            .editing
            .and_then(|id| self.bardo.read(cx).learned_style_uses(id).ok())
            .unwrap_or_default();
    }

    /// Reads what is drawn in the edited style's learned look, for the
    /// delete card only: it looks at every video, so it is not read on
    /// each visit (#387).
    fn read_look_use(&mut self, cx: &App) {
        self.look_use = self
            .editing
            .and_then(|id| self.bardo.read(cx).learned_look_use(id).ok())
            .unwrap_or_default();
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.by_hand = false;
        self.tab = StyleTab::Text;
        self.to_top();
        self.filled = None;
        self.uses.clear();
        self.reset_feedback();
        self.fill(&LearnedStyleDraft::default(), window, cx);
        self.load_pending(window, cx);
        self.sharing
            .update(cx, |sharing, cx| sharing.show(None, cx));
        let owner = self.new_owner();
        self.reference
            .update(cx, |reference, cx| reference.show_new(owner, true, cx));
        cx.notify();
    }

    /// Where a new style learned from files would be saved: `None` when
    /// no project is open on Styles, where a new style is only typed.
    fn new_owner(&self) -> Option<Option<ProjectId>> {
        (!self.no_project).then_some(self.owner)
    }

    fn edit(&mut self, id: LearnedStyleId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(style) = self.style(id).cloned() else {
            return;
        };
        // Another style opens on its text; the same one keeps its tab.
        if self.editing != Some(id) {
            self.tab = StyleTab::Text;
            self.to_top();
        }
        self.editing = Some(id);
        self.show_sharing(cx);
        self.reset_feedback();
        self.fill(&LearnedStyleDraft::from(&style.text), window, cx);
        self.filled = Some(style.text);
        self.read_uses(cx);
        self.load_pending(window, cx);
        cx.notify();
    }

    /// Reads the edited style's pending text again into its areas.
    /// A field whose pending text the user is editing keeps the edit
    /// while the stored pending text is the one it was edited from; a
    /// newer writing replaces it.
    fn load_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = if self.pending_of == self.editing {
            std::mem::take(&mut self.pending)
        } else {
            Vec::new()
        };
        self.pending_of = self.editing;
        self.pending = self
            .editing
            .and_then(|id| self.bardo.read(cx).style_pending_text(id).ok())
            .unwrap_or_default();
        // A card asking to accept pending text goes once that text is gone
        // or a newer writing replaced it.
        if let Some((LineChange::Accept(field), _)) = self.confirm_line {
            let same = |list: &[PendingReview]| {
                list.iter()
                    .find(|review| review.pending.field == field)
                    .map(|review| review.pending.text.clone())
            };
            if same(&self.pending).is_none() || same(&self.pending) != same(&before) {
                self.confirm_line = None;
            }
        }
        self.pending_problems = Default::default();
        for review in self.pending.clone() {
            let field = review.pending.field;
            let Some(ix) = pending_ix(field) else {
                continue;
            };
            let edited = before.iter().any(|old| {
                old.pending.field == field
                    && old.pending.text == review.pending.text
                    && self.pending_areas[ix].read(cx).value() != old.pending.text.as_str()
            });
            if edited {
                self.check_pending(field, cx);
            } else {
                let text = review.pending.text.clone();
                self.pending_areas[ix].update(cx, |area, cx| area.set_value(text, window, cx));
                self.pending_problems[ix] = review.problem;
            }
        }
    }

    /// Checks a field's pending text as the user edits it.
    fn check_pending(&mut self, field: StyleField, cx: &mut Context<Self>) {
        let Some(ix) = pending_ix(field) else {
            return;
        };
        let text = self.pending_areas[ix].read(cx).value().to_string();
        self.pending_problems[ix] = self
            .edited_style()
            .and_then(|style| field_problem(field, &text, &style.names));
        cx.notify();
    }

    /// The field's text on the form.
    fn form_value(&self, field: StyleField, cx: &App) -> String {
        match field {
            StyleField::Name => self.name.read(cx).value().to_string(),
            StyleField::RenderLine => self.render_line.read(cx).value().to_string(),
            StyleField::Section(section) => StyleSection::ALL
                .iter()
                .position(|known| *known == section)
                .map(|ix| self.sections[ix].read(cx).value().to_string())
                .unwrap_or_default(),
        }
    }

    /// Whether the field differs on the form from its saved text.
    fn field_dirty(&self, field: StyleField, cx: &App) -> bool {
        let Some(filled) = &self.filled else {
            return false;
        };
        let saved = match field {
            StyleField::Name => filled.name(),
            StyleField::RenderLine => filled.render_line(),
            StyleField::Section(section) => filled.section(section),
        };
        self.form_value(field, cx).trim() != saved.trim()
    }

    /// Accepts the field's pending text as edited: it becomes the field's
    /// text. A field with unsaved changes on the form is saved or undone
    /// first, as accepting replaces its text.
    fn accept_pending(&mut self, field: StyleField, window: &mut Window, cx: &mut Context<Self>) {
        self.accept_pending_seen(field, false, window, cx);
    }

    /// [`Self::accept_pending`], `confirmed` once the user saw what a new
    /// render line makes another look.
    fn accept_pending_seen(
        &mut self,
        field: StyleField,
        confirmed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_line = None;
        let (Some(id), Some(ix)) = (self.editing, pending_ix(field)) else {
            return;
        };
        if self.field_dirty(field, cx) {
            self.notice = Some(Notice::Error(Text::PendingTextUnsaved));
            cx.notify();
            return;
        }
        let text = self.pending_areas[ix].read(cx).value().to_string();
        match self
            .bardo
            .read(cx)
            .accept_pending_text(id, field, &text, confirmed)
        {
            Ok(saved) => {
                // Only the accepted field changes on the form: what the
                // user typed in the others and did not save stays.
                let accepted = match field {
                    StyleField::RenderLine => saved.text.render_line().to_owned(),
                    StyleField::Section(section) => saved.text.section(section).to_owned(),
                    StyleField::Name => String::new(),
                };
                let input = match field {
                    StyleField::RenderLine => Some(&self.render_line),
                    StyleField::Section(section) => StyleSection::ALL
                        .iter()
                        .position(|known| *known == section)
                        .map(|ix| &self.sections[ix]),
                    StyleField::Name => None,
                };
                if let Some(input) = input.cloned() {
                    input.update(cx, |area, cx| area.set_value(accepted, window, cx));
                }
                self.filled = Some(saved.text);
                self.field_errors.retain(|error| error.field != field);
                self.reload_list(cx);
                self.load_pending(window, cx);
                self.notice = Some(Notice::Done(Text::PendingTextAccepted));
            }
            Err(LearnedStyleError::Invalid(errors)) => {
                self.pending_problems[ix] = errors.into_iter().next().map(|error| error.problem);
            }
            Err(LearnedStyleError::LookInUse(used)) => {
                self.confirm_line = Some((LineChange::Accept(field), used));
            }
            Err(error) => self.notice = Some(Notice::Error(error.message())),
        }
        cx.notify();
    }

    fn discard_pending(&mut self, field: StyleField, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        match self.bardo.read(cx).discard_pending_text(id, field) {
            Ok(()) => {
                // A card asking to accept it has nothing left to accept.
                if matches!(self.confirm_line, Some((LineChange::Accept(asked), _)) if asked == field)
                {
                    self.confirm_line = None;
                }
                self.load_pending(window, cx);
                self.notice = Some(Notice::Done(Text::PendingTextDiscarded));
            }
            Err(error) => self.notice = Some(Notice::Error(error.message())),
        }
        cx.notify();
    }

    /// Allows a name of the style's list in one section, or refuses it
    /// there again; every check on the screen reads the list anew.
    fn set_name_allowed(
        &mut self,
        section: StyleSection,
        name: &str,
        allowed: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.editing else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let changed = if allowed {
            bardo.allow_style_name(id, section, name)
        } else {
            bardo.refuse_style_name(id, section, name)
        };
        match changed {
            Ok(_) => {
                self.reload_list(cx);
                self.field_errors
                    .retain(|error| error.field != StyleField::Section(section));
                for field in PendingText::fields() {
                    self.check_pending(field, cx);
                }
            }
            Err(error) => self.notice = Some(Notice::Error(error.message())),
        }
        cx.notify();
    }

    /// What the reference videos ask: create the new style and learn it,
    /// or read again what a learning wrote.
    fn reference_event(
        &mut self,
        event: &ReferenceEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ReferenceEvent::CreateAndLearn { videos, consent } => {
                self.learn_new(videos, *consent, window, cx)
            }
            ReferenceEvent::Learned => {
                if let Some(id) = self.editing {
                    self.reload_list(cx);
                    if !self.dirty(cx) {
                        self.edit(id, window, cx);
                    } else {
                        self.load_pending(window, cx);
                    }
                    cx.notify();
                }
            }
        }
    }

    /// Creates the style on the form and starts learning it from
    /// `videos`, in one step.
    fn learn_new(
        &mut self,
        videos: &[ReferenceVideoDraft],
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing.is_some() || self.no_project {
            return;
        }
        self.field_errors.clear();
        self.notice = None;
        let draft = self.draft(cx);
        let learned = self
            .bardo
            .read(cx)
            .learn_new_style(self.owner, draft, videos, consent);
        match learned {
            Ok((style, _)) => {
                self.reload_list(cx);
                self.edit(style.id, window, cx);
                // Where the learning shows as it runs.
                self.tab = StyleTab::Reference;
                self.to_top();
                self.reference
                    .update(cx, |reference, cx| reference.learning_started(style.id, cx));
            }
            Err(LearningError::OverBudget(estimate)) => self
                .reference
                .update(cx, |reference, cx| reference.ask_new(estimate, cx)),
            Err(LearningError::Style(error)) => {
                self.show_error(error);
                // A marked field the ways do not show opens the fields,
                // which then stay while it is fixed.
                if self.new_step() == NewStyleStep::Fields {
                    self.by_hand = true;
                    self.to_top();
                }
            }
            Err(error) => self
                .reference
                .update(cx, |reference, cx| reference.new_failed(error, cx)),
        }
        cx.notify();
    }

    /// The sharing panel shows the edited style when the list's owner
    /// holds it: a global style on a project's list is shared from the
    /// global library's tab, not from here.
    fn show_sharing(&mut self, cx: &mut Context<Self>) {
        let shown = self
            .edited_style()
            .filter(|style| style.owner_project == self.owner)
            .map(|style| (LibraryItem::Style(style.id), style.name().to_owned()));
        self.sharing
            .update(cx, |sharing, cx| sharing.show(shown, cx));
        // Its reference videos follow the same pick; a linked copy says
        // there that it holds none.
        let edited = self.editing;
        let owner = self.new_owner();
        self.reference.update(cx, |reference, cx| match edited {
            Some(_) => reference.show(edited, cx),
            None => reference.show_new(owner, false, cx),
        });
    }

    fn show_error(&mut self, error: LearnedStyleError) {
        self.confirm_delete = None;
        self.confirm_line = None;
        match error {
            LearnedStyleError::InUse(uses) => self.confirm_delete = Some(uses),
            LearnedStyleError::LookInUse(used) => {
                self.confirm_line = Some((LineChange::Save, used));
            }
            LearnedStyleError::Invalid(errors) => {
                self.field_errors = errors;
                self.notice = Some(Notice::Error(Text::LearnedStyleInvalid));
            }
            other => self.notice = Some(Notice::Error(other.message())),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_seen(false, window, cx);
    }

    /// Saves the form, `confirmed` once the user saw what a new render
    /// line makes another look (#387).
    fn save_seen(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        let bardo = self.bardo.read(cx);
        let result = match self.editing {
            Some(id) => bardo.edit_learned_style(id, draft, confirmed),
            None if self.no_project => return,
            None => bardo.create_learned_style(self.owner, draft),
        };
        match result {
            Ok(saved) => {
                self.reload_list(cx);
                self.edit(saved.id, window, cx);
                self.notice = Some(Notice::Saved);
            }
            Err(error) => self.show_error(error),
        }
        cx.notify();
    }

    /// The style of `id` on the form, read again first: one just created
    /// in the global library from a project's entry.
    pub fn show(&mut self, id: LearnedStyleId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.edit(id, window, cx);
    }

    /// With no project open, saves the new style the form holds in the
    /// global library instead, so nothing typed is lost, and asks for it
    /// on the Global library's tab.
    fn create_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.no_project && self.editing.is_none()) {
            return;
        }
        let draft = self.draft(cx);
        match self.bardo.read(cx).create_learned_style(None, draft) {
            Ok(saved) => {
                self.start_new(window, cx);
                cx.emit(ShowGlobal(LibraryItem::Style(saved.id)));
            }
            Err(error) => self.show_error(error),
        }
        cx.notify();
    }

    /// Deletes the edited style, once the user saw where it is used.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let name = self
            .style(id)
            .map(|style| style.name().to_owned())
            .unwrap_or_default();
        match self.bardo.read(cx).delete_learned_style(id, true) {
            Ok(()) => {
                self.reload_list(cx);
                match self.first_listed() {
                    Some(next) => self.edit(next, window, cx),
                    None => self.start_new(window, cx),
                }
                self.notice = Some(Notice::Deleted(name));
            }
            Err(error) => self.show_error(error),
        }
        cx.notify();
    }

    /// Opens *Bring into the project* for the edited global style.
    fn start_bring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.edited_style().map(|style| style.name().to_owned()) else {
            return;
        };
        self.confirm_delete = None;
        self.notice = None;
        self.bring = Some(BringForm::new(&name, window, cx));
        cx.notify();
    }

    /// Copies the edited global style, as saved, into the open project
    /// under the typed name; a taken name comes back with a suggestion.
    fn bring_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(form)) = (self.editing, &self.bring) else {
            return;
        };
        let Some((project, project_name)) = library::open_project(self.bardo.read(cx)) else {
            return;
        };
        let name = form.typed(cx);
        let result = self
            .bardo
            .read(cx)
            .bring_learned_style_into_project(id, project, Some(&name));
        match result {
            Ok(copy) => {
                self.reload_list(cx);
                let shown = self.style(copy.id).is_some();
                self.edit(if shown { copy.id } else { id }, window, cx);
                self.notice = Some(Notice::Brought(copy.name().to_owned(), project_name));
            }
            Err(SharingError::NameClash { suggestion }) => {
                if let Some(form) = &mut self.bring {
                    form.error = Some(Text::LibraryNameClash);
                    form.name
                        .update(cx, |input, cx| input.set_value(suggestion, window, cx));
                }
            }
            Err(error) => {
                if let Some(form) = &mut self.bring {
                    form.error = Some(error.message());
                }
            }
        }
        cx.notify();
    }

    fn switch_part(&mut self, part: Part, cx: &mut Context<Self>) {
        self.part = part;
        cx.notify();
    }

    fn muted(text: impl IntoElement, cx: &App) -> AnyElement {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn catalog_collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "visual-style-list");
        let bardo = self.bardo.read(cx);
        collection.tiles = VisualStyle::ALL
            .into_iter()
            .enumerate()
            .map(|(ix, style)| {
                let mut tile = Tile::new(
                    ("visual-style", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.browsing = style;
                        cx.notify();
                    })),
                );
                tile.selected = self.browsing == style;
                tile.title = Some(tr(
                    bardo,
                    Text::VisualStyleName(StyleChoice::Catalog(style)),
                ));
                tile.text = Some(SharedString::from(style.prompt()));
                tile
            })
            .collect();
        collection
    }

    fn render_catalog(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let style = self.browsing;
        div()
            .child(
                v_flex()
                    .max_w(px(720.))
                    .gap_4()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(kit::title(tr(
                                bardo,
                                Text::VisualStyleName(StyleChoice::Catalog(style)),
                            )))
                            .child(Self::muted(tr(bardo, Text::StylesCatalogHint), cx)),
                    )
                    .child(
                        kit::card(cx)
                            .p_4()
                            .gap_3()
                            .child(
                                h_flex()
                                    .gap_1()
                                    .items_center()
                                    .child(kit::section_heading(tr(
                                        bardo,
                                        Text::StylesCatalogWords,
                                    )))
                                    .child(guide::info(
                                        bardo,
                                        "styles-catalog-info",
                                        tr(bardo, Text::StylesCatalogWordsHint),
                                        guide::refs::STYLES_CATALOG,
                                    )),
                            )
                            .child(
                                kit::well(cx)
                                    .p_3()
                                    .text_sm()
                                    .child(SharedString::from(style.prompt())),
                            )
                            .when(style.is_photographic(), |card| {
                                card.child(Self::muted(
                                    tr(bardo, Text::StylesCatalogPhotographic),
                                    cx,
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }

    fn learned_collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "learned-style-list");
        let bardo = self.bardo.read(cx);
        let tiles: Vec<Tile> = self
            .styles
            .iter()
            .enumerate()
            .map(|(ix, style)| {
                let id = style.id;
                let mut tile = Tile::new(
                    ("learned-style", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.edit(id, window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(style.name().to_owned()));
                let summary = std::iter::once(style.text.render_line())
                    .chain(
                        StyleSection::ALL
                            .into_iter()
                            .map(|section| style.text.section(section)),
                    )
                    .find(|text| !text.is_empty());
                tile.text = summary.map(|text| SharedString::from(text.to_owned()));
                tile.status = (self.scope == LibraryScope::Project && style.is_global())
                    .then(|| library::global_tag(bardo, cx))
                    .or_else(|| {
                        let shared = self.shared.get(&LibraryItem::Style(id))?;
                        sharing::sharing_tag(bardo, shared, cx)
                    });
                tile
            })
            .collect();
        let empty = if self.load_failed {
            kit::notice(Tone::Danger, tr(bardo, Text::StylesNotLoaded), cx).into_any_element()
        } else {
            let text = if self.no_project {
                Text::LibraryNoProject
            } else {
                Text::StylesEmpty
            };
            Self::muted(tr(bardo, text), cx)
        };
        collection.empty = Some(empty);
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection
    }

    fn error_for(&self, field: StyleField, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self
            .field_errors
            .iter()
            .find(|error| error.field == field)?;
        Some(self.problem_line(field, &error.problem, "field", cx))
    }

    /// What is wrong with a field's text, with *Allow* where a listed
    /// name is held in a section.
    fn problem_line(
        &self,
        field: StyleField,
        problem: &StyleProblem,
        place: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let line = div()
            .text_xs()
            .text_color(cx.theme().danger)
            .child(SharedString::from(bardo.style_problem_text(problem)));
        let allow = match (field, problem) {
            (StyleField::Section(section), StyleProblem::HoldsListedName(name))
                if self.editing.is_some() =>
            {
                let label = bardo.text_with(Text::StyleNameAllow, &[("name", name)]);
                let name = name.clone();
                Some(
                    Button::new(SharedString::from(format!(
                        "style-allow-{place}-{}",
                        section.code()
                    )))
                    .xsmall()
                    .outline()
                    .label(label)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.set_name_allowed(section, &name, true, cx)
                        },
                    )),
                )
            }
            _ => None,
        };
        v_flex()
            .gap_1()
            .items_start()
            .child(line)
            .children(allow)
            .into_any_element()
    }

    /// The field's pending text: written by Bardo, to edit, then accept
    /// or discard. Accepting is held while the field has unsaved changes
    /// or the text holds a name.
    fn pending_card(&self, field: StyleField, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ix = pending_ix(field)?;
        let review = self
            .pending
            .iter()
            .find(|review| review.pending.field == field)?;
        let code = PendingText::field_code(field)?;
        let problem = self.pending_problems[ix]
            .clone()
            .map(|problem| self.problem_line(field, &problem, "pending", cx));
        let unsaved = self.field_dirty(field, cx);
        let blocked = unsaved || self.pending_problems[ix].is_some();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        Some(
            kit::well(cx)
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .border_1()
                .border_color(theme.info)
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .child(tr(bardo, Text::PendingTextTitle)),
                        )
                        .child(guide::info(
                            bardo,
                            SharedString::from(format!("pending-info-{code}")),
                            tr(bardo, Text::StylePendingNote),
                            guide::refs::STYLES_PENDING,
                        ))
                        .child(div().text_xs().text_color(theme.muted_foreground).child(
                            SharedString::from(bardo.text_with(
                                Text::PendingTextWrittenAt,
                                &[("date", &bardo.analysis_time_text(review.pending.written_at))],
                            )),
                        )),
                )
                .children(Self::pending_change(bardo, &review.change, cx))
                .child(Textarea::new(&self.pending_areas[ix]))
                .children(problem)
                .when(unsaved, |well| {
                    well.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::PendingTextUnsaved)),
                    )
                })
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(SharedString::from(format!("pending-accept-{code}")))
                                .small()
                                .primary()
                                .label(tr(bardo, Text::PendingTextAccept))
                                .disabled(blocked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.accept_pending(field, window, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("pending-discard-{code}")))
                                .small()
                                .ghost()
                                .label(tr(bardo, Text::PendingTextDiscard))
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.discard_pending(field, window, cx)
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// What a field's pending text changes in its saved text (#388),
    /// sentence by sentence; nothing when it changes nothing.
    fn pending_change(bardo: &Bardo, change: &PendingChange, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        let line = |text: SharedString| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element()
        };
        match change {
            PendingChange::Same => None,
            PendingChange::New => Some(line(tr(bardo, Text::PendingChangeNew))),
            PendingChange::Changed { added, dropped } if added.is_empty() && dropped.is_empty() => {
                Some(line(tr(bardo, Text::PendingChangeOrder)))
            }
            PendingChange::Changed { added, dropped } => {
                let list = |label: Text, sentences: &[String]| {
                    (!sentences.is_empty()).then(|| {
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().font_medium().child(tr(bardo, label)))
                            .children(sentences.iter().map(|sentence| {
                                h_flex()
                                    .gap_1()
                                    .items_start()
                                    .text_xs()
                                    .child(div().text_color(theme.muted_foreground).child("•"))
                                    .child(div().flex_1().min_w_0().child(sentence.clone()))
                            }))
                    })
                };
                Some(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(tr(bardo, Text::PendingChangeTitle)),
                        )
                        .children(list(Text::PendingChangeAdds, added))
                        .children(list(Text::PendingChangeDrops, dropped))
                        .into_any_element(),
                )
            }
        }
    }

    /// The names the style's analyses met, with where each is allowed.
    fn render_names(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let style = self.edited_style()?;
        if style.names.is_empty() {
            return None;
        }
        let names = style.names.clone();
        let bardo = self.bardo.read(cx);
        let mut allowed: Vec<AnyElement> = Vec::new();
        for section in StyleSection::ALL {
            for name in names.allowed(section) {
                let section_name = bardo.text(Text::StyleSectionName(section)).into_owned();
                let name = name.clone();
                allowed.push(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(div().text_sm().child(SharedString::from(bardo.text_with(
                            Text::StyleNameAllowedIn,
                            &[("name", &name), ("section", &section_name)],
                        ))))
                        .child(
                            Button::new(SharedString::from(format!(
                                "style-refuse-{}-{}",
                                section.code(),
                                allowed.len()
                            )))
                            .xsmall()
                            .ghost()
                            .label(tr(bardo, Text::StyleNameRefuse))
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.set_name_allowed(section, &name, false, cx)
                                },
                            )),
                        )
                        .into_any_element(),
                );
            }
        }
        Some(
            kit::card(cx)
                .p_4()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(kit::section_heading(tr(bardo, Text::StyleNamesTitle)))
                        .child(guide::info(
                            bardo,
                            "style-names-list-info",
                            tr(bardo, Text::StyleNamesHint),
                            guide::refs::STYLES_NAMES,
                        )),
                )
                .child(
                    div()
                        .text_sm()
                        .child(SharedString::from(names.names().join(", "))),
                )
                .children(allowed)
                .into_any_element(),
        )
    }

    /// The settings the writing suggested, as text: nothing is applied.
    fn render_suggested(&self, cx: &App) -> Option<AnyElement> {
        let suggested = &self.edited_style()?.suggested;
        if suggested.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let rows: Vec<(Text, Option<SharedString>)> = vec![
            (
                Text::StyleSuggestedFormat,
                suggested
                    .format
                    .map(|format| tr(bardo, Text::VideoFormatName(format))),
            ),
            (
                Text::StyleSuggestedCaptions,
                suggested
                    .caption_style
                    .map(|style| tr(bardo, Text::CaptionStyleName(style))),
            ),
            (
                Text::StyleSuggestedHighlight,
                suggested
                    .caption_highlight
                    .map(|highlight| tr(bardo, Text::CaptionHighlightName(highlight))),
            ),
            (
                Text::StyleSuggestedTransition,
                suggested
                    .transition
                    .map(|kind| tr(bardo, Text::TransitionName(kind))),
            ),
            (
                Text::StyleSuggestedMotion,
                suggested.motion.map(|motion| match motion {
                    MotionPattern::None => tr(bardo, Text::MotionNone),
                    MotionPattern::Varied => tr(bardo, Text::MotionVaried),
                    MotionPattern::Same(kind) => tr(bardo, Text::MotionName(kind)),
                }),
            ),
            (
                Text::StyleSuggestedStrength,
                suggested
                    .motion_strength
                    .map(|strength| tr(bardo, Text::MotionStrengthName(strength))),
            ),
        ];
        Some(
            kit::card(cx)
                .p_4()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(kit::section_heading(tr(bardo, Text::StyleSuggestedTitle)))
                        .child(guide::info(
                            bardo,
                            "style-suggested-info",
                            tr(bardo, Text::StyleSuggestedHint),
                            guide::refs::STYLES_SUGGESTED,
                        )),
                )
                .children(rows.into_iter().filter_map(|(label, value)| {
                    let value = value?;
                    Some(
                        h_flex()
                            .gap_2()
                            .text_sm()
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr(bardo, label)),
                            )
                            .child(div().child(value)),
                    )
                }))
                .into_any_element(),
        )
    }

    fn use_line(bardo: &Bardo, used: &LearnedStyleUse) -> SharedString {
        match used {
            LearnedStyleUse::LinkedCopy { project } => bardo
                .text_with(Text::LearnedStyleUseLinked, &[("project", project)])
                .into(),
            LearnedStyleUse::ChannelDefault { project, channel } => bardo
                .text_with(
                    Text::LearnedStyleUseChannel,
                    &[("project", project), ("channel", channel)],
                )
                .into(),
            LearnedStyleUse::Video {
                project: Some((project, channel)),
                video,
            } => bardo
                .text_with(
                    Text::LearnedStyleUseVideo,
                    &[("project", project), ("channel", channel), ("video", video)],
                )
                .into(),
            LearnedStyleUse::Video {
                project: None,
                video,
            } => bardo
                .text_with(Text::LearnedStyleUseLooseVideo, &[("video", video)])
                .into(),
        }
    }

    fn render_uses(&self, cx: &App) -> Option<AnyElement> {
        self.editing?;
        let bardo = self.bardo.read(cx);
        let lines: Vec<AnyElement> = match self.uses.is_empty() {
            true => vec![Self::muted(tr(bardo, Text::LearnedStyleUsesNone), cx)],
            false => self
                .uses
                .iter()
                .map(|used| Self::muted(Self::use_line(bardo, used), cx))
                .collect(),
        };
        Some(
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .child(tr(bardo, Text::LearnedStyleUses)),
                )
                .children(lines)
                .into_any_element(),
        )
    }

    /// The card a render line change waits on (#387): what is drawn in
    /// the look, then the save or the accept again, or nothing.
    fn render_line_change(
        &self,
        change: LineChange,
        used: LookUse,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(cx.theme().warning)
            .child(
                div()
                    .font_semibold()
                    .child(tr(bardo, Text::LearnedLookChangeTitle)),
            )
            .child(div().text_sm().child(SharedString::from(bardo.text_with(
                Text::LearnedLookChangeBody,
                &[
                    ("videos", &used.videos.to_string()),
                    ("pictures", &used.pictures.to_string()),
                ],
            ))))
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("confirm-render-line")
                            .warning()
                            .label(tr(bardo, Text::LearnedLookChangeConfirm))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                match change {
                                    LineChange::Save => this.save_seen(true, window, cx),
                                    LineChange::Accept(field) => {
                                        this.accept_pending_seen(field, true, window, cx)
                                    }
                                }
                            })),
                    )
                    .child(
                        Button::new("cancel-render-line")
                            .ghost()
                            .label(tr(bardo, Text::LibraryCancel))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.confirm_line = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_delete(&self, uses: &[LearnedStyleUse], cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let name = self
            .edited_style()
            .map(|style| style.name().to_owned())
            .unwrap_or_default();
        let global_here = self.scope == LibraryScope::Project
            && self.edited_style().is_some_and(LearnedStyle::is_global);
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(theme.danger)
            .child(div().font_semibold().child(SharedString::from(
                bardo.text_with(Text::LearnedStyleDeleteTitle, &[("name", &name)]),
            )))
            .child(Self::muted(tr(bardo, Text::LearnedStyleDeleteHint), cx))
            .when(global_here, |card| {
                card.child(
                    div()
                        .text_sm()
                        .child(tr(bardo, Text::LearnedStyleDeleteGlobal)),
                )
            })
            // What is drawn in its learned look stays (#387).
            .when(!self.look_use.is_empty(), |card| {
                card.child(div().text_sm().child(SharedString::from(bardo.text_with(
                    Text::LearnedLookDeleteCount,
                    &[
                        ("videos", &self.look_use.videos.to_string()),
                        ("pictures", &self.look_use.pictures.to_string()),
                    ],
                ))))
            })
            // The linked copies that become independent, then the
            // channels and videos that go to no style (#383).
            .children([false, true].into_iter().filter_map(|in_use| {
                let lines: Vec<&LearnedStyleUse> = uses
                    .iter()
                    .filter(|used| used.is_style_in_use() == in_use)
                    .collect();
                let heading = if in_use {
                    Text::LearnedStyleDeleteUsed
                } else {
                    Text::LearnedStyleDeleteFollowed
                };
                (!lines.is_empty()).then(|| {
                    v_flex()
                        .gap_1()
                        .child(div().text_sm().child(tr(bardo, heading)))
                        .children(lines.into_iter().map(|used| {
                            div().text_sm().child(SharedString::from(format!(
                                "• {}",
                                Self::use_line(bardo, used)
                            )))
                        }))
                })
            }))
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("confirm-delete-style")
                            .danger()
                            .label(tr(bardo, Text::LearnedStyleConfirmDelete))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.delete(window, cx)
                            })),
                    )
                    .child(
                        Button::new("cancel-delete-style")
                            .ghost()
                            .label(tr(bardo, Text::LibraryCancel))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.confirm_delete = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// *Bring into the project* for the edited global style: the button,
    /// or its form once open. Only on a project's list.
    fn render_bring(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let style = self.edited_style()?;
        if self.scope != LibraryScope::Project || !style.is_global() {
            return None;
        }
        let (_, project) = library::open_project(self.bardo.read(cx))?;
        Some(match &self.bring {
            Some(form) => library::render_bring(
                "style-bring",
                &self.bardo,
                (form, &project),
                |this: &mut Self, window, cx| this.bring_in(window, cx),
                |this: &mut Self, _, cx| {
                    this.bring = None;
                    cx.notify();
                },
                cx,
            ),
            None => library::bring_button(
                "bring-style",
                &self.bardo,
                |this: &mut Self, window, cx| this.start_bring(window, cx),
                cx,
            ),
        })
    }

    /// Another page of the item starts at its top: its tabs and the
    /// steps of a new style share one scroll.
    fn to_top(&self) {
        self.form_scroll.set_offset(point(px(0.), px(0.)));
    }

    fn show_tab(&mut self, tab: StyleTab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.to_top();
        }
        self.tab = tab;
        cx.notify();
    }

    /// Scrolls the field whose pending text waits to the top of the form.
    fn go_to_pending(&mut self, field: StyleField, cx: &mut Context<Self>) {
        let at = pending_ix(field).and_then(|ix| self.pending_spots.borrow()[ix]);
        let Some(at) = at else {
            return;
        };
        let scroll = &self.form_scroll;
        let (current, max) = (scroll.offset(), scroll.max_offset());
        let wanted = current.y + scroll.bounds().top() - at.top() + px(SPOT_MARGIN);
        scroll.set_offset(point(current.x, wanted.clamp(-max.y, px(0.))));
        cx.notify();
    }

    /// `element` as the place *go to* scrolls to for `field`: an invisible
    /// child records where it was drawn.
    fn spot(&self, field: StyleField, element: impl IntoElement) -> Div {
        let spots = Rc::clone(&self.pending_spots);
        let ix = pending_ix(field);
        div().relative().child(element).child(
            canvas(
                move |bounds, _, _| {
                    if let Some(ix) = ix {
                        spots.borrow_mut()[ix] = Some(bounds);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    /// What *New learned style* shows.
    fn new_step(&self) -> NewStyleStep {
        let marked = self
            .field_errors
            .iter()
            .any(|error| error.field != StyleField::Name);
        NewStyleStep::of(self.new_owner().is_some(), self.by_hand, marked)
    }

    /// Whether the render line or a section holds text, typed by hand.
    fn wrote_by_hand(&self, cx: &App) -> bool {
        let draft = self.draft(cx);
        !draft.render_line.trim().is_empty()
            || draft.sections.iter().any(|text| !text.trim().is_empty())
    }

    /// What the last action said, as a line.
    fn notice_line(&self, cx: &App) -> Option<Div> {
        let bardo = self.bardo.read(cx);
        self.notice.as_ref().map(|notice| {
            let (tone, text): (Tone, SharedString) = match notice {
                Notice::Saved => (Tone::Success, tr(bardo, Text::LearnedStyleSaved)),
                Notice::Deleted(name) => (
                    Tone::Neutral,
                    bardo
                        .text_with(Text::LearnedStyleDeleted, &[("name", name)])
                        .into(),
                ),
                Notice::Brought(name, project) => (
                    Tone::Success,
                    bardo
                        .text_with(
                            Text::LearnedStyleBrought,
                            &[("name", name), ("project", project)],
                        )
                        .into(),
                ),
                Notice::Done(text) => (Tone::Success, tr(bardo, *text)),
                Notice::Error(text) => (Tone::Danger, tr(bardo, *text)),
            };
            kit::notice(tone, text, cx)
        })
    }

    fn name_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let error = self.error_for(StyleField::Name, cx);
        let bardo = self.bardo.read(cx);
        kit::field(
            tr(bardo, Text::LearnedStyleName),
            Some(guide::info(
                bardo,
                "style-name-info",
                tr(bardo, Text::LearnedStyleNameHint),
                guide::refs::STYLES_SECTIONS,
            )),
            Input::new(&self.name).into_any_element(),
            error,
        )
        .into_any_element()
    }

    /// The name, the render line and the six sections, each with its
    /// pending text under it. `accept_change`: the card an accepted render
    /// line waits on, shown where it was asked.
    fn render_fields(
        &self,
        accept_change: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.name_field(cx);
        let line_error = self.error_for(StyleField::RenderLine, cx);
        let section_errors =
            StyleSection::ALL.map(|section| self.error_for(StyleField::Section(section), cx));
        let line_pending = self.pending_card(StyleField::RenderLine, cx);
        let section_pending =
            StyleSection::ALL.map(|section| self.pending_card(StyleField::Section(section), cx));
        let bardo = self.bardo.read(cx);
        let scroll = Some(&self.form_scroll);
        let sections = StyleSection::ALL
            .into_iter()
            .zip(&self.sections)
            .zip(section_errors)
            .zip(section_pending)
            .map(|(((section, area), error), pending)| {
                self.spot(
                    StyleField::Section(section),
                    v_flex()
                        .gap_2()
                        .child(kit::field(
                            tr(bardo, Text::StyleSectionName(section)),
                            None,
                            Textarea::new(area).into_any_element(),
                            error.or_else(|| {
                                Some(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(tr(bardo, Text::StyleSectionHint(section)))
                                        .into_any_element(),
                                )
                            }),
                        ))
                        .children(pending),
                )
            });
        kit::anchor_in(
            TourAnchor::Control(Control::StyleSections),
            v_flex()
                .gap_4()
                .child(
                    kit::card(cx).p_4().gap_4().child(name).child(
                        self.spot(
                            StyleField::RenderLine,
                            v_flex()
                                .gap_4()
                                .child(kit::anchor_in(
                                    TourAnchor::Control(Control::StyleRenderLine),
                                    kit::field(
                                        tr(bardo, Text::LearnedStyleRenderLine),
                                        Some(guide::info(
                                            bardo,
                                            "style-render-line-info",
                                            tr(bardo, Text::LearnedStyleRenderLineHint),
                                            guide::refs::STYLES_RENDER_LINE,
                                        )),
                                        Textarea::new(&self.render_line).into_any_element(),
                                        line_error,
                                    ),
                                    scroll,
                                ))
                                .children(line_pending)
                                .children(accept_change),
                        ),
                    ),
                )
                .child(
                    kit::card(cx)
                        .p_4()
                        .gap_4()
                        .child(kit::section_heading(tr(
                            bardo,
                            Text::LearnedStyleSectionsTitle,
                        )))
                        .children(sections),
                ),
            scroll,
        )
        .into_any_element()
    }

    /// The bar at the foot of a style's text: *Save*, on only while
    /// something changed, and what the last action said. A save that
    /// changes the render line asks here, where it was pressed.
    fn save_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let line_change = match self.confirm_line {
            Some((change @ LineChange::Save, used)) => {
                Some(self.render_line_change(change, used, cx))
            }
            _ => None,
        };
        let new = self.editing.is_none();
        let linked = self.sharing.read(cx).is_linked();
        // With no project open a new style has nowhere to be saved but
        // the global library, so the button creates it there and the top
        // of the form says so (#464); a linked copy changes only in its
        // original.
        let main = MainSave::of(SaveBlock::of(self.no_project, !new, linked, false), true);
        let named = !self.name.read(cx).value().trim().is_empty();
        let bar = SaveBar::of(main, self.dirty(cx), new, named);
        let said = self.notice_line(cx);
        let bardo = self.bardo.read(cx);
        let action = if new {
            Text::LearnedStyleCreate
        } else {
            Text::LearnedStyleSave
        };
        // A disabled save says why (#411), also beside what the last
        // action said when that does not already tell it.
        let why = match (&bar, &self.notice) {
            (SaveBar::Blocked(_) | SaveBar::Unnamed, _) => true,
            (SaveBar::Unchanged, Some(Notice::Error(_))) => true,
            (_, notice) => notice.is_none(),
        };
        let note = v_flex()
            .gap_1()
            .children(said)
            .when(why, |note| {
                note.child(Self::muted(tr(bardo, bar.note(new)), cx))
            })
            .into_any_element();
        kit::anchor(
            TourAnchor::Control(Control::StyleActions),
            v_flex().gap_2().children(line_change).child(
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .items_center()
                    .child(
                        Button::new("save-style")
                            .primary()
                            .label(tr(bardo, main.label(action)))
                            .disabled(!bar.enabled())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                if main == MainSave::CreateGlobal {
                                    this.create_global(window, cx);
                                } else {
                                    this.save(window, cx);
                                }
                            })),
                    )
                    .child(guide::info(
                        bardo,
                        "style-names-info",
                        tr(bardo, Text::LearnedStyleNamesHint),
                        guide::refs::STYLES_NAMES,
                    ))
                    .child(div().flex_1().min_w_0().child(note)),
            ),
        )
        .into_any_element()
    }

    /// The line over a style's text that counts the texts waiting, with
    /// a way to each.
    fn render_waiting(&self, waiting: &[StyleField], cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = self.bardo.read(cx).style_waiting_line(waiting.len())?;
        let chips: Vec<AnyElement> =
            waiting
                .iter()
                .enumerate()
                .map(|(ix, field)| {
                    let field = *field;
                    let name = self.bardo.read(cx).style_field_name(field);
                    Button::new(("pending-go", ix))
                        .xsmall()
                        .outline()
                        .label(SharedString::from(name))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.go_to_pending(field, cx)
                        }))
                        .into_any_element()
                })
                .collect();
        let bardo = self.bardo.read(cx);
        Some(
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(cx.theme().info)
                        .child(SharedString::from(line)),
                )
                .child(guide::info(
                    bardo,
                    "style-pending-info",
                    tr(bardo, Text::StylePendingNote),
                    guide::refs::STYLES_PENDING,
                ))
                .children(chips)
                .into_any_element(),
        )
    }

    /// The Text tab: the fields, and beside them (under them where the
    /// screen is narrow) the names kept out and the suggested settings.
    fn render_text_tab(&self, waiting: &[StyleField], cx: &mut Context<Self>) -> AnyElement {
        let accept_change = match self.confirm_line {
            Some((change @ LineChange::Accept(_), used)) => {
                Some(self.render_line_change(change, used, cx))
            }
            _ => None,
        };
        let waiting = self.render_waiting(waiting, cx);
        let fields = self.render_fields(accept_change, cx);
        let names = self.render_names(cx);
        let suggested = self.render_suggested(cx);
        let side = (names.is_some() || suggested.is_some()).then(|| {
            v_flex()
                .flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(px(SIDE_BASIS))
                .min_w_0()
                .gap_4()
                .children(names)
                .children(suggested)
        });
        let alone = side.is_none();
        v_flex()
            .gap_4()
            .children(waiting)
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .flex_grow(1.)
                            .flex_shrink(1.)
                            .flex_basis(px(FIELDS_BASIS))
                            .min_w_0()
                            .when(alone, |fields| fields.max_w(px(FIELDS_ALONE)))
                            .child(fields),
                    )
                    .children(side),
            )
            .into_any_element()
    }

    /// The Use and sharing tab: where the style is used, *Bring into the
    /// project* for a global one, and its sharing.
    fn render_sharing_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let uses = self.render_uses(cx);
        let bring = self.render_bring(cx);
        let has_sharing = self.sharing.read(cx).has_content();
        v_flex()
            .max_w(px(FIELDS_ALONE))
            .gap_4()
            .children(uses.map(|uses| kit::card(cx).p_4().child(uses)))
            .children(bring)
            .when(has_sharing, |tab| {
                tab.child(kit::anchor_in(
                    TourAnchor::Control(Control::LibrarySharing),
                    self.sharing.clone(),
                    Some(&self.form_scroll),
                ))
            })
            .into_any_element()
    }

    /// A learned style under its tabs, and the bar pinned under it.
    fn render_style(&self, cx: &mut Context<Self>) -> (AnyElement, Option<AnyElement>) {
        let Some(style) = self.edited_style() else {
            return (div().into_any_element(), None);
        };
        let name = SharedString::from(style.name().to_owned());
        let global_here = self.scope == LibraryScope::Project && style.is_global();
        let tab = self.tab;
        let delete = self
            .confirm_delete
            .clone()
            .map(|uses| self.render_delete(&uses, cx));
        let waiting = waiting_fields(&self.pending);
        let (shown, pinned) = match tab {
            StyleTab::Text => (self.render_text_tab(&waiting, cx), Some(self.save_bar(cx))),
            StyleTab::Reference => (self.reference.clone().into_any_element(), None),
            StyleTab::Sharing => (self.render_sharing_tab(cx), None),
        };
        // The bar says what the last action did; without it, the top does.
        let said = pinned.is_none().then(|| self.notice_line(cx)).flatten();
        let this = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let labels = StyleTab::ALL
            .iter()
            .map(|tab| SharedString::from(bardo.style_tab_label(*tab, waiting.len())))
            .collect();
        let tabs = kit::wrapping_tabs(
            "style-tabs",
            labels,
            StyleTab::ALL
                .iter()
                .position(|known| *known == tab)
                .unwrap_or_default(),
            move |index, _, cx| {
                if let Some(tab) = StyleTab::ALL.get(index) {
                    let _ = this.update(cx, |this, cx| this.show_tab(*tab, cx));
                }
            },
            cx,
        );
        let head = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .items_center()
                            .child(kit::title(name).min_w_0())
                            .child(guide::info(
                                bardo,
                                "style-form-info",
                                tr(bardo, Text::LearnedStyleFormHint),
                                guide::refs::STYLES_SECTIONS,
                            )),
                    )
                    .child(
                        Button::new("delete-style")
                            .small()
                            .ghost()
                            .label(tr(bardo, Text::LearnedStyleDelete))
                            .disabled(self.confirm_delete.is_some())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                // The card lists where it is used first.
                                this.read_uses(cx);
                                this.read_look_use(cx);
                                this.confirm_delete = Some(this.uses.clone());
                                this.notice = None;
                                cx.notify();
                            })),
                    ),
            )
            .when(global_here, |head| {
                head.child(library::global_note(bardo, cx))
            });
        let body = v_flex()
            .gap_4()
            .child(head)
            .children(delete)
            .children(said)
            .child(tabs)
            .child(shown)
            .into_any_element();
        (body, pinned)
    }

    /// *New learned style*: the two ways in side by side, or the fields
    /// once the user chose to write, with the bar that creates it.
    fn render_new(&self, cx: &mut Context<Self>) -> (AnyElement, Option<AnyElement>) {
        let can_learn = self.new_owner().is_some();
        let step = self.new_step();
        let linked = self.sharing.read(cx).is_linked();
        let main = MainSave::of(SaveBlock::of(self.no_project, false, linked, false), true);
        let title = |bardo: &Bardo, cx: &App| {
            v_flex()
                .gap_1()
                .child(kit::title(tr(bardo, Text::LearnedStyleNewTitle)))
                .children(library::main_save_notice(bardo, main, cx))
        };
        match step {
            NewStyleStep::Ways => {
                let name = self.name_field(cx);
                let kept = self.wrote_by_hand(cx);
                let said = self.notice_line(cx);
                // Importing needs a project to import into.
                let import = (!self.no_project)
                    .then(|| library::import_row(&self.import, None, cx))
                    .flatten();
                let bardo = self.bardo.read(cx);
                let learn = kit::card(cx)
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(px(LEARN_BASIS))
                    .min_w_0()
                    .p_4()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(kit::section_heading(tr(bardo, Text::NewStyleLearnTitle)))
                            .child(Self::muted(tr(bardo, Text::ReferenceVideoNewHint), cx)),
                    )
                    .child(name)
                    .when(kept, |card| {
                        card.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(tr(bardo, Text::NewStyleTypedKept)),
                        )
                    })
                    .child(self.reference.clone());
                let by_hand = kit::card(cx)
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(px(SIDE_BASIS))
                    .min_w_0()
                    .p_4()
                    .gap_3()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(kit::section_heading(tr(bardo, Text::NewStyleByHandTitle)))
                            .child(Self::muted(tr(bardo, Text::NewStyleByHandHint), cx)),
                    )
                    .child(
                        h_flex().child(
                            Button::new("style-by-hand")
                                .outline()
                                .label(tr(bardo, Text::NewStyleByHandStart))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.by_hand = true;
                                    this.to_top();
                                    cx.notify();
                                })),
                        ),
                    );
                let body = v_flex()
                    .gap_4()
                    .child(title(bardo, cx))
                    .children(said)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_start()
                            .gap_4()
                            .child(learn)
                            .child(by_hand),
                    )
                    .children(import.map(|import| {
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_medium()
                                    .child(tr(bardo, Text::NewStyleBringTitle)),
                            )
                            .child(import)
                    }))
                    .into_any_element();
                (body, None)
            }
            NewStyleStep::Fields => {
                let fields = self.render_fields(None, cx);
                let bar = self.save_bar(cx);
                let picked = self.reference.read(cx).picked();
                let bardo = self.bardo.read(cx);
                // Videos picked on the other way in are not part of a
                // style created here: say so before they are dropped.
                let waiting = (can_learn && picked > 0).then(|| {
                    kit::notice(
                        Tone::Warning,
                        SharedString::from(bardo.text_with(
                            Text::NewStyleVideosWait,
                            &[("count", &picked.to_string())],
                        )),
                        cx,
                    )
                });
                let body = v_flex()
                    .max_w(px(FIELDS_ALONE))
                    .gap_4()
                    .child(title(bardo, cx))
                    .when(can_learn, |body| {
                        body.child(
                            h_flex().child(
                                Button::new("style-ways")
                                    .small()
                                    .ghost()
                                    .icon(IconName::ChevronLeft)
                                    .label(tr(bardo, Text::NewStyleBackToWays))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.by_hand = false;
                                        this.field_errors.clear();
                                        // What it said was about the
                                        // fields this leaves.
                                        if matches!(this.notice, Some(Notice::Error(_))) {
                                            this.notice = None;
                                        }
                                        this.to_top();
                                        cx.notify();
                                    })),
                            ),
                        )
                    })
                    .children(waiting)
                    .child(fields)
                    .when(!can_learn, |body| {
                        body.child(Self::muted(tr(bardo, Text::ReferenceVideoCreateFirst), cx))
                    })
                    .into_any_element();
                (body, Some(bar))
            }
        }
    }
}

impl Render for StylesScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The tour's steps past the first are about the learned styles, and
        // so is a pointer to one of their controls.
        let toured = self.bardo.read(cx).lit_anchor().is_some_and(|anchor| {
            anchor != TourAnchor::Control(Control::StylesParts)
                && Tour::get(TourId::Styles)
                    .steps
                    .iter()
                    .any(|step| step.anchor == Some(anchor))
        });
        if toured {
            self.part = Part::Learned;
        }
        // A lit control shows on the tab that holds it.
        if let Some(TourAnchor::Control(control)) = self.bardo.read(cx).lit_anchor()
            && let Some(tab) = StyleTab::holding(control)
            && self.tab != tab
        {
            self.to_top();
            self.tab = tab;
        }
        let part = self.part;
        let (collection, body, pinned) = match part {
            Part::Visual => (self.catalog_collection(cx), self.render_catalog(cx), None),
            Part::Learned => {
                let collection = self.learned_collection(cx);
                let (body, pinned) = match self.editing {
                    Some(_) => self.render_style(cx),
                    None => self.render_new(cx),
                };
                (collection, body, pinned)
            }
        };
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Styles, cx);
        let info = guide::info(
            bardo,
            "styles-info",
            tr(bardo, Text::StylesHint),
            guide::refs::STYLES_PARTS,
        )
        .into_any_element();
        header.info = guide::header_info(
            bardo,
            Destination::Styles,
            self.has_content(),
            Some(info),
            cx,
        );
        let mut actions = vec![
            kit::anchor(
                TourAnchor::Control(Control::StylesParts),
                Part::ALL
                    .into_iter()
                    .fold(
                        TabBar::new("styles-part")
                            .segmented()
                            .small()
                            .selected_index(
                                Part::ALL
                                    .iter()
                                    .position(|p| *p == part)
                                    .unwrap_or_default(),
                            ),
                        |bar, part| bar.child(Tab::new().label(tr(bardo, part.label()))),
                    )
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if let Some(part) = Part::ALL.get(*index) {
                            this.switch_part(*part, cx);
                        }
                    })),
            )
            .into_any_element(),
        ];
        if part == Part::Learned {
            actions.push(
                Button::new("new-learned-style")
                    .small()
                    .primary()
                    .label(tr(bardo, Text::NewLearnedStyle))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.start_new(window, cx)),
                    )
                    .into_any_element(),
            );
        }
        header.actions = actions;
        let mut parts = ScreenParts::new(header);
        // The month's budgets past 80%, once for the screen (#462).
        parts.notices.extend(crate::spend::budget_notice(bardo, cx));
        parts.collection = Some(collection);
        let mut inspector = Inspector::new(vec![body]);
        inspector.pinned = pinned;
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        layout::screen(parts, cx)
    }
}
