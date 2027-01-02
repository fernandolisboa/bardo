//! The Media tab of a video's dossier (#439, laid out in #460): the
//! candidates first, in [`MediaPoolPanel`], with the bar they are found
//! and reviewed from (#440, #441); under them three sections, closed
//! until opened and each with its count: the declared imports, each with
//! the basis the user declared, its credit line and its notice; the
//! footage imported in the editor, with *Declare another basis*; and the
//! credits on screen (#442). Rules and storage live in `bardo_app`; this
//! file maps them to the screen.

use crate::dossier::DossierChanged;
use crate::kit::Tipped as _;
use std::collections::BTreeSet;
use std::path::PathBuf;

use bardo_app::bardo_domain::{
    BasisDetail, BasisKind, DeclarationDraft, DossierText, MediaAssetId, MediaKind, Said as Told,
    TypedText, VideoProjectId,
};
use bardo_app::{
    Bardo, Control, CreditItem, DeclaredImportError, DeclaredItem, DossierMedia, KeptBasis,
    KeptForm as _, OwnFootage, Text, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Entity, EventEmitter, PathPromptOptions, ScrollHandle,
    SharedString, Subscription, Task, Window, div,
};

use crate::aside::{Aside, Reveal, Stands, Words, form_words, named, reveal, tells_of};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::media_pool::MediaPoolPanel;
use crate::shell::tr;

/// What the declaration form is for, while open.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// A file chosen to import, not copied yet.
    New(PathBuf),
    /// An imported picture or footage: a declared import, or footage
    /// imported in the editor.
    Existing(MediaAssetId),
}

impl Target {
    fn text(&self) -> DossierText {
        match self {
            Target::New(path) => DossierText::NewImport(Told::of(&path.to_string_lossy())),
            Target::Existing(asset) => DossierText::Import(*asset),
        }
    }
}

/// A section under the candidates, closed until the user opens it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Declared,
    OwnFootage,
    Credits,
}

impl Section {
    fn title(self) -> Text {
        match self {
            Section::Declared => Text::DeclaredTitle,
            Section::OwnFootage => Text::OwnFootageTitle,
            Section::Credits => Text::CreditsOnScreenTitle,
        }
    }

    /// The controls a tour step or a pointer lights inside it.
    fn holds(self, control: Control) -> bool {
        match self {
            Section::Declared => control == Control::DossierDeclared,
            Section::OwnFootage => control == Control::DossierOwnFootage,
            Section::Credits => control == Control::DossierCreditsOnScreen,
        }
    }
}

/// What the tab says after the last action.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    Done(Text),
    Error(SharedString),
    /// Why the open form was not taken: it goes with the form.
    Refused(SharedString),
}

/// Asks for the map of a file in the editor, to pick an excerpt of it
/// (#479).
pub struct PickExcerpt(pub MediaAssetId);

impl EventEmitter<PickExcerpt> for DossierMediaPanel {}

/// A basis, a file or a credit on screen changed: the render and the posts go
/// by them, and say so at once.
impl EventEmitter<DossierChanged> for DossierMediaPanel {}

/// Whether a file is a picture by its name; which it is comes from what is
/// in it, once it is brought in.
fn named_as_picture(path: &std::path::Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["png", "jpg", "jpeg", "webp"]
            .iter()
            .any(|picture| extension.eq_ignore_ascii_case(picture))
    })
}

pub struct DossierMediaPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    media: Option<DossierMedia>,
    /// The form, while open, with the file's name.
    form: Option<(Target, String)>,
    /// What the form opened with, as saved.
    form_was: DeclarationDraft,
    /// What was typed in the form for a file it is not open on now (#1011).
    aside: Aside,
    /// The form *Show* opened, not in view yet.
    shown_words: Option<Reveal>,
    basis: BasisKind,
    confirmed: bool,
    detail: Entity<InputState>,
    credit: Entity<InputState>,
    /// The work the credit line was filled with; typing another line keeps
    /// it from following the work.
    credit_filled: String,
    notice: Entity<InputState>,
    said: Option<Said>,
    /// The sections the user opened.
    open: BTreeSet<Section>,
    /// The declared import *Remove* asks about.
    asking_remove: Option<MediaAssetId>,
    /// The files being copied and read, each for its video: leaving the
    /// video stops none.
    importing: Vec<(VideoProjectId, PathBuf, Task<()>)>,
    /// The media terms, the bank search and the pool.
    pool: Entity<MediaPoolPanel>,
    _typed: Vec<Subscription>,
}

impl DossierMediaPanel {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (credit_hint, notice_hint) = {
            let bardo = bardo.read(cx);
            (
                tr(bardo, Text::DeclaredCreditPlaceholder),
                tr(bardo, Text::DeclaredNoticePlaceholder),
            )
        };
        let pool = cx.new(|cx| MediaPoolPanel::new(bardo.clone(), window, cx));
        let detail = cx.new(|cx| InputState::new(window, cx));
        let credit = cx.new(|cx| InputState::new(window, cx).placeholder(credit_hint));
        let notice = cx.new(|cx| InputState::new(window, cx).placeholder(notice_hint));
        let mut typed = tells_of(&[&detail, &credit, &notice], cx);
        typed.push(cx.subscribe_in(
            &detail,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.fill_credit(window, cx);
                }
            },
        ));
        Self {
            bardo,
            video: None,
            media: None,
            form: None,
            form_was: nothing(),
            aside: Aside::default(),
            shown_words: None,
            basis: BasisKind::PublisherRules,
            confirmed: false,
            detail,
            credit_filled: String::new(),
            credit,
            notice,
            said: None,
            open: BTreeSet::new(),
            asking_remove: None,
            importing: Vec::new(),
            pool,
            _typed: typed,
        }
    }

    /// The pool of found media.
    pub fn pool(&self) -> &Entity<MediaPoolPanel> {
        &self.pool
    }

    /// Shows the tab of `video` as it is stored now. Another video starts
    /// with nothing said and no form open.
    pub fn show(
        &mut self,
        video: Option<VideoProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.video != video {
            self.video = video;
            self.said = None;
            self.open.clear();
            self.asking_remove = None;
            self.aside.clear();
            self.close_form(window, cx);
        }
        self.pool
            .update(cx, |pool, cx| pool.show(video, window, cx));
        self.reload(cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.media = self
            .video
            .and_then(|video| match bardo.dossier_media(video) {
                Ok(media) => Some(media),
                Err(error) => {
                    self.said = Some(Said::Error(tr(bardo, error.message())));
                    None
                }
            });
        cx.notify();
    }

    /// Whether `asset` is footage imported in the editor, with no
    /// declaration.
    fn lists_own(&self, asset: MediaAssetId) -> bool {
        self.media
            .as_ref()
            .is_some_and(|media| media.own_footage.iter().any(|own| own.asset.id == asset))
    }

    /// The section a form for `target` shows in.
    fn section_of(&self, target: &Target) -> Section {
        match target {
            Target::Existing(asset) if self.lists_own(*asset) => Section::OwnFootage,
            _ => Section::Declared,
        }
    }

    /// Whether `section` shows its rows: the user opened it, its form is
    /// open, or a tour step or a pointer lights a control inside it.
    fn is_open(&self, section: Section, cx: &App) -> bool {
        let lit = self.bardo.read(cx).lit_anchor();
        // A form or a file being copied keeps its section open: closed, it
        // would hide what holds the other actions back.
        let working = match &self.form {
            Some((target, _)) => self.section_of(target) == section,
            None => self.is_importing() && section == Section::Declared,
        };
        working
            || self.open.contains(&section)
            || matches!(lit, Some(TourAnchor::Control(control)) if section.holds(control))
    }

    /// A section's card: a head that opens and closes it, with its count
    /// and what can be done without opening it; its rows while open. What
    /// a section is for is a sentence of the stage's help.
    fn section(
        &self,
        section: Section,
        count: usize,
        action: Option<AnyElement>,
        body: impl FnOnce(Div) -> Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let bardo = self.bardo.read(cx);
        let open = self.is_open(section, cx);
        let head = h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(kit::line_start(
                kit::button_with_icon(
                    ("media-section", section as usize),
                    if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    },
                    tr(bardo, section.title()),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !this.open.remove(&section) {
                        this.open.insert(section);
                    }
                    cx.notify();
                })),
            ))
            .child(
                div()
                    .text_body()
                    .text_color(cx.theme().muted_foreground)
                    .child(count.to_string()),
            )
            .child(div().flex_1())
            .children(action);
        let card = kit::card(cx).px_4().py_2().gap_3().child(head);
        if open { body(card).pb_2() } else { card }
    }

    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        // Why it was refused goes with it.
        self.said
            .take_if(|said| matches!(said, Said::Error(_) | Said::Refused(_)));
        self.confirmed = false;
        self.basis = BasisKind::PublisherRules;
        self.credit_filled.clear();
        for input in [&self.detail, &self.credit, &self.notice] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    /// Opens the form for `target`, filled from `draft`.
    fn open_form(
        &mut self,
        target: Target,
        name: String,
        draft: Option<DeclarationDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.aside.put(self.form_typed(cx));
        self.close_form(window, cx);
        self.form_was = draft.unwrap_or_else(nothing);
        let kept = self.aside.take_form::<KeptBasis>(target.text());
        let draft = kept.map_or_else(|| self.form_was.clone(), |kept| kept.draft);
        self.confirmed = draft.confirmed;
        {
            self.basis = draft.basis;
            if draft.basis == BasisKind::Commentary && draft.credit_line == draft.detail {
                self.credit_filled = draft.detail.clone();
            }
            self.detail
                .update(cx, |input, cx| input.set_value(draft.detail, window, cx));
            self.credit.update(cx, |input, cx| {
                input.set_value(draft.credit_line, window, cx)
            });
            self.notice
                .update(cx, |input, cx| input.set_value(draft.notice, window, cx));
        }
        // The form shows inside its section.
        self.open.insert(self.section_of(&target));
        self.form = Some((target, name));
        self.said = None;
        self.asking_remove = None;
        cx.notify();
    }

    /// Asks for one file, then opens the form for it.
    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open.insert(Section::Declared);
        let asked = self.video;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::DeclaredChooseFile)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        let said = tr(this.bardo.read(cx), Text::FileDialogFailed);
                        this.said = Some(Said::Error(said));
                        cx.notify();
                    });
                    return;
                }
                Ok(Ok(None)) | Err(_) => None,
            };
            if let Some(path) = path {
                let name = file_name(&path);
                let _ = this.update_in(cx, |this, window, cx| {
                    // Another video opened meanwhile: it is not its file.
                    if this.video == asked {
                        this.open_form(Target::New(path), name, None, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// As commentary, the credit line is the work's text until the user
    /// types another.
    fn fill_credit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let credit = self.credit.read(cx).value();
        if credit != self.credit_filled.as_str() {
            return;
        }
        let work = match self.basis {
            BasisKind::Commentary => self.detail.read(cx).value().trim().to_owned(),
            _ => String::new(),
        };
        if work != self.credit_filled {
            self.credit_filled = work.clone();
            self.credit
                .update(cx, |input, cx| input.set_value(work, window, cx));
        }
    }

    /// The bases a file may be declared on: commentary takes footage only
    /// (#479).
    fn bases(&self) -> impl Iterator<Item = BasisKind> + use<> {
        let picture = match &self.form {
            Some((Target::New(path), _)) => named_as_picture(path),
            Some((Target::Existing(asset), _)) => self.media.as_ref().is_some_and(|media| {
                media
                    .declared
                    .iter()
                    .any(|item| item.asset.id == *asset && item.asset.kind == MediaKind::Picture)
            }),
            None => false,
        };
        BasisKind::ALL
            .into_iter()
            .filter(move |basis| !picture || basis.takes(MediaKind::Picture))
    }

    fn draft(&self, cx: &App) -> DeclarationDraft {
        DeclarationDraft {
            basis: self.basis,
            detail: self.detail.read(cx).value().to_string(),
            credit_line: self.credit.read(cx).value().to_string(),
            notice: self.notice.read(cx).value().to_string(),
            confirmed: self.confirmed,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(video), Some((target, _))) = (self.video, self.form.clone()) else {
            return;
        };
        let draft = self.draft(cx);
        match target {
            Target::Existing(asset) => {
                let saved = self.bardo.read(cx).declare_basis(video, asset, &draft);
                match saved {
                    Ok(_) => {
                        self.close_form(window, cx);
                        self.aside.forget(DossierText::Import(asset));
                        self.said = Some(Said::Done(Text::DeclaredDone));
                        cx.emit(DossierChanged);
                    }
                    Err(error) => {
                        let says = self.bardo.read(cx).declared_error_text(&error);
                        self.said = Some(Said::Refused(says.into()));
                    }
                }
                self.reload(cx);
            }
            Target::New(path) => {
                let import = match self.bardo.read(cx).declared_import(video) {
                    Ok(import) => import,
                    Err(error) => {
                        let says = self.bardo.read(cx).declared_error_text(&error);
                        self.said = Some(Said::Refused(says.into()));
                        cx.notify();
                        return;
                    }
                };
                self.said = None;
                let file = path.clone();
                let task = cx.spawn_in(window, async move |this, cx| {
                    let copied = file.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move { import.run(&copied, &draft) })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.importing
                            .retain(|(of, path, _)| (*of, path) != (video, &file));
                        this.imported(video, Target::New(file), result.map(|_| ()), window, cx);
                    });
                });
                self.importing.push((video, path, task));
                cx.notify();
            }
        }
    }

    /// The import of a file for `video` ended.
    fn imported(
        &mut self,
        video: VideoProjectId,
        target: Target,
        result: Result<(), DeclaredImportError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let here = self.video == Some(video);
        match result {
            // Its form went with its video: what is kept of it is saved now.
            Ok(()) if !here => {
                let of = TypedText::Dossier(target.text());
                let _ = self.bardo.read(cx).keep_unsaved_text(video, of, None);
            }
            Ok(()) => {
                if matches!(&self.form, Some((open, _)) if *open == target) {
                    self.close_form(window, cx);
                }
                self.aside.forget(target.text());
                self.said = Some(Said::Done(Text::DeclaredDone));
                cx.emit(DossierChanged);
            }
            Err(error) if here => {
                let says = self.bardo.read(cx).declared_error_text(&error);
                self.said = Some(Said::Refused(says.into()));
            }
            // The form is there, as it was, when the video opens again.
            Err(_) => {}
        }
        self.reload(cx);
    }

    /// Whether a file of the video on screen is being copied and read.
    fn is_importing(&self) -> bool {
        (self.importing.iter()).any(|(of, ..)| Some(*of) == self.video)
    }

    fn remove(&mut self, asset: MediaAssetId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.asking_remove = None;
        let bardo = self.bardo.read(cx);
        self.said = Some(match bardo.remove_declared_import(video, asset) {
            Ok(()) => {
                self.discard(DossierText::Import(asset), window, cx);
                cx.emit(DossierChanged);
                Said::Done(Text::DeclaredRemoved)
            }
            Err(error) => Said::Error(bardo.declared_error_text(&error).into()),
        });
        self.reload(cx);
    }

    /// Turns *Credit on screen while it plays* on or off for `asset`.
    fn set_on_screen(&mut self, asset: MediaAssetId, on: bool, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let bardo = self.bardo.read(cx);
        match bardo.set_credit_on_screen(video, asset, on) {
            Ok(()) => cx.emit(DossierChanged),
            Err(error) => self.said = Some(Said::Error(tr(bardo, error.message()))),
        }
        self.reload(cx);
    }

    /// One footage's credit, with *Credit on screen while it plays*.
    fn render_credit(&self, item: &CreditItem, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let asset = item.asset.id;
        let panel = cx.entity().downgrade();
        v_flex()
            .gap_1()
            .py_2()
            .child(div().text_body().min_w_0().child(item.asset.name.clone()))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(item.line.clone()),
            )
            .child(
                kit::checkbox(
                    ("credit-on-screen", item_ix(asset)),
                    tr(bardo, Text::CreditOnScreen),
                    item.on_screen,
                )
                .on_click(move |checked: &bool, _, cx| {
                    let on = *checked;
                    let _ = panel.update(cx, |this, cx| this.set_on_screen(asset, on, cx));
                }),
            )
            .into_any_element()
    }

    fn render_said(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        self.said.clone().map(|said| {
            match said {
                Said::Done(text) => kit::said(Tone::Success, text, bardo, cx),
                Said::Error(says) | Said::Refused(says) => kit::notice(Tone::Danger, says, cx),
            }
            .into_any_element()
        })
    }

    /// Whether what is said is why the open form was not taken.
    fn form_refused(&self) -> bool {
        self.form.is_some() && matches!(self.said, Some(Said::Refused(_)))
    }

    /// The declaration form: the basis, what it needs, the credit line,
    /// the notice and the confirmation.
    fn render_form(&self, name: &str, existing: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let hint = |text: SharedString| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
                .into_any_element()
        };
        let offered: Vec<BasisKind> = self.bases().collect();
        let bases = kit::choices(
            "declared-basis",
            offered
                .clone()
                .into_iter()
                .map(|basis| tr(bardo, Text::DeclaredBasisName(basis))),
            offered.iter().position(|basis| *basis == self.basis),
            cx.listener(move |this, picked: &usize, window, cx| {
                if let Some(basis) = offered.get(*picked) {
                    this.basis = *basis;
                    this.fill_credit(window, cx);
                    cx.notify();
                }
            }),
            cx,
        );
        let detail = self.basis.detail().map(|detail| {
            let label = match detail {
                BasisDetail::Address => Text::DeclaredDetailAddress,
                BasisDetail::GrantedBy => Text::DeclaredDetailGrantedBy,
                BasisDetail::What => Text::DeclaredDetailWhat,
                BasisDetail::Work => Text::DeclaredDetailWork,
            };
            let example = (detail == BasisDetail::Work)
                .then(|| hint(tr(bardo, Text::DeclaredDetailWorkPlaceholder)));
            kit::field(
                tr(bardo, label),
                None,
                kit::input(&self.detail).into_any_element(),
                example,
            )
        });
        let title = bardo.text_with(
            if existing {
                Text::DeclaredFormChange
            } else {
                Text::DeclaredFormNew
            },
            &[("name", name)],
        );
        let busy = self.is_importing();
        // With nothing typed in it, a term's open form leads.
        let waits = self.pool.read(cx).is_typing_term() && self.form_typed(cx).is_none();
        let shown = (self.shown_words.as_ref())
            .map(|(pending, page)| kit::reveal_once(pending.clone(), Some(page)));
        kit::well(cx)
            .p_3()
            .gap_3()
            .relative()
            .children(shown)
            .child(kit::section_heading(title))
            // What the picked basis asks for always shows under the
            // buttons, with the guide's link where an ⓘ stood.
            .child(kit::field(
                tr(bardo, Text::DeclaredBasis),
                None,
                bases.into_any_element(),
                Some(
                    guide::note(
                        bardo,
                        "declared-basis-hint",
                        tr(bardo, Text::DeclaredBasisHint(self.basis)),
                        guide::refs::DOSSIER_BASIS,
                        cx,
                    )
                    .into_any_element(),
                ),
            ))
            .children(detail)
            .child(kit::field(
                tr(bardo, Text::DeclaredCredit),
                None,
                kit::input(&self.credit).into_any_element(),
                None,
            ))
            .child(kit::field(
                tr(bardo, Text::DeclaredNotice),
                None,
                kit::input(&self.notice).into_any_element(),
                None,
            ))
            .child(
                kit::checkbox(
                    "declared-confirm",
                    tr(bardo, Text::DeclaredConfirm),
                    self.confirmed,
                )
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.confirmed = *checked;
                    cx.notify();
                })),
            )
            .children(self.render_said(cx).filter(|_| self.form_refused()))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            "declared-save",
                            tr(bardo, Text::DeclaredSave),
                            kit::lead_if(!busy && !waits, kit::Lead::Decision),
                        )
                        .disabled(busy)
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            "declared-cancel",
                            tr(bardo, Text::DeclaredCancel),
                            kit::Rank::Quiet,
                        )
                        .disabled(busy)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                if let Some((target, _)) = &this.form {
                                    this.discard(target.text(), window, cx);
                                }
                            },
                        )),
                    )
                    .when(busy, |row| {
                        row.child(Spinner::new().small())
                            .child(hint(tr(bardo, Text::DeclaredImporting)))
                    }),
            )
            .into_any_element()
    }

    /// One declared import: its name and kind, its basis, credit and
    /// notice, whether it is in the media bin, and what can be done to it.
    fn render_declared(&self, item: &DeclaredItem, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let asset = item.asset.id;
        let declaration = &item.declaration;
        let kind = if item.asset.kind == MediaKind::Picture {
            Text::DeclaredKindPicture
        } else {
            Text::DeclaredKindFootage
        };
        let mut basis = bardo
            .text(Text::DeclaredBasisName(declaration.basis.kind()))
            .into_owned();
        if !declaration.basis.detail().is_empty() {
            basis = format!("{basis}: {}", declaration.basis.detail());
        }
        let small = |text: String| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let state = if item.held_back() {
            (Tone::Neutral, Text::DeclaredPictureWaits)
        } else if declaration.basis.is_commentary() {
            (Tone::Info, Text::DeclaredInExcerpts)
        } else {
            (Tone::Success, Text::DeclaredInBin)
        };
        let asking = self.asking_remove == Some(asset);
        let draft = declaration.draft();
        let name = item.asset.name.clone();
        let actions = if asking {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(div().min_w_0().text_body().child(bardo.text_with(
                    match item.excerpts {
                        0 => Text::DeclaredRemoveAsk,
                        1 => Text::DeclaredRemoveAskExcerptsOne,
                        _ => Text::DeclaredRemoveAskExcerptsMany,
                    },
                    &[
                        ("name", &item.asset.name),
                        ("n", &item.excerpts.to_string()),
                    ],
                )))
                .child(
                    kit::button(
                        ("declared-remove-yes", item_ix(asset)),
                        tr(bardo, Text::DeclaredRemoveYes),
                        kit::Rank::Danger,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| this.remove(asset, window, cx),
                    )),
                )
                .child(
                    kit::button(
                        ("declared-remove-no", item_ix(asset)),
                        tr(bardo, Text::DeclaredRemoveNo),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.asking_remove = None;
                        cx.notify();
                    })),
                )
        } else {
            h_flex()
                .flex_wrap()
                .gap_2()
                .children(declaration.basis.is_commentary().then(|| {
                    kit::button(
                        ("declared-pick-excerpt", item_ix(asset)),
                        tr(bardo, Text::DeclaredPickExcerpt),
                        kit::Rank::Secondary,
                    )
                    .on_click(
                        cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PickExcerpt(asset))),
                    )
                }))
                .child(
                    kit::button(
                        ("declared-change", item_ix(asset)),
                        tr(bardo, Text::DeclaredChange),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.open_form(
                                Target::Existing(asset),
                                name.clone(),
                                Some(draft.clone()),
                                window,
                                cx,
                            );
                            let words = match this.basis.detail() {
                                Some(_) => &this.detail,
                                None => &this.credit,
                            };
                            kit::lead_to(kit::LeadTo::field(words, cx), window, cx);
                        },
                    )),
                )
                .child(
                    kit::button(
                        ("declared-remove", item_ix(asset)),
                        tr(bardo, Text::DeclaredRemove),
                        kit::Rank::Quiet,
                    )
                    .disabled(item.on_cut)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.asking_remove = Some(asset);
                        cx.notify();
                    }))
                    .tip_if(
                        gpui_kit::ElementId::from(("declared-remove", item_ix(asset))),
                        item.on_cut.then(|| tr(bardo, Text::DeclaredRemoveOnCut)),
                    ),
                )
        };
        v_flex()
            .gap_1()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .items_center()
                    .child(div().text_body().min_w_0().child(item.asset.name.clone()))
                    .child(small(bardo.text(kind).into_owned())),
            )
            .child(div().text_body().child(basis))
            .when(!declaration.credit_line.is_empty(), |row| {
                row.child(small(bardo.text_with(
                    Text::DeclaredCreditShown,
                    &[("credit", &declaration.credit_line)],
                )))
            })
            .when(!declaration.notice.is_empty(), |row| {
                row.child(small(bardo.text_with(
                    Text::DeclaredNoticeShown,
                    &[("notice", &declaration.notice)],
                )))
            })
            .child(h_flex().child(kit::notice(state.0, tr(bardo, state.1), cx)))
            .child(actions)
            .into_any_element()
    }

    fn render_own(&self, footage: &OwnFootage, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let asset = footage.asset.id;
        let name = footage.asset.name.clone();
        v_flex()
            .gap_1()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_2()
                    .items_center()
                    .child(
                        div()
                            .text_body()
                            .min_w_0()
                            .child(footage.asset.name.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::DeclaredBasisName(BasisKind::MyOwn))),
                    ),
            )
            .child(
                h_flex().child(
                    kit::button(
                        ("own-footage-declare", item_ix(asset)),
                        tr(bardo, Text::DeclaredDeclareAnother),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.open_form(Target::Existing(asset), name.clone(), None, window, cx)
                        },
                    )),
                ),
            )
            .into_any_element()
    }
}

/// A stable element id for an asset's buttons.
fn item_ix(asset: MediaAssetId) -> usize {
    asset.as_uuid().as_u128() as usize
}

/// What a new declaration opens with.
fn nothing() -> DeclarationDraft {
    DeclarationDraft {
        basis: BasisKind::PublisherRules,
        detail: String::new(),
        credit_line: String::new(),
        notice: String::new(),
        confirmed: false,
    }
}

/// What is typed and not saved (#1011).
impl DossierMediaPanel {
    fn form_typed(&self, cx: &App) -> Option<Words> {
        let (target, _) = self.form.as_ref()?;
        let kept = |file, draft| KeptBasis { file, draft };
        let draft = self.draft(cx);
        let was = &self.form_was;
        let (typed, file) = match target {
            Target::New(path) => {
                let typed = !kept(None, draft.clone()).words().is_empty();
                (typed, Some(path.clone()))
            }
            // The tick alone is no edit.
            Target::Existing(_) => {
                let confirmed = was.confirmed;
                let as_saved = DeclarationDraft {
                    confirmed,
                    ..draft.clone()
                };
                (as_saved != *was, None)
            }
        };
        let was = file.is_none().then(|| kept(None, was.clone()));
        typed.then(|| form_words(target.text(), &kept(file, draft), was.as_ref()))
    }

    /// What is typed on the tab and not saved.
    pub fn typed(&self, cx: &App) -> Vec<Words> {
        let mut all = self.aside.with([self.form_typed(cx)]);
        all.extend(self.pool.read(cx).typed(cx));
        all
    }

    /// The name of the file `asset`, and its declaration, if any.
    fn stored(&self, asset: MediaAssetId) -> Option<(String, Option<DeclarationDraft>)> {
        let media = self.media.as_ref()?;
        let declared = (media.declared.iter()).find(|item| item.asset.id == asset);
        let own = || (media.own_footage.iter()).find(|item| item.asset.id == asset);
        declared
            .map(|item| (item.asset.name.clone(), Some(item.declaration.draft())))
            .or_else(|| own().map(|item| (item.asset.name.clone(), None)))
    }

    /// The file chosen for the form put aside as `of`.
    fn file_of(&self, of: DossierText) -> Option<PathBuf> {
        match &self.form {
            Some((Target::New(path), _)) if Target::New(path.clone()).text() == of => {
                Some(path.clone())
            }
            _ => KeptBasis::read(&self.aside.get(of)?.text)?.file,
        }
    }

    /// Where what was typed for `of` is, on the tab.
    pub fn stands(&self, of: DossierText, cx: &App) -> Option<Stands> {
        let open = (self.form.as_ref()).is_some_and(|(target, _)| target.text() == of);
        let unreadable =
            (self.aside.get(of)).is_some_and(|words| KeptBasis::read(&words.text).is_none());
        Some(match of {
            DossierText::NewImport(_) => Stands::of(self.file_of(of).is_some(), open),
            DossierText::Import(_) if unreadable => Stands::Gone,
            DossierText::Import(asset) => {
                self.media.as_ref()?;
                Stands::of(self.stored(asset).is_some(), open)
            }
            _ => return self.pool.read(cx).stands(of),
        })
    }

    /// Puts in the fields what was kept of the video, which just opened.
    /// Says whether an editor opened.
    pub fn take_kept(
        &mut self,
        kept: Vec<Words>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (ours, pool): (Vec<_>, Vec<_>) = (kept.into_iter())
            .partition(|(of, _)| matches!(of, DossierText::NewImport(_) | DossierText::Import(_)));
        for words in ours {
            self.aside.put(Some(words));
        }
        let first = (self.aside.texts()).find(|of| self.stands(*of, cx) == Some(Stands::Away));
        if let Some(of) = first {
            self.show_words(of, None, window, cx);
        }
        let opened = (self.pool).update(cx, |panel, cx| panel.take_kept(pool, window, cx));
        first.is_some() || opened
    }

    /// Opens the editor of `of` on what was typed for it, in view on `page`.
    pub fn show_words(
        &mut self,
        of: DossierText,
        page: Option<&ScrollHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match of {
            DossierText::NewImport(_) => self.file_of(of).map(Target::New),
            DossierText::Import(asset) => Some(Target::Existing(asset)),
            _ => {
                (self.pool).update(cx, |pool, cx| pool.show_words(of, page, window, cx));
                return;
            }
        };
        let open = |target: &Target| matches!(&self.form, Some((open, _)) if open == target);
        if let Some(target) = target.filter(|target| !open(target)) {
            let (name, draft) = match &target {
                Target::New(path) => (file_name(path), None),
                Target::Existing(asset) => match self.stored(*asset) {
                    Some(stored) => stored,
                    None => return,
                },
            };
            self.open_form(target, name, draft, window, cx);
        }
        self.shown_words = page.map(reveal);
        if page.is_some() {
            (self.detail).update(cx, |detail, cx| detail.focus(window, cx));
        }
        cx.notify();
    }

    /// *Cancel* or *Discard*: what was typed for `of` goes.
    pub fn discard(&mut self, of: DossierText, window: &mut Window, cx: &mut Context<Self>) {
        self.aside.forget(of);
        if (self.form.as_ref()).is_some_and(|(target, _)| target.text() == of) {
            self.close_form(window, cx);
        }
        (self.pool).update(cx, |pool, cx| pool.discard(of, window, cx));
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn field_for_tests(&self, of: DossierText, cx: &App) -> Option<Entity<InputState>> {
        match of {
            DossierText::NewImport(_) | DossierText::Import(_) => {
                (self.form.as_ref()?.0.text() == of).then(|| self.credit.clone())
            }
            of => self.pool.read(cx).field_for_tests(of),
        }
    }

    /// The first declared import and the first own footage.
    #[cfg(test)]
    pub(crate) fn assets_for_tests(&self) -> [MediaAssetId; 2] {
        let media = self.media.as_ref().unwrap();
        [media.declared[0].asset.id, media.own_footage[0].asset.id]
    }

    /// Chooses `path` to import, as the file dialog answers.
    #[cfg(test)]
    pub(crate) fn choose_for_tests(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = file_name(&path);
        self.open_form(Target::New(path), name, None, window, cx);
    }

    /// Opens the first declared import's form.
    #[cfg(test)]
    pub(crate) fn edit_first_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asset = self.media.as_ref().unwrap().declared[0].asset.clone();
        self.open_form(Target::Existing(asset.id), String::new(), None, window, cx);
        (self.credit).update(cx, |credit, cx| credit.set_value("Ana, 2026", window, cx));
    }

    #[cfg(test)]
    pub(crate) fn said_for_tests(&self) -> String {
        match &self.said {
            Some(Said::Done(text)) => format!("{text:?}"),
            Some(Said::Error(says) | Said::Refused(says)) => says.to_string(),
            None => String::new(),
        }
    }

    /// Presses *Declare* with the form as it is.
    #[cfg(test)]
    pub(crate) fn press_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
    }

    /// Why the open form was not taken.
    #[cfg(test)]
    pub(crate) fn refused_for_tests(&self) -> Option<SharedString> {
        match &self.said {
            Some(Said::Refused(says)) => Some(says.clone()),
            _ => None,
        }
    }

    /// Ticks the confirmation and presses *Import*.
    #[cfg(test)]
    pub(crate) fn save_for_tests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.basis = BasisKind::Permission;
        self.confirmed = true;
        (self.detail).update(cx, |detail, cx| detail.set_value("Ana", window, cx));
        self.save(window, cx);
    }

    /// The name of what `words` were typed in.
    pub fn name_of(&self, words: &Words, cx: &App) -> String {
        let name = match words.0 {
            DossierText::NewImport(_) => self.file_of(words.0).map(|file| file_name(&file)),
            DossierText::Import(asset) => self.stored(asset).map(|(name, _)| name),
            _ => return self.pool.read(cx).name_of(words, cx),
        };
        let bardo = self.bardo.read(cx);
        match name {
            Some(name) => bardo.text_with(Text::UnsavedBasis, &[("said", &named(&name))]),
            None => bardo.text(Text::DeclaredBasis).into_owned(),
        }
    }
}

fn file_name(path: &std::path::Path) -> String {
    let name = path.file_name();
    name.map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Render for DossierMediaPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Why the open form was refused stands in it, over its buttons.
        let said = self.render_said(cx).filter(|_| !self.form_refused());
        let media = self.media.clone().unwrap_or_default();
        let form = self.form.clone();
        let form_for_new = form
            .as_ref()
            .filter(|(target, _)| matches!(target, Target::New(_)))
            .map(|(_, name)| self.render_form(name, false, cx));
        let form_for = |asset: MediaAssetId| {
            form.as_ref()
                .filter(|(target, _)| *target == Target::Existing(asset))
                .map(|(_, name)| name.clone())
        };
        let declared: Vec<AnyElement> = media
            .declared
            .iter()
            .flat_map(|item| {
                let mut shown = vec![self.render_declared(item, cx)];
                if let Some(name) = form_for(item.asset.id) {
                    shown.push(self.render_form(&name, true, cx));
                }
                shown
            })
            .collect();
        let own: Vec<AnyElement> = media
            .own_footage
            .iter()
            .flat_map(|footage| {
                let mut shown = vec![self.render_own(footage, cx)];
                if let Some(name) = form_for(footage.asset.id) {
                    shown.push(self.render_form(&name, true, cx));
                }
                shown
            })
            .collect();
        let credits: Vec<AnyElement> = media
            .credits
            .iter()
            .map(|item| self.render_credit(item, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = |text: Text| {
            div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, text))
        };
        let busy = self.form.is_some() || self.is_importing();
        let add = kit::anchor(
            TourAnchor::Control(Control::DossierDeclare),
            kit::button_with_icon(
                "declared-add",
                IconName::Plus,
                tr(bardo, Text::DeclaredAdd),
                kit::Rank::Secondary,
            )
            .disabled(busy)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.choose_file(window, cx))),
        )
        .into_any_element();
        let held_note = kit::notice(Tone::Info, tr(bardo, Text::DeclaredHeldNote), cx);
        let (declared_none, own_none, credits_none) = (
            muted(Text::DeclaredNone),
            muted(Text::OwnFootageNone),
            muted(Text::CreditsOnScreenNone),
        );
        let (declared_count, own_count, credits_count) = (
            media.declared.len(),
            media.own_footage.len(),
            media.credits.len(),
        );
        let declare = self.section(
            Section::Declared,
            declared_count,
            Some(add),
            |card| {
                card.child(held_note)
                    .children(form_for_new)
                    .when(declared_count == 0, |card| card.child(declared_none))
                    .children(declared)
            },
            cx,
        );
        let own_card = self.section(
            Section::OwnFootage,
            own_count,
            None,
            |card| {
                card.when(own_count == 0, |card| card.child(own_none))
                    .children(own)
            },
            cx,
        );
        let credits_card = self.section(
            Section::Credits,
            credits_count,
            None,
            |card| {
                card.when(credits_count == 0, |card| card.child(credits_none))
                    .children(credits)
            },
            cx,
        );
        v_flex()
            .gap_4()
            .children(said)
            .child(self.pool.clone())
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierDeclared),
                declare,
            ))
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierOwnFootage),
                own_card,
            ))
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierCreditsOnScreen),
                credits_card,
            ))
    }
}

#[cfg(test)]
mod tests;
