//! The cutout of one of a product's photos (#300): *Cut out*, how far the
//! cut is, and the cutout beside the card for the user to choose from. The
//! Products screen shows one under each photo, and a product shot's
//! inspector one for the photo it shows. The cut itself, its rules and its
//! storage live in `bardo_app`; this file maps them to the screen.

use std::sync::Arc;
use std::time::Duration;

use bardo_app::bardo_domain::{Job, JobId, JobState, ProductId, ProductImageId};
use bardo_app::{
    Bardo, Control, CutoutError, CutoutGround, CutoutStep, CutoutView, Text, TourAnchor,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, Image, KeyDownEvent,
    MouseButton, ObjectFit, SharedString, Task, WeakEntity, Window, anchored, canvas, deferred,
    div, img, point, px,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::library::Began;
use crate::shell::tr;

/// How often a cut in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The most each picture of the choice takes of a side. The two always
/// stand side by side, to be compared, and share a narrower place.
const PICTURE: f32 = 248.;

/// The large view: over every screen, under the command palette.
const PRIORITY: usize = 140;

/// The room the large view leaves around it, and the most its header and
/// hint take of the window's height.
const CLOSE_UP_MARGIN: f32 = 16.;
const CLOSE_UP_WORDS: f32 = 132.;

/// How long a new size holds before the pictures are made at it: a window
/// being resized passes through many.
const SETTLE: Duration = Duration::from_millis(150);

/// The photo's cutout was kept or removed: what shows the photo reads it
/// again.
pub struct CutoutChanged;

impl EventEmitter<CutoutChanged> for CutoutPanel {}

/// The cutout and the card on a backdrop, once composed.
enum Preview {
    Ready {
        cutout: Arc<Image>,
        card: Arc<Image>,
    },
    Failed,
}

/// The cutout alone, as large as the window takes it.
struct CloseUp {
    ground: CutoutGround,
    /// The pixels of its side on screen, and the picture made at them.
    side: u32,
    picture: Option<Arc<Image>>,
    failed: bool,
    making: Task<()>,
    focus: FocusHandle,
    /// What had the keyboard before.
    restore: Option<FocusHandle>,
}

fn png(bytes: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(gpui_kit::ImageFormat::Png, bytes))
}

/// `length` on screen, in the window's pixels.
fn pixels(length: gpui_kit::Pixels, window: &Window) -> u32 {
    (f32::from(length) * window.scale_factor()).round().max(1.) as u32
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
    /// The pixels each picture of the choice takes on screen, once drawn.
    side: Option<u32>,
    composing: Task<()>,
    close_up: Option<CloseUp>,
    /// Whether *Cut out* says what the first cut downloads.
    tells_download: bool,
    notice: Option<(Tone, SharedString)>,
    revision: u64,
    _poll: Task<()>,
}

fn seen(job: &Job) -> (JobId, JobState, Option<String>) {
    (job.id(), job.state(), job.checkpoint().map(str::to_owned))
}

impl EventEmitter<Began> for CutoutPanel {}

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
        cx.on_release(|panel, cx| {
            panel.free_preview(cx);
            panel.free_close_up(cx);
        })
        .detach();
        let mut panel = Self {
            bardo,
            product,
            image,
            view: None,
            seen: None,
            shown_cut_out: None,
            dismissed: None,
            preview: None,
            side: None,
            composing: Task::ready(()),
            close_up: None,
            tells_download: true,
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

    /// Whether *Cut out* shows.
    pub fn offers(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.offered && view.step().is_none() && view.pending.is_none())
    }

    /// Of several photos on a screen, one says what the first cut
    /// downloads.
    pub fn tell_download(&mut self, tells: bool, cx: &mut Context<Self>) {
        if self.tells_download != tells {
            self.tells_download = tells;
            cx.notify();
        }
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
            self.free_close_up(cx);
            self.composing = Task::ready(());
            if let Some(side) = self.side.filter(|_| self.is_choosing()) {
                self.compose_preview(side, cx);
            }
        }
    }

    fn free_preview(&mut self, cx: &mut App) {
        if let Some(Preview::Ready { cutout, card }) = self.preview.take() {
            cutout.remove_asset(cx);
            card.remove_asset(cx);
        }
    }

    fn free_close_up(&mut self, cx: &mut App) {
        if let Some(picture) = self.close_up.take().and_then(|close_up| close_up.picture) {
            picture.remove_asset(cx);
        }
    }

    /// The pictures of the choice were drawn `side` pixels wide.
    fn drawn_at(&mut self, side: u32, cx: &mut Context<Self>) {
        if self.side.replace(side) != Some(side) && self.is_choosing() {
            self.compose_preview(side, cx);
        }
    }

    /// Sets the cutout and the card on a backdrop at the size they show,
    /// off the UI thread. The ones on screen stay until then.
    fn compose_preview(&mut self, side: u32, cx: &mut Context<Self>) {
        let look = self
            .bardo
            .read(cx)
            .cutout_look(self.product, self.image, side);
        let Ok(look) = look else {
            self.free_preview(cx);
            self.preview = Some(Preview::Failed);
            return;
        };
        let settle = if self.preview.is_some() {
            SETTLE
        } else {
            Duration::ZERO
        };
        self.composing = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(settle).await;
            let made = cx
                .background_executor()
                .spawn(async move { look.both() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.free_preview(cx);
                this.preview = Some(match made {
                    Ok(made) => Preview::Ready {
                        cutout: png(made.cutout),
                        card: png(made.card),
                    },
                    Err(_) => Preview::Failed,
                });
                cx.notify();
            });
        });
    }

    fn open_close_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        let restore = window.focused(cx);
        self.free_close_up(cx);
        self.close_up = Some(CloseUp {
            ground: CutoutGround::Dark,
            side: 0,
            picture: None,
            failed: false,
            making: Task::ready(()),
            focus: focus.clone(),
            restore,
        });
        window.on_next_frame(move |window, cx| window.focus(&focus, cx));
        cx.notify();
    }

    fn shut_close_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let restore = self
            .close_up
            .as_mut()
            .and_then(|close_up| close_up.restore.take());
        self.free_close_up(cx);
        if let Some(restore) = restore {
            window.focus(&restore, cx);
        }
        cx.notify();
    }

    /// Makes the large view's picture, on its ground and at its size. The
    /// one on screen stays until then.
    fn compose_close_up(&mut self, cx: &mut Context<Self>) {
        let Some(close_up) = self.close_up.as_mut() else {
            return;
        };
        let look = self
            .bardo
            .read(cx)
            .cutout_look(self.product, self.image, close_up.side);
        let ground = close_up.ground;
        close_up.making = cx.spawn(async move |this, cx| {
            let made = match look {
                Ok(look) => {
                    let work = async move { look.alone(ground).ok() };
                    cx.background_executor().spawn(work).await
                }
                Err(_) => None,
            };
            let _ = this.update(cx, |this, cx| {
                let Some(close_up) = this.close_up.as_mut() else {
                    return;
                };
                close_up.failed = made.is_none();
                let before = std::mem::replace(&mut close_up.picture, made.map(png));
                if let Some(before) = before {
                    before.remove_asset(cx);
                }
                cx.notify();
            });
        });
    }

    /// The cutout over the whole window, on a dark or a light backdrop.
    fn render_close_up(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.close_up.as_ref()?;
        let size = window.viewport_size();
        let room = kit::scaled_px(CLOSE_UP_MARGIN);
        let across = size.width - room * 4.;
        let down =
            size.height - crate::title_bar::height() - room * 4. - kit::scaled_px(CLOSE_UP_WORDS);
        let shown = across.min(down).max(kit::fixed(PICTURE));
        let side = pixels(shown, window);
        if self.close_up.as_ref().is_some_and(|view| view.side != side) {
            if let Some(view) = self.close_up.as_mut() {
                view.side = side;
            }
            self.compose_close_up(cx);
        }
        let view = self.close_up.as_ref()?;
        let bardo = self.bardo.read(cx);
        let t = crate::appearance::look(cx).tokens;
        let grounds = kit::segmented(
            "cutout-ground",
            CutoutGround::ALL.map(|ground| {
                tr(
                    bardo,
                    match ground {
                        CutoutGround::Dark => Text::CutoutGroundDark,
                        CutoutGround::Light => Text::CutoutGroundLight,
                    },
                )
            }),
            CutoutGround::ALL
                .iter()
                .position(|ground| *ground == view.ground),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(ground) = CutoutGround::ALL.get(*picked) else {
                    return;
                };
                if let Some(view) = this.close_up.as_mut() {
                    view.ground = *ground;
                }
                this.compose_close_up(cx);
                cx.notify();
            }),
            cx,
        );
        let close = kit::button(
            "close-cutout-close-up",
            tr(bardo, Text::CutoutCloseUpClose),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.shut_close_up(window, cx)));
        let picture = div()
            .size(shown)
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .overflow_hidden()
            .bg(cx.theme().muted)
            .map(|frame| match &view.picture {
                Some(picture) => frame.child(
                    img(picture.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
                None if view.failed => frame.p_4().child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::CutoutCloseUpFailed),
                    cx,
                )),
                None => frame.child(Spinner::new()),
            });
        let card = kit::overlay(cx)
            .id("cutout-close-up")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.shut_close_up(window, cx);
                }
            }))
            .occlude()
            // A press inside is the view's own.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .p(room)
            .gap_2()
            .child(
                h_flex()
                    .w(shown)
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .child(grounds)
                    .child(close),
            )
            .child(picture)
            .child(
                div()
                    .w(shown)
                    .child(Self::muted(tr(bardo, Text::CutoutCloseUpHint), cx)),
            );
        let layer = div()
            .id("cutout-close-up-layer")
            .w(size.width)
            .h(size.height)
            .pt(crate::title_bar::height())
            .flex()
            .items_center()
            .justify_center()
            .bg(t.scrim)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.shut_close_up(window, cx)),
            )
            .child(kit::dialog(card, &view.focus));
        Some(
            deferred(anchored().position(point(px(0.), px(0.))).child(layer))
                .with_priority(PRIORITY)
                .into_any_element(),
        )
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
        cx.emit(Began);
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
        let note = (self.tells_download && !bardo.has_cutout_model()).then(|| {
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
                    h_flex().child(kit::line_start(
                        kit::button(
                            "cancel-cut-out",
                            tr(bardo, Text::CancelJob),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.cancel(id, cx)),
                        ),
                    )),
                )
                .into_any_element(),
        )
    }

    /// One of the two pictures of the choice, marked when the guard suggests it.
    /// `panel` hears how large it is drawn.
    fn render_option(
        panel: WeakEntity<Self>,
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
                    .relative()
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                let side = pixels(bounds.size.width, window);
                                let known = panel.read_with(cx, |panel, _| panel.side);
                                if known.is_ok_and(|known| known != Some(side)) {
                                    let panel = panel.clone();
                                    window.on_next_frame(move |_, cx| {
                                        let _ =
                                            panel.update(cx, |panel, cx| panel.drawn_at(side, cx));
                                    });
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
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
        // A cutout with nothing against it can still be wrong, so it takes
        // no mark: only the card is ever suggested.
        let card_mark = (!suggests_cutout).then(|| tr(bardo, Text::CutoutSuggested));
        let enlarge = kit::button(
            "enlarge-cutout",
            tr(bardo, Text::CutoutEnlarge),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_close_up(window, cx)));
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
            None => Some(Self::muted(tr(bardo, Text::CutoutPreviewLoading), cx)),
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
                                    cx.weak_entity(),
                                    cutout,
                                    tr(bardo, Text::CutoutAsCutout),
                                    None,
                                    cx,
                                ))
                                .child(Self::render_option(
                                    cx.weak_entity(),
                                    card,
                                    tr(bardo, Text::CutoutAsCard),
                                    card_mark,
                                    cx,
                                )),
                        )
                        .children(state)
                        .children(doubts)
                        .child(kit::buttons().child(keep).child(stay).child(enlarge)),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.view.clone() else {
            return div().into_any_element();
        };
        let close_up = self.render_close_up(window, cx);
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
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        // While another waits, the large view is that one's.
                        .when(view.pending.is_none(), |row| {
                            row.child(kit::line_start(
                                kit::button(
                                    "see-cutout",
                                    tr(bardo, Text::CutoutSee),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.open_close_up(window, cx);
                                    },
                                )),
                            ))
                        })
                        .when(view.removable, |row| {
                            row.child(kit::line_start_if(
                                view.pending.is_some(),
                                kit::button(
                                    "remove-cutout",
                                    tr(bardo, Text::RemoveCutout),
                                    kit::Rank::Quiet,
                                )
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.remove(cx)),
                                ),
                            ))
                        }),
                )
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
            .children(close_up)
            .into_any_element()
    }
}
