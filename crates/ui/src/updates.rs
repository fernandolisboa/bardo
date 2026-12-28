//! Updates (issue #144, ADR-0011): the daily check, the bar over the
//! screens when a newer release is out, and the Updates section of
//! Settings › About. What is checked, downloaded and run, and when
//! installing waits, live in `bardo_app`; this view starts checks off the
//! UI thread, polls the job queue for the download's progress like the
//! Jobs panel, and quits Bardo once the installer has started. The
//! banner's "See what's new" opens the release's notes in a popup over the
//! screens (#359), with the same card About shows.

use std::time::Duration;

use bardo_app::bardo_domain::{Job, JobFailureKind, JobState, Version};
use bardo_app::{
    AvailableUpdate, Bardo, CHECK_EVERY, Control, GuidePlace, Installation, SettingsTab, Text,
    TourAnchor, UpdateFound, UpdateView,
};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{Disableable as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, KeyDownEvent, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, div, rems,
};

use crate::appearance::look;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::Scrolls as _;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::parts::FormGroup;
use crate::shell::tr;

/// How long after Bardo opens its first check waits, so it never competes
/// with the start.
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(5);

/// How often the section checks the job queue for changes, as the Jobs
/// panel does: one atomic load while nothing moves.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// Starts a check off the UI thread, unless one is under way, or this copy
/// does not check (by itself: unless the user turned checks off).
pub fn check(bardo: &Entity<Bardo>, by_hand: bool, cx: &mut App) {
    let Some(check) = bardo.update(cx, |bardo, cx| {
        let check = bardo.update_check(by_hand);
        cx.notify();
        check
    }) else {
        return;
    };
    let bardo = bardo.downgrade();
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move { check.run() })
            .await;
        let _ = bardo.update(cx, |bardo, cx| {
            bardo.record_update_check(result);
            cx.notify();
        });
    })
    .detach();
}

/// Checks shortly after Bardo opens, then every day, for as long as the
/// task is kept.
pub fn check_daily(bardo: WeakEntity<Bardo>, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        let mut wait = FIRST_CHECK_AFTER;
        loop {
            cx.background_executor().timer(wait).await;
            let Some(bardo) = bardo.upgrade() else {
                break;
            };
            cx.update(|cx| check(&bardo, false, cx));
            wait = CHECK_EVERY;
        }
    })
}

/// The bar over the screens: the newer version, a way to its notes, and
/// Later.
pub fn banner(
    bardo: &Entity<Bardo>,
    version: &Version,
    notes: FocusHandle,
    cx: &App,
) -> AnyElement {
    let t = look(cx).tokens;
    let read = bardo.read(cx);
    let see = bardo.clone();
    let later = bardo.clone();
    h_flex()
        .id("update-banner")
        .w_full()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y(kit::scaled(6.))
        .px_4()
        .py(kit::scaled(6.))
        .bg(t.selected)
        .border_b(t.border_width)
        .border_color(t.accent_edge)
        .child(
            h_flex()
                .flex_1()
                .min_w(kit::scaled(200.))
                .gap_2()
                .items_center()
                .child(
                    Icon::new(IconName::Info)
                        .size(kit::scaled(16.))
                        .text_color(t.accent_text)
                        .flex_none(),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_body()
                        .font_semibold()
                        .text_color(t.text)
                        .child(read.text_with(
                            Text::UpdateAvailable,
                            &[("version", &version.to_string())],
                        )),
                ),
        )
        .child(
            kit::buttons()
                .child(
                    kit::button(
                        "update-banner-see",
                        tr(read, Text::UpdateBannerSee),
                        kit::Rank::Secondary,
                    )
                    // The notes open over the screen, which stays (#359).
                    .on_click(move |_, window, cx| {
                        let opened = see.update(cx, |bardo, cx| {
                            cx.notify();
                            bardo.open_update_notes()
                        });
                        // The keyboard goes to it once it is drawn.
                        if opened {
                            let notes = notes.clone();
                            window.on_next_frame(move |window, cx| window.focus(&notes, cx));
                        }
                    }),
                )
                .child(
                    kit::button(
                        "update-banner-later",
                        tr(read, Text::UpdateBannerLater),
                        kit::Rank::Quiet,
                    )
                    .on_click(move |_, _, cx| {
                        later.update(cx, |bardo, cx| {
                            bardo.put_off_update();
                            cx.notify();
                        })
                    }),
                ),
        )
        .into_any_element()
}

/// Where an [`UpdateCard`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardPlace {
    /// Settings › About's Updates section, a card of its own.
    About,
    /// The popup over the screens, which frames it and names the version.
    Popup,
}

/// A newer release: its notes, its download and the install review. The
/// download and its progress live in the job queue, so About and the popup
/// show the same one.
pub struct UpdateCard {
    bardo: Entity<Bardo>,
    place: CardPlace,
    view: UpdateView,
    revision: u64,
    /// The install review is open.
    review: bool,
    /// The installer is being checked and started.
    installing: bool,
    /// What the last action could not do.
    error: Option<Text>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl UpdateCard {
    pub fn new(bardo: Entity<Bardo>, place: CardPlace, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        // A check that ended, the language.
        let subscriptions = vec![cx.observe(&bardo, |this, _, cx| this.reload(cx))];
        let (view, revision) = {
            let bardo = bardo.read(cx);
            (bardo.update_view(), bardo.jobs_revision())
        };
        Self {
            bardo,
            place,
            view,
            revision,
            review: false,
            installing: false,
            error: None,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.revision = bardo.jobs_revision();
        self.view = bardo.update_view();
        if !self
            .view
            .available
            .as_ref()
            .is_some_and(|update| update.ready)
        {
            self.review = false;
        }
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.bardo.read(cx).jobs_revision() != self.revision {
            self.reload(cx);
        }
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        self.error = self
            .bardo
            .read(cx)
            .start_update_download()
            .err()
            .map(|error| error.message());
        self.reload(cx);
    }

    fn cancel_download(&mut self, job: &Job, cx: &mut Context<Self>) {
        if let Err(error) = self.bardo.read(cx).cancel_job(job.id()) {
            self.error = Some(error.message());
        }
        self.reload(cx);
    }

    fn open_review(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.review = true;
        cx.notify();
    }

    /// Checks the file once more off the UI thread, starts the installer
    /// and quits, so the installer can replace Bardo.
    fn install(&mut self, cx: &mut Context<Self>) {
        let install = match self.bardo.read(cx).install_update() {
            Ok(install) => install,
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
                return;
            }
        };
        self.error = None;
        self.installing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let started = cx
                .background_executor()
                .spawn(async move { install.run() })
                .await;
            let _ = this.update(cx, |this, cx| match started {
                Ok(version) => {
                    tracing::info!(%version, "Bardo closes for its update");
                    cx.quit();
                }
                Err(error) => {
                    tracing::warn!("the update did not start: {error}");
                    this.installing = false;
                    this.error = Some(error.message());
                    this.reload(cx);
                }
            });
        })
        .detach();
    }

    fn render_available(&self, update: &AvailableUpdate, cx: &mut Context<Self>) -> AnyElement {
        let progress = update
            .downloading()
            .map(|job| self.render_progress(job, cx));
        let review = (self.review && update.ready).then(|| self.render_review(update, cx));
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let popup = self.place == CardPlace::Popup;
        let release = &update.release;
        let version = release.version.to_string();
        let published = release.published_at.map(|at| {
            div().text_body().text_color(t.text2).child(bardo.text_with(
                Text::UpdatePublished,
                &[
                    ("when", &bardo.backup_time_text(at)),
                    ("current", &self.view.current.to_string()),
                ],
            ))
        });
        let heading = t.body.to_pixels(t.rem);
        let notes = (!release.notes.trim().is_empty()).then(|| {
            v_flex()
                .gap_1()
                // In the popup the notes take the room the window leaves.
                .when(popup, |notes| notes.flex_shrink_1().min_h_0())
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::UpdateWhatsNew)),
                )
                .child(
                    div()
                        .id(if popup {
                            "update-popup-notes"
                        } else {
                            "update-notes"
                        })
                        .when(popup, |notes| notes.flex_shrink_1().min_h_0())
                        .max_h(kit::scaled(if popup { 480. } else { 240. }))
                        .scrolls_y()
                        .p_3()
                        .bg(t.sunken)
                        .rounded(t.radius)
                        .text_body()
                        .child(
                            div().w_full().pr_4().child(
                                TextView::markdown(
                                    ElementId::Name(
                                        format!(
                                            "update-notes-{}-{version}",
                                            if popup { "popup" } else { "about" }
                                        )
                                        .into(),
                                    ),
                                    release.notes.clone(),
                                )
                                .selectable(true)
                                .style(
                                    TextViewStyle::default()
                                        .paragraph_gap(rems(0.5))
                                        // A note's headings stay under the card's title,
                                        // told from its text by weight.
                                        .heading_font_size(move |_, _| heading),
                                )
                                .on_link_click(|url, _, _, cx| {
                                    // Release notes are the release author's
                                    // text: only web links open.
                                    if url.starts_with("https://") {
                                        cx.open_url(url);
                                    }
                                }),
                            ),
                        ),
                )
        });
        let page = update.release_page().map(|page| {
            let page = page.to_owned();
            kit::button_with_icon(
                "update-release-page",
                IconName::ExternalLink,
                tr(bardo, Text::UpdateReleasePage),
                kit::Rank::Secondary,
            )
            .on_click(move |_, _, cx| cx.open_url(&page))
        });
        let action: Option<AnyElement> = if !update.installable {
            (self.view.installation == Installation::Installer).then(|| {
                kit::notice(Tone::Warning, tr(bardo, Text::UpdateNoInstaller), cx)
                    .into_any_element()
            })
        } else if progress.is_some() {
            progress
        } else if update.ready {
            Some(
                v_flex()
                    .gap_2()
                    .child(kit::notice(Tone::Success, tr(bardo, Text::UpdateReady), cx))
                    .child(
                        h_flex().child(
                            kit::button(
                                "update-install",
                                tr(bardo, Text::UpdateInstall),
                                kit::lead_if(
                                    !(self.review || self.installing),
                                    kit::Lead::NextStep,
                                ),
                            )
                            .disabled(self.review || self.installing)
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.open_review(cx)),
                            ),
                        ),
                    )
                    .into_any_element(),
            )
        } else {
            let failed = update.failed_download();
            Some(
                v_flex()
                    .gap_2()
                    .children(failed.map(|job| failure(bardo, job, cx)))
                    .child(
                        h_flex().child(
                            kit::button(
                                "update-download",
                                tr(
                                    bardo,
                                    if failed.is_some() {
                                        Text::UpdateDownloadAgain
                                    } else {
                                        Text::UpdateDownload
                                    },
                                ),
                                kit::Lead::NextStep,
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.download(cx))),
                        ),
                    )
                    .into_any_element(),
            )
        };
        // What the review asked for shows in the review.
        let error = self
            .error
            .filter(|_| !(self.review && update.ready))
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));
        let heading = v_flex()
            .gap_1()
            .when(!popup, |heading| {
                heading.child(
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(bardo.text_with(Text::UpdateAvailable, &[("version", &version)])),
                )
            })
            .children(published);
        let body = if popup {
            v_flex().flex_shrink_1().min_h_0().gap_3()
        } else {
            kit::card(cx).p_4().gap_3()
        };
        body.child(heading)
            .children(notes)
            .children(error)
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .child(div().flex_1().min_w(kit::scaled(200.)).children(action))
                    .children(page),
            )
            .children(review)
            .into_any_element()
    }

    fn render_progress(&self, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let cancel = {
            let job = job.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| this.cancel_download(&job, cx))
        };
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let percent = job.progress().percent();
        // Cut short, it waits in the queue before its next attempt.
        let waiting = job.state() == JobState::Queued && job.retry_at().is_some();
        v_flex()
            .gap_1()
            .child(div().text_body().text_color(t.text2).child(if waiting {
                bardo.text(Text::UpdateWaitingToRetry).into_owned()
            } else {
                bardo.text_with(
                    Text::UpdateDownloading,
                    &[("percent", &percent.to_string())],
                )
            }))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        "update-download-progress",
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(
                        kit::button(
                            "update-download-cancel",
                            tr(bardo, Text::UpdateCancel),
                            kit::Rank::Secondary,
                        )
                        .on_click(cancel),
                    ),
            )
            .into_any_element()
    }

    fn render_review(&self, update: &AvailableUpdate, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let block = update.install_block;
        v_flex()
            .flex_none()
            .gap_2()
            .pt_3()
            .border_t(t.border_width)
            .border_color(t.frame)
            .child(div().text_heading().font_semibold().child(bardo.text_with(
                Text::UpdateReviewTitle,
                &[("version", &update.release.version.to_string())],
            )))
            .child(div().text_body().child(tr(bardo, Text::UpdateReviewBody)))
            .child(
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::UpdateReviewAgent)),
            )
            .children(block.map(|block| {
                kit::notice(
                    Tone::Warning,
                    tr(bardo, bardo_app::install_block_text(block)),
                    cx,
                )
            }))
            .children(
                self.installing
                    .then(|| kit::notice(Tone::Info, tr(bardo, Text::UpdateStarting), cx)),
            )
            // What stopped the install shows where it was asked for.
            .children(
                self.error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(
                        kit::button(
                            "update-review-cancel",
                            tr(bardo, Text::UpdateCancel),
                            kit::Rank::Secondary,
                        )
                        .disabled(self.installing)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.review = false;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "update-review-install",
                            tr(bardo, Text::UpdateInstallAndRestart),
                            kit::lead_if(
                                !(block.is_some() || self.installing),
                                kit::Lead::Decision,
                            ),
                        )
                        .loading(self.installing)
                        .disabled(block.is_some() || self.installing)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.install(cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for UpdateCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.view.available.clone() {
            Some(update) => self.render_available(&update, cx),
            None => div().into_any_element(),
        }
    }
}

/// Settings › About's Updates section.
pub struct UpdatePanel {
    bardo: Entity<Bardo>,
    /// The settings screen's scroll, so the tour brings it into view.
    scroll: ScrollHandle,
    view: UpdateView,
    card: Entity<UpdateCard>,
    /// The switch could not be saved.
    error: Option<Text>,
    _subscriptions: Vec<Subscription>,
}

impl UpdatePanel {
    pub fn new(bardo: Entity<Bardo>, scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        // A check that ended, the switch, the language.
        let subscriptions = vec![cx.observe(&bardo, |this, bardo, cx| {
            this.view = bardo.read(cx).update_view();
            cx.notify();
        })];
        let view = bardo.read(cx).update_view();
        let card = cx.new(|cx| UpdateCard::new(bardo.clone(), CardPlace::About, cx));
        Self {
            bardo,
            scroll,
            view,
            card,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn check_now(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        check(&self.bardo, true, cx);
    }

    fn set_check(&mut self, on: bool, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_update_check(on).is_ok();
            cx.notify();
            saved
        });
        self.error = (!saved).then_some(Text::UpdateSwitchNotSaved);
        cx.notify();
    }

    /// When the last check ran and what it found.
    fn last_check_line(&self, bardo: &Bardo) -> String {
        let Some(last) = self.view.last_check else {
            return bardo.text(Text::UpdatesNever).into_owned();
        };
        let when = bardo.backup_time_text(last.at);
        let text = match last.found {
            UpdateFound::UpToDate => Text::UpdatesUpToDate,
            UpdateFound::Newer => Text::UpdatesFoundNewer,
            UpdateFound::NoRelease => Text::UpdatesNoRelease,
            UpdateFound::Offline => Text::UpdatesOffline,
            UpdateFound::RateLimited(Some(until)) => {
                return bardo.text_with(
                    Text::UpdatesRateLimited,
                    &[("when", &bardo.backup_time_text(until))],
                );
            }
            UpdateFound::RateLimited(None) => {
                return bardo.text(Text::UpdatesRateLimitedLater).into_owned();
            }
            UpdateFound::Failed => Text::UpdatesFailed,
        };
        bardo.text_with(text, &[("when", &when)])
    }
}

/// A download that failed, with why.
fn failure(bardo: &Bardo, job: &Job, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    v_flex()
        .gap_1()
        .child(kit::notice(
            Tone::Danger,
            tr(bardo, Text::UpdateDownloadFailed),
            cx,
        ))
        .children(
            job.failure()
                .filter(|_| job.state() == JobState::Failed)
                .map(|failure| {
                    div()
                        .pl(kit::scaled(20.))
                        .text_caption()
                        .text_color(t.text2)
                        .child(format!(
                            "{} {}",
                            // The provider is GitHub: say so.
                            if failure.kind == JobFailureKind::ProviderUnavailable {
                                bardo.text(Text::UpdateDownloadUnreachable)
                            } else {
                                bardo.text(Text::JobFailureKindName(failure.kind))
                            },
                            failure.detail
                        ))
                }),
        )
        .into_any_element()
}

impl Render for UpdatePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let body = |text: Text| div().text_body().text_color(t.text2).child(tr(bardo, text));
        // The updates as a group of the About form.
        let mut section = FormGroup::new(tr(bardo, Text::UpdatesTitle));
        if self.view.installation == Installation::Store {
            section = section.body(body(Text::UpdatesStore));
        } else {
            let checking = self.view.checking;
            section = section
                .body(body(Text::UpdatesSummary))
                .body(
                    kit::checkbox(
                        "update-check-switch",
                        tr(bardo, Text::UpdatesSwitch),
                        self.view.check_on,
                    )
                    .on_click(
                        cx.listener(|this, checked: &bool, _, cx| this.set_check(*checked, cx)),
                    ),
                )
                .body(
                    h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_3()
                        .gap_y_1()
                        .child(
                            kit::button(
                                "update-check-now",
                                tr(
                                    bardo,
                                    if checking {
                                        Text::UpdatesChecking
                                    } else {
                                        Text::UpdatesCheckNow
                                    },
                                ),
                                kit::Rank::Secondary,
                            )
                            .loading(checking)
                            .disabled(checking)
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.check_now(cx)),
                            ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .text_color(t.text2)
                                .child(SharedString::from(self.last_check_line(bardo))),
                        ),
                )
                .when(self.view.installation == Installation::Source, |section| {
                    section.body(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::UpdatesSource)),
                    )
                });
        }
        let error = self
            .error
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));
        let available = self.view.available.is_some().then(|| self.card.clone());
        layout::page_group(
            section
                .bodies(error)
                .bodies(available)
                .anchor(TourAnchor::Control(Control::AboutUpdates)),
            1,
            Some(&self.scroll),
            cx,
        )
    }
}

/// The popup over the screens with the newer release's notes (#359),
/// opened from the banner. Its header goes on to Settings › About, or
/// closes it; so does Esc.
pub struct UpdateNotes {
    bardo: Entity<Bardo>,
    card: Entity<UpdateCard>,
    /// Given the keyboard as the banner opens it, so Esc closes it.
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl UpdateNotes {
    pub fn new(bardo: Entity<Bardo>, cx: &mut Context<Self>) -> Self {
        let card = cx.new(|cx| UpdateCard::new(bardo.clone(), CardPlace::Popup, cx));
        let subscriptions = vec![cx.observe(&bardo, |_, _, cx| cx.notify())];
        Self {
            bardo,
            card,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// What the banner gives the keyboard to as it opens the notes.
    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn is_open(&self, cx: &App) -> bool {
        self.bardo.read(cx).update_notes_open()
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.bardo.update(cx, |bardo, cx| {
            bardo.close_update_notes();
            cx.notify();
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            self.close(cx);
            cx.stop_propagation();
        }
    }
}

impl Render for UpdateNotes {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bardo = self.bardo.read(cx);
        let version = bardo
            .update_notes_open()
            .then(|| bardo.update_banner())
            .flatten();
        let Some(version) = version else {
            return div().into_any_element();
        };
        let t = look(cx).tokens;
        let header = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().child(kit::title(
                bardo.text_with(Text::UpdateAvailable, &[("version", &version.to_string())]),
            )))
            .child(
                // Goes on inside Bardo, so no external-link arrow (the
                // release page has it): "open as a full page".
                kit::icon_button(
                    "update-popup-full",
                    Lucide::Maximize2,
                    tr(bardo, Text::UpdateNotesOpenAbout),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.close(cx);
                    guide::go(GuidePlace::Settings(SettingsTab::About), window, cx);
                })),
            )
            .child(
                kit::icon_button(
                    "update-popup-close",
                    IconName::Close,
                    tr(bardo, Text::UpdateNotesClose),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
            );
        let card = kit::overlay(cx)
            .w(kit::scaled(640.))
            .max_w_full()
            .max_h_full()
            .p_4()
            .gap_3()
            .border_color(t.accent_edge)
            .child(header)
            .child(v_flex().flex_shrink_1().min_h_0().child(self.card.clone()));
        // Over the screens, which take no clicks while it is up.
        div()
            .id("update-popup")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.app.opacity(0.8))
            .child(card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_app::TextRole;
    use bardo_app::bardo_domain::{Release, UiStyle};
    use gpui_kit::{TestAppContext, TestDispatcher};

    use super::*;
    use crate::appearance;
    use crate::text_roles::Watch;

    /// Issue #866: the showcase knows no newer release, so `text_roles`
    /// does not draw this card.
    #[test]
    fn a_releases_notes_are_text_of_the_body_under_the_cards_title() {
        let bardo = crate::headless::bardo();
        let watch = Arc::new(Watch::default());
        let mut cx =
            TestAppContext::build_with_text_system(TestDispatcher::new(0), None, watch.clone());
        cx.update(|cx| {
            gpui_kit::init(cx);
            appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
            layout::follow(&bardo, cx);
        });
        let (card, cx) = cx.add_window_view(|_, cx| {
            let bardo = cx.new(|_| bardo);
            let mut card = UpdateCard::new(bardo, CardPlace::About, cx);
            card.view.available = Some(AvailableUpdate {
                release: Release {
                    version: Version::new(99, 0, 0),
                    page: String::new(),
                    notes: "# Large\n\n## News\n\nA paragraph.\n\n### Fixes\n\n- A point.".into(),
                    published_at: None,
                    assets: Vec::new(),
                },
                installable: false,
                download: None,
                ready: false,
                install_block: None,
            });
            card
        });
        // The window opens in the first style: last here, so it is a change too.
        for style in UiStyle::ALL.iter().rev() {
            cx.run_until_parked();
            watch.take();
            // A line is laid out again only when its size changes, which
            // every style does.
            cx.update(|_, cx| appearance::restyle(*style, cx));
            card.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            let (body, heading) = cx.update(|window, cx| {
                let t = look(cx).tokens;
                let px = |role| t.text(role).to_pixels(window.rem_size());
                (px(TextRole::Body), px(TextRole::Heading))
            });
            let texts = watch.take();
            let size = |wanted: &str| {
                texts
                    .iter()
                    .find(|(text, _)| text.contains(wanted))
                    .unwrap_or_else(|| panic!("{wanted} is not drawn: {texts:?}"))
                    .1
            };
            assert_eq!(size("99.0.0"), heading, "{style:?}");
            for note in ["Large", "News", "A paragraph.", "Fixes", "A point."] {
                assert_eq!(size(note), body, "{note}, {style:?}");
            }
        }
    }
}
