//! Credits at the Publish stage (#442, docs/spec/dossier.md *Originality
//! and disclosure*): where the picked network's credits go (the end of
//! the post's text, or the credits card its render ends on), the block
//! itself, the refusal when neither can carry it, and the free re-check
//! of the found media's pages, which never blocks publishing.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bardo_app::bardo_domain::{Placement, VideoProjectId};
use bardo_app::{Control, ExportTarget, PageCheck, PageCheckItem, Text, TourAnchor};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, SharedString, div};

use super::ProjectsScreen;
use crate::appearance::look;
use crate::guide;
use crate::kit::{self, Tone};
use crate::shell::tr;

impl ProjectsScreen {
    /// The picked network's credits, or nothing when its render shows
    /// only the user's own material.
    pub(super) fn credits_section(
        &self,
        video: VideoProjectId,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if target.credits.trim().is_empty() {
            return None;
        }
        let draft = target
            .metadata
            .as_ref()
            .map(|_| self.metadata_draft(cx));
        let placement = match &draft {
            Some(draft) => target.placement_for(draft),
            None => target.placement(),
        };
        let bardo = self.bardo.read(cx);
        let seconds = target
            .render
            .as_ref()
            .map(|render| render.credits.card_length.as_secs())
            .unwrap_or_default()
            .to_string();
        let place = match placement {
            Placement::None => None,
            Placement::Text => Some(kit::notice(Tone::Info, tr(bardo, Text::CreditsInText), cx)),
            Placement::Card => Some(kit::notice(
                Tone::Info,
                bardo.text_with(Text::CreditsOnCard, &[("seconds", &seconds)]),
                cx,
            )),
            Placement::Missing => Some(kit::notice(
                Tone::Danger,
                tr(bardo, Text::CreditsMissing),
                cx,
            )),
        };
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(tr(bardo, Text::CreditsTitle)),
            )
            .child(guide::info(
                bardo,
                "credits-info",
                tr(bardo, Text::CreditsHint),
                guide::refs::UPLOADING_CREDITS,
            ));
        let block = kit::well(cx)
            .text_xs()
            .child(SharedString::from(target.credits.clone()));
        let section = v_flex()
            .gap_2()
            .child(heading)
            .children(place.map(IntoElement::into_any_element))
            .child(block)
            .child(self.page_recheck(video, cx));
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishCredits),
                section,
                Some(&self.publish_scroll),
            )
            .into_any_element(),
        )
    }

    /// *Check the pages again* and what the last check found.
    fn page_recheck(&self, video: VideoProjectId, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let running = self.page_checking.is_some();
        let row = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                Button::new("credits-recheck")
                    .small()
                    .outline()
                    .label(tr(bardo, Text::RecheckPages))
                    .disabled(running)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.recheck_pages(video, cx);
                    })),
            )
            .child(guide::info(
                bardo,
                "credits-recheck-info",
                tr(bardo, Text::RecheckHint),
                guide::refs::UPLOADING_PAGE_RECHECK,
            ))
            .when(running, |row| {
                row.child(Spinner::new().small()).child(
                    div()
                        .text_xs()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::RecheckRunning)),
                )
            });
        let found = self
            .page_checks
            .as_ref()
            .filter(|(checked, _)| *checked == video)
            .map(|(_, items)| items.as_slice())
            .unwrap_or_default();
        v_flex()
            .gap_1()
            .child(row)
            .children(found.iter().enumerate().map(|(ix, item)| {
                let (tone, text) = match &item.check {
                    PageCheck::Same => (Tone::Success, Text::RecheckSame),
                    PageCheck::Changed(bardo_app::bardo_domain::PageChange::Gone) => {
                        (Tone::Warning, Text::RecheckGone)
                    }
                    PageCheck::Changed(_) => (Tone::Warning, Text::RecheckRelicensed),
                    PageCheck::NotChecked => (Tone::Neutral, Text::RecheckNotChecked),
                };
                let line = bardo.text_with(text, &[("title", &item.title)]);
                let page = item.page.clone();
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(kit::status(tone, line, cx))
                    .when(tone == Tone::Warning, |row| {
                        row.child(
                            Button::new(("credits-open-page", ix))
                                .xsmall()
                                .ghost()
                                .label(tr(bardo, Text::RecheckOpenPage))
                                .on_click(move |_, _, cx| cx.open_url(&page)),
                        )
                    })
                    .into_any_element()
            }))
            .into_any_element()
    }

    /// Re-reads the pages of the found media `video`'s renders show, off
    /// the UI thread. Nothing is paid.
    fn recheck_pages(&mut self, video: VideoProjectId, cx: &mut Context<Self>) {
        if self.page_checking.is_some() {
            return;
        }
        let Ok(Some(recheck)) = self.bardo.read(cx).page_recheck(video) else {
            self.page_checks = Some((video, Vec::new()));
            cx.notify();
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let task = cx.spawn(async move |this, cx| {
            let found: Vec<PageCheckItem> = cx
                .background_executor()
                .spawn(async move { recheck.run(&stop) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.page_checking = None;
                this.page_checks = Some((video, found));
                cx.notify();
            });
        });
        self.page_checking = Some(task);
        cx.notify();
    }
}
