//! The AI reviews of a scene plan (#793), of the scenes' pictures (#791)
//! and of their clips (#792): over the scenes one card with a line for each
//! check of the stage, with what there is to look at and what has them
//! read, and the notes in the inspector, beside the prompt, the picture or
//! the clip they are on. On screen each is a check,
//! as every AI check is (docs/CONTEXT.md).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use bardo_app::bardo_domain::{ChatTarget, JobState, SceneClip};
use bardo_app::{
    Bardo, BudgetConsent, Control, FindingView, MadeReview, MadeReviews, ReviewView, SceneError,
    ScenesView, SpendEstimate, Stage, Text, TourAnchor,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ScrollAnchor, ScrollHandle, SharedString, Window, div,
};

use super::ProjectsScreen;
use super::scenes::ScenePromptField;
use super::script_review::{checked_at, held_notice, running, status, stopped_notice};
use crate::findings::{Note, dismissed_said, fold, folded, folded_said, note_well};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::InspectorSection;
use crate::shell::tr;
use crate::spend::{budget_question, check_note, check_refusal};

/// What a check looks at: each on the stage that makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Made {
    /// The prompts the pictures are drawn from.
    Plan,
    Pictures,
    Clips,
}

impl Made {
    /// The checks a stage makes.
    pub(super) fn of(stage: Stage) -> &'static [Made] {
        match stage {
            Stage::Scenes => &[Made::Plan, Made::Pictures],
            Stage::Clips => &[Made::Clips],
            _ => &[],
        }
    }

    /// What a tour or a pointer lights it as.
    fn anchor(self) -> TourAnchor {
        match self {
            Made::Plan => TourAnchor::Control(Control::ScenePlanCheck),
            Made::Pictures => TourAnchor::Control(Control::PictureCheck),
            Made::Clips => TourAnchor::Control(Control::ClipCheck),
        }
    }

    fn reviews(self, view: &ScenesView) -> &MadeReviews {
        match self {
            Made::Plan => &view.plan_reviews,
            Made::Pictures => &view.reviews,
            Made::Clips => &view.clip_reviews,
        }
    }

    /// What its parts are named with.
    fn id(self) -> &'static str {
        match self {
            Made::Plan => "prompt",
            Made::Pictures => "picture",
            Made::Clips => "clip",
        }
    }

    fn pick(self, plan: Text, pictures: Text, clips: Text) -> Text {
        match self {
            Made::Plan => plan,
            Made::Pictures => pictures,
            Made::Clips => clips,
        }
    }
}

/// What the Scenes and Clips stages hold besides the reviews themselves.
pub(super) struct MadePanel {
    /// Whether the checks show, under the toolbar whose button opens them.
    open: bool,
    /// The check held back at a budget, for the user's word on its cost.
    ask: Option<(Made, SpendEstimate)>,
    /// Why it did not start, said under its button.
    refused: Option<(Made, Text)>,
    /// Those whose dismissed notes are on show.
    dismissed: HashSet<String>,
    /// Those whose folded notes are on show.
    unfolded: HashSet<String>,
    /// The scroll of what stands over the list, short in a small window.
    pub(super) over: ScrollHandle,
    /// Where the question or the refusal shows in it.
    answer: ScrollAnchor,
    /// Whether the prompt a note opened is still to be brought into view.
    pub(super) reveal: Rc<Cell<bool>>,
}

impl Default for MadePanel {
    fn default() -> Self {
        let over = ScrollHandle::new();
        Self {
            open: false,
            ask: None,
            refused: None,
            dismissed: HashSet::new(),
            unfolded: HashSet::new(),
            answer: ScrollAnchor::for_handle(over.clone()),
            over,
            reveal: Rc::default(),
        }
    }
}

/// Shows what `id` stands for, or hides it again.
fn flip(shown: &mut HashSet<String>, id: String) {
    if !shown.remove(&id) {
        shown.insert(id);
    }
}

/// How they stand, over all the scenes; `None` before any is read.
fn totals(bardo: &Bardo, reviews: &MadeReviews, cx: &App) -> Option<Div> {
    if reviews.unread() == reviews.count() {
        return None;
    }
    let scenes = reviews.scenes_to_look_at();
    // Those of the bridges are said apart: they are read in the editor.
    if scenes == 0 && reviews.bridges_to_look_at() > 0 {
        return None;
    }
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
        .chain(&reviews.bridges)
        .filter_map(|made| made.review.as_ref())
        .any(|review| !review.dismissed.is_empty() || !review.open.is_empty());
    Some(if aside {
        kit::chip(Tone::Neutral, tr(bardo, Text::ScriptReviewNoOpen), cx)
    } else {
        kit::chip(Tone::Success, tr(bardo, Text::ScriptReviewClean), cx)
    })
}

impl ProjectsScreen {
    fn check_made(
        &mut self,
        of: Made,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        self.made_review.ask = None;
        self.made_review.refused = None;
        let bardo = self.bardo.read(cx);
        let started = match of {
            Made::Plan => bardo.review_scene_plan(id, consent),
            Made::Pictures => bardo.review_pictures(id, consent),
            Made::Clips => bardo.review_clips(id, consent),
        };
        match started {
            Ok(_) => {}
            Err(SceneError::OverBudget(estimate)) => self.made_review.ask = Some((of, estimate)),
            Err(error) => self.made_review.refused = Some((of, error.message())),
        }
        if self.made_review.ask.is_some() || self.made_review.refused.is_some() {
            // Once it is drawn: it may open under the edge of a short window.
            cx.on_next_frame(window, |_, window, cx| {
                cx.on_next_frame(window, |this, window, cx| {
                    this.made_review.answer.scroll_to(window, cx);
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                });
            });
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Where a note is acted on: for the plan's, the scene's prompt, opened
    /// for the user to change; else the scene's chat, with what the note
    /// says written in it, for the user to change and send.
    fn change_made(
        &mut self,
        of: Made,
        index: usize,
        finding: &FindingView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match of {
            // The notes stand over the prompt: its field opens under them,
            // maybe out of sight.
            Made::Plan => {
                self.edit_scene(index, ScenePromptField::Image, window, cx);
                self.made_review.reveal.set(true);
                self.scene_editor
                    .clone()
                    .update(cx, |input, cx| input.focus(window, cx));
                return;
            }
            Made::Pictures => ChatTarget::Image,
            Made::Clips => ChatTarget::Clip,
        };
        let said = [finding.what.trim(), finding.mend.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.open_scene_chat_with(index, target, said, window, cx);
    }

    /// Whether the checks show: opened, or a question or a refusal of
    /// one's waits there.
    fn checks_shown(&self) -> bool {
        let panel = &self.made_review;
        panel.open || panel.ask.is_some() || panel.refused.is_some()
    }

    /// Whether check `of` has something to say or to offer.
    fn check_offered(&self, of: Made) -> bool {
        let Some(view) = self.scenes.as_ref() else {
            return false;
        };
        let reviews = of.reviews(view);
        let job = reviews.job.as_ref();
        let at_work = job.is_some_and(|job| job.state().is_active());
        if reviews.count() == 0 && !at_work && reviews.held.is_none() {
            return false;
        }
        // A plan is read before its pictures are paid for: once every scene
        // is drawn, nobody is offered a first reading of it.
        let untouched = reviews.unread() == reviews.count();
        !(of == Made::Plan
            && untouched
            && job.is_none()
            && reviews.held.is_none()
            && !self.has_scenes_to_draw())
    }

    /// The button of the stage's AI checks, in its toolbar (#899), with how
    /// many notes are open: it shows and hides the checks. A mark says that
    /// one is at work, or that one stopped or did not start. `short`, for a
    /// toolbar with no room for more, leaves its name to the tooltip.
    pub(super) fn made_checks_button(
        &self,
        stage: Stage,
        short: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.scenes.as_ref()?;
        let offered: Vec<Made> = (Made::of(stage).iter().copied())
            .filter(|of| self.check_offered(*of))
            .collect();
        if offered.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let reviews = || offered.iter().map(|of| of.reviews(view));
        let at_work = |reviews: &MadeReviews| {
            (reviews.job.as_ref()).is_some_and(|job| job.state().is_active())
        };
        let working = reviews().any(at_work);
        let stopped = reviews().any(|reviews| {
            !at_work(reviews)
                && (reviews.held.is_some()
                    || (reviews.job.as_ref()).is_some_and(|job| job.state() == JobState::Failed))
        });
        let open: usize = reviews().map(MadeReviews::open).sum();
        let serious: usize = reviews()
            .map(|reviews| reviews.scenes_serious() + reviews.bridges_serious())
            .sum();
        let counts = [("n", open.to_string()), ("s", serious.to_string())];
        let counts = counts.each_ref().map(|(name, n)| (*name, n.as_str()));
        let says = if working {
            tr(bardo, Text::ChecksButtonRunning)
        } else if stopped {
            tr(bardo, Text::ChecksButtonStopped)
        } else if serious > 0 {
            bardo.text_with(Text::ChecksButtonSerious, &counts).into()
        } else if open > 0 {
            bardo.text_with(Text::ChecksButtonOpen, &counts[..1]).into()
        } else {
            tr(bardo, Text::ChecksButtonHint)
        };
        let shown = self.checks_shown();
        let mark = if working {
            Some(Spinner::new().small().into_any_element())
        } else if stopped {
            Some(
                Icon::new(Tone::Danger.icon())
                    .size(kit::scaled(14.))
                    .text_color(Tone::Danger.ink(cx))
                    .into_any_element(),
            )
        } else {
            (open > 0).then(|| {
                let tone = if serious > 0 {
                    Tone::Warning
                } else {
                    Tone::Info
                };
                kit::count(tone, open, cx).into_any_element()
            })
        };
        let (icon, name) = (Lucide::ScanEye, tr(bardo, Text::ChecksButton));
        let button = if short {
            kit::unnamed_button_with_icon("stage-checks", icon, name, kit::Rank::Secondary)
                .px(kit::scaled(6.))
        } else {
            kit::button_with_icon("stage-checks", icon, name, kit::Rank::Secondary)
        }
        .children(mark)
        .selected(shown)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.made_review.open = !shown;
            if shown {
                // Closing answers what waited there: nothing starts.
                this.made_review.ask = None;
                this.made_review.refused = None;
            }
            cx.notify();
        }))
        .tooltip(says);
        // Closed, the button stands for the checks a tour or the guide
        // points at; open, each has its own line.
        let checks = if shown { Vec::new() } else { offered };
        Some(
            (checks.into_iter()).fold(button.into_any_element(), |button, of| {
                kit::anchor(of.anchor(), button).into_any_element()
            }),
        )
    }

    /// The card over the scenes, with a line for each of `checks` that has
    /// something to say, while the toolbar's button has them open.
    pub(super) fn render_made_checks(
        &self,
        checks: &[Made],
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if !self.checks_shown() {
            return None;
        }
        let lines: Vec<AnyElement> = checks
            .iter()
            .filter_map(|&of| self.render_made_check(of, cx))
            .collect();
        (!lines.is_empty()).then(|| {
            kit::card(cx)
                .px_3()
                .py_2()
                .gap_2()
                .children(lines)
                .into_any_element()
        })
    }

    /// One check's line: how many scenes have something to look at, what
    /// was not read yet, and what has them read, with its price. Nothing
    /// before there is one to read.
    fn render_made_check(&self, of: Made, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.check_offered(of) {
            return None;
        }
        let reviews = of.reviews(self.scenes.as_ref()?);
        let bardo = self.bardo.read(cx);
        let job = reviews.job.as_ref();
        let at_work = job.is_some_and(|job| job.state().is_active());
        let faint = cx.theme().muted_foreground;
        let unread = reviews.unread();
        let act = reviews.estimate.as_ref().filter(|_| !at_work).map(|_| {
            let label = if unread == 0 {
                of.pick(
                    Text::PlanReviewCheckAgain,
                    Text::PictureReviewCheckAgain,
                    Text::ClipReviewCheckAgain,
                )
            } else if unread < reviews.count() {
                of.pick(
                    Text::PlanReviewCheckNew,
                    Text::PictureReviewCheckNew,
                    Text::ClipReviewCheckNew,
                )
            } else {
                of.pick(
                    Text::PlanReviewCheck,
                    Text::PictureReviewCheck,
                    Text::ClipReviewCheck,
                )
            };
            kit::button(
                SharedString::from(format!("check-{}s", of.id())),
                tr(bardo, label),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.check_made(of, BudgetConsent::Ask, window, cx)
            }))
        });
        let price = reviews
            .estimate
            .as_ref()
            .filter(|_| !at_work)
            .and_then(|estimate| check_note(bardo, estimate, self.checker_name_of(of, cx), cx));
        // The bridges are read with the clips, and their notes are in the
        // editor, where each waits on its cut.
        let bridges = Some(reviews.bridges_to_look_at())
            .filter(|bridges| *bridges > 0)
            .map(|bridges| {
                let serious = reviews.bridges_serious();
                let (tone, text) = match serious {
                    0 => (Tone::Info, Text::ClipReviewBridges),
                    _ => (Tone::Warning, Text::ClipReviewBridgesSerious),
                };
                let said = bardo.text_with(
                    text,
                    &[("n", &bridges.to_string()), ("s", &serious.to_string())],
                );
                kit::chip(tone, SharedString::from(said), cx)
            });
        let line = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            // The mark is about the title, and never wraps away from it.
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_heading().font_semibold().child(tr(
                        bardo,
                        of.pick(
                            Text::PlanReviewTitle,
                            Text::PictureReviewTitle,
                            Text::ClipReviewTitle,
                        ),
                    )))
                    .child(guide::info(
                        bardo,
                        SharedString::from(format!("{}-check-info", of.id())),
                        tr(
                            bardo,
                            of.pick(
                                Text::PlanReviewInfo,
                                Text::PictureReviewInfo,
                                Text::ClipReviewInfo,
                            ),
                        ),
                        match of {
                            Made::Plan => guide::refs::AI_REVIEWS_SCENE_PLAN,
                            Made::Pictures => guide::refs::AI_REVIEWS_PICTURES,
                            Made::Clips => guide::refs::AI_REVIEWS_CLIPS,
                        },
                    )),
            )
            .children(totals(bardo, reviews, cx))
            .children((unread > 0).then(|| {
                div()
                    .text_caption()
                    .text_color(faint)
                    .child(SharedString::from(bardo.text_with(
                        of.pick(
                            Text::PlanReviewUnread,
                            Text::PictureReviewUnread,
                            Text::ClipReviewUnread,
                        ),
                        &[("n", &unread.to_string())],
                    )))
            }))
            .children(bridges)
            .children(at_work.then(|| {
                running(
                    bardo,
                    of.pick(
                        Text::PlanReviewRunning,
                        Text::PictureReviewRunning,
                        Text::ClipReviewRunning,
                    ),
                )
            }))
            // Together, so the price never wraps away from its button.
            .children(act.map(|act| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(act)
                    .children(price)
            }));
        let held = reviews.held.filter(|_| !at_work).map(|held| {
            let title = of.pick(
                Text::PlanReviewHeldTitle,
                Text::PictureReviewHeldTitle,
                Text::ClipReviewHeldTitle,
            );
            held_notice(bardo, title, held, cx)
        });
        // What frames cannot show is said where the notes are counted: no
        // note on a clip is no promise that it plays well.
        let frames_only = (of == Made::Clips).then(|| {
            div()
                .text_caption()
                .text_color(faint)
                .child(tr(bardo, Text::ClipReviewFramesOnly))
        });
        let stopped = job
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure())
            .map(|failure| {
                stopped_notice(
                    bardo,
                    match of {
                        Made::Plan => "plan-review-failure",
                        Made::Pictures => "picture-review-failure",
                        Made::Clips => "clip-review-failure",
                    },
                    of.pick(
                        Text::PlanReviewStopped,
                        Text::PictureReviewStopped,
                        Text::ClipReviewStopped,
                    ),
                    failure,
                    cx,
                )
            });
        let ask = self
            .made_review
            .ask
            .as_ref()
            .filter(|(asked, _)| *asked == of);
        let ask = ask.map(|(_, estimate)| {
            budget_question(
                "made-review-budget",
                bardo,
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.check_made(of, BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.made_review.ask = None;
                    cx.notify();
                }),
            )
        });
        let refused = self
            .made_review
            .refused
            .filter(|(asked, _)| *asked == of)
            .map(|(_, why)| check_refusal(bardo, why, cx));
        Some(
            kit::anchor(
                of.anchor(),
                v_flex()
                    .gap_2()
                    .child(line)
                    .children(frames_only)
                    .children(held)
                    .children(stopped)
                    // Nothing asked or refused takes no room.
                    .children((refused.is_some() || ask.is_some()).then(|| {
                        v_flex()
                            .id("made-review-answer")
                            .anchor_scroll(Some(self.made_review.answer.clone()))
                            .gap_2()
                            .children(refused)
                            .children(ask)
                    })),
            )
            .into_any_element(),
        )
    }

    /// One note on a picture or a clip of scene `index`.
    fn render_made_note(
        &self,
        (of, index): (Made, usize),
        made: &MadeReview,
        review: &ReviewView,
        finding: &FindingView,
        dismissed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (thing, at, note) = (made.thing.clone(), review.reviewed_at, finding.index);
        let id = &made.thing.name;
        let turn = kit::button(
            SharedString::from(format!("{}-note-{id}-{note}", of.id())),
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
            this.scene_action(window, cx, |bardo, _| {
                bardo.dismiss_made_finding(&thing, at, note, !dismissed)
            });
        }));
        // The chat changes the one in use, never the one waiting; and
        // a prompt being typed would be written over by its edit.
        let change = (!dismissed && !made.pending && self.editing_scene.is_none()).then(|| {
            let finding = finding.clone();
            kit::button(
                SharedString::from(format!("change-{}-{id}-{note}", of.id())),
                tr(
                    bardo,
                    of.pick(
                        Text::EditScenePrompt,
                        Text::PictureReviewChange,
                        Text::ClipReviewChange,
                    ),
                ),
                kit::Rank::Secondary,
            )
            .tooltip(tr(
                bardo,
                of.pick(
                    Text::PlanReviewEditHint,
                    Text::PictureReviewChangeHint,
                    Text::ClipReviewChangeHint,
                ),
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.change_made(of, index, &finding, window, cx)
            }))
        });
        // The scene a note on a prompt holds it against, and the way there.
        let other = finding.place.filter(|_| of == Made::Plan).map(|other| {
            kit::button(
                SharedString::from(format!("noted-beside-{id}-{note}")),
                SharedString::from(bardo.text_with(
                    Text::PlanReviewOtherScene,
                    &[("n", &(other + 1).to_string())],
                )),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_scene(other, cx)))
        });
        let note = Note {
            kind: finding.kind,
            weight: finding.weight,
            what: &finding.what,
            why: &finding.why,
            mend: &finding.mend,
        };
        note_well(bardo, &note, None, turn, cx)
            .children((change.is_some() || other.is_some()).then(|| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .children(change)
                    .children(other)
            }))
            .into_any_element()
    }

    /// The clip scene `index` has in use.
    fn scene_clip(&self, index: usize) -> Option<&SceneClip> {
        let plan = self.scenes.as_ref()?.plan.as_ref()?;
        plan.scenes().get(index)?.clip()
    }

    /// The notes on each picture or clip of scene `index` that was read, the
    /// one waiting for the user first.
    pub(super) fn made_note_sections(
        &self,
        of: Made,
        index: usize,
        cx: &Context<Self>,
    ) -> Vec<InspectorSection> {
        let bardo = self.bardo.read(cx);
        let made = self
            .scenes
            .as_ref()
            .and_then(|view| of.reviews(view).scenes.get(index))
            .map_or(&[][..], Vec::as_slice);
        // A draft and the final that waits beside it share their notes: they
        // are said once, on the final.
        let mut said: HashSet<&str> = HashSet::new();
        made.iter()
            .filter(|made| said.insert(&made.thing.name))
            .filter_map(|made| {
                let review = made.review.as_ref()?;
                let id = made.thing.name.clone();
                let note = |finding: &FindingView, dismissed: bool| {
                    self.render_made_note((of, index), made, review, finding, dismissed, cx)
                };
                let (stand, behind) = folded(review);
                let unfolded = self.made_review.unfolded.contains(&id);
                let shown = self.made_review.dismissed.contains(&id);
                let line = (!behind.is_empty()).then(|| {
                    fold(
                        format!("{}-notes-folded-{id}", of.id()),
                        folded_said(bardo, &stand, behind.len()),
                        unfolded,
                        cx.listener({
                            let id = id.clone();
                            move |this, _: &ClickEvent, _, cx| {
                                flip(&mut this.made_review.unfolded, id.clone());
                                cx.notify();
                            }
                        }),
                    )
                });
                let toggle = (!review.dismissed.is_empty()).then(|| {
                    fold(
                        format!("{}-notes-dismissed-{id}", of.id()),
                        dismissed_said(bardo, review.dismissed.len()),
                        shown,
                        cx.listener({
                            let id = id.clone();
                            move |this, _: &ClickEvent, _, cx| {
                                flip(&mut this.made_review.dismissed, id.clone());
                                cx.notify();
                            }
                        }),
                    )
                });
                let title = if made.pending {
                    of.pick(
                        Text::PlanReviewNotes,
                        Text::PictureReviewPending,
                        Text::ClipReviewPending,
                    )
                } else {
                    of.pick(
                        Text::PlanReviewNotes,
                        Text::PictureReviewCurrent,
                        Text::ClipReviewCurrent,
                    )
                };
                let on_draft = made.on_draft.then(|| {
                    div()
                        .text_caption()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(bardo, Text::ClipReviewOnDraft))
                });
                // The chat changes the clip in use, so the one waiting has
                // no way there; its *Play* stands right above.
                let first =
                    (of == Made::Clips && made.pending && !review.open.is_empty()).then(|| {
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(bardo, Text::ClipReviewUseFirst))
                    });
                let play =
                    (of == Made::Clips && !made.pending)
                        .then(|| self.scene_clip(index).cloned())
                        .flatten()
                        .map(|clip| {
                            kit::button(
                                SharedString::from(format!("play-noted-{id}")),
                                tr(bardo, Text::PlayClip),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.play_clip(&clip, cx),
                            ))
                        });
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
                    .children(first)
                    .children(on_draft)
                    .child(checked_at(bardo, review, cx));
                let section = InspectorSection::new(tr(bardo, title))
                    .beside(status(bardo, review, cx))
                    .body(notes);
                Some(match play {
                    Some(play) => section.action(play),
                    None => section,
                })
            })
            .collect()
    }

    /// Whether a scene of the plan is still to be drawn.
    fn has_scenes_to_draw(&self) -> bool {
        self.scenes
            .as_ref()
            .and_then(|view| view.plan.as_ref())
            .is_some_and(|plan| !plan.missing_images().is_empty())
    }

    /// The model that does the check `of`, by name.
    fn checker_name_of(&self, of: Made, cx: &App) -> Option<String> {
        match of {
            Made::Plan => self.checker_name(),
            Made::Pictures | Made::Clips => self.picture_checker_name(cx),
        }
    }

    /// The model that looks at pictures and clips, by name: the checker's own, or
    /// its provider's quick one.
    fn picture_checker_name(&self, cx: &App) -> Option<String> {
        let checker = self.checker()?;
        Some(self.bardo.read(cx).picture_checker_name(checker))
    }

    /// Said beside what drawing costs: the scenes to draw whose prompt has a
    /// serious note open. It holds nothing back.
    pub(super) fn serious_before_drawing(&self, cx: &App) -> Option<(usize, SharedString)> {
        let view = self.scenes.as_ref()?;
        let missing = view.plan.as_ref()?.missing_images();
        self.serious_named(
            &view.plan_reviews,
            &missing,
            (
                Text::PlanReviewBeforeDrawingOne,
                Text::PlanReviewBeforeDrawing,
            ),
            cx,
        )
    }

    /// Said beside what animating costs: the scenes to animate whose
    /// picture has a serious note open. It holds nothing back.
    pub(super) fn serious_before_clips(&self, cx: &App) -> Option<(usize, SharedString)> {
        let view = self.scenes.as_ref()?;
        self.serious_named(
            &view.reviews,
            &view.clips.missing,
            (
                Text::PictureReviewBeforeClipsOne,
                Text::PictureReviewBeforeClips,
            ),
            cx,
        )
    }

    /// The scenes among `asked` with a serious note open in `reviews`, by
    /// number, in the words for one or for several; `None` with none.
    fn serious_named(
        &self,
        reviews: &MadeReviews,
        asked: &[usize],
        (one, many): (Text, Text),
        cx: &App,
    ) -> Option<(usize, SharedString)> {
        let scenes: Vec<String> = reviews
            .serious()
            .into_iter()
            .filter(|index| asked.contains(index))
            .map(|index| (index + 1).to_string())
            .collect();
        (!scenes.is_empty()).then(|| {
            let said = self.bardo.read(cx).text_with(
                if scenes.len() == 1 { one } else { many },
                &[
                    ("n", &scenes.len().to_string()),
                    ("scenes", &scenes.join(", ")),
                ],
            );
            (scenes.len(), said.into())
        })
    }
}
