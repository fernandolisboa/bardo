//! Credits at the Publish stage (#442, docs/spec/dossier.md *Originality
//! and disclosure*): where the picked network's credits go (the end of
//! the post's text, or the credits card its render ends on), the block
//! itself, the refusal when neither can carry it, and the free re-check
//! of the found media's pages, which never blocks publishing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bardo_app::bardo_domain::{
    LicenceReading, PageChange, Placement, VideoProjectId, is_https, on_a_network,
};
use bardo_app::{
    Bardo, Control, ExportTarget, KeptRecord, PageCheck, PageCheckItem, Text, TourAnchor,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, SharedString, Task, div};

use super::ProjectsScreen;
use crate::appearance::look;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// A page re-check running off the UI thread for one video. Dropping it
/// (another check, the screen closing) tells the check to stop between
/// two banks' answers.
pub(super) struct PageChecking {
    video: VideoProjectId,
    stop: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for PageChecking {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the last re-check of a video found; empty when its renders show
/// no found media from a bank that is switched on.
pub(super) struct PageChecks {
    video: VideoProjectId,
    items: Vec<PageCheckItem>,
}

/// The licences a page states now, named for the line that says so.
fn stated_now(bardo: &Bardo, now: &[LicenceReading]) -> String {
    let mut names: Vec<String> = Vec::new();
    for reading in now {
        let name = match reading {
            LicenceReading::Known(code) => bardo.text(Text::LicenceName(*code)).into_owned(),
            LicenceReading::Refused(_) | LicenceReading::Unknown => {
                bardo.text(Text::RecheckUnoffered).into_owned()
            }
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        names.push(bardo.text(Text::RecheckUnoffered).into_owned());
    }
    names.join(", ")
}

impl ProjectsScreen {
    /// The picked network's credits, or nothing when its render shows
    /// only the user's own material.
    pub(super) fn credits_section(
        &self,
        video: VideoProjectId,
        target: &ExportTarget,
        records: &[KeptRecord],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let records: Vec<&KeptRecord> = (records.iter())
            .filter(|record| record.network == target.network)
            .collect();
        let record = self.record_section(video, &records, cx);
        if target.credits.is_empty() {
            // The file posted may show excerpts the last one does not.
            return record.map(|record| {
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(tr(self.bardo.read(cx), Text::CreditsTitle)),
                    )
                    .child(record)
                    .into_any_element()
            });
        }
        self.drawn.publish(|shown| shown.credits = true);
        let draft = target.metadata.as_ref().map(|_| self.metadata_draft(cx));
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
        // Without a draft there is no text to place the credits in yet:
        // only a card the render already ends on is worth saying.
        let place = match placement {
            Placement::None => None,
            Placement::Text | Placement::OnScreen | Placement::Missing if draft.is_none() => None,
            Placement::Text => Some(kit::notice(Tone::Info, tr(bardo, Text::CreditsInText), cx)),
            Placement::Card => Some(kit::notice(
                Tone::Info,
                bardo.text_with(Text::CreditsOnCard, &[("seconds", &seconds)]),
                cx,
            )),
            Placement::OnScreen => Some(kit::notice(
                Tone::Info,
                tr(bardo, Text::CreditsOnScreen),
                cx,
            )),
            Placement::Missing => Some(kit::notice(
                Tone::Danger,
                tr(bardo, Text::CreditsMissing),
                cx,
            )),
        };
        let heading = h_flex().gap_1().items_center().child(
            div()
                .text_caption()
                .font_semibold()
                .child(tr(bardo, Text::CreditsTitle)),
        );
        // Over the picture alone, the longer text is posted nowhere.
        let shown = match &target.credits.on_screen {
            Some(text) if draft.is_some() && placement == Placement::OnScreen => text,
            _ => target.credits.shown(),
        };
        let block = kit::well(cx)
            .text_caption()
            .child(SharedString::from(shown.to_owned()));
        let conditions = target.conditions.iter().map(|condition| {
            div()
                .text_caption()
                .text_color(look(cx).tokens.text2)
                .child(SharedString::from(format!(
                    "• {}",
                    bardo.text(Text::LicenceConditionText(*condition))
                )))
        });
        // What a custom bank's description read each licence as (#443).
        let claims = (!target.claims.is_empty()).then(|| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(tr(bardo, Text::CreditsClaimsTitle)),
                )
                .children(target.claims.iter().map(|claim| {
                    div()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(SharedString::from(bardo.licence_claim(claim)))
                }))
        });
        let section = v_flex()
            .gap_2()
            .child(heading)
            .children(place.map(IntoElement::into_any_element))
            .child(block)
            .children(conditions)
            .children(claims)
            .children((!target.credits.source_alone).then(|| self.page_recheck(video, cx)))
            .children(record);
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
        let running = self
            .page_checking
            .as_ref()
            .is_some_and(|checking| checking.video == video);
        let row = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                kit::button(
                    "credits-recheck",
                    tr(bardo, Text::RecheckPages),
                    kit::Rank::Secondary,
                )
                .disabled(running)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.recheck_pages(video, cx);
                })),
            )
            .when(running, |row| {
                row.child(Spinner::new().small()).child(
                    div()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::RecheckRunning)),
                )
            });
        let checked = self
            .page_checks
            .as_ref()
            .filter(|checks| checks.video == video && !running);
        let nothing = checked.is_some_and(|checks| checks.items.is_empty());
        let found = checked
            .map(|checks| checks.items.as_slice())
            .unwrap_or_default();
        v_flex()
            .gap_1()
            .child(row)
            .when(nothing, |list| {
                list.child(
                    div()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::RecheckNothing)),
                )
            })
            .children(found.iter().enumerate().map(|(ix, item)| {
                let (tone, line) = match &item.check {
                    PageCheck::Same => (
                        Tone::Success,
                        bardo.text_with(Text::RecheckSame, &[("title", &item.title)]),
                    ),
                    PageCheck::Changed(PageChange::Gone) => (
                        Tone::Warning,
                        bardo.text_with(Text::RecheckGone, &[("title", &item.title)]),
                    ),
                    PageCheck::Changed(PageChange::Relicensed { now }) => (
                        Tone::Warning,
                        bardo.text_with(
                            Text::RecheckRelicensed,
                            &[("title", &item.title), ("licence", &stated_now(bardo, now))],
                        ),
                    ),
                    PageCheck::NotChecked => (
                        Tone::Neutral,
                        bardo.text_with(Text::RecheckNotChecked, &[("title", &item.title)]),
                    ),
                };
                let page = item.page.clone();
                // Only a web page on the internet opens, never a local or
                // network address a bank's answer may have carried.
                let opens = is_https(&page) && !on_a_network(&page);
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(kit::chip(tone, line, cx))
                    .when(tone == Tone::Warning && opens, |row| {
                        row.child(
                            kit::button(
                                ("credits-open-page", ix),
                                tr(bardo, Text::RecheckOpenPage),
                                kit::Rank::Quiet,
                            )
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
        if self
            .page_checking
            .as_ref()
            .is_some_and(|checking| checking.video == video)
        {
            return;
        }
        // A check of another video stops: only the shown one is asked.
        self.page_checking = None;
        let recheck = match self.bardo.read(cx).page_recheck(video) {
            Ok(Some(recheck)) if !recheck.is_empty() => recheck,
            _ => {
                self.page_checks = Some(PageChecks {
                    video,
                    items: Vec::new(),
                });
                cx.notify();
                return;
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let task = cx.spawn(async move |this, cx| {
            let items: Vec<PageCheckItem> = cx
                .background_executor()
                .spawn(async move { recheck.run(&stopped) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.page_checking = None;
                this.page_checks = Some(PageChecks { video, items });
                cx.notify();
            });
        });
        self.page_checking = Some(PageChecking {
            video,
            stop,
            _task: task,
        });
        cx.notify();
    }
}
