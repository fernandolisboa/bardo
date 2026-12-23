//! The cutout of one of a product's photos (#300): *Cut out*, how far the
//! cut is, and the cutout beside the card for the user to choose from. The
//! Products screen shows one under each photo, and a product shot's
//! inspector one for the photo it shows. The cut itself, its rules and its
//! storage live in `bardo_app`; this file maps them to the screen.

use std::sync::Arc;
use std::time::Duration;

use bardo_app::bardo_domain::{Job, JobId, JobState, ProductId, ProductImageId};
use bardo_app::{Bardo, Control, CutoutError, CutoutStep, CutoutView, Text, TourAnchor};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, Image, ObjectFit, SharedString, Task,
    Window, div, img,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// How often a cut in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The most each picture of the choice takes of a side. The two always
/// stand side by side, to be compared, and share a narrower place.
const PICTURE: f32 = 248.;

/// The photo's cutout was kept or removed: what shows the photo reads it
/// again.
pub struct CutoutChanged;

impl EventEmitter<CutoutChanged> for CutoutPanel {}

/// The cutout and the card on a backdrop, once composed.
enum Preview {
    Loading(#[expect(dead_code, reason = "dropping it stops the work")] Task<()>),
    Ready {
        cutout: Arc<Image>,
        card: Arc<Image>,
    },
    Failed,
}

pub struct CutoutPanel {
    bardo: Entity<Bardo>,
    product: ProductId,
    image: ProductImageId,
    view: Option<CutoutView>,
    /// The cut last seen: its id, state and step. The panel reads the
    /// photo again when it moves.
    seen: Option<(JobId, JobState, Option<String>)>,
    /// How the screen last said the photo shows, for [`Self::follow`].
    shown_cut_out: Option<bool>,
    /// A finished cut whose outcome the user moved past.
    dismissed: Option<JobId>,
    preview: Option<Preview>,
    notice: Option<(Tone, SharedString)>,
    revision: u64,
    _poll: Task<()>,
}

fn seen(job: &Job) -> (JobId, JobState, Option<String>) {
    (job.id(), job.state(), job.checkpoint().map(str::to_owned))
}

impl CutoutPanel {
    pub fn new(
        bardo: Entity<Bardo>,
        product: ProductId,
        image: ProductImageId,
        cx: &mut Context<Self>,
    ) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let revision = bardo.read(cx).jobs_revision();
        cx.on_release(|panel, cx| panel.free_preview(cx)).detach();
        let mut panel = Self {
            bardo,
            product,
            image,
            view: None,
            seen: None,
            shown_cut_out: None,
            dismissed: None,
            preview: None,
            notice: None,
            revision,
            _poll: poll,
        };
        panel.load(cx);
        // A cut that ended before this screen opened was told in Jobs; only
        // what waits for a choice is still to say here.
        panel.dismissed = panel
            .view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .filter(|job| !job.state().is_active())
            .map(Job::id);
        panel
    }

    pub fn image(&self) -> ProductImageId {
        self.image
    }

    /// Whether there is anything to show: nothing for a screen, a
    /// transparent PNG or a linked copy's card.
    pub fn has_something(&self) -> bool {
        self.view.as_ref().is_some_and(|view| {
            view.offered || view.kept || view.pending.is_some() || view.step().is_some()
        }) || self.notice.is_some()
    }

    /// Whether the choice shows: it is wider than the photo above it.
    pub fn is_choosing(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.pending.is_some())
    }

    /// Reads the photo again when it became cut out, or stopped being,
    /// somewhere else (`cut_out` is how the screen shows it now).
    pub fn follow(&mut self, cut_out: bool, cx: &mut Context<Self>) {
        // The first time it is as this panel has just read it.
        if self
            .shown_cut_out
            .replace(cut_out)
            .is_some_and(|before| before != cut_out)
        {
            self.load(cx);
            cx.notify();
        }
    }

    /// Reads the photo again: it was marked as another kind.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.load(cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let view = bardo
            .product_cutouts(self.product)
            .ok()
            .and_then(|views| views.into_iter().find(|view| view.image == self.image));
        self.seen = view.as_ref().and_then(|view| view.job.as_ref()).map(seen);
        let made = |view: &Option<CutoutView>| {
            view.as_ref()
                .and_then(|view| view.pending.as_ref())
                .map(|pending| (pending.job, pending.made_at))
        };
        let fresh = made(&view) != made(&self.view);
        self.view = view;
        if fresh {
            self.free_preview(cx);
            if self.is_choosing() {
                self.compose_preview(cx);
            }
        }
    }

    fn free_preview(&mut self, cx: &mut App) {
        if let Some(Preview::Ready { cutout, card }) = self.preview.take() {
            cutout.remove_asset(cx);
            card.remove_asset(cx);
        }
    }

    /// Sets the cutout and the card on a backdrop, off the UI thread.
    fn compose_preview(&mut self, cx: &mut Context<Self>) {
        let preview = self.bardo.read(cx).cutout_preview(self.product, self.image);
        let Ok(preview) = preview else {
            self.preview = Some(Preview::Failed);
            return;
        };
        let work = cx.background_executor().spawn(async move { preview.run() });
        self.preview = Some(Preview::Loading(cx.spawn(async move |this, cx| {
            let made = work.await;
            let _ = this.update(cx, |this, cx| {
                this.preview = Some(match made {
                    Ok(made) => {
                        let png =
                            |bytes| Arc::new(Image::from_bytes(gpui_kit::ImageFormat::Png, bytes));
                        Preview::Ready {
                            cutout: png(made.cutout),
                            card: png(made.card),
                        }
                    }
                    Err(_) => Preview::Failed,
                });
                cx.notify();
            });
        })));
    }

    /// Follows the cut: the bar on every step of it, the photo once it
    /// moved on.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let job = self.bardo.read(cx).cutout_job(self.image);
        if job.as_ref().map(seen) != self.seen {
            self.load(cx);
        } else if job.as_ref().is_some_and(|job| job.state().is_active()) {
            if let Some(view) = self.view.as_mut() {
                view.job = job;
            }
        } else {
            return;
        }
        cx.notify();
    }

    fn dismiss_job(&mut self) {
        self.dismissed = self
            .view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .map(Job::id);
    }

    /// What the user did, said under the photo: `done` when it went well.
    fn acted(
        &mut self,
        result: Result<(), CutoutError>,
        done: Option<(Tone, Text)>,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        self.notice = match &result {
            Ok(()) => done.map(|(tone, text)| (tone, tr(bardo, text))),
            Err(error) => Some((
                Tone::Danger,
                SharedString::from(bardo.cutout_error_text(error)),
            )),
        };
        self.load(cx);
        cx.notify();
    }

    fn cut(&mut self, cx: &mut Context<Self>) {
        let started = self
            .bardo
            .read(cx)
            .cut_out_product_photo(self.product, self.image)
            .map(|_| ());
        if started.is_ok() {
            self.dismissed = None;
        }
        self.acted(started, None, cx);
    }

    fn cancel(&mut self, job: JobId, cx: &mut Context<Self>) {
        // One that ended meanwhile shows how it ended.
        let _ = self.bardo.read(cx).cancel_job(job);
        self.load(cx);
        cx.notify();
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        let kept = self
            .bardo
            .read(cx)
            .keep_product_cutout(self.product, self.image);
        let changed = kept.is_ok();
        self.dismiss_job();
        self.acted(kept, Some((Tone::Success, Text::CutoutKept)), cx);
        if changed {
            cx.emit(CutoutChanged);
        }
    }

    fn stay(&mut self, cx: &mut Context<Self>) {
        let stayed = self
            .bardo
            .read(cx)
            .discard_product_cutout(self.product, self.image);
        self.dismiss_job();
        self.acted(stayed, Some((Tone::Neutral, Text::CutoutStayed)), cx);
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let removed = self
            .bardo
            .read(cx)
            .remove_product_cutout(self.product, self.image);
        let changed = removed.is_ok();
        self.acted(removed, Some((Tone::Neutral, Text::CutoutRemoved)), cx);
        if changed {
            cx.emit(CutoutChanged);
        }
    }

    fn muted(text: impl IntoElement, cx: &App) -> AnyElement {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    /// *Cut out*, with which photos it works on and, before the first
    /// one, what it downloads.
    fn render_cut(&self, view: &CutoutView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let again = view.pending.is_some()
            || view
                .job
                .as_ref()
                .is_some_and(|job| self.dismissed != Some(job.id()));
        let label = if again {
            Text::CutOutAgain
        } else {
            Text::CutOutPhoto
        };
        let note = (!bardo.has_cutout_model()).then(|| {
            Self::muted(
                SharedString::from(bardo.text_with(
                    Text::CutoutDownloadNote,
                    &[("size", &bardo.cutout_model_size())],
                )),
                cx,
            )
        });
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::anchor(
                        TourAnchor::Control(Control::ProductCutOut),
                        kit::button("cut-out-photo", tr(bardo, label), kit::Rank::Secondary)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cut(cx))),
                    ))
                    .child(guide::info(
                        bardo,
                        "cut-out-info",
                        tr(bardo, Text::CutoutHint),
                        guide::refs::PRODUCTS_CUTOUT,
                    )),
            )
            .children(note)
            .into_any_element()
    }

    /// The cut under way, with *Cancel*.
    fn render_working(
        &self,
        view: &CutoutView,
        step: CutoutStep,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let job = view.job.as_ref()?;
        let id = job.id();
        let bardo = self.bardo.read(cx);
        let percent = download_percent(job);
        let line = match step {
            CutoutStep::Waiting => tr(bardo, Text::CutoutWaiting),
            CutoutStep::Cutting => tr(bardo, Text::CutoutCutting),
            CutoutStep::Downloading => SharedString::from(bardo.text_with(
                Text::CutoutDownloading,
                &[("percent", &percent.to_string())],
            )),
        };
        let bar = (step == CutoutStep::Downloading)
            .then(|| kit::progress("cut-out-progress", f32::from(percent), None, cx));
        Some(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(div().min_w_0().child(Self::muted(line, cx))),
                )
                .children(bar)
                .child(
                    h_flex().child(
                        kit::button(
                            "cancel-cut-out",
                            tr(bardo, Text::CancelJob),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.cancel(id, cx)),
                        ),
                    ),
                )
                .into_any_element(),
        )
    }

    /// One of the two pictures of the choice, the suggested one marked.
    fn render_option(
        picture: Option<Arc<Image>>,
        name: SharedString,
        suggested: Option<SharedString>,
        cx: &App,
    ) -> AnyElement {
        let border = if suggested.is_some() {
            cx.theme().primary
        } else {
            cx.theme().border
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .max_w(kit::fixed(PICTURE))
            .gap_1()
            .child(
                div()
                    .w_full()
                    .aspect_ratio(1.)
                    .rounded_md()
                    .overflow_hidden()
                    .border_2()
                    .border_color(border)
                    .bg(cx.theme().muted)
                    .children(
                        picture
                            .map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(div().text_body().child(name))
                    .children(suggested.map(|label| kit::chip(Tone::Info, label, cx))),
            )
            .into_any_element()
    }

    /// The cutout beside the card, each on a backdrop. The one the guard
    /// suggests leads; the user takes either.
    fn render_choice(&self, view: &CutoutView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pending = view.pending.as_ref()?;
        let bardo = self.bardo.read(cx);
        let suggests_cutout = pending.suggested();
        let mark = |marked: bool| marked.then(|| tr(bardo, Text::CutoutSuggested));
        let (cutout, card) = match &self.preview {
            Some(Preview::Ready { cutout, card }) => (Some(cutout.clone()), Some(card.clone())),
            _ => (None, None),
        };
        let ready = cutout.is_some();
        let state = match &self.preview {
            Some(Preview::Ready { .. }) => None,
            Some(Preview::Failed) => Some(
                kit::notice(Tone::Danger, tr(bardo, Text::CutoutPreviewFailed), cx)
                    .into_any_element(),
            ),
            Some(Preview::Loading(_)) | None => {
                Some(Self::muted(tr(bardo, Text::CutoutPreviewLoading), cx))
            }
        };
        let doubts = (!suggests_cutout).then(|| {
            let reasons = pending
                .doubts
                .iter()
                .map(|doubt| bardo.text(Text::CutoutDoubtName(*doubt)).to_string())
                .collect::<Vec<_>>()
                .join(" ");
            kit::notice(
                Tone::Warning,
                SharedString::from(
                    bardo.text_with(Text::CutoutSuggestsCard, &[("reasons", &reasons)]),
                ),
                cx,
            )
            .into_any_element()
        });
        let rank = |leads: bool| -> kit::Asked {
            if leads {
                kit::Lead::Decision.into()
            } else {
                kit::Rank::Secondary.into()
            }
        };
        let keep = kit::button(
            "keep-cutout",
            tr(bardo, Text::CutoutKeep),
            rank(suggests_cutout),
        )
        // Never used without being seen.
        .disabled(!ready)
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.keep(cx)));
        let stay = kit::button(
            "stay-with-card",
            tr(bardo, Text::CutoutStay),
            rank(!suggests_cutout),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stay(cx)));
        Some(
            kit::anchor(
                TourAnchor::Control(Control::ProductCutOut),
                kit::well(cx).py_2().child(
                    v_flex()
                        .gap_2()
                        .child(kit::section_heading(tr(bardo, Text::CutoutChooseTitle)))
                        .child(Self::muted(tr(bardo, Text::CutoutChooseHint), cx))
                        .child(
                            h_flex()
                                .w_full()
                                .items_start()
                                .gap_3()
                                .child(Self::render_option(
                                    cutout,
                                    tr(bardo, Text::CutoutAsCutout),
                                    mark(suggests_cutout),
                                    cx,
                                ))
                                .child(Self::render_option(
                                    card,
                                    tr(bardo, Text::CutoutAsCard),
                                    mark(!suggests_cutout),
                                    cx,
                                )),
                        )
                        .children(state)
                        .children(doubts)
                        .child(kit::buttons().child(keep).child(stay)),
                ),
            )
            .into_any_element(),
        )
    }

    /// How the last cut ended, when it left no cutout to choose.
    fn render_ended(&self, view: &CutoutView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let job = view.job.as_ref()?;
        if self.dismissed == Some(job.id()) || view.pending.is_some() || view.kept {
            return None;
        }
        let bardo = self.bardo.read(cx);
        Some(match job.state() {
            JobState::Cancelled => {
                Self::muted(tr(bardo, Text::CutoutStopped), cx).into_any_element()
            }
            JobState::Failed => {
                let why = job.failure().map(|failure| failure.kind);
                let text = match why {
                    Some(kind) => format!(
                        "{} {}",
                        bardo.text(Text::CutoutFailed),
                        bardo.text(Text::JobFailureKindName(kind))
                    ),
                    None => bardo.text(Text::CutoutFailed).to_string(),
                };
                kit::notice(Tone::Danger, text, cx).into_any_element()
            }
            JobState::Queued | JobState::Running | JobState::Done => return None,
        })
    }
}

/// How much of the model has arrived, of a job whose last tenth is the
/// cut.
fn download_percent(job: &Job) -> u8 {
    let permille = u32::from(job.progress().permille());
    (permille * 100 / bardo_app::CUTOUT_DOWNLOAD_PERMILLE as u32).min(100) as u8
}

impl Render for CutoutPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.view.clone() else {
            return div().into_any_element();
        };
        let step = view.step();
        let working = step.and_then(|step| self.render_working(&view, step, cx));
        let choice = if step.is_none() {
            self.render_choice(&view, cx)
        } else {
            None
        };
        let ended = self.render_ended(&view, cx);
        let cut = (view.offered && step.is_none() && view.pending.is_none())
            .then(|| self.render_cut(&view, cx));
        let kept = view.kept.then(|| {
            let bardo = self.bardo.read(cx);
            v_flex()
                .gap_1()
                .child(Self::muted(tr(bardo, Text::CutoutKeptNote), cx))
                .when(view.removable, |col| {
                    col.child(
                        h_flex().child(
                            kit::button(
                                "remove-cutout",
                                tr(bardo, Text::RemoveCutout),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove(cx))),
                        ),
                    )
                })
                .into_any_element()
        });
        let notice = self
            .notice
            .clone()
            .map(|(tone, text)| kit::notice(tone, text, cx).into_any_element());
        // Ids are told apart by the photo.
        v_flex()
            .id(SharedString::from(format!("cutout-{}", self.image)))
            .w_full()
            .min_w_0()
            .gap_2()
            .children(notice)
            .children(ended)
            .children(working)
            .children(choice)
            .children(kept)
            .children(cut)
            .into_any_element()
    }
}
