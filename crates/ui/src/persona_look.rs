//! The Look section of the persona form: the character the persona
//! appears as in performed clips. Shows the look and a drawing waiting for
//! review beside it, draws one from a description (with the budget
//! question), imports a photo of the user once they confirm it shows them,
//! and marks the look realistic or removes it. Where a take model takes
//! looks from its provider's asset library (BytePlus), it also keeps the
//! asset id that stands for the look. Rules, storage and the drawing job
//! live in `bardo_app`; this file maps them to the screen.

use std::sync::Arc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    ImageFormat, JobFailureKind, JobId, JobState, LibraryItem, LookAssetKind, LookImageError,
    LookSource, PersonaId, PersonaLook, Provider,
};
use bardo_app::{Bardo, BudgetConsent, LookError, LookView, SpendEstimate, Text};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, Image, ObjectFit, PathPromptOptions,
    SharedString, Subscription, Task, Window, div, img,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::library::Began;
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};

/// How often a drawing in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The width of a look's picture; its frame is 2:3.
const PICTURE_WIDTH: f32 = 120.;

/// What the section says after the last action.
#[derive(Clone, Copy)]
enum Notice {
    Kept,
    Imported,
    Removed,
    AssetSaved,
    AssetRemoved,
    /// The action failed, and, for a refused photo, why.
    Error(Text, Option<LookImageError>),
}

/// A look ready to show: the stored look and its decoded picture.
struct Shown {
    look: PersonaLook,
    picture: Arc<Image>,
}

impl Shown {
    fn of(look: PersonaLook) -> Self {
        let format = match look.image.format() {
            ImageFormat::Jpeg => gpui_kit::ImageFormat::Jpeg,
            ImageFormat::Png | ImageFormat::Webp => gpui_kit::ImageFormat::Png,
        };
        let picture = Arc::new(Image::from_bytes(format, look.image.bytes().to_vec()));
        Self { look, picture }
    }
}

pub struct LookSection {
    bardo: Entity<Bardo>,
    /// The persona being edited; `None` while creating one.
    persona: Option<PersonaId>,
    /// The section's facts, without the pictures (kept in `look` and
    /// `pending`, decoded once).
    view: Option<LookView>,
    /// The section could not be read.
    load_failed: bool,
    /// Its narrator is a linked copy: the look is the original's.
    linked: bool,
    /// The drawing job last seen, by id and state: the section reloads
    /// when it moves, not on every other job's progress.
    seen_job: Option<(JobId, JobState)>,
    /// A finished job whose outcome the user moved past (kept, discarded,
    /// imported or removed a look since): its line no longer shows.
    dismissed: Option<JobId>,
    look: Option<Shown>,
    pending: Option<Shown>,
    description: Entity<TextareaState>,
    /// The description the last drawing was asked with: its job has it.
    asked_with: Option<String>,
    description_error: Option<Text>,
    /// The asset id typed for the look, and the kind picked for it.
    asset_id: Entity<InputState>,
    asset_kind: Option<LookAssetKind>,
    /// A drawing past the budget, waiting for the user's answer.
    ask: Option<SpendEstimate>,
    /// The import card is open, with whether the user ticked that the
    /// photo shows them.
    importing: Option<bool>,
    /// Removing the look waits for the user's confirmation.
    removing: bool,
    notice: Option<Notice>,
    /// The photo dialog that is open.
    dialog: Option<Task<()>>,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Began> for LookSection {}

impl LookSection {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let description = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 6));
        let asset_id = cx.new(|cx| InputState::new(window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![
            cx.subscribe(&description, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.description_error = None;
                    this.ask = None;
                    cx.notify();
                }
            }),
            cx.observe_in(&bardo, window, |this, _, window, cx| {
                this.relabel(window, cx)
            }),
            cx.subscribe(&asset_id, |this, _, event, cx| {
                if matches!(event, InputEvent::Change)
                    && matches!(this.notice, Some(Notice::Error(..)))
                {
                    this.notice = None;
                    cx.notify();
                }
            }),
        ];
        let revision = bardo.read(cx).jobs_revision();
        let mut section = Self {
            bardo,
            persona: None,
            view: None,
            load_failed: false,
            linked: false,
            seen_job: None,
            dismissed: None,
            look: None,
            pending: None,
            description,
            asked_with: None,
            description_error: None,
            asset_id,
            asset_kind: None,
            ask: None,
            importing: None,
            removing: false,
            notice: None,
            dialog: None,
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        section.relabel(window, cx);
        section
    }

    #[cfg(test)]
    pub(crate) fn description_for_tests(&self) -> Entity<TextareaState> {
        self.description.clone()
    }

    /// Shows the look of `persona`, or the note to save it first. The one
    /// already on show is read again: its narrator has a form elsewhere too.
    pub fn show(
        &mut self,
        persona: Option<PersonaId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.persona != persona;
        self.persona = persona;
        if changed {
            self.asked_with = None;
            self.description_error = None;
            self.ask = None;
            self.importing = None;
            self.removing = false;
            self.notice = None;
            self.dialog = None;
            self.asset_kind = None;
            self.asset_id
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        let untouched = self.description.read(cx).value().trim() == self.first_description().trim();
        self.load(cx);
        // Start from what the look was drawn from, to vary it.
        let drawn = self.first_description();
        if changed || (untouched && self.description.read(cx).value().trim() != drawn.trim()) {
            self.ask = None;
            self.description
                .update(cx, |input, cx| input.set_value(drawn, window, cx));
        }
        cx.notify();
    }

    /// What the description starts from: what the look was drawn from.
    fn first_description(&self) -> String {
        [&self.pending, &self.look]
            .into_iter()
            .flatten()
            .find_map(|shown| shown.look.drawing.as_ref())
            .map(|drawing| drawing.description.clone())
            .unwrap_or_default()
    }

    /// Whether the description is a look's, or that of a drawing asked for
    /// that did not end without one.
    fn description_is_kept(&self, cx: &App) -> bool {
        let typed = self.description.read(cx).value();
        let failed = (self.view.as_ref())
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| matches!(job.state(), JobState::Failed | JobState::Cancelled));
        typed.trim() == self.first_description().trim()
            || (!failed && self.asked_with.as_deref() == Some(typed.as_str()))
    }

    /// The first field typed in and not used yet.
    pub fn to_save(&self, cx: &App) -> kit::LeadTo {
        match self.description_is_kept(cx) {
            true => kit::LeadTo::field(&self.asset_id, cx),
            false => kit::LeadTo::field(&self.description, cx),
        }
    }

    /// Whether something typed here was not used yet.
    pub fn unsaved(&self, cx: &App) -> bool {
        self.persona.is_some()
            && (!self.description_is_kept(cx) || !self.asset_id.read(cx).value().trim().is_empty())
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = tr(self.bardo.read(cx), Text::LookDescriptionPlaceholder);
        self.description.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let placeholder = tr(self.bardo.read(cx), Text::LookAssetIdPlaceholder);
        self.asset_id.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(persona) = self.persona else {
            self.view = None;
            self.look = None;
            self.pending = None;
            return;
        };
        let item = LibraryItem::Narrator(persona);
        let sharing = self.bardo.read(cx).item_sharing(item);
        self.linked = sharing.is_ok_and(|state| state.sharing.is_linked());
        match self.bardo.read(cx).persona_look(persona) {
            Ok(mut view) => {
                // Decode a picture only when it changed.
                let same = |shown: &Option<Shown>, look: &Option<PersonaLook>| match (shown, look) {
                    (Some(shown), Some(look)) => shown.look == *look,
                    (None, None) => true,
                    _ => false,
                };
                if !same(&self.look, &view.look) {
                    self.look = view.look.clone().map(Shown::of);
                }
                if !same(&self.pending, &view.pending) {
                    self.pending = view.pending.clone().map(Shown::of);
                }
                // The pictures live in `look` and `pending`; the view is
                // cloned on every render.
                view.look = None;
                view.pending = None;
                self.seen_job = view.job.as_ref().map(|job| (job.id(), job.state()));
                self.view = Some(view);
                self.load_failed = false;
            }
            Err(_) => {
                self.view = None;
                self.look = None;
                self.pending = None;
                self.load_failed = true;
            }
        }
    }

    /// Reloads when this persona's drawing job moved.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let Some(persona) = self.persona else {
            return;
        };
        let revision = self.bardo.read(cx).jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let job = self
            .bardo
            .read(cx)
            .persona_look_job(persona)
            .map(|job| (job.id(), job.state()));
        if job != self.seen_job {
            self.load(cx);
            cx.notify();
        }
    }

    /// The latest job's outcome no longer applies.
    fn dismiss_job(&mut self) {
        self.dismissed = self
            .view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .map(|job| job.id());
    }

    fn fail(&mut self, error: &LookError, cx: &mut Context<Self>) {
        if let LookError::Description(error) = error {
            self.description_error = Some(Text::LookDescriptionError(*error));
        } else {
            self.notice = Some(Notice::Error(error.message(), error.image_error()));
        }
        cx.notify();
    }

    /// Draws a look from the description; past the budget, asks first
    /// unless `consent` says the user already agreed.
    fn draw(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        let description = self.description.read(cx).value().to_string();
        self.notice = None;
        self.ask = None;
        match self
            .bardo
            .read(cx)
            .draw_look(persona, &description, consent)
        {
            Ok(_) => {
                self.description_error = None;
                self.asked_with = Some(description);
                self.load(cx);
            }
            Err(LookError::OverBudget(estimate)) => self.ask = Some(estimate),
            Err(error) => self.fail(&error, cx),
        }
        cx.notify();
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        match self.bardo.read(cx).keep_drawn_look(persona) {
            Ok(_) => {
                self.dismiss_job();
                self.notice = Some(Notice::Kept);
            }
            Err(error) => self.fail(&error, cx),
        }
        self.load(cx);
        cx.notify();
    }

    fn discard(&mut self, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        self.notice = None;
        match self.bardo.read(cx).discard_drawn_look(persona) {
            Ok(()) => self.dismiss_job(),
            Err(error) => self.fail(&error, cx),
        }
        self.load(cx);
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        self.removing = false;
        match self.bardo.read(cx).remove_look(persona) {
            Ok(()) => {
                self.dismiss_job();
                self.notice = Some(Notice::Removed);
            }
            Err(error) => self.fail(&error, cx),
        }
        self.load(cx);
        cx.notify();
    }

    fn set_realistic(&mut self, realistic: bool, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        self.notice = None;
        if let Err(error) = self.bardo.read(cx).set_look_realistic(persona, realistic) {
            self.fail(&error, cx);
        }
        self.load(cx);
        cx.notify();
    }

    /// Asks for the photo, then makes it the look.
    fn choose_photo(&mut self, cx: &mut Context<Self>) {
        cx.emit(Began);
        let (Some(persona), Some(shows_me)) = (self.persona, self.importing) else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::LookImportDialog)),
        });
        self.notice = None;
        self.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match chosen {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            match this.bardo.read(cx).import_look(persona, path, shows_me) {
                                Ok(_) => {
                                    this.importing = None;
                                    this.dismiss_job();
                                    this.notice = Some(Notice::Imported);
                                }
                                Err(error) => this.fail(&error, cx),
                            }
                            this.load(cx);
                        }
                    }
                    Ok(Ok(None)) | Err(_) => {}
                    Ok(Err(_)) => {
                        this.notice = Some(Notice::Error(Text::FileDialogFailed, None));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The kept look, for the narrator's heading.
    pub fn head_picture(&self, cx: &App) -> Option<AnyElement> {
        let Shown { look, picture } = self.look.as_ref()?;
        let size = (look.image.width(), look.image.height());
        Some(kit::head_picture(picture.clone(), size, cx))
    }

    /// A look's picture in its 2:3 frame.
    fn picture(shown: &Shown, cx: &App) -> AnyElement {
        div()
            .flex_none()
            .w(kit::fixed(PICTURE_WIDTH))
            .h(kit::fixed(PICTURE_WIDTH * 1.5))
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                img(shown.picture.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    }

    /// The description a look was drawn from, small under its tag.
    fn drawn_from(bardo: &Bardo, look: &PersonaLook, cx: &App) -> Option<AnyElement> {
        let drawing = look
            .drawing
            .as_ref()
            .filter(|d| !d.description.is_empty())?;
        Some(
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(bardo.text_with(
                    Text::LookFromDescription,
                    &[("description", &drawing.description)],
                )))
                .into_any_element(),
        )
    }

    fn render_look(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let Some(shown) = &self.look else {
            return div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::LookEmpty))
                .into_any_element();
        };
        let look = &shown.look;
        let tag = match look.source {
            LookSource::Drawn => kit::chip(Tone::Neutral, tr(bardo, Text::LookDrawnTag), cx),
            LookSource::Imported => kit::chip(Tone::Info, tr(bardo, Text::LookImportedTag), cx),
        };
        let realistic = h_flex()
            .gap_1()
            .items_center()
            .child(
                kit::checkbox(
                    "persona-look-realistic",
                    tr(bardo, Text::LookRealistic),
                    look.realistic,
                )
                .min_w_0()
                // A photo of you is a real person.
                .disabled(self.linked || look.source == LookSource::Imported)
                .on_click(
                    cx.listener(|this, checked: &bool, _, cx| this.set_realistic(*checked, cx)),
                ),
            )
            .child(guide::info(
                bardo,
                "persona-look-realistic-info",
                tr(bardo, Text::LookRealisticHint),
                guide::refs::PERSONAS_LOOK,
            ));
        let remove: AnyElement = if self.removing {
            v_flex()
                .gap_2()
                .child(div().text_body().child(tr(
                    bardo,
                    match look.source {
                        LookSource::Drawn => Text::LookRemoveConfirm,
                        LookSource::Imported => Text::LookRemovePhotoConfirm,
                    },
                )))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            kit::button(
                                "confirm-remove-look",
                                tr(bardo, Text::LookRemoveYes),
                                kit::Rank::Danger,
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove(cx))),
                        )
                        .child(
                            kit::button(
                                "cancel-remove-look",
                                tr(bardo, Text::LookCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.removing = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            h_flex()
                .child(kit::line_start(
                    kit::button("remove-look", tr(bardo, Text::LookRemove), kit::Rank::Quiet)
                        .disabled(self.linked)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.removing = true;
                            this.notice = None;
                            cx.notify();
                        })),
                ))
                .into_any_element()
        };
        h_flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .child(Self::picture(shown, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(kit::scaled(200.))
                    .gap_2()
                    .child(h_flex().child(tag))
                    .children(Self::drawn_from(bardo, look, cx))
                    .child(realistic)
                    .child(remove),
            )
            .into_any_element()
    }

    /// The drawing waiting for review, with Keep and Discard.
    fn render_pending(&self, shown: &Shown, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        kit::well(cx)
            .p_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .child(Self::picture(shown, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(kit::scaled(200.))
                            .gap_2()
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .child(tr(bardo, Text::LookPendingTitle)),
                            )
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(tr(bardo, Text::LookPendingHint)),
                            )
                            .children(Self::drawn_from(bardo, &shown.look, cx))
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(
                                        kit::button(
                                            "keep-look",
                                            tr(bardo, Text::LookKeep),
                                            kit::Lead::Decision,
                                        )
                                        .on_click(
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.keep(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        kit::button(
                                            "discard-look",
                                            tr(bardo, Text::LookDiscard),
                                            kit::Rank::Quiet,
                                        )
                                        .on_click(
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.discard(cx)
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// What the latest drawing is doing, or why it did not finish.
    fn render_job(&self, view: &LookView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let job = view.job.as_ref()?;
        if self.dismissed == Some(job.id()) {
            return None;
        }
        let line = match job.state() {
            JobState::Queued | JobState::Running => {
                return Some(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(div().text_body().text_color(theme.muted_foreground).child(
                            bardo.text_with(
                                Text::LookDrawing,
                                &[("pictures", &bardo.picture_maker(None).0)],
                            ),
                        ))
                        .into_any_element(),
                );
            }
            JobState::Done => return None,
            JobState::Cancelled => kit::notice(Tone::Neutral, tr(bardo, Text::LookStopped), cx),
            JobState::Failed => match job.failure() {
                Some(failure) if failure.kind == JobFailureKind::Declined => kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::LookDeclined, &[("reason", &failure.detail)]),
                    cx,
                ),
                _ => kit::notice(Tone::Danger, tr(bardo, Text::LookFailed), cx),
            },
        };
        Some(line.into_any_element())
    }

    fn render_draw(&self, view: &LookView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let drawing = view.is_drawing();
        let again = self.look.is_some() || self.pending.is_some();
        let ask = self.ask.as_ref().map(|estimate| {
            budget_question(
                "persona-look-budget",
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
        let error = self
            .description_error
            .map(|error| kit::field_refusal(error, bardo, cx));
        v_flex()
            .gap_2()
            .child(kit::field(
                tr(bardo, Text::LookDescription),
                None,
                kit::text_area(&self.description)
                    .read_only(self.linked)
                    .into_any_element(),
                error.map(IntoElement::into_any_element),
            ))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(bardo.text_with(
                        Text::LookDrawHint,
                        &[
                            ("n", &view.template.number.to_string()),
                            ("pictures", &bardo.picture_maker(None).0),
                        ],
                    ))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::paid(
                            "draw-look",
                            tr(
                                bardo,
                                if again {
                                    Text::LookDrawAgain
                                } else {
                                    Text::LookDraw
                                },
                            ),
                            kit::Rank::Secondary,
                            usual_price(bardo, &view.estimate),
                        )
                        .loading(drawing)
                        .disabled(drawing || self.ask.is_some() || self.linked)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.draw(BudgetConsent::Ask, cx),
                        )),
                    )
                    .when(self.importing.is_none(), |row| {
                        row.child(
                            kit::button(
                                "import-look",
                                tr(bardo, Text::LookImport),
                                kit::Rank::Quiet,
                            )
                            .disabled(self.linked)
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.importing = Some(false);
                                    this.notice = None;
                                    cx.notify();
                                },
                            )),
                        )
                    }),
            )
            .children(ask)
            .into_any_element()
    }

    /// The photo import: what the photo must be, and the user's word that
    /// it shows them.
    fn render_import(&self, shows_me: bool, cx: &mut Context<Self>) -> AnyElement {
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
                    .child(tr(bardo, Text::LookImportTitle)),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::LookImportHint)),
            )
            .child(
                kit::checkbox(
                    "persona-look-shows-me",
                    tr(bardo, Text::LookShowsMe),
                    shows_me,
                )
                .min_w_0()
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.importing = Some(*checked);
                    cx.notify();
                })),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::button(
                            "choose-look-photo",
                            tr(bardo, Text::LookChoosePhoto),
                            kit::Rank::Secondary,
                        )
                        .disabled(!shows_me || self.dialog.is_some())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_photo(cx))),
                    )
                    .child(
                        kit::button(
                            "cancel-look-import",
                            tr(bardo, Text::LookCancel),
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

    /// Saves the typed asset id, of the picked kind, for the look.
    fn save_asset(
        &mut self,
        provider: Provider,
        kind: LookAssetKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        let typed = self.asset_id.read(cx).value().to_string();
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_look_asset(persona, provider, kind, &typed);
            cx.notify();
            result
        });
        match result {
            Ok(_) => {
                self.notice = Some(Notice::AssetSaved);
                self.asset_id
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => self.fail(&error, cx),
        }
        self.load(cx);
        cx.notify();
    }

    fn remove_asset(&mut self, provider: Provider, cx: &mut Context<Self>) {
        cx.emit(Began);
        let Some(persona) = self.persona else {
            return;
        };
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_look_asset(persona, provider);
            cx.notify();
            result
        });
        match result {
            Ok(()) => self.notice = Some(Notice::AssetRemoved),
            Err(error) => self.fail(&error, cx),
        }
        self.load(cx);
        cx.notify();
    }

    /// Each asset library that can stand for the look: the asset it holds,
    /// or the kind and id to give it.
    fn render_assets(&self, view: &LookView, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(shown) = &self.look else {
            return Vec::new();
        };
        let source = shown.look.source;
        let kinds = LookAssetKind::for_source(source);
        let picked = self
            .asset_kind
            .filter(|kind| kinds.contains(kind))
            .unwrap_or(kinds[0]);
        let mut wells = Vec::new();
        for (provider, held) in view.assets.clone() {
            let bardo = self.bardo.read(cx);
            let muted = cx.theme().muted_foreground;
            let header = h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::LookAssetTitle)),
                )
                .child(guide::info(
                    bardo,
                    "persona-look-asset-info",
                    tr(bardo, Text::LookAssetHint),
                    guide::refs::PERSONAS_LOOK_ASSET,
                ));
            let body: AnyElement = match held {
                Some(asset) => {
                    h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(div().min_w_0().text_body().child(SharedString::from(
                            bardo.text_with(
                                Text::LookAssetHeld,
                                &[
                                    ("kind", &bardo.text(Text::LookAssetKindName(asset.kind))),
                                    ("id", &asset.id),
                                ],
                            ),
                        )))
                        .child(
                            kit::button(
                                ("remove-look-asset", provider as usize),
                                tr(bardo, Text::LookAssetRemove),
                                kit::Rank::Quiet,
                            )
                            .disabled(self.linked)
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.remove_asset(provider, cx),
                            )),
                        )
                        .into_any_element()
                }
                None => {
                    let kind_picker = h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .min_w_0()
                                .text_caption()
                                .text_color(muted)
                                .child(tr(bardo, Text::LookAssetKindLabel)),
                        )
                        .child(kit::choices(
                            "look-asset-kind",
                            kinds
                                .iter()
                                .map(|kind| tr(bardo, Text::LookAssetKindName(*kind)))
                                .map(|name| kit::Segment::from(name).disabled(self.linked)),
                            kinds.iter().position(|kind| *kind == picked),
                            cx.listener(move |this, picked: &usize, _, cx| {
                                this.asset_kind = kinds.get(*picked).copied();
                                cx.notify();
                            }),
                            cx,
                        ));
                    v_flex()
                        .gap_2()
                        .child(kind_picker)
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(kit::scaled(200.))
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_caption()
                                                .text_color(muted)
                                                .child(tr(bardo, Text::LookAssetIdLabel)),
                                        )
                                        .child(
                                            kit::input(&self.asset_id)
                                                .called(tr(bardo, Text::LookAssetIdLabel))
                                                .read_only(self.linked)
                                                .small(),
                                        ),
                                )
                                .child(
                                    h_flex().items_end().child(
                                        kit::button(
                                            ("save-look-asset", provider as usize),
                                            tr(bardo, Text::LookAssetSave),
                                            kit::Rank::Secondary,
                                        )
                                        .disabled(self.linked)
                                        .on_click(
                                            cx.listener(move |this, _: &ClickEvent, window, cx| {
                                                this.save_asset(provider, picked, window, cx)
                                            }),
                                        ),
                                    ),
                                ),
                        )
                        .into_any_element()
                }
            };
            wells.push(
                kit::well(cx)
                    .p_3()
                    .gap_2()
                    .child(header)
                    .child(body)
                    .into_any_element(),
            );
        }
        wells
    }

    fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let notice = self.notice?;
        let (tone, text, reason) = match notice {
            Notice::Kept => (Tone::Success, Text::LookKept, None),
            Notice::Imported => (Tone::Success, Text::LookImported, None),
            Notice::Removed => (Tone::Neutral, Text::LookRemoved, None),
            Notice::AssetSaved => (Tone::Success, Text::LookAssetSaved, None),
            Notice::AssetRemoved => (Tone::Neutral, Text::LookAssetRemoved, None),
            Notice::Error(text, reason) => (Tone::Danger, text, reason),
        };
        let reason = reason.map(|reason| {
            let (width, height) = match reason {
                LookImageError::TooSmall { width, height }
                | LookImageError::TooLarge { width, height }
                | LookImageError::Shape { width, height } => (width, height),
                LookImageError::NotAnImage | LookImageError::FileTooLarge(_) => (0, 0),
            };
            let megabytes = match reason {
                LookImageError::FileTooLarge(bytes) => bytes.div_ceil(1_000_000),
                _ => 0,
            };
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(bardo.text_with(
                    Text::LookImageReason(reason),
                    &[
                        ("width", &width.to_string()),
                        ("height", &height.to_string()),
                        ("mb", &megabytes.to_string()),
                    ],
                )))
        });
        Some(
            v_flex()
                .gap(kit::scaled(2.))
                .child(kit::said(tone, text, bardo, cx))
                .children(reason)
                .into_any_element(),
        )
    }
}

impl Render for LookSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.bardo.read(cx);
        let header = h_flex()
            .gap_1()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, Text::LookTitle)),
            )
            .child(guide::info(
                bardo,
                "persona-look-info",
                tr(bardo, Text::LookHint),
                guide::refs::PERSONAS_LOOK,
            ));
        let card = kit::card(cx).p_4().gap_3().child(header);
        let Some(view) = self.view.clone() else {
            let text = if self.persona.is_none() {
                Text::LookSaveFirst
            } else if self.load_failed {
                Text::LookNotLoaded
            } else {
                Text::PersonaNotFound
            };
            return card.child(
                div()
                    .text_body()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(self.bardo.read(cx), text)),
            );
        };
        let look = self.render_look(cx);
        let assets = self.render_assets(&view, cx);
        let pending = self
            .pending
            .as_ref()
            .map(|shown| self.render_pending(shown, cx));
        let job = self.render_job(&view, cx);
        let draw = self.render_draw(&view, cx);
        let import = self
            .importing
            .map(|shows_me| self.render_import(shows_me, cx));
        let notice = self.render_notice(cx);
        card.child(look)
            .children(assets)
            .children(pending)
            .children(job)
            .child(draw)
            .children(import)
            .children(notice)
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{CopyKind, ProjectDraft};
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::form_tests::screen;
    use crate::headless;

    #[gpui_kit::test]
    fn a_description_is_unsaved_until_a_drawing_has_it(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let bardo = headless::showcase(folder.path());
        let persona = bardo.personas().unwrap()[0].id;
        let (look, cx) = screen(bardo, LookSection::new, cx);
        let unsaved = |look: &LookSection, cx: &mut Context<LookSection>| look.unsaved(cx);
        look.update_in(cx, |look, window, cx| {
            look.show(Some(persona), window, cx);
            assert!(!unsaved(look, cx), "as it was opened");
            look.description
                .update(cx, |input, cx| input.set_value("grey coat", window, cx));
            assert!(unsaved(look, cx), "typed");
            // As a drawing asked for with it leaves it.
            look.asked_with = Some("grey coat".into());
            assert!(!unsaved(look, cx), "the drawing has it");
            look.description
                .update(cx, |input, cx| input.set_value("red coat", window, cx));
            assert!(unsaved(look, cx), "typed after it");
        });
    }
    /// The look of a linked copy is its original's: its description took
    /// text that nothing could use (issue #1078).
    #[gpui_kit::test]
    fn a_linked_copys_look_takes_no_text(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let bardo = headless::showcase(folder.path());
        let here = bardo.open_project().unwrap().unwrap().id;
        let there = bardo
            .create_project(ProjectDraft {
                name: "Camping".into(),
                ..ProjectDraft::default()
            })
            .unwrap();
        let global = bardo.personas().unwrap()[0].id;
        let own = bardo
            .duplicate_persona_into(global, Some(there.id))
            .unwrap();
        let own = LibraryItem::Narrator(own.id);
        bardo.set_item_shareable(own, true).unwrap();
        let name = Some("Camper");
        let copied = bardo.import_item_into(own, here, CopyKind::Linked, name);
        let LibraryItem::Narrator(copy) = copied.unwrap() else {
            panic!("a narrator");
        };
        let (look, cx) = screen(bardo, LookSection::new, cx);
        for (persona, takes) in [(copy, false), (global, true)] {
            let before = look.update_in(cx, |look, window, cx| {
                look.show(Some(persona), window, cx);
                (look.description).update(cx, |words, cx| words.focus(window, cx));
                look.description.read(cx).value().to_string()
            });
            cx.run_until_parked();
            cx.simulate_input("x");
            let after = look.read_with(cx, |look, cx| look.description.read(cx).value());
            assert_eq!(before != after.as_str(), takes, "{before} then {after}");
        }
    }
}
