//! The AI review of a video's post texts (#796), on the Publish stage: the
//! notes on each network's texts under its fields, those on the thumbnail
//! and on the chapters in their own panels, and the one button that has
//! them all read. *Edit* goes to the field a note is about. On screen it
//! is a check, as every AI check is (docs/CONTEXT.md).

use std::cell::Cell;
use std::rc::Rc;
use std::time::SystemTime;

use bardo_app::bardo_domain::{JobState, Network, PostField, PostPart};
use bardo_app::{
    Bardo, BudgetConsent, Control, ExportError, FindingView, PostTextsReview, ReviewView,
    SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Div, SharedString, Window, div};

use super::script_review::{
    checked_at, dismissed_line, folded, folded_line, note, status, turn_button,
};
use super::{ProjectsScreen, muted};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, check_note, check_refusal};

/// What the panels hold besides the review itself.
#[derive(Default)]
pub(super) struct PostReviewPanel {
    /// Held back at a budget, for the user's word on its cost.
    ask: Option<SpendEstimate>,
    /// Why it did not start, said under its button.
    refused: Option<Text>,
    /// The part whose dismissed notes are on show.
    dismissed: Option<PostPart>,
    /// The part whose folded notes are on show.
    unfolded: Option<PostPart>,
    /// The field *Edit* went to, brought into view once.
    edited: Option<PostField>,
    reveal: Rc<Cell<bool>>,
}

/// The name of a field of `network`'s post, as its form has it.
fn field_name(network: Network, field: PostField) -> Text {
    match field {
        PostField::Title => Text::MetadataFieldTitle,
        PostField::Description if network.metadata_rules().title.is_some() => {
            Text::MetadataFieldDescription
        }
        PostField::Description => Text::MetadataFieldCaption,
        PostField::Tags => Text::MetadataFieldTags,
    }
}

/// What one check reads, by name.
fn reads(bardo: &Bardo, review: &PostTextsReview) -> SharedString {
    let names: Vec<_> = review
        .reads
        .iter()
        .filter_map(|part| match part {
            PostPart::Whole => None,
            PostPart::Network(network) => Some(bardo.text(Text::NetworkName(*network))),
            PostPart::Thumbnail => Some(bardo.text(Text::PostReviewThumbnail)),
            PostPart::Chapters => Some(bardo.text(Text::PostReviewChapters)),
        })
        .collect();
    bardo
        .text_with(Text::PostReviewReads, &[("what", &names.join(", "))])
        .into()
}

/// The notes left open on what goes to a network, for the review of its
/// upload: they hold nothing.
pub(crate) fn open_notes(bardo: &Bardo, open: usize) -> Option<SharedString> {
    match open {
        0 => None,
        1 => Some(tr(bardo, Text::PostReviewUploadOne)),
        n => Some(
            bardo
                .text_with(Text::PostReviewUpload, &[("n", &n.to_string())])
                .into(),
        ),
    }
}

impl ProjectsScreen {
    fn post_texts_review(&self) -> Option<&PostTextsReview> {
        self.export_view.as_ref()?.texts_review.as_ref()
    }

    fn check_post_texts(
        &mut self,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.post_review.ask = None;
        self.post_review.refused = None;
        match self.bardo.read(cx).review_post_texts(id, consent) {
            Ok(_) => {}
            Err(ExportError::OverBudget(estimate)) => self.post_review.ask = Some(estimate),
            Err(error) => self.post_review.refused = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn dismiss_post_note(
        &mut self,
        part: PostPart,
        review: SystemTime,
        index: usize,
        dismissed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.export_error = self
            .bardo
            .read(cx)
            .dismiss_post_finding(id, part, review, index, dismissed)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// Goes to the field a note is about.
    fn edit_noted(
        &mut self,
        part: PostPart,
        place: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = match part {
            PostPart::Whole => return,
            PostPart::Network(_) => {
                let field = place.and_then(PostField::at);
                self.post_review.edited = field;
                self.post_review.reveal.set(true);
                cx.notify();
                match field {
                    Some(PostField::Description) => {
                        self.metadata_description
                            .update(cx, |text, cx| text.focus(window, cx));
                        return;
                    }
                    Some(PostField::Tags) => &self.metadata_tags,
                    Some(PostField::Title) | None => &self.metadata_title,
                }
            }
            PostPart::Thumbnail => &self.thumbnail_text,
            PostPart::Chapters => {
                self.edit_chapter_title(place.unwrap_or_default(), window, cx);
                &self.chapter_title
            }
        };
        input
            .clone()
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// A field of the network's post, scrolled into view when a note's
    /// *Edit* went to it.
    pub(super) fn edited_in_view(&self, field: PostField, drawn: AnyElement) -> AnyElement {
        if self.post_review.edited != Some(field) {
            return drawn;
        }
        div()
            .relative()
            .child(drawn)
            .child(kit::reveal_once(
                Rc::clone(&self.post_review.reveal),
                Some(&self.publish_scroll),
            ))
            .into_any_element()
    }

    fn render_post_note(
        &self,
        part: PostPart,
        review: &ReviewView,
        finding: &FindingView,
        dismissed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (at, index, place) = (review.reviewed_at, finding.index, finding.place);
        let id = |what: &str| format!("post-{what}-{}-{index}", part.code());
        // A chapter may be gone since; the thumbnail has one field.
        let there = match part {
            PostPart::Whole => false,
            PostPart::Network(_) => place.is_some(),
            PostPart::Thumbnail => true,
            PostPart::Chapters => place.is_some_and(|place| {
                self.chapters
                    .as_ref()
                    .is_some_and(|chapters| place < chapters.rows.len())
            }),
        };
        let edit = (there && !dismissed).then(|| {
            kit::button(
                SharedString::from(id("edit")),
                tr(bardo, Text::PostReviewEdit),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.edit_noted(part, place, window, cx)
            }))
        });
        let turn = turn_button(
            bardo,
            id("note"),
            dismissed,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.dismiss_post_note(part, at, index, !dismissed, window, cx)
            }),
        );
        let about = match (part, place) {
            (PostPart::Whole, _) => Some(tr(bardo, Text::PostReviewWhole)),
            (PostPart::Network(network), Some(place)) => {
                PostField::at(place).map(|field| tr(bardo, field_name(network, field)))
            }
            (PostPart::Chapters, Some(place)) => Some(
                bardo
                    .text_with(Text::PostReviewChapter, &[("n", &(place + 1).to_string())])
                    .into(),
            ),
            _ => None,
        };
        note(
            bardo,
            finding,
            about.map(|about| muted_line(about, cx)),
            h_flex().flex_none().children(edit).child(turn),
            cx,
        )
    }

    /// The notes on one part of the texts, the minor ones folded past a
    /// few, and those put aside behind a line. Being out of date is said
    /// where `says_outdated`.
    fn render_post_notes(
        &self,
        part: PostPart,
        review: &ReviewView,
        says_outdated: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let shown = self.post_review.dismissed == Some(part);
        let unfolded = self.post_review.unfolded == Some(part);
        let (stand, behind) = folded(review);
        let mut notes = Vec::new();
        if says_outdated
            && review.outdated
            && !(review.open.is_empty() && review.dismissed.is_empty())
        {
            notes.push(
                kit::notice(Tone::Warning, tr(bardo, Text::PostReviewOutdatedHint), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        let line = folded_line(
            bardo,
            format!("post-notes-folded-{}", part.code()),
            &stand,
            &behind,
            unfolded,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                let panel = &mut this.post_review;
                panel.unfolded = (panel.unfolded != Some(part)).then_some(part);
                cx.notify();
            }),
        );
        let each = |finding: &FindingView, dismissed| {
            self.render_post_note(part, review, finding, dismissed, cx)
        };
        notes.extend(stand.into_iter().map(|finding| each(finding, false)));
        notes.extend(line.map(IntoElement::into_any_element));
        if unfolded {
            notes.extend(behind.into_iter().map(|finding| each(finding, false)));
        }
        notes.extend(
            dismissed_line(
                bardo,
                format!("post-notes-dismissed-{}", part.code()),
                review,
                shown,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let panel = &mut this.post_review;
                    panel.dismissed = (panel.dismissed != Some(part)).then_some(part);
                    cx.notify();
                }),
            )
            .map(IntoElement::into_any_element),
        );
        if shown {
            notes.extend(review.dismissed.iter().map(|finding| each(finding, true)));
        }
        notes
    }

    /// The notes on the thumbnail or on the chapters, in their own panel;
    /// nothing before a check read them, or when it had none.
    pub(super) fn render_part_notes(
        &self,
        part: PostPart,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let review = self.post_texts_review()?.of(part)?;
        if review.open.is_empty() && review.dismissed.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        Some(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(
                            div()
                                .text_caption()
                                .font_semibold()
                                .child(tr(bardo, Text::PostReviewTitle)),
                        )
                        .child(status(bardo, review, cx)),
                )
                .children(self.render_post_notes(part, review, true, cx))
                .into_any_element(),
        )
    }

    /// The check of the post texts, under `network`'s fields: its notes and
    /// those on all the texts, and the button that has all of them read.
    /// Nothing before `network` has texts.
    pub(super) fn render_post_review(
        &self,
        network: Network,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let review = self.post_texts_review()?;
        let bardo = self.bardo.read(cx);
        let part = PostPart::Network(network);
        if !review.reads.contains(&part) {
            return None;
        }
        let own = review.of(part);
        let whole = review.of(PostPart::Whole);
        // Notes on all the texts count here too, while they fit them.
        let standing = own.map(|own| {
            let mut standing = own.clone();
            if let Some(whole) = whole.filter(|whole| !whole.outdated && !own.outdated) {
                standing.open.extend(whole.open.iter().cloned());
                standing.dismissed.extend(whole.dismissed.iter().cloned());
            }
            standing
        });
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(kit::section_heading(tr(bardo, Text::PostReviewTitle)))
            .children(standing.as_ref().map(|review| status(bardo, review, cx)))
            .child(guide::info(
                bardo,
                "post-review-info",
                tr(bardo, Text::PostReviewInfo),
                guide::refs::AI_REVIEWS_POST_TEXTS,
            ));
        let section = v_flex()
            .gap_2()
            .child(title)
            .children(self.render_post_review_job(review, cx))
            .map(|section| match own {
                None => section.child(muted(cx, tr(bardo, Text::PostReviewNotYet))),
                Some(own) => section
                    .children(self.render_post_notes(part, own, true, cx))
                    .children(
                        whole
                            .map(|whole| {
                                self.render_post_notes(PostPart::Whole, whole, !own.outdated, cx)
                            })
                            .unwrap_or_default(),
                    )
                    .child(checked_at(bardo, own, cx)),
            })
            .children(self.render_post_review_act(network, review, cx));
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishTextsCheck),
                section,
                Some(&self.publish_scroll),
            )
            .into_any_element(),
        )
    }

    /// The button that has every text read, what that reads and costs, and
    /// what came of pressing it.
    fn render_post_review_act(
        &self,
        network: Network,
        review: &PostTextsReview,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if review
            .job
            .as_ref()
            .is_some_and(|job| job.state().is_active())
        {
            return None;
        }
        let bardo = self.bardo.read(cx);
        // The check reads the texts as saved, so edits come first.
        let unsaved = self.metadata_dirty(cx)
            || (network == Network::YouTube
                && (self.thumbnail_dirty(cx) || self.chapter_editing.is_some()));
        let button = kit::button(
            "check-post-texts",
            tr(
                bardo,
                if review.parts.is_empty() {
                    Text::PostReviewCheck
                } else {
                    Text::ScriptReviewCheckAgain
                },
            ),
            kit::Rank::Secondary,
        )
        .disabled(unsaved)
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.check_post_texts(BudgetConsent::Ask, window, cx)
        }));
        let note = if unsaved {
            Some(
                kit::notice(Tone::Info, tr(bardo, Text::PostReviewSaveFirst), cx)
                    .text_caption()
                    .into_any_element(),
            )
        } else {
            check_note(bardo, &review.estimate, self.checker_name(), cx)
        };
        let ask = self.post_review.ask.as_ref().map(|estimate| {
            budget_question(
                "post-review-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.check_post_texts(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.post_review.ask = None;
                    cx.notify();
                }),
            )
        });
        Some(
            v_flex()
                .gap_1()
                .child(h_flex().child(button))
                .children(note)
                .child(muted_line(reads(bardo, review), cx))
                .children(
                    review
                        .without_picture
                        .then(|| muted_line(tr(bardo, Text::PostReviewWithoutPicture), cx)),
                )
                .children(
                    self.post_review
                        .refused
                        .map(|why| check_refusal(bardo, why, cx)),
                )
                .children(ask),
        )
    }

    /// What became of the video's latest check of its texts: being made,
    /// stopped, or not started.
    fn render_post_review_job(
        &self,
        review: &PostTextsReview,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let job = review.job.as_ref();
        if job.is_some_and(|job| job.state().is_active()) {
            return Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(tr(bardo, Text::PostReviewRunning)))
                    .into_any_element(),
            );
        }
        if let Some(held) = review.held {
            let said = format!(
                "{} {}",
                bardo.text(Text::PostReviewHeldTitle),
                bardo.text(Text::ReviewHeldWhy(held))
            );
            return Some(
                kit::notice(Tone::Warning, SharedString::from(said), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        let failure = job
            .filter(|job| job.state() == JobState::Failed)?
            .failure()?;
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::PostReviewStopped),
                    cx,
                ))
                .child(kit::failure(
                    "post-review-failure",
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                ))
                .into_any_element(),
        )
    }

    /// The notes left open on each network, said once over the export:
    /// only one network's are on show at a time, and none holds it.
    pub(super) fn open_post_notes(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.export_view.as_ref()?;
        let review = view.texts_review.as_ref()?;
        let bardo = self.bardo.read(cx);
        let open: Vec<String> = view
            .targets
            .iter()
            .map(|target| (target.network, review.open_on(target.network)))
            .filter(|(_, open)| *open > 0)
            .map(|(network, open)| format!("{} ({open})", bardo.text(Text::NetworkName(network))))
            .collect();
        (!open.is_empty()).then(|| {
            let said =
                bardo.text_with(Text::PostReviewOpenByNetwork, &[("what", &open.join(", "))]);
            kit::notice(Tone::Info, said, cx).into_any_element()
        })
    }

    /// The estimate of writing the post texts, saying that the check that
    /// follows them by itself is in it.
    pub(super) fn metadata_estimate(
        &self,
        estimate: &SpendEstimate,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let follows = self
            .export_view
            .as_ref()
            .is_some_and(|view| view.review_follows);
        Some(
            h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .child(crate::spend::estimate_note(
                    bardo,
                    estimate,
                    Text::EstimateCost,
                    cx,
                )?)
                .children(follows.then(|| {
                    muted_line(
                        SharedString::from(format!("· {}", bardo.text(Text::PostReviewIncluded))),
                        cx,
                    )
                }))
                .into_any_element(),
        )
    }
}

fn muted_line(said: SharedString, cx: &gpui_kit::App) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    div()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(said)
}
