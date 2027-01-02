//! Products screen: the products to advertise as a collection, and the
//! brief, the images and the logo of the picked one as its inspector.
//! Pictures are imported through the system's file dialog once the user
//! confirms they may use them; nothing on this screen is paid. Rules and
//! storage live in `bardo_app`; this file maps the form to a
//! `ProductDraft` and results back to the screen.

use crate::empties;
use crate::icons;
use crate::kit::TextRoles as _;
use crate::leaving::{self, Leaving, RecordForm};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use bardo_app::bardo_domain::{
    ImageFormat, LibraryItem, LibraryKind, MAX_PRODUCT_IMAGES, Product, ProductBrief, ProductDraft,
    ProductFieldError, ProductId, ProductImage, ProductImageError, ProductImageId,
    ProductImageKind, ProductKind, ProductLogo, ProductOwnership, ProductPicture, ProjectId,
    Sharing, split_facts,
};
use bardo_app::{
    Bardo, Control, Destination, LibraryUse, MainSave, ProductError, SaveBar, SaveBlock, Text,
    TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, Image, ObjectFit,
    PathPromptOptions, ScrollHandle, SharedString, Subscription, Task, Window, div, img,
};

use crate::ad_angles::{AnglesSection, OpenProject};
use crate::kit::{self, Tone};
use crate::library::{self, Began, BringForm, LibraryScope, ShowGlobal};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Form, FormField, FormGroup, FormHeading,
    Header, Inspector, More, MoreItem, ScreenParts, Tile,
};
use crate::product_concept::ConceptSection;
use crate::product_cutout::{CutoutChanged, CutoutPanel};
use crate::product_sheet::SheetSection;
use crate::sharing::{self, ImportPanel, SharingEvent, SharingPanel};
use crate::shell::tr;
use crate::{guide, layout};

/// Field errors each control shows, and clears once the user edits it.
const NAME_ERRORS: &[ProductFieldError] = &[
    ProductFieldError::NameRequired,
    ProductFieldError::NameTooLong,
];
const DESCRIPTION_ERRORS: &[ProductFieldError] = &[
    ProductFieldError::DescriptionRequired,
    ProductFieldError::DescriptionTooLong,
];
const AUDIENCE_ERRORS: &[ProductFieldError] = &[ProductFieldError::AudienceTooLong];
const FACTS_ERRORS: &[ProductFieldError] = &[
    ProductFieldError::FactTooLong,
    ProductFieldError::TooManyFacts,
];
const OFFER_ERRORS: &[ProductFieldError] = &[ProductFieldError::OfferTooLong];
const LINK_ERRORS: &[ProductFieldError] = &[
    ProductFieldError::LinkInvalid,
    ProductFieldError::LinkTooLong,
];
const CALL_TO_ACTION_ERRORS: &[ProductFieldError] = &[ProductFieldError::CallToActionTooLong];
const MUST_SAY_ERRORS: &[ProductFieldError] = &[ProductFieldError::MustSayTooLong];
const NEVER_SAY_ERRORS: &[ProductFieldError] = &[ProductFieldError::NeverSayTooLong];

/// The side of an image's thumbnail.
const THUMBNAIL: f32 = 132.;

/// What the form footer says after the last action.
enum Notice {
    Saved,
    Duplicated(String),
    Archived,
    Restored,
    Deleted(String),
    /// Brought into the open project: the copy's name and the project's.
    Brought(String, String),
    Error(Text),
}

/// What the pictures section says after the last action.
#[derive(Clone, Copy)]
enum PictureNotice {
    ImageAdded,
    ImageRemoved,
    LogoAdded,
    LogoRemoved,
    /// The action failed, and, for a refused picture, why.
    Error(Text, Option<ProductImageError>),
}

/// Which picture the rights card is about to import.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Importing {
    Image,
    Logo,
}

/// The picture the user is asked whether to remove.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Removing {
    Image(ProductImageId),
    Logo,
}

/// A picture ready to show: decoded once.
fn decoded(picture: &ProductPicture) -> Arc<Image> {
    let format = match picture.format() {
        ImageFormat::Png => gpui_kit::ImageFormat::Png,
        ImageFormat::Jpeg => gpui_kit::ImageFormat::Jpeg,
        ImageFormat::Webp => gpui_kit::ImageFormat::Webp,
    };
    Arc::new(Image::from_bytes(format, picture.bytes().to_vec()))
}

/// What the form shows of the product.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Brief,
    Sheet,
    Angles,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Brief, Tab::Sheet, Tab::Angles];

    fn label(self) -> Text {
        match self {
            Tab::Brief => Text::ProductTabBrief,
            Tab::Sheet => Text::ProductTabSheet,
            Tab::Angles => Text::ProductTabAngles,
        }
    }
}

struct ShownImage {
    image: ProductImage,
    picture: Arc<Image>,
    /// Its cutout (#300), under it.
    cutout: Entity<CutoutPanel>,
    _cutout: [Subscription; 3],
}

struct ShownLogo {
    logo: ProductLogo,
    picture: Arc<Image>,
}

impl EventEmitter<OpenProject> for ProductsScreen {}
impl EventEmitter<ShowGlobal> for ProductsScreen {}

pub struct ProductsScreen {
    /// The list's focus: the arrows open another record.
    list_keys: FocusHandle,
    /// The record asked for while this one has words not saved.
    leaving: Leaving<Self>,
    bardo: Entity<Bardo>,
    /// The open project's products, or the global library's.
    scope: LibraryScope,
    /// Whose products the list shows and new ones go to (`None`: the
    /// global library), read when the screen reloads.
    owner: Option<ProjectId>,
    /// A project scope with no project open.
    no_project: bool,
    /// *Bring into the project* in progress for the edited product.
    bring: Option<BringForm>,
    /// The uses of the edited global product, to confirm before the save
    /// goes through.
    confirm: Option<Vec<LibraryUse>>,
    products: Vec<Product>,
    load_failed: bool,
    show_archived: bool,
    /// Scrolls the form, so a tour can bring its parts into view.
    form_scroll: ScrollHandle,
    /// The product being edited; `None` while creating a new one.
    editing: Option<ProductId>,
    tab: Tab,
    /// The Sheet tab, which reads and edits the product's sheet itself.
    sheet: Entity<SheetSection>,
    /// The Sheet tab is not showing the edited product as it is stored
    /// (or not yet): the next frame that shows the tab reads it.
    sheet_pending: bool,
    /// The Ad angles tab, which reads and reviews the product's angles
    /// itself.
    angles: Entity<AnglesSection>,
    /// As `sheet_pending`, for the Ad angles tab.
    angles_pending: bool,
    /// The concept image of an idea (#280), under the images; it reads
    /// with them.
    concept: Entity<ConceptSection>,
    name: Entity<InputState>,
    kind: ProductKind,
    description: Entity<TextareaState>,
    audience: Entity<TextareaState>,
    facts: Entity<TextareaState>,
    offer: Entity<InputState>,
    link: Entity<InputState>,
    call_to_action: Entity<InputState>,
    ownership: ProductOwnership,
    must_say: Entity<TextareaState>,
    never_say: Entity<TextareaState>,
    /// The saved brief the form was filled from; `None` for a new product.
    filled: Option<ProductBrief>,
    field_errors: Vec<ProductFieldError>,
    notice: Option<Notice>,
    /// Asking whether to delete the edited product.
    confirm_delete: bool,
    images: Vec<ShownImage>,
    logo: Option<ShownLogo>,
    pictures_failed: bool,
    /// The pictures on show are not the edited product's (or not yet
    /// read): the next frame reads them, so they are read only while the
    /// screen shows.
    pictures_pending: bool,
    /// Asking whether to remove a picture.
    confirm_remove: Option<Removing>,
    /// The rights card, and whether its box is ticked.
    importing: Option<(Importing, bool)>,
    /// A file dialog that is open.
    dialog: Option<Task<()>>,
    picture_notice: Option<PictureNotice>,
    /// The edited product's sharing, below its actions.
    sharing: Entity<SharingPanel>,
    /// *Import from another project* and *Open item file…*.
    import: Entity<ImportPanel>,
    /// How the listed products take part in sharing, for their tags.
    shared: HashMap<LibraryItem, Sharing>,
    _subscriptions: Vec<Subscription>,
}

impl ProductsScreen {
    /// Two fields of the form.
    #[cfg(test)]
    pub(crate) fn fields_for_tests(&self) -> (Entity<InputState>, Entity<TextareaState>) {
        (self.name.clone(), self.audience.clone())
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
        let description = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10));
        let audience = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
        let facts = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 14));
        let offer = cx.new(|cx| InputState::new(window, cx));
        let link = cx.new(|cx| InputState::new(window, cx));
        let call_to_action = cx.new(|cx| InputState::new(window, cx));
        let must_say = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let never_say = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));

        let subscriptions = vec![
            cx.subscribe(&name, |this, _, event, cx| {
                this.edited(NAME_ERRORS, event, cx)
            }),
            cx.subscribe(&description, |this, _, event, cx| {
                this.edited(DESCRIPTION_ERRORS, event, cx)
            }),
            cx.subscribe(&audience, |this, _, event, cx| {
                this.edited(AUDIENCE_ERRORS, event, cx)
            }),
            cx.subscribe(&facts, |this, _, event, cx| {
                this.edited(FACTS_ERRORS, event, cx)
            }),
            cx.subscribe(&offer, |this, _, event, cx| {
                this.edited(OFFER_ERRORS, event, cx)
            }),
            cx.subscribe(&link, |this, _, event, cx| {
                this.edited(LINK_ERRORS, event, cx)
            }),
            cx.subscribe(&call_to_action, |this, _, event, cx| {
                this.edited(CALL_TO_ACTION_ERRORS, event, cx)
            }),
            cx.subscribe(&must_say, |this, _, event, cx| {
                this.edited(MUST_SAY_ERRORS, event, cx)
            }),
            cx.subscribe(&never_say, |this, _, event, cx| {
                this.edited(NEVER_SAY_ERRORS, event, cx)
            }),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
        ];

        let form_scroll = ScrollHandle::new();
        let sheet = cx.new(|cx| SheetSection::new(bardo.clone(), form_scroll.clone(), window, cx));
        let concept = cx.new(|cx| ConceptSection::new(bardo.clone(), cx));
        let angles =
            cx.new(|cx| AnglesSection::new(bardo.clone(), form_scroll.clone(), window, cx));
        let mut subscriptions = subscriptions;
        subscriptions.push(cx.observe(&concept, |this, concept, cx| {
            // The drawing that kept the product from being deleted ended.
            if matches!(this.notice, Some(Notice::Error(Text::ConceptBusy)))
                && !concept.read(cx).is_drawing()
            {
                this.notice = None;
                cx.notify();
            }
        }));
        let sharing = cx.new(|_| SharingPanel::new(bardo.clone(), "product-sharing").in_menu());
        let import = cx.new(|_| {
            ImportPanel::new(bardo.clone(), "product-import", LibraryKind::Product).in_menu()
        });
        subscriptions.push(
            cx.subscribe_in(&sharing, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
        );
        subscriptions.push(cx.subscribe(&sheet, |this, _, _: &Began, cx| this.quiet(cx)));
        subscriptions.push(cx.subscribe(&concept, |this, _, _: &Began, cx| this.quiet(cx)));
        subscriptions.push(
            cx.subscribe_in(&import, window, |this, _, event, window, cx| {
                this.shared_changed(*event, window, cx)
            }),
        );
        // An angle's ad project opens on the Projects screen.
        subscriptions.push(cx.subscribe(&angles, |_, _, event: &OpenProject, cx| {
            cx.emit(OpenProject {
                video: event.video,
                opens: event.opens,
            })
        }));

        let mut screen = Self {
            list_keys: crate::parts::list_focus(cx),
            leaving: Leaving::new(cx),
            bardo,
            scope,
            owner: None,
            no_project: false,
            bring: None,
            confirm: None,
            products: Vec::new(),
            load_failed: false,
            show_archived: false,
            form_scroll,
            editing: None,
            tab: Tab::Brief,
            sheet,
            sheet_pending: true,
            angles,
            angles_pending: true,
            concept,
            name,
            kind: ProductKind::default(),
            description,
            audience,
            facts,
            offer,
            link,
            call_to_action,
            ownership: ProductOwnership::default(),
            must_say,
            never_say,
            filled: None,
            field_errors: Vec::new(),
            notice: None,
            confirm_delete: false,
            images: Vec::new(),
            logo: None,
            pictures_failed: false,
            pictures_pending: false,
            confirm_remove: None,
            importing: None,
            dialog: None,
            picture_notice: None,
            sharing,
            import,
            shared: HashMap::new(),
            _subscriptions: subscriptions,
        };
        screen.reload_list(cx);
        screen.relabel(window, cx);
        // Open on the first product, so the screen shows a filled form.
        if let Some(first) = screen.first_listed() {
            screen.edit(first, window, cx);
        }
        screen
    }

    /// Re-reads the products: a restored backup or an imported settings
    /// file may have changed them.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.owner;
        // A new one typed with no project open is about none of them: it
        // stays when a first project opens by itself.
        let typed = self.no_project && self.editing.is_none() && self.unsaved(cx);
        self.reload_list(cx);
        self.sheet_pending = true;
        self.angles_pending = true;
        if self.owner != before && !typed {
            // Another project opened: its products show.
            match self.first_listed() {
                Some(first) => self.edit(first, window, cx),
                None => self.start_new(window, cx),
            }
        } else if let Some(id) = self.editing {
            let stored = self
                .products
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.brief.clone());
            match stored {
                // Changed elsewhere: show it, under what the user typed.
                Some(stored) if self.filled.as_ref() != Some(&stored) && !self.dirty(cx) => {
                    self.edit(id, window, cx)
                }
                Some(stored) => {
                    self.catch_up(stored, window, cx);
                    self.pictures_pending = true;
                }
                None => self.start_new(window, cx),
            }
        }
        cx.notify();
    }

    /// The product on the form as it is stored now.
    fn stored(&self, cx: &App) -> Option<ProductBrief> {
        let id = self.editing?;
        let all = self.bardo.read(cx).library_products(self.owner).ok()?;
        all.into_iter().find(|it| it.id == id).map(|it| it.brief)
    }

    /// Takes in what changed elsewhere since the form was filled, under what
    /// was typed here: a save writes the whole form (#1008).
    fn catch_up(&mut self, stored: ProductBrief, window: &mut Window, cx: &mut Context<Self>) {
        let Some(filled) = self.filled.as_ref().filter(|filled| **filled != stored) else {
            return;
        };
        let now = ProductDraft::from(&stored);
        let draft = (self.draft(cx)).typed_over(&ProductDraft::from(filled), &now);
        self.field_errors.clear();
        self.confirm = None;
        self.bring = None;
        self.fill(&draft, window, cx);
        let shown = (self.editing).map(|id| (LibraryItem::Product(id), stored.name().to_owned()));
        self.sharing
            .update(cx, |sharing, cx| sharing.show(shown, cx));
        self.filled = Some(stored);
    }

    /// Whether the form differs from the saved brief it was filled from.
    fn dirty(&self, cx: &App) -> bool {
        match (&self.filled, ProductBrief::validate(self.draft(cx))) {
            (Some(filled), Ok(now)) => *filled != now,
            _ => true,
        }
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
            SharingEvent::Show(LibraryItem::Product(id)) => {
                self.reload_list(cx);
                let name = self.named(id);
                let import = self.import.clone();
                sharing::open_brought(self, id, name, &import, window, cx);
            }
            SharingEvent::Show(_) => self.reload(window, cx),
        }
    }

    fn reload_list(&mut self, cx: &mut Context<Self>) {
        let (owner, no_project) = self.scope.owner(self.bardo.read(cx));
        self.owner = owner;
        self.no_project = no_project;
        let project_scope = self.scope == LibraryScope::Project;
        self.import
            .update(cx, |import, cx| import.set_owner(owner, project_scope, cx));
        self.shared = sharing::sharing_map(self.bardo.read(cx), owner, LibraryKind::Product);
        self.sharing.update(cx, |sharing, cx| sharing.refresh(cx));
        if no_project {
            self.products.clear();
            self.load_failed = false;
            return;
        }
        match self.bardo.read(cx).library_products(owner) {
            Ok(products) => {
                self.products = products;
                self.load_failed = false;
            }
            Err(_) => self.load_failed = true,
        }
    }

    /// The products the list shows: archived ones only when asked for,
    /// and always the one being edited.
    fn listed(&self) -> impl Iterator<Item = &Product> {
        self.products
            .iter()
            .filter(|p| self.show_archived || !p.archived || self.editing == Some(p.id))
    }

    fn first_listed(&self) -> Option<ProductId> {
        self.listed().next().map(|p| p.id)
    }

    fn archived_count(&self) -> usize {
        self.products.iter().filter(|p| p.archived).count()
    }

    /// Reads the edited product's pictures. Pictures already on show
    /// keep their decoding; the ones that left free theirs.
    fn load_pictures(&mut self, cx: &mut Context<Self>) {
        self.pictures_pending = false;
        let editing = self.editing;
        self.concept
            .update(cx, |concept, cx| concept.show(editing, cx));
        let mut kept: Vec<ShownImage> = std::mem::take(&mut self.images);
        let old_logo = self.logo.take();
        let read = self.editing.map(|id| {
            let bardo = self.bardo.read(cx);
            (id, bardo.product_images(id), bardo.product_logo(id))
        });
        self.pictures_failed = false;
        match read {
            Some((product, Ok(images), Ok(logo))) => {
                self.images = images
                    .into_iter()
                    .map(
                        |image| match kept.iter().position(|s| s.image.id == image.id) {
                            Some(ix) => {
                                let mut shown = kept.swap_remove(ix);
                                shown.image = image;
                                let cut_out = shown.image.cut_out();
                                shown
                                    .cutout
                                    .update(cx, |panel, cx| panel.follow(cut_out, cx));
                                shown
                            }
                            None => {
                                let bardo = self.bardo.clone();
                                let id = image.id;
                                let cutout = cx.new(|cx| CutoutPanel::new(bardo, product, id, cx));
                                ShownImage {
                                    picture: decoded(&image.picture),
                                    _cutout: [
                                        cx.subscribe(&cutout, |this, _, _: &Began, cx| {
                                            this.quiet(cx)
                                        }),
                                        // The choice is wider than the photo.
                                        cx.observe(&cutout, |_, _, cx| cx.notify()),
                                        cx.subscribe(&cutout, |this, _, _: &CutoutChanged, cx| {
                                            this.pictures_pending = true;
                                            cx.notify();
                                        }),
                                    ],
                                    cutout,
                                    image,
                                }
                            }
                        },
                    )
                    .collect();
                let mut old_logo = old_logo;
                self.logo = logo.map(|logo| match old_logo.take() {
                    Some(shown) if shown.logo == logo => shown,
                    other => {
                        old_logo = other;
                        ShownLogo {
                            picture: decoded(&logo.picture),
                            logo,
                        }
                    }
                });
                if let Some(shown) = old_logo {
                    shown.picture.remove_asset(cx);
                }
            }
            Some(_) => {
                self.pictures_failed = true;
                if let Some(shown) = old_logo {
                    shown.picture.remove_asset(cx);
                }
            }
            None => {
                if let Some(shown) = old_logo {
                    shown.picture.remove_asset(cx);
                }
            }
        }
        for shown in kept {
            shown.picture.remove_asset(cx);
        }
    }

    /// Any edit hides the "saved" notice, so it never describes unsaved
    /// edits, and drops a pending deletion.
    fn touched(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.notice, Some(Notice::Error(_)) | None) {
            self.notice = None;
        }
        sharing::hush_done(&self.sharing, &self.import, cx);
        self.confirm_delete = false;
        // A save's uses or a copy's name were asked about other text.
        self.confirm = None;
        self.bring = None;
        cx.notify();
    }

    fn edited(&mut self, fields: &[ProductFieldError], event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        self.field_errors.retain(|error| !fields.contains(error));
        self.touched(cx);
    }

    /// Placeholders follow the interface language.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let inputs = [
            (&self.name, Text::ProductNamePlaceholder),
            (&self.offer, Text::ProductOfferPlaceholder),
            (&self.link, Text::ProductLinkPlaceholder),
            (&self.call_to_action, Text::ProductCallToActionPlaceholder),
        ]
        .map(|(input, text)| (input.clone(), tr(bardo, text)));
        let areas = [
            (&self.description, Text::ProductDescriptionPlaceholder),
            (&self.audience, Text::ProductAudiencePlaceholder),
            (&self.facts, Text::ProductFactsPlaceholder),
            (&self.must_say, Text::ProductMustSayPlaceholder),
            (&self.never_say, Text::ProductNeverSayPlaceholder),
        ]
        .map(|(area, text)| (area.clone(), tr(bardo, text)));
        for (input, text) in inputs {
            input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
        }
        for (area, text) in areas {
            area.update(cx, |area, cx| area.set_placeholder(text, window, cx));
        }
        cx.notify();
    }

    fn fill(&mut self, draft: &ProductDraft, window: &mut Window, cx: &mut Context<Self>) {
        let inputs = [
            (&self.name, &draft.name),
            (&self.offer, &draft.offer),
            (&self.link, &draft.link),
            (&self.call_to_action, &draft.call_to_action),
        ];
        for (input, value) in inputs {
            let value = value.clone();
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        let areas = [
            (&self.description, &draft.description),
            (&self.audience, &draft.audience),
            (&self.facts, &draft.facts),
            (&self.must_say, &draft.must_say),
            (&self.never_say, &draft.never_say),
        ];
        for (area, value) in areas {
            let value = value.clone();
            area.update(cx, |area, cx| area.set_value(value, window, cx));
        }
        self.kind = draft.kind;
        self.ownership = draft.ownership;
    }

    fn draft(&self, cx: &App) -> ProductDraft {
        ProductDraft {
            name: self.name.read(cx).value().to_string(),
            kind: self.kind,
            description: self.description.read(cx).value().to_string(),
            audience: self.audience.read(cx).value().to_string(),
            facts: self.facts.read(cx).value().to_string(),
            offer: self.offer.read(cx).value().to_string(),
            link: self.link.read(cx).value().to_string(),
            call_to_action: self.call_to_action.read(cx).value().to_string(),
            ownership: self.ownership,
            must_say: self.must_say.read(cx).value().to_string(),
            never_say: self.never_say.read(cx).value().to_string(),
        }
    }

    fn reset_feedback(&mut self) {
        self.field_errors.clear();
        self.notice = None;
        self.bring = None;
        self.confirm = None;
        self.confirm_delete = false;
        self.importing = None;
        self.confirm_remove = None;
        self.picture_notice = None;
        // A file dialog still open was for the product on show before:
        // dropping it stops waiting for its answer.
        self.dialog = None;
    }

    /// The form of a new product, its name ready to type: what the header's
    /// *New* opens.
    fn begin_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
        self.name.update(cx, |name, cx| name.focus(window, cx));
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.form_scroll.set_offset(Default::default());
        // A product has a sheet only once it is saved.
        self.tab = Tab::Brief;
        self.sheet_pending = true;
        self.angles_pending = true;
        self.filled = None;
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
        self.fill(&ProductDraft::default(), window, cx);
        self.pictures_pending = true;
        self.sharing
            .update(cx, |sharing, cx| sharing.show(None, cx));
        cx.notify();
    }

    fn edit(&mut self, id: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(product) = self.products.iter().find(|p| p.id == id) else {
            return;
        };
        let draft = ProductDraft::from(&product.brief);
        let shown = (LibraryItem::Product(id), product.brief.name().to_owned());
        self.sharing
            .update(cx, |sharing, cx| sharing.show(Some(shown), cx));
        self.filled = Some(product.brief.clone());
        if self.editing.replace(id) != Some(id) {
            self.form_scroll.set_offset(Default::default());
        }
        self.sheet_pending = true;
        self.angles_pending = true;
        self.reset_feedback();
        self.import.update(cx, |import, cx| import.hush(cx));
        self.fill(&draft, window, cx);
        self.pictures_pending = true;
        cx.notify();
    }

    /// Saves the form; `false` when it could not be, with the reason on
    /// show.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.save_confirmed(false, window, cx)
    }

    /// Saves the form; `confirmed` says the user saw where the edited
    /// global product is used. `false` when it could not be saved, with
    /// the reason or the uses on show.
    fn save_confirmed(
        &mut self,
        confirmed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.quiet(cx);
        if !confirmed {
            self.leaving.forget();
        }
        if self.no_project && self.editing.is_none() {
            return false;
        }
        if let Some(stored) = self.stored(cx) {
            self.catch_up(stored, window, cx);
        }
        let draft = self.draft(cx);
        let bardo = self.bardo.read(cx);
        let result = match self.editing {
            Some(id) => bardo.update_product(id, draft, confirmed),
            None => bardo.create_product_in(self.owner, draft),
        };
        let saved = match result {
            Err(ProductError::UsedIn(uses)) => {
                self.field_errors.clear();
                self.notice = None;
                self.confirm = Some(uses);
                kit::show_question();
                false
            }
            Ok(saved) => {
                self.confirm = None;
                self.reload_list(cx);
                let created = self.editing.is_none();
                self.editing = Some(saved.id);
                // Facts added to the brief are on the sheet now.
                self.sheet_pending = true;
                self.angles_pending = true;
                // The pictures section stays as it is: saving the brief
                // says nothing about a picture being chosen.
                self.field_errors.clear();
                self.confirm_delete = false;
                // Show the normalized values (trimmed text, the link's
                // scheme, the facts one per line).
                self.fill(&ProductDraft::from(&saved.brief), window, cx);
                self.filled = Some(saved.brief);
                if created {
                    self.pictures_pending = true;
                }
                // A kind or a description saved changes whether a concept
                // image is offered and what drawing one costs.
                let editing = self.editing;
                self.concept
                    .update(cx, |concept, cx| concept.show(editing, cx));
                self.notice = Some(Notice::Saved);
                true
            }
            Err(error) => {
                self.show_error(&error);
                leaving::refused(self, window, cx);
                false
            }
        };
        cx.notify();
        saved
    }

    /// Opens `id` from elsewhere than its row, asking first where that
    /// would drop what was typed in another.
    fn come_to(&mut self, id: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.named(id);
        leaving::open(self, id, name, window, cx);
    }

    /// The name the list shows `id` under.
    fn named(&self, id: ProductId) -> SharedString {
        (self.products.iter().find(|it| it.id == id))
            .map(|it| SharedString::from(it.brief.name().to_owned()))
            .unwrap_or_default()
    }

    /// Shows a product, as the Global library's tab does for one just
    /// created there from a project entry (#411).
    pub fn show(&mut self, id: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        self.come_to(id, window, cx);
    }

    /// Shows a global product on its *Ad angles* tab, picked in *New ad…*
    /// on Videos (ADR-0064): its first audience, or the new audience form
    /// when it has none.
    pub fn show_ad_angles(&mut self, id: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_list(cx);
        let Some(product) = self.products.iter().find(|p| p.id == id) else {
            return;
        };
        let name = SharedString::from(product.brief.name().to_owned());
        let go = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.edit(id, window, cx);
            this.tab = Tab::Angles;
            this.angles_pending = false;
            this.angles
                .update(cx, |angles, cx| angles.show_new_ad(id, window, cx));
            cx.notify();
        };
        leaving::ask(self, Some(name), go, window, cx);
    }

    /// With no project open, saves the new product the form holds in the
    /// global library instead, so nothing typed is lost, and asks for it
    /// on the Global library's tab (#411).
    fn create_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.no_project && self.editing.is_none()) {
            return;
        }
        let draft = self.draft(cx);
        match self.bardo.read(cx).create_product_in(None, draft) {
            Ok(saved) => {
                self.start_new(window, cx);
                cx.emit(ShowGlobal(LibraryItem::Product(saved.id)));
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        // The copy is of what the form shows: edits not yet saved are
        // saved first, and a form that cannot be saved is not copied.
        if self.dirty(cx) && !self.save(window, cx) {
            return;
        }
        // On a project's entry a global product's copy is the project's
        // own, so it shows in this list.
        match self.bardo.read(cx).duplicate_product_into(id, self.owner) {
            Ok(copy) => {
                self.reload_list(cx);
                self.edit(copy.id, window, cx);
                self.notice = Some(Notice::Duplicated(copy.brief.name().to_owned()));
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    fn set_archived(&mut self, archived: bool, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(id) = self.editing else {
            return;
        };
        match self.bardo.read(cx).set_product_archived(id, archived) {
            Ok(_) => {
                self.reload_list(cx);
                // An archived product takes no new angles.
                self.angles_pending = true;
                self.confirm_delete = false;
                self.notice = Some(if archived {
                    Notice::Archived
                } else {
                    Notice::Restored
                });
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else {
            return;
        };
        let name = self
            .products
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.brief.name().to_owned())
            .unwrap_or_default();
        match self.bardo.read(cx).delete_product(id) {
            Ok(()) => {
                self.reload_list(cx);
                match self.first_listed() {
                    Some(next) => self.edit(next, window, cx),
                    None => self.start_new(window, cx),
                }
                self.notice = Some(Notice::Deleted(name));
            }
            Err(error) => self.show_error(&error),
        }
        cx.notify();
    }

    /// Opens *Bring into the project* for the edited global product.
    fn start_bring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(product) = self.edited_product() else {
            return;
        };
        let name = product.brief.name().to_owned();
        self.confirm = None;
        self.notice = None;
        self.bring = Some(BringForm::new(&name, window, cx));
        cx.notify();
    }

    /// Copies the edited global product into the open project under the
    /// typed name; a taken name comes back with a suggestion in the field.
    fn bring_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(id), Some(form)) = (self.editing, &self.bring) else {
            return;
        };
        let Some((project, project_name)) = library::open_project(self.bardo.read(cx)) else {
            return;
        };
        let name = form.typed(cx);
        // Edits not yet saved go to the copy, never to the global one.
        let draft = self.dirty(cx).then(|| self.draft(cx));
        let bardo = self.bardo.read(cx);
        let result = bardo
            .bring_product_into_project(id, project, Some(&name))
            .and_then(|copy| match draft {
                Some(draft) => bardo.update_product(
                    copy.id,
                    ProductDraft {
                        name: copy.brief.name().to_owned(),
                        ..draft
                    },
                    true,
                ),
                None => Ok(copy),
            });
        match result {
            Ok(copy) => {
                self.reload_list(cx);
                let shown = self.products.iter().any(|product| product.id == copy.id);
                // Off the project's list, the form goes back to the global
                // product as saved: its edits went to the copy.
                self.edit(if shown { copy.id } else { id }, window, cx);
                self.bring = None;
                self.notice = Some(Notice::Brought(copy.brief.name().to_owned(), project_name));
            }
            Err(ProductError::NameClash { suggestion }) => {
                if let Some(form) = &mut self.bring {
                    form.error = Some(Text::LibraryNameClash);
                    form.name
                        .update(cx, |input, cx| input.set_value(suggestion, window, cx));
                }
            }
            Err(error) => {
                if let Some(form) = &mut self.bring {
                    form.error = error.form_message().or(Some(Text::ProductNotSaved));
                }
            }
        }
        cx.notify();
    }

    /// The product being edited, as listed.
    fn edited_product(&self) -> Option<&Product> {
        let id = self.editing?;
        self.products.iter().find(|product| product.id == id)
    }

    fn show_error(&mut self, error: &ProductError) {
        self.field_errors = error.field_errors().to_vec();
        self.notice = error.form_message().map(Notice::Error);
        self.confirm_delete = false;
    }

    fn picture_failed(&mut self, error: &ProductError) {
        self.picture_notice = error
            .form_message()
            .map(|text| PictureNotice::Error(text, error.image_reason()));
    }

    /// Asks for the picture the rights card is about, then imports it.
    fn choose_picture(&mut self, cx: &mut Context<Self>) {
        self.quiet(cx);
        let (Some(product), Some((target, confirmed))) = (self.editing, self.importing) else {
            return;
        };
        let prompt = match target {
            Importing::Image => Text::ProductImageDialog,
            Importing::Logo => Text::ProductLogoDialog,
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), prompt)),
        });
        self.picture_notice = None;
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                // Only for the product and the ticked card it was opened
                // from: the user may have unticked or closed it meanwhile.
                if this.editing != Some(product) || this.importing != Some((target, true)) {
                    cx.notify();
                    return;
                }
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            let bardo = this.bardo.read(cx);
                            let result = match target {
                                Importing::Image => bardo
                                    .import_product_image(product, path, confirmed)
                                    .map(|_| PictureNotice::ImageAdded),
                                Importing::Logo => bardo
                                    .import_product_logo(product, path, confirmed)
                                    .map(|_| PictureNotice::LogoAdded),
                            };
                            match result {
                                Ok(notice) => {
                                    this.importing = None;
                                    this.picture_notice = Some(notice);
                                }
                                Err(error) => this.picture_failed(&error),
                            }
                            this.pictures_pending = true;
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => {
                        this.picture_notice =
                            Some(PictureNotice::Error(Text::FileDialogFailed, None))
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn set_image_kind(
        &mut self,
        image: ProductImageId,
        kind: ProductImageKind,
        cx: &mut Context<Self>,
    ) {
        let Some(product) = self.editing else {
            return;
        };
        match self
            .bardo
            .read(cx)
            .set_product_image_kind(product, image, kind)
        {
            Ok(()) => {
                self.picture_notice = None;
                if let Some(shown) = self.images.iter_mut().find(|s| s.image.id == image) {
                    shown.image.kind = kind;
                    shown.cutout.update(cx, |panel, cx| panel.reread(cx));
                }
            }
            Err(error) => {
                self.picture_failed(&error);
                self.pictures_pending = true;
            }
        }
        cx.notify();
    }

    fn remove_image(&mut self, image: ProductImageId, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(product) = self.editing else {
            return;
        };
        self.confirm_remove = None;
        match self.bardo.read(cx).remove_product_image(product, image) {
            Ok(()) => self.picture_notice = Some(PictureNotice::ImageRemoved),
            Err(error) => self.picture_failed(&error),
        }
        self.pictures_pending = true;
        cx.notify();
    }

    fn remove_logo(&mut self, cx: &mut Context<Self>) {
        self.quiet(cx);
        let Some(product) = self.editing else {
            return;
        };
        self.confirm_remove = None;
        match self.bardo.read(cx).remove_product_logo(product) {
            Ok(()) => self.picture_notice = Some(PictureNotice::LogoRemoved),
            Err(error) => self.picture_failed(&error),
        }
        self.pictures_pending = true;
        cx.notify();
    }

    /// Whether there are products to show: the screen offers its tour
    /// only then.
    pub fn has_content(&self) -> bool {
        !self.load_failed && !self.products.is_empty()
    }

    fn collection(&self, cx: &mut Context<Self>) -> Collection {
        let mut collection = Collection::new(CollectionKind::List, "product-list");
        let bardo = self.bardo.read(cx);
        let tiles: Vec<Tile> = self
            .listed()
            .enumerate()
            .map(|(ix, product)| {
                let id = product.id;
                let named = SharedString::from(product.brief.name().to_owned());
                let mut tile = Tile::new(
                    ("product", ix),
                    Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        leaving::open(this, id, named.clone(), window, cx)
                    })),
                );
                tile.selected = self.editing == Some(id);
                tile.title = Some(SharedString::from(product.brief.name().to_owned()));
                let kind = tr(bardo, Text::ProductKindName(product.brief.kind()));
                // The archived tag takes the chip's place: the words say it
                // then, as editing a global product changes it everywhere.
                let global = self.scope == LibraryScope::Project && product.is_global();
                tile.text = Some(if global && product.archived {
                    SharedString::from(library::with_global(bardo, &kind))
                } else {
                    kind
                });
                tile.status = if product.archived {
                    Some(
                        kit::chip(Tone::Neutral, tr(bardo, Text::ProductArchivedTag), cx)
                            .into_any_element(),
                    )
                } else {
                    global.then(|| library::global_tag(bardo, cx)).or_else(|| {
                        let shared = self.shared.get(&LibraryItem::Product(product.id))?;
                        sharing::sharing_tag(bardo, shared, cx)
                    })
                };
                tile
            })
            .collect();
        collection.empty = Some(if self.load_failed {
            kit::notice(Tone::Danger, tr(bardo, Text::ProductsNotLoaded), cx).into_any_element()
        } else {
            let empty = if self.no_project {
                empties::no_project(bardo, Destination::Products, Text::LibraryNoProject)
            } else {
                EmptyState::new(
                    icons::destination(Destination::Products),
                    tr(bardo, Text::ProductsEmpty),
                )
                .why(tr(bardo, Text::ProductsEmptyWhy))
            };
            kit::empty_state(empty, cx).into_any_element()
        });
        if !self.load_failed {
            collection.tiles = tiles;
        }
        collection.open_by_key(&self.list_keys, self.bardo.read(cx));
        collection
    }

    /// The card that asks the user to confirm they may use the picture
    /// before choosing its file.
    fn render_rights(
        &self,
        target: Importing,
        confirmed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let choose = match target {
            Importing::Image => Text::ProductChooseImage,
            Importing::Logo => Text::ProductChooseLogo,
        };
        kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(theme.warning)
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .child(tr(bardo, Text::ProductRightsTitle)),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::ProductRightsHint)),
            )
            .child(
                kit::checkbox(
                    "product-rights-confirm",
                    tr(bardo, Text::ProductRightsConfirm),
                    confirmed,
                )
                .min_w_0()
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    if let Some((_, confirmed)) = this.importing.as_mut() {
                        *confirmed = *checked;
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
                            "choose-product-picture",
                            tr(bardo, choose),
                            kit::Rank::Secondary,
                        )
                        .disabled(!confirmed || self.dialog.is_some())
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.choose_picture(cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "cancel-product-picture",
                            tr(bardo, Text::ProductCancel),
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

    fn thumbnail(picture: &Arc<Image>, cx: &App) -> AnyElement {
        div()
            .flex_none()
            .size(kit::fixed(THUMBNAIL))
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                img(picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    }

    /// Asks before a picture and its confirmation go: that cannot be
    /// undone.
    fn render_remove_ask(
        &self,
        id: (&'static str, usize),
        ask: Text,
        remove: Text,
        on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_1()
            .child(div().text_caption().child(tr(bardo, ask)))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        kit::button(
                            (SharedString::from(format!("confirm-remove-{}", id.0)), id.1),
                            tr(bardo, remove),
                            kit::Rank::Danger,
                        )
                        .on_click(on_remove),
                    )
                    .child(
                        kit::button(
                            (SharedString::from(format!("cancel-remove-{}", id.0)), id.1),
                            tr(bardo, Text::ProductCancel),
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
    }

    fn render_image(&self, ix: usize, shown: &ShownImage, cx: &mut Context<Self>) -> AnyElement {
        let image = &shown.image;
        let id = image.id;
        let remove = if self.confirm_remove == Some(Removing::Image(id)) {
            let on_remove =
                cx.listener(move |this, _: &ClickEvent, _, cx| this.remove_image(id, cx));
            self.render_remove_ask(
                ("product-image", ix),
                Text::ProductImageRemoveAsk,
                Text::RemoveProductImage,
                on_remove,
                cx,
            )
        } else {
            let label = tr(self.bardo.read(cx), Text::RemoveProductImage);
            h_flex()
                .child(
                    kit::button(("remove-product-image", ix), label, kit::Rank::Secondary)
                        .disabled(self.sharing.read(cx).is_linked())
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.confirm_remove = Some(Removing::Image(id));
                            cx.notify();
                        })),
                )
                .into_any_element()
        };
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let kinds = kit::segmented(
            format!("product-image-kind-{}", ix),
            ProductImageKind::ALL.map(|kind| {
                kit::Segment::from(tr(bardo, Text::ProductImageKindName(kind)))
                    .disabled(self.sharing.read(cx).is_linked())
            }),
            ProductImageKind::ALL
                .into_iter()
                .position(|kind| kind == image.kind),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(kind) = ProductImageKind::ALL.get(*picked) {
                    this.set_image_kind(id, *kind, cx);
                }
            }),
            cx,
        );
        let size = bardo.text_with(
            Text::ProductImageSize,
            &[
                ("width", &image.picture.width().to_string()),
                ("height", &image.picture.height().to_string()),
            ],
        );
        let confirmed = bardo.text_with(
            Text::ProductRightsConfirmedAt,
            &[("when", &bardo.product_time_text(image.confirmed_at))],
        );
        kit::about(
            v_flex(),
            ("product-image", ix),
            format!("{} {}", bardo.text(Text::ProductPicturesTitle), ix + 1),
        )
        .when_else(
            shown.cutout.read(cx).is_choosing(),
            |tile| tile.w_full().max_w(kit::scaled(552.)),
            |tile| tile.w(kit::fixed(THUMBNAIL + 24.)),
        )
        .gap_1()
        .child(Self::thumbnail(&shown.picture, cx))
        .child(h_flex().child(kinds))
        .when(image.cut_out(), |col| {
            col.child(h_flex().child(kit::chip(
                Tone::Info,
                tr(bardo, Text::ProductImageCutOut),
                cx,
            )))
        })
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(size)),
        )
        .child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(confirmed)),
        )
        .child(shown.cutout.clone())
        .child(div().pt_2().child(remove))
        .into_any_element()
    }

    fn render_picture_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let (tone, text, reason) = match self.picture_notice? {
            PictureNotice::ImageAdded => (Tone::Success, Text::ProductImageAdded, None),
            PictureNotice::ImageRemoved => (Tone::Neutral, Text::ProductImageRemoved, None),
            PictureNotice::LogoAdded => (Tone::Success, Text::ProductLogoAdded, None),
            PictureNotice::LogoRemoved => (Tone::Neutral, Text::ProductLogoRemoved, None),
            PictureNotice::Error(text, reason) => (Tone::Danger, text, reason),
        };
        let reason = reason.map(|reason| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(bardo.product_image_reason(reason)))
        });
        Some(
            v_flex()
                .gap(kit::scaled(2.))
                .child(kit::said(tone, text, bardo, cx))
                .children(reason)
                .into_any_element(),
        )
    }

    fn render_images(&self, cx: &mut Context<Self>) -> AnyElement {
        // What the first cut downloads is said once.
        let mut told = false;
        for shown in &self.images {
            let offers = shown.cutout.read(cx).offers();
            shown
                .cutout
                .update(cx, |panel, cx| panel.tell_download(offers && !told, cx));
            told |= offers;
        }
        let tiles: Vec<AnyElement> = self
            .images
            .iter()
            .enumerate()
            .map(|(ix, shown)| self.render_image(ix, shown, cx))
            .collect();
        let rights = match self.importing {
            Some((Importing::Image, confirmed)) => {
                Some(self.render_rights(Importing::Image, confirmed, cx))
            }
            _ => None,
        };
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let full = self.images.len() >= MAX_PRODUCT_IMAGES;
        let count = bardo.text_with(
            Text::ProductImageCount,
            &[("n", &self.images.len().to_string())],
        );
        v_flex()
            .gap_2()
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
                            .child(SharedString::from(count)),
                    )
                    .child(guide::info(
                        bardo,
                        "product-image-kind-info",
                        tr(bardo, Text::ProductImageKindHint),
                        guide::refs::PRODUCTS_PICTURES,
                    )),
            )
            .map(|col| {
                if tiles.is_empty() {
                    col.child(
                        div()
                            .text_body()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::ProductImagesNone)),
                    )
                } else {
                    col.child(h_flex().flex_wrap().items_start().gap_4().children(tiles))
                }
            })
            .map(|col| match rights {
                Some(rights) => col.child(rights),
                None => col.child(
                    h_flex().child(
                        kit::button(
                            "add-product-image",
                            tr(bardo, Text::AddProductImage),
                            kit::Rank::Secondary,
                        )
                        .disabled(
                            full || self.dialog.is_some() || self.sharing.read(cx).is_linked(),
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.importing = Some((Importing::Image, false));
                                this.picture_notice = None;
                                cx.notify();
                            },
                        )),
                    ),
                ),
            })
            .into_any_element()
    }

    fn render_logo(&self, cx: &mut Context<Self>) -> AnyElement {
        let rights = match self.importing {
            Some((Importing::Logo, confirmed)) => {
                Some(self.render_rights(Importing::Logo, confirmed, cx))
            }
            _ => None,
        };
        let remove_ask = (self.confirm_remove == Some(Removing::Logo)).then(|| {
            self.render_remove_ask(
                ("product-logo", 0),
                Text::ProductLogoRemoveAsk,
                Text::RemoveProductLogo,
                cx.listener(|this, _: &ClickEvent, _, cx| this.remove_logo(cx)),
                cx,
            )
        });
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let current = match &self.logo {
            Some(shown) => {
                let confirmed = bardo.text_with(
                    Text::ProductRightsConfirmedAt,
                    &[("when", &bardo.product_time_text(shown.logo.confirmed_at))],
                );
                let size = bardo.text_with(
                    Text::ProductImageSize,
                    &[
                        ("width", &shown.logo.picture.width().to_string()),
                        ("height", &shown.logo.picture.height().to_string()),
                    ],
                );
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(Self::thumbnail(&shown.picture, cx))
                    .child(
                        v_flex()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(size)),
                            )
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(confirmed)),
                            ),
                    )
                    .into_any_element()
            }
            None => div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::ProductLogoNone))
                .into_any_element(),
        };
        let add = if self.logo.is_some() {
            Text::ReplaceProductLogo
        } else {
            Text::AddProductLogo
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ProductLogoTitle)),
                    )
                    .child(guide::info(
                        bardo,
                        "product-logo-info",
                        tr(bardo, Text::ProductLogoHint),
                        guide::refs::PRODUCTS_LOGO,
                    )),
            )
            .child(current)
            .children(remove_ask)
            .map(|col| match rights {
                Some(rights) => col.child(rights),
                None => col.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            kit::button("add-product-logo", tr(bardo, add), kit::Rank::Secondary)
                                .disabled(
                                    self.dialog.is_some() || self.sharing.read(cx).is_linked(),
                                )
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.importing = Some((Importing::Logo, false));
                                    this.picture_notice = None;
                                    cx.notify();
                                })),
                        )
                        .when(self.logo.is_some(), |row| {
                            row.child(
                                kit::button(
                                    "remove-product-logo",
                                    tr(bardo, Text::RemoveProductLogo),
                                    kit::Rank::Quiet,
                                )
                                .disabled(
                                    self.confirm_remove == Some(Removing::Logo)
                                        || self.sharing.read(cx).is_linked(),
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.confirm_remove = Some(Removing::Logo);
                                        cx.notify();
                                    },
                                )),
                            )
                        }),
                ),
            })
            .into_any_element()
    }

    /// The images and the logo; a product not yet saved has none.
    fn render_pictures(&self, cx: &mut Context<Self>) -> AnyElement {
        let body: AnyElement = if self.editing.is_none() {
            div()
                .text_body()
                .text_color(cx.theme().muted_foreground)
                .child(tr(self.bardo.read(cx), Text::ProductPicturesSaveFirst))
                .into_any_element()
        } else if self.pictures_failed {
            kit::notice(
                Tone::Danger,
                tr(self.bardo.read(cx), Text::ProductPicturesNotLoaded),
                cx,
            )
            .into_any_element()
        } else {
            let images = self.render_images(cx);
            let logo = self.render_logo(cx);
            let notice = self.render_picture_notice(cx);
            let scroll = Some(&self.form_scroll);
            v_flex()
                .gap_4()
                .child(kit::anchor_in(
                    TourAnchor::Control(Control::ProductPictures),
                    images,
                    scroll,
                ))
                .child(kit::anchor_in(
                    TourAnchor::Control(Control::ProductLogo),
                    logo,
                    scroll,
                ))
                .children(notice)
                .into_any_element()
        };
        let bardo = self.bardo.read(cx);
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(kit::section_heading(tr(bardo, Text::ProductPicturesTitle)))
                    .child(
                        div()
                            .text_body()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(bardo, Text::ProductPicturesHint)),
                    ),
            )
            .child(body)
            .into_any_element()
    }

    fn render_delete(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let name = self
            .editing
            .and_then(|id| self.products.iter().find(|p| p.id == id))
            .map(|p| p.brief.name().to_owned())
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
                        bardo.text_with(Text::ProductDeleteTitle, &[("name", &name)]),
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::ProductDeleteHint)),
            )
            .child(
                kit::buttons()
                    .pt_1()
                    .child(
                        kit::button(
                            "confirm-delete-product",
                            tr(bardo, Text::ConfirmDeleteProduct),
                            kit::Rank::Danger,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.delete(window, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "cancel-delete-product",
                            tr(bardo, Text::ProductCancel),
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

    /// The switch between the brief, the sheet and the ad angles.
    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let group = kit::segmented(
            "product-tab",
            Tab::ALL.map(|tab| tr(bardo, tab.label())),
            Tab::ALL.into_iter().position(|tab| tab == self.tab),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(tab) = Tab::ALL.get(*picked) {
                    this.tab = *tab;
                    // Claims confirmed on the Sheet tab since are what an
                    // angle may lean on.
                    this.angles_pending = true;
                    cx.notify();
                }
            }),
            cx,
        );
        kit::anchor_in(
            TourAnchor::Control(Control::ProductSheet),
            h_flex().child(group),
            Some(&self.form_scroll),
        )
        .into_any_element()
    }

    /// Whether the form holds something the saved brief does not: *Save*
    /// leads while it does.
    fn changed(&self, cx: &App) -> bool {
        match self.filled {
            Some(_) => self.dirty(cx),
            None => self.draft(cx) != ProductDraft::default(),
        }
    }

    /// What the first required field left empty says; *Save* is off while
    /// there is one.
    fn missing(&self, cx: &App) -> Option<Text> {
        let errors = ProductBrief::validate(self.draft(cx)).err()?;
        errors
            .into_iter()
            .find(|error| {
                matches!(
                    error,
                    ProductFieldError::NameRequired | ProductFieldError::DescriptionRequired
                )
            })
            .map(Text::ProductFieldError)
    }

    /// What the main button does now, or why it cannot.
    fn main_save(&self, cx: &App) -> MainSave {
        let linked = self.sharing.read(cx).is_linked();
        let asks = self.confirm.is_some();
        MainSave::of(
            SaveBlock::of(self.no_project, self.editing.is_some(), linked, asks),
            true,
        )
    }

    /// What *Save* can do now.
    fn bar(&self, cx: &App) -> SaveBar {
        let bar = SaveBar::of(self.main_save(cx), self.missing(cx), self.changed(cx));
        bar.asking(self.confirm.is_some() || self.leaving.asks())
    }

    /// Whether the edited product is a global one a project could take.
    fn can_bring(&self, cx: &App) -> bool {
        self.edited_product().is_some_and(Product::is_global)
            && library::open_project(self.bardo.read(cx)).is_some()
    }

    /// The uses of a global item waiting for *Save anyway*.
    fn render_confirm(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let uses = self.confirm.as_ref()?;
        let bardo = self.bardo.read(cx);
        let title = SharedString::from(
            bardo.text_with(Text::LibraryUsesTitle, &[("n", &uses.len().to_string())]),
        );
        let lines = uses.iter().map(library::use_line).collect();
        Some(library::confirm_uses(
            "product-save",
            &self.bardo,
            (title, lines),
            |this: &mut Self, window, cx| {
                this.save_confirmed(true, window, cx);
                leaving::saved(this, window, cx);
            },
            |this: &mut Self, _, cx| {
                this.confirm = None;
                cx.notify();
            },
            cx,
        ))
    }

    /// The *Bring into the project* form, once the item's menu opened it.
    fn render_bring(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.bring.as_ref()?;
        let (_, project) = library::open_project(self.bardo.read(cx))?;
        Some(library::render_bring(
            "product-bring",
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

    /// The item's own actions, in its *more* menu (#402): the imports,
    /// *Bring into the project*, *Duplicate*, *Archive* or *Restore*,
    /// *Delete*, then what the sharing panel offers.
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
        if self.can_bring(cx) && self.bring.is_none() {
            items.push(MoreItem::new(
                tr(bardo, Text::LibraryBring),
                IconName::Plus,
                run(Self::start_bring),
            ));
        }
        if self.editing.is_some() {
            let archived = self.edited_product().is_some_and(|p| p.archived);
            items.push(
                MoreItem::new(
                    tr(bardo, Text::DuplicateProduct),
                    None,
                    run(Self::duplicate),
                )
                .separated(),
            );
            items.push(if archived {
                MoreItem::new(
                    tr(bardo, Text::RestoreProduct),
                    None,
                    run(|this, _, cx| this.set_archived(false, cx)),
                )
            } else {
                MoreItem::new(
                    tr(bardo, Text::ArchiveProduct),
                    None,
                    run(|this, _, cx| this.set_archived(true, cx)),
                )
            });
            // Asks first: the question shows over *Save*.
            items.push(MoreItem::new(
                tr(bardo, Text::DeleteProduct),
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
            id: "product-more".into(),
            name: tr(bardo, Text::FormItemActions),
            items,
        }
    }

    /// The brief as a form in groups, and the bar that keeps *Save* in
    /// sight.
    fn form(&self, window: &Window, cx: &mut Context<Self>) -> (Form, AnyElement) {
        let delete = self.confirm_delete.then(|| self.render_delete(cx));
        let confirm = self.render_confirm(cx);
        let bring = self.render_bring(cx);
        let more = self.more(cx);
        let on_facts = kit::holds_focus(&self.facts, window, cx);
        // A linked copy is its original's: nothing typed here is saved.
        let linked = self.sharing.read(cx).is_linked();
        let kinds = ProductKind::ALL.map(|kind| {
            kit::Segment::from(tr(self.bardo.read(cx), Text::ProductKindName(kind)))
                .disabled(linked)
        });
        let picked = ProductKind::ALL
            .into_iter()
            .position(|kind| kind == self.kind);
        let pick = cx.listener(|this, picked: &usize, _, cx| {
            if let Some(kind) = ProductKind::ALL.get(*picked) {
                this.kind = *kind;
                this.touched(cx);
            }
        });
        let kind = kit::segmented_or_listed("product-kind", kinds.into(), picked, pick, cx);
        let ownership = kit::segmented(
            "product-ownership",
            ProductOwnership::ALL.map(|owner| {
                kit::Segment::from(tr(self.bardo.read(cx), Text::ProductOwnershipName(owner)))
                    .disabled(linked)
            }),
            ProductOwnership::ALL
                .into_iter()
                .position(|owner| owner == self.ownership),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(owner) = ProductOwnership::ALL.get(*picked) {
                    this.ownership = *owner;
                    this.touched(cx);
                }
            }),
            cx,
        );
        let bardo = self.bardo.read(cx);
        let error_for = |fields: &[ProductFieldError]| -> Option<SharedString> {
            let error = self.field_errors.iter().find(|e| fields.contains(e))?;
            Some(tr(bardo, Text::ProductFieldError(*error)))
        };
        let action = match self.editing {
            Some(_) => Text::SaveProduct,
            None => Text::CreateProduct,
        };
        // A photo says what it is better than a screen does.
        let is_photo = |shown: &&ShownImage| shown.image.kind == ProductImageKind::Photo;
        let photo = self.images.iter().find(is_photo);
        let photo = photo.or(self.images.first()).map(|shown| {
            let size = (shown.image.picture.width(), shown.image.picture.height());
            kit::head_picture(shown.picture.clone(), size, cx)
        });
        let mut heading = FormHeading::of_record(
            self.editing.map(|_| {
                self.edited_product()
                    .map_or("", |product| product.brief.name())
            }),
            &self.name.read(cx).value(),
            tr(bardo, Text::NewProductTitle),
        )
        .picture(photo)
        .note(match self.editing {
            Some(_) => SharedString::from(format!(
                "{} · {}",
                tr(bardo, Text::ProductKindName(self.kind)),
                tr(bardo, Text::ProductOwnershipName(self.ownership))
            )),
            None => tr(bardo, Text::ProductBriefHint),
        })
        .more(
            Some(more),
            Some(TourAnchor::Control(Control::ProductActions)),
        );
        if self
            .edited_product()
            .is_some_and(|product| self.scope == LibraryScope::Project && product.is_global())
        {
            heading = heading.note(tr(bardo, Text::LibraryGlobalNote));
        }
        let notice = self.notice.as_ref().map(|notice| {
            let (tone, text): (Tone, SharedString) = match notice {
                Notice::Saved => (Tone::Success, tr(bardo, Text::ProductSaved)),
                Notice::Duplicated(name) => (
                    Tone::Success,
                    bardo
                        .text_with(Text::ProductDuplicated, &[("name", name)])
                        .into(),
                ),
                Notice::Archived => (Tone::Neutral, tr(bardo, Text::ProductArchived)),
                Notice::Restored => (Tone::Success, tr(bardo, Text::ProductRestored)),
                Notice::Deleted(name) => (
                    Tone::Neutral,
                    bardo
                        .text_with(Text::ProductDeleted, &[("name", name)])
                        .into(),
                ),
                Notice::Brought(name, project) => (
                    Tone::Success,
                    bardo
                        .text_with(
                            Text::LibraryBrought,
                            &[("name", name), ("project", project)],
                        )
                        .into(),
                ),
                Notice::Error(text) => return library::bar_refused(*text, bardo, cx),
            };
            library::bar_said(tone, text, cx)
        });

        // With no project open, the main button creates in the global
        // library and the top of the form says so (#464).
        let main = self.main_save(cx);

        // About the whole item, under the heading. The sharing panel
        // comes up here while a form one of its actions opened waits, and
        // with what the action did.
        let mut notices: Vec<AnyElement> = Vec::new();
        notices.extend(library::main_save_notice(bardo, main, cx));
        if self.import.read(cx).has_content() {
            notices.push(self.import.clone().into_any_element());
        }
        notices.extend(bring);
        if self.sharing.read(cx).on_top() {
            notices.push(self.sharing.clone().into_any_element());
        }

        let read = split_facts(&self.facts.read(cx).value()).len();
        let facts = v_flex()
            .gap_1()
            .child(
                kit::text_area(&self.facts)
                    .called(tr(bardo, Text::ProductFacts))
                    .read_only(linked),
            )
            .child(kit::field_note(
                SharedString::from(
                    bardo.text_with(Text::ProductFactsCount, &[("n", &read.to_string())]),
                ),
                cx,
            ));
        let groups = vec![
            FormGroup::unnamed()
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductName),
                        kit::input(&self.name).read_only(linked),
                    )
                    .error(error_for(NAME_ERRORS)),
                )
                .field(
                    // A choice holds no focus: its hint stays.
                    FormField::new(
                        tr(bardo, Text::ProductKind),
                        h_flex().flex_wrap().child(kind),
                    )
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, Text::ProductKindAbout(self.kind)),
                        guide::refs::PRODUCTS_BRIEF,
                        true,
                    )),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductDescription),
                        kit::text_area(&self.description).read_only(linked),
                    )
                    .error(error_for(DESCRIPTION_ERRORS)),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductAudience),
                        kit::text_area(&self.audience).read_only(linked),
                    )
                    .error(error_for(AUDIENCE_ERRORS)),
                )
                .anchor(TourAnchor::Control(Control::ProductBrief)),
            FormGroup::new(tr(bardo, Text::FormGroupOffer))
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductOffer),
                        kit::input(&self.offer).read_only(linked),
                    )
                    .error(error_for(OFFER_ERRORS)),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductLink),
                        kit::input(&self.link).read_only(linked),
                    )
                    .error(error_for(LINK_ERRORS)),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductCallToAction),
                        kit::input(&self.call_to_action).read_only(linked),
                    )
                    .error(error_for(CALL_TO_ACTION_ERRORS)),
                ),
            FormGroup::new(tr(bardo, Text::ProductFacts))
                .field(
                    FormField::unlabeled(facts)
                        .error(error_for(FACTS_ERRORS))
                        .hint(guide::hint(
                            bardo,
                            tr(bardo, Text::ProductFactsHint),
                            guide::refs::PRODUCTS_FACTS,
                            on_facts,
                        ))
                        .wide(),
                )
                .anchor(TourAnchor::Control(Control::ProductFacts)),
            FormGroup::new(tr(bardo, Text::FormGroupRules))
                .field(
                    // How its ads are disclosed is a network's rule: the
                    // info mark stays.
                    FormField::new(
                        tr(bardo, Text::ProductOwnership),
                        h_flex().flex_wrap().child(ownership),
                    )
                    .info(guide::info(
                        bardo,
                        "product-ownership-info",
                        tr(bardo, Text::ProductOwnershipHint),
                        guide::refs::PRODUCTS_OWNER,
                    ))
                    .wide(),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductMustSay),
                        kit::text_area(&self.must_say).read_only(linked),
                    )
                    .error(error_for(MUST_SAY_ERRORS)),
                )
                .field(
                    FormField::new(
                        tr(bardo, Text::ProductNeverSay),
                        kit::text_area(&self.never_say).read_only(linked),
                    )
                    .error(error_for(NEVER_SAY_ERRORS)),
                )
                .anchor(TourAnchor::Control(Control::ProductOwnership)),
        ];

        let bar = self.bar(cx);
        let save = kit::Save {
            id: "save-product",
            label: tr(bardo, main.label(action)),
            bar,
            note: tr(bardo, bar.note(self.editing.is_none())),
            in_page: false,
        };
        let bar = kit::record_bar(
            confirm.into_iter().chain(delete).collect(),
            save,
            notice,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                if main == MainSave::CreateGlobal {
                    this.create_global(window, cx);
                } else {
                    this.save(window, cx);
                }
            }),
            cx,
        )
        .into_any_element();
        (
            Form {
                heading: Some(heading),
                notices,
                groups,
            },
            bar,
        )
    }

    /// The inspector: the tabs, then the brief as a form with its
    /// pictures and its concept, or the tab picked.
    fn inspector(&self, window: &Window, cx: &mut Context<Self>) -> Inspector {
        let tabs = self.render_tabs(cx);
        let scroll = Some(&self.form_scroll);
        let mut inspector = if self.tab == Tab::Brief {
            let (form, bar) = self.form(window, cx);
            // After the groups: the sharing panel while none of its
            // forms is open (an open one shows at the top), the pictures
            // and the concept.
            let mut body: Vec<AnyElement> = Vec::new();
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
            body.push(self.render_pictures(cx));
            body.push(self.concept.clone().into_any_element());
            // What it is, then its pictures and its concept.
            let pictures = form.groups.len();
            Inspector::of_form(form, body, Some(bar)).second_from(pictures)
        } else {
            // A run works from the saved brief, so edits waiting in the
            // other tab are pointed out.
            let unsaved = (self.editing.is_some() && self.dirty(cx)).then(|| {
                kit::notice(
                    Tone::Warning,
                    tr(
                        self.bardo.read(cx),
                        if self.tab == Tab::Sheet {
                            Text::SheetBriefUnsaved
                        } else {
                            Text::AdAnglesBriefUnsaved
                        },
                    ),
                    cx,
                )
                .into_any_element()
            });
            let mut body: Vec<AnyElement> = unsaved.into_iter().collect();
            body.push(if self.tab == Tab::Sheet {
                self.sheet.clone().into_any_element()
            } else {
                self.angles.clone().into_any_element()
            });
            Inspector::new(body)
        };
        inspector.title = Some(tabs);
        inspector.scroll = Some(self.form_scroll.clone());
        inspector
    }
}

impl RecordForm for ProductsScreen {
    type Record = ProductId;

    fn leaving(&mut self) -> &mut Leaving<Self> {
        &mut self.leaving
    }

    fn asked(&self) -> &Leaving<Self> {
        &self.leaving
    }

    fn app(&self) -> &Entity<Bardo> {
        &self.bardo
    }

    fn on_form(&self) -> Option<ProductId> {
        self.editing
    }

    fn unsaved(&self, cx: &App) -> bool {
        self.changed(cx) || self.sheet.read(cx).unsaved(cx) || self.angles.read(cx).unsaved(cx)
    }

    fn save_held(&self, cx: &App) -> Option<Text> {
        let part = self.sheet.read(cx).unsaved(cx) || self.angles.read(cx).unsaved(cx);
        if part {
            return Some(Text::LeavingElsewhere);
        }
        leaving::held(self.bar(cx))
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = Tab::Brief;
        if self.main_save(cx) == MainSave::CreateGlobal {
            self.create_global(window, cx);
        } else {
            self.save(window, cx);
        }
    }

    fn open_record(&mut self, record: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(record, window, cx);
        // Their words go with the product they were about, on whatever tab
        // the next one shows.
        if self.sheet.read(cx).unsaved(cx) {
            self.sheet
                .update(cx, |sheet, cx| sheet.show(Some(record), window, cx));
        }
        if self.angles.read(cx).unsaved(cx) {
            self.angles
                .update(cx, |angles, cx| angles.show(Some(record), cx));
        }
    }

    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new(window, cx);
        self.sheet
            .update(cx, |sheet, cx| sheet.show(None, window, cx));
        self.angles.update(cx, |angles, cx| angles.show(None, cx));
    }

    fn show_words(&mut self, cx: &mut Context<Self>) {
        // A part with a save of its own is what holds the product's.
        self.tab = if self.sheet.read(cx).unsaved(cx) {
            Tab::Sheet
        } else if self.angles.read(cx).unsaved(cx) {
            Tab::Angles
        } else if self.changed(cx) {
            Tab::Brief
        } else {
            self.tab
        };
        cx.notify();
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        if self.sheet.read(cx).unsaved(cx) {
            return self.sheet.read(cx).to_save(cx);
        }
        if self.angles.read(cx).unsaved(cx) {
            return self.angles.read(cx).to_save(cx);
        }
        self.refused(cx)
    }

    fn refused(&self, cx: &App) -> Option<kit::LeadTo> {
        let missing = self.missing(cx);
        let wrong = |fields: &[ProductFieldError]| {
            (self.field_errors.iter()).any(|error| fields.contains(error))
                || (fields.iter()).any(|error| missing == Some(Text::ProductFieldError(*error)))
        };
        if wrong(NAME_ERRORS) {
            return Some(kit::LeadTo::field(&self.name, cx));
        }
        if wrong(DESCRIPTION_ERRORS) {
            return Some(kit::LeadTo::field(&self.description, cx));
        }
        if wrong(AUDIENCE_ERRORS) {
            return Some(kit::LeadTo::field(&self.audience, cx));
        }
        if wrong(OFFER_ERRORS) {
            return Some(kit::LeadTo::field(&self.offer, cx));
        }
        if wrong(LINK_ERRORS) {
            return Some(kit::LeadTo::field(&self.link, cx));
        }
        if wrong(CALL_TO_ACTION_ERRORS) {
            return Some(kit::LeadTo::field(&self.call_to_action, cx));
        }
        if wrong(FACTS_ERRORS) {
            return Some(kit::LeadTo::field(&self.facts, cx));
        }
        if wrong(MUST_SAY_ERRORS) {
            return Some(kit::LeadTo::field(&self.must_say, cx));
        }
        if wrong(NEVER_SAY_ERRORS) {
            return Some(kit::LeadTo::field(&self.never_say, cx));
        }
        None
    }
}

impl Render for ProductsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.pictures_pending {
            self.load_pictures(cx);
        }
        // A tour's step, or a pointer, about a part of the form shows the
        // tab it is on.
        let toured = match self.bardo.read(cx).lit_anchor() {
            Some(TourAnchor::Control(Control::ProductResearch | Control::ProductClaims)) => {
                Some(Tab::Sheet)
            }
            Some(TourAnchor::Control(
                Control::ProductAngles | Control::ProductAngleReview | Control::ProductAngleActions,
            )) => Some(Tab::Angles),
            Some(TourAnchor::Control(
                Control::ProductBrief
                | Control::ProductFacts
                | Control::ProductOwnership
                | Control::ProductActions
                | Control::ProductPictures
                | Control::ProductCutOut
                | Control::ProductLogo,
            )) => Some(Tab::Brief),
            _ => None,
        };
        if let Some(tab) = toured {
            if self.tab != tab {
                // Shown as stored, like a tab the user picks.
                self.angles_pending = true;
            }
            self.tab = tab;
        }
        if self.tab == Tab::Sheet && self.sheet_pending {
            self.sheet_pending = false;
            let product = self.editing;
            self.sheet
                .update(cx, |sheet, cx| sheet.show(product, window, cx));
        }
        if self.tab == Tab::Angles && self.angles_pending {
            self.angles_pending = false;
            let product = self.editing;
            self.angles
                .update(cx, |angles, cx| angles.show(product, cx));
        }
        let collection = self.collection(cx);
        let inspector = self.inspector(window, cx);
        let archived = self.archived_count();
        let bardo = self.bardo.read(cx);
        let mut header = Header::place(bardo, Destination::Products, cx);
        header.help.explain(
            tr(bardo, Text::ProductsHint),
            Some(guide::refs::PRODUCTS_LIBRARY),
        );
        // What the item's menu does was the info mark beside its buttons.
        header.help.explain(
            tr(bardo, Text::ProductActionsHint),
            Some(guide::refs::PRODUCTS_ARCHIVE),
        );
        // The archived ones show from the *more* menu.
        if archived > 0 {
            let screen = cx.entity().downgrade();
            header.more = Some(More {
                back: None,
                id: "products-more".into(),
                name: tr(bardo, Text::VideoMoreActions),
                items: vec![
                    MoreItem::new(
                        SharedString::from(bardo.text_with(
                            Text::ProductsShowArchived,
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
        // A pointer-only anchor (#418): help answers point at it.
        header.actions.push(
            Action::on(
                "new-product",
                tr(bardo, Text::NewProduct),
                // Not over a new one's form, where the user is, nor over
                // edits it would throw away.
                kit::lead_if(
                    self.editing.is_some() && !self.changed(cx),
                    kit::Lead::Create,
                ),
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    leaving::ask(this, None, Self::begin_new, window, cx)
                }),
            )
            .anchor(TourAnchor::Control(Control::NewProduct)),
        );
        let mut parts = ScreenParts::new(header);
        parts.collection = Some(collection);
        parts.inspector = Some(inspector);
        parts.scroll = Some(self.form_scroll.clone());
        parts.overlay = leaving::question(self, cx);
        layout::screen(parts, cx)
    }
}

#[cfg(test)]
mod narrow_tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_app::bardo_domain::{
        AdAngle, AdAngleIdea, AdFramework, AdRanking, AdRepository, Claim, ClaimId, ClaimKind,
        ClaimSource, Confidence, Country, LooseAudienceDraft, ProductRepository, ProductSheet,
        Reason, Score, SheetText, UiLanguage, UiStyle, UiTheme, UiThemePreference,
    };
    use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext};

    use super::*;
    use crate::appearance::{self, Choices};
    use crate::headless;

    /// A text, the card that holds it, and whether it is too long for one
    /// line there.
    type Held = (&'static str, &'static str, bool);

    /// What the screen has of the smallest window, beside the navigation.
    const ROOM: f32 = crate::MIN_WIDTH - 48.;

    /// A product with a claim from a page with a long title, confirmed and
    /// edited, and one that waits; and an audience with a long name and
    /// two angles: one ranked that uses a sensitive claim, and one not
    /// ranked that uses a claim the sheet lost.
    fn seed(bardo: &Bardo, products: &dyn ProductRepository, ads: &dyn AdRepository) {
        let now = SystemTime::now();
        let product = bardo
            .create_product(ProductDraft {
                name: "Orbit Desk Lamp".into(),
                description: "A desk lamp shaped like a planet.".into(),
                audience: "People who work at night".into(),
                ..ProductDraft::default()
            })
            .unwrap();
        let page = || ClaimSource::Web {
            url: "https://example.com/review".into(),
            title: "Orbit Desk Lamp long-term review: one year of late nights".into(),
        };
        let mut read = Claim::found(
            "Cuts eye strain by 40%",
            ClaimKind::Benefit,
            page(),
            true,
            now,
        )
        .unwrap();
        read.confirm(now).unwrap();
        read.edit("Cuts eye strain by 40% in two weeks", now)
            .unwrap();
        let waits = Claim::found("Best seller", ClaimKind::Proof, page(), false, now).unwrap();
        let sensitive = read.id;
        let sheet = ProductSheet::restore(
            product.id,
            SheetText::default(),
            vec![read, waits],
            Vec::new(),
            false,
            None,
            now,
        );
        products.save_sheet(&sheet).unwrap();
        let audience = bardo
            .create_audience(
                product.id,
                &LooseAudienceDraft {
                    name: "Everyone who works from home at night and films their desk".into(),
                    who: "They work from home.".into(),
                    language: Default::default(),
                    country: Country::UnitedStates,
                    narrator: None,
                },
            )
            .unwrap();
        let angle = |title: &str, claim: ClaimId, position: u32| {
            AdAngle::suggested(
                product.owner,
                product.id,
                audience.id.into(),
                AdAngleIdea::new(
                    title,
                    "Why it matters.",
                    AdFramework::ALL[0],
                    "Students",
                    "Watch this lamp.",
                    &[claim],
                )
                .unwrap(),
                now,
                position,
                None,
            )
        };
        let reason = Reason {
            score: Score::new(88),
            confidence: Confidence::new(0.81),
        };
        let mut ranked = angle("Your desk as a set", sensitive, 0);
        ranked
            .rank(AdRanking {
                audience_fit: reason,
                hook: reason,
                clarity: reason,
                model: "jev-1".into(),
                ranked_at: now,
            })
            .unwrap();
        ads.save_angles(&[ranked, angle("One turn dims it", ClaimId::new(), 1)])
            .unwrap();
    }

    fn at(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        // A paid button is named apart while its label holds its price,
        // which depends on the style and the language (#875).
        let priced = (name == "sheet-from-brief")
            .then(|| cx.debug_bounds("priced-sheet-from-brief"))
            .flatten();
        priced
            .or_else(|| cx.debug_bounds(name))
            .unwrap_or_else(|| panic!("{name} is not on screen"))
    }

    /// Issue #847: in the smallest window what the Sheet and the Ad
    /// angles tabs say stays inside its card, in every interface style and
    /// both languages.
    #[gpui_kit::test]
    fn a_narrow_tab_keeps_its_texts_inside_their_cards(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let paper = UiThemePreference::fixed(UiTheme::Paper);
            appearance::init(UiStyle::Bancada, Choices::themed(paper), cx);
        });
        let repositories = headless::repositories();
        let products = Arc::clone(&repositories.products);
        let ads = Arc::clone(&repositories.ads);
        let bardo = headless::over(repositories);
        seed(&bardo, &*products, &*ads);
        let bardo = cx.new(|_| bardo);
        let shown = bardo.clone();
        let (screen, cx) = cx.add_window_view(|window, cx| {
            ProductsScreen::new(shown, LibraryScope::Global, window, cx)
        });
        cx.simulate_resize(gpui_kit::size(
            kit::fixed(ROOM),
            kit::fixed(crate::MIN_HEIGHT),
        ));
        let tabs: [(Tab, &[Held]); 2] = [
            (
                Tab::Sheet,
                &[
                    ("sheet-from-brief", "sheet-fill", false),
                    ("claim-source-0", "claim-0", true),
                    ("claim-edit-0", "claim-0", false),
                    ("claim-source-1", "claim-1", true),
                    ("claim-edit-1", "claim-1", false),
                ],
            ),
            (
                Tab::Angles,
                &[
                    ("ad-angles-audience-0", "ad-angles-propose", true),
                    ("ad-angle-tags-0", "ad-angle-0", true),
                    ("ad-angle-gone-1", "ad-angle-1", true),
                    ("ad-angle-unranked-1", "ad-angle-1", true),
                ],
            ),
        ];
        for &style in UiStyle::ALL {
            for language in UiLanguage::ALL {
                cx.update(|_, cx| appearance::restyle(style, cx));
                bardo.update(cx, |bardo, _| bardo.set_ui_language(language).unwrap());
                for (tab, texts) in &tabs {
                    screen.update_in(cx, |screen, window, cx| {
                        let product = screen.products[0].id;
                        screen.edit(product, window, cx);
                        screen.tab = *tab;
                    });
                    cx.update(|window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    });
                    for &(text, card, long) in *texts {
                        let (text_at, card_at) = (at(text, cx), at(card, cx));
                        let what = format!("{style:?}, {language:?}: {text} at {text_at:?}");
                        assert!(
                            text_at.left() >= card_at.left() && text_at.right() <= card_at.right(),
                            "{what}, its card at {card_at:?}"
                        );
                        let line = kit::scaled_px(24.);
                        assert!(!long || text_at.size.height > line, "{what} is one line");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod notice_tests;
