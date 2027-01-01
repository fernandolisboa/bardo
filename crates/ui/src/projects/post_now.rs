//! What to do next with a network's post (#984): the block *Post*, right
//! under the picked network's name on Publish. One line says where the post
//! stands, one button leads ([`PostStep`] says which) and the others stand
//! beside it; then what the network must be told and what the post still
//! lacks. The review of an upload opens in it. What the post is made of
//! comes after it, and the numbers of a post that is up at the end.

use std::rc::Rc;

use bardo_app::bardo_domain::Network;
use bardo_app::{
    ByHand, Control, ExportTarget, ExportView, PostStep, PublishedPost, Text, TourAnchor, WayOut,
    export_job_networks,
};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, SharedString, div};

use super::export::{field_label, is_running};
use super::{PostSaid, ProjectsScreen};
use crate::appearance::look;
use crate::kit::Leading as _;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::{guide, metrics};

/// Whether the field for the link of `target`'s post is on screen before
/// there is one.
pub(super) fn takes_link(target: &ExportTarget) -> bool {
    target.posted.is_none() && target.can_mark_posted() && !target.file_only
}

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
            // Tab goes on from here once the button pressed is gone.
            .track_focus(&self.post_focus)
            .relative()
            .child(kit::reveal_once(self.led_to.post.clone(), scroll))
            .child(heading);
        let upload_anchor = TourAnchor::Control(Control::PublishUpload);
        if let Some(review) = self.open_upload_card(cx) {
            // The review says what follows by itself, and asks for it.
            return kit::anchor_in(upload_anchor, block.child(review), scroll).into_any_element();
        }

        let bardo = self.bardo.read(cx);
        let error = match &self.post_error {
            Some(PostSaid::Refused(text)) => {
                Some(kit::said(Tone::Danger, *text, bardo, cx).into_any_element())
            }
            // The field says it.
            Some(PostSaid::Link(_)) | None => None,
        };
        let post_anchor = TourAnchor::Control(Control::PublishPost);
        let linking = takes_link(target);
        let mut link = (linking || self.post_editing).then(|| {
            kit::anchor_in(post_anchor, self.link_field(target, step, cx), scroll)
                .into_any_element()
        });
        // The link of a post that is up, or a draft to post, leads: it stands
        // under the state. Any other upload has its own next step first.
        let drafted = self.draft_waits(target, cx);
        let mut linked = None;
        if let Some(post) = &target.posted {
            block = block.child(self.post_said(target, step, cx));
            if link.is_none() {
                let own = self.linked_post(post, step, drafted, cx);
                linked = Some(kit::anchor_in(post_anchor, own, scroll).into_any_element());
            }
            if step == PostStep::Open || drafted || self.post_editing {
                block = block.children(link.take()).children(linked.take());
            }
        }
        block = block.children(
            (self.refused_line(step, cx)).or_else(|| self.post_line(view, target, step, cx)),
        );
        // The field leads once there is an export to have posted; before
        // that it waits under what comes first.
        if step == PostStep::Link {
            block = block.children(link.take());
        }
        let actions = self.post_actions(view, target, step, cx);
        let held = matches!(step, PostStep::Export(_) | PostStep::Review)
            .then(|| self.export_held(view, network, cx))
            .flatten();
        block = block
            .when(!actions.is_empty(), |block| {
                block.child(kit::buttons().children(actions))
            })
            .children(held.map(|why| {
                kit::note_said(why, self.bardo.read(cx), cx)
                    .debug_selector(|| "post-export-held".into())
            }))
            .children(self.upload_said(step, cx))
            .children(error)
            .children(linked)
            .children(link);

        // What to say or to add before it is posted: an upload on its way
        // had it settled in its review.
        let to_go = !matches!(step, PostStep::Upload | PostStep::Open);
        let bardo = self.bardo.read(cx);
        if to_go && view.disclosure {
            block = block.child(kit::anchor_in(
                TourAnchor::Control(Control::PublishDisclosure),
                kit::notice(Tone::Warning, bardo.disclosure_text(network), cx).text_caption(),
                scroll,
            ));
        }
        if to_go && network == Network::YouTube {
            block = block.children(
                self.lacks_notices("post", view.lacks_to_say(), cx)
                    .into_iter()
                    .map(|notice| kit::standing_in_line(notice, cx)),
            );
        }
        kit::anchor_in(upload_anchor, block, scroll).into_any_element()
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
        } else if target.posted.is_some()
            && matches!(step, PostStep::Review | PostStep::Export(_))
            && !matches!(step, PostStep::Export(ByHand::Held(_)))
        {
            // The upload that failed says what comes next: it is not ready.
            return None;
        } else {
            // A loose video has no channel to add an account to.
            let says = match step {
                PostStep::Export(ByHand::NoAccount) if !view.loose => Text::ExportFileOnly,
                // Its file is of an earlier video than the one on screen.
                PostStep::Link if target.render_outdated() => Text::PostNextLinkOlder,
                PostStep::Folder if target.render_outdated() => Text::PostNextFolderOlder,
                _ => says,
            };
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
        let dated = bardo
            .text(says)
            .contains("{when}")
            .then(|| target.last.as_ref().map(|export| export.exported_at))
            .flatten();
        let line = div()
            .w_full()
            .min_w_0()
            .text_body()
            .debug_selector(|| "post-line".into())
            .child(SharedString::from(line));
        Some(match dated {
            Some(at) => kit::dated("post-line", line, bardo, at).into_any_element(),
            None => line.into_any_element(),
        })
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
            PostStep::Export(_) => {
                actions.extend(self.ad_items_button(view, network, cx));
                actions.extend(self.export_one_button(view, network, true, cx));
            }
            PostStep::Folder => {
                actions.extend(self.show_folder(target, kit::Lead::NextStep, cx));
                if target.render_outdated() {
                    actions.push(open_render(kit::Rank::Secondary.into(), cx));
                }
            }
            _ => {}
        }
        // The network goes on by itself: the account only changes it.
        if self.scheduled_away(cx).is_some() {
            actions.push(self.connect_button(kit::Rank::Secondary.into(), cx));
        }
        // Without its account whatever the upload does next would fail.
        let connects_first = step == PostStep::Upload && self.upload_wants_account(cx).is_some();
        if connects_first {
            actions.push(self.connect_button(kit::Lead::NextStep.into(), cx));
        }
        actions.extend(self.upload_actions(step, !connects_first, cx));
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
        // The line over them says what an account would add.
        match step {
            PostStep::Export(ByHand::NotConnected | ByHand::ReconnectNeeded) => {
                actions.push(self.connect_button(kit::Rank::Secondary.into(), cx));
            }
            PostStep::Export(ByHand::NoAccount) if !view.loose => {
                let bardo = self.bardo.read(cx);
                actions.push(
                    kit::way_out(
                        "post-accounts",
                        WayOut::Accounts,
                        kit::Rank::Secondary,
                        bardo,
                    )
                    .debug_selector(|| "post-accounts".into())
                    .into_any_element(),
                );
            }
            _ => {}
        }
        actions
    }

    /// *Connect the account*, which opens Accounts on the video's channel.
    fn connect_button(&self, asked: kit::Asked, cx: &App) -> AnyElement {
        let connect = tr(self.bardo.read(cx), Text::PostConnect);
        kit::button("post-connect", connect, asked)
            .debug_selector(|| "post-connect".into())
            .on_click(|_, window, cx| guide::follow(WayOut::Accounts, window, cx))
            .into_any_element()
    }

    /// Why *Export* of `network` alone is off: it would write what is not
    /// saved, or an ad not acknowledged.
    fn export_held(&self, view: &ExportView, network: Network, cx: &App) -> Option<Text> {
        if is_running(view.export_job.as_ref()) {
            None
        } else if self.network_unsaved(network, cx) {
            Some(Text::PostExportSaveFirst)
        } else {
            (view.ad.as_ref())
                .is_some_and(|ad| self.ad_left(ad) > 0)
                .then_some(Text::AdNotAcknowledged)
        }
    }

    /// The way to the ad's items, far below, while they are what holds the
    /// export.
    fn ad_items_button(
        &self,
        view: &ExportView,
        network: Network,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.export_held(view, network, cx) != Some(Text::AdNotAcknowledged) {
            return None;
        }
        Some(
            kit::button(
                "post-ad-items",
                tr(self.bardo.read(cx), Text::PostAdItems),
                kit::Lead::NextStep,
            )
            .debug_selector(|| "post-ad-items".into())
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.led_to.ad.set(true);
                window.focus(&this.ad_focus, cx);
                cx.notify();
            }))
            .into_any_element(),
        )
    }

    /// *Export* of `network` alone: off while something holds it, which is
    /// said under the row.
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
        let held = self.export_held(view, network, cx).is_some();
        Some(
            kit::button(
                "post-export",
                tr(self.bardo.read(cx), Text::PostExport),
                kit::lead_if(leads && !held, kit::Lead::NextStep),
            )
            .disabled(held)
            .debug_selector(|| "post-export".into())
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.post_focus, cx);
                this.export_one(network, window, cx);
            }))
            .into_any_element(),
        )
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
        let wrong = match &self.post_error {
            Some(PostSaid::Link(why)) => Some(kit::field_error(why.clone(), cx)),
            Some(PostSaid::Refused(_)) | None => None,
        };
        let field = kit::buttons()
            // Beside the field, not beside what is wrong with it.
            .map(|row| match wrong {
                Some(_) => row.items_start(),
                None => row.items_center(),
            })
            // Room for the start of a link, or the field takes a line of
            // its own.
            .child(
                v_flex()
                    .flex_1()
                    .min_w(kit::scaled(200.))
                    .gap_1()
                    .child(
                        kit::input(&self.post_link)
                            .called(tr(bardo, Text::PublicationLinkPlaceholder)),
                    )
                    .children(wrong),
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
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.reset_post(window, cx);
                        this.leave_link(window, cx);
                        cx.notify();
                    }))
                    .debug_selector(|| "post-cancel".into()),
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

    /// Whether the post is a TikTok draft in the inbox, for the creator to
    /// post in the app.
    fn draft_waits(&self, target: &ExportTarget, cx: &App) -> bool {
        (target.posted.as_ref())
            .is_some_and(|post| self.bardo.read(cx).draft_note(&post.publication).is_some())
    }

    /// The state of the linked or uploaded post, and what the creator does
    /// with a draft.
    fn post_said(
        &self,
        target: &ExportTarget,
        step: PostStep,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(post) = target.posted.as_ref() else {
            return div().into_any_element();
        };
        let note = self.bardo.read(cx).draft_note(&post.publication);
        let note = note
            .filter(|_| !self.post_editing)
            .map(|note| self.draft_note(note, cx));
        let connects = step == PostStep::Upload && self.upload_wants_account(cx).is_some();
        let bardo = self.bardo.read(cx);
        let state = if connects {
            metrics::post_state_over_connect(bardo, post, "post", cx)
        } else {
            metrics::post_state(bardo, post, "post", cx)
        };
        v_flex()
            .gap_2()
            .child(state)
            .children(super::youtube::thumbnail_outcome(
                bardo,
                &post.publication,
                cx,
            ))
            .children(note)
            .into_any_element()
    }

    /// The link of the linked or uploaded post, and what changes it.
    fn linked_post(
        &self,
        post: &PublishedPost,
        step: PostStep,
        drafted: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mut section = v_flex().gap_2();
        let publication = &post.publication;
        let network = publication.network;
        let uploading = bardo
            .upload_state(publication)
            .is_some_and(|state| state.is_active());
        let url = publication.link.as_ref().map(|link| link.url().to_owned());
        let linked = url.is_some();
        let change = url.clone().unwrap_or_default();
        let id = publication.id;
        section = section.children(url.map(|url| {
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
                    .taking_focus(&self.post_after)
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
                                .taking_focus(&self.post_keep)
                                .debug_selector(|| "post-remove-keep".into())
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.post_confirm_remove = false;
                                        this.leave_link(window, cx);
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
                                .debug_selector(|| "post-remove-confirm".into())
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
                                if linked {
                                    Text::PublicationChange
                                } else {
                                    Text::PublicationMark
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
                        .map(|button| match linked {
                            true => button,
                            false => button.taking_focus(&self.post_after),
                        })
                        .debug_selector(|| "post-change".into())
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
                        .debug_selector(|| "post-remove".into())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.ask_remove_post(window, cx);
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
