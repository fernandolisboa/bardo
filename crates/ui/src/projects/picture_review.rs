//! The AI review of the scenes' pictures (#791): one line over the scenes
//! with what there is to look at and what has them read, and each
//! picture's notes in the inspector, beside the picture they are on. On
//! screen it is a check, as every AI check is (docs/CONTEXT.md).

use std::collections::HashSet;

use bardo_app::bardo_domain::{GenerationId, JobState};
use bardo_app::{
    Bardo, BudgetConsent, Control, FindingView, PictureReview, PictureReviews, ReviewView,
    SceneError, SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ScrollAnchor, ScrollHandle, SharedString, Window, div,
};

use super::ProjectsScreen;
use super::script_review::{
    checked_at, dismissed_said, folded, folded_said, held_notice, running, status, stopped_notice,
};
use crate::findings::{Note, fold, note_well};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::InspectorSection;
use crate::shell::tr;
use crate::spend::{budget_question, check_note, check_refusal};

/// What the Scenes stage holds besides the reviews themselves.
pub(super) struct PicturePanel {
    /// Held back at a budget, for the user's word on its cost.
    ask: Option<SpendEstimate>,
    /// Why it did not start, said under its button.
    refused: Option<Text>,
    /// The pictures whose dismissed notes are on show.
    dismissed: HashSet<GenerationId>,
    /// The pictures whose folded notes are on show.
    unfolded: HashSet<GenerationId>,
    /// The scroll of what stands over the list, short in a small window.
    pub(super) over: ScrollHandle,
    /// Where the question or the refusal shows in it.
    answer: ScrollAnchor,
}

impl Default for PicturePanel {
    fn default() -> Self {
        let over = ScrollHandle::new();
        Self {
            ask: None,
            refused: None,
            dismissed: HashSet::new(),
            unfolded: HashSet::new(),
            answer: ScrollAnchor::for_handle(over.clone()),
            over,
        }
    }
}

/// Shows what `id` stands for, or hides it again.
fn flip(shown: &mut HashSet<GenerationId>, id: GenerationId) {
    if !shown.remove(&id) {
        shown.insert(id);
    }
}

/// How the pictures stand, over all the scenes; `None` before any is read.
fn totals(bardo: &Bardo, reviews: &PictureReviews, cx: &App) -> Option<Div> {
    if reviews.unread() == reviews.pictures() {
        return None;
    }
    let scenes = reviews.scenes_to_look_at();
    if scenes > 0 {
        let (tone, text) = match reviews.scenes_serious() {
            0 => (Tone::Info, Text::PictureReviewScenes),
            _ => (Tone::Warning, Text::PictureReviewScenesSerious),
        };
        let said = bardo.text_with(
            text,
            &[
                ("n", &scenes.to_string()),
                ("s", &reviews.scenes_serious().to_string()),
            ],
        );
        return Some(kit::chip(tone, SharedString::from(said), cx));
    }
    let aside = reviews
        .scenes
        .iter()
        .flatten()
        .filter_map(|picture| picture.review.as_ref())
        .any(|review| !review.dismissed.is_empty() || !review.open.is_empty());
    Some(if aside {
        kit::chip(Tone::Neutral, tr(bardo, Text::ScriptReviewNoOpen), cx)
    } else {
        kit::chip(Tone::Success, tr(bardo, Text::ScriptReviewClean), cx)
    })
}

impl ProjectsScreen {
    fn check_pictures(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.picture_review.ask = None;
        self.picture_review.refused = None;
        match self.bardo.read(cx).review_pictures(id, consent) {
            Ok(_) => {}
            Err(SceneError::OverBudget(estimate)) => self.picture_review.ask = Some(estimate),
            Err(error) => self.picture_review.refused = Some(error.message()),
        }
        if self.picture_review.ask.is_some() || self.picture_review.refused.is_some() {
            // Once it is drawn: it may open under the edge of a short window.
            cx.on_next_frame(window, |_, window, cx| {
                cx.on_next_frame(window, |this, window, cx| {
                    this.picture_review.answer.scroll_to(window, cx);
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                });
            });
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Opens the scene's chat with what a note says written in it, for the
    /// user to change and send.
    fn change_picture(
        &mut self,
        index: usize,
        finding: &FindingView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let said = [finding.what.trim(), finding.mend.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.open_scene_chat_with(index, said, window, cx);
    }

    /// The line over the scenes: how many have something to look at, what
    /// was not read yet, and what has them read, with its price. Nothing
    /// before a picture is drawn.
    pub(super) fn render_picture_check(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let reviews = &self.scenes.as_ref()?.reviews;
        let bardo = self.bardo.read(cx);
        let job = reviews.job.as_ref();
        let at_work = job.is_some_and(|job| job.state().is_active());
        if reviews.pictures() == 0 && !at_work && reviews.held.is_none() {
            return None;
        }
        let faint = cx.theme().muted_foreground;
        let unread = reviews.unread();
        let act = reviews.estimate.as_ref().filter(|_| !at_work).map(|_| {
            let label = if unread == 0 {
                Text::PictureReviewCheckAgain
            } else if unread < reviews.pictures() {
                Text::PictureReviewCheckNew
            } else {
                Text::PictureReviewCheck
            };
            kit::button("check-pictures", tr(bardo, label), kit::Rank::Secondary).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_pictures(BudgetConsent::Ask, window, cx)
                }),
            )
        });
        let price = reviews
            .estimate
            .as_ref()
            .filter(|_| !at_work)
            .and_then(|estimate| check_note(bardo, estimate, self.picture_checker_name(cx), cx));
        let line = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .font_semibold()
                    .child(tr(bardo, Text::PictureReviewTitle)),
            )
            .children(totals(bardo, reviews, cx))
            .children((unread > 0).then(|| {
                div()
                    .text_caption()
                    .text_color(faint)
                    .child(SharedString::from(bardo.text_with(
                        Text::PictureReviewUnread,
                        &[("n", &unread.to_string())],
                    )))
            }))
            .child(guide::info(
                bardo,
                "picture-check-info",
                tr(bardo, Text::PictureReviewInfo),
                guide::refs::AI_REVIEWS_PICTURES,
            ))
            .children(at_work.then(|| running(bardo, Text::PictureReviewRunning)))
            // Together, so the price never wraps away from its button.
            .children(act.map(|act| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(act)
                    .children(price)
            }));
        let held = reviews
            .held
            .filter(|_| !at_work)
            .map(|held| held_notice(bardo, Text::PictureReviewHeldTitle, held, cx));
        let stopped = job
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure())
            .map(|failure| {
                stopped_notice(
                    bardo,
                    "picture-review-failure",
                    Text::PictureReviewStopped,
                    failure,
                    cx,
                )
            });
        let ask = self.picture_review.ask.as_ref().map(|estimate| {
            budget_question(
                "picture-review-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_pictures(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.picture_review.ask = None;
                    cx.notify();
                }),
            )
        });
        let refused = self
            .picture_review
            .refused
            .map(|why| check_refusal(bardo, why, cx));
        Some(
            kit::anchor(
                TourAnchor::Control(Control::PictureCheck),
                kit::card(cx)
                    .px_3()
                    .py_2()
                    .gap_2()
                    .child(line)
                    .children(held)
                    .children(stopped)
                    // Nothing asked or refused takes no room.
                    .children((refused.is_some() || ask.is_some()).then(|| {
                        v_flex()
                            .id("picture-review-answer")
                            .anchor_scroll(Some(self.picture_review.answer.clone()))
                            .gap_2()
                            .children(refused)
                            .children(ask)
                    })),
            )
            .into_any_element(),
        )
    }

    /// One note on a picture of scene `index`.
    fn render_picture_note(
        &self,
        index: usize,
        picture: &PictureReview,
        review: &ReviewView,
        finding: &FindingView,
        dismissed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (id, at, note) = (picture.picture, review.reviewed_at, finding.index);
        let turn = kit::button(
            SharedString::from(format!("picture-note-{id}-{note}")),
            tr(
                bardo,
                if dismissed {
                    Text::ScriptReviewRestore
                } else {
                    Text::ScriptReviewDismiss
                },
            ),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.scene_action(window, cx, |bardo, project| {
                bardo.dismiss_picture_finding(project, id, at, note, !dismissed)
            });
        }));
        // The chat changes the picture in use, never the one waiting; and
        // a prompt being typed would be written over by its edit.
        let change = (!dismissed && !picture.pending && self.editing_scene.is_none()).then(|| {
            let finding = finding.clone();
            h_flex().child(
                kit::button(
                    SharedString::from(format!("change-picture-{id}-{note}")),
                    tr(bardo, Text::PictureReviewChange),
                    kit::Rank::Secondary,
                )
                .tooltip(tr(bardo, Text::PictureReviewChangeHint))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.change_picture(index, &finding, window, cx)
                })),
            )
        });
        let note = Note {
            kind: finding.kind,
            weight: finding.weight,
            what: &finding.what,
            why: &finding.why,
            mend: &finding.mend,
        };
        note_well(bardo, &note, None, turn, cx)
            .children(change)
            .into_any_element()
    }

    /// The notes on each picture of scene `index` that was read, the one
    /// waiting for the user first.
    pub(super) fn picture_note_sections(
        &self,
        index: usize,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let bardo = self.bardo.read(cx);
        let pictures = self
            .scenes
            .as_ref()
            .and_then(|view| view.reviews.scenes.get(index))
            .map_or(&[][..], Vec::as_slice);
        pictures
            .iter()
            .filter_map(|picture| {
                let review = picture.review.as_ref()?;
                let id = picture.picture;
                let note = |finding: &FindingView, dismissed: bool| {
                    self.render_picture_note(index, picture, review, finding, dismissed, cx)
                };
                let (stand, behind) = folded(review);
                let unfolded = self.picture_review.unfolded.contains(&id);
                let shown = self.picture_review.dismissed.contains(&id);
                let line = (!behind.is_empty()).then(|| {
                    fold(
                        format!("picture-notes-folded-{id}"),
                        folded_said(bardo, &stand, behind.len()),
                        unfolded,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            flip(&mut this.picture_review.unfolded, id);
                            cx.notify();
                        }),
                    )
                });
                let toggle = (!review.dismissed.is_empty()).then(|| {
                    fold(
                        format!("picture-notes-dismissed-{id}"),
                        dismissed_said(bardo, review.dismissed.len()),
                        shown,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            flip(&mut this.picture_review.dismissed, id);
                            cx.notify();
                        }),
                    )
                });
                let title = if picture.pending {
                    Text::PictureReviewPending
                } else {
                    Text::PictureReviewCurrent
                };
                let notes = v_flex()
                    .gap_2()
                    .children(stand.iter().map(|finding| note(finding, false)))
                    .children(line)
                    .when(unfolded, |notes| {
                        notes.children(behind.iter().map(|finding| note(finding, false)))
                    })
                    .children(toggle)
                    .when(shown, |notes| {
                        notes.children(review.dismissed.iter().map(|finding| note(finding, true)))
                    })
                    .child(checked_at(bardo, review, cx));
                Some(
                    InspectorSection::new(tr(bardo, title))
                        .beside(status(bardo, review, cx))
                        .body(notes),
                )
            })
            .collect()
    }

    /// The model that looks at the pictures, by name: the checker's own, or
    /// its provider's quick one.
    fn picture_checker_name(&self, cx: &App) -> Option<String> {
        let checker = self.checker()?;
        Some(self.bardo.read(cx).picture_checker_name(checker))
    }

    /// Said beside what animating costs: the scenes to animate whose
    /// picture has a serious note open. It holds nothing back.
    pub(super) fn serious_before_clips(&self, cx: &App) -> Option<SharedString> {
        let view = self.scenes.as_ref()?;
        let scenes: Vec<String> = view
            .reviews
            .serious()
            .into_iter()
            .filter(|index| view.clips.missing.contains(index))
            .map(|index| (index + 1).to_string())
            .collect();
        (!scenes.is_empty()).then(|| {
            SharedString::from(self.bardo.read(cx).text_with(
                if scenes.len() == 1 {
                    Text::PictureReviewBeforeClipsOne
                } else {
                    Text::PictureReviewBeforeClips
                },
                &[
                    ("n", &scenes.len().to_string()),
                    ("scenes", &scenes.join(", ")),
                ],
            ))
        })
    }
}
