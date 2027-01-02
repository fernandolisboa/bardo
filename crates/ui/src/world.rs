//! World screen (#337, #338): the characters, places and objects that come
//! back across videos, one tab each, as a collection, and the picked one's
//! name, appearance, notes, owner or belongings and reference pictures as
//! its inspector. The same screen shows the open project's world on World
//! and the global library's on its World tab. Drawing a picture is paid
//! and shows its estimate first; importing one (a place's or an object's)
//! asks the user to confirm they may use it; everything else is free.
//! Rules, storage and the drawing job live in `bardo_app`; this file maps
//! the form to a `WorldItemDraft` and results back to the screen.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    LibraryItem, LibraryKind, Look, PoseKey, ProjectId, ReferencePictureId, Sharing, StyleChoice,
    WorldItemDetails, WorldItemDraft, WorldItemFieldError, WorldItemId, WorldKind,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, MainSave, PictureView, SaveBar, SaveBlock,
    SpendEstimate, Text, TourAnchor, WorldError, WorldItemCard,
};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, ObjectFit, PathPromptOptions, ScrollHandle,
    SharedString, Subscription, Task, Window, div, img,
};

use crate::empties;
use crate::icons;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{self, Leaving, RecordForm};
use crate::library::Began;
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Form, FormField, FormGroup, FormHeading,
    Header, Inspector, ListRoom, More, MoreItem, ScreenParts, Tile,
};
use crate::pose_sheet::PoseSheetPanel;
use crate::sharing::{self, ImportPanel, SharingEvent, SharingPanel};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};
use crate::{guide, layout, library};

const NAME_ERRORS: &[WorldItemFieldError] = &[
    WorldItemFieldError::NameRequired,
    WorldItemFieldError::NameTooLong,
];
const APPEARANCE_ERRORS: &[WorldItemFieldError] = &[
    WorldItemFieldError::AppearanceRequired,
    WorldItemFieldError::AppearanceTooLong,
];
const NOTES_ERRORS: &[WorldItemFieldError] = &[WorldItemFieldError::NotesTooLong];

/// The width and the height a reference picture shows in, in the shape it is
/// drawn in: large enough to know a face (#971).
fn picture_frame(kind: WorldKind) -> (f32, f32) {
    match kind {
        WorldKind::Place => (284., 160.),
        WorldKind::Character | WorldKind::Object => (160., 240.),
    }
}

/// Which pictures show before *Show all*, from whether each is kept: as many
/// kept ones as a line holds, and every one that waits for review.
fn first_line(kept: impl IntoIterator<Item = bool>, line: usize) -> Vec<bool> {
    let mut left = line;
    kept.into_iter()
        .map(|kept| {
            if !kept {
                return true;
            }
            let shows = left > 0;
            left = left.saturating_sub(1);
            shows
        })
        .collect()
}

/// How often a drawing in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// Whose world the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldScope {
    /// The open project's, on World.
    Project,
    /// The global library's, on its World tab.
    Global,
}

/// What the form footer says after the last action.
enum Notice {
    Saved,
    Duplicated(String),
    Archived,
    Restored,
    Deleted(String),
    Error(SharedString),
    /// The same, with its way out when it has one.
    Refused(Text),
}

/// What the pictures section says after the last action.
#[derive(Clone)]
enum PictureNotice {
    Started,
    Imported,
    Kept,
    Discarded,
    Removed,
    Error(Text),
}

/// One look of the picker: the look and its name.
#[derive(Clone)]
struct LookChoice {
    value: Look,
    title: SharedString,
}

impl SearchableListItem for LookChoice {
    type Value = Look;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &Look {
        &self.value
    }
}

type LookSelect = Entity<SelectState<SearchableVec<LookChoice>>>;

/// One character an object may belong to, or nobody (`None`).
#[derive(Clone)]
struct OwnerChoice {
    value: Option<WorldItemId>,
    title: SharedString,
}

impl SearchableListItem for OwnerChoice {
    type Value = Option<WorldItemId>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &Option<WorldItemId> {
        &self.value
    }
}

type OwnerSelect = Entity<SelectState<SearchableVec<OwnerChoice>>>;

/// The texts that name a kind of world item on the screen.
struct KindTexts {
    tab: Text,
    new: Text,
    empty: Text,
    empty_why: Text,
    new_title: Text,
    form_hint: Text,
    name_placeholder: Text,
    appearance: Text,
    appearance_placeholder: Text,
    appearance_hint: Text,
    always_placeholder: Text,
    never_placeholder: Text,
    create: Text,
}

fn kind_texts(kind: WorldKind) -> KindTexts {
    match kind {
        WorldKind::Character => KindTexts {
            tab: Text::WorldTabCharacters,
            new: Text::WorldNew,
            empty: Text::WorldEmpty,
            empty_why: Text::WorldEmptyWhy,
            new_title: Text::CharacterNewTitle,
            form_hint: Text::CharacterFormHint,
            name_placeholder: Text::CharacterNamePlaceholder,
            appearance: Text::CharacterAppearance,
            appearance_placeholder: Text::CharacterAppearancePlaceholder,
            appearance_hint: Text::CharacterAppearanceHint,
            always_placeholder: Text::CharacterAlwaysPlaceholder,
            never_placeholder: Text::CharacterNeverPlaceholder,
            create: Text::CharacterCreate,
        },
        WorldKind::Place => KindTexts {
            tab: Text::WorldTabPlaces,
            new: Text::WorldNewPlace,
            empty: Text::WorldEmptyPlaces,
            empty_why: Text::WorldEmptyPlacesWhy,
            new_title: Text::PlaceNewTitle,
            form_hint: Text::PlaceFormHint,
            name_placeholder: Text::PlaceNamePlaceholder,
            appearance: Text::PlaceAppearance,
            appearance_placeholder: Text::PlaceAppearancePlaceholder,
            appearance_hint: Text::PlaceAppearanceHint,
            always_placeholder: Text::PlaceAlwaysPlaceholder,
            never_placeholder: Text::PlaceNeverPlaceholder,
            create: Text::PlaceCreate,
        },
        WorldKind::Object => KindTexts {
            tab: Text::WorldTabObjects,
            new: Text::WorldNewObject,
            empty: Text::WorldEmptyObjects,
            empty_why: Text::WorldEmptyObjectsWhy,
            new_title: Text::ObjectNewTitle,
            form_hint: Text::ObjectFormHint,
            name_placeholder: Text::ObjectNamePlaceholder,
            appearance: Text::CharacterAppearance,
            appearance_placeholder: Text::ObjectAppearancePlaceholder,
            appearance_hint: Text::ObjectAppearanceHint,
            always_placeholder: Text::ObjectAlwaysPlaceholder,
            never_placeholder: Text::ObjectNeverPlaceholder,
            create: Text::ObjectCreate,
        },
    }
}

pub struct WorldScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
    bardo: Entity<Bardo>,
    scope: WorldScope,
    /// The project whose world shows; `None` for the global library (and,
    /// on World, while no project is open).
    owner: Option<ProjectId>,
    /// World with no open project: nothing to show.
    no_project: bool,
    /// The tab: which kind of item the list shows and the form creates.
    kind: WorldKind,
    cards: Vec<WorldItemCard>,
    load_failed: bool,
    show_archived: bool,
    form_scroll: ScrollHandle,
    /// The character being edited; `None` while creating one.
    editing: Option<WorldItemId>,
    name: Entity<InputState>,
    appearance: Entity<TextareaState>,
    always: Entity<TextareaState>,
    never: Entity<TextareaState>,
    /// The saved fields the form was filled from; `None` for a new one.
    filled: Option<WorldItemDetails>,
    field_errors: Vec<WorldItemFieldError>,
    notice: Option<Notice>,
    confirm_delete: bool,
    /// A new appearance waits for the user to accept what it drops: the
    /// looks' names, the videos' count, and whether its pose sheets stay.
    confirm_drops: Option<(String, usize, bool)>,
    /// The looks a picture can be drawn in, as the picker lists them.
    looks: Vec<(Look, SharedString)>,
    look: LookSelect,
    estimate: Option<SpendEstimate>,
    /// A drawing past the budget, waiting for the user's answer.
    ask: Option<SpendEstimate>,
    picture_notice: Option<PictureNotice>,
    confirm_remove: Option<ReferencePictureId>,
    /// Every picture shows, past the first line of them, where they stand
    /// over the form.
    all_pictures: bool,
    /// The edited character's pose sheets, below its pictures.
    poses: Entity<PoseSheetPanel>,
    /// The characters an object may belong to, as the picker lists them.
    owners: Vec<(Option<WorldItemId>, SharedString)>,
    belongs: OwnerSelect,
    /// The names of the edited character's belongings.
    belongings: Vec<String>,
    /// The import card is open, with whether the user confirmed they may
    /// use the picture.
    importing: Option<bool>,
    /// The file dialog of an import is open.
    dialog: Option<Task<()>>,
    revision: u64,
    /// The edited item's sharing, below its actions.
    sharing: Entity<SharingPanel>,
    /// *Import from another project* and *Open item file…*.
    import: Entity<ImportPanel>,
    /// How the listed items take part in sharing, for their tags.
    shared: HashMap<LibraryItem, Sharing>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl WorldScreen {
    /// Two fields of the form.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<InputState>, Entity<TextareaState>) {
        (self.name.clone(), self.never.clone())
    }

    /// The open character as it opens: at the top, with no pose picked.
    #[cfg(test)]
    pub(crate) fn leave_poses_for_tests(&mut self, cx: &mut Context<Self>) {
        self.form_scroll.set_offset(Default::default());
        self.poses
            .update(cx, |poses, cx| poses.start_over_for_tests(cx));
    }

    #[cfg(test)]
    pub(crate) fn poses_for_tests(&self) -> Entity<PoseSheetPanel> {
        self.poses.clone()
    }

    #[cfg(test)]
    pub(crate) fn scroll_for_tests(&self) -> ScrollHandle {
        self.form_scroll.clone()
    }

    pub fn new(
        bardo: Entity<Bardo>,
        scope: WorldScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let appearance = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10));
        let always = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let never = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let look = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let belongs = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "world-sharing").in_menu());
        let import = cx.new(|_| {
            ImportPanel::new(
                bardo.clone(),
                "world-import",
                LibraryKind::World(WorldKind::Character),
            )
            .in_menu()
        });
        let form_scroll = ScrollHandle::new();
        let poses =
            cx.new(|cx| PoseSheetPanel::new(bardo.clone(), form_scroll.clone(), window, cx));
        // Linked copies made while a folder could not be reached catch up.
        bardo.read(cx).follow_world_pictures();
        let subscriptions = vec![
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
            cx.subscribe(&poses, |this, _, _: &Began, cx| this.quiet(cx)),
            cx.subscribe(&name, |this, _, event, cx| {
                this.edited(NAME_ERRORS, event, cx)
            }),
            cx.subscribe(&appearance, |this, _, event, cx| {
                this.edited(APPEARANCE_ERRORS, event, cx)
            }),
            cx.subscribe(&always, |this, _, event, cx| {
                this.edited(NOTES_ERRORS, event, cx)
            }),
            cx.subscribe(&never, |this, _, event, cx| {
                this.edited(NOTES_ERRORS, event, cx)
            }),
            cx.subscribe(
                &look,
                |this, _, _: &SelectEvent<SearchableVec<LookChoice>>, cx| {
                    this.ask = None;
                    cx.notify();
                },
            ),
            cx.subscribe(
                &belongs,
                |this, _, event: &SelectEvent<SearchableVec<OwnerChoice>>, cx| {
                    if let SelectEvent::Confirm(Some(owner)) = event {
                        this.set_belongs_to(*owner, cx);
                    }
                },
            ),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
        ];
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let revision = bardo.read(cx).jobs_revision();
        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            scope,
            owner: None,
            no_project: false,
            kind: WorldKind::Character,
            cards: Vec::new(),
            load_failed: false,
            show_archived: false,
            form_scroll,
            editing: None,
            name,
            appearance,
            always,
            never,
            filled: None,
            field_errors: Vec::new(),
            notice: None,
            confirm_delete: false,
            confirm_drops: None,
            looks: Vec::new(),
            look,
            estimate: None,
            ask: None,
            picture_notice: None,
            confirm_remove: None,
            all_pictures: false,
            poses,
            owners: Vec::new(),
            belongs,
            belongings: Vec::new(),
            importing: None,
            dialog: None,
            revision,
            sharing,
            import,
            shared: HashMap::new(),
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.resolve_owner(cx);
        screen.reload_list(cx);
        screen.relabel(window, cx);
        match screen.first_listed() {
            Some(first) => screen.edit(first, window, cx),
            None => screen.refresh_owners(window, cx),
        }
        screen
    }

    /// Re-reads the world: another project may be open, or a restored
    /// backup may have changed it.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = self.owner;
        self.resolve_owner(cx);
        self.reload_list(cx);
        self.relabel(window, cx);
        let stored = self.editing.and_then(|id| {
            self.cards
                .iter()
                .find(|card| card.character.id == id)
                .map(|card| card.character.details.clone())
        });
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
            (_, stored) => {
                if let Some(stored) = stored {
                    self.catch_up(stored, window, cx);
                }
                self.refresh_owners(window, cx)
            }
        }
        cx.notify();
    }

    /// Reads which project's world shows: only when the screen reloads,
    /// so a form is never saved into a project opened meanwhile.
    fn resolve_owner(&mut self, cx: &App) {
        self.owner = match self.scope {
            WorldScope::Global => None,
            WorldScope::Project => self
                .bardo
                .read(cx)
                .open_project()
                .ok()
                .flatten()
                .map(|p| p.id),
        };
        self.no_project = self.scope == WorldScope::Project && self.owner.is_none();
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
        self.picture_notice = None;
    }

    /// A sharing change: the list re-reads, and shows an arrived item.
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
            SharingEvent::Show(LibraryItem::World(id)) => {
                self.reload_list(cx);
                let name = self.named(id);
                let import = self.import.clone();
                sharing::open_brought(self, id, name, &import, window, cx);
            }
            SharingEvent::Show(_) => self.reload(window, cx),
        }
    }

    /// The name the list shows `id` under.
    fn named(&self, id: WorldItemId) -> SharedString {
        (self.card(id))
            .map(|it| SharedString::from(it.character.name().to_owned()))
            .unwrap_or_default()
    }

    /// The import offers the open tab's kind, into the shown owner.
    fn sync_sharing(&mut self, cx: &mut Context<Self>) {
        let (owner, kind) = (self.owner, LibraryKind::World(self.kind));
        let project_scope = self.scope == WorldScope::Project;
        self.import.update(cx, |import, cx| {
            import.set_owner(owner, project_scope, cx);
            import.set_kind(kind, cx);
        });
        self.shared = sharing::sharing_map(self.bardo.read(cx), owner, kind);
        self.sharing.update(cx, |sharing, cx| sharing.refresh(cx));
    }

    fn reload_list(&mut self, cx: &mut Context<Self>) {
        self.sync_sharing(cx);
        let bardo = self.bardo.read(cx);
        if self.no_project {
            self.cards.clear();
            self.load_failed = false;
            return;
        }
        match bardo.world(self.owner, true) {
            Ok(cards) => {
                self.cards = cards;
                self.load_failed = false;
            }
            Err(_) => self.load_failed = true,
        }
        self.estimate = bardo.world_picture_estimate().ok();
    }

    /// Reloads when a picture job moved.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let before: Vec<(WorldItemId, bool, usize)> = self.signature();
        self.reload_list(cx);
        if self.signature() != before {
            cx.notify();
        }
    }

    fn signature(&self) -> Vec<(WorldItemId, bool, usize)> {
        self.cards
            .iter()
            .map(|card| (card.character.id, card.drawing, card.pictures.len()))
            .collect()
    }

    fn card(&self, id: WorldItemId) -> Option<&WorldItemCard> {
        self.cards.iter().find(|card| card.character.id == id)
    }

    fn editing_card(&self) -> Option<&WorldItemCard> {
        self.editing.and_then(|id| self.card(id))
    }

    /// The characters the list shows: archived ones only when asked for,
    /// and always the one being edited.
    fn listed(&self) -> impl Iterator<Item = &WorldItemCard> {
        self.cards.iter().filter(|card| {
            card.character.kind == self.kind
                && (self.show_archived
                    || !card.character.is_archived()
                    || self.editing == Some(card.character.id))
        })
    }

    fn first_listed(&self) -> Option<WorldItemId> {
        self.listed().next().map(|card| card.character.id)
    }

    fn archived_count(&self) -> usize {
        self.cards
            .iter()
            .filter(|card| card.character.kind == self.kind && card.character.is_archived())
            .count()
    }

    /// Whether there are items to show: the screen offers its tour only
    /// then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.cards.is_empty()
    }

    fn touched(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.notice, Some(Notice::Error(_)) | None) {
            self.notice = None;
        }
        sharing::hush_done(&self.sharing, &self.import, cx);
        self.confirm_delete = false;
        self.confirm_drops = None;
        cx.notify();
    }

    fn edited(
        &mut self,
        fields: &[WorldItemFieldError],
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.field_errors.retain(|error| !fields.contains(error));
        self.touched(cx);
    }

    /// The look's name: a catalog style, a channel's notes, or a learned
    /// look (`channel` is then the style's name).
    pub fn look_name(bardo: &Bardo, look: &Look, channel: &str) -> SharedString {
        match look {
            Look::Style(style) => tr(bardo, Text::VisualStyleName(StyleChoice::Catalog(*style))),
            Look::Notes { .. } if channel.is_empty() => {
                tr(bardo, Text::VisualStyleName(StyleChoice::FromNotes))
            }
            Look::Notes { .. } => bardo
                .text_with(Text::WorldPictureLookNotes, &[("channel", channel)])
                .into(),
            // `channel` holds the learned style's name here (#387).
            Look::Learned(_) => crate::style_in_use::learned_look_name(
                bardo,
                (!channel.is_empty()).then_some(channel),
            )
            .into(),
        }
    }

    /// The name of a picture's look, as the picker names it; a channel's
    /// older notes read as notes.
    fn picture_look(&self, bardo: &Bardo, look: &Look) -> SharedString {
        self.looks
            .iter()
            .find(|(candidate, _)| candidate == look)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| Self::look_name(bardo, look, ""))
    }

    /// Placeholders and the looks follow the interface language and the
    /// open project's channels.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let looks: Vec<(Look, SharedString)> = bardo
            .world_looks()
            .unwrap_or_default()
            .into_iter()
            .map(|(look, channel)| {
                let name = Self::look_name(bardo, &look, &channel);
                (look, name)
            })
            .collect();
        let texts = kind_texts(self.kind);
        let inputs = [(&self.name, texts.name_placeholder)]
            .map(|(input, text)| (input.clone(), tr(bardo, text)));
        let areas = [
            (&self.appearance, texts.appearance_placeholder),
            (&self.always, texts.always_placeholder),
            (&self.never, texts.never_placeholder),
        ]
        .map(|(area, text)| (area.clone(), tr(bardo, text)));
        for (input, text) in inputs {
            input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
        }
        for (area, text) in areas {
            area.update(cx, |area, cx| area.set_placeholder(text, window, cx));
        }
        if looks != self.looks {
            let items = SearchableVec::new(
                looks
                    .iter()
                    .map(|(value, title)| LookChoice {
                        value: value.clone(),
                        title: title.clone(),
                    })
                    .collect::<Vec<_>>(),
            );
            self.look.update(cx, |select, cx| {
                let selected = select.selected_value().cloned();
                select.set_items(items, window, cx);
                match selected {
                    Some(value) if looks.iter().any(|(look, _)| *look == value) => {
                        select.set_selected_value(&value, window, cx)
                    }
                    _ if !looks.is_empty() => {
                        select.set_selected_index(Some(IndexPath::new(0)), window, cx)
                    }
                    _ => {}
                }
            });
            self.looks = looks;
        }
        self.sync_poses(window, cx);
        cx.notify();
    }

    /// The characters an object of this world may belong to: this
    /// world's, then (in a project) the global library's; an archived one
    /// only when it is the edited object's owner. Read when the list or
    /// the edited item changes, not on every notify.
    fn refresh_owners(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let mut owners: Vec<(Option<WorldItemId>, SharedString)> =
            vec![(None, tr(bardo, Text::ObjectBelongsToNobody))];
        let global = match self.owner {
            Some(_) => bardo.world(None, false).unwrap_or_default(),
            None => Vec::new(),
        };
        let editing_global = self
            .editing_card()
            .is_some_and(|card| card.character.owner_project.is_none());
        for card in self.cards.iter().chain(global.iter()) {
            let character = &card.character;
            let current = self
                .editing_card()
                .is_some_and(|card| card.character.belongs_to == Some(character.id));
            if character.kind != WorldKind::Character || (character.is_archived() && !current) {
                continue;
            }
            // A global object belongs only to a global character.
            if editing_global && character.owner_project.is_some() {
                continue;
            }
            let name = match (self.owner, character.owner_project) {
                (Some(_), None) => format!(
                    "{} ({})",
                    character.name(),
                    bardo.text(Text::WorldOwnerGlobal)
                ),
                _ => character.name().to_owned(),
            };
            owners.push((Some(character.id), name.into()));
        }
        let selected = self
            .editing_card()
            .and_then(|card| card.character.belongs_to);
        if owners != self.owners {
            let items = SearchableVec::new(
                owners
                    .iter()
                    .map(|(value, title)| OwnerChoice {
                        value: *value,
                        title: title.clone(),
                    })
                    .collect::<Vec<_>>(),
            );
            self.belongs
                .update(cx, |select, cx| select.set_items(items, window, cx));
            self.owners = owners;
        }
        self.belongs.update(cx, |select, cx| {
            select.set_selected_value(&selected, window, cx)
        });
    }

    /// Makes the edited object belong to `owner`, at once.
    fn set_belongs_to(&mut self, owner: Option<WorldItemId>, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(card) = self.editing_card() else {
            return;
        };
        if card.character.kind != WorldKind::Object || card.character.belongs_to == owner {
            return;
        }
        let id = card.character.id;
        match self.bardo.read(cx).set_belongs_to(id, owner) {
            Ok(_) => {
                self.reload_list(cx);
                self.notice = Some(Notice::Saved);
            }
            Err(error) => self.show_error(&error, cx),
        }
        cx.notify();
    }

    /// [`Self::switch_kind`], asking first where that would drop what was
    /// typed.
    fn ask_kind(&mut self, kind: WorldKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind == kind {
            return;
        }
        let name = tr(self.bardo.read(cx), kind_texts(kind).tab);
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.switch_kind(kind, window, cx)
        };
        leaving::ask(self, Some(name), go, window, cx);
    }

    /// Shows the tab of `kind`, with its first item or a new one.
    fn switch_kind(&mut self, kind: WorldKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        self.relabel(window, cx);
        self.sync_sharing(cx);
        match self.first_listed() {
            Some(first) => self.edit(first, window, cx),
            None => self.start_new(window, cx),
        }
    }

    fn fill(&mut self, draft: &WorldItemDraft, window: &mut Window, cx: &mut Context<Self>) {
        let name = draft.name.clone();
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        for (area, value) in [
            (&self.appearance, &draft.appearance),
            (&self.always, &draft.always),
            (&self.never, &draft.never),
        ] {
            let value = value.clone();
            area.update(cx, |area, cx| area.set_value(value, window, cx));
        }
    }

    fn draft(&self, cx: &App) -> WorldItemDraft {
        WorldItemDraft {
            name: self.name.read(cx).value().to_string(),
            appearance: self.appearance.read(cx).value().to_string(),
            always: self.always.read(cx).value().to_string(),
            never: self.never.read(cx).value().to_string(),
        }
    }

    /// The item on the form as it is stored now.
    fn stored(&self, cx: &App) -> Option<WorldItemDetails> {
        let id = self.editing?;
        let all = self.bardo.read(cx).world(self.owner, true).ok()?;
        (all.into_iter().map(|card| card.character))
            .find(|it| it.id == id)
            .map(|it| it.details)
    }

    /// Takes in what changed elsewhere since the form was filled, under what
    /// was typed here: a save writes the whole form (#1008).
    fn catch_up(&mut self, stored: WorldItemDetails, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filled) = self.filled.as_ref().filter(|filled| **filled != stored) else {
            return;
        };
        let now = WorldItemDraft::from(&stored);
        let draft = (self.draft(cx)).typed_over(&WorldItemDraft::from(filled), &now);
        self.field_errors.clear();
        self.confirm_drops = None;
        self.fill(&draft, window, cx);
        let shown = (self.editing).map(|id| (LibraryItem::World(id), stored.name().to_owned()));
        self.sharing
            .update(cx, |sharing, cx| sharing.show(shown, cx));
        self.filled = Some(stored);
    }

    /// Whether the form differs from the saved fields it was filled from.
    fn dirty(&self, cx: &App) -> bool {
        match (&self.filled, WorldItemDetails::validate(self.draft(cx))) {
            (Some(filled), Ok(now)) => *filled != now,
            _ => true,
        }
    }

    fn reset_feedback(&mut self) {
        self.field_errors.clear();
        self.notice = None;
        self.confirm_delete = false;
        self.confirm_drops = None;
        self.ask = None;
        self.picture_notice = None;
        self.confirm_remove = None;
        self.importing = None;
        self.all_pictures = false;
    }

    /// The form of a new item, its name ready to type: what the header's
    /// *New* opens.
    fn begin_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
        self.name.update(cx, |name, cx| name.focus(window, cx));
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.form_scroll.set_offset(Default::default());
        self.filled = None;
        self.belongings.clear();
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
        self.fill(&WorldItemDraft::default(), window, cx);
        self.refresh_owners(window, cx);
        self.sharing
            .update(cx, |sharing, cx| sharing.show(None, cx));
        self.sync_poses(window, cx);
        cx.notify();
    }

    fn edit(&mut self, id: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(character) = self.card(id).map(|card| card.character.clone()) else {
            return;
        };
        if character.kind != self.kind {
            self.kind = character.kind;
            self.relabel(window, cx);
            self.sync_sharing(cx);
        }
        let shown = (LibraryItem::World(id), character.name().to_owned());
        self.sharing
            .update(cx, |sharing, cx| sharing.show(Some(shown), cx));
        self.filled = Some(character.details.clone());
        if self.editing.replace(id) != Some(id) {
            self.form_scroll.set_offset(Default::default());
        }
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
        self.fill(&WorldItemDraft::from(&character.details), window, cx);
        self.read_belongings(cx);
        self.refresh_owners(window, cx);
        self.sync_poses(window, cx);
        cx.notify();
    }

    /// Shows a character with its pose sheet in `look` in view: a scene's
    /// form led here to draw it (#826).
    pub fn show_poses(
        &mut self,
        id: WorldItemId,
        look: Option<&Look>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reload_list(cx);
        // What the form holds of the same character stays as it was typed.
        // What it holds of another is saved first, since nobody sees it
        // go; when it cannot be, it stays, with what is wrong.
        if self.editing != Some(id) {
            let blank = self.editing.is_none() && self.draft(cx) == WorldItemDraft::default();
            if !blank && self.dirty(cx) && !self.save(false, window, cx) {
                return;
            }
            self.edit(id, window, cx);
        }
        self.poses
            .update(cx, |poses, cx| poses.show_look(look, window, cx));
    }

    /// Whether a saved character is being edited: only those have poses.
    fn shows_poses(&self) -> bool {
        self.editing_card()
            .is_some_and(|card| card.character.kind == WorldKind::Character)
    }

    /// The pose sheets follow the edited item and what is known of it.
    fn sync_poses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let character = self.editing.filter(|_| self.shows_poses());
        let looks = self.looks.clone();
        self.poses
            .update(cx, |poses, cx| poses.show(character, &looks, window, cx));
    }

    /// Reads the names of the edited character's belongings.
    fn read_belongings(&mut self, cx: &App) {
        self.belongings = match self.editing_card() {
            Some(card) if card.character.kind == WorldKind::Character => self
                .bardo
                .read(cx)
                .belongings(card.character.id)
                .unwrap_or_default()
                .into_iter()
                .map(|item| item.name().to_owned())
                .collect(),
            _ => Vec::new(),
        };
    }

    fn show_error(&mut self, error: &WorldError, cx: &App) {
        self.confirm_delete = false;
        self.confirm_drops = None;
        match error {
            WorldError::Field(field) => self.field_errors = vec![*field],
            WorldError::DropsPictures {
                looks,
                videos,
                poses,
            } => {
                let bardo = self.bardo.read(cx);
                let names: Vec<String> = looks
                    .iter()
                    .map(|look| self.picture_look(bardo, look).to_string())
                    .collect();
                let names = match names.is_empty() {
                    true => bardo.text(Text::CharacterDropsNone).into_owned(),
                    false => names.join(", "),
                };
                self.confirm_drops = Some((names, videos.len(), *poses));
                kit::show_question();
            }
            WorldError::InUse(videos) => {
                let text = self
                    .bardo
                    .read(cx)
                    .text_with(Text::CharacterInUse, &[("videos", &videos.join(", "))]);
                self.notice = Some(Notice::Error(text.into()));
            }
            other => self.notice = Some(Notice::Refused(other.message())),
        }
    }

    /// Saves the form; with `confirmed`, a new appearance drops the
    /// pictures. `false` when it could not be saved.
    fn save(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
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
            Some(id) => bardo.edit_world_item(id, draft, confirmed),
            None if self.no_project => return false,
            None => bardo.create_world_item(self.owner, self.kind, draft),
        };
        let saved = match result {
            Ok(saved) => {
                if self.editing.is_none() || confirmed {
                    // Its pictures, the next step, are over the form: a
                    // new item's, or the ones a new appearance dropped.
                    self.form_scroll.set_offset(Default::default());
                }
                self.editing = Some(saved.id);
                self.reload_list(cx);
                self.field_errors.clear();
                self.confirm_delete = false;
                self.confirm_drops = None;
                self.fill(&WorldItemDraft::from(&saved.details), window, cx);
                self.filled = Some(saved.details);
                self.notice = Some(Notice::Saved);
                self.sync_poses(window, cx);
                true
            }
            Err(error) => {
                self.show_error(&error, cx);
                leaving::refused(self, window, cx);
                false
            }
        };
        cx.notify();
        saved
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        if self.dirty(cx) && !self.save(false, window, cx) {
            return;
        }
        match self.bardo.read(cx).duplicate_world_item(id) {
            Ok(copy) => {
                self.reload_list(cx);
                self.edit(copy.id, window, cx);
                self.notice = Some(Notice::Duplicated(copy.name().to_owned()));
            }
            Err(error) => self.show_error(&error, cx),
        }
        cx.notify();
    }

    fn set_archived(&mut self, archived: bool, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        match self.bardo.read(cx).archive_world_item(id, archived) {
            Ok(()) => {
                self.reload_list(cx);
                self.confirm_delete = false;
                self.notice = Some(if archived {
                    Notice::Archived
                } else {
                    Notice::Restored
                });
            }
            Err(error) => self.show_error(&error, cx),
        }
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let name = self
            .card(id)
            .map(|card| card.character.name().to_owned())
            .unwrap_or_default();
        match self.bardo.read(cx).delete_world_item(id) {
            Ok(()) => {
                self.reload_list(cx);
                match self.first_listed() {
                    Some(next) => self.edit(next, window, cx),
                    None => self.start_new(window, cx),
                }
                self.notice = Some(Notice::Deleted(name));
            }
            Err(error) => self.show_error(&error, cx),
        }
        cx.notify();
    }

    fn picture_failed(&mut self, error: &WorldError) {
        self.picture_notice = Some(PictureNotice::Error(error.message()));
    }

    fn draw(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        let Some(look) = self.look.read(cx).selected_value().cloned() else {
            return;
        };
        self.ask = None;
        self.picture_notice = None;
        match self.bardo.read(cx).draw_world_picture(id, look, consent) {
            Ok(_) => {
                self.picture_notice = Some(PictureNotice::Started);
                self.reload_list(cx);
            }
            Err(WorldError::OverBudget(estimate)) => self.ask = Some(estimate),
            Err(error) => self.picture_failed(&error),
        }
        cx.notify();
    }

    fn keep(&mut self, picture: ReferencePictureId, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        match self.bardo.read(cx).keep_world_picture(id, picture) {
            Ok(()) => {
                self.picture_notice = Some(PictureNotice::Kept);
                // It stays in sight, now that it no longer waits.
                self.all_pictures = true;
            }
            Err(error) => self.picture_failed(&error),
        }
        self.reload_list(cx);
        cx.notify();
    }

    fn discard(&mut self, picture: ReferencePictureId, kept: bool, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        self.confirm_remove = None;
        match self.bardo.read(cx).discard_world_picture(id, picture) {
            Ok(()) => {
                self.picture_notice = Some(if kept {
                    PictureNotice::Removed
                } else {
                    PictureNotice::Discarded
                })
            }
            Err(error) => self.picture_failed(&error),
        }
        self.reload_list(cx);
        cx.notify();
    }

    /// Asks for the picture the import card is about, then imports it as
    /// the kept picture for the chosen look.
    fn choose_picture(&mut self, cx: &mut Context<Self>) {
        self.quiet(cx);
        let (Some(id), Some(true)) = (self.editing, self.importing) else {
            return;
        };
        let Some(look) = self.look.read(cx).selected_value().cloned() else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::WorldImportDialog)),
        });
        self.picture_notice = None;
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                // Only for the item and the ticked card it was opened from.
                if this.editing != Some(id) || this.importing != Some(true) {
                    cx.notify();
                    return;
                }
                if let Ok(Ok(Some(paths))) = chosen
                    && let Some(path) = paths.first()
                {
                    match this
                        .bardo
                        .read(cx)
                        .import_world_picture(id, look, path, true)
                    {
                        Ok(_) => {
                            this.importing = None;
                            this.picture_notice = Some(PictureNotice::Imported);
                            this.all_pictures = true;
                        }
                        Err(error) => this.picture_failed(&error),
                    }
                    this.reload_list(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The card that asks the user to confirm they may use the picture
    /// before choosing its file.
    fn render_import(&self, confirmed: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(theme.warning)
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::WorldImportTitle)),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::WorldImportHint)),
            )
            .child(
                kit::checkbox(
                    "world-import-confirm",
                    tr(bardo, Text::WorldImportConfirm),
                    confirmed,
                )
                .min_w_0()
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    if this.importing.is_some() {
                        this.importing = Some(*checked);
                    }
                    cx.notify();
                })),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::button(
                            "choose-world-picture",
                            tr(bardo, Text::WorldImportChoose),
                            kit::Rank::Secondary,
                        )
                        .disabled(!confirmed || self.dialog.is_some())
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.choose_picture(cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "cancel-world-import",
                            tr(bardo, Text::CharacterCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.importing = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "character-list");
        let bardo = self.bardo.read(cx);
        let tiles: Vec<Tile> = self
            .listed()
            .enumerate()
            .map(|(ix, card)| {
                let id = card.character.id;
                let named = SharedString::from(card.character.name().to_owned());
                let mut tile = Tile::new(
                    ("character", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(card.character.name().to_owned()));
                tile.text = Some(SharedString::from(
                    card.character.details.appearance().to_owned(),
                ));
                tile.picture = card
                    .pictures
                    .iter()
                    .find(|view| view.picture.kept)
                    .map(|view| {
                        img(view.path.clone())
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    });
                tile.status = card
                    .character
                    .is_archived()
                    .then(|| {
                        kit::chip(Tone::Neutral, tr(bardo, Text::CharacterArchivedTag), cx)
                            .into_any_element()
                    })
                    .or_else(|| {
                        let shared = self.shared.get(&LibraryItem::World(id))?;
                        sharing::sharing_tag(bardo, shared, cx)
                    });
                tile
            })
            .collect();
        let empty = if self.load_failed {
            kit::notice(Tone::Danger, tr(bardo, Text::WorldNotLoaded), cx).into_any_element()
        } else {
            let texts = kind_texts(self.kind);
            let empty = EmptyState::new(
                icons::destination(Destination::World),
                tr(bardo, texts.empty),
            )
            .why(tr(bardo, texts.empty_why));
            kit::empty_state(empty, cx).into_any_element()
        };
        collection.empty = Some(empty);
        // Told apart by their pictures.
        collection.room = ListRoom::Cards;
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    fn muted(text: impl IntoElement, cx: &App) -> AnyElement {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    /// The picture whose *Keep* leads: the first of those that wait.
    fn first_waiting_picture(&self) -> Option<ReferencePictureId> {
        if self.confirm_delete || self.confirm_drops.is_some() {
            return None;
        }
        (self.editing_card()?.pictures.iter())
            .find(|view| !view.picture.kept)
            .map(|view| view.picture.id)
    }

    /// The line under a character's name that counts the poses that wait,
    /// with a way to each. The way to the one that waits longest leads
    /// until the user is there (#1020).
    fn render_waiting_poses(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waiting = self.waiting_poses(cx);
        let leads = !self.changed(cx)
            && self.first_waiting_picture().is_none()
            && !self.confirm_delete
            && self.confirm_drops.is_none()
            && !self.leaving.asks()
            && !self.poses.read(cx).is_answering();
        let line = self.bardo.read(cx).poses_waiting_line(waiting.len())?;
        let bardo = self.bardo.read(cx);
        let ways: Vec<AnyElement> = (waiting.into_iter().enumerate())
            .map(|(ix, (pose, name))| {
                kit::button(
                    ("pose-go", ix),
                    bardo.text_with(Text::PoseReview, &[("pose", &name)]),
                    kit::lead_if(leads && ix == 0, kit::Lead::Decision),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.poses.update(cx, |poses, cx| poses.go_to(pose, cx));
                }))
                .into_any_element()
            })
            .collect();
        Some(
            kit::waiting_line(line, cx)
                .debug_selector(|| "poses-waiting".to_owned())
                .children(ways)
                .into_any_element(),
        )
    }

    /// The poses of the edited character that wait for the user.
    fn waiting_poses(&self, cx: &App) -> Vec<(PoseKey, SharedString)> {
        if !self.shows_poses() {
            return Vec::new();
        }
        self.poses.read(cx).waiting(self.bardo.read(cx))
    }

    fn render_picture(&self, ix: usize, view: &PictureView, cx: &mut Context<Self>) -> AnyElement {
        let id = view.picture.id;
        let kept = view.picture.kept;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let look = self.picture_look(bardo, &view.picture.look);
        let origin = tr(
            bardo,
            Text::WorldPictureOrigin(view.picture.provenance.origin),
        );
        let actions: AnyElement = if self.sharing.read(cx).is_linked() {
            // A linked copy's pictures are its original's.
            div().into_any_element()
        } else if !kept {
            h_flex()
                .flex_wrap()
                .gap_1()
                .child(
                    kit::button(
                        ("keep-world-picture", ix),
                        tr(bardo, Text::WorldPictureKeep),
                        kit::lead_if(
                            self.first_waiting_picture() == Some(id),
                            kit::Lead::Decision,
                        ),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.keep(id, cx))),
                )
                .child(
                    kit::button(
                        ("discard-world-picture", ix),
                        tr(bardo, Text::WorldPictureDiscard),
                        kit::Rank::Quiet,
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.discard(id, false, cx)),
                    ),
                )
                .into_any_element()
        } else if self.confirm_remove == Some(id) {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .child(tr(bardo, Text::WorldPictureRemoveAsk)),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            kit::button(
                                ("confirm-remove-world-picture", ix),
                                tr(bardo, Text::WorldPictureRemove),
                                kit::Rank::Danger,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.discard(id, true, cx),
                            )),
                        )
                        .child(
                            kit::button(
                                ("cancel-remove-world-picture", ix),
                                tr(bardo, Text::CharacterCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.confirm_remove = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            h_flex()
                .child(
                    kit::button(
                        ("remove-world-picture", ix),
                        tr(bardo, Text::WorldPictureRemove),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.confirm_remove = Some(id);
                            cx.notify();
                        },
                    )),
                )
                .into_any_element()
        };
        let (width, height) = picture_frame(self.kind);
        v_flex()
            .w(kit::fixed(width))
            .max_w_full()
            .gap_1()
            .child(
                div()
                    .debug_selector(move || format!("world-picture-{ix}"))
                    .flex_none()
                    .w_full()
                    .aspect_ratio(width / height)
                    .rounded_md()
                    .overflow_hidden()
                    .border_1()
                    .border_color(if kept { theme.border } else { theme.warning })
                    .bg(theme.muted)
                    .child(
                        img(view.path.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
            )
            .child(div().text_body().font_semibold().child(look))
            .when(!kept, |col| {
                col.child(h_flex().child(kit::chip(
                    Tone::Warning,
                    tr(bardo, Text::WorldPictureWaiting),
                    cx,
                )))
            })
            .child(Self::muted(origin, cx))
            .child(actions)
            .into_any_element()
    }

    fn render_draw(&self, card: &WorldItemCard, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let ask = self.ask.as_ref().map(|estimate| {
            budget_question(
                "world-picture-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| this.draw(BudgetConsent::Confirmed, cx)),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.ask = None;
                    cx.notify();
                }),
            )
        });
        let import = self
            .importing
            .map(|confirmed| self.render_import(confirmed, cx));
        let bardo = self.bardo.read(cx);
        let drawing = card.drawing;
        // A picture is drawn from the saved appearance, so edits are saved
        // first; a linked copy's come from its original.
        let dirty = self.dirty(cx) || self.sharing.read(cx).is_linked();
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_end()
                    .child(
                        div().min_w(kit::scaled(200.)).flex_1().child(kit::field(
                            tr(bardo, Text::WorldPictureLook),
                            None,
                            // Nothing is chosen when the channels or the styles
                            // cannot be read, and while a search in the list
                            // finds no look.
                            kit::select(&self.look)
                                .search_placeholder(tr(bardo, Text::SelectSearch))
                                .placeholder(tr(
                                    bardo,
                                    if self.looks.is_empty() {
                                        Text::WorldPictureNoLooks
                                    } else {
                                        Text::WorldPictureLook
                                    },
                                ))
                                .into_any_element(),
                            None,
                        )),
                    )
                    .child(
                        kit::paid(
                            "draw-world-picture",
                            tr(bardo, Text::WorldPictureDraw),
                            kit::Rank::Secondary,
                            self.estimate
                                .as_ref()
                                .and_then(|estimate| usual_price(bardo, estimate)),
                        )
                        .loading(drawing)
                        .disabled(drawing || dirty || self.ask.is_some() || self.looks.is_empty())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.draw(BudgetConsent::Ask, cx),
                        )),
                    )
                    .when(card.character.kind.imports(), |row| {
                        row.child(
                            kit::button(
                                "import-world-picture",
                                tr(bardo, Text::WorldPictureImport),
                                kit::Rank::Secondary,
                            )
                            .disabled(dirty || self.importing.is_some() || self.looks.is_empty())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.importing = Some(false);
                                    this.picture_notice = None;
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
            .when(drawing, |col| {
                col.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(Self::muted(tr(bardo, Text::WorldPictureDrawing), cx)),
                )
            })
            .children(ask)
            .children(import)
            .into_any_element()
    }

    fn render_picture_notice(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let (tone, text) = match self.picture_notice.as_ref()? {
            PictureNotice::Started => (Tone::Info, Text::WorldPictureStarted),
            PictureNotice::Imported => (Tone::Success, Text::WorldImported),
            PictureNotice::Kept => (Tone::Success, Text::WorldPictureKept),
            PictureNotice::Discarded => (Tone::Neutral, Text::WorldPictureDiscarded),
            PictureNotice::Removed => (Tone::Neutral, Text::WorldPictureRemoved),
            PictureNotice::Error(text) => (Tone::Danger, *text),
        };
        if let Text::ProductImageReason(reason) = text {
            let words = bardo.product_image_reason(reason);
            return Some(kit::said_as(tone, text, words, bardo, cx).into_any_element());
        }
        Some(kit::said(tone, text, bardo, cx).into_any_element())
    }

    /// How many pictures share a line where they stand over the form;
    /// `None` where they stand beside it and push nothing down.
    fn pictures_in_line(&self, cx: &App) -> Option<usize> {
        // The card's padding on both sides, and its border.
        let room = kit::scaled_px(layout::record_beside_cards(cx)? - 32.) - kit::fixed(2.);
        let gap = kit::scaled_px(16.);
        let (width, _) = picture_frame(self.kind);
        let line = ((room + gap) / (kit::fixed(width) + gap)).floor();
        Some((line as usize).max(1))
    }

    /// Shows the pictures past the first line, or puts them away again;
    /// `None` with none past it.
    fn render_more_pictures(&self, shows: &[bool], cx: &mut Context<Self>) -> Option<AnyElement> {
        if shows.iter().all(|shows| *shows) {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let label = match self.all_pictures {
            true => tr(bardo, Text::WorldPicturesShowFewer),
            false => bardo
                .text_with(
                    Text::WorldPicturesShowAll,
                    &[("n", &shows.len().to_string())],
                )
                .into(),
        };
        let button = kit::button("world-pictures-all", label, kit::Rank::Quiet).on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.all_pictures = !this.all_pictures;
                if !this.all_pictures {
                    // The button was under them all: back to where they are.
                    this.form_scroll.set_offset(Default::default());
                }
                cx.notify();
            }),
        );
        Some(
            h_flex()
                .child(kit::line_start(button).debug_selector(|| "world-pictures-all".into()))
                .into_any_element(),
        )
    }

    fn render_pictures(&self, cx: &mut Context<Self>) -> AnyElement {
        let card = self.editing_card().cloned();
        let body: AnyElement = match &card {
            None => Self::muted(tr(self.bardo.read(cx), Text::WorldPicturesSaveFirst), cx),
            Some(card) => {
                let kept = card.pictures.iter().map(|view| view.picture.kept);
                let shows = match self.pictures_in_line(cx) {
                    Some(line) => first_line(kept, line),
                    None => vec![true; card.pictures.len()],
                };
                let more = self.render_more_pictures(&shows, cx);
                let tiles: Vec<AnyElement> = card
                    .pictures
                    .iter()
                    .enumerate()
                    .filter(|(ix, _)| self.all_pictures || shows[*ix])
                    .map(|(ix, view)| self.render_picture(ix, view, cx))
                    .collect();
                let draw = self.render_draw(card, cx);
                let notice = self.render_picture_notice(cx);
                let bardo = self.bardo.read(cx);
                v_flex()
                    .gap_3()
                    .map(|col| {
                        if tiles.is_empty() {
                            col.child(
                                div()
                                    .text_body()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr(bardo, Text::WorldPicturesNone)),
                            )
                        } else {
                            col.child(h_flex().flex_wrap().items_start().gap_4().children(tiles))
                        }
                    })
                    .children(more)
                    .child(draw)
                    .children(notice)
                    .into_any_element()
            }
        };
        let bardo = self.bardo.read(cx);
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                v_flex().gap_1().child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(kit::section_heading(tr(bardo, Text::WorldPicturesTitle)))
                        .child(guide::info(
                            bardo,
                            "world-pictures-info",
                            tr(bardo, Text::WorldPicturesHint),
                            guide::refs::WORLD_PICTURES,
                        )),
                ),
            )
            .child(body)
            .into_any_element()
    }

    fn render_delete(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let name = self
            .editing_card()
            .map(|card| card.character.name().to_owned())
            .unwrap_or_default();
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(theme.danger)
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(SharedString::from(
                        bardo.text_with(Text::CharacterDeleteTitle, &[("name", &name)]),
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::CharacterDeleteHint)),
            )
            .child(
                kit::buttons()
                    .pt_1()
                    .child(
                        kit::button(
                            "confirm-delete-character",
                            tr(bardo, Text::CharacterConfirmDelete),
                            kit::Rank::Danger,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.delete(window, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "cancel-delete-character",
                            tr(bardo, Text::CharacterCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.confirm_delete = false;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Asks before a new appearance drops the pictures and portraits.
    fn render_drops(
        &self,
        looks: &str,
        videos: usize,
        poses: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        kit::asking(
            "drops-asks",
            kit::card(cx)
                .p_4()
                .gap_2()
                .border_color(theme.warning)
                .child(
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(tr(bardo, Text::CharacterDropsTitle)),
                )
                .child(div().text_body().text_color(theme.muted_foreground).child(
                    SharedString::from(bardo.text_with(
                        Text::counted(
                            videos,
                            Text::CharacterDropsPicturesOne,
                            Text::CharacterDropsPictures,
                        ),
                        &[("looks", looks), ("videos", &videos.to_string())],
                    )),
                ))
                .children(poses.then(|| {
                    div()
                        .text_body()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::CharacterDropsKeepsPoses))
                }))
                .child(
                    kit::buttons()
                        .pt_1()
                        .child(
                            kit::button(
                                "confirm-character-drops",
                                tr(bardo, Text::CharacterDropsConfirm),
                                kit::Rank::Secondary,
                            )
                            .warning()
                            .answers()
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.save(true, window, cx);
                                    leaving::saved(this, window, cx);
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "cancel-character-drops",
                                tr(bardo, Text::CharacterCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.confirm_drops = None;
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        )
        .into_any_element()
    }

    /// Whether the form holds something the saved item does not: *Save*
    /// leads while it does.
    fn changed(&self, cx: &App) -> bool {
        match self.filled {
            Some(_) => self.dirty(cx),
            None => self.draft(cx) != WorldItemDraft::default(),
        }
    }

    /// What the first required field left empty says; *Save* is off while
    /// there is one.
    fn missing(&self, cx: &App) -> Option<Text> {
        match WorldItemDetails::validate(self.draft(cx)) {
            Err(
                error @ (WorldItemFieldError::NameRequired
                | WorldItemFieldError::AppearanceRequired),
            ) => Some(Text::WorldItemFieldError(error)),
            _ => None,
        }
    }

    /// What *Save* can do now.
    fn bar(&self, cx: &App) -> SaveBar {
        let linked = self.sharing.read(cx).is_linked();
        let block = SaveBlock::of(false, self.editing.is_some(), linked, false);
        let main = MainSave::of(block, false);
        SaveBar::of(main, self.missing(cx), self.changed(cx))
            .asking(self.confirm_drops.is_some() || self.leaving.asks())
    }

    /// The item's own actions, behind its *more* button: bringing one in,
    /// *Duplicate*, *Archive* or *Restore*, *Delete*, then what the
    /// sharing panel offers.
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
        if self.editing.is_some() {
            let archived = self
                .editing_card()
                .is_some_and(|card| card.character.is_archived());
            items.push(
                MoreItem::new(
                    tr(bardo, Text::CharacterDuplicate),
                    None,
                    run(Self::duplicate),
                )
                .separated(),
            );
            items.push(if archived {
                MoreItem::new(
                    tr(bardo, Text::CharacterRestore),
                    None,
                    run(|this, _, cx| this.set_archived(false, cx)),
                )
            } else {
                MoreItem::new(
                    tr(bardo, Text::CharacterArchive),
                    None,
                    run(|this, _, cx| this.set_archived(true, cx)),
                )
            });
            // Asks first: the question shows over *Save*.
            items.push(MoreItem::new(
                tr(bardo, Text::CharacterDelete),
                None,
                run(|this, _, cx| {
                    this.confirm_delete = true;
                    this.quiet(cx);
                    cx.notify();
                }),
            ));
        }
        let mut shared = SharingPanel::menu(&self.sharing, cx).into_iter();
        if let Some(first) = shared.next() {
            items.push(first.separated());
            items.extend(shared);
        }
        More {
            back: None,
            id: "world-item-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items,
        }
    }

    /// How many videos a saved item appears in: *Ties* names them.
    fn uses_line(bardo: &Bardo, card: &WorldItemCard) -> SharedString {
        let videos = card.uses.len();
        if videos == 0 {
            return tr(bardo, Text::CharacterUsesNone);
        }
        let text = Text::counted(
            videos,
            Text::CharacterUsesCountOne,
            Text::CharacterUsesCount,
        );
        bardo.text_with(text, &[("n", &videos.to_string())]).into()
    }

    /// The item's form in groups and the bar that keeps *Save* in sight;
    /// `None` on World with no open project, where the list already says
    /// to open one (#464).
    fn form(&self, window: &Window, cx: &mut Context<Self>) -> Option<(Form, AnyElement)> {
        if self.no_project {
            return None;
        }
        let texts = kind_texts(self.kind);
        let delete = self.confirm_delete.then(|| self.render_delete(cx));
        let drops = self
            .confirm_drops
            .clone()
            .map(|(looks, videos, poses)| self.render_drops(&looks, videos, poses, cx));
        let more = self.more(cx);
        let waiting_poses = self.render_waiting_poses(cx);
        // A linked copy is its original's: nothing typed here is saved.
        let linked = self.sharing.read(cx).is_linked();
        let [on_appearance, on_notes, on_owner] = [
            kit::holds_focus(&self.appearance, window, cx),
            kit::holds_focus(&self.always, window, cx) || kit::holds_focus(&self.never, window, cx),
            kit::holds_focus(&self.belongs, window, cx),
        ];
        let bardo = self.bardo.read(cx);
        let error_for = |fields: &[WorldItemFieldError]| -> Option<SharedString> {
            let error = self.field_errors.iter().find(|e| fields.contains(e))?;
            Some(tr(bardo, Text::WorldItemFieldError(*error)))
        };
        let action = match self.editing {
            Some(_) => Text::CharacterSave,
            None => texts.create,
        };
        let card = self.editing_card();
        let heading = FormHeading::of_record(
            self.editing
                .map(|_| card.map_or("", |card| card.character.name())),
            &self.name.read(cx).value(),
            tr(bardo, texts.new_title),
        )
        .note(match card {
            Some(card) => Self::uses_line(bardo, card),
            None => tr(bardo, texts.form_hint),
        })
        .more(Some(more), Some(TourAnchor::Control(Control::WorldActions)));
        let notice = self.notice.as_ref().map(|notice| {
            let (tone, text): (Tone, SharedString) = match notice {
                Notice::Saved => (Tone::Success, tr(bardo, Text::CharacterSaved)),
                Notice::Duplicated(name) => (
                    Tone::Success,
                    bardo
                        .text_with(Text::CharacterDuplicated, &[("name", name)])
                        .into(),
                ),
                Notice::Archived => (Tone::Neutral, tr(bardo, Text::CharacterArchived)),
                Notice::Restored => (Tone::Success, tr(bardo, Text::CharacterRestored)),
                Notice::Deleted(name) => (
                    Tone::Neutral,
                    bardo
                        .text_with(Text::CharacterDeleted, &[("name", name)])
                        .into(),
                ),
                Notice::Error(text) => (Tone::Danger, text.clone()),
                Notice::Refused(text) => return library::bar_refused(*text, bardo, cx),
            };
            library::bar_said(tone, text, cx)
        });

        // About the whole item, under the heading. The sharing panel
        // comes up here while a form one of its actions opened waits, and
        // with what the action did.
        let mut notices: Vec<AnyElement> = Vec::new();
        notices.extend(waiting_poses);
        if self.import.read(cx).has_content() {
            notices.push(self.import.clone().into_any_element());
        }
        if self.sharing.read(cx).on_top() {
            notices.push(self.sharing.clone().into_any_element());
        }

        let notes_hint = || {
            guide::hint(
                bardo,
                tr(bardo, Text::CharacterNotesHint),
                guide::refs::WORLD_APPEARANCE,
                on_notes,
            )
        };
        let mut groups = vec![
            FormGroup::unnamed()
                .field(
                    FormField::new(
                        tr(bardo, Text::CharacterName),
                        kit::input(&self.name).read_only(linked),
                    )
                    .error(error_for(NAME_ERRORS))
                    .wide(),
                )
                .field(
                    FormField::new(
                        tr(bardo, texts.appearance),
                        div()
                            .w_full()
                            .debug_selector(|| "world-appearance".into())
                            .child(kit::text_area(&self.appearance).read_only(linked)),
                    )
                    .error(error_for(APPEARANCE_ERRORS))
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, texts.appearance_hint),
                        guide::refs::WORLD_APPEARANCE,
                        on_appearance,
                    ))
                    .wide(),
                )
                .anchor(TourAnchor::Control(Control::WorldCharacter)),
            FormGroup::new(tr(bardo, Text::FormGroupNotes))
                .field(
                    FormField::new(
                        tr(bardo, Text::CharacterAlways),
                        kit::text_area(&self.always).read_only(linked),
                    )
                    .hint(notes_hint()),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::CharacterNever),
                        kit::text_area(&self.never).read_only(linked),
                    )
                    .error(error_for(NOTES_ERRORS)),
                ),
        ];
        // What ties the item to the rest: its owner or its belongings,
        // and the videos it appears in.
        let mut ties = FormGroup::new(tr(bardo, Text::FormGroupTies));
        if self.kind == WorldKind::Object {
            ties = ties.field(
                FormField::new(
                    tr(bardo, Text::ObjectBelongsTo),
                    kit::select(&self.belongs)
                        .search_placeholder(tr(bardo, Text::SelectSearch))
                        .disabled(self.editing.is_none() || linked),
                )
                .hint(guide::hint(
                    bardo,
                    tr(bardo, Text::ObjectBelongsToHint),
                    guide::refs::WORLD_BELONGINGS,
                    on_owner,
                )),
            );
        }
        if let Some(card) = card
            && card.character.kind == WorldKind::Character
        {
            let text: SharedString = match self.belongings.is_empty() {
                true => tr(bardo, Text::CharacterBelongingsNone),
                false => self.belongings.join(", ").into(),
            };
            ties = ties.field(FormField::new(
                tr(bardo, Text::CharacterBelongings),
                kit::field_note(text, cx),
            ));
        }
        if let Some(card) = card
            && !card.uses.is_empty()
        {
            let titles: Vec<String> = card
                .uses
                .iter()
                .map(|used| match used.archived {
                    true => bardo.text_with(Text::CharacterUseArchived, &[("title", &used.title)]),
                    false => used.title.clone(),
                })
                .collect();
            ties = ties.field(FormField::new(
                tr(bardo, Text::CharacterUses),
                kit::field_note(titles.join(", "), cx),
            ));
        }
        if !ties.fields.is_empty() {
            groups.push(ties);
        }

        let bar = self.bar(cx);
        let save = kit::Save {
            id: "save-character",
            label: tr(bardo, action),
            bar,
            note: tr(bardo, bar.note(self.editing.is_none())),
            in_page: false,
        };
        let bar = kit::record_bar(
            drops.into_iter().chain(delete).collect(),
            save,
            notice,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                this.save(false, window, cx);
            }),
            cx,
        )
        .into_any_element();
        Some((
            Form {
                heading: Some(heading),
                notices,
                groups,
            },
            bar,
        ))
    }
}

impl RecordForm for WorldScreen {
    type Record = WorldItemId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<WorldItemId> {
        self.editing
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.changed(cx)
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(false, window, cx);
    }

    fn open_record(&mut self, record: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let missing = match WorldItemDetails::validate(self.draft(cx)) {
            Err(error) if self.missing(cx).is_some() => Some(error),
            _ => None,
        };
        let wrong = |fields: &[WorldItemFieldError]| {
            (missing.iter().chain(&self.field_errors)).any(|error| fields.contains(error))
        };
        if wrong(NAME_ERRORS) {
            return Some(kit::LeadTo::field(&self.name, cx));
        }
        if wrong(APPEARANCE_ERRORS) {
            return Some(kit::LeadTo::field(&self.appearance, cx));
        }
        // One error for the two notes: the longer is the one over the limit.
        let long = |notes: &Entity<TextareaState>| notes.read(cx).value().chars().count();
        let notes = match long(&self.always) > long(&self.never) {
            true => &self.always,
            false => &self.never,
        };
        wrong(NOTES_ERRORS).then(|| kit::LeadTo::field(notes, cx))
    }
}

impl Render for WorldScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let collection = self.collection(cx);
        let form = self.form(window, cx);
        let scroll = Some(&self.form_scroll);
        // A saved item opens on its pictures (#971); a new one, which has
        // none yet, on its name. After the groups: the poses, then the
        // sharing panel while none of its forms is open (an open one shows
        // at the top).
        let mut leads: Vec<AnyElement> = Vec::new();
        let mut body: Vec<AnyElement> = Vec::new();
        if form.is_some() {
            let pictures = kit::anchor_in(
                TourAnchor::Control(Control::WorldPictures),
                self.render_pictures(cx),
                scroll,
            )
            .into_any_element();
            match self.editing {
                Some(_) => leads.push(pictures),
                None => body.push(pictures),
            }
            if self.shows_poses() {
                let unsaved = self.dirty(cx);
                let outranked = self.first_waiting_picture().is_some()
                    || self.confirm_delete
                    || self.confirm_drops.is_some();
                self.poses.update(cx, |poses, cx| {
                    poses.set_unsaved(unsaved, cx);
                    poses.set_outranked(outranked, cx);
                });
                body.push(
                    kit::anchor_in(
                        TourAnchor::Control(Control::WorldPoseSheet),
                        self.poses.clone(),
                        scroll,
                    )
                    .into_any_element(),
                );
            }
            let sharing = self.sharing.read(cx);
            if sharing.has_card() && !sharing.on_top() {
                body.push(
                    kit::anchor_in(
                        TourAnchor::Control(Control::LibrarySharing),
                        self.sharing.clone(),
                        scroll,
                    )
                    .into_any_element(),
                );
            }
        }
        let archived = self.archived_count();
        let waits = self.first_waiting_picture().is_some() || !self.waiting_poses(cx).is_empty();
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::World, cx);
        header.help.explain(
            tr(bardo, Text::WorldHint),
            Some(guide::refs::WORLD_CHARACTERS),
        );
        // What the item's menu does was the info mark beside its buttons.
        header.help.explain(
            tr(bardo, Text::CharacterActionsHint),
            Some(guide::refs::WORLD_ARCHIVE),
        );
        let kind = self.kind;
        header.controls.push(
            kit::anchor(
                TourAnchor::Control(Control::WorldKinds),
                kit::segmented(
                    "world-kind",
                    WorldKind::ALL.map(|kind| tr(bardo, kind_texts(kind).tab)),
                    WorldKind::ALL.iter().position(|k| *k == kind),
                    cx.listener(|this, index: &usize, window, cx| {
                        if let Some(kind) = WorldKind::ALL.get(*index) {
                            this.ask_kind(*kind, window, cx);
                        }
                    }),
                    cx,
                ),
            )
            .into_any_element(),
        );
        // The archived ones show from the *more* menu.
        if archived > 0 {
            let screen = cx.entity().downgrade();
            header.more =
                Some(More {
                    back: None,
                    id: "world-more".into(),
                    name: tr(bardo, Text::VideoMoreActions),
                    items: vec![
                        MoreItem::new(
                            SharedString::from(bardo.text_with(
                                Text::WorldShowArchived,
                                &[("n", &archived.to_string())],
                            )),
                            None,
                            move |_, cx| {
                                let _ = screen.update(cx, |this, cx| {
                                    this.show_archived = !this.show_archived;
                                    cx.notify();
                                });
                            },
                        )
                        .checked(self.show_archived),
                    ],
                });
        }
        header.actions.push(
            Action::on(
                "new-character",
                tr(bardo, kind_texts(kind).new),
                // Not over a new one's form, where the user is, nor over
                // edits it would throw away, nor while something of the open
                // one waits: that is answered first.
                kit::lead_if(
                    self.editing.is_some() && !self.changed(cx) && !waits,
                    kit::Lead::Create,
                ),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    leaving::ask(this, None, Self::begin_new, window, cx)
                }),
            )
            .held(self.no_project),
        );
        let mut parts = ScreenParts::new(header);
        // With no project open there is no list and nothing beside it.
        if self.no_project && !self.load_failed {
            let empty = empties::no_project(bardo, Destination::World, Text::WorldNoProject);
            parts.content = vec![empties::page(empty, cx)];
            return layout::screen(parts, cx);
        }
        parts.collection = Some(collection);
        let mut inspector = match form {
            // What it is, then its pictures and its poses.
            Some((form, bar)) => {
                let pictures = form.groups.len();
                Inspector::of_form(form, body, Some(bar))
                    .leading_with(leads)
                    .second_from(pictures)
            }
            None => Inspector::new(Vec::new()),
        };
        inspector.scroll = Some(self.form_scroll.clone());
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod form_tests;
