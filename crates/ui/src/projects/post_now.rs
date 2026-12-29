//! What to do next with a network's post (#984): the block *Post*, right
//! under the picked network's name on Publish. One line says where the post
//! stands, one button leads ([`PostStep`] says which) and the others stand
//! beside it; then what the network must be told and what the post still
//! lacks. The review of an upload opens in it. What the post is made of
//! comes after it, and the numbers of a post that is up at the end.

use std::rc::Rc;

use bardo_app::bardo_domain::Network;
use bardo_app::{
    ByHand, Control, Destination, ExportTarget, ExportView, GuidePlace, PostStep, Text, TourAnchor,
    export_job_networks,
};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, SharedString, div};

use super::export::{field_label, is_running};
use super::{ProjectsScreen, muted};
use crate::appearance::look;
use crate::kit::Leading as _;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::{guide, metrics};

impl ProjectsScreen {
    /// Whether a render of the video runs or waits.
    pub(super) fn video_rendering(&self) -> bool {
        let summary = self.render_summary.as_ref();
        is_running(summary.and_then(|summary| summary.job.as_ref()))
    }

    /// The next step of `target`'s post.
    pub(super) fn post_step(&self, target: &ExportTarget, cx: &App) -> PostStep {
        let review = (self.upload_now.as_ref()).filter(|now| now.network == target.network);
        let state = (target.posted.as_ref())
            .and_then(|post| self.bardo.read(cx).upload_state(&post.publication));
        PostStep::of(target, review, state.as_ref(), self.video_rendering())
    }

    /// The next step of the picked network's post.
    pub(super) fn shown_step(&self, view: &ExportView, cx: &App) -> Option<PostStep> {
        (self.shown_network(view)).map(|target| self.post_step(target, cx))
    }

    /// The block *Post* of `target`.
    pub(super) fn post_now(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let network = target.network;
        let step = self.post_step(target, cx);
        let scroll = Some(&self.publish_scroll);
        self.drawn.publish(|shown| shown.post |= !target.file_only);
        let bardo = self.bardo.read(cx);
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(field_label(tr(bardo, Text::PublicationTitle)))
            .children(self.upload_mark(cx));
        let mut block = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .debug_selector(|| "post-now".into())
            .child(heading);
        let upload_anchor = TourAnchor::Control(Control::PublishUpload);
        if let Some(review) = self.open_upload_card(cx) {
            // The review says what follows by itself, and asks for it.
            return block
                .child(kit::anchor_in(upload_anchor, review, scroll))
                .into_any_element();
        }

        let error = self
            .post_error
            .clone()
            .map(|error| kit::notice(Tone::Danger, error, cx).into_any_element());
        let post_anchor = TourAnchor::Control(Control::PublishPost);
        let linking = target.posted.is_none() && target.can_mark_posted() && !target.file_only;
        let mut link = (linking || self.post_editing).then(|| {
            kit::anchor_in(post_anchor, self.link_field(target, step, cx), scroll)
                .into_any_element()
        });
        if let Some(post) = &target.posted {
            block = block.child(match link.take() {
                Some(field) => v_flex()
                    .gap_2()
                    .child(field)
                    .child(metrics::post_state(self.bardo.read(cx), post, "post", cx))
                    .into_any_element(),
                None => kit::anchor_in(post_anchor, self.linked_post(target, step, cx), scroll)
                    .into_any_element(),
            });
        }
        block = block.children(self.post_line(view, target, step, cx));
        // The field leads once there is an export to have posted; before
        // that it waits under what comes first.
        if step == PostStep::Link {
            block = block.children(link.take());
        }
        let actions = self.post_actions(view, target, step, cx);
        let said = self.upload_said(step, cx);
        if !actions.is_empty() || !said.is_empty() {
            let acts = v_flex()
                .gap_2()
                .when(!actions.is_empty(), |column| {
                    column.child(kit::buttons().children(actions))
                })
                .children(said);
            block = block.child(match self.upload_now {
                Some(_) => kit::anchor_in(upload_anchor, acts, scroll).into_any_element(),
                None => acts.into_any_element(),
            });
        }
        block = block.children(error).children(link);

        let bardo = self.bardo.read(cx);
        if view.disclosure {
            block = block.child(kit::anchor_in(
                TourAnchor::Control(Control::PublishDisclosure),
                kit::notice(Tone::Warning, bardo.disclosure_text(network), cx),
                scroll,
            ));
        }
        if network == Network::YouTube {
            block = block.children(
                self.lacks_notices("post", view.lacks_to_say(), cx)
                    .into_iter()
                    .map(|notice| kit::standing_in_line(notice, cx)),
            );
        }
        block.into_any_element()
    }

    /// Where the post stands, in one line.
    fn post_line(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        step: PostStep,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let says = step.says()?;
        let exporting = (view.export_job.as_ref())
            .filter(|job| is_running(Some(job)))
            .filter(|_| matches!(step, PostStep::Export(_) | PostStep::Review));
        let line = if let Some(job) = exporting {
            let (done, total) = export_job_networks(job);
            bardo.text_with(
                Text::ExportRunning,
                &[
                    ("done", &(done + 1).min(total.max(1)).to_string()),
                    ("total", &total.to_string()),
                ],
            )
        } else if view.writing.contains(&target.network) && matches!(step, PostStep::Texts(_)) {
            bardo.text(Text::MetadataRunning).into_owned()
        } else {
            let when = (target.last.as_ref())
                .map(|export| bardo.time_ago(export.exported_at))
                .unwrap_or_default();
            bardo.text_with(
                says,
                &[
                    ("network", &bardo.text(Text::NetworkName(target.network))),
                    ("when", &when),
                ],
            )
        };
        Some(
            div()
                .w_full()
                .min_w_0()
                .text_body()
                .debug_selector(|| "post-line".into())
                .child(SharedString::from(line))
                .into_any_element(),
        )
    }

    /// The buttons of `step`, the one that leads first.
    fn post_actions(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        step: PostStep,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let account = target.account;
        let network = target.network;
        let open_render = |rank: kit::Asked, cx: &mut Context<Self>| {
            kit::button(
                "export-render-again",
                tr(self.bardo.read(cx), Text::EmptyOpenRender),
                rank,
            )
            .debug_selector(|| "export-render-again".into())
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.show_render_target(account, window, cx);
            }))
            .into_any_element()
        };
        let mut actions = Vec::new();
        match step {
            PostStep::Render(_) => actions.push(open_render(kit::Lead::NextStep.into(), cx)),
            PostStep::Export(_) => actions.extend(self.export_one_button(view, network, true, cx)),
            PostStep::Folder => {
                actions.extend(self.show_folder(target, kit::Lead::NextStep, cx));
            }
            _ => {}
        }
        actions.extend(self.upload_actions(step, cx));
        match step {
            PostStep::Review => actions.extend(self.export_one_button(view, network, false, cx)),
            PostStep::Link => {
                actions.extend(self.show_folder(target, kit::Rank::Secondary, cx));
                if target.render_outdated() {
                    actions.push(open_render(kit::Rank::Secondary.into(), cx));
                }
            }
            _ => {}
        }
        // Beside a retry too: it would fail again without the account.
        let connects = matches!(
            step,
            PostStep::Upload | PostStep::Export(ByHand::NotConnected | ByHand::ReconnectNeeded)
        );
        if connects && self.upload_wants_account(cx).is_some() {
            let connect = tr(self.bardo.read(cx), Text::PostConnect);
            actions.push(
                kit::button("post-connect", connect, kit::Rank::Secondary)
                    .debug_selector(|| "post-connect".into())
                    .on_click(|_, window, cx| {
                        guide::go(GuidePlace::Screen(Destination::Accounts), window, cx)
                    })
                    .into_any_element(),
            );
        }
        actions
    }

    /// *Export* of `network` alone. Off, with the reason under it, while it
    /// would write what is not saved or an ad is not acknowledged.
    fn export_one_button(
        &self,
        view: &ExportView,
        network: Network,
        leads: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if is_running(view.export_job.as_ref()) {
            return None;
        }
        let ad_left = view.ad.as_ref().is_some_and(|ad| self.ad_left(ad) > 0);
        let held = if self.network_unsaved(network, cx) {
            Some(Text::PostExportSaveFirst)
        } else {
            ad_left.then_some(Text::AdNotAcknowledged)
        };
        let bardo = self.bardo.read(cx);
        let button = kit::button(
            "post-export",
            tr(bardo, Text::PostExport),
            kit::lead_if(leads && held.is_none(), kit::Lead::NextStep),
        )
        .disabled(held.is_some())
        .debug_selector(|| "post-export".into())
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.export_one(network, window, cx);
        }));
        Some(match held {
            None => button.into_any_element(),
            Some(why) => v_flex()
                .min_w_0()
                .gap_1()
                .items_start()
                .child(button)
                .child(muted(cx, tr(bardo, why)))
                .into_any_element(),
        })
    }

    /// *Show in folder* of `target`'s last export, while it is there.
    pub(super) fn show_folder(
        &self,
        target: &ExportTarget,
        asked: impl Into<kit::Asked>,
        cx: &App,
    ) -> Option<AnyElement> {
        let export = target.last.as_ref()?;
        let bardo = self.bardo.read(cx);
        let folder = bardo.export_folder(export);
        let video = folder.join(&export.video_file);
        let path = [video, folder].into_iter().find(|path| path.exists())?;
        Some(
            kit::button(
                "export-show-folder",
                tr(bardo, Text::ExportShowFolder),
                asked,
            )
            .debug_selector(|| "export-show-folder".into())
            .on_click(move |_, _, cx| cx.reveal_path(&path))
            .into_any_element(),
        )
    }

    /// The field the post's link is pasted in.
    fn link_field(
        &self,
        target: &ExportTarget,
        step: PostStep,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let network = target.network;
        let editing = self.post_editing;
        let bardo = self.bardo.read(cx);
        let field = kit::buttons()
            .items_center()
            // Room for the start of a link, or the field takes a line of
            // its own.
            .child(
                div()
                    .flex_1()
                    .min_w(kit::scaled(200.))
                    .child(kit::input(&self.post_link)),
            )
            .child(
                kit::button(
                    "post-mark",
                    tr(
                        bardo,
                        if editing {
                            Text::PublicationSave
                        } else {
                            Text::PublicationMark
                        },
                    ),
                    kit::lead_if(editing || step == PostStep::Link, kit::Lead::NextStep),
                )
                .debug_selector(|| "post-mark".into())
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.mark_posted(network, false, window, cx);
                })),
            )
            .when(editing, |row| {
                row.child(
                    kit::button(
                        "post-cancel",
                        tr(bardo, Text::PublicationCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.reset_post(window, cx);
                            cx.notify();
                        },
                    )),
                )
            });
        v_flex()
            .gap_2()
            .child(field)
            .children(
                self.post_confirm_replace
                    .then(|| self.replace_upload_card(network, cx)),
            )
            .into_any_element()
    }

    /// A TikTok draft in the inbox: what the creator does in the app.
    fn draft_note_of(&self, target: &ExportTarget, cx: &mut Context<Self>) -> Option<AnyElement> {
        let post = target.posted.as_ref()?;
        let note = self.bardo.read(cx).draft_note(&post.publication)?;
        Some(self.draft_note(note, cx))
    }

    /// The linked or uploaded post: its state, its link and what changes it.
    fn linked_post(
        &self,
        target: &ExportTarget,
        step: PostStep,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(post) = target.posted.as_ref() else {
            return div().into_any_element();
        };
        let network = target.network;
        let note = self.draft_note_of(target, cx);
        let drafted = note.is_some();
        let bardo = self.bardo.read(cx);
        let mut section = v_flex().gap_2();
        let publication = &post.publication;
        let uploading = bardo
            .upload_state(publication)
            .is_some_and(|state| state.is_active());
        let url = publication.link.as_ref().map(|link| link.url().to_owned());
        let change = url.clone().unwrap_or_default();
        let id = publication.id;
        section = section
            .child(metrics::post_state(bardo, post, "post", cx))
            .children(super::youtube::thumbnail_outcome(bardo, publication, cx))
            .children(note)
            .children(url.map(|url| {
                let open = url.clone();
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::well(cx)
                            .flex_1()
                            .min_w_0()
                            .text_caption()
                            .truncate()
                            .child(SharedString::from(url)),
                    )
                    .child(
                        kit::button(
                            "post-open",
                            tr(bardo, Text::PublicationOpen),
                            kit::lead_if(step == PostStep::Open, kit::Lead::NextStep),
                        )
                        .debug_selector(|| "post-open".into())
                        .on_click(move |_, _, cx| cx.open_url(&open)),
                    )
            }));
        if self.post_confirm_remove {
            section = section.child(
                kit::card(cx)
                    .p_3()
                    .gap_2()
                    .border_color(look(cx).tokens.accent_edge)
                    .child(div().text_body().child(SharedString::from(bardo.text_with(
                        Text::PublicationRemoveConfirm,
                        &[("network", &bardo.text(Text::NetworkName(network)))],
                    ))))
                    .child(
                        kit::buttons()
                            .justify_end()
                            .child(
                                kit::button(
                                    "post-remove-keep",
                                    tr(bardo, Text::PublicationRemoveKeep),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.post_confirm_remove = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    "post-remove-confirm",
                                    tr(bardo, Text::PublicationRemove),
                                    kit::Rank::Danger,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.remove_post(id, window, cx);
                                    },
                                )),
                            ),
                    ),
            );
        } else if !uploading {
            section = section.child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        kit::button(
                            "post-change",
                            tr(
                                bardo,
                                if drafted {
                                    Text::PublicationMark
                                } else {
                                    Text::PublicationChange
                                },
                            ),
                            kit::Rank::Secondary,
                        )
                        .map(|button| {
                            if drafted {
                                button.leading("post-change", kit::Lead::Decision)
                            } else {
                                button.ghost()
                            }
                        })
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.change_post(change.clone(), window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "post-remove",
                            tr(bardo, Text::PublicationRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.post_confirm_remove = true;
                                this.post_error = None;
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        section.into_any_element()
    }

    /// The numbers of the post that is up, with its sync, and what they were.
    pub(super) fn post_numbers(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let post = target.posted.as_ref().filter(|_| !self.post_editing)?;
        let publication = &post.publication;
        let bardo = self.bardo.read(cx);
        let mut section = v_flex().gap_2();
        let over = self
            .post_retention
            .as_ref()
            .and_then(|(_, over)| over.as_ref())
            .filter(|over| over.publication == publication.id);
        section = section.children(metrics::post_metrics(bardo, post, over, "post", cx));
        if let Some(over) = over {
            let screen = cx.entity().downgrade();
            let project = over.project;
            let show: metrics::ShowDrop = Rc::new(move |at, _, cx| {
                let _ = screen.update(cx, |_, cx| {
                    cx.emit(crate::performance::OpenRetention { project, at })
                });
            });
            section = section.child(metrics::drops(bardo, over, "post", Some(show), None, cx));
        }
        if post.is_synced() {
            self.drawn.publish(|shown| shown.sync = true);
            let status = &view.metrics;
            section = section
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(metrics::sync_state(bardo, status, "post-sync", cx))
                        .when(status.can_sync(), |row| {
                            row.child(
                                kit::button(
                                    "post-sync-now",
                                    tr(bardo, Text::MetricsSyncNow),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.sync_metrics(window, cx);
                                    },
                                )),
                            )
                        }),
                )
                .children(
                    metrics::sync_notices(bardo, status, "post-sync")
                        .into_iter()
                        .map(|notice| kit::standing(notice, cx)),
                )
                .children(metrics::history(bardo, post, cx));
        }
        Some(section.into_any_element())
    }
}
