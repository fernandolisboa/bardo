//! The YouTube extras of the Publish stage (#182): a long video's
//! thumbnail and chapters, in the YouTube inspector. Claude writes the
//! thumbnail's text and background prompt; the user picks a background
//! (a scene image or one drawn from the prompt), where the text sits and
//! how it looks, and saves the picture, made off the UI thread. Claude
//! splits the narration into chapters; the user renames, removes or moves
//! them and decides whether they go in the description.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    BackgroundSource, JobState, PostPart, Publication, Said, TextPlacement, ThumbnailBackground,
    ThumbnailLook, ThumbnailOutcome, ThumbnailText, TypedText, UnseenKind, VideoProjectId,
    timestamp,
};
use bardo_app::{
    Bardo, BudgetConsent, ChaptersError, Control, PostLack, Text, ThumbnailEdit, ThumbnailError,
    TourAnchor,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Div, ObjectFit, SharedString, Window, div, img};

use super::post_review::NotedField;
use super::{ProjectsScreen, muted};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};

/// How sending the thumbnail with a YouTube upload went, under the post's
/// state; nothing before it was sent.
pub(super) fn thumbnail_outcome(
    bardo: &Bardo,
    publication: &Publication,
    cx: &App,
) -> Option<AnyElement> {
    let outcome = publication.upload()?.thumbnail.as_ref()?;
    let notice = match outcome {
        ThumbnailOutcome::Set => {
            kit::notice(Tone::Success, tr(bardo, Text::UploadThumbnailSet), cx)
        }
        ThumbnailOutcome::NotAllowed => kit::notice(
            Tone::Warning,
            tr(bardo, Text::UploadThumbnailNotAllowed),
            cx,
        ),
        ThumbnailOutcome::Failed(reason) => kit::notice(
            Tone::Warning,
            bardo.text_with(Text::UploadThumbnailFailed, &[("reason", reason)]),
            cx,
        ),
    };
    Some(notice.into_any_element())
}

/// What a budget question on the thumbnail card would start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ThumbnailCall {
    Write,
    Draw,
}

/// A button of the thumbnail card, which says under itself why its press
/// did nothing (#871).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ThumbnailButton {
    Call(ThumbnailCall),
    /// *Apply*, for the typed text and prompt.
    Apply,
    /// *Save thumbnail*.
    Save,
}

impl ProjectsScreen {
    /// Reads the thumbnail and chapters cards. The text fields are refilled
    /// only when what is stored changes, so typing stays.
    pub(super) fn load_youtube(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.bardo.read(cx).thumbnail(id) {
            Ok(view) => {
                let stored = (
                    view.thumbnail.design.text.clone(),
                    view.thumbnail.prompt.clone(),
                );
                if self.thumbnail_loaded.as_ref() != Some(&stored) {
                    let (text, prompt) = self.thumbnail_typed(cx);
                    let was = self.thumbnail_loaded.take();
                    let was = was.as_ref();
                    let field = TypedText::Thumbnail(ThumbnailText::Text);
                    let was_text = was.map(|was| was.0.as_str());
                    if let Some(text) = self.unsaved.fill(field, &text, was_text, &stored.0) {
                        self.thumbnail_text
                            .update(cx, |input, cx| input.set_value(text, window, cx));
                    }
                    let field = TypedText::Thumbnail(ThumbnailText::Prompt);
                    let was_prompt = was.map(|was| was.1.as_str());
                    if let Some(prompt) = self.unsaved.fill(field, &prompt, was_prompt, &stored.1) {
                        self.thumbnail_prompt
                            .update(cx, |input, cx| input.set_value(prompt, window, cx));
                    }
                    self.thumbnail_loaded = Some(stored);
                }
                self.thumbnail = Some(view);
            }
            Err(error) => {
                self.thumbnail = None;
                self.thumbnail_error = Some(error.message());
            }
        }
        match self.bardo.read(cx).chapters(id) {
            Ok(view) => {
                // The chapter being named went, or was written again: what
                // was typed for it waits for no other.
                if let Some(start) = self.chapter_editing {
                    let row = view.rows.iter().find(|row| row.start == start);
                    if row.map(|row| row.title.clone()) != self.chapter_named(start) {
                        self.keep_unsaved(cx);
                        self.chapter_editing = None;
                    }
                }
                self.chapters = Some(view);
            }
            Err(error) => {
                self.chapters = None;
                self.chapters_error = Some(error.message());
            }
        }
    }

    pub(super) fn thumbnail_typed(&self, cx: &App) -> (String, String) {
        (
            self.thumbnail_text.read(cx).value().to_string(),
            self.thumbnail_prompt.read(cx).value().to_string(),
        )
    }

    pub(super) fn thumbnail_dirty(&self, cx: &App) -> bool {
        self.thumbnail_loaded
            .as_ref()
            .is_some_and(|loaded| *loaded != self.thumbnail_typed(cx))
    }

    pub(super) fn thumbnail_call(
        &mut self,
        call: ThumbnailCall,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.thumbnail_ask = None;
        self.thumbnail_error = None;
        self.thumbnail_refused = None;
        let Some(id) = self.project else {
            return;
        };
        let button = ThumbnailButton::Call(call);
        // What is drawn is the prompt on screen, applied or not.
        if call == ThumbnailCall::Draw
            && let Err(error) = self.apply_prompt(id, window, cx)
        {
            self.refuse_thumbnail(button, &error);
            cx.notify();
            return;
        }
        let started = {
            let bardo = self.bardo.read(cx);
            match call {
                ThumbnailCall::Write => bardo.write_thumbnail(id, consent),
                ThumbnailCall::Draw => bardo.draw_thumbnail_background(id, consent),
            }
        };
        match started {
            Ok(_) => {}
            Err(ThumbnailError::OverBudget(estimate)) => {
                self.thumbnail_ask = Some((call, estimate));
                self.thumbnail_asked.set(true);
            }
            Err(error) => self.refuse_thumbnail(button, &error),
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Says under `button` why its press did nothing, and brings the two
    /// into view.
    fn refuse_thumbnail(&mut self, button: ThumbnailButton, error: &ThumbnailError) {
        self.thumbnail_refused = Some((button, error.message()));
        self.thumbnail_asked.set(true);
    }

    /// Saves the background prompt as it is typed. The text stays as it
    /// was, typed and not applied: it changes the picture already saved.
    fn apply_prompt(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), ThumbnailError> {
        let (Some((text, stored)), Some(view)) = (&self.thumbnail_loaded, &self.thumbnail) else {
            return Ok(());
        };
        let (_, typed) = self.thumbnail_typed(cx);
        if typed == *stored {
            return Ok(());
        }
        let mut edit = ThumbnailEdit::of(&view.thumbnail);
        edit.prompt = typed;
        let text = text.clone();
        let prompt = self.bardo.read(cx).edit_thumbnail(id, edit)?.prompt;
        self.thumbnail_prompt
            .update(cx, |input, cx| input.set_value(prompt.clone(), window, cx));
        self.thumbnail_loaded = Some((text, prompt));
        self.unsaved.touched();
        Ok(())
    }

    /// Saves the thumbnail with one change applied to what is stored; the
    /// typed text and prompt are saved with "Apply".
    fn change_thumbnail(
        &mut self,
        change: impl FnOnce(&mut ThumbnailEdit),
        typed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(id), Some(view)) = (self.project, self.thumbnail.as_ref()) else {
            return;
        };
        let mut edit = ThumbnailEdit::of(&view.thumbnail);
        if typed {
            (edit.text, edit.prompt) = self.thumbnail_typed(cx);
        }
        change(&mut edit);
        match self.bardo.read(cx).edit_thumbnail(id, edit) {
            Ok(_) => {
                self.thumbnail_error = None;
                self.thumbnail_refused = None;
                if typed {
                    // Read back as stored (trimmed): the fields follow.
                    self.thumbnail_loaded = None;
                }
            }
            Err(error) => {
                self.thumbnail_error = None;
                self.thumbnail_refused = None;
                if typed {
                    self.refuse_thumbnail(ThumbnailButton::Apply, &error);
                } else {
                    self.thumbnail_error = Some(error.message());
                }
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    pub(super) fn revert_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((text, prompt)) = self.thumbnail_loaded.clone() {
            self.thumbnail_text
                .update(cx, |input, cx| input.set_value(text, window, cx));
            self.thumbnail_prompt
                .update(cx, |input, cx| input.set_value(prompt, window, cx));
        }
        self.unsaved.touched();
        self.thumbnail_error = None;
        self.thumbnail_refused = None;
        cx.notify();
    }

    /// Makes the picture off the UI thread, then records it.
    fn save_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let composer = match self.bardo.read(cx).thumbnail_composer(id) {
            Ok(composer) => composer,
            Err(error) => {
                self.refuse_thumbnail(ThumbnailButton::Save, &error);
                cx.notify();
                return;
            }
        };
        self.thumbnail_error = None;
        self.thumbnail_refused = None;
        self.thumbnail_saving = Some(cx.spawn_in(window, async move |this, cx| {
            let made = cx
                .background_executor()
                .spawn(async move { composer.run() })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.thumbnail_saving = None;
                if this.project != Some(id) {
                    return;
                }
                let saved =
                    made.and_then(|design| this.bardo.read(cx).thumbnail_composed(id, &design));
                match saved {
                    Ok(_) => this.review_what_was_saved(window, cx),
                    Err(error) => {
                        this.refuse_thumbnail(ThumbnailButton::Save, &error);
                        this.load(window, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn chapters_running(&self) -> bool {
        self.chapters
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active())
    }

    fn write_chapters(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.chapters_ask = None;
        self.chapters_error = None;
        self.chapters_refused = None;
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).write_chapters(id, consent) {
            Ok(_) => {}
            Err(ChaptersError::OverBudget(estimate)) => {
                self.chapters_ask = Some(estimate);
                self.chapters_asked.set(true);
            }
            Err(error) => {
                self.chapters_refused = Some(error.message());
                self.chapters_asked.set(true);
            }
        }
        // A name being typed waits until the chapters are written.
        self.keep_unsaved(cx);
        self.chapter_editing = None;
        self.load(window, cx);
        cx.notify();
    }

    /// Runs a change to the chapters and reads them again.
    fn change_chapters(
        &mut self,
        change: impl FnOnce(&bardo_app::Bardo, VideoProjectId) -> Result<(), ChaptersError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.chapters_refused = None;
        self.chapters_error = change(self.bardo.read(cx), id)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// The title of the chapter that starts at `start`, as saved.
    pub(super) fn chapter_named(&self, start: Duration) -> Option<String> {
        let mut rows = self.chapters.as_ref()?.rows.iter();
        rows.find(|row| row.start == start)
            .map(|row| row.title.clone())
    }

    /// The title of the chapter that starts at `start`, as a text to type.
    pub(super) fn chapter_field(&self, start: Duration) -> Option<TypedText> {
        let said = Said::of(&self.chapter_named(start)?);
        Some(TypedText::Chapter(start, said))
    }

    /// Closes the editor of the chapter at `start`, saved or left as it was.
    fn close_chapter_title(&mut self, start: Duration) {
        self.chapter_editing = None;
        if let Some(field) = self.chapter_field(start) {
            self.settle_text(field);
        }
    }

    pub(super) fn edit_chapter_title(
        &mut self,
        start: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(field), Some(title)) = (self.chapter_field(start), self.chapter_named(start))
        else {
            return;
        };
        // Another's, being typed, waits for its turn.
        self.keep_unsaved(cx);
        let title = self.text_to_edit(field, title);
        self.chapter_title
            .update(cx, |input, cx| input.set_value(title, window, cx));
        self.chapter_editing = Some(start);
        self.chapters_error = None;
        cx.notify();
    }

    /// Whether the open title of a chapter holds edits.
    pub(super) fn chapter_unsaved(&self, cx: &App) -> bool {
        let typed = self.chapter_title.read(cx).value();
        (self
            .chapter_editing
            .and_then(|start| self.chapter_named(start)))
        .is_some_and(|saved| saved.trim() != typed.trim())
    }

    pub(super) fn save_chapter_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(start) = self.chapter_editing else {
            return;
        };
        let rows = self.chapters.as_ref().map(|view| view.rows.iter());
        let Some(index) = rows.and_then(|mut rows| rows.position(|row| row.start == start)) else {
            return;
        };
        let title = self.chapter_title.read(cx).value().to_string();
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).rename_chapter(id, index, &title) {
            Ok(()) => {
                self.close_chapter_title(start);
                self.chapters_error = None;
            }
            Err(error) => self.chapters_error = Some(error.message()),
        }
        self.review_what_was_saved(window, cx);
        cx.notify();
    }

    /// A job's line on a card: a spinner while it runs, what stopped it
    /// when it failed.
    fn youtube_job(
        &self,
        job: Option<&bardo_app::bardo_domain::Job>,
        running: Text,
        stopped: Text,
        id: &'static str,
        cx: &App,
    ) -> Option<AnyElement> {
        let job = job?;
        let bardo = self.bardo.read(cx);
        match job.state() {
            JobState::Queued | JobState::Running => Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(tr(bardo, running)))
                    .into_any_element(),
            ),
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::said(Tone::Danger, stopped, bardo, cx))
                        .child(kit::failure(
                            id,
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Cancelled | JobState::Done => None,
        }
    }

    /// A card's `button` with what its press opened, if anything, right
    /// under it: a budget question, or why it did nothing. The two scroll
    /// into view as that opens, once: at the end of the view it would open
    /// out of sight (#934, #871).
    fn asked_under(
        &self,
        button: Option<impl IntoElement>,
        ask: Option<AnyElement>,
        opened: &Rc<Cell<bool>>,
        name: &'static str,
    ) -> Option<Div> {
        let asks = ask.is_some();
        (button.is_some() || asks).then(|| {
            v_flex()
                .relative()
                .gap_2()
                .children(button)
                .children(ask)
                .when(asks, |pair| {
                    pair.debug_selector(move || name.into())
                        .child(kit::reveal_once(
                            Rc::clone(opened),
                            Some(&self.publish_scroll),
                        ))
                })
        })
    }

    /// The thumbnail card of a long video's YouTube post.
    pub(super) fn render_thumbnail(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let typed_prompt = self.thumbnail_prompt.read(cx).value().to_string();
        let real_person = self.real_person_note(&typed_prompt, cx);
        let unseen = self
            .run_ahead
            .update(cx, |panel, cx| panel.unseen_mark(UnseenKind::Thumbnail, cx));
        // A Short has none: one line says so (#975).
        let view = self.thumbnail.as_ref().filter(|view| view.long)?;
        self.drawn.publish(|shown| shown.thumbnail = true);
        let bardo = self.bardo.read(cx);
        let heading = h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::ThumbnailTitle)))
            .children(unseen);
        let thumbnail = &view.thumbnail;
        let running = view.is_busy();
        let saving = self.thumbnail_saving.is_some();
        let theme = cx.theme();

        // The picture as saved, or what keeps it from going.
        let state = match (&view.picture, view.is_outdated()) {
            (Some(_), _) => kit::notice(Tone::Success, tr(bardo, Text::ThumbnailSaved), cx),
            (None, true) => kit::notice(Tone::Warning, tr(bardo, Text::ThumbnailOutdated), cx),
            (None, false) => kit::notice(Tone::Neutral, tr(bardo, Text::ThumbnailNotYetSaved), cx),
        };
        let preview = view.picture.clone().map(|path| {
            // Shrinks with a narrow inspector, the whole picture in view.
            div()
                .w_full()
                .max_w(kit::scaled(320.))
                .h(kit::scaled(180.))
                .rounded_md()
                .overflow_hidden()
                .border_1()
                .border_color(theme.border)
                .child(img(path).size_full().object_fit(ObjectFit::Contain))
        });

        let write = (!running).then(|| {
            let button = kit::paid(
                "write-thumbnail",
                tr(
                    bardo,
                    if thumbnail.generation.is_some() {
                        Text::ThumbnailRewrite
                    } else {
                        Text::ThumbnailWrite
                    },
                ),
                // The post's next step leads the stage (#984).
                kit::Rank::Secondary,
                usual_price(bardo, &view.write_estimate),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.thumbnail_call(ThumbnailCall::Write, BudgetConsent::Ask, window, cx)
            }));

            button.mark(guide::info(
                bardo,
                "thumbnail-write-info",
                tr(bardo, view.write_hint()),
                guide::refs::UPLOADING_THUMBNAIL,
            ))
        });

        // Where the text sits: a 3 × 2 grid laid out like the frame.
        let placements = kit::choices_in_columns(
            "thumbnail-placement",
            TextPlacement::ALL.map(|placement| tr(bardo, Text::TextPlacementName(placement))),
            TextPlacement::ALL
                .into_iter()
                .position(|placement| placement == thumbnail.design.placement),
            3,
            cx.listener(|this, picked: &usize, window, cx| {
                if let Some(placement) = TextPlacement::ALL.get(*picked).copied() {
                    this.change_thumbnail(|edit| edit.placement = placement, false, window, cx);
                }
            }),
            cx,
        );
        let looks = kit::choices(
            "thumbnail-look",
            ThumbnailLook::ALL.map(|look| tr(bardo, Text::ThumbnailLookName(look))),
            ThumbnailLook::ALL
                .into_iter()
                .position(|look| look == thumbnail.design.look),
            cx.listener(|this, picked: &usize, window, cx| {
                if let Some(look) = ThumbnailLook::ALL.get(*picked).copied() {
                    this.change_thumbnail(|edit| edit.look = look, false, window, cx);
                }
            }),
            cx,
        );

        // The pictures it can sit on.
        let strip: AnyElement = if view.backgrounds.is_empty() {
            muted(cx, tr(bardo, view.no_backgrounds())).into_any_element()
        } else {
            let choices =
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .children(view.backgrounds.iter().enumerate().map(|(index, choice)| {
                        let picked =
                            thumbnail.design.background.as_ref() == Some(&choice.background);
                        let background: ThumbnailBackground = choice.background.clone();
                        let label = tr(
                            bardo,
                            match background.source {
                                BackgroundSource::Drawn => Text::ThumbnailBackgroundDrawn,
                                BackgroundSource::Scene => Text::ThumbnailBackgroundScene,
                            },
                        );
                        // Which of them, by its place among those of its kind.
                        let alike = |it: &&bardo_app::BackgroundChoice| {
                            it.background.source == background.source
                        };
                        let nth = view.backgrounds[..=index].iter().filter(alike).count();
                        kit::picture_choice(
                            ("thumbnail-background", index),
                            format!("{label} {nth}"),
                            choice.path.clone(),
                            (kit::scaled_px(96.), kit::scaled_px(54.)),
                            picked,
                            cx,
                        )
                        .tipped()
                        .cursor_pointer()
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                let background = background.clone();
                                this.change_thumbnail(
                                    move |edit| edit.background = Some(background),
                                    false,
                                    window,
                                    cx,
                                )
                            },
                        ))
                    }));
            kit::grouped(kit::Ways::Both, choices)
        };
        let draw = (!running).then(|| {
            kit::paid(
                "draw-thumbnail-background",
                tr(bardo, Text::ThumbnailDraw),
                kit::Rank::Secondary,
                usual_price(bardo, &view.draw_estimate),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.thumbnail_call(ThumbnailCall::Draw, BudgetConsent::Ask, window, cx)
            }))
        });
        let dirty = self.thumbnail_dirty(cx);
        let edits = dirty.then(|| {
            kit::buttons()
                .child(
                    kit::button(
                        "apply-thumbnail",
                        tr(bardo, Text::ThumbnailApply),
                        kit::Lead::Decision,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.change_thumbnail(|_| {}, true, window, cx)
                        },
                    )),
                )
                .child(
                    kit::button(
                        "revert-thumbnail",
                        tr(bardo, Text::MetadataRevert),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| this.revert_thumbnail(window, cx),
                    )),
                )
                .child(self.unsaved_chip("thumbnail-unsaved", cx))
        });
        let save = h_flex()
            .gap_2()
            .items_center()
            .child(
                kit::button(
                    "save-thumbnail",
                    tr(bardo, Text::ThumbnailSave),
                    kit::lead_if(
                        !(saving
                            || dirty
                            || thumbnail.design.background.is_none()
                            || view.picture.is_some()),
                        kit::Lead::Decision,
                    ),
                )
                .disabled(
                    saving
                        || dirty
                        || thumbnail.design.background.is_none()
                        || view.picture.is_some(),
                )
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.save_thumbnail(window, cx)),
                ),
            )
            .when(saving, |row| {
                row.child(Spinner::new().small())
                    .child(div().text_body().child(tr(bardo, Text::ThumbnailSaving)))
            });
        let ask = self.thumbnail_ask.as_ref().map(|(call, estimate)| {
            let call = *call;
            budget_question(
                "thumbnail-budget",
                bardo,
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.thumbnail_call(call, BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.thumbnail_ask = None;
                    cx.notify();
                }),
            )
        });
        let (write_ask, draw_ask) = match self.thumbnail_ask {
            Some((ThumbnailCall::Draw, _)) => (None, ask),
            _ => (ask, None),
        };
        let refused = |button: ThumbnailButton| {
            self.thumbnail_refused
                .filter(|(refused, _)| *refused == button)
                .map(|(_, why)| kit::said(Tone::Danger, why, bardo, cx).into_any_element())
        };
        let write_ask = write_ask.or_else(|| refused(ThumbnailButton::Call(ThumbnailCall::Write)));
        let draw_ask = draw_ask.or_else(|| refused(ThumbnailButton::Call(ThumbnailCall::Draw)));
        let edits = self.asked_under(
            edits,
            refused(ThumbnailButton::Apply),
            &self.thumbnail_asked,
            "thumbnail-apply-ask",
        );
        let save = self.asked_under(
            Some(save),
            refused(ThumbnailButton::Save),
            &self.thumbnail_asked,
            "thumbnail-save-ask",
        );
        let row = |button| h_flex().gap_2().items_center().flex_wrap().child(button);
        let write = self.asked_under(
            write.map(row),
            write_ask,
            &self.thumbnail_asked,
            "thumbnail-write-ask",
        );
        let draw = self.asked_under(
            draw.map(row),
            draw_ask,
            &self.thumbnail_asked,
            "thumbnail-draw-ask",
        );
        let write_job = self.youtube_job(
            view.write_job.as_ref(),
            Text::ThumbnailWriting,
            Text::ThumbnailWriteStopped,
            "thumbnail-write-failure",
            cx,
        );
        let draw_job = self.youtube_job(
            view.draw_job.as_ref(),
            Text::ThumbnailDrawing,
            Text::ThumbnailDrawStopped,
            "thumbnail-draw-failure",
            cx,
        );
        let field = |label: Text, hint: Option<Text>, input: AnyElement| {
            v_flex()
                .gap_1()
                .child(div().text_caption().font_semibold().child(tr(bardo, label)))
                .child(kit::with_label(tr(bardo, label), input))
                .children(hint.map(|hint| muted(cx, tr(bardo, hint))))
        };

        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishThumbnail),
                v_flex()
                    .id("publish-thumbnail")
                    .gap_3()
                    .child(heading)
                    .child(state)
                    .children(preview)
                    .children(
                        self.thumbnail_error
                            .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
                    )
                    .children(write_job)
                    .children(draw_job)
                    .children(write)
                    .child(field(
                        Text::ThumbnailText,
                        Some(Text::ThumbnailTextHint),
                        self.edited_in_view(
                            NotedField::Thumbnail,
                            kit::input(&self.thumbnail_text).into_any_element(),
                        ),
                    ))
                    .children(self.render_part_notes(PostPart::Thumbnail, cx))
                    .child(field(
                        Text::ThumbnailPlacement,
                        None,
                        placements.into_any_element(),
                    ))
                    .child(field(
                        Text::ThumbnailLookLabel,
                        None,
                        looks.into_any_element(),
                    ))
                    .child(field(
                        Text::ThumbnailBackground,
                        view.background_hint(),
                        strip,
                    ))
                    .child(field(
                        Text::ThumbnailPrompt,
                        Some(Text::ThumbnailPromptHint),
                        kit::text_area(&self.thumbnail_prompt).into_any_element(),
                    ))
                    .children(real_person)
                    .children(draw)
                    .children(edits)
                    .children(save),
                Some(&self.publish_scroll),
            )
            .debug_selector(|| "thumbnail-card".into())
            .child(kit::reveal_once(
                self.led_to.of(PostLack::Thumbnail),
                Some(&self.publish_scroll),
            ))
            .into_any_element(),
        )
    }

    /// That a Short has neither chapters nor a thumbnail of its own, where a
    /// long video has the cards of both.
    pub(super) fn render_short_note(&self, cx: &App) -> Option<AnyElement> {
        let short = self.thumbnail.as_ref().is_some_and(|view| !view.long)
            || self.chapters.as_ref().is_some_and(|view| !view.long);
        short.then(|| {
            div()
                .debug_selector(|| "post-short-note".into())
                .child(muted(cx, tr(self.bardo.read(cx), Text::PostShortNote)))
                .into_any_element()
        })
    }

    /// The chapters card of a long video's YouTube post.
    pub(super) fn render_chapters(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.chapters.as_ref().filter(|view| view.long)?;
        self.drawn.publish(|shown| shown.chapters = true);
        let bardo = self.bardo.read(cx);
        let heading = h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::ChaptersTitle)))
            .when(view.edited, |row| {
                row.child(kit::chip(Tone::Info, tr(bardo, Text::ChaptersEdited), cx))
            });
        let running = self.chapters_running();
        let job = self.youtube_job(
            view.job.as_ref(),
            Text::ChaptersWriting,
            Text::ChaptersStopped,
            "chapters-failure",
            cx,
        );
        let write: Option<AnyElement> = if let Some(why) = view.why_not_written() {
            Some(kit::note_said(why, bardo, cx).into_any_element())
        } else {
            (!running).then(|| {
                let button = kit::paid(
                    "write-chapters",
                    tr(
                        bardo,
                        if view.has_chapters() {
                            Text::ChaptersRewrite
                        } else {
                            Text::ChaptersWrite
                        },
                    ),
                    // The post's next step leads the stage (#984).
                    kit::Rank::Secondary,
                    view.estimate
                        .as_ref()
                        .and_then(|estimate| usual_price(bardo, estimate)),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.write_chapters(BudgetConsent::Ask, window, cx)
                }));

                button
                    .mark(guide::info(
                        bardo,
                        "chapters-write-info",
                        tr(bardo, Text::ChaptersWriteHint),
                        guide::refs::UPLOADING_CHAPTERS,
                    ))
                    .into_any_element()
            })
        };
        let ask = self.chapters_ask.as_ref().map(|estimate| {
            budget_question(
                "chapters-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.write_chapters(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.chapters_ask = None;
                    cx.notify();
                }),
            )
        });
        let ask = ask.or_else(|| {
            let why = self.chapters_refused?;
            Some(kit::said(Tone::Danger, why, bardo, cx).into_any_element())
        });
        let rows = view.rows.iter().enumerate().map(|(index, row)| {
            let time: SharedString = match row.at {
                Some(at) => timestamp(at, view.length).into(),
                None => "–:––".into(),
            };
            let start = row.start;
            let editing = self.chapter_editing == Some(start);
            let unsaved = editing && self.chapter_unsaved(cx);
            let title: AnyElement = if editing {
                h_flex()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div().flex_1().min_w_0().child(
                            self.edited_in_view(
                                NotedField::Chapter,
                                kit::input(&self.chapter_title)
                                    .called(tr(bardo, Text::ChapterRename))
                                    .into_any_element(),
                            ),
                        ),
                    )
                    .child(
                        kit::icon_button(
                            ("save-chapter-title", index),
                            IconName::Check,
                            tr(bardo, Text::MetadataSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_chapter_title(window, cx),
                        )),
                    )
                    .child(
                        kit::icon_button(
                            ("cancel-chapter-title", index),
                            IconName::Close,
                            tr(bardo, Text::MetadataRevert),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.close_chapter_title(start);
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_w_0()
                    .text_body()
                    .child(SharedString::from(row.title.clone()))
                    .into_any_element()
            };
            let actions = (!editing).then(|| {
                h_flex()
                    .flex_none()
                    .ml_auto()
                    .gap(kit::scaled(2.))
                    .child(
                        kit::icon_button(
                            ("rename-chapter", index),
                            Lucide::Pencil,
                            tr(bardo, Text::ChapterRename),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.edit_chapter_title(start, window, cx);
                                this.chapter_title
                                    .update(cx, |input, cx| input.focus(window, cx));
                            },
                        )),
                    )
                    .child(
                        kit::icon_button(
                            ("chapter-earlier", index),
                            IconName::ArrowUp,
                            tr(bardo, Text::ChapterEarlier),
                            kit::Rank::Quiet,
                        )
                        .disabled(!row.can_move_earlier)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.change_chapters(
                                    |bardo, id| bardo.move_chapter(id, index, false),
                                    window,
                                    cx,
                                )
                            },
                        )),
                    )
                    .child(
                        kit::icon_button(
                            ("chapter-later", index),
                            IconName::ArrowDown,
                            tr(bardo, Text::ChapterLater),
                            kit::Rank::Quiet,
                        )
                        .disabled(!row.can_move_later)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.change_chapters(
                                    |bardo, id| bardo.move_chapter(id, index, true),
                                    window,
                                    cx,
                                )
                            },
                        )),
                    )
                    .child(
                        kit::icon_button(
                            ("remove-chapter", index),
                            Lucide::Trash,
                            tr(bardo, Text::ChapterRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.change_chapters(
                                    |bardo, id| bardo.remove_chapter(id, index),
                                    window,
                                    cx,
                                )
                            },
                        )),
                    )
            });
            // The buttons go under a name with too little room beside them,
            // which is said whole.
            h_flex()
                .id(("chapter-row", index))
                .flex_wrap()
                .gap_x_2()
                .items_center()
                .child(
                    h_flex()
                        .flex_1()
                        .min_w(kit::scaled(200.))
                        .gap_2()
                        .child(
                            div()
                                .w(kit::scaled(52.))
                                .flex_none()
                                .text_body()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(time),
                        )
                        .child(title),
                )
                .children(unsaved.then(|| self.unsaved_chip("chapter-unsaved", cx)))
                .when(row.at.is_none() && !view.stale, |row| {
                    row.child(kit::chip(
                        Tone::Warning,
                        tr(bardo, Text::ChapterCutAway),
                        cx,
                    ))
                })
                .children(actions)
                .into_any_element()
        });
        let include = view.has_chapters().then(|| {
            kit::checkbox(
                "chapters-include",
                tr(bardo, Text::ChaptersInclude),
                view.include,
            )
            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                let include = *checked;
                this.change_chapters(
                    move |bardo, id| bardo.include_chapters(id, include),
                    window,
                    cx,
                )
            }))
        });
        let mut warnings: Vec<AnyElement> = Vec::new();
        if view.has_chapters() {
            if view.stale {
                warnings.push(
                    kit::notice(Tone::Warning, tr(bardo, Text::ChaptersStale), cx)
                        .into_any_element(),
                );
            } else if view.length.is_zero() {
                warnings.push(muted(cx, tr(bardo, Text::ChaptersNoCut)).into_any_element());
            } else if view.include && !view.problems.is_empty() {
                let lines: Vec<String> = view
                    .problems
                    .iter()
                    .map(|problem| bardo.chapter_problem_text(*problem))
                    .collect();
                warnings.push(
                    kit::notice(
                        Tone::Warning,
                        format!("{} {}", bardo.text(Text::ChaptersLeftOut), lines.join(" ")),
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishChapters),
                v_flex()
                    .id("publish-chapters")
                    .gap_2()
                    .child(heading)
                    .children(
                        self.chapters_error
                            .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
                    )
                    .children(job)
                    .when(!view.has_chapters() && view.has_narration, |card| {
                        card.child(muted(cx, tr(bardo, Text::ChaptersEmpty)))
                    })
                    .children(rows)
                    .children(self.render_part_notes(PostPart::Chapters, cx))
                    .children(include)
                    .children(warnings)
                    .children(self.asked_under(write, ask, &self.chapters_asked, "chapters-ask")),
                Some(&self.publish_scroll),
            )
            .debug_selector(|| "chapters-card".into())
            .child(kit::reveal_once(
                self.led_to.of(PostLack::Chapters),
                Some(&self.publish_scroll),
            ))
            .into_any_element(),
        )
    }
}
