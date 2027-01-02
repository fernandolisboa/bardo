//! Styles screen (#382): the catalog of visual styles to browse, and the
//! learned styles (ways of making videos written down as text) as a
//! collection with the picked one as its inspector, under three tabs
//! (#461): its text (name, render line, six sections) with *Save* pinned
//! at the foot, its reference videos, and where it is used and shared. A
//! new style starts on two ways in: learn from videos, or write by hand.
//! The same screen shows the open project's styles on Styles and the
//! global library's on its Styles tab. Text Bardo wrote from reference
//! videos (#385) waits below its field as pending text, to edit, accept
//! or discard; the style's names and suggested settings are groups under
//! the sections. Rules, the names check and the name floor live in
//! `bardo_app` and `bardo_domain`; this file maps the form to a
//! `LearnedStyleDraft` and results back to the screen.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    ChangedSentence, LearnedStyle, LearnedStyleDraft, LearnedStyleId, LearnedStyleText,
    LibraryItem, LibraryKind, PendingChange, PendingText, ProjectId, ReferenceVideoDraft,
    SentenceFate, Sharing, StyleChoice, StyleField, StyleFieldError, StyleProblem, StyleSection,
    TourId, VisualStyle, field_problem,
};
use bardo_app::{
    BarSaid, Bardo, BudgetConsent, Control, Destination, GuideRef, LearnedStyleError,
    LearnedStyleUse, LearningError, LookUse, MainSave, NewStyleStep, PendingReview, SaveBar,
    SaveBlock, SharingError, StyleHelp, StyleItemAction, StyleShown, StyleTab, StylesView, Text,
    Tour, TourAnchor, learned_part_holds, oldest_waiting, setting_label, suggested_value,
    waiting_fields,
};
use gpui_kit::component::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Div, Entity, EventEmitter, FocusHandle, HighlightStyle,
    Pixels, ScrollHandle, SharedString, StrikethroughStyle, StyledText, Subscription,
    UnderlineStyle, Window, canvas, div, point, px,
};

use crate::appearance::look;
use crate::empties;
use crate::icons;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{self, Leaving, RecordForm};
use crate::library::{self, BringForm, LibraryScope, ShowGlobal};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, FieldHint, Form, FormField, FormGroup,
    FormHeading, Header, Inspector, More, MoreItem, ScreenParts, Tile,
};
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

/// A changed text as one: what goes struck out, what comes underlined on
/// a tint, so neither is told by its color alone.
fn marked_text(sentences: &[ChangedSentence], cx: &App) -> StyledText {
    let t = &look(cx).tokens;
    let mut text = String::new();
    let mut marks = Vec::new();
    for sentence in sentences {
        if !text.is_empty() {
            text.push(if sentence.starts_line { '\n' } else { ' ' });
        }
        let start = text.len();
        text.push_str(&sentence.text);
        let mark = match sentence.fate {
            SentenceFate::Stays => continue,
            SentenceFate::Goes => HighlightStyle {
                color: Some(t.danger),
                strikethrough: Some(StrikethroughStyle {
                    thickness: t.border_width,
                    color: Some(t.danger),
                }),
                ..HighlightStyle::default()
            },
            SentenceFate::Comes => HighlightStyle {
                background_color: Some(t.success_bg),
                underline: Some(UnderlineStyle {
                    thickness: t.border_width,
                    color: Some(t.success),
                    wavy: false,
                }),
                ..HighlightStyle::default()
            },
        };
        marks.push((start..text.len(), mark));
    }
    StyledText::new(text).with_highlights(marks)
}

/// Whether *Allow* answers `problem` in `field`; anything else is taken out
/// of the text by hand.
fn can_allow(field: StyleField, problem: &StyleProblem) -> bool {
    matches!(
        (field, problem),
        (StyleField::Section(_), StyleProblem::HoldsListedName(_))
    )
}

/// The room left over a field *go to* scrolls to: its label shows over
/// the text the spot is.
const SPOT_MARGIN: f32 = 48.;

fn pending_ix(field: StyleField) -> Option<usize> {
    PendingText::fields()
        .iter()
        .position(|known| *known == field)
}

impl EventEmitter<ShowGlobal> for StylesScreen {}

pub struct StylesScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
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
    /// The buttons that answer the text that leads come into view once: a
    /// style opened on them.
    show_waiting: Rc<kit::Reveal>,
    /// It takes the keyboard too, after an answer to the one before.
    accept_focus: Rc<Cell<bool>>,
    /// The field whose text was answered last, with nothing after it to
    /// answer: Tab goes on from there.
    answered: Option<StyleField>,
    answered_focus: FocusHandle,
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
    /// The pending texts open to edit, in place of what they change.
    pending_open: [bool; PENDING_FIELDS],
    /// *Import from another project* and *Open item file…*.
    import: Entity<ImportPanel>,
    /// How the listed styles take part in sharing, for their tags.
    shared: HashMap<LibraryItem, Sharing>,
    _subscriptions: Vec<Subscription>,
}

impl StylesScreen {
    /// Two fields of the form.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<InputState>, Entity<TextareaState>) {
        (self.name.clone(), self.render_line.clone())
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.form_scroll.clone()
    }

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
        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "style-sharing").in_menu());
        let import = cx
            .new(|_| ImportPanel::new(bardo.clone(), "style-import", LibraryKind::Style).in_menu());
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
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            scope,
            owner: None,
            no_project: false,
            part: Part::Learned,
            tab: StyleTab::Text,
            by_hand: false,
            pending_spots: Rc::default(),
            show_waiting: Rc::default(),
            accept_focus: Rc::default(),
            answered: None,
            answered_focus: cx.focus_handle(),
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
            pending_open: Default::default(),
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
        // A new one typed with no project open is about none of them: it
        // stays when a first project opens by itself.
        let typed = self.no_project && self.editing.is_none() && self.unsaved(cx);
        // Read only when the screen reloads, so a form is never saved into
        // a project opened meanwhile.
        (self.owner, self.no_project) = self.scope.owner(self.bardo.read(cx));
        self.reload_list(cx);
        let stored = self
            .editing
            .and_then(|id| self.style(id))
            .map(|style| style.text.clone());
        match (self.editing, stored) {
            _ if owner != self.owner && !typed => match self.first_listed() {
                Some(first) => self.edit(first, window, cx),
                None => self.start_new(window, cx),
            },
            (Some(id), Some(stored))
                if self.filled.as_ref() != Some(&stored) && !self.dirty(cx) =>
            {
                self.edit(id, window, cx)
            }
            (Some(_), None) => self.start_new(window, cx),
            (_, stored) => {
                if let Some(stored) = stored {
                    self.catch_up(stored, window, cx);
                }
                self.show_sharing(cx);
                self.read_uses(cx);
            }
        }
        cx.notify();
    }

    /// What the last action said goes, wherever it stands: another begins
    /// (#1078).
    fn quiet(&mut self, cx: &mut Context<Self>) {
        self.unsay();
        sharing::hush(&self.sharing, &self.import, cx);
    }

    /// What the screen itself last said goes.
    fn unsay(&mut self) {
        self.notice = None;
    }

    /// A sharing change: the list re-reads, and shows an arrived style.
    fn shared_changed(&mut self, event: SharingEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SharingEvent::Acted(panel) => {
                self.unsay();
                sharing::hush_other(panel, &self.sharing, &self.import, cx);
                cx.notify();
            }
            SharingEvent::Changed => {
                self.reload(window, cx);
                sharing::heard(&self.sharing, cx);
            }
            SharingEvent::Show(LibraryItem::Style(id)) => {
                self.reload_list(cx);
                self.part = Part::Learned;
                let name = self.named(id);
                let import = self.import.clone();
                sharing::open_brought(self, id, name, &import, window, cx);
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
        sharing::hush_done(&self.sharing, &self.import, cx);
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

    /// The style on the form as it is stored now.
    fn stored(&self, cx: &App) -> Option<LearnedStyleText> {
        let id = self.editing?;
        let all = self.bardo.read(cx).learned_styles(self.owner).ok()?;
        all.into_iter().find(|it| it.id == id).map(|it| it.text)
    }

    /// Takes in what changed elsewhere since the form was filled, under what
    /// was typed here: a save writes the whole form (#1008).
    fn catch_up(&mut self, stored: LearnedStyleText, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filled) = self.filled.as_ref().filter(|filled| **filled != stored) else {
            return;
        };
        let now = LearnedStyleDraft::from(&stored);
        let draft = (self.draft(cx)).typed_over(&LearnedStyleDraft::from(filled), &now);
        self.field_errors.clear();
        self.confirm_line = None;
        self.bring = None;
        self.fill(&draft, window, cx);
        self.filled = Some(stored);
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
        self.import.update(cx, |import, cx| import.hush(cx));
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
        let opens = self.editing != Some(id);
        if opens {
            self.tab = StyleTab::Text;
            self.to_top();
        }
        self.editing = Some(id);
        self.show_sharing(cx);
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
        self.fill(&LearnedStyleDraft::from(&style.text), window, cx);
        self.filled = Some(style.text);
        self.read_uses(cx);
        self.load_pending(window, cx);
        // One with a text waiting opens with its buttons in sight.
        if opens {
            match self.pending.is_empty() {
                true => self.show_waiting.forget(),
                false => self.show_waiting.ask(),
            }
        }
        cx.notify();
    }

    /// The waiting text whose *Accept* leads: the oldest that can be
    /// accepted as it is. The user's own changes to the style, and a
    /// question about it, come first.
    fn leading_text(&self, cx: &App) -> Option<StyleField> {
        if self.confirm_line.is_some() || self.leaving.asks() || self.dirty(cx) {
            return None;
        }
        oldest_waiting(&self.pending, |field| {
            pending_ix(field).is_some_and(|ix| self.pending_problems[ix].is_none())
                && !self.field_dirty(field, cx)
        })
    }

    /// The text that waits for the user's next answer: the one that leads,
    /// else the oldest with a name to take out before it can be accepted.
    fn awaited_text(&self, cx: &App) -> Option<StyleField> {
        self.leading_text(cx).or_else(|| {
            if self.confirm_line.is_some() || self.leaving.asks() || self.dirty(cx) {
                return None;
            }
            oldest_waiting(&self.pending, |field| !self.field_dirty(field, cx))
        })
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
                self.pending_open[ix] = false;
            }
        }
    }

    /// Whether a pending text was edited and not accepted: it has buttons
    /// of its own.
    fn pending_edited(&self, cx: &App) -> bool {
        self.first_pending_edited(cx).is_some()
    }

    fn first_pending_edited(&self, cx: &App) -> Option<usize> {
        self.pending.iter().find_map(|review| {
            pending_ix(review.pending.field).filter(|ix| {
                self.pending_areas[*ix].read(cx).value() != review.pending.text.as_str()
            })
        })
    }

    /// Checks a field's pending text as the user edits it.
    fn check_pending(&mut self, field: StyleField, cx: &mut Context<Self>) {
        let Some(ix) = pending_ix(field) else {
            return;
        };
        let text = self.pending_areas[ix].read(cx).value().to_string();
        // What held the text open was its name: with the name gone in the
        // middle of typing, the field stays.
        self.pending_open[ix] |= self.pending_problems[ix].is_some();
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
        self.quiet(cx);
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
                self.lead_on(field, window, cx);
            }
            Err(LearnedStyleError::Invalid(errors)) => {
                self.pending_problems[ix] = errors.into_iter().next().map(|error| error.problem);
            }
            Err(LearnedStyleError::LookInUse(used)) => {
                self.confirm_line = Some((LineChange::Accept(field), used));
                kit::show_question();
            }
            Err(error) => self.notice = Some(Notice::Error(error.message())),
        }
        cx.notify();
    }

    /// After an answer to `field`: the text that waits next is in view, with
    /// the keyboard on its *Accept*, or on what holds it back (#1021). With
    /// none to answer, Tab goes on from `field`.
    fn lead_on(&mut self, field: StyleField, window: &mut Window, cx: &mut Context<Self>) {
        let Some((next, ix)) = self
            .awaited_text(cx)
            .and_then(|next| Some((next, pending_ix(next)?)))
        else {
            self.stay_at(field, window, cx);
            return;
        };
        self.show_waiting.ask();
        match &self.pending_problems[ix] {
            Some(problem) if !can_allow(next, problem) => {
                self.pending_areas[ix].update(cx, |area, cx| area.focus(window, cx));
            }
            _ => self.accept_focus.set(true),
        }
    }

    fn stay_at(&mut self, field: StyleField, window: &mut Window, cx: &mut Context<Self>) {
        self.answered = Some(field);
        window.focus(&self.answered_focus, cx);
    }

    fn discard_pending(&mut self, field: StyleField, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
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
                self.lead_on(field, window, cx);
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quiet(cx);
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
                // The *Allow* pressed is gone: its text can be answered now.
                let field = StyleField::Section(section);
                if allowed && self.awaited_text(cx) == Some(field) {
                    self.lead_on(field, window, cx);
                } else if allowed {
                    self.stay_at(field, window, cx);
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
        self.quiet(cx);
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
                kit::show_question();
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
        self.quiet(cx);
        if !confirmed {
            self.leaving.forget();
        }
        if let Some(stored) = self.stored(cx) {
            self.catch_up(stored, window, cx);
        }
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
            Err(error) => {
                let asks = matches!(error, LearnedStyleError::LookInUse(_));
                self.show_error(error);
                if !asks {
                    leaving::refused(self, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Opens `id` from elsewhere than its row, asking first where that
    /// would drop what was typed in another.
    fn come_to(&mut self, id: LearnedStyleId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.named(id);
        leaving::open(self, id, name, window, cx);
    }

    /// The name the list shows `id` under.
    fn named(&self, id: LearnedStyleId) -> SharedString {
        (self.style(id))
            .map(|it| SharedString::from(it.name().to_owned()))
            .unwrap_or_default()
    }

    /// The style of `id` on the form, read again first: one just created
    /// in the global library from a project's entry.
    pub fn show(&mut self, id: LearnedStyleId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.come_to(id, window, cx);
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
        self.quiet(cx);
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

    /// Opens the style on screen again, as from the list.
    #[cfg(test)]
    pub(crate) fn open_again_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.editing.take().expect("a style is open");
        self.edit(id, window, cx);
    }

    /// How many texts of the open style wait.
    #[cfg(test)]
    pub(crate) fn waiting_for_tests(&self) -> usize {
        self.pending.len()
    }

    /// Whether the keyboard is on the text answered last.
    #[cfg(test)]
    pub(crate) fn stays_for_tests(&self, window: &Window, cx: &App) -> bool {
        self.answered_focus.contains_focused(window, cx)
    }

    #[cfg(test)]
    pub(crate) fn show_learned_for_tests(&mut self, learned: bool, cx: &mut Context<Self>) {
        self.switch_part(if learned { Part::Learned } else { Part::Visual }, cx);
    }

    fn switch_part(&mut self, part: Part, cx: &mut Context<Self>) {
        self.part = part;
        cx.notify();
    }

    fn muted(text: impl IntoElement, cx: &App) -> AnyElement {
        div()
            .text_body()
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
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// A style of the catalog: its name, then the words Bardo adds to
    /// every image drawn in it.
    fn catalog_form(&self, cx: &App) -> Shown {
        let bardo = self.bardo.read(cx);
        let style = self.browsing;
        let heading = FormHeading::new(tr(
            bardo,
            Text::VisualStyleName(StyleChoice::Catalog(style)),
        ))
        .note(tr(bardo, Text::StylesCatalogHint));
        let words = FormGroup::new(tr(bardo, Text::StylesCatalogWords))
            .body(
                kit::well(cx)
                    .p_3()
                    .text_body()
                    .child(SharedString::from(style.prompt())),
            )
            .when(style.is_photographic(), |group| {
                group.body(Self::muted(tr(bardo, Text::StylesCatalogPhotographic), cx))
            });
        Shown {
            form: Form {
                heading: Some(heading),
                notices: Vec::new(),
                groups: vec![words],
            },
            body: Vec::new(),
            pinned: None,
        }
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
                let named = SharedString::from(style.name().to_owned());
                let mut tile = Tile::new(
                    ("learned-style", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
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
            let empty = if self.no_project {
                empties::no_project(bardo, Destination::Styles, Text::LibraryNoProject)
            } else {
                EmptyState::new(
                    icons::destination(Destination::Styles),
                    tr(bardo, Text::StylesEmpty),
                )
                .why(tr(bardo, Text::StylesEmptyWhy))
            };
            kit::empty_state(empty, cx).into_any_element()
        };
        collection.empty = Some(empty);
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// What is wrong with a field's text, for under the field.
    fn error_text(&self, field: StyleField, cx: &App) -> Option<SharedString> {
        let error = self
            .field_errors
            .iter()
            .find(|error| error.field == field)?;
        Some(SharedString::from(
            self.bardo.read(cx).style_problem_text(&error.problem),
        ))
    }

    /// *Allow "…" in this section*, where a section holds a name of the
    /// style's list; `place` tells the field's own from its pending
    /// text's.
    fn allow_button(
        &self,
        field: StyleField,
        problem: &StyleProblem,
        place: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (StyleField::Section(section), StyleProblem::HoldsListedName(name)) = (field, problem)
        else {
            return None;
        };
        self.editing?;
        let label = self
            .bardo
            .read(cx)
            .text_with(Text::StyleNameAllow, &[("name", name)]);
        let name = name.clone();
        Some(
            kit::long_button(
                SharedString::from(format!("style-allow-{place}-{}", section.code())),
                label,
                kit::Rank::Secondary,
            )
            .when(
                place == "pending" && self.awaited_text(cx) == Some(field),
                |allow| allow.taking_focus(&self.accept_focus),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_name_allowed(section, &name, true, window, cx)
            }))
            .into_any_element(),
        )
    }

    /// What is wrong with a field's pending text, with *Allow* where a
    /// listed name is held in a section.
    fn problem_line(
        &self,
        field: StyleField,
        problem: &StyleProblem,
        place: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let allow = self.allow_button(field, problem, place, cx);
        let text = self.bardo.read(cx).style_problem_text(problem);
        v_flex()
            .gap_1()
            .items_start()
            .child(kit::field_error(SharedString::from(text), cx))
            .children(allow)
            .into_any_element()
    }

    /// What the field's pending text, as edited, changes in its saved
    /// text (#388); `None` while no text waits for the field.
    fn pending_change(&self, field: StyleField, cx: &App) -> Option<PendingChange> {
        let ix = pending_ix(field)?;
        self.pending
            .iter()
            .find(|review| review.pending.field == field)?;
        let saved = self.filled.as_ref()?.field(field);
        let pending = self.pending_areas[ix].read(cx).value();
        Some(PendingChange::between(saved, &pending))
    }

    /// Whether the field's pending text stands in the field's place: it
    /// shows the saved text with what changes in it, so the saved text is
    /// not said a second time (#880). A field with something of its own to
    /// say, unsaved changes or an error, keeps its place.
    fn pending_stands_in(&self, field: StyleField, cx: &App) -> bool {
        matches!(
            self.pending_change(field, cx),
            Some(PendingChange::Changed(_))
        ) && !self.field_dirty(field, cx)
            && !self.field_errors.iter().any(|error| error.field == field)
    }

    /// The field's pending text: written by Bardo, to accept or discard.
    /// Over a field with text it is one text with what changes marked in
    /// it, and *Edit* opens it to type in; accepting is held while the
    /// field has unsaved changes or the text holds a name.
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
        let leads = self.leading_text(cx) == Some(field);
        let awaited = self.awaited_text(cx) == Some(field);
        let change = self.pending_change(field, cx)?;
        // A text with a name to take out is open to edit.
        let open = self.pending_open[ix] || self.pending_problems[ix].is_some();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let caption = |text: Text| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, text))
        };
        let (note, text, toggle) = match &change {
            PendingChange::Changed(sentences) if !open => (
                Some(Text::PendingChangeMarks),
                div()
                    .text_body()
                    .child(marked_text(sentences, cx))
                    .into_any_element(),
                Some(Text::PendingTextEdit),
            ),
            _ => (
                (change == PendingChange::New).then_some(Text::PendingChangeNew),
                kit::text_area(&self.pending_areas[ix]).into_any_element(),
                (matches!(change, PendingChange::Changed(_))
                    && self.pending_problems[ix].is_none())
                .then_some(Text::PendingTextShowChanges),
            ),
        };
        Some(
            kit::well(cx)
                .p_3()
                .gap_2()
                .border_1()
                .border_color(theme.info)
                .when(awaited, |card| {
                    card.relative()
                        .debug_selector(|| "pending-awaited".to_owned())
                        .child(kit::reveal_from(&self.show_waiting))
                })
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .font_semibold()
                                .child(tr(bardo, Text::PendingTextTitle)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_caption()
                                .text_color(theme.muted_foreground)
                                .child(SharedString::from(bardo.text_with(
                                    Text::PendingTextWrittenAt,
                                    &[(
                                        "date",
                                        &bardo.analysis_time_text(review.pending.written_at),
                                    )],
                                ))),
                        ),
                )
                .children(note.map(caption))
                .child(text)
                .children(problem)
                .children(unsaved.then(|| caption(Text::PendingTextUnsaved)))
                .child(
                    kit::buttons()
                        .when(awaited, |row| {
                            row.relative()
                                .debug_selector(|| "pending-leads".to_owned())
                                .child(kit::reveal_settled(&self.show_waiting, &self.form_scroll))
                        })
                        .child(
                            kit::button(
                                SharedString::from(format!("pending-accept-{code}")),
                                tr(bardo, Text::PendingTextAccept),
                                kit::lead_if(leads, kit::Lead::Decision),
                            )
                            .when(leads, |accept| accept.taking_focus(&self.accept_focus))
                            .disabled(blocked)
                            .on_click(cx.listener(
                                move |this, event: &ClickEvent, window, cx| {
                                    // The next text may stand where this one
                                    // did: the second click of a double one
                                    // is not for it.
                                    if event.click_count() < 2 {
                                        this.accept_pending(field, window, cx)
                                    }
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                SharedString::from(format!("pending-discard-{code}")),
                                tr(bardo, Text::PendingTextDiscard),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                move |this, event: &ClickEvent, window, cx| {
                                    if event.click_count() < 2 {
                                        this.discard_pending(field, window, cx)
                                    }
                                },
                            )),
                        )
                        .children(toggle.map(|label| {
                            kit::button(
                                SharedString::from(format!("pending-edit-{code}")),
                                tr(bardo, label),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.toggle_pending(ix, window, cx)
                                },
                            ))
                        })),
                )
                .into_any_element(),
        )
    }

    /// Opens a pending text to edit, or shows what it changes again.
    fn toggle_pending(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_open[ix] = !self.pending_open[ix];
        if self.pending_open[ix] {
            self.pending_areas[ix].update(cx, |area, cx| area.focus(window, cx));
        }
        cx.notify();
    }

    /// The names the style's analyses met, with where each is allowed.
    fn names_group(&self, cx: &mut Context<Self>) -> Option<FormGroup> {
        let style = self.edited_style()?;
        if style.names.is_empty() {
            return None;
        }
        let names = style.names.clone();
        let bardo = self.bardo.read(cx);
        // A linked copy only reads what its original allows.
        let linked = self.sharing.read(cx).is_linked();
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
                        .child(div().min_w_0().text_body().child(SharedString::from(
                            bardo.text_with(
                                Text::StyleNameAllowedIn,
                                &[("name", &name), ("section", &section_name)],
                            ),
                        )))
                        .children((!linked).then(|| {
                            kit::button(
                                SharedString::from(format!(
                                    "style-refuse-{}-{}",
                                    section.code(),
                                    allowed.len()
                                )),
                                tr(bardo, Text::StyleNameRefuse),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.set_name_allowed(section, &name, false, window, cx)
                                },
                            ))
                        }))
                        .into_any_element(),
                );
            }
        }
        Some(
            FormGroup::new(tr(bardo, Text::StyleNamesTitle))
                .body(
                    div()
                        .text_body()
                        .child(SharedString::from(names.names().join(", "))),
                )
                .bodies(allowed),
        )
    }

    /// The settings the writing suggested, each a field with the line of
    /// the analyses it comes from under it. Applied only from a channel's
    /// *Default style* or a video's *Style for this video* (#390).
    fn suggested_group(&self, cx: &App) -> Option<FormGroup> {
        let suggested = &self.edited_style()?.suggested;
        if suggested.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let fields = suggested.suggests().filter_map(|setting| {
            let value = suggested_value(suggested, setting)?;
            let reason = suggested
                .reason(setting)
                .map(|reason| FieldHint::always(SharedString::from(reason.to_owned())));
            Some(
                FormField::new(
                    tr(bardo, setting_label(setting)),
                    h_flex()
                        .gap_2()
                        .items_center()
                        .children(crate::style_in_use::value_swatch(value, cx))
                        .child(
                            div()
                                .text_body()
                                .child(SharedString::from(value.label(bardo))),
                        ),
                )
                .hint(reason),
            )
        });
        Some(FormGroup::new(tr(bardo, Text::StyleSuggestedTitle)).fields(fields))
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

    /// Where the edited style is used, as a group of its Use and sharing
    /// tab.
    fn uses_group(&self, cx: &App) -> Option<FormGroup> {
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
        Some(FormGroup::new(tr(bardo, Text::LearnedStyleUses)).bodies(lines))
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
        kit::asking(
            "render-line-asks",
            kit::card(cx)
                .p_4()
                .gap_2()
                .border_color(cx.theme().warning)
                .child(
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(tr(bardo, Text::LearnedLookChangeTitle)),
                )
                .child(div().text_body().child(SharedString::from(bardo.text_with(
                    Text::LearnedLookChangeBody,
                    &[
                        ("videos", &used.videos.to_string()),
                        ("pictures", &used.pictures.to_string()),
                    ],
                ))))
                .child(
                    kit::buttons()
                        .pt_1()
                        .child(
                            kit::button(
                                "confirm-render-line",
                                tr(bardo, Text::LearnedLookChangeConfirm),
                                kit::Rank::Secondary,
                            )
                            .warning()
                            .answers()
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| match change {
                                    LineChange::Save => {
                                        this.save_seen(true, window, cx);
                                        leaving::saved(this, window, cx);
                                    }
                                    LineChange::Accept(field) => {
                                        this.accept_pending_seen(field, true, window, cx)
                                    }
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "cancel-render-line",
                                tr(bardo, Text::LibraryCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.confirm_line = None;
                                    cx.notify();
                                },
                            )),
                        ),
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
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(SharedString::from(
                        bardo.text_with(Text::LearnedStyleDeleteTitle, &[("name", &name)]),
                    )),
            )
            .child(Self::muted(tr(bardo, Text::LearnedStyleDeleteHint), cx))
            .when(global_here, |card| {
                card.child(
                    div()
                        .text_body()
                        .child(tr(bardo, Text::LearnedStyleDeleteGlobal)),
                )
            })
            // What is drawn in its learned look stays (#387).
            .when(!self.look_use.is_empty(), |card| {
                card.child(div().text_body().child(SharedString::from(bardo.text_with(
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
                        .child(div().text_body().child(tr(bardo, heading)))
                        .children(lines.into_iter().map(|used| {
                            div().text_body().child(SharedString::from(format!(
                                "• {}",
                                Self::use_line(bardo, used)
                            )))
                        }))
                })
            }))
            .child(
                kit::buttons()
                    .pt_1()
                    .child(
                        kit::button(
                            "confirm-delete-style",
                            tr(bardo, Text::LearnedStyleConfirmDelete),
                            kit::Rank::Danger,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.delete(window, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "cancel-delete-style",
                            tr(bardo, Text::LibraryCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.confirm_delete = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Whether *Bring into the project* is offered: a global style on the
    /// open project's list.
    fn can_bring(&self, cx: &App) -> bool {
        self.scope == LibraryScope::Project
            && self.edited_style().is_some_and(LearnedStyle::is_global)
            && library::open_project(self.bardo.read(cx)).is_some()
    }

    /// *Bring into the project* for the edited global style, once its
    /// menu entry opened it: the name the copy takes.
    fn render_bring(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.bring.as_ref()?;
        if !self.can_bring(cx) {
            return None;
        }
        let (_, project) = library::open_project(self.bardo.read(cx))?;
        Some(library::render_bring(
            "style-bring",
            &self.bardo,
            (form, &project),
            |this: &mut Self, window, cx| this.bring_in(window, cx),
            |this: &mut Self, _, cx| {
                this.bring = None;
                cx.notify();
            },
            cx,
        ))
    }

    /// *Delete* asks first: the card lists where the style is used.
    fn ask_delete(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.read_uses(cx);
        self.read_look_use(cx);
        self.confirm_delete = Some(self.uses.clone());
        self.quiet(cx);
        cx.notify();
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
        let wanted = current.y + scroll.bounds().top() - at.top() + kit::scaled_px(SPOT_MARGIN);
        scroll.set_offset(point(current.x, wanted.clamp(-max.y, px(0.))));
        cx.notify();
    }

    /// `element` as the place *go to* scrolls to for `field`: an invisible
    /// child records where it was drawn.
    fn spot(&self, field: StyleField, element: impl IntoElement) -> Div {
        let spots = Rc::clone(&self.pending_spots);
        let ix = pending_ix(field);
        let spot = div().relative().when(self.answered == Some(field), |spot| {
            spot.track_focus(&self.answered_focus)
        });
        spot.child(element).child(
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
    fn notice_line(&self, cx: &App) -> Option<(BarSaid, AnyElement)> {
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
                Notice::Error(text) => return library::bar_refused(*text, bardo, cx),
            };
            library::bar_said(tone, text, cx)
        })
    }

    /// The name's field: what explains it shows while it holds the
    /// focus.
    fn name_field(&self, window: &Window, cx: &App) -> FormField {
        let focused = kit::holds_focus(&self.name, window, cx);
        let linked = self.sharing.read(cx).is_linked();
        let bardo = self.bardo.read(cx);
        FormField::new(
            tr(bardo, Text::LearnedStyleName),
            kit::input(&self.name).read_only(linked),
        )
        .error(self.error_text(StyleField::Name, cx))
        .hint(guide::hint(
            bardo,
            tr(bardo, Text::LearnedStyleNameHint),
            guide::refs::STYLES_SECTIONS,
            focused,
        ))
    }

    /// The field's own box and what belongs under its error or hint:
    /// *Allow* where a listed name is held in a section, then the field's
    /// pending text, which may stand in the box's place.
    fn field_parts(
        &self,
        field: StyleField,
        area: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> (Div, Vec<AnyElement>) {
        if self.pending_stands_in(field, cx)
            && let Some(card) = self.pending_card(field, cx)
        {
            return (self.spot(field, card), Vec::new());
        }
        let linked = self.sharing.read(cx).is_linked();
        let own = self.spot(field, kit::text_area(area).read_only(linked));
        let allow = self
            .field_errors
            .iter()
            .find(|error| error.field == field)
            .and_then(|error| self.allow_button(field, &error.problem, "field", cx))
            .map(|allow| h_flex().child(allow).into_any_element());
        let after = allow
            .into_iter()
            .chain(self.pending_card(field, cx))
            .collect();
        (own, after)
    }

    /// A style's text as groups: what it is (the name and the render
    /// line), then the six sections, each field with its pending text
    /// under it. `accept_change`: the card an accepted render line waits
    /// on, shown where it was asked.
    fn text_groups(
        &self,
        accept_change: Option<AnyElement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<FormGroup> {
        let name = self.name_field(window, cx);
        let (line_box, line_after) =
            self.field_parts(StyleField::RenderLine, &self.render_line, cx);
        let section_parts: Vec<(Div, Vec<AnyElement>)> = StyleSection::ALL
            .into_iter()
            .zip(&self.sections)
            .map(|(section, area)| self.field_parts(StyleField::Section(section), area, cx))
            .collect();
        let on_line = kit::holds_focus(&self.render_line, window, cx);
        let bardo = self.bardo.read(cx);
        let line = FormField::new(tr(bardo, Text::LearnedStyleRenderLine), line_box)
            .error(self.error_text(StyleField::RenderLine, cx))
            .hint(guide::hint(
                bardo,
                tr(bardo, Text::LearnedStyleRenderLineHint),
                guide::refs::STYLES_RENDER_LINE,
                on_line,
            ))
            .after(line_after)
            .after(accept_change)
            .wide()
            .anchor(TourAnchor::Control(Control::StyleRenderLine));
        let sections =
            StyleSection::ALL
                .into_iter()
                .zip(section_parts)
                .map(|(section, (own, after))| {
                    let field = StyleField::Section(section);
                    // Pending text has its changes to read: its section takes
                    // the row.
                    let wide = !after.is_empty() || self.pending_stands_in(field, cx);
                    let section = FormField::new(tr(bardo, Text::StyleSectionName(section)), own)
                        .error(self.error_text(field, cx))
                        // What to write there: always in sight.
                        .hint(FieldHint::always(tr(
                            bardo,
                            Text::StyleSectionHint(section),
                        )))
                        .after(after);
                    if wide { section.wide() } else { section }
                });
        vec![
            FormGroup::unnamed().field(name).field(line),
            FormGroup::new(tr(bardo, Text::LearnedStyleSectionsTitle))
                .fields(sections)
                .anchor(TourAnchor::Control(Control::StyleSections)),
        ]
    }

    /// What the main button does now, or why it cannot. With no project
    /// open a new style has nowhere to be saved but the global library, so
    /// the button creates it there and the top of the form says so (#464);
    /// a linked copy changes only in its original.
    fn main_save(&self, cx: &App) -> MainSave {
        let linked = self.sharing.read(cx).is_linked();
        let block = SaveBlock::of(self.no_project, self.editing.is_some(), linked, false);
        MainSave::of(block, true)
    }

    /// What *Save* can do now.
    fn bar(&self, cx: &App) -> SaveBar {
        let named = !self.name.read(cx).value().trim().is_empty();
        let missing = (!named).then_some(Text::LearnedStyleNameRequired);
        let asks = matches!(self.confirm_line, Some((LineChange::Save, _)));
        SaveBar::of(self.main_save(cx), missing, self.dirty(cx)).asking(asks || self.leaving.asks())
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
        let main = self.main_save(cx);
        let bar = self.bar(cx);
        let said = self.notice_line(cx);
        let bardo = self.bardo.read(cx);
        let action = if new {
            Text::LearnedStyleCreate
        } else {
            Text::LearnedStyleSave
        };
        let save = kit::Save {
            id: "save-style",
            label: tr(bardo, main.label(action)),
            bar,
            note: tr(bardo, bar.note(new)),
            in_page: false,
        };
        kit::anchor(
            TourAnchor::Control(Control::StyleActions),
            kit::record_bar(
                line_change.into_iter().collect(),
                save,
                said,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    if main == MainSave::CreateGlobal {
                        this.create_global(window, cx);
                    } else {
                        this.save(window, cx);
                    }
                }),
                cx,
            ),
        )
        .into_any_element()
    }

    /// The line over a style's text that counts the texts waiting, with
    /// a way to each.
    fn render_waiting(&self, waiting: &[StyleField], cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = self.bardo.read(cx).style_waiting_line(waiting.len())?;
        let chips: Vec<AnyElement> = waiting
            .iter()
            .enumerate()
            .map(|(ix, field)| {
                let field = *field;
                let name = self.bardo.read(cx).style_field_name(field);
                kit::button(
                    ("pending-go", ix),
                    SharedString::from(name),
                    kit::Rank::Secondary,
                )
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to_pending(field, cx)),
                )
                .into_any_element()
            })
            .collect();
        Some(
            kit::waiting_line(line, cx)
                .children(chips)
                .into_any_element(),
        )
    }

    /// The style's own actions, behind the *more* button beside its
    /// name: what brings a style in, *Bring into the project* for a
    /// global one, *Delete*, then what its sharing offers.
    fn more(&self, cx: &mut Context<Self>) -> More {
        let screen = cx.entity().downgrade();
        let run = |action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let screen = screen.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = screen.update(cx, |this, cx| action(this, window, cx));
            }
        };
        let bardo = self.bardo.read(cx);
        let mut items = ImportPanel::menu(&self.import, cx);
        let actions = StyleItemAction::of(
            self.editing.is_some(),
            self.can_bring(cx),
            self.bring.is_some(),
            self.confirm_delete.is_some(),
        );
        for (ix, (action, held)) in actions.into_iter().enumerate() {
            let item = match action {
                StyleItemAction::Bring => MoreItem::new(
                    tr(bardo, action.label()),
                    IconName::Plus,
                    run(Self::start_bring),
                ),
                // Asks first: the card lists where the style is used.
                StyleItemAction::Delete => {
                    MoreItem::new(tr(bardo, action.label()), None, run(Self::ask_delete))
                }
            }
            .disabled(held.map(|why| tr(bardo, why)));
            items.push(if ix == 0 && !items.is_empty() {
                item.separated()
            } else {
                item
            });
        }
        let mut shared = SharingPanel::menu(&self.sharing, cx).into_iter();
        if let Some(first) = shared.next() {
            items.push(if items.is_empty() {
                first
            } else {
                first.separated()
            });
            items.extend(shared);
        }
        More {
            back: None,
            id: "style-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items,
        }
    }

    /// The heading of the item on screen, with the *more* menu.
    fn heading(&self, title: SharedString, cx: &mut Context<Self>) -> FormHeading {
        let more = self.more(cx);
        FormHeading::new(title).more(Some(more), Some(TourAnchor::Control(Control::StyleMenu)))
    }

    /// About the whole item, under its heading: the list an import
    /// opened, a form its sharing opened (or what its sharing said, on a
    /// tab that does not show the panel), *Bring into the project* once
    /// open, and the question *Delete* asks.
    fn item_notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notices: Vec<AnyElement> = Vec::new();
        if self.import.read(cx).has_content() {
            notices.push(self.import.clone().into_any_element());
        }
        let sharing = self.sharing.read(cx);
        let elsewhere = self.editing.is_none() || self.tab != StyleTab::Sharing;
        if sharing.form_open() {
            notices.push(self.sharing.clone().into_any_element());
        } else if elsewhere {
            notices.extend(sharing.said(cx));
        }
        notices.extend(self.render_bring(cx));
        if let Some(uses) = self.confirm_delete.clone() {
            notices.push(self.render_delete(&uses, cx));
        }
        notices
    }

    /// The Use and sharing tab: where the style is used, and its sharing
    /// panel while none of its forms is open (an open one shows under
    /// the style's name).
    fn sharing_tab(&self, cx: &mut Context<Self>) -> (Vec<FormGroup>, Vec<AnyElement>) {
        let groups = self.uses_group(cx).into_iter().collect();
        let sharing = self.sharing.read(cx);
        let mut body = Vec::new();
        if sharing.has_card() && !sharing.form_open() {
            body.push(
                kit::anchor_in(
                    TourAnchor::Control(Control::LibrarySharing),
                    self.sharing.clone(),
                    Some(&self.form_scroll),
                )
                .into_any_element(),
            );
        }
        (groups, body)
    }

    /// A learned style under its tabs.
    fn style_form(&self, window: &Window, cx: &mut Context<Self>) -> Shown {
        let Some(style) = self.edited_style() else {
            return Shown::default();
        };
        let name = SharedString::from(style.name().to_owned());
        let global_here = self.scope == LibraryScope::Project && style.is_global();
        let tab = self.tab;
        let waiting = waiting_fields(&self.pending);
        let mut heading = self.heading(name, cx);
        let mut notices = self.item_notices(cx);
        let (groups, body, pinned) = match tab {
            StyleTab::Text => {
                let accept_change = match self.confirm_line {
                    Some((change @ LineChange::Accept(_), used)) => {
                        Some(self.render_line_change(change, used, cx))
                    }
                    _ => None,
                };
                let mut groups = self.text_groups(accept_change, window, cx);
                groups.extend(self.names_group(cx));
                groups.extend(self.suggested_group(cx));
                (groups, Vec::new(), Some(self.save_bar(cx)))
            }
            StyleTab::Reference => (
                Vec::new(),
                vec![self.reference.clone().into_any_element()],
                None,
            ),
            StyleTab::Sharing => {
                let (groups, body) = self.sharing_tab(cx);
                (groups, body, None)
            }
        };
        // The bar says what the last action did; without it, the top does.
        if pinned.is_none() {
            notices.extend(self.notice_line(cx).map(|(_, said)| said));
        }
        let this = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        // A global style is used by reference: said under its name.
        if global_here {
            heading = heading.note(tr(bardo, Text::LibraryGlobalNote));
        }
        let labels = StyleTab::ALL
            .iter()
            .map(|tab| SharedString::from(bardo.style_tab_label(*tab, waiting.len())))
            .collect();
        notices.push(
            kit::tab_row(
                kit::Tabs {
                    id: "style-tabs",
                    labels,
                    selected: StyleTab::ALL
                        .iter()
                        .position(|known| *known == tab)
                        .unwrap_or_default(),
                    on_pick: Rc::new(move |index, _, cx| {
                        if let Some(tab) = StyleTab::ALL.get(index) {
                            let _ = this.update(cx, |this, cx| this.show_tab(*tab, cx));
                        }
                    }),
                    more: layout::tabs_more(cx),
                },
                cx,
            )
            .into_any_element(),
        );
        if tab == StyleTab::Text {
            notices.extend(self.render_waiting(&waiting, cx));
        }
        Shown {
            form: Form {
                heading: Some(heading),
                notices,
                groups,
            },
            body,
            pinned,
        }
    }

    /// *New learned style*: the two ways in, each a group, or the fields
    /// once the user chose to write, with the bar that creates it.
    fn new_form(&self, window: &Window, cx: &mut Context<Self>) -> Shown {
        let can_learn = self.new_owner().is_some();
        let linked = self.sharing.read(cx).is_linked();
        let main = MainSave::of(SaveBlock::of(self.no_project, false, linked, false), true);
        let title = tr(self.bardo.read(cx), Text::LearnedStyleNewTitle);
        let heading = self.heading(title, cx);
        let mut notices: Vec<AnyElement> = library::main_save_notice(self.bardo.read(cx), main, cx)
            .into_iter()
            .collect();
        notices.extend(self.item_notices(cx));
        match self.new_step() {
            NewStyleStep::Ways => {
                let name = self.name_field(window, cx);
                let kept = self.wrote_by_hand(cx);
                notices.extend(self.notice_line(cx).map(|(_, said)| said));
                let bardo = self.bardo.read(cx);
                let learn = FormGroup::new(tr(bardo, Text::NewStyleLearnTitle))
                    .note(FieldHint::always(tr(bardo, Text::ReferenceVideoNewHint)))
                    .field(name)
                    .when(kept, |group| {
                        group.body(kit::field_note(tr(bardo, Text::NewStyleTypedKept), cx))
                    })
                    .body(self.reference.clone());
                let by_hand = FormGroup::new(tr(bardo, Text::NewStyleByHandTitle))
                    .note(FieldHint::always(tr(bardo, Text::NewStyleByHandHint)))
                    .body(
                        h_flex().child(
                            kit::button(
                                "style-by-hand",
                                tr(bardo, Text::NewStyleByHandStart),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.by_hand = true;
                                    this.to_top();
                                    cx.notify();
                                },
                            )),
                        ),
                    );
                Shown {
                    form: Form {
                        heading: Some(heading),
                        notices,
                        groups: vec![learn, by_hand],
                    },
                    body: Vec::new(),
                    pinned: None,
                }
            }
            NewStyleStep::Fields => {
                let groups = self.text_groups(None, window, cx);
                let bar = self.save_bar(cx);
                let picked = self.reference.read(cx).picked();
                let bardo = self.bardo.read(cx);
                if can_learn {
                    notices.push(
                        h_flex()
                            .child(kit::line_start(
                                kit::button_with_icon(
                                    "style-ways",
                                    IconName::ChevronLeft,
                                    tr(bardo, Text::NewStyleBackToWays),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.by_hand = false;
                                        this.field_errors.clear();
                                        // What it said was about the
                                        // fields this leaves.
                                        if matches!(this.notice, Some(Notice::Error(_))) {
                                            this.notice = None;
                                        }
                                        this.to_top();
                                        cx.notify();
                                    },
                                )),
                            ))
                            .into_any_element(),
                    );
                }
                // Videos picked on the other way in are not part of a
                // style created here: say so before they are dropped.
                if can_learn && picked > 0 {
                    notices.push(
                        kit::notice(
                            Tone::Warning,
                            SharedString::from(bardo.text_with(
                                Text::NewStyleVideosWait,
                                &[("count", &picked.to_string())],
                            )),
                            cx,
                        )
                        .into_any_element(),
                    );
                }
                let body = (!can_learn)
                    .then(|| Self::muted(tr(bardo, Text::ReferenceVideoCreateFirst), cx))
                    .into_iter()
                    .collect();
                Shown {
                    form: Form {
                        heading: Some(heading),
                        notices,
                        groups,
                    },
                    body,
                    pinned: Some(bar),
                }
            }
        }
    }

    /// What the screen shows, as far as its help cares.
    fn view(&self) -> StylesView {
        match (self.part, self.editing) {
            (Part::Visual, _) => StylesView::Catalog,
            (Part::Learned, Some(_)) => StylesView::Style(self.tab),
            (Part::Learned, None) => StylesView::New(self.new_step()),
        }
    }

    /// What the edited style shows that the help explains.
    fn explained(&self, cx: &App) -> StyleShown {
        let Some(style) = self.edited_style() else {
            return StyleShown::default();
        };
        let shown = StyleShown {
            waiting: !self.pending.is_empty(),
            names: !style.names.is_empty(),
            suggested: !style.suggested.is_empty(),
            ..StyleShown::default()
        };
        self.reference.read(cx).explained(shown)
    }
}

/// What the inspector shows of the item: its form, what follows the
/// form's groups, and the bar pinned under it.
#[derive(Default)]
struct Shown {
    form: Form,
    body: Vec<AnyElement>,
    pinned: Option<AnyElement>,
}

/// The guide section that says more about a sentence of the help.
fn help_section(sentence: StyleHelp) -> GuideRef {
    match sentence {
        StyleHelp::Parts => guide::refs::STYLES_PARTS,
        StyleHelp::CatalogWords => guide::refs::STYLES_CATALOG,
        StyleHelp::Form => guide::refs::STYLES_SECTIONS,
        StyleHelp::NamesCheck | StyleHelp::NamesKept => guide::refs::STYLES_NAMES,
        StyleHelp::Pending => guide::refs::STYLES_PENDING,
        StyleHelp::Suggested => guide::refs::STYLES_SUGGESTED,
        StyleHelp::ReferenceVideos => guide::refs::STYLES_REFERENCE,
        StyleHelp::Measures | StyleHelp::Estimates => guide::refs::STYLES_REFERENCE_ANALYSIS,
        StyleHelp::Board | StyleHelp::MomentsBoard => guide::refs::STYLES_BOARDS,
    }
}

impl RecordForm for StylesScreen {
    type Record = LearnedStyleId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<LearnedStyleId> {
        self.editing
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.dirty(cx) || self.pending_edited(cx)
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        if self.pending_edited(cx) {
            return Some(Text::LeavingElsewhere);
        }
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = StyleTab::Text;
        if self.main_save(cx) == MainSave::CreateGlobal {
            self.create_global(window, cx);
        } else {
            self.save(window, cx);
        }
    }

    fn open_record(&mut self, record: LearnedStyleId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
    }

    fn show_words(&mut self, cx: &mut Context<Self>) {
        self.part = Part::Learned;
        self.tab = StyleTab::Text;
        if let Some(ix) = self.first_pending_edited(cx) {
            self.pending_open[ix] = true;
        }
        cx.notify();
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        if let Some(ix) = self.first_pending_edited(cx) {
            return Some(kit::LeadTo::field(&self.pending_areas[ix], cx));
        }
        self.refused(cx)
    }

    fn refused(&self, cx: &App) -> Option<kit::LeadTo> {
        let wrong = |field| self.field_errors.iter().any(|error| error.field == field);
        if self.name.read(cx).value().trim().is_empty() || wrong(StyleField::Name) {
            return Some(kit::LeadTo::field(&self.name, cx));
        }
        if wrong(StyleField::RenderLine) {
            return Some(kit::LeadTo::field(&self.render_line, cx));
        }
        (StyleSection::ALL.into_iter().zip(&self.sections))
            .find(|(section, _)| wrong(StyleField::Section(*section)))
            .map(|(_, area)| kit::LeadTo::field(area, cx))
    }
}

impl Render for StylesScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The tour's steps past the first are about the learned styles, and
        // so is a pointer to one of their controls.
        let toured = self.bardo.read(cx).lit_anchor().is_some_and(|anchor| {
            let learned =
                matches!(anchor, TourAnchor::Control(control) if learned_part_holds(control));
            learned
                || (anchor != TourAnchor::Control(Control::StylesParts)
                    && Tour::get(TourId::Styles)
                        .steps
                        .iter()
                        .any(|step| step.anchor == Some(anchor)))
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
        let (collection, shown) = match part {
            Part::Visual => (self.catalog_collection(cx), self.catalog_form(cx)),
            Part::Learned => {
                let collection = self.learned_collection(cx);
                let shown = match self.editing {
                    Some(_) => self.style_form(window, cx),
                    None => self.new_form(window, cx),
                };
                (collection, shown)
            }
        };
        let help = StyleHelp::of(self.view(), self.explained(cx));
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Styles, cx);
        // What the marks beside the titles on screen said (#554).
        for sentence in help {
            header
                .help
                .explain(tr(bardo, sentence.text()), Some(help_section(sentence)));
        }
        header.controls.push(
            kit::anchor(
                TourAnchor::Control(Control::StylesParts),
                kit::segmented(
                    "styles-part",
                    Part::ALL.map(|part| tr(bardo, part.label())),
                    Part::ALL.iter().position(|p| *p == part),
                    cx.listener(|this, index: &usize, _, cx| {
                        if let Some(part) = Part::ALL.get(*index) {
                            this.switch_part(*part, cx);
                        }
                    }),
                    cx,
                ),
            )
            .into_any_element(),
        );
        if part == Part::Learned {
            header.actions.push(Action::on(
                "new-learned-style",
                tr(bardo, Text::NewLearnedStyle),
                // Not over a new one's form, where the user is, nor over
                // edits it would throw away, nor while a text of the open one
                // waits: what waits is answered first.
                kit::lead_if(
                    self.editing.is_some() && self.pending.is_empty() && !self.dirty(cx),
                    kit::Lead::Create,
                ),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    leaving::ask(this, None, Self::start_new, window, cx)
                }),
            ));
        }
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        let Shown { form, body, pinned } = shown;
        let mut inspector = Inspector::of_form(form, body, pinned);
        inspector.scroll = Some(self.form_scroll.clone());
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod form_tests;
