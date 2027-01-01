//! The export for ads on the Publish stage of an ad (#283): the texts an
//! ad manager asks for, the shapes to render (4:5, 1:1 and the editor's
//! other shape) with where each stands, the window each clip shows
//! through in a shape, and the export itself with its progress.
//!
//! It goes with the items acknowledged in the ad's review card, like the
//! export for networks. A shape not exported yet, or out of date, is
//! chosen until the user unticks it.

use crate::kit::Tipped as _;
use std::path::PathBuf;

use bardo_app::bardo_domain::{
    AD_HEADLINE_MAX, AD_PRIMARY_MAX, AdTexts, CROP_STEPS, CropPosition, FrameShape, JobState,
    PlacementText, TypedText, VideoProjectId, crop_window,
};
use bardo_app::{
    Bardo, PlacementClip, PlacementError, PlacementReview, PlacementShape, Stage, Text,
    placement_job_left_out, placement_job_shapes,
};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, ObjectFit, SharedString, Window, div, img, relative,
};

use super::{ProjectsScreen, muted};
use crate::appearance::look;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// How far one press moves a window, in steps of its range.
const NUDGE: u16 = CROP_STEPS / 10;

/// The export for ads as the Publish stage holds it.
pub(super) struct Placements {
    review: Option<PlacementReview>,
    /// What failed saving the texts, moving a window or starting it.
    error: Option<Text>,
    /// What kept the export from being read.
    load_error: Option<Text>,
    /// The shapes the user ticked or unticked; the others follow whether
    /// they are current.
    choices: Vec<(FrameShape, bool)>,
    /// The shape whose windows show.
    shown: Option<FrameShape>,
    primary: Entity<TextareaState>,
    headline: Entity<InputState>,
    /// The stored texts last put in the fields.
    loaded: Option<(VideoProjectId, AdTexts)>,
}

impl Placements {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ProjectsScreen>) -> Self {
        Placements {
            review: None,
            error: None,
            load_error: None,
            choices: Vec::new(),
            shown: None,
            primary: cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 5)),
            headline: cx.new(|cx| InputState::new(window, cx)),
            loaded: None,
        }
    }

    /// Forgets the last project's export.
    pub(super) fn reset(&mut self) {
        self.review = None;
        self.error = None;
        self.load_error = None;
        self.choices.clear();
        self.shown = None;
        self.loaded = None;
    }

    /// The video leaves the fields.
    pub(super) fn leave(&mut self) {
        self.loaded = None;
    }

    pub(super) fn primary(&self) -> &Entity<TextareaState> {
        &self.primary
    }

    pub(super) fn headline(&self) -> &Entity<InputState> {
        &self.headline
    }

    /// The two texts, each as typed and as saved, while there are any.
    pub(super) fn fields(&self, cx: &App) -> Option<[(String, String); 2]> {
        let (_, saved) = self.loaded.as_ref()?;
        Some([
            (
                self.primary.read(cx).value().to_string(),
                saved.primary().to_owned(),
            ),
            (
                self.headline.read(cx).value().to_string(),
                saved.headline().to_owned(),
            ),
        ])
    }

    /// The texts as the user typed them.
    fn typed(&self, cx: &App) -> AdTexts {
        AdTexts::new(
            &self.primary.read(cx).value(),
            &self.headline.read(cx).value(),
        )
    }

    /// Whether the fields differ from the stored texts.
    fn dirty(&self, cx: &App) -> bool {
        self.loaded
            .as_ref()
            .is_some_and(|(_, stored)| !stored.same_words(&self.typed(cx)))
    }

    fn chosen(&self, shape: &PlacementShape) -> bool {
        self.choices
            .iter()
            .rev()
            .find(|(picked, _)| *picked == shape.shape)
            .map_or(!shape.current, |(_, chosen)| *chosen)
    }

    fn chosen_shapes(&self) -> Vec<FrameShape> {
        self.review.as_ref().map_or_else(Vec::new, |review| {
            review
                .shapes
                .iter()
                .filter(|shape| self.chosen(shape))
                .map(|shape| shape.shape)
                .collect()
        })
    }
}

/// Whether `job` is queued or running.
fn running(job: Option<&bardo_app::bardo_domain::Job>) -> bool {
    job.is_some_and(|job| job.state().is_active())
}

/// A field's label.
fn label(text: SharedString) -> gpui_kit::Div {
    div().text_caption().font_semibold().child(text)
}

/// A small heading inside the card.
fn heading(bardo: &Bardo, text: Text) -> gpui_kit::Div {
    div().text_body().font_semibold().child(tr(bardo, text))
}

impl ProjectsScreen {
    /// Whether the ad's texts for an ad manager are the user's, so writing
    /// the post texts again asks first.
    pub(super) fn ad_texts_edited(&self) -> bool {
        self.placements
            .review
            .as_ref()
            .and_then(|review| review.texts.as_ref())
            .is_some_and(AdTexts::is_edited)
    }

    /// Reads the export for ads of `id` when it is an ad.
    fn read_placements(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let is_ad = self
            .export_view
            .as_ref()
            .is_some_and(|view| view.ad.is_some());
        let read = if is_ad {
            self.bardo.read(cx).placement_review(id)
        } else {
            Ok(None)
        };
        self.placements.load_error = None;
        match read {
            Ok(review) => self.placements.review = review,
            // Nothing to export before there is a cut.
            Err(PlacementError::NoCut) => self.placements.review = None,
            Err(error) => {
                self.placements.review = None;
                self.placements.load_error = Some(error.message());
            }
        }
    }

    /// Reads the export for ads again, as the Publish stage opens.
    pub(super) fn refresh_placements(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.project {
            self.read_placements(id, cx);
        }
    }

    /// What kept the export for ads from being read.
    pub(super) fn placements_load_error(&self) -> Option<Text> {
        self.placements.load_error
    }

    /// Reads the export for ads of `id`, an ad, and fills the texts'
    /// fields when the stored ones changed. Off the Publish stage it is
    /// read once per project: it builds a plan per shape, and every job's
    /// progress reloads the screen.
    pub(super) fn load_placements(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let read_for = self.placements.review.as_ref().map(|review| review.project);
        if self.stage == Stage::Publish || read_for != Some(id) {
            self.read_placements(id, cx);
        }
        let stored = self
            .placements
            .review
            .as_ref()
            .and_then(|review| review.texts.clone())
            .map(|texts| (id, texts));
        // Unsaved typing stays, each text by itself.
        if let Some((_, texts)) = &stored
            && self.placements.loaded != stored
        {
            let (primary, headline) = (&self.placements.primary, &self.placements.headline);
            let was = self.placements.loaded.as_ref().map(|(_, was)| was);
            let field = TypedText::Placement(PlacementText::Primary);
            let typed = primary.read(cx).value().to_string();
            let was_primary = was.map(AdTexts::primary);
            if let Some(text) = (self.unsaved).fill(field, &typed, was_primary, texts.primary()) {
                primary.update(cx, |input, cx| input.set_value(text, window, cx));
            }
            let field = TypedText::Placement(PlacementText::Headline);
            let typed = headline.read(cx).value().to_string();
            let was_headline = was.map(AdTexts::headline);
            if let Some(text) = (self.unsaved).fill(field, &typed, was_headline, texts.headline()) {
                headline.update(cx, |input, cx| input.set_value(text, window, cx));
            }
            self.placements.loaded = stored;
        }
    }

    fn save_ad_texts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let typed = self.placements.typed(cx);
        self.placements.error = self
            .bardo
            .read(cx)
            .set_ad_texts(id, typed.primary(), typed.headline())
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// Puts the texts as saved back in their fields.
    fn revert_ad_texts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.placements.leave();
        self.placements.error = None;
        self.load(window, cx);
        cx.notify();
    }

    fn choose_placement(&mut self, shape: FrameShape, chosen: bool, cx: &mut Context<Self>) {
        self.placements.choices.push((shape, chosen));
        cx.notify();
    }

    /// Moves a clip's window in `shape` to `position`.
    fn move_window(
        &mut self,
        shape: FrameShape,
        clip: String,
        position: CropPosition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.placements.error = self
            .bardo
            .read(cx)
            .set_placement_window(id, shape, &clip, position)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    fn start_placements(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.placements.review.as_ref() else {
            return;
        };
        let chosen = self.placements.chosen_shapes();
        match self
            .bardo
            .read(cx)
            .start_placement_export(review, &chosen, &self.ad_acknowledged)
        {
            Ok(_) => {
                self.placements.choices.clear();
                self.placements.error = None;
            }
            Err(error) => self.placements.error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn cancel_placements(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self
            .placements
            .review
            .as_ref()
            .and_then(|review| review.job.as_ref())
        else {
            return;
        };
        if self.bardo.read(cx).cancel_job(job.id()).is_err() {
            self.placements.error = Some(Text::ExportNotLoaded);
        }
        self.load(window, cx);
        cx.notify();
    }

    /// The texts for an ad manager: the two fields with their counters,
    /// what keeps them from going out, and Save.
    fn placement_texts(&self, review: &PlacementReview, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let title = h_flex()
            .gap_1()
            .items_center()
            .child(heading(bardo, Text::PlacementTextsTitle))
            .children(
                (self.placements.dirty(cx)).then(|| self.unsaved_chip("placement-unsaved", cx)),
            );
        let mut column = v_flex().gap_2().child(title);
        if review.texts.is_none() {
            return column
                .child(muted(cx, tr(bardo, Text::PlacementTextsNone)))
                .into_any_element();
        }
        let typed = self.placements.typed(cx);
        let counter = |n: usize, max: usize| {
            let over = n > max;
            div()
                .text_caption()
                .text_color(if over {
                    look(cx).tokens.danger
                } else {
                    look(cx).tokens.text2
                })
                .child(SharedString::from(bardo.text_with(
                    Text::PlacementCount,
                    &[("n", &n.to_string()), ("max", &max.to_string())],
                )))
        };
        column = column
            .child(
                v_flex()
                    .gap_1()
                    .child(label(tr(bardo, Text::PlacementPrimary)))
                    .child(
                        kit::text_area(&self.placements.primary)
                            .called(tr(bardo, Text::PlacementPrimary)),
                    )
                    .child(counter(typed.primary().chars().count(), AD_PRIMARY_MAX)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(label(tr(bardo, Text::PlacementHeadline)))
                    .child(
                        kit::input(&self.placements.headline)
                            .called(tr(bardo, Text::PlacementHeadline)),
                    )
                    .child(counter(typed.headline().chars().count(), AD_HEADLINE_MAX)),
            );
        column = column.children(typed.problems().into_iter().map(|problem| {
            kit::notice(
                Tone::Warning,
                SharedString::from(bardo.ad_text_problem_text(problem)),
                cx,
            )
            .text_caption()
        }));
        if self.placements.dirty(cx) {
            column = column.child(
                kit::buttons()
                    .child(
                        kit::button(
                            "placement-texts-save",
                            tr(bardo, Text::PlacementTextsSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.save_ad_texts(window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "placement-texts-revert",
                            tr(bardo, Text::UnsavedDiscard),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.revert_ad_texts(window, cx),
                        )),
                    ),
            );
        }
        column.into_any_element()
    }

    /// The shapes: a box each, where it stands, and its folder.
    fn placement_shapes(
        &self,
        review: &PlacementReview,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let screen = cx.entity().downgrade();
        let rows = review.shapes.iter().enumerate().map(|(i, shape)| {
            let (tone, state) = match (&shape.last, shape.current) {
                (Some(_), true) => (Tone::Success, Text::PlacementCurrent),
                (Some(_), false) => (Tone::Warning, Text::PlacementOutdated),
                (None, _) => (Tone::Neutral, Text::PlacementNever),
            };
            let which = shape.shape;
            let screen = screen.clone();
            let file = shape
                .last
                .as_ref()
                .map(|last| bardo.placement_folder(review, which).join(&last.file))
                .filter(|file| file.exists());
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(
                    kit::checkbox(
                        ("placement-shape", i),
                        SharedString::from(bardo.placement_shape_text(which)),
                        self.placements.chosen(shape),
                    )
                    .disabled(busy)
                    .on_click(move |checked: &bool, _, cx| {
                        let checked = *checked;
                        let _ =
                            screen.update(cx, |this, cx| this.choose_placement(which, checked, cx));
                    }),
                )
                .child(kit::chip(tone, tr(bardo, state), cx))
                .children(file.map(|file: PathBuf| {
                    kit::button(
                        ("placement-folder", i),
                        tr(bardo, Text::PlacementShowFolder),
                        kit::Rank::Quiet,
                    )
                    .on_click(move |_, _, cx| cx.reveal_path(&file))
                }))
        });
        v_flex().gap_1().children(rows).into_any_element()
    }

    /// One clip's window in `shape`: its picture dimmed, the window
    /// outlined over it, and the buttons that move it.
    fn placement_clip(
        &self,
        shape: FrameShape,
        clip: &PlacementClip,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let rect = crop_window(clip.source, shape, clip.position);
        let (width, height) = (clip.source.width.max(1), clip.source.height.max(1));
        let share = |part: u32, whole: u32| part as f32 / whole as f32;
        let mut frame = div()
            .relative()
            .w_full()
            .aspect_ratio(width as f32 / height as f32)
            .rounded(t.radius)
            .overflow_hidden()
            .bg(t.sunken);
        if let Some(path) = clip.thumbnail.clone() {
            frame = frame.child(
                img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .opacity(0.45),
            );
        }
        frame = frame.child(
            div()
                .absolute()
                .left(relative(share(rect.x, width)))
                .top(relative(share(rect.y, height)))
                .w(relative(share(rect.width, width)))
                .h(relative(share(rect.height, height)))
                .border_2()
                .border_color(t.accent),
        );
        let name = match clip.scene {
            Some(scene) => {
                bardo.text_with(Text::PlacementScene, &[("n", &(scene + 1).to_string())])
            }
            None => bardo.text(Text::PlacementFootage).into_owned(),
        };
        let (x, y) = (clip.position.x(), clip.position.y());
        let moves = [
            ("←", Text::PlacementLeft, x.saturating_sub(NUDGE), y),
            ("→", Text::PlacementRight, x.saturating_add(NUDGE), y),
            ("↑", Text::PlacementUp, x, y.saturating_sub(NUDGE)),
            ("↓", Text::PlacementDown, x, y.saturating_add(NUDGE)),
        ];
        let id = SharedString::from(format!("placement-{}-{}", shape.folder(), clip.index));
        let buttons = moves
            .into_iter()
            .enumerate()
            .map(|(i, (arrow, text, x, y))| {
                let position = CropPosition::new(x, y);
                let key = clip.key.clone();
                kit::button((id.clone(), i), arrow, kit::Rank::Secondary)
                    // An axis with no room moves nothing on screen.
                    .disabled(busy || crop_window(clip.source, shape, position) == rect)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.move_window(shape, key.clone(), position, window, cx);
                    }))
                    .tip_if(
                        gpui_kit::ElementId::from((id.clone(), i)),
                        Some(tr(bardo, text)),
                    )
            });
        let center = {
            let key = clip.key.clone();
            kit::button(
                (id.clone(), usize::MAX),
                tr(bardo, Text::PlacementCenter),
                kit::Rank::Quiet,
            )
            .disabled(busy || !clip.moved)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.move_window(shape, key.clone(), CropPosition::CENTER, window, cx);
            }))
        };
        v_flex()
            .w(kit::scaled(168.))
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(SharedString::from(name)),
                    )
                    .children(
                        clip.moved
                            .then(|| kit::chip(Tone::Info, tr(bardo, Text::PlacementMoved), cx)),
                    ),
            )
            .child(frame)
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .items_center()
                    .children(buttons)
                    .child(center),
            )
            .into_any_element()
    }

    /// The windows of the shown shape, with the shape to show picked above.
    fn placement_windows(
        &self,
        review: &PlacementReview,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = self
            .placements
            .shown
            .filter(|shown| review.shapes.iter().any(|shape| shape.shape == *shown))
            .or_else(|| review.shapes.first().map(|shape| shape.shape));
        let bardo = self.bardo.read(cx);
        let title = h_flex()
            .gap_1()
            .items_center()
            .child(heading(bardo, Text::PlacementWindowsTitle));
        let codes: Vec<FrameShape> = review.shapes.iter().map(|shape| shape.shape).collect();
        let picker = kit::segmented(
            "placement-shown",
            codes.clone().into_iter().map(|shape| shape.code()),
            codes.iter().position(|shape| Some(*shape) == shown),
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(shape) = codes.get(*picked) {
                    this.placements.shown = Some(*shape);
                    cx.notify();
                }
            }),
            cx,
        );
        let mut column = v_flex().gap_2().child(title).child(h_flex().child(picker));
        let Some(shape) = shown.and_then(|shown| {
            review
                .shapes
                .iter()
                .find(|shape| shape.shape == shown)
                .cloned()
        }) else {
            return column.into_any_element();
        };
        if !shape.windows {
            column = column.child(muted(cx, tr(bardo, Text::PlacementWholeWithBars)));
        } else {
            let clips: Vec<AnyElement> = shape
                .clips
                .iter()
                .map(|clip| self.placement_clip(shape.shape, clip, busy, cx))
                .collect();
            column = column.child(h_flex().gap_3().flex_wrap().items_start().children(clips));
        }
        column.into_any_element()
    }

    /// The export itself: what keeps it from starting, its progress, and
    /// the button.
    fn placement_actions(&self, review: &PlacementReview, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mut column = v_flex().gap_2();
        if !review.unchecked_products.is_empty() {
            column = column.child(
                kit::notice(Tone::Warning, tr(bardo, Text::RenderProductUnchecked), cx)
                    .text_caption(),
            );
        }
        if review.pictures_wait {
            column = column.child(
                kit::notice(Tone::Warning, tr(bardo, Text::PlacementPicturesWait), cx)
                    .text_caption(),
            );
        }
        if let Some(error) = self.placements.error {
            column = column.child(kit::said(Tone::Danger, error, bardo, cx).text_caption());
        }
        if let Some(job) = review.job.as_ref().filter(|job| job.state().is_active()) {
            let (done, total) = placement_job_shapes(job);
            return column
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().text_body().child(SharedString::from(bardo.text_with(
                            Text::PlacementRunning,
                            &[
                                ("done", &(done + 1).min(total.max(1)).to_string()),
                                ("total", &total.to_string()),
                            ],
                        ))))
                        .child(div().w(kit::scaled(160.)).child(kit::progress(
                            "placement-progress",
                            job.progress().permille() as f32 / 10.0,
                            None,
                            cx,
                        )))
                        .child(
                            kit::button(
                                "placement-cancel",
                                tr(bardo, Text::CancelJob),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.cancel_placements(window, cx);
                                },
                            )),
                        ),
                )
                .into_any_element();
        }
        if review
            .job
            .as_ref()
            .is_some_and(|job| matches!(job.state(), JobState::Failed | JobState::Cancelled))
        {
            column = column.child(
                kit::notice(Tone::Warning, tr(bardo, Text::PlacementFailed), cx).text_caption(),
            );
        }
        if let Some(stills) = (review.job.as_ref().map(placement_job_left_out)).filter(|n| *n > 0) {
            let says = bardo.text_with(Text::GateDepthLeftOut, &[("n", &stills.to_string())]);
            column = column.child(kit::notice(Tone::Warning, says, cx).text_caption());
        }
        let chosen = self.placements.chosen_shapes().len();
        let left = self.ad_left(&review.publishing);
        let unsaved = self.placements.dirty(cx);
        let mut row = h_flex().gap_2().flex_wrap().items_center();
        if left > 0 {
            row = row.child(muted(cx, tr(bardo, Text::AdNotAcknowledged)));
        } else if unsaved {
            row = row.child(muted(cx, tr(bardo, Text::PlacementSaveFirst)));
        } else if chosen == 0 {
            row = row.child(muted(cx, tr(bardo, Text::PlacementNothingChosen)));
        }
        row = row.child(
            kit::button(
                "placement-start",
                tr(bardo, Text::PlacementStart),
                kit::lead_if(
                    !(!review.ready() || chosen == 0 || left > 0 || unsaved),
                    kit::Lead::NextStep,
                ),
            )
            .disabled(!review.ready() || chosen == 0 || left > 0 || unsaved)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.start_placements(window, cx);
            })),
        );
        column.child(row).into_any_element()
    }

    /// The Publish stage's card of an ad's export for ads.
    pub(super) fn placement_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.placements.review.clone()?;
        self.drawn.publish(|shown| shown.placements = true);
        let busy = running(review.job.as_ref());
        let texts = self.placement_texts(&review, cx);
        let shapes = self.placement_shapes(&review, busy, cx);
        let windows = self.placement_windows(&review, busy, cx);
        let actions = self.placement_actions(&review, cx);
        let bardo = self.bardo.read(cx);
        Some(
            kit::card(cx)
                .p_3()
                .gap_3()
                .child(
                    h_flex().gap_1().items_center().child(
                        div()
                            .text_heading()
                            .font_semibold()
                            .child(tr(bardo, Text::PlacementTitle)),
                    ),
                )
                .child(texts)
                .child(shapes)
                .child(windows)
                .child(actions)
                .into_any_element(),
        )
    }
}
